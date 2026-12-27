//! The scorer: what a description gains on files, in bits, criterion by
//! criterion.
//!
//! A description is a program that, with a message, makes each file again.
//! Its score on files is the size of that message in bits, under a code that
//! a decoder could decode ([`code`]). [`score`] gives the criteria apart: it
//! sums nothing and names no winner.
//!
//! # Possible
//!
//! The message exists when the description reads each file to its last byte
//! and the writer makes the same bytes again. A description of which this is
//! not so has no score: [`score`] says why, with the first file that fails
//! ([`Impossible`]). It is not a bad score.
//!
//! The **null** is a description too: one field of bytes to the end of the
//! file ([`null`]). It is always possible, and what a description gains is
//! the bits of the null minus its own.
//!
//! # The code of the data
//!
//! The decoder runs the description as a reader does, and takes each value
//! from the message when the reader would read it: every size, count,
//! condition and case is known from the values decoded before. For each
//! file, in the order of the files:
//!
//! - its length costs [`code::length_bits`], so that "to the end" is known;
//! - each leaf, in the order of the walk, is paid by the coder of its field
//!   of the plan, which a type used in two places shares:
//!   - a value that the description fixes (`contents`, a `valid` that is an
//!     equality with a constant) costs nothing: the run would have refused
//!     another;
//!   - so does a value that the description gives: a `valid` that is an
//!     equality with an expression of what the decoder knows when it gets
//!     there. That is literals, the fields read before it in the same
//!     sequence, `_io.size` and `_io.pos`, and arithmetic on them. The
//!     decoder works the value out as the run does, and takes nothing from
//!     the message. An expression that names anything else is not looked
//!     into: its field is paid as any other;
//!   - a number costs what [`code::Whole`] says of the bits it reads: an
//!     integer of any width, bits, a float as its bit pattern, each number
//!     of an array found as one field;
//!   - bytes and text cost what [`code::Bytes`] says of each byte;
//! - **each byte of the file is paid once**, by the first leaf of the walk
//!   that covers it. A leaf with a byte that was paid already pays nothing
//!   and teaches its coder nothing ([`Score::repeated_leaves`]);
//! - the bytes that no leaf paid are paid by one coder of bytes, the same
//!   for all of them ([`Score::gaps`]). The bits that no leaf paid in a byte
//!   that bits were read from cost one bit each ([`Score::loose_bits`]);
//! - a leaf whose bytes are not in the file, as those of a stream that was
//!   decoded or made, is not paid: the bytes it was decoded from are
//!   ([`Score::outside_leaves`]);
//! - a leaf whose bytes are not those of a value of its field, as a number
//!   found in more bytes or fewer than its width, numbers in a row whose
//!   bytes do not divide into them, or bits found in fewer bytes than hold
//!   them, pays nothing by itself and
//!   explains nothing: its bytes are left to the coder of the bytes that no
//!   leaf paid ([`Score::unvalued_leaves`]). Nothing is free;
//! - an enumeration names values and claims nothing that the reader checks:
//!   it costs nothing and gains nothing.
//!
//! To confirm, as all that this first version chose:
//!
//! - a field is known to be fixed from its attribute in the model, found by
//!   the path of the field. A `contents` that is one case of a `switch-on`
//!   is not found so, and is paid as bytes;
//! - a `valid` that is a range or a list is not used: the value is paid as
//!   any other;
//! - a field is known to be given from the names of its expression alone:
//!   a field of a type above (`_parent`, `_root`), an instance, a
//!   parameter and the value of a field read before in another sequence
//!   are known to the decoder too, and are not looked for. Nothing checks
//!   that the field named is a value: one that is read many times, or is
//!   a structure, makes the run refuse the file, and the description is
//!   then not possible;
//! - `_io.pos` is where the run is when it checks the value: after the
//!   field, which the decoder knows as it knows the size of the field;
//! - text that ends at a terminator is paid as its bytes are, by the coder
//!   of its field when its span holds the terminator.
//!
//! # Files kept out
//!
//! The files that a search never saw are coded after the files seen, one
//! after the other, by the same coders in the state that the files seen left
//! them, which go on learning ([`Held`]). One that the description does not
//! read is counted, and is no error. The coders are exchangeable, so the
//! bits of these files do not depend on their order.
//!
//! # Threads
//!
//! Files are read and written back side by side
//! ([`trame_cli::batch`]). The coders learn on one thread, in the order of
//! the files: a score is the same whatever the number of threads.

#![forbid(unsafe_code)]

pub mod code;
mod description;
pub mod rules;
pub mod set;

use std::collections::HashMap;
use std::fmt;
use std::num::NonZero;
use std::ops::ControlFlow;

use serde::Serialize;
use trame_cli::{Engine, Making, Parser, Put, batch};
use trame_core::expr::Expr;
use trame_core::lower::{Lowered, Reading};
use trame_core::model::{Attr, Extent, InstanceBody, Library, Size, Type, What, store};
use trame_core::plan::{Parsed, Span};
use trame_core::prim::{Order, Prim};

