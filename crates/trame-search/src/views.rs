//! The leaves of plain bytes of a candidate, each with its views: the bytes
//! that it covers at every place where it was found, in every file.

use std::num::NonZero;
use std::ops::ControlFlow;

use trame_cli::{Engine, Parser, batch};
use trame_core::lower::Reading;
use trame_core::model::{Attr, Library, Number, Type, What};
use trame_core::plan::Parsed;
use trame_core::prim::{Kind, Prim};
use trame_score::code::counted_bits;

use crate::shape::{Place, Reach, TAG, cases, reach, type_at};

/// The bytes of a leaf at one place where it was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View<'f> {
    /// The file that they are in, among those seen, and where they start
    /// there.
    pub file: usize,
    pub start: usize,
    pub bytes: &'f [u8],
    /// What the tag of the record around them is worth, when the leaf is
    /// the body of a record that has one.
    pub tag: Option<u64>,
}

/// How many bytes there are of each value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counts(pub [u64; 256]);

impl Default for Counts {
    fn default() -> Counts {
        Counts([0; 256])
    }
}

impl Counts {
    pub fn of(bytes: &[u8]) -> Counts {
        let mut counts = Counts::default();
        counts.add_bytes(bytes);
        counts
    }

    pub fn add_bytes(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0[usize::from(*byte)] += 1;
        }
    }

    pub fn add(&mut self, other: &Counts) {
        for (count, more) in self.0.iter_mut().zip(other.0) {
            *count += more;
        }
    }

    /// Takes off bytes that were counted.
    pub fn less_bytes(&mut self, bytes: &[u8]) {
        for byte in bytes {
            let count = &mut self.0[usize::from(*byte)];
            *count = count.saturating_sub(1);
        }
    }

    /// The same, for bytes that were counted apart.
    pub fn less(&mut self, other: &Counts) {
        for (count, fewer) in self.0.iter_mut().zip(other.0) {
            *count = count.saturating_sub(fewer);
        }
    }

    /// What these bytes cost the coder of bytes of the scorer, when it has
    /// seen nothing: the order they come in changes nothing.
    pub fn bits(&self) -> f64 {
        counted_bits(&self.0)
    }
}

/// How often a file says how many bytes of each value it has so far.
const STEP: usize = 4096;

/// For each file, how many bytes of each value it has before each of its
/// offsets that are a multiple of [`STEP`]. So the bytes of a long run are
/// counted without being read.
#[derive(Clone, Debug, Default)]
pub struct Sums {
    files: Vec<Vec<[u64; 256]>>,
    /// How many bytes each file has.
    lens: Vec<usize>,
}

impl Sums {
    /// How many files there are.
    pub fn files(&self) -> usize {
        self.lens.len()
    }

    /// How many bytes a file has, when it is one of them.
    pub fn len(&self, file: usize) -> Option<usize> {
        self.lens.get(file).copied()
    }

    pub fn of(files: &[&[u8]]) -> Sums {
        let sums = |file: &&[u8]| {
            let mut so_far = Counts::default();
            let mut sums = vec![so_far.0];
            for chunk in file.chunks_exact(STEP) {
                so_far.add_bytes(chunk);
                sums.push(so_far.0);
            }
            sums
        };
        Sums {
            files: files.iter().map(sums).collect(),
            lens: files.iter().map(|file| file.len()).collect(),
        }
    }

    /// How many bytes of each value a view has from one of its offsets to
    /// another.
    pub fn counts(&self, view: &View, from: usize, to: usize) -> Counts {
        let (to, from) = (to.min(view.bytes.len()), from.min(to));
        // The first and the last multiple of the step in the run.
        let first = (view.start + from).div_ceil(STEP);
        let last = (view.start + to) / STEP;
        let sums = self.files.get(view.file).filter(|sums| last < sums.len());
        match sums {
            Some(sums) if first < last => {
                let mut counts = Counts(sums[last]);
                counts.less(&Counts(sums[first]));
                counts.add_bytes(&view.bytes[from..first * STEP - view.start]);
                counts.add_bytes(&view.bytes[last * STEP - view.start..to]);
                counts
            }
            _ => Counts::of(&view.bytes[from..to]),
        }
    }

