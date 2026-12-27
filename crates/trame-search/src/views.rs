//! The leaves of a candidate, each with its views: the bytes that it covers
//! at every place where it was found, in every file. A leaf is a field of
//! plain bytes, or a number or bits that a move made of one. With each
//! comes what is around it: the stream that holds each view, where its
//! sequence starts, and what the fields read before it are worth there.

use std::num::NonZero;
use std::ops::ControlFlow;

use trame_cli::{Engine, Parser, batch};
use trame_core::expr::Expr;
use trame_core::lower::Reading;
use trame_core::model::{Attr, Extent, Library, Number, Repeat, Size, Switch, Type, What};
use trame_core::plan::Parsed;
use trame_core::prim::{Kind, Order, Prim};
use trame_score::code::counted_bits;

use crate::shape::{Place, Reach, TAG, cases, has_room, reach, type_at};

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

/// What a field that a move may change is read as.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Is {
    /// Plain bytes.
    #[default]
    Bytes,
    /// A whole number without a sign.
    Number(Prim),
    /// Bits, the first of its bytes highest: how many bits of its bytes
    /// the fields before it took, and how many it takes.
    Bits { taken: u8, width: u8 },
}

impl Is {
    /// What the bytes of one view are worth, read so: nothing for bytes
    /// that are no number of one, two, four or eight bytes.
    pub fn value(self, bytes: &[u8]) -> Option<u64> {
        let whole = || {
            let word = bytes
                .iter()
                .fold(0u64, |word, byte| word << 8 | u64::from(*byte));
            (bytes.len() <= 8).then_some(word)
        };
        match self {
            Is::Bytes => whole(),
            Is::Number(prim) => prim.read(bytes),
            Is::Bits { taken, width } => {
                let all = 8 * bytes.len() as u32;
                let down = all.checked_sub(u32::from(taken) + u32::from(width))?;
                let mask = u64::MAX >> (64 - u32::from(width.clamp(1, 64)));
                Some(whole()? >> down & mask)
            }
        }
    }

    /// How many bits a value read so has, in bytes of this many.
    pub fn width(self, bytes: usize) -> u32 {
        match self {
            Is::Bits { width, .. } => u32::from(width),
            Is::Bytes | Is::Number(_) => 8 * bytes as u32,
        }
    }
}

/// A field that is read before a leaf in the sequence of the leaf, and is
/// a number, bits, or plain bytes of one byte or two: what a size or a case
/// may depend on.
#[derive(Clone, Debug, PartialEq)]
pub struct Before {
    /// Its place among the fields of its type, and its name there.
    pub attr: usize,
    pub name: String,
    pub is: Is,
    /// Whether it is there only when there is room for it.
    pub room: bool,
    /// How many bytes it is read from.
    pub bytes: usize,
    /// For each view of the leaf, what it is worth there, its bytes read
    /// the first highest, and where it starts in the file. Nothing where it
    /// was not read, or not from the file.
    pub at: Vec<Option<(u64, usize)>>,
}

/// A leaf of a candidate: a field that a move may change. It is plain
/// bytes, or a number or bits that a move made of plain bytes.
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
    /// What it is, and what is around it.
    pub context: Context,
    /// In the order of the files, and of the walk in each.
    pub views: Vec<View<'f>>,
}

/// What a leaf is, and what is around it: what the moves that depend on
/// the stream of a leaf, or on the fields before it, look at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Context {
    pub is: Is,
    /// The field that its `switch-on` depends on, when it has one that is
    /// a field read before it in its sequence: which of
    /// [`Context::before`].
    pub on: Option<usize>,
    /// Whether an expression of its sequence names it: such a field keeps
    /// its place and its value.
    pub named: bool,
    /// How many fields of bits there are in a row where it is, itself
    /// included, when it is one.
    pub row: usize,
    /// The fields read before it in its sequence that a size or a case may
    /// depend on, the nearest [`MAX_BEFORE`] at most, in their order.
    pub before: Vec<Before>,
    /// Whether it has more such fields before it than [`MAX_BEFORE`].
    pub more_before: bool,
    /// For each view, the stream that holds it: where the stream starts in
    /// the file, and how many bytes it has.
    pub streams: Vec<(usize, usize)>,
    /// For each view, where the sequence of the leaf starts in the file:
    /// the first byte of the structure that it is a field of.
    pub seqs: Vec<usize>,
}