pub use description::description_bits;
pub use rules::{Unscored, ruled};

/// The files a description is scored on.
#[derive(Clone, Copy, Debug)]
pub struct Files<'a> {
    /// Those that a search sees.
    pub seen: &'a [&'a [u8]],
    /// Those that no search sees.
    pub held: &'a [&'a [u8]],
}

/// The criteria of a description on files, kept apart.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Score {
    /// How many files were seen, and scored.
    pub files: usize,
    /// How many bytes they have.
    pub bytes: u64,
    /// The bits of these files, given the description: their lengths, their
    /// leaves, and what no leaf paid.
    pub data_bits: f64,
    /// The bits of the description itself ([`description_bits`]).
    pub description_bits: f64,
    /// The bits of the same files under the null.
    pub null_bits: f64,
    /// The bytes that a leaf other than plain bytes paid: a number, a
    /// constant, text. Bits count for an eighth each, rounded down.
    pub explained_bytes: u64,
    /// The size of the description as it is stored
    /// ([`trame_core::model::store`]): a real message, which holds the names.
    pub stored_bytes: usize,
    /// The bits of the lengths of the files, which are among `data_bits`
    /// and among `null_bits`.
    pub length_bits: f64,
    /// The bytes that no leaf paid.
    pub gaps: Paid,
    /// The bits that no leaf paid, in bytes that bits were read from.
    pub loose_bits: u64,
    /// The leaves found with a byte that was paid already: they paid
    /// nothing.
    pub repeated_leaves: u64,
    /// The leaves found whose bytes are not in the file: they paid nothing.
    pub outside_leaves: u64,
    /// The leaves found whose bytes are not those of a value of their field:
    /// a number in more bytes or fewer than its width, numbers in a row
    /// whose bytes do not divide into them, bits in fewer bytes than hold
    /// them. They explain nothing, and their
    /// bytes are paid among those that no leaf paid ([`Score::gaps`]).
    pub unvalued_leaves: u64,
    /// The files kept out.
    pub held: Held,
    /// Each field of the plan, in the order of the plan.
    pub fields: Vec<Field>,
}

/// What some bytes took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Paid {
    pub bytes: u64,
    pub bits: f64,
    /// The bits that the null gave the same bytes.
    pub null_bits: f64,
}

/// What the files kept out took, coded after the files seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Held {
    pub files: usize,
    /// How many the description reads, and the writer makes again.
    pub possible: usize,
    /// How many bytes those have.
    pub bytes: u64,
    /// Their bits, given the description.
    pub bits: f64,
    /// The bits of the same files under the null.
    pub null_bits: f64,
}

/// What a field of the plan took in the files seen.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Field {
    /// The type that holds it and its name: `first::nested/name`.
    pub path: String,
    /// What it is: `structure`, `array`, `constant`, `bytes`, `text`, the
    /// name of a number.
    pub what: String,
    /// How many times it was found.
    pub found: u64,
    /// The bytes that it paid.
    pub bytes: u64,
    /// Their bits.
    pub bits: f64,
    /// The bits that the null gave the same bytes.
    pub null_bits: f64,
}

/// Bytes of a file that were paid together: by a leaf, or as a run that no
/// leaf paid.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Leaf {
    /// Where its bytes start in the file, and where they end.
    pub start: u64,
    pub end: u64,
    /// The path of its field, as [`Field::path`]: empty for bytes that no
    /// leaf paid.
    pub path: String,
    /// What it is, as [`Field::what`], or `gap` for bytes that no leaf paid.
    pub what: String,
    pub bits: f64,
}

/// Why a description has no score on files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Impossible {
    /// The first file that fails, by its place among the files seen. None
    /// when the description gives no parser.
    pub file: Option<usize>,
    pub why: Why,
}

/// Why a file has no message, or a description no parser.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub enum Why {
    /// The description gives no parser.
    NoParser(String),
    /// The file is not what the description says.
    NotRead {
        /// The furthest byte reached.
        at: usize,
        /// The field being read there.
        field: String,
        /// What could not go on, without the bytes that were found there.
        reason: String,
    },
    /// The engine gave up on the file.
    GaveUp(String),
    /// The description reads less than the file.
    Short { read: usize, of: usize },
    /// The writer does not make the file from its values.
    NotMade(String),
    /// The writer makes other bytes.
    OtherBytes,
}

impl fmt::Display for Why {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Why::NoParser(why) => write!(f, "no parser: {why}"),
            Why::NotRead { at, field, reason } if field.is_empty() => {
                write!(f, "not read: at byte {at}: {reason}")
            }
            Why::NotRead { at, field, reason } => {
                write!(f, "not read: at byte {at}, in {field}: {reason}")
            }
            Why::GaveUp(why) => write!(f, "the engine gave up: {why}"),
            Why::Short { read, of } => write!(f, "{read} bytes read of {of}"),
            Why::NotMade(why) => write!(f, "not made again: {why}"),
            Why::OtherBytes => f.write_str("made again with other bytes"),
        }
    }
}

