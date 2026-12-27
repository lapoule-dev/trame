//! The leaves of a candidate, each with its views: the bytes that it covers
//! at every place where it was found, in every file. A leaf is a field of
//! plain bytes, or a number or bits that a move made of one. With each
//! comes what is around it: the stream that holds each view, where its
//! sequence starts, and what the fields read before it are worth there.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::num::NonZero;
use std::ops::ControlFlow;

use trame_cli::{Engine, Parser, batch};
use trame_core::lower::Reading;
use trame_core::model::{Attr, Extent, Library, Number, Size, Type, What};
use trame_core::plan::{self, Parsed};
use trame_core::prim::{Kind, Order, Prim};
use trame_score::Score;
use trame_score::code::counted_bits;

use crate::shape::{self, Allowed, NoRule, Place, Reach, TAG, cases, has_room, reach, type_at};
use crate::sources::Sources;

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
    /// The sources that the files are of.
    sources: Sources,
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

    /// The sources that the files are of.
    pub fn sources(&self) -> &Sources {
        &self.sources
    }

    /// Of files that are each a source of its own, but for the copies.
    pub fn of(files: &[&[u8]]) -> Sums {
        Sums::of_sources(files, Sources::of(files, &[]))
    }

    /// Of files of these sources.
    pub fn of_sources(files: &[&[u8]], sources: Sources) -> Sums {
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
            sources,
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
    /// How many bytes the fields between it and the leaf take at least.
    pub between: u64,
    /// The bits that the description determines of it already
    /// ([`determined`]): more than none when it sizes something, or has to
    /// be worth something.
    pub determined: f64,
    /// Whether another field than the leaf has as many bytes as it says.
    pub sizes: bool,
    /// The values that it may be worth, when a move said so.
    pub allowed: Option<Allowed>,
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
    /// The bits of its views that the description determines already
    /// ([`determined`]): more than none for a number that says how far
    /// something after it goes.
    pub determined: f64,
    /// Whether it is bits that some of the files have at one place of their
    /// bytes, and others at another. It has no views then, and no move looks
    /// at it: it would be told what one place of the two shows.
    pub two_places: bool,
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
    /// How many fields of bits there are in a row where it is: those next
    /// to it on either side, and itself when it is one.
    pub row: usize,
    /// The fields read before it in its sequence that a size or a case may
    /// depend on, the nearest [`MAX_BEFORE`] at most, in their order.
    pub before: Vec<Before>,
    /// How many bytes the fields after it in its sequence take at least.
    pub after: u64,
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
        let files: BTreeSet<usize> = self.views.iter().map(|view| view.file).collect();
        files.len()
    }

    /// How many sources have one view of it at least.
    pub fn sources(&self, sources: &Sources) -> usize {
        let views = self.views.iter();
        let of: BTreeSet<usize> = views.map(|view| sources.of_file(view.file)).collect();
        of.len()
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

/// What a description determines of each of its fields in the files seen,
/// in bits, by the path of the field: those of which it determines
/// something.
pub type Determined = BTreeMap<String, f64>;

/// What a description determines of its fields, by its score on the files.
pub fn determined(score: &Score) -> Determined {
    let mut all = Determined::new();
    for field in &score.fields {
        if field.determined_bits > 0.0 {
            // Bits are a field of the plan for each place that they may
            // take in their bytes.
            *all.entry(field.path.clone()).or_default() += field.determined_bits;
        }
    }
    all
}

/// Tells the leaves of a description what it determines of them, and of the
/// fields before them. Until it is told, a leaf is taken as one of which
/// nothing is determined: that is so of plain bytes, and of a number that
/// sizes nothing.
pub fn tell(leaves: &mut [Leaf], determined: &Determined) {
    for leaf in leaves {
        let types = leaf.path.rsplit_once('/').map_or("", |(types, _)| types);
        for before in &mut leaf.context.before {
            let path = format!("{types}/{}", before.name);
            before.determined = determined.get(&path).copied().unwrap_or(0.0);
        }
        leaf.determined = determined.get(&leaf.path).copied().unwrap_or(0.0);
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

/// What the bytes of a field of the plan are read as, when it is as one of
/// the three that a move looks at: plain bytes, a whole number without a
/// sign, or bits whose first is the highest of their byte.
fn read_as(reading: &Reading) -> Option<Is> {
    match reading {
        Reading::Bytes(_) => Some(Is::Bytes),
        Reading::Number(prim) => (prim.kind() == Kind::Unsigned).then_some(Is::Number(*prim)),
        Reading::Bits {
            taken,
            width,
            order: Order::Big,
        } => Some(Is::Bits {
            taken: *taken,
            width: *width,
        }),
        Reading::Bits {
            order: Order::Little,
            ..
        }
        | Reading::Structure
        | Reading::Array
        | Reading::Column { .. }
        | Reading::Opaque
        | Reading::Found
        | Reading::Text { .. }
        | Reading::Means(_)
        | Reading::Same
        | Reading::Worth(_)
        | Reading::LeftOut(_) => None,
    }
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
    let is = read_as(reading).filter(|_| untouched)?;
    let same = match &attr.what {
        What::Number(Number::Exact(_)) => matches!(is, Is::Number(_)),
        What::Bits { .. } => matches!(is, Is::Bits { .. }),
        What::Number(Number::Default { .. })
        | What::Magic(_)
        | What::Bytes
        | What::Str { .. }
        | What::User { .. }
        | What::Composite { .. }
        | What::TypeParam(_)
        | What::Switch(_)
        | What::Opaque
        | What::Text(_) => false,
    };
    same.then_some(is)
}

/// Why a description has no leaves on files.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoLeaves {
    /// The description gives no parser: why, in words.
    NoParser(String),
    /// A file is not what the description says: which, among the files.
    NotRead(usize),
    /// The engine gave up on a file: which, and why. It says nothing of
    /// whether the file is what the description says.
    GaveUp(usize, plan::Error),
    /// The description says something that a search has no rule for.
    NoRule(NoRule),
}

impl fmt::Display for NoLeaves {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NoLeaves::NoParser(why) => write!(f, "no parser: {why}"),
            NoLeaves::NotRead(file) => write!(f, "file {file} is not read"),
            NoLeaves::GaveUp(file, why) => write!(f, "the engine gave up on file {file}: {why}"),
            NoLeaves::NoRule(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for NoLeaves {}

/// The leaves of plain bytes of a description, with their views in these
/// files. A file that the description does not read is an error: a
/// candidate reads every file.
///
/// # Errors
///
/// As [`fields`].
pub fn leaves<'f>(
    library: &Library,
    files: &[&'f [u8]],
    threads: NonZero<usize>,
) -> Result<Vec<Leaf<'f>>, NoLeaves> {
    let mut all = fields(library, files, threads)?;
    all.retain(|leaf| leaf.context.is == Is::Bytes);
    Ok(all)
}

/// The leaves of a description, with their views in these files: those of
/// plain bytes, and the numbers and the bits that a move may change. A
/// file that the description does not read is an error.
///
/// # Errors
///
/// When the description gives no parser, when it does not read one of the
/// files, and when an expression of it, or what holds one, is something
/// that a search has no rule for ([`NoRule`]): a field that such an
/// expression names could be changed without the expression following.
pub fn fields<'f>(
    library: &Library,
    files: &[&'f [u8]],
    threads: NonZero<usize>,
) -> Result<Vec<Leaf<'f>>, NoLeaves> {
    // What a search has no rule for is an error here, wherever the
    // description says it, as it is when a move names the fields again: a
    // copy is named, to find it.
    shape::name(&mut library.clone()).map_err(NoLeaves::NoRule)?;
    let no_parser = |error: trame_cli::Error| NoLeaves::NoParser(error.to_string());
    let parser = Parser::new(library, Engine::Reference).map_err(no_parser)?;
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
        let holds =
            shape::structure_of(&attr.what).is_some() || shape::switch_of(&attr.what).is_some();
        let sized = match &attr.extent {
            Some(Extent::Sized { .. }) => true,
            Some(Extent::Terminated(_)) | None => false,
        };
        own_stream[field] = holds && sized;
        let bytes = read_as(&one.reading) == Some(Is::Bytes);
        let plain = reach(attr).filter(|_| bytes);
        let plain = plain.map(|reach| (Is::Bytes, reach));
        let size = |is: Is| match is {
            Is::Number(prim) => prim.size() as u64,
            Is::Bytes | Is::Bits { .. } => 0,
        };
        let made = made(attr, &one.reading, false).map(|is| (is, Reach::Fixed(size(is))));
        let Some((is, reach)) = plain.or(made) else {
            continue;
        };
        let unsigned = |attr: &&Attr| shape::unsigned(&attr.what).is_some();
        let is_tag = |attr: &&Attr| attr.id.as_deref() == Some(TAG);
        let tag = ty.seq[..place.attr].iter().filter(unsigned).find(is_tag);
        let tag = tag.filter(|_| is == Is::Bytes).and_then(|_| {
            let tag = format!("{}/{TAG}", path.rsplit_once('/')?.0);
            let field = paths.iter().position(|path| *path == tag)?;
            match read_as(&lowered.fields.get(field)?.reading)? {
                Is::Number(prim) => Some(Tag { field, prim }),
                Is::Bytes | Is::Bits { .. } => None,
            }
        });
        let sized_by = |name: &str| {
            let name = name.to_string();
            move |other: &Attr| match &other.extent {
                Some(Extent::Sized {
                    size: Size::Bytes(size),
                    ..
                }) => shape::names(size, &name),
                Some(Extent::Sized { .. } | Extent::Terminated(_)) | None => false,
            }
        };
        // The fields before it that a size or a case may depend on.
        let types = path.rsplit_once('/').map_or("", |(types, _)| types);
        let mut before = Vec::new();
        for (at, other) in ty.seq[..place.attr].iter().enumerate() {
            let small = matches!(self::reach(other), Some(Reach::Fixed(1 | 2)));
            let is = |field: &usize| {
                let reading = &lowered.fields[*field].reading;
                let bytes = read_as(reading) == Some(Is::Bytes);
                match bytes && small && other.what == What::Bytes {
                    true => Some(Is::Bytes),
                    false => self::made(other, reading, true),
                }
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
                        between: ty.seq[at + 1..place.attr].iter().map(shape::least).sum(),
                        determined: 0.0,
                        sizes: ty.seq[..place.attr].iter().any(sized_by(name)),
                        allowed: shape::allowed(other),
                        at: Vec::new(),
                    },
                ));
            }
        }
        let more_before = before.len() > MAX_BEFORE;
        let before = before.split_off(before.len().saturating_sub(MAX_BEFORE));
        let on = shape::switch_of(&attr.what).and_then(|switch| shape::a_name(&switch.on));
        let on = on.and_then(|on| before.iter().position(|(_, one)| one.name == on));
        let bits = |attr: &&Attr| shape::is_bits(&attr.what);
        let back = ty.seq[..place.attr].iter().rev().take_while(bits).count();
        let after = match is {
            Is::Bits { .. } => place.attr,
            Is::Bytes | Is::Number(_) => place.attr + 1,
        };
        let row = back + ty.seq[after..].iter().take_while(bits).count();
        let after = ty.seq[place.attr + 1..].iter().map(shape::least).sum();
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
                    row,
                    after,
                    more_before,
                    ..Context::default()
                },
                determined: 0.0,
                two_places: false,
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
        |file| read(file, parser.fields(files[file])),
        |file, parsed| match parsed {
            Ok(parsed) => {
                found(file, files[file], &parsed, &plan, &mut leaves);
                ControlFlow::Continue(())
            }
            Err(why) => {
                unread = Some(why);
                ControlFlow::Break(())
            }
        },
    );
    if let Some(why) = unread {
        return Err(why);
    }
    // Bits are a field of the plan for each place that they may take in
    // their bytes: the leaf is the one that was read. Of bits read at two
    // places the first is kept, without its views: a move would not see
    // them all.
    let mut read = BTreeMap::<String, usize>::new();
    for leaf in leaves.iter().filter(|leaf| !leaf.views.is_empty()) {
        *read.entry(leaf.path.clone()).or_default() += 1;
    }
    let mut told = BTreeSet::new();
    leaves.retain_mut(|leaf| match read.get(&leaf.path) {
        None => true,
        Some(1) => !leaf.views.is_empty(),
        Some(_) => {
            leaf.two_places = true;
            leaf.views.clear();
            told.insert(leaf.path.clone())
        }
    });
    Ok(leaves)
}