/// The most fields before a leaf that a size or a case of it is looked for
/// in: the nearest.
pub const MAX_BEFORE: usize = 16;

impl Leaf<'_> {
    /// How many files have one view of it at least.
    pub fn files(&self) -> usize {
        let mut files: Vec<usize> = self.views.iter().map(|view| view.file).collect();
        files.sort_unstable();
        files.dedup();
        files.len()
    }

    /// What it is worth in each view, read as what it is: nothing when a
    /// view has no such value.
    pub fn values(&self) -> Option<Vec<u64>> {
        let values = self
            .views
            .iter()
            .map(|view| self.context.is.value(view.bytes));
        values.collect()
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

/// What a field is read as, when it is one that a move made: a whole
/// number without a sign, or bits, read once, with no condition but that
/// of room. A move may change it when nothing more is said of it: one that
/// has to be worth something is `given`, and is a field that a leaf after
/// it may depend on still.
fn made(attr: &Attr, reading: &Reading, given: bool) -> Option<Is> {
    let there = attr.cond.is_none() || has_room(attr);
    let untouched = attr.repeat.is_none()
        && there
        && attr.process.is_none()
        && attr.layers.is_empty()
        && (given || attr.valid.is_none())
        && attr.extent.is_none();
    match (&attr.what, reading) {
        _ if !untouched => None,
        (What::Number(Number::Exact(_)), Reading::Number(prim)) => {
            (prim.kind() == Kind::Unsigned).then_some(Is::Number(*prim))
        }
        (
            What::Bits { .. },
            Reading::Bits {
                taken,
                width,
                order: Order::Big,
            },
        ) => Some(Is::Bits {
            taken: *taken,
            width: *width,
        }),
        _ => None,
    }
}

/// The leaves of plain bytes of a description, with their views in these
/// files. A file that the description does not read is an error: a
/// candidate reads every file.
pub fn leaves<'f>(
    library: &Library,
    files: &[&'f [u8]],
    threads: NonZero<usize>,
) -> Result<Vec<Leaf<'f>>, String> {
    let mut all = fields(library, files, threads)?;
    all.retain(|leaf| leaf.context.is == Is::Bytes);
    Ok(all)
}