impl fmt::Display for Impossible {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.file {
            Some(file) => write!(f, "file {file}: {}", self.why),
            None => self.why.fmt(f),
        }
    }
}

impl std::error::Error for Impossible {}

/// The score of a description over the files seen that it reads, for a
/// baseline.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Partial {
    /// Over the files seen that are read and made again: [`Score::files`]
    /// says how many.
    pub score: Score,
    /// The files seen that are not, in their order, each with why. When the
    /// description gives no parser, that alone.
    pub not_read: Vec<Impossible>,
}

/// The null: one field of bytes to the end of the file.
pub fn null() -> Library {
    let bytes = Attr {
        id: Some("bytes".into()),
        extent: Some(Extent::Sized {
            size: Size::ToEnd,
            terminator: None,
            pad_right: None,
        }),
        ..Attr::new(What::Bytes)
    };
    Library::alone(Type {
        id: "null".into(),
        seq: vec![bytes],
        ..Type::default()
    })
}

/// The score of a description on files, or why it has none: it is not
/// possible on the files seen.
pub fn score(library: &Library, files: &Files) -> Result<Score, Impossible> {
    score_on(library, files, batch::cores())
}

/// [`score`], with files read on so many threads at most. The score is the
/// same on any number.
pub fn score_on(
    library: &Library,
    files: &Files,
    threads: NonZero<usize>,
) -> Result<Score, Impossible> {
    let parser = parser(library)?;
    let mut partial = scored(&parser, library, files, threads, true);
    match partial.not_read.pop() {
        Some(first) => Err(first),
        None => Ok(partial.score),
    }
}

/// What paid the bytes of one file: each leaf that paid, in the order of
/// the walk, then each run of bytes that no leaf paid, with the bits that it
/// takes when the file is the first to be coded, as the first file seen is.
/// The length of the file is not among them.
pub fn leaves(library: &Library, file: &[u8]) -> Result<Vec<Leaf>, Impossible> {
    told(&parser(library)?, library, file)
}

/// [`leaves`], for a description that a parser was made of already, as one
/// that was read from a file is.
pub fn leaves_parser(parser: &Parser, file: &[u8]) -> Result<Vec<Leaf>, Impossible> {
    match parser.library() {
        Some(library) => told(parser, library, file),
        None => {
            let why = Why::NoParser("the description of the parser cannot be read".into());
            Err(Impossible { file: None, why })
        }
    }
}

fn told(parser: &Parser, library: &Library, file: &[u8]) -> Result<Vec<Leaf>, Impossible> {
    let parsed = possible(parser, file).map_err(|why| Impossible { file: Some(0), why })?;
    let lowered = parser.lowered();
    let mut coding = Coding::new(lowered, library);
    coding.told = Some(Vec::new());
    coding.file(file, &parsed, &mut Counts::new(lowered.fields.len()));
    let leaf = |told: Told| Leaf {
        start: told.start as u64,
        end: told.end as u64,
        path: told
            .field
            .map_or_else(String::new, |field| lowered.plan.fields[field].clone()),
        what: told
            .field
            .map_or_else(|| "gap".into(), |field| coding.kinds.name(field)),
        bits: told.bits,
    };
    Ok(coding
        .told
        .take()
        .unwrap_or_default()
        .into_iter()
        .map(leaf)
        .collect())
}

/// For a baseline only: the score of a description over the files seen
/// that it reads, with which files it does not read and why. A search never
/// calls it.
pub fn score_where_read(library: &Library, files: &Files) -> Partial {
    match parser(library) {
        Ok(parser) => scored(&parser, library, files, batch::cores(), false),
        Err(why) => no_parser(library, why),
    }
}

/// [`score_where_read`], for a description that a parser was made of
/// already, as one that was read from a file is: the parser reads the files,
/// with the engine that it has.
pub fn score_parser(parser: &Parser, files: &Files) -> Partial {
    match parser.library() {
        Some(library) => scored(parser, library, files, batch::cores(), false),
        None => {
            let why = Why::NoParser("the description of the parser cannot be read".into());
            no_parser(&Library::default(), Impossible { file: None, why })
        }
    }
}

/// What is said of a description that gives no parser: a score over no
/// file.
fn no_parser(library: &Library, why: Impossible) -> Partial {
    let nothing = Kinds {
        kinds: Vec::new(),
        fixed: Vec::new(),
    };
    Partial {
        score: Counts::new(0).score(&[], library, &nothing, Held::default()),
        not_read: vec![why],
    }
}

/// The parser that reads the files for a score: the reference engine, as a
/// description is run once on each file.
fn parser(library: &Library) -> Result<Parser, Impossible> {
    Parser::new(library, Engine::Reference).map_err(|error| Impossible {
        file: None,
        why: Why::NoParser(error.to_string()),
    })
}