    /// How many bytes of each value a view has.
    pub fn all(&self, view: &View) -> Counts {
        self.counts(view, 0, view.bytes.len())
    }
}

/// The field that tells the records of a chain apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tag {
    /// The field of the plan that it is.
    pub(crate) field: usize,
    pub(crate) prim: Prim,
}

/// A leaf of plain bytes of a candidate.
#[derive(Clone, Debug, PartialEq)]
pub struct Leaf<'f> {
    /// Its field: `first::nested/name`.
    pub path: String,
    pub place: Place,
    pub reach: Reach,
    /// Whether it is there only when there is room for it: a field that a
    /// cut took out of a leaf whose size the description does not fix. A
    /// file where it is absent has no view of it.
    pub room: bool,
    /// The tag of the record that it is the body of, when it is one: the
    /// number of that name read before it in its type.
    pub tag: Option<Tag>,
    /// How many cases its `switch-on` has already.
    pub cases: usize,
    /// In the order of the files, and of the walk in each.
    pub views: Vec<View<'f>>,
}

impl Leaf<'_> {
    /// How many files have one view of it at least.
    pub fn files(&self) -> usize {
        let mut files: Vec<usize> = self.views.iter().map(|view| view.file).collect();
        files.sort_unstable();
        files.dedup();
        files.len()
    }
}

/// The type that the field of a path is in, and its place: the path is
/// `first::nested/name`.
fn place_of<'a>(library: &'a Library, path: &str) -> Option<(&'a Type, Place)> {
    let (types, name) = path.rsplit_once('/')?;
    let types: Vec<String> = types.split("::").skip(1).map(str::to_string).collect();
    let ty = type_at(library, &types)?;
    let named = |attr: &Attr| attr.id.as_deref() == Some(name);
    let attr = ty.seq.iter().position(named)?;
    Some((ty, Place { types, attr }))
}

/// The leaves of plain bytes of a description, with their views in these
/// files. A file that the description does not read is an error: a
/// candidate reads every file.
pub fn leaves<'f>(
    library: &Library,
    files: &[&'f [u8]],
    threads: NonZero<usize>,
) -> Result<Vec<Leaf<'f>>, String> {
    let parser = Parser::new(library, Engine::Reference).map_err(|error| error.to_string())?;
    let lowered = parser.lowered();
    let paths = &lowered.plan.fields;
    let mut leaves = Vec::new();
    // For each field of the plan, the leaf that it is.
    let mut leaf_of = vec![None; paths.len()];
    for (field, (path, one)) in paths.iter().zip(&lowered.fields).enumerate() {
        let Some((ty, place)) = place_of(library, path) else {
            continue;
        };
        let attr = &ty.seq[place.attr];
        let (Reading::Bytes(_), Some(reach)) = (&one.reading, reach(attr)) else {
            continue;
        };
        let unsigned = |attr: &&Attr| match &attr.what {
            What::Number(Number::Exact(prim)) => prim.kind() == Kind::Unsigned,
            _ => false,
        };
        let is_tag = |attr: &&Attr| attr.id.as_deref() == Some(TAG);
        let tag = ty.seq[..place.attr].iter().filter(unsigned).find(is_tag);
        let tag = tag.and_then(|_| {
            let tag = format!("{}/{TAG}", path.rsplit_once('/')?.0);
            let field = paths.iter().position(|path| *path == tag)?;
            match lowered.fields.get(field)?.reading {
                Reading::Number(prim) => Some(Tag { field, prim }),
                _ => None,
            }
        });
        leaf_of[field] = Some(leaves.len());
        leaves.push(Leaf {
            path: path.clone(),
            cases: cases(attr),
            place,
            reach,
            room: attr.cond.is_some(),
            tag,
            views: Vec::new(),
        });
    }
    let mut tags = vec![None; paths.len()];
    for tag in leaves.iter().filter_map(|leaf| leaf.tag.as_ref()) {
        tags[tag.field] = Some(tag.prim);
    }
    let mut unread = None;
    batch::in_order(
        files.len(),
        threads,
        |file| parser.fields(files[file]).ok().flatten(),
        |file, parsed| match parsed {
            Some(parsed) => {
                found(file, files[file], &parsed, &leaf_of, &tags, &mut leaves);
                ControlFlow::Continue(())
            }
            None => {
                unread = Some(file);
                ControlFlow::Break(())
            }
        },
    );
    match unread {
        Some(file) => Err(format!("file {file} is not read")),
        None => Ok(leaves),
    }
}