/// The leaves of a description, with their views in these files: those of
/// plain bytes, and the numbers and the bits that a move may change. A
/// file that the description does not read is an error.
pub fn fields<'f>(
    library: &Library,
    files: &[&'f [u8]],
    threads: NonZero<usize>,
) -> Result<Vec<Leaf<'f>>, String> {
    let parser = Parser::new(library, Engine::Reference).map_err(|error| error.to_string())?;
    let lowered = parser.lowered();
    let paths = &lowered.plan.fields;
    let mut leaves = Vec::new();
    // For each field of the plan: the leaf that it is, whether it is read
    // in a stream of its own, and what it is worth when a leaf may depend
    // on it.
    let mut leaf_of = vec![None; paths.len()];
    let mut own_stream = vec![false; paths.len()];
    let mut worth: Vec<Option<Is>> = vec![None; paths.len()];
    // The fields of the plan that a field of a type is: bits are one for
    // each place that they may take in their bytes.
    let fields_of = |types: &str, attr: &Attr| {
        let path = attr.id.as_deref().map(|id| format!("{types}/{id}"));
        let same = |one: &(usize, &String)| Some(one.1) == path.as_ref();
        let all = paths.iter().enumerate().filter(same);
        all.map(|one| one.0).collect::<Vec<usize>>()
    };
    for (field, (path, one)) in paths.iter().zip(&lowered.fields).enumerate() {
        let Some((ty, place)) = place_of(library, path) else {
            continue;
        };
        let attr = &ty.seq[place.attr];
        let holds = matches!(attr.what, What::User { .. } | What::Switch(_));
        own_stream[field] = holds && matches!(attr.extent, Some(Extent::Sized { .. }));
        let plain = match (&one.reading, reach(attr)) {
            (Reading::Bytes(_), Some(reach)) => Some((Is::Bytes, reach)),
            _ => None,
        };
        let size = |is: Is| match is {
            Is::Number(prim) => prim.size() as u64,
            _ => 0,
        };
        let made = made(attr, &one.reading, false).map(|is| (is, Reach::Fixed(size(is))));
        let Some((is, reach)) = plain.or(made) else {
            continue;
        };
        let unsigned = |attr: &&Attr| match &attr.what {
            What::Number(Number::Exact(prim)) => prim.kind() == Kind::Unsigned,
            _ => false,
        };
        let is_tag = |attr: &&Attr| attr.id.as_deref() == Some(TAG);
        let tag = ty.seq[..place.attr].iter().filter(unsigned).find(is_tag);
        let tag = tag.filter(|_| is == Is::Bytes).and_then(|_| {
            let tag = format!("{}/{TAG}", path.rsplit_once('/')?.0);
            let field = paths.iter().position(|path| *path == tag)?;
            match lowered.fields.get(field)?.reading {
                Reading::Number(prim) => Some(Tag { field, prim }),
                _ => None,
            }
        });
        // The fields before it that a size or a case may depend on.
        let types = path.rsplit_once('/').map_or("", |(types, _)| types);
        let mut before = Vec::new();
        for (at, other) in ty.seq[..place.attr].iter().enumerate() {
            let small = matches!(self::reach(other), Some(Reach::Fixed(1 | 2)));
            let is = |field: &usize| match &lowered.fields[*field].reading {
                Reading::Bytes(_) if small && other.what == What::Bytes => Some(Is::Bytes),
                reading => self::made(other, reading, true),
            };
            let fields = fields_of(types, other);
            let read: Option<Vec<Is>> = fields.iter().map(is).collect();
            let first = read.as_ref().and_then(|read| read.first().copied());
            if let (Some(read), Some(is), Some(name)) = (read, first, &other.id) {
                for (field, is) in fields.iter().zip(read) {
                    worth[*field] = Some(is);
                }
                before.push((
                    fields,
                    Before {
                        attr: at,
                        name: name.clone(),
                        is,
                        room: other.cond.is_some(),
                        bytes: 0,
                        at: Vec::new(),
                    },
                ));
            }
        }
        let more_before = before.len() > MAX_BEFORE;
        let before = before.split_off(before.len().saturating_sub(MAX_BEFORE));
        let on = match &attr.what {
            What::Switch(Switch {
                on: Expr::Name(on), ..
            }) => before.iter().position(|(_, one)| one.name == *on),
            _ => None,
        };
        let bits = |attr: &&Attr| matches!(attr.what, What::Bits { .. });
        let row = match is {
            Is::Bits { .. } => {
                let back = ty.seq[..place.attr].iter().rev().take_while(bits).count();
                back + ty.seq[place.attr..].iter().take_while(bits).count()
            }
            _ => 0,
        };
        let named = |id: &String| names(ty, id) || stops(library, &place, id);
        let named = attr.id.as_ref().is_some_and(named);
        leaf_of[field] = Some(leaves.len());
        leaves.push((
            Leaf {
                path: path.clone(),
                cases: cases(attr),
                place,
                reach,
                room: attr.cond.is_some(),
                tag,
                context: Context {
                    is,
                    on,
                    named,
                    row,
                    more_before,
                    ..Context::default()
                },
                views: Vec::new(),
            },
            before,
        ));
    }
    let mut tags = vec![None; paths.len()];
    for tag in leaves.iter().filter_map(|(leaf, _)| leaf.tag.as_ref()) {
        tags[tag.field] = Some(tag.prim);
    }
    // The fields of the plan that each leaf depends on, and the leaves.
    let depends: Vec<Vec<Vec<usize>>> = leaves
        .iter()
        .map(|(_, before)| before.iter().map(|(fields, _)| fields.clone()).collect())
        .collect();
    let mut leaves: Vec<Leaf> = leaves
        .into_iter()
        .map(|(mut leaf, before)| {
            leaf.context.before = before.into_iter().map(|(_, one)| one).collect();
            leaf
        })
        .collect();
    let plan = Fields {
        leaf_of: &leaf_of,
        tags: &tags,
        own_stream: &own_stream,
        worth: &worth,
        depends: &depends,
    };
    let mut unread = None;
    batch::in_order(
        files.len(),
        threads,
        |file| parser.fields(files[file]).ok().flatten(),
        |file, parsed| match parsed {
            Some(parsed) => {
                found(file, files[file], &parsed, &plan, &mut leaves);
                ControlFlow::Continue(())
            }
            None => {
                unread = Some(file);
                ControlFlow::Break(())
            }
        },
    );
    if let Some(file) = unread {
        return Err(format!("file {file} is not read"));
    }
    // Bits are a field of the plan for each place that they may take in
    // their bytes: the leaf is the one that was read. Bits read at two
    // places are no leaf: no move would see all their views.
    let read = |path: &String| {
        let same = |leaf: &&Leaf| leaf.path == *path && !leaf.views.is_empty();
        leaves.iter().filter(same).count()
    };
    let many: Vec<usize> = leaves.iter().map(|leaf| read(&leaf.path)).collect();
    let mut many = many.into_iter();
    leaves.retain(|leaf| match many.next() {
        Some(0) | None => true,
        Some(1) => !leaf.views.is_empty(),
        Some(_) => false,
    });
    Ok(leaves)
}