/// The fields of a file that the description reads to its last byte and
/// that the writer makes again, or why it has none.
fn possible(parser: &Parser, input: &[u8]) -> Result<Parsed, Why> {
    let parsed = parser.fields(input);
    let parsed = parsed.map_err(|error| Why::GaveUp(error.to_string()))?;
    let Some(parsed) = parsed else {
        return Err(not_read(parser, input));
    };
    if parsed.end != input.len() {
        return Err(Why::Short {
            read: parsed.end,
            of: input.len(),
        });
    }
    let values = parser.values(input, &parsed);
    let values = values.map_err(|error| Why::NotMade(error.to_string()))?;
    let data = Put::from(values.contents.root());
    drop(values);
    let rest = parser.rest(input, &parsed);
    let rest = rest.map_err(|why| Why::NotMade(why.to_string()))?;
    let how = Making {
        rest: Some(&rest),
        adjust: false,
    };
    let made = parser.make_with(&data, &how);
    let made = made.map_err(|why| Why::NotMade(why.to_string()))?;
    match made.bytes == input {
        true => Ok(parsed),
        false => Err(Why::OtherBytes),
    }
}

/// Why a file is not what the description says. What the engine found
/// there is left out: no byte of a file is told.
fn not_read(parser: &Parser, input: &[u8]) -> Why {
    let unknown = || Why::NotRead {
        at: 0,
        field: String::new(),
        reason: "not what the description says".into(),
    };
    let Ok(Some(why)) = parser.explain(input) else {
        return unknown();
    };
    let Some(first) = why.tries.first() else {
        return unknown();
    };
    let reason = first.reason.split(", found ").next().unwrap_or_default();
    Why::NotRead {
        at: why.at,
        field: first.field.clone(),
        reason: reason.to_string(),
    }
}

/// The score over the files seen that are possible. With `all`, it stops at
/// the first that is not, which is then the only one told.
fn scored(
    parser: &Parser,
    library: &Library,
    files: &Files,
    threads: NonZero<usize>,
    all: bool,
) -> Partial {
    let lowered = parser.lowered();
    let mut coding = Coding::new(lowered, library);
    let mut seen = Counts::new(lowered.fields.len());
    let mut not_read = Vec::new();
    batch::in_order(
        files.seen.len(),
        threads,
        |file| possible(parser, files.seen[file]),
        |file, read| match read {
            Ok(parsed) => {
                coding.file(files.seen[file], &parsed, &mut seen);
                ControlFlow::Continue(())
            }
            Err(why) => {
                let file = Some(file);
                not_read.push(Impossible { file, why });
                match all {
                    true => ControlFlow::Break(()),
                    false => ControlFlow::Continue(()),
                }
            }
        },
    );
    let mut held = Counts::new(lowered.fields.len());
    // Nothing is said of the files kept out by a description that is not
    // possible on the files seen.
    if !(all && !not_read.is_empty()) {
        batch::in_order(
            files.held.len(),
            threads,
            |file| possible(parser, files.held[file]).ok(),
            |file, read| {
                if let Some(parsed) = read {
                    coding.file(files.held[file], &parsed, &mut held);
                }
                ControlFlow::Continue(())
            },
        );
    }
    let held = Held {
        files: files.held.len(),
        possible: held.files,
        bytes: held.bytes,
        bits: held.bits,
        null_bits: held.null_bits,
    };
    Partial {
        score: seen.score(&lowered.plan.fields, library, &coding.kinds, held),
        not_read,
    }
}

/// What a field of the plan is to the code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// It has no bytes of its own, as a structure and an array, which hold
    /// those of others: it pays nothing.
    Nothing,
    Structure,
    Array,
    Number(Prim),
    Bits {
        taken: u8,
        width: u8,
        order: Order,
    },
    /// Numbers that follow one another, each paid as the field `each`.
    Column {
        of: Prim,
        each: u32,
    },
    /// Bytes of which nothing more is said.
    Bytes,
    Text,
    /// Text that is a leaf only when it holds no field.
    Means,
}

/// What a leaf is worth to the code: what pays it.
enum Worth {
    /// The description fixes it: it costs nothing.
    Fixed,
    /// A value of so many bits.
    Whole(u32, u64),
    /// Values of so many bits each, paid as another field.
    Wholes(usize, u32, Vec<u64>),
    Bytes,
}

/// The coders, in the state that the files coded so far left them.
struct Coding {
    kinds: Kinds,
    /// The coders of whole values, made when they first pay: one for a
    /// field of the plan and a width. A coder is so never given a value of
    /// another width than its own, whatever the plan says of a field.
    wholes: HashMap<(usize, u32), code::Whole>,
    /// The coders of bytes, one for each field of the plan, made when they
    /// first pay. They are apart from those of whole values: bytes are
    /// never given to a coder of values, nor a value to a coder of bytes.
    bytes: Vec<Option<Box<code::Bytes>>>,
    /// What pays the bytes that no leaf paid.
    gap: code::Bytes,
    null: code::Bytes,
    /// For the file being coded: what the null gave the bytes before each.
    before: Vec<f64>,
    /// For the file being coded: the bits of each byte that are paid.
    paid: Vec<u8>,
    /// What paid, when it is asked for: each leaf, then each run of bytes
    /// that no leaf paid.
    told: Option<Vec<Told>>,
}