/// Adds the views of one file to the leaves.
fn found<'f>(
    file: usize,
    input: &'f [u8],
    parsed: &Parsed,
    leaf_of: &[Option<usize>],
    tags: &[Option<Prim>],
    leaves: &mut [Leaf<'f>],
) {
    // The fields that hold the one being looked at, outermost first: where
    // each ends among the fields, and the tag last read in it.
    let mut around: Vec<(usize, Option<u64>)> = vec![(parsed.spans.len(), None)];
    for (at, span) in parsed.spans.iter().enumerate() {
        while around.last().is_some_and(|(end, _)| *end <= at) {
            around.pop();
        }
        let field = span.field as usize;
        let ends = usize::try_from(span.start)
            .ok()
            .zip(usize::try_from(span.end).ok());
        // What is not in the file has no view: its bytes were decoded or
        // made.
        let bytes = ends.and_then(|(start, end)| Some((start, input.get(start..end)?)));
        if let (Some(Some(prim)), Some((_, bytes)), Some(holder)) =
            (tags.get(field), bytes, around.last_mut())
        {
            holder.1 = prim.read(bytes);
        }
        if let (Some(Some(leaf)), Some((start, bytes))) = (leaf_of.get(field), bytes) {
            // The record is the nearest field around that read a tag.
            let nearest = around.iter().rev().find_map(|(_, tag)| *tag);
            let tag = leaves[*leaf].tag.as_ref().and(nearest);
            leaves[*leaf].views.push(View {
                file,
                start,
                bytes,
                tag,
            });
        }
        around.push((at + 1 + span.inside as usize, None));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bytes_of_a_long_run_are_counted_as_if_they_were_read() {
        // Bytes that follow no pattern of the step.
        let file: Vec<u8> = (0..3 * STEP as u32 + 100)
            .map(|at| (at * at / 7 + at) as u8)
            .collect();
        let files = [&file[..10], &file[..]];
        let sums = Sums::of(&files);
        let view = View {
            file: 1,
            start: 37,
            bytes: &file[37..file.len() - 5],
            tag: None,
        };
        let len = view.bytes.len();
        let ends = [
            0,
            1,
            STEP - 38,
            STEP - 37,
            STEP - 36,
            2 * STEP,
            3 * STEP - 37,
            len - 1,
            len,
        ];
        for from in ends {
            for to in ends.into_iter().filter(|to| *to >= from) {
                let counted = Counts::of(&view.bytes[from..to]);
                assert_eq!(sums.counts(&view, from, to), counted, "{from} to {to}");
            }
        }
        assert_eq!(sums.all(&view), Counts::of(view.bytes));
        // A file that the sums do not know is read.
        let other = View { file: 7, ..view };
        assert_eq!(sums.all(&other), Counts::of(view.bytes));
    }

    #[test]
    fn counts_are_taken_off_and_cost_what_the_coder_says() {
        let mut counts = Counts::of(b"abcabcx");
        counts.less_bytes(b"x");
        counts.less(&Counts::of(b"abc"));
        assert_eq!(counts, Counts::of(b"cab"));
        let coded = trame_score::code::Bytes::new().take_all(b"cab");
        assert!(
            (counts.bits() - coded).abs() < 1e-9,
            "{} and {coded}",
            counts.bits()
        );
    }
}