/// What an engine found in a file, or why there is nothing.
fn read(file: usize, parsed: Result<Option<Parsed>, plan::Error>) -> Result<Parsed, NoLeaves> {
    match parsed {
        Ok(Some(parsed)) => Ok(parsed),
        Ok(None) => Err(NoLeaves::NotRead(file)),
        Err(why) => Err(NoLeaves::GaveUp(file, why)),
    }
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
    fn an_engine_that_gives_up_is_not_told_as_a_file_that_is_not_read() {
        // A byte, then the same structure again when there is room: as deep
        // as the file is long.
        let again = shape::when_room(Attr::new(shape::user("t0")), 1);
        let nested = |fields| shape::Parts {
            seq: fields,
            types: Vec::new(),
        };
        let byte = shape::number(Prim::from_name("u1").unwrap());
        let deep = nested(vec![shape::named("f0", byte), shape::named("f1", again)]);
        let first = shape::Parts {
            seq: vec![shape::named("f0", Attr::new(shape::user("t0")))],
            types: vec![shape::ty("t0", deep)],
        };
        let library = Library::alone(shape::ty("null", first));
        let (short, long) = ([7; 3], [7; 2 * plan::MAX_DEPTH]);
        let one = NonZero::new(1).unwrap();
        let why = fields(&library, &[&short, &long], one).unwrap_err();
        assert_eq!(why, NoLeaves::GaveUp(1, plan::Error::TooDeep));
        let told = why.to_string();
        assert!(told.starts_with("the engine gave up on file 1: "), "{told}");
        // The bytes of a file that has none are not there: that one is not
        // read.
        let why = fields(&library, &[&short, &[]], one).unwrap_err();
        assert_eq!(why, NoLeaves::NotRead(1));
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