/// Bytes that were paid together.
struct Told {
    start: usize,
    end: usize,
    /// The field that paid them: none for bytes that no leaf paid.
    field: Option<usize>,
    bits: f64,
}

/// What files took, field by field and in all.
struct Counts {
    files: usize,
    bytes: u64,
    bits: f64,
    null_bits: f64,
    length_bits: f64,
    explained_bits: u64,
    gaps: Paid,
    loose_bits: u64,
    repeated: u64,
    outside: u64,
    unvalued: u64,
    fields: Vec<Tally>,
}

#[derive(Clone, Copy, Default)]
struct Tally {
    found: u64,
    /// The bits it paid for: eight for a byte.
    read_bits: u64,
    bits: f64,
    null_bits: f64,
}

impl Counts {
    fn new(fields: usize) -> Counts {
        Counts {
            files: 0,
            bytes: 0,
            bits: 0.0,
            null_bits: 0.0,
            length_bits: 0.0,
            explained_bits: 0,
            gaps: Paid::default(),
            loose_bits: 0,
            repeated: 0,
            outside: 0,
            unvalued: 0,
            fields: vec![Tally::default(); fields],
        }
    }

    /// The score that these counts are, of a description whose plan has
    /// these fields.
    fn score(self, paths: &[String], library: &Library, kinds: &Kinds, held: Held) -> Score {
        let field = |(index, tally): (usize, &Tally)| Field {
            path: paths[index].clone(),
            what: kinds.name(index),
            found: tally.found,
            bytes: tally.read_bits / 8,
            bits: tally.bits,
            null_bits: tally.null_bits,
        };
        Score {
            files: self.files,
            bytes: self.bytes,
            data_bits: self.bits,
            description_bits: description_bits(library),
            null_bits: self.null_bits,
            explained_bytes: self.explained_bits / 8,
            stored_bytes: store::to_bytes(library).len(),
            length_bits: self.length_bits,
            gaps: self.gaps,
            loose_bits: self.loose_bits,
            repeated_leaves: self.repeated,
            outside_leaves: self.outside,
            unvalued_leaves: self.unvalued,
            held,
            fields: self.fields.iter().enumerate().map(field).collect(),
        }
    }
}

/// What each field of a plan is to the code, and whether it is fixed.
struct Kinds {
    kinds: Vec<Kind>,
    /// Whether the description fixes the value of each field.
    fixed: Vec<bool>,
}

impl Kinds {
    /// What a field is, in a word.
    fn name(&self, field: usize) -> String {
        if self.fixed[field] {
            return "constant".into();
        }
        match self.kinds[field] {
            Kind::Number(prim) => prim.name().into(),
            Kind::Bits { width, .. } => format!("b{width}"),
            Kind::Column { of, .. } => format!("array of {}", of.name()),
            Kind::Bytes => "bytes".into(),
            Kind::Text | Kind::Means => "text".into(),
            Kind::Structure => "structure".into(),
            Kind::Array => "array".into(),
            Kind::Nothing => "nothing".into(),
        }
    }
}

fn kinds(lowered: &Lowered, library: &Library) -> Kinds {
    let kind = |reading: &Reading| match reading {
        Reading::Number(prim) => Kind::Number(*prim),
        Reading::Bits {
            taken,
            width,
            order,
        } => Kind::Bits {
            taken: *taken,
            width: *width,
            order: *order,
        },
        Reading::Column { of, each } => Kind::Column {
            of: *of,
            each: *each,
        },
        // What was found of a type that is not defined, and the structure
        // that an instance is, are bytes that were made.
        Reading::Bytes(_) | Reading::Found | Reading::Same => Kind::Bytes,
        Reading::Text { .. } => Kind::Text,
        Reading::Means(_) => Kind::Means,
        Reading::Structure => Kind::Structure,
        Reading::Array => Kind::Array,
        Reading::Opaque | Reading::Worth(_) | Reading::LeftOut(_) => Kind::Nothing,
    };
    let kinds: Vec<Kind> = lowered
        .fields
        .iter()
        .map(|one| kind(&one.reading))
        .collect();
    let fixed = |(index, at): (usize, &String)| {
        attr_at(library, at).is_some_and(|(attr, before)| is_fixed(attr, before, kinds[index]))
    };
    Kinds {
        fixed: lowered.plan.fields.iter().enumerate().map(fixed).collect(),
        kinds,
    }
}