/// Whether the type of a place is read until one of its fields is worth
/// something: the field that reads it, in the type above, is repeated
/// until an expression that names `_.id`.
fn stops(library: &Library, place: &Place, id: &str) -> bool {
    fn within(expr: &Expr, id: &str) -> bool {
        let last = |of: &Expr| matches!(of, Expr::Name(last) if last == "_");
        matches!(expr, Expr::Member(of, name) if name == id && last(of))
            || expr.parts().into_iter().any(|part| within(part, id))
    }
    let Some((this, above)) = place.types.split_last() else {
        return false;
    };
    let reads = |attr: &&Attr| match &attr.what {
        What::User { path, .. } => path.last() == Some(this),
        _ => false,
    };
    let until = |attr: &Attr| match &attr.repeat {
        Some(Repeat::Until(until)) => within(until, id),
        _ => false,
    };
    type_at(library, above).is_some_and(|ty| ty.seq.iter().filter(reads).any(until))
}

/// Whether an expression of the sequence of a type names a field.
fn names(ty: &Type, id: &str) -> bool {
    fn within(expr: &Expr, id: &str) -> bool {
        matches!(expr, Expr::Name(name) if name == id)
            || expr.parts().into_iter().any(|part| within(part, id))
    }
    let named = |attr: &Attr| {
        let size = match &attr.extent {
            Some(Extent::Sized {
                size: Size::Bytes(size),
                ..
            }) => Some(size),
            _ => None,
        };
        let on = match &attr.what {
            What::Switch(switch) => Some(&switch.on),
            _ => None,
        };
        let repeat = match &attr.repeat {
            Some(Repeat::Times(by) | Repeat::Until(by)) => Some(by),
            _ => None,
        };
        let equal = attr.valid.as_ref().and_then(|valid| valid.eq.as_ref());
        let all = [size, on, repeat, equal, attr.cond.as_ref()];
        all.into_iter().flatten().any(|expr| within(expr, id))
    };
    ty.seq.iter().any(named)
}

/// What is known of the fields of a plan, to find the views of the leaves.
struct Fields<'a> {
    /// For each field of the plan, the leaf that it is.
    leaf_of: &'a [Option<usize>],
    /// What it is read as, when it is the tag of a leaf.
    tags: &'a [Option<Prim>],
    /// Whether what it holds is read in a stream of its own.
    own_stream: &'a [bool],
    /// What it is read as, when a leaf may depend on it.
    worth: &'a [Option<Is>],
    /// For each leaf, the fields that it may depend on: for each, the
    /// fields of the plan that it is.
    depends: &'a [Vec<Vec<usize>>],
}

/// A field that holds the one being looked at.
struct Around {
    /// Where it ends among the fields.
    end: usize,
    /// The tag last read in it.
    tag: Option<u64>,
    /// Where it starts in the file.
    start: usize,
    /// The stream that its fields are read in: where it starts in the file
    /// and how many bytes it has.
    stream: (usize, usize),
    /// What the fields read in it so far are worth, for those that a leaf
    /// may depend on: the field of the plan, its value, where it starts and
    /// how many bytes it is read from.
    worth: Vec<(usize, u64, usize, usize)>,
}