/// The attribute that a field of a plan is read for, by the path of the
/// field: `first::nested/name`, and the attributes that are read before it
/// in its sequence: none for an instance. An attribute without a name is
/// `_unnamed` and its place.
fn attr_at<'a>(library: &'a Library, at: &str) -> Option<(&'a Attr, &'a [Attr])> {
    let (types, name) = at.rsplit_once('/')?;
    let mut types = types.split("::");
    let first = types.next()?;
    let mut ty: &Type = library.roots.iter().find(|root| root.id == first)?;
    for id in types {
        ty = ty.types.iter().find(|one| one.id == id)?;
    }
    let in_seq = |place: usize| Some((ty.seq.get(place)?, ty.seq.get(..place)?));
    let named = ty
        .seq
        .iter()
        .position(|attr| attr.id.as_deref() == Some(name));
    let placed = || {
        let place: usize = name.strip_prefix("_unnamed")?.parse().ok()?;
        ty.seq.get(place).filter(|attr| attr.id.is_none())?;
        Some(place)
    };
    let instance = || {
        let one = ty.instances.iter().find(|one| one.id == name)?;
        match &one.body {
            InstanceBody::Read { attr, .. } => Some((&**attr, &ty.seq[..0])),
            InstanceBody::Value { .. } => None,
        }
    };
    named.or_else(placed).and_then(in_seq).or_else(instance)
}

/// Whether an attribute fixes the value of the field that is read for it
/// this way, or gives it: the run refuses any other. `before` are the
/// attributes that are read before it in its sequence.
fn is_fixed(attr: &Attr, before: &[Attr], kind: Kind) -> bool {
    /// Whether the decoder knows what an expression is worth when it gets
    /// to the field: it is made of literals, of the fields read before in
    /// the same sequence, of the size of the stream and of the place in
    /// it, and of arithmetic on them.
    fn known(expr: &Expr, before: &[Attr]) -> bool {
        match expr {
            Expr::Int(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) | Expr::EnumLit { .. } => {
                true
            }
            Expr::Name(name) => before.iter().any(|attr| attr.id.as_ref() == Some(name)),
            Expr::Member(of, name) => {
                matches!(&**of, Expr::Name(io) if io == "_io") && (name == "size" || name == "pos")
            }
            Expr::Array(_) | Expr::Unary(..) | Expr::Binary(..) => {
                expr.parts().into_iter().all(|part| known(part, before))
            }
            _ => false,
        }
    }
    let is_leaf = !matches!(
        kind,
        Kind::Nothing | Kind::Structure | Kind::Array | Kind::Column { .. }
    );
    let equal = attr.valid.as_ref().and_then(|valid| valid.eq.as_ref());
    let given = equal.is_some_and(|equal| known(equal, before));
    is_leaf && (matches!(attr.what, What::Magic(_)) || given)
}

/// The bits of a field of bits among those of its bytes, as a number: the
/// bytes are one number, the first one highest when the order is big and
/// lowest when it is little.
fn bits_of(bytes: &[u8], taken: u8, width: u8, order: Order) -> u64 {
    let reach = usize::from(taken) + usize::from(width);
    let join = |word: u128, byte: &u8| (word << 8) | u128::from(*byte);
    let (word, down) = match order {
        Order::Big => (
            bytes.iter().fold(0, join),
            (8 * bytes.len()).saturating_sub(reach),
        ),
        Order::Little => (bytes.iter().rev().fold(0, join), usize::from(taken)),
    };
    (word >> down.min(127)) as u64 & (u64::MAX >> (64 - u32::from(width.clamp(1, 64))))
}

/// Which bits of the byte at `place` of its bytes a field of bits takes.
fn mask_of(place: usize, taken: u8, width: u8, order: Order) -> u8 {
    let (first, end) = (usize::from(taken), usize::from(taken) + usize::from(width));
    let mut mask = 0;
    for bit in 0..8 {
        let at = 8 * place + bit;
        if first <= at && at < end {
            mask |= match order {
                Order::Big => 0x80 >> bit,
                Order::Little => 1 << bit,
            };
        }
    }
    mask
}

impl Coding {
    fn new(lowered: &Lowered, library: &Library) -> Coding {
        Coding::of(kinds(lowered, library))
    }

    /// The coders of fields that are these to the code, when nothing was
    /// coded yet.
    fn of(kinds: Kinds) -> Coding {
        Coding {
            wholes: HashMap::new(),
            bytes: kinds.kinds.iter().map(|_| None).collect(),
            kinds,
            gap: code::Bytes::new(),
            null: code::Bytes::new(),
            before: Vec::new(),
            paid: Vec::new(),
            told: None,
        }
    }

    /// Codes one file, and adds what it took.
    fn file(&mut self, input: &[u8], parsed: &Parsed, to: &mut Counts) {
        let length = code::length_bits(input.len() as u64);
        self.before.clear();
        self.before.push(0.0);
        let mut sum = 0.0;
        for byte in input {
            sum += self.null.take(*byte);
            self.before.push(sum);
        }
        self.paid.clear();
        self.paid.resize(input.len(), 0);
        let mut bits = 0.0;
        for span in &parsed.spans {
            bits += self.leaf(input, span, to);
        }
        // What no leaf paid, in the order of the file.
        for (at, byte) in input.iter().enumerate() {
            let null = self.before[at + 1] - self.before[at];
            match self.paid[at] {
                0 => {
                    let cost = self.gap.take(*byte);
                    bits += cost;
                    to.gaps.bytes += 1;
                    to.gaps.bits += cost;
                    to.gaps.null_bits += null;
                    if let Some(told) = &mut self.told {
                        match told.last_mut() {
                            Some(run) if run.field.is_none() && run.end == at => {
                                run.end += 1;
                                run.bits += cost;
                            }
                            _ => told.push(Told {
                                start: at,
                                end: at + 1,
                                field: None,
                                bits: cost,
                            }),
                        }
                    }
                }
                0xff => {}
                paid => {
                    let loose = u64::from(paid.count_zeros());
                    bits += loose as f64;
                    to.loose_bits += loose;
                }
            }
        }
        to.files += 1;
        to.bytes += input.len() as u64;
        to.length_bits += length;
        to.bits += length + bits;
        to.null_bits += length + sum;
    }

    /// What a field found in a file pays, when it is a leaf.
    fn leaf(&mut self, input: &[u8], span: &Span, to: &mut Counts) -> f64 {
        let field = span.field as usize;
        let kind = match self.kinds.kinds.get(field) {
            None | Some(Kind::Nothing | Kind::Structure | Kind::Array) => {
                return self.found(field, to);
            }
            Some(Kind::Means) if span.inside != 0 => return self.found(field, to),
            Some(kind) => *kind,
        };
        self.found(field, to);
        let (Ok(start), Ok(end)) = (usize::try_from(span.start), usize::try_from(span.end)) else {
            to.outside += 1;
            return 0.0;
        };
        if end > input.len() || start > end {
            to.outside += 1;
            return 0.0;
        }
        let bytes = &input[start..end];
        let mask = |place: usize| match kind {
            Kind::Bits {
                taken,
                width,
                order,
            } => mask_of(place, taken, width, order),
            _ => 0xff,
        };
        let paid = &mut self.paid[start..end];
        if (0..bytes.len()).any(|place| paid[place] & mask(place) != 0) {
            to.repeated += 1;
            return 0.0;
        }
        // What the leaf is worth, when its bytes are those of a value of
        // its field. When they are not, they are left as they are: the
        // coder of the bytes that no leaf paid pays them.
        let fixed = self.kinds.fixed[field];
        let worth = match kind {
            _ if fixed => Some(Worth::Fixed),
            Kind::Number(prim) => {
                let value = prim.read(bytes).filter(|_| bytes.len() == prim.size());
                value.map(|value| Worth::Whole(8 * prim.size() as u32, value))
            }
            Kind::Bits {
                taken,
                width,
                order,
            } => {
                // Bytes that do not hold all its bits give it no value.
                let held = 8 * bytes.len() >= usize::from(taken) + usize::from(width);
                let value = held.then(|| bits_of(bytes, taken, width, order));
                value.map(|value| Worth::Whole(u32::from(width), value))
            }
            Kind::Column { of, each } => {
                // What is left after the last whole number is too short to
                // be read: the leaf then has no value.
                let numbers = bytes.chunks(of.size().max(1));
                let values: Option<Vec<u64>> = numbers.map(|number| of.read(number)).collect();
                values.map(|values| Worth::Wholes(each as usize, 8 * of.size() as u32, values))
            }
            Kind::Bytes
            | Kind::Text
            | Kind::Means
            | Kind::Nothing
            | Kind::Structure
            | Kind::Array => Some(Worth::Bytes),
        };
        let Some(worth) = worth else {
            to.unvalued += 1;
            return 0.0;
        };
        let (mut read_bits, mut null) = (0, 0.0);
        for (place, paid) in paid.iter_mut().enumerate() {
            let mask = mask(place);
            *paid |= mask;
            let share = f64::from(mask.count_ones()) / 8.0;
            read_bits += u64::from(mask.count_ones());
            null += share * (self.before[start + place + 1] - self.before[start + place]);
        }
        let wholes = &mut self.wholes;
        let mut whole = |field: usize, width: u32, value: u64| {
            let coder = wholes.entry((field, width));
            coder.or_insert_with(|| code::Whole::new(width)).take(value)
        };
        let bits = match worth {
            Worth::Fixed => 0.0,
            Worth::Whole(width, value) => whole(field, width, value),
            Worth::Wholes(each, width, values) => {
                let each = values.iter().map(|value| whole(each, width, *value));
                each.sum()
            }
            Worth::Bytes => self.bytes[field].get_or_insert_default().take_all(bytes),
        };
        if fixed || kind != Kind::Bytes {
            to.explained_bits += read_bits;
        }
        if let Some(tally) = to.fields.get_mut(field) {
            tally.read_bits += read_bits;
            tally.bits += bits;
            tally.null_bits += null;
        }
        if let Some(told) = &mut self.told {
            told.push(Told {
                start,
                end,
                field: Some(field),
                bits,
            });
        }
        bits
    }