/// Adds the views of one file to the leaves.
fn found<'f>(
    file: usize,
    input: &'f [u8],
    parsed: &Parsed,
    plan: &Fields,
    leaves: &mut [Leaf<'f>],
) {
    // The fields that hold the one being looked at, outermost first.
    let mut around = vec![Around {
        end: parsed.spans.len(),
        tag: None,
        start: 0,
        stream: (0, input.len()),
        worth: Vec::new(),
    }];
    for (at, span) in parsed.spans.iter().enumerate() {
        while around.len() > 1 && around.last().is_some_and(|holder| holder.end <= at) {
            around.pop();
        }
        let field = span.field as usize;
        let ends = usize::try_from(span.start)
            .ok()
            .zip(usize::try_from(span.end).ok());
        // What is not in the file has no view: its bytes were decoded or
        // made.
        let bytes = ends.and_then(|(start, end)| Some((start, input.get(start..end)?)));
        let Some(holder) = around.last_mut() else {
            return;
        };
        if let (Some(Some(prim)), Some((_, bytes))) = (plan.tags.get(field), bytes) {
            holder.tag = prim.read(bytes);
        }
        if let (Some(Some(is)), Some((start, bytes))) = (plan.worth.get(field), bytes)
            && let Some(value) = is.value(bytes)
        {
            holder.worth.retain(|one| one.0 != field);
            holder.worth.push((field, value, start, bytes.len()));
        }
        let (stream, inner) = (holder.stream, holder.start);
        if let (Some(Some(leaf)), Some((start, bytes))) = (plan.leaf_of.get(field), bytes) {
            let worth = |fields: &Vec<usize>| {
                let one = holder.worth.iter().find(|one| fields.contains(&one.0))?;
                Some((one.1, one.2, one.3))
            };
            let before: Vec<Option<(u64, usize, usize)>> =
                plan.depends[*leaf].iter().map(worth).collect();
            // The record is the nearest field around that read a tag.
            let nearest = around.iter().rev().find_map(|holder| holder.tag);
            let leaf = &mut leaves[*leaf];
            for (one, worth) in leaf.context.before.iter_mut().zip(before) {
                one.bytes = worth.map_or(one.bytes, |worth| worth.2);
                one.at.push(worth.map(|worth| (worth.0, worth.1)));
            }
            leaf.context.streams.push(stream);
            leaf.context.seqs.push(inner);
            leaf.views.push(View {
                file,
                start,
                bytes,
                tag: leaf.tag.as_ref().and(nearest),
            });
        }
        let own = plan.own_stream.get(field).copied().unwrap_or(false);
        let stream = match (own, ends) {
            (true, Some((start, end))) => (start, end.saturating_sub(start)),
            _ => stream,
        };
        around.push(Around {
            end: at + 1 + span.inside as usize,
            tag: None,
            start: ends.map_or(inner, |(start, _)| start),
            stream,
            worth: Vec::new(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_is_worth_what_its_bytes_say_read_as_what_it_is() {
        let bytes = [0xa5, 0x3c];
        assert_eq!(Is::Bytes.value(&bytes), Some(0xa53c));
        assert_eq!(Is::Bytes.value(&bytes[..1]), Some(0xa5));
        let le = Is::Number(Prim::from_name("u2le").unwrap());
        assert_eq!(le.value(&bytes), Some(0x3ca5));
        assert_eq!(le.value(&bytes[..1]), None);
        // Bits, the first of the bytes highest: three bits after four.
        let bits = |taken, width| Is::Bits { taken, width };
        assert_eq!(bits(4, 3).value(&bytes), Some(0b010));
        assert_eq!(bits(0, 4).value(&bytes), Some(0xa));
        assert_eq!(bits(0, 16).value(&bytes), Some(0xa53c));
        assert_eq!(bits(15, 1).value(&bytes), Some(0));
        assert_eq!(bits(13, 1).value(&bytes), Some(1));
        assert_eq!(bits(7, 1).value(&bytes[..1]), Some(1));
        // More bits than the bytes have, and more bytes than a number.
        assert_eq!(bits(6, 3).value(&bytes[..1]), None);
        assert_eq!(Is::Bytes.value(&[0; 9]), None);
        assert_eq!(Is::Bytes.value(&[0xff; 8]), Some(u64::MAX));
        // How many bits a value has.
        assert_eq!((Is::Bytes.width(2), le.width(2)), (16, 16));
        assert_eq!(bits(4, 3).width(2), 3);
    }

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