    /// Counts a field that was found, and pays nothing.
    fn found(&self, field: usize, to: &mut Counts) -> f64 {
        if let Some(tally) = to.fields.get_mut(field) {
            tally.found += 1;
        }
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the code takes for one file in which these fields were found,
    /// each given as its field of the plan and where its bytes are.
    fn coded(kinds: Vec<Kind>, input: &[u8], found: &[(u32, u64, u64)]) -> Counts {
        let fixed = vec![false; kinds.len()];
        let mut counts = Counts::new(kinds.len());
        let span = |(field, start, end): &(u32, u64, u64)| Span {
            start: *start,
            end: *end,
            field: *field,
            inside: 0,
        };
        let parsed = Parsed {
            end: input.len(),
            spans: found.iter().map(span).collect(),
            streams: Vec::new(),
        };
        Coding::of(Kinds { kinds, fixed }).file(input, &parsed, &mut counts);
        counts
    }

    fn prim(name: &str) -> Prim {
        Prim::from_name(name).unwrap()
    }

    #[track_caller]
    fn close(one: f64, other: f64) {
        assert!(
            (one - other).abs() <= 1e-9 * one.abs().max(1.0),
            "{one} and {other}"
        );
    }

    /// What bytes cost a coder of bytes that has seen nothing.
    fn bytes_bits(bytes: &[u8]) -> f64 {
        code::Bytes::new().take_all(bytes)
    }

    #[test]
    fn a_number_found_in_bytes_that_are_not_of_its_width_is_not_free() {
        // Three bytes, then one, where a number of two bytes is read.
        for (input, end) in [(&b"abcd"[..], 3), (b"abcd", 1)] {
            let counts = coded(vec![Kind::Number(prim("u2be"))], input, &[(0, 0, end)]);
            assert_eq!((counts.unvalued, counts.explained_bits), (1, 0));
            assert_eq!((counts.fields[0].found, counts.fields[0].read_bits), (1, 0));
            // Its bytes are paid with those that no leaf reads.
            assert_eq!(counts.gaps.bytes, 4);
            close(counts.bits, counts.length_bits + bytes_bits(input));
        }
        // In two bytes it is a value, which its coder pays.
        let counts = coded(vec![Kind::Number(prim("u2be"))], b"abcd", &[(0, 0, 2)]);
        assert_eq!(
            (counts.unvalued, counts.explained_bits, counts.gaps.bytes),
            (0, 16, 2)
        );
        let value = code::Whole::new(16).take(0x6162);
        close(counts.bits, counts.length_bits + value + bytes_bits(b"cd"));
    }

    #[test]
    fn numbers_in_a_row_whose_bytes_do_not_divide_into_them_are_not_free() {
        let column = Kind::Column {
            of: prim("u2be"),
            each: 1,
        };
        let kinds = vec![column, Kind::Number(prim("u2be"))];
        let counts = coded(kinds.clone(), b"abcde", &[(0, 0, 5)]);
        assert_eq!(
            (counts.unvalued, counts.explained_bits, counts.gaps.bytes),
            (1, 0, 5)
        );
        close(counts.bits, counts.length_bits + bytes_bits(b"abcde"));
        let counts = coded(kinds, b"abcde", &[(0, 0, 4)]);
        assert_eq!(
            (counts.unvalued, counts.explained_bits, counts.gaps.bytes),
            (0, 32, 1)
        );
        let mut coder = code::Whole::new(16);
        let values = coder.take(0x6162) + coder.take(0x6364);
        close(counts.bits, counts.length_bits + values + bytes_bits(b"e"));
    }

    #[test]
    fn bits_found_in_fewer_bytes_than_hold_them_are_not_free() {
        let bits = Kind::Bits {
            taken: 4,
            width: 8,
            order: Order::Big,
        };
        let counts = coded(vec![bits], b"ab", &[(0, 0, 1)]);
        assert_eq!(
            (counts.unvalued, counts.explained_bits, counts.gaps.bytes),
            (1, 0, 2)
        );
        close(counts.bits, counts.length_bits + bytes_bits(b"ab"));
    }

    #[test]
    fn a_field_that_is_paid_as_values_and_as_bytes_has_a_coder_for_each() {
        // The numbers of a row are paid as a field that is itself bytes.
        let column = Kind::Column {
            of: prim("u1"),
            each: 1,
        };
        let found = [(0, 0, 2), (1, 2, 4)];
        let counts = coded(vec![column, Kind::Bytes], b"aabb", &found);
        let mut coder = code::Whole::new(8);
        let values = coder.take(0x61) + coder.take(0x61);
        close(counts.bits, counts.length_bits + values + bytes_bits(b"bb"));
        assert_eq!((counts.unvalued, counts.gaps.bytes), (0, 0));
    }

    #[test]
    fn a_field_that_is_paid_as_values_of_two_widths_has_a_coder_for_each() {
        // The numbers of a row are paid as a field that is a wider number.
        let column = Kind::Column {
            of: prim("u1"),
            each: 1,
        };
        let found = [(0, 0, 2), (1, 2, 4)];
        let counts = coded(vec![column, Kind::Number(prim("u2be"))], b"aabb", &found);
        let mut narrow = code::Whole::new(8);
        let values = narrow.take(0x61) + narrow.take(0x61);
        let wide = code::Whole::new(16).take(0x6262);
        close(counts.bits, counts.length_bits + values + wide);
    }
}
