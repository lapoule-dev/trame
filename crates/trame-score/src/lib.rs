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
//! # No score
//!
//! A description that says something for which the scorer has no rule has
//! no score either, whatever the files: [`Unscored`] names what, and the
//! field where it stands. It is not an impossible description, and it is
//! not paid as bytes of which nothing is said: the scorer stops. [`rules`]
//! holds what has a rule, and why.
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
//!   - a value that the description fixes (`contents`) costs nothing: the
//!     run would have refused another;
//!   - so does a value that the description gives: a `valid` that is an
//!     equality with what the decoder knows when it gets there
//!     ([`rules`]). The decoder works the value out as the run does, and
//!     takes nothing from the message;
//!   - a number costs what [`code::Whole`] says of the bits it reads: an
//!     integer of any width, bits, a float as its bit pattern, each number
//!     of an array found as one field;
//!   - bytes cost what [`code::Bytes`] says of each byte;
//!   - where the description says something whose end, or whose choice, the
//!     bytes themselves tell (text, a terminator, a repeat of as many as are
//!     there), each byte that the run looks at costs what [`code::Among`]
//!     says of it among those that may come next ([`rules`]), and a leaf
//!     costs its bytes;
//! - **each byte of the file is paid once**, by the first leaf of the walk
//!   that covers it. A leaf with a byte that was paid already pays nothing
//!   and teaches its coder nothing ([`Score::repeated_leaves`]);
//! - the bytes that no leaf paid are paid by one coder of bytes, the same
//!   for all of them ([`Score::gaps`]), but for those that the run looked
//!   at, as a separator: each costs what may come next there. The bits that
//!   no leaf paid in a byte that bits were read from cost one bit each, or
//!   their share of the byte when the run looked at it
//!   ([`Score::loose_bits`]);
//! - a leaf whose bytes are not in the file, as those of a stream that was
//!   decoded or made, is not paid: the bytes it was decoded from are
//!   ([`Score::outside_leaves`]);
//! - a leaf whose bytes are not those of a value of its field, as a number
//!   found in more bytes or fewer than its width, numbers in a row whose
//!   bytes do not divide into them, or bits found in fewer bytes than hold
//!   them, pays nothing by itself and
//!   explains nothing: its bytes are left to the coder of the bytes that no
//!   leaf paid ([`Score::unvalued_leaves`]). Nothing is free.
//!
//! To confirm, as all that this version chose:
//!
//! - the decoder is taken to read a byte from the message when a leaf first
//!   reads it, whatever the order of the leaves in the file: what a
//!   sequence of bytes costs a coder does not depend on its order;
//! - `_io.pos` is where the run is when it checks the value: after the
//!   field, which the decoder knows as it knows the size of the field.
//!
//! # The code of what the description allows
//!
//! The coders above learn from file to file what a description does not
//! say: a field that is the same in 2000 files costs a few bits in all,
//! whether the description says that it is a constant or not. The
//! compression is real, and nothing in it credits the description that
//! says the rule.
//!
//! A second code stands beside the first and learns nothing from the
//! files ([`Structure`]). Each value is coded among the values that the
//! description allows where it stands, all as likely:
//!
//! - a value that the description fixes or gives costs nothing;
//! - a number costs the bits that it reads, and so do bits. One of which a
//!   `valid` allows some values only is one of these ([`rules`]), and one
//!   that says how far what follows it goes is one of those that fit in what
//!   is left of its stream ([`fit`]);
//! - bytes cost 8 bits each, and so do the bytes that no leaf paid; the
//!   bits that no leaf paid cost one each;
//! - a byte that the run looks at to know where it goes, in a text, a
//!   repetition or up to a terminator, is one of the `n` bytes with which
//!   the run goes on, and costs `log2 n` bits, whichever leaf has it or
//!   none ([`rules`]). A description that only cuts the bytes goes on with
//!   any: it determines nothing;
//! - the length of the file is paid as in the first code, and is not
//!   counted here.
//!
//! The sum for a file is its **free bits**, and `8 * bytes` less them is
//! what the description **determines** of it: the bits of the file that it
//! gives without the message. A file of that length drawn with no structure
//! is read by the description with a probability of `2^-determined`: the
//! criterion is the precision of the description as a recogniser, in bits,
//! as the share of new files that it reads is its recall. The null
//! determines nothing.
//!
//! It is a code: the files of one length that a description reads have
//! free bits whose `2^-free` add up to one at most, since at each leaf the
//! decoder takes one of the values allowed there, which the bits tell
//! apart. A rule gives nothing away when that holds, and the tests
//! enumerate the files of a few bytes to hold it. A value that the run took
//! and that is not among those counted is an error of the scorer, and would
//! be free: there is no score then, and [`Unscored`] says so with the field
//! where it stands.
//!
//! Nothing is learned: the free bits of a file do not depend on the other
//! files, and those of N files that obey a rule are N times what the rule
//! determines. One file shows a rule as 2000 do; what tells them apart is
//! the bits of the description, which are paid once
//! ([`Score::description_bits`]): a constant costs its description 8 bits
//! a byte, which is what it determines in one file. The criterion is given
//! apart, as the others are: nothing is summed.
//!
//! What the files show for the description, and for each thing that it
//! says, is their evidence ([`evidence`]): what is determined, less what
//! saying it costs. A structure that comes back in 2000 files, or 2000
//! times in one, has 2000 times the bits of one place against a statement
//! that is paid once; the chance of as much evidence on bytes with no
//! structure is `2^-evidence` at most.
//!
//! All of that is against bytes that are all as likely. Files have
//! statistics of their own, and the same bits are given a second time
//! against bytes that are drawn each alone by the law that suits these
//! files ([`background`]): a small number determines little in a file of
//! small bytes. Both stand side by side, and nothing is made of them here.
//!
//! For each field, its bits under the first code stand beside its free
//! bits ([`Field`]): where the first are far below the second, the files
//! show something that the description does not say.
//!
//! # Files kept out
//!
//! The files that a search never saw are coded after the files seen, one
//! after the other, by the same coders in the state that the files seen left
//! them, which go on learning ([`Held`]). One that the description does not
//! read is counted, and is no error, and so is one that the engine gives up
//! on, apart. The coders of values and of bytes are
//! exchangeable, so the bits of these files do not depend on their order;
//! with a description that says what may come next, they do a little, as
//! those of the files seen ([`code::Among`]).
//!
//! # Threads
//!
//! Files are read and written back side by side
//! ([`trame_cli::batch`]). The coders learn on one thread, in the order of
//! the files: a score is the same whatever the number of threads.

#![forbid(unsafe_code)]

pub mod background;
pub mod code;
mod deep;
mod description;
pub mod evidence;
pub mod fit;
#[cfg(test)]
mod guard;
mod next;
#[cfg(test)]
mod pairs;
pub mod rules;
pub mod set;

use std::collections::HashMap;
use std::fmt;
use std::num::NonZero;
use std::ops::ControlFlow;

use serde::Serialize;
use trame_cli::{Engine, Making, Parser, Put, batch};
use trame_core::lower::{Lowered, Reading};
use trame_core::model::{Attr, Extent, Library, Size, Type, What, store};
use trame_core::plan::{Parsed, Span};
use trame_core::prim::{self, Order, Prim};

pub use background::Background;
use background::{Estimate, Found, May, Word, words};
pub use description::description_bits;
pub use evidence::Construction;
use evidence::{Place, Support};
use fit::{Fit, Hold, Tail};
use next::{Asks, Key, Machine, Unasked};
use rules::{Allowed, Pay, Ruled};
pub use rules::{Lack, NoScore, Unscored, ruled};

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
    /// constant, text; and those that no leaf paid of which the description
    /// allows some only, as a separator. Bits count for an eighth each,
    /// rounded down.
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
    /// What the description determines of the files seen, under the code of
    /// what it allows.
    pub structure: Structure,
    /// The files kept out.
    pub held: Held,
    /// Each field of the plan, in the order of the plan.
    pub fields: Vec<Field>,
    /// Each thing that the description says of the bytes of a field, with
    /// what the files seen show for it: the most evidence first
    /// ([`evidence`]).
    pub constructions: Vec<Construction>,
}

/// The criterion of structure: files under the code of what the description
/// allows, which learns nothing from them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Structure {
    /// The bits of the bytes of the files when each value is one of those
    /// that the description allows where it stands, all as likely. The
    /// lengths of the files are not among them.
    pub free_bits: f64,
    /// What the description gives of the files without the message:
    /// `8 * bytes - free_bits`.
    pub determined_bits: f64,
    /// The evidence that the files give for the description against bytes
    /// with no structure ([`evidence`]): the chance of `k` bits or more on
    /// such bytes is `2^-k` at most. For the files seen, `determined_bits`
    /// less the bits of the description, which was chosen with them in
    /// sight; and less `which_bits`, for the files kept out too.
    pub evidence_bits: f64,
    /// The bits that say which of the files the description reads
    /// ([`code::which_bits`]), where it may read some only: the files kept
    /// out, and those of a score over the files that are read ([`Partial`]).
    /// Nothing where a description that does not read them all has no score.
    pub which_bits: f64,
    /// The same against the background of the files, bytes drawn each alone
    /// by the law that suits these files, where the bits above are against
    /// bytes that are all as likely ([`background`]).
    pub background: Background,
}

/// What some bytes took.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Paid {
    pub bytes: u64,
    pub bits: f64,
    /// The bits that the null gave the same bytes.
    pub null_bits: f64,
    /// Their bits under the code of what the description allows: 8 a byte,
    /// but for those of which it allows some only, as a separator is.
    pub free_bits: f64,
    /// What is determined against the background of the files
    /// ([`Background::determined_bits`]) of these, and of the bits that no
    /// leaf paid in bytes that others were read from.
    pub background_bits: f64,
}

/// What the files kept out took, coded after the files seen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Held {
    pub files: usize,
    /// How many the description reads, and the writer makes again.
    pub possible: usize,
    /// How many, of the others, the engine gave up on
    /// ([`Why::GaveUp`]): whether the description reads them is not known.
    /// They count as not read.
    pub gave_up: usize,
    /// How many bytes those have.
    pub bytes: u64,
    /// Their bits, given the description.
    pub bits: f64,
    /// The bits of the same files under the null.
    pub null_bits: f64,
    /// What the description determines of them.
    pub structure: Structure,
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
    /// In how many files it was found: its support.
    pub files: u64,
    /// The bytes that it paid.
    pub bytes: u64,
    /// Their bits.
    pub bits: f64,
    /// The bits that the null gave the same bytes.
    pub null_bits: f64,
    /// The bits of what it paid under the code of what the description
    /// allows. Where `bits` is far below, the files show something of the
    /// field that the description does not say.
    pub free_bits: f64,
    /// What the description determines of what it paid: the bits that it
    /// read, less `free_bits`.
    pub determined_bits: f64,
    /// The same against the background of the files
    /// ([`Background::determined_bits`]).
    pub background_bits: f64,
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
    /// Its bits under the code of what the description allows.
    pub free_bits: f64,
}

/// Why a description has no score on files.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Impossible {
    /// The first file that fails, by its place among the files seen. None
    /// when the description gives no parser.
    pub file: Option<usize>,
    pub why: Why,
}

impl Impossible {
    /// Whether the engine, or the run that tells which bytes may come, gave
    /// up on the file ([`Why::GaveUp`]): what the description says of it is
    /// not known, and it is not one that is not read.
    pub fn gave_up(&self) -> bool {
        matches!(self.why, Why::GaveUp(_))
    }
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

/// The score of a description on files, or why it has none: it says
/// something that the scorer has no rule for, or it is not possible on the
/// files seen.
pub fn score(library: &Library, files: &Files) -> Result<Score, NoScore> {
    score_on(library, files, batch::cores())
}

/// [`score`], with files read on so many threads at most. The score is the
/// same on any number.
pub fn score_on(
    library: &Library,
    files: &Files,
    threads: NonZero<usize>,
) -> Result<Score, NoScore> {
    // What has no rule is told first: it is so whatever the files.
    let said = rules::Said::of(library)?;
    let parser = parser(library)?;
    let ruled = said.rules(parser.lowered())?;
    let places = evidence::places(library, &said, parser.lowered())?;
    let mut partial = scored(&parser, library, (ruled, places), files, threads, true)?;
    match partial.not_read.pop() {
        Some(first) => Err(first.into()),
        None => Ok(partial.score),
    }
}

/// What paid the bytes of one file: each leaf that paid, in the order of
/// the walk, then each run of bytes that no leaf paid, with the bits that it
/// takes when the file is the first to be coded, as the first file seen is.
/// The length of the file is not among them.
pub fn leaves(library: &Library, file: &[u8]) -> Result<Vec<Leaf>, NoScore> {
    let said = rules::Said::of(library)?;
    let parser = parser(library)?;
    let ruled = said.rules(parser.lowered())?;
    told(&parser, ruled, file)
}

/// [`leaves`], for a description that a parser was made of already, as one
/// that was read from a file is.
pub fn leaves_parser(parser: &Parser, file: &[u8]) -> Result<Vec<Leaf>, NoScore> {
    match parser.library() {
        Some(library) => told(parser, rules::rules(library, parser.lowered())?, file),
        None => {
            let why = Why::NoParser("the description of the parser cannot be read".into());
            Err(Impossible { file: None, why }.into())
        }
    }
}

fn told(parser: &Parser, ruled: Ruled, file: &[u8]) -> Result<Vec<Leaf>, NoScore> {
    let lowered = parser.lowered();
    let reader = Reader::new(parser, &ruled);
    let read = reader.possible(file).map_err(|fault| fault.of(0))?;
    let mut coding = Coding::new(lowered, ruled);
    coding.told = Some(Vec::new());
    let mut counts = Counts::new(lowered.fields.len());
    let coded = coding.file(file, &read, &mut counts);
    coded.map_err(|field| field.of(lowered))?;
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
        free_bits: told.free,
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
/// calls it. A description that says something without a rule has no score
/// here either.
pub fn score_where_read(library: &Library, files: &Files) -> Result<Partial, Unscored> {
    let said = rules::Said::of(library)?;
    match parser(library) {
        Ok(parser) => {
            let ruled = said.rules(parser.lowered())?;
            let places = evidence::places(library, &said, parser.lowered())?;
            let said = (ruled, places);
            scored(&parser, library, said, files, batch::cores(), false)
        }
        Err(why) => Ok(no_parser(library, why)),
    }
}

/// [`score_where_read`], for a description that a parser was made of
/// already, as one that was read from a file is: the parser reads the files,
/// with the engine that it has.
pub fn score_parser(parser: &Parser, files: &Files) -> Result<Partial, Unscored> {
    match parser.library() {
        Some(library) => {
            let said = rules::Said::of(library)?;
            let ruled = said.rules(parser.lowered())?;
            let places = evidence::places(library, &said, parser.lowered())?;
            let said = (ruled, places);
            scored(parser, library, said, files, batch::cores(), false)
        }
        None => {
            let why = Why::NoParser("the description of the parser cannot be read".into());
            Ok(no_parser(
                &Library::default(),
                Impossible { file: None, why },
            ))
        }
    }
}

/// The bits of each file under the code of what the description allows
/// ([`Structure::free_bits`]), in the order of the files: none for a file
/// that the description does not read to its end or does not make again. No
/// file changes the bits of another, and the length of a file is not among
/// its bits. A file that the engine gives up on is not one that is not read:
/// it is an error ([`Why::GaveUp`]).
pub fn free_bits_parser(parser: &Parser, files: &[&[u8]]) -> Result<Vec<Option<f64>>, NoScore> {
    let Some(library) = parser.library() else {
        let why = Why::NoParser("the description of the parser cannot be read".into());
        return Err(Impossible { file: None, why }.into());
    };
    let lowered = parser.lowered();
    let ruled = rules::rules(library, lowered)?;
    let reader = Reader::new(parser, &ruled);
    let mut coding = Coding::new(lowered, ruled);
    let free = |(at, file): (usize, &&[u8])| {
        let read = match reader.made_again(file) {
            Ok(Some(read)) => read,
            Ok(None) => return Ok(None),
            Err(fault @ (Fault::Scorer(_) | Fault::File(Why::GaveUp(_)))) => {
                return Err(fault.of(at));
            }
            Err(Fault::File(_)) => return Ok(None),
        };
        let mut counts = Counts::new(lowered.fields.len());
        let coded = coding.file(file, &read, &mut counts);
        coded.map_err(|field| field.of(lowered))?;
        Ok(Some(counts.free_bits))
    };
    files.iter().enumerate().map(free).collect()
}

/// What is said of a description that gives no parser: a score over no
/// file.
fn no_parser(library: &Library, why: Impossible) -> Partial {
    let nothing = Kinds {
        kinds: Vec::new(),
        fixed: Vec::new(),
        among: Vec::new(),
        fits: Vec::new(),
        allowed: Vec::new(),
        holds: Vec::new(),
    };
    Partial {
        score: Counts::new(0).score(0.0, &[], library, &nothing, Held::default(), &[]),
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

/// What reads the files for the codes.
struct Reader<'p> {
    parser: &'p Parser,
    /// What tells which bytes may come next, for a description that says
    /// something of them that takes it ([`Ruled::asks`]).
    machine: Option<Machine<'p>>,
}

/// A file as the codes need it: what was found in it, and what its run
/// asked of each byte.
struct Read {
    parsed: Parsed,
    asks: Option<Asks>,
}

/// Why a file is not coded.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Fault {
    /// Something of the file, or of the description on it.
    File(Why),
    /// An error of the scorer.
    Scorer(Unscored),
}

impl Fault {
    /// Why there is no score, for the file at a place among those seen.
    fn of(self, file: usize) -> NoScore {
        match self {
            Fault::File(why) => Impossible {
                file: Some(file),
                why,
            }
            .into(),
            Fault::Scorer(why) => why.into(),
        }
    }
}

/// A field of a plan of which a run took a value that is not one of those
/// counted: what is counted is then no code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use]
struct Uncounted(usize);

impl Uncounted {
    fn of(self, lowered: &Lowered) -> Unscored {
        let path = lowered.plan.fields.get(self.0);
        rules::wrong(
            "a value that a run took and that is not among those counted",
            path.map_or("", String::as_str),
        )
    }
}

impl<'p> Reader<'p> {
    fn new(parser: &'p Parser, ruled: &Ruled) -> Reader<'p> {
        let machine = || Machine::new(parser.lowered(), &ruled.chosen);
        let machine = ruled.asks.then(machine);
        Reader { parser, machine }
    }

    /// A file that the description reads to its last byte and that the
    /// writer makes again, or why it is not one.
    fn possible(&self, input: &[u8]) -> Result<Read, Fault> {
        match self.made_again(input)? {
            Some(read) => Ok(read),
            None => Err(Fault::File(not_read(self.parser, input))),
        }
    }

    /// The same, without what a file that is not read is not: none for
    /// such a file.
    fn made_again(&self, input: &[u8]) -> Result<Option<Read>, Fault> {
        let parsed = made_again(self.parser, input).map_err(Fault::File)?;
        parsed.map(|parsed| self.asked(input, parsed)).transpose()
    }

    /// A file that was read, with what its run asked of each byte.
    fn asked(&self, input: &[u8], parsed: Parsed) -> Result<Read, Fault> {
        let Some(machine) = &self.machine else {
            return Ok(Read { parsed, asks: None });
        };
        let wrong = |what: &str| {
            let first = self.parser.lowered().plan.fields.first();
            Fault::Scorer(rules::wrong(what, first.map_or("", String::as_str)))
        };
        let asks = machine.ask(input).map_err(|why| match why {
            Unasked::TooLong => {
                let why = "what may come next takes too many steps to be found";
                Fault::File(Why::GaveUp(why.into()))
            }
            Unasked::Refused => {
                wrong("a file that the engine reads and that is refused byte by byte")
            }
            Unasked::Operation => wrong("an operation of the plan byte by byte"),
        })?;
        Ok(Read {
            parsed,
            asks: Some(asks),
        })
    }
}

/// [`Reader::possible`], without what a file that is not read is not: none for
/// such a file.
fn made_again(parser: &Parser, input: &[u8]) -> Result<Option<Parsed>, Why> {
    let parsed = parser.fields(input);
    let parsed = parsed.map_err(|error| Why::GaveUp(error.to_string()))?;
    let Some(parsed) = parsed else {
        return Ok(None);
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
        true => Ok(Some(parsed)),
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
/// the first that is not, which is then the only one told. An error of the
/// scorer on any file is that of all.
fn scored(
    parser: &Parser,
    library: &Library,
    (ruled, places): (Ruled, Vec<Place>),
    files: &Files,
    threads: NonZero<usize>,
    all: bool,
) -> Result<Partial, Unscored> {
    let lowered = parser.lowered();
    let reader = Reader::new(parser, &ruled);
    let mut coding = Coding::new(lowered, ruled);
    coding.places = vec![Vec::new(); lowered.fields.len()];
    for (place, said) in places.iter().enumerate() {
        for (field, _) in &said.fields {
            coding.places[*field].push(place);
        }
    }
    let mut seen = Counts::new(lowered.fields.len());
    seen.places = vec![Support::default(); places.len()];
    let mut not_read = Vec::new();
    let mut wrong = None;
    batch::in_order(
        files.seen.len(),
        threads,
        |file| reader.possible(files.seen[file]),
        |file, read| match read {
            Ok(read) => match coding.file(files.seen[file], &read, &mut seen) {
                Ok(()) => ControlFlow::Continue(()),
                Err(field) => {
                    wrong = Some(field.of(lowered));
                    ControlFlow::Break(())
                }
            },
            Err(Fault::Scorer(why)) => {
                wrong = Some(why);
                ControlFlow::Break(())
            }
            Err(Fault::File(why)) => {
                let file = Some(file);
                not_read.push(Impossible { file, why });
                match all {
                    true => ControlFlow::Break(()),
                    false => ControlFlow::Continue(()),
                }
            }
        },
    );
    // Files kept out may have another law: what the estimate learned of the
    // files seen would be charged to them.
    coding.estimate = Estimate::new();
    let mut held = Counts::new(lowered.fields.len());
    // Nothing is said of the files kept out by a description that is not
    // possible on the files seen.
    let mut gave_up = 0;
    if wrong.is_none() && !(all && !not_read.is_empty()) {
        batch::in_order(
            files.held.len(),
            threads,
            |file| reader.made_again(files.held[file]),
            |file, read| {
                let coded = match read {
                    Ok(Some(read)) => coding.file(files.held[file], &read, &mut held),
                    Ok(None) => Ok(()),
                    Err(Fault::Scorer(why)) => {
                        wrong = Some(why);
                        return ControlFlow::Break(());
                    }
                    Err(Fault::File(why)) => {
                        gave_up += usize::from(matches!(why, Why::GaveUp(_)));
                        Ok(())
                    }
                };
                match coded {
                    Ok(()) => ControlFlow::Continue(()),
                    Err(field) => {
                        wrong = Some(field.of(lowered));
                        ControlFlow::Break(())
                    }
                }
            },
        );
    }
    if let Some(why) = wrong {
        return Err(why);
    }
    let held = Held {
        files: files.held.len(),
        possible: held.files,
        gave_up,
        bytes: held.bytes,
        bits: held.bits,
        null_bits: held.null_bits,
        structure: held.structure(0.0, code::which_bits(held.files, files.held.len())),
    };
    let paths = &lowered.plan.fields;
    // Files that may be left out are left out by what they are: which ones
    // is said.
    let which_bits = match all {
        true => 0.0,
        false => code::which_bits(seen.files, files.seen.len()),
    };
    Ok(Partial {
        score: seen.score(which_bits, paths, library, &coding.kinds, held, &places),
        not_read,
    })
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

impl Kind {
    /// Which bits it takes of the byte at `place` of its bytes.
    fn mask(self, place: usize) -> u8 {
        match self {
            Kind::Bits {
                taken,
                width,
                order,
            } => mask_of(place, taken, width, order),
            _ => 0xff,
        }
    }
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
    /// Bytes that a run looked at one by one, and what it did not look at
    /// among them.
    Asked,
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
    /// The coders of the bytes that a run looks at, one for each place of
    /// the plan where one is first needed.
    among: HashMap<Key, Box<code::Among>>,
    /// What pays the bytes that no leaf paid.
    gap: code::Bytes,
    null: code::Bytes,
    /// How often each byte was found, for the background of the files.
    estimate: Estimate,
    /// For the file being coded: what the null gave the bytes before each.
    before: Vec<f64>,
    /// For the file being coded: the bits of each byte that are paid.
    paid: Vec<u8>,
    /// For the file being coded, when its run was asked what may come.
    looked: Option<Looked>,
    /// What paid, when it is asked for: each leaf, then each run of bytes
    /// that no leaf paid.
    told: Option<Vec<Told>>,
    /// For each field of the plan, the places where the description says
    /// something of it ([`Counts::places`]): empty when they are not
    /// counted.
    places: Vec<Vec<usize>>,
    /// For the file being coded: the first field of which a value is not
    /// one of those counted.
    uncounted: Option<Uncounted>,
}

/// What the run of a file said of its bytes when it was asked what may come.
struct Looked {
    /// What each byte costs: none for one that the run did not look at.
    bytes: Vec<Option<Ask>>,
    /// The numbers and the bits that it took whole, by where they start and
    /// by their field, in order, with how many bytes it had looked at
    /// before.
    wholes: Vec<(usize, u32, usize)>,
    /// The bytes that it looked at, in the order of the run, and what may
    /// come there.
    asked: Vec<(usize, next::Set)>,
    /// How many of them the estimate of the background took.
    taken: usize,
    /// What is determined of each byte against that background.
    background: Vec<f64>,
    /// The leaves that cost what was said of their bytes.
    leaves: Vec<Span>,
}

/// What a byte costs that a run looked at.
#[derive(Clone, Copy)]
struct Ask {
    /// Its bits that were not known then.
    fresh: u8,
    bits: f64,
    /// The logarithm of how many bytes may come there.
    free: f64,
}

impl Looked {
    /// How many bytes the run had looked at when it took a number whole:
    /// none when it did not take one so of this field that starts there.
    fn whole(&self, start: usize, field: u32) -> Option<usize> {
        let place = |(at, its, _): &(usize, u32, usize)| (*at, *its);
        let found = self.wholes.binary_search_by_key(&(start, field), place);
        found.ok().map(|found| self.wholes[found].2)
    }
}

impl Ask {
    /// The part of what the byte costs that some of its bits are.
    fn part(&self, mask: u8) -> f64 {
        let part = f64::from((mask & self.fresh).count_ones());
        part / f64::from(self.fresh.count_ones().max(1))
    }

    /// What some bits of the byte cost, both ways: their share of it.
    fn share(&self, mask: u8) -> (f64, f64) {
        let share = self.part(mask);
        (share * self.bits, share * self.free)
    }
}

/// What holds the fields that follow it in the walk, up to the last of
/// them.
#[derive(Clone, Copy)]
struct Around {
    /// The last field that it holds, by its place in the walk.
    last: usize,
    /// Where the stream of what it holds ends.
    end: u64,
    /// What may be left of that stream after the sequence of a field that
    /// it holds.
    tail: Tail,
    /// When its elements go to the end of the stream: the bytes that one
    /// takes at least.
    rounds: Option<u64>,
}

/// Bytes that were paid together.
struct Told {
    start: usize,
    end: usize,
    /// The field that paid them: none for bytes that no leaf paid.
    field: Option<usize>,
    bits: f64,
    /// Their bits under the code of what the description allows.
    free: f64,
}

/// What files took, field by field and in all.
struct Counts {
    files: usize,
    bytes: u64,
    bits: f64,
    null_bits: f64,
    length_bits: f64,
    /// The bits of the bytes under the code of what the description allows.
    free_bits: f64,
    /// What they are against the background of the files.
    found: Found,
    explained_bits: u64,
    gaps: Paid,
    loose_bits: u64,
    repeated: u64,
    outside: u64,
    unvalued: u64,
    fields: Vec<Tally>,
    /// How often the fields of each place where the description says
    /// something were found.
    places: Vec<Support>,
}

#[derive(Clone, Copy, Default)]
struct Tally {
    found: u64,
    /// In how many files it was found, and the last of them, counted from
    /// one.
    files: u64,
    last: usize,
    /// The bits it paid for: eight for a byte.
    read_bits: u64,
    /// How many values it paid for: one for each leaf, and each number of
    /// those read in a row.
    paid: u64,
    bits: f64,
    null_bits: f64,
    free_bits: f64,
    /// For a number that sizes something: the bits of its values as those
    /// that fit, whatever its `valid` allows.
    fit_bits: f64,
    /// Of `read_bits` and of `free_bits`, those that were paid byte by
    /// byte, by what may come next.
    asked_bits: u64,
    asked_free: f64,
    /// What is determined of it against the background of the files, and
    /// what its values are as those that fit, whatever its `valid` allows.
    background: f64,
    background_fit: f64,
}

impl Counts {
    fn new(fields: usize) -> Counts {
        Counts {
            files: 0,
            bytes: 0,
            bits: 0.0,
            null_bits: 0.0,
            length_bits: 0.0,
            free_bits: 0.0,
            found: Found::default(),
            explained_bits: 0,
            gaps: Paid::default(),
            loose_bits: 0,
            repeated: 0,
            outside: 0,
            unvalued: 0,
            fields: vec![Tally::default(); fields],
            places: Vec::new(),
        }
    }

    /// What the description determines of the files counted, and their
    /// evidence, which is that less the bits of the description, where it
    /// was chosen with them in sight, and those that say which of the files
    /// it reads.
    fn structure(&self, described: f64, which_bits: f64) -> Structure {
        let determined_bits = 8.0 * self.bytes as f64 - self.free_bits;
        Structure {
            free_bits: self.free_bits,
            determined_bits,
            evidence_bits: determined_bits - described - which_bits,
            which_bits,
            background: self.found.of(described, which_bits),
        }
    }

    /// The score that these counts are, of a description whose plan has
    /// these fields and that says something at these places. So many bits
    /// say which of the files it reads.
    fn score(
        self,
        which_bits: f64,
        paths: &[String],
        library: &Library,
        kinds: &Kinds,
        held: Held,
        places: &[Place],
    ) -> Score {
        let field = |(index, tally): (usize, &Tally)| Field {
            path: paths[index].clone(),
            what: kinds.name(index),
            found: tally.found,
            files: tally.files,
            bytes: tally.read_bits / 8,
            bits: tally.bits,
            null_bits: tally.null_bits,
            free_bits: tally.free_bits,
            determined_bits: tally.read_bits as f64 - tally.free_bits,
            background_bits: tally.background,
        };
        let description_bits = description_bits(library);
        // The description was chosen with the files in sight: its bits
        // are taken from what it determines of them.
        let structure = self.structure(description_bits, which_bits);
        // The bits of a field under the code of what the description
        // allows, as it pays or as it would pay.
        let free = |field: usize, pay: Option<Pay>| match (self.fields.get(field), pay) {
            (None, _) => 0.0,
            (Some(tally), None) => tally.free_bits,
            (Some(tally), Some(pay)) => kinds.free_as(field, &pay, tally),
        };
        // What a field determines against the background of the files that
        // it would not, were it to pay so: what holds without what is said
        // of its values is that they fit.
        let known = |field: usize, pay: &Pay| match (self.fields.get(field), pay) {
            (Some(tally), Pay::Read) => tally.background - tally.background_fit,
            _ => 0.0,
        };
        let constructions = evidence::constructions(places, &self.places, which_bits, free, known);
        Score {
            files: self.files,
            bytes: self.bytes,
            data_bits: self.bits,
            description_bits,
            null_bits: self.null_bits,
            explained_bytes: self.explained_bits / 8,
            stored_bytes: store::to_bytes(library).len(),
            length_bits: self.length_bits,
            gaps: self.gaps,
            loose_bits: self.loose_bits,
            repeated_leaves: self.repeated,
            outside_leaves: self.outside,
            unvalued_leaves: self.unvalued,
            structure,
            held,
            fields: self.fields.iter().enumerate().map(field).collect(),
            constructions,
        }
    }
}

/// What each field of a plan is to the code, and whether it is fixed.
struct Kinds {
    kinds: Vec<Kind>,
    /// Whether the description fixes the value of each field.
    fixed: Vec<bool>,
    /// How many values the description allows of each field, when it says
    /// so of a number or of bits.
    among: Vec<Option<u128>>,
    /// What each field sizes, when it is a whole number that sizes a field
    /// after it ([`fit`]).
    fits: Vec<Option<Fit>>,
    /// Which values the description allows of each field, when it says so.
    allowed: Vec<Option<Allowed>>,
    /// What each field is to the bytes that are left where its fields are
    /// read.
    holds: Vec<Hold>,
}

/// Whether a field of this kind that pays so is fixed. Only a leaf is:
/// what holds the bytes of others pays nothing anyway.
fn is_fixed(kind: &Kind, pay: &Pay) -> bool {
    let is_leaf = !matches!(
        kind,
        Kind::Nothing | Kind::Structure | Kind::Array | Kind::Column { .. }
    );
    is_leaf && *pay == Pay::Fixed
}

/// How many values a field of this kind that pays so is one of, when it is
/// a number or bits that are one of some.
fn is_among(kind: &Kind, pay: &Pay) -> Option<u128> {
    match (kind, pay) {
        (Kind::Number(_) | Kind::Bits { .. }, Pay::Among(count)) => Some(*count),
        _ => None,
    }
}

impl Kinds {
    /// The bits of what a field paid for under the code of what the
    /// description allows, were it to pay so: nothing when it is fixed,
    /// the logarithm of how many for each value that is one of some, and
    /// the bits that were read for anything else: those of the values that
    /// fit, for a number that sizes something. What was paid byte by byte
    /// is what it is where the field still says something, and the bits
    /// that were read where it does not.
    fn free_as(&self, field: usize, pay: &Pay, tally: &Tally) -> f64 {
        let Some(kind) = self.kinds.get(field) else {
            return 0.0;
        };
        let width = match kind {
            Kind::Number(prim) => 8 * prim.size() as u32,
            Kind::Bits { width, .. } => u32::from(*width),
            _ => 0,
        };
        match (is_fixed(kind, pay), is_among(kind, pay)) {
            (true, _) => tally.asked_free,
            (false, Some(count)) => {
                tally.paid as f64 * code::Whole::among_bits(width, count) + tally.asked_free
            }
            (false, None) if matches!(self.fits.get(field), Some(Some(_))) => {
                tally.fit_bits + tally.asked_bits as f64
            }
            (false, None) => tally.read_bits as f64,
        }
    }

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

fn kinds(lowered: &Lowered, ruled: Ruled) -> Kinds {
    let Ruled {
        pay,
        fits,
        allowed,
        holds,
        ..
    } = ruled;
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
    let fixed = |(kind, pay): (&Kind, &Pay)| is_fixed(kind, pay);
    let among = |(kind, pay): (&Kind, &Pay)| is_among(kind, pay);
    Kinds {
        fixed: kinds.iter().zip(&pay).map(fixed).collect(),
        among: kinds.iter().zip(&pay).map(among).collect(),
        kinds,
        fits,
        allowed,
        holds,
    }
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

/// What some bits of a byte cost, both ways, when no coder of bytes takes
/// them: their share of what the run said of the byte, and one bit for each
/// that it did not look at.
fn spread(ask: Option<Ask>, mask: u8) -> (f64, f64) {
    let (bits, free, fresh) = match ask {
        None => (0.0, 0.0, 0),
        Some(ask) => {
            let (bits, free) = ask.share(mask);
            (bits, free, ask.fresh)
        }
    };
    let others = f64::from((mask & !fresh).count_ones());
    (bits + others, free + others)
}

impl Coding {
    fn new(lowered: &Lowered, ruled: Ruled) -> Coding {
        Coding::of(kinds(lowered, ruled))
    }

    /// The coders of fields that are these to the code, when nothing was
    /// coded yet.
    fn of(kinds: Kinds) -> Coding {
        Coding {
            wholes: HashMap::new(),
            bytes: kinds.kinds.iter().map(|_| None).collect(),
            kinds,
            among: HashMap::new(),
            gap: code::Bytes::new(),
            null: code::Bytes::new(),
            estimate: Estimate::new(),
            before: Vec::new(),
            paid: Vec::new(),
            looked: None,
            told: None,
            places: Vec::new(),
            uncounted: None,
        }
    }

    /// Codes one file, and adds what it took. A value that is not one of
    /// those counted is told, and what was added is then worth nothing.
    fn file(&mut self, input: &[u8], read: &Read, to: &mut Counts) -> Result<(), Uncounted> {
        self.uncounted = None;
        let parsed = &read.parsed;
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
        self.estimate.file(input.len());
        // What the run looked at, in the order in which it did.
        self.looked = read.asks.as_ref().map(|asks| {
            let mut bytes = vec![None; input.len()];
            for ask in &asks.bytes {
                let byte = input[ask.at];
                let coder = self.among.entry(ask.key).or_default();
                bytes[ask.at] = Some(Ask {
                    fresh: ask.fresh,
                    bits: coder.take(byte, ask.among.bytes()),
                    free: f64::from(ask.among.len()).log2(),
                });
            }
            let mut wholes = asks.wholes.clone();
            wholes.sort_unstable();
            Looked {
                bytes,
                wholes,
                asked: asks.bytes.iter().map(|ask| (ask.at, ask.among)).collect(),
                taken: 0,
                background: vec![0.0; input.len()],
                leaves: Vec::new(),
            }
        });
        let mut bits = 0.0;
        // What holds the field being looked at, from the outside in.
        let mut around: Vec<Around> = Vec::new();
        for (index, span) in parsed.spans.iter().enumerate() {
            while around.last().is_some_and(|one| one.last < index) {
                around.pop();
            }
            // What is left of the stream where the field is read, and what
            // may be left of it after the sequence of the field: nothing
            // after that of the first type.
            let whole = (input.len() as u64, Tail::Nothing, None);
            let held = around.last().map(|one| (one.end, one.tail, one.rounds));
            let (end, tail, rounds) = held.unwrap_or(whole);
            let left = (end.saturating_sub(span.end), tail);
            bits += self.leaf(input, span, left, to);
            if span.inside == 0 {
                continue;
            }
            let field = span.field as usize;
            let hold = self.kinds.holds.get(field).copied().unwrap_or(Hold::Same);
            let structure = matches!(self.kinds.kinds.get(field), Some(Kind::Structure));
            let last = index + span.inside as usize;
            around.push(match hold {
                Hold::Own => Around {
                    last,
                    end: span.end,
                    tail: Tail::Any,
                    rounds: None,
                },
                Hold::ToEnd(least) => Around {
                    last,
                    end,
                    tail: Tail::Any,
                    rounds: Some(least),
                },
                // An element of what goes to the end of the stream leaves
                // nothing after it, or one more.
                Hold::Same => Around {
                    last,
                    end,
                    tail: match rounds.filter(|_| structure) {
                        Some(least) => Tail::Rounds(least),
                        None => Tail::Any,
                    },
                    rounds: None,
                },
            });
        }
        // The background takes what the run looked at and did not come to
        // yet, then what it did not look at.
        self.asked(input, usize::MAX, &mut to.found);
        self.estimate.rest(input, &mut to.found);
        if let Some(looked) = &self.looked {
            let mut left: f64 = looked.background.iter().sum();
            for leaf in &looked.leaves {
                let field = leaf.field as usize;
                let kind = self.kinds.kinds[field];
                let bytes = (leaf.start as usize..leaf.end as usize).enumerate();
                let each = bytes.filter_map(|(place, at)| {
                    let share = looked.bytes[at]?.part(kind.mask(place));
                    Some(share * looked.background[at])
                });
                let each: f64 = each.sum();
                if let Some(tally) = to.fields.get_mut(field) {
                    tally.background += each;
                    left -= each;
                }
            }
            to.gaps.background_bits += left;
        }
        // What no leaf paid, in the order of the file.
        for (at, byte) in input.iter().enumerate() {
            let null = self.before[at + 1] - self.before[at];
            let ask = self.looked.as_ref().and_then(|looked| looked.bytes[at]);
            match self.paid[at] {
                0 => {
                    // One of which some bits are in a number that was taken
                    // whole is paid by that number.
                    let (cost, free) = match ask {
                        Some(ask) if ask.fresh == 0xff => (ask.bits, ask.free),
                        _ => (self.gap.take(*byte), 8.0),
                    };
                    if free < 8.0 {
                        to.explained_bits += 8;
                    }
                    bits += cost;
                    to.free_bits += free;
                    to.gaps.bytes += 1;
                    to.gaps.bits += cost;
                    to.gaps.null_bits += null;
                    to.gaps.free_bits += free;
                    if let Some(told) = &mut self.told {
                        match told.last_mut() {
                            Some(run) if run.field.is_none() && run.end == at => {
                                run.end += 1;
                                run.bits += cost;
                                run.free += free;
                            }
                            _ => told.push(Told {
                                start: at,
                                end: at + 1,
                                field: None,
                                bits: cost,
                                free,
                            }),
                        }
                    }
                }
                0xff => {}
                paid => {
                    let (cost, free) = spread(ask, !paid);
                    bits += cost;
                    to.free_bits += free;
                    to.loose_bits += u64::from(paid.count_zeros());
                }
            }
        }
        to.files += 1;
        to.bytes += input.len() as u64;
        to.length_bits += length;
        to.bits += length + bits;
        to.null_bits += length + sum;
        self.uncounted.map_or(Ok(()), Err)
    }

    /// What a field found in a file pays, when it is a leaf: `left` is how
    /// many bytes its stream has after it, and what may be left of the
    /// stream after its sequence.
    fn leaf(&mut self, input: &[u8], span: &Span, left: (u64, Tail), to: &mut Counts) -> f64 {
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
        let mask = |place: usize| kind.mask(place);
        let paid = &mut self.paid[start..end];
        if (0..bytes.len()).any(|place| paid[place] & mask(place) != 0) {
            to.repeated += 1;
            return 0.0;
        }
        // What the leaf is worth, when its bytes are those of a value of
        // its field. When they are not, they are left as they are: the
        // coder of the bytes that no leaf paid pays them.
        let fixed = self.kinds.fixed[field];
        // Where the run was asked what may come, a leaf that it did not take
        // whole costs what was said of its bytes. One that it did not look
        // at is what it is anywhere: nothing is said of it.
        let asked = self.looked.as_ref().is_some_and(|looked| {
            let plain = !fixed
                && matches!(self.kinds.among.get(field), None | Some(None))
                && looked.bytes[start..end].iter().all(Option::is_none);
            !plain && looked.whole(start, span.field).is_none()
        });
        let worth = match kind {
            _ if asked => Some(Worth::Asked),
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
        // What the bytes cost one by one, when they are paid so.
        let mut each = (0.0, 0.0);
        for (place, paid) in paid.iter_mut().enumerate() {
            let mask = mask(place);
            if let (Worth::Asked, Some(looked)) = (&worth, &self.looked) {
                let (bits, free) = match looked.bytes[start + place] {
                    None if mask == 0xff => {
                        let coder = self.bytes[field].get_or_insert_default();
                        (coder.take(bytes[place]), 8.0)
                    }
                    ask => spread(ask, mask),
                };
                each = (each.0 + bits, each.1 + free);
            }
            *paid |= mask;
            let share = f64::from(mask.count_ones()) / 8.0;
            read_bits += u64::from(mask.count_ones());
            null += share * (self.before[start + place + 1] - self.before[start + place]);
        }
        let known = self.background(input, span, left, &worth, &mut to.found);
        // Under the code of what the description allows: nothing for what
        // it fixes or gives, and the bits that are read for anything else.
        // A number that is one of some values is one of them, all as
        // likely.
        let among = &self.kinds.among;
        let made = |field: usize, width: u32| match among.get(field) {
            Some(Some(count)) => code::Whole::among(width, *count),
            _ => code::Whole::new(width),
        };
        let fresh = |field: usize, width: u32| match among.get(field) {
            Some(Some(count)) => code::Whole::among_bits(width, *count),
            _ => f64::from(width),
        };
        // A number that sizes something is one of the values that fit in
        // what is left.
        let fit = self.kinds.fits.get(field).and_then(Option::as_ref);
        let fits = |allowed: bool| fit.map(|fit| fit.count(left.0, left.1, allowed).max(1));
        // A value that is not one of those counted would be free.
        if let Worth::Whole(_, word) = &worth {
            let signed = matches!(kind, Kind::Number(prim) if prim.kind() == prim::Kind::Signed);
            let allowed = self.kinds.allowed.get(field).and_then(Option::as_ref);
            let has = fit.is_none_or(|fit| fit.has(*word, left.0, left.1))
                && allowed.is_none_or(|allowed| allowed.has(fit::value_of(*word, signed)));
            if !has {
                self.uncounted.get_or_insert(Uncounted(field));
            }
        }
        let free = match &worth {
            Worth::Fixed => 0.0,
            Worth::Whole(width, _) => match fits(true) {
                Some(count) => code::Whole::among_bits(*width, count),
                None => fresh(field, *width),
            },
            Worth::Wholes(each, width, values) => fresh(*each, *width) * values.len() as f64,
            Worth::Bytes => 8.0 * bytes.len() as f64,
            Worth::Asked => each.1,
        };
        to.free_bits += free;
        let values = match &worth {
            Worth::Asked => 0,
            Worth::Wholes(_, _, values) => values.len() as u64,
            Worth::Fixed | Worth::Whole(..) | Worth::Bytes => 1,
        };
        // What it would cost as one of those that fit, were nothing else
        // said of it.
        let width = match kind {
            Kind::Number(prim) => Some(8 * prim.size() as u32),
            Kind::Bits { width, .. } => Some(u32::from(width)),
            _ => None,
        };
        let fit_bits = match (width, fits(false).filter(|_| !asked)) {
            (Some(width), Some(count)) => code::Whole::among_bits(width, count),
            _ => 0.0,
        };
        let wholes = &mut self.wholes;
        let mut whole = |field: usize, width: u32, value: u64| {
            let coder = wholes.entry((field, width));
            coder.or_insert_with(|| made(field, width)).take(value)
        };
        let bits = match worth {
            Worth::Fixed => 0.0,
            Worth::Whole(width, value) => whole(field, width, value),
            Worth::Wholes(each, width, values) => {
                let each = values.iter().map(|value| whole(each, width, *value));
                each.sum()
            }
            Worth::Bytes => self.bytes[field].get_or_insert_default().take_all(bytes),
            Worth::Asked => each.0,
        };
        if fixed || kind != Kind::Bytes {
            to.explained_bits += read_bits;
        }
        if let Some(tally) = to.fields.get_mut(field) {
            tally.read_bits += read_bits;
            tally.paid += values;
            tally.bits += bits;
            tally.null_bits += null;
            tally.free_bits += free;
            tally.fit_bits += fit_bits;
            tally.background += known.0;
            tally.background_fit += known.1;
            if asked {
                tally.asked_bits += read_bits;
                tally.asked_free += free;
            }
        }
        if let Some(told) = &mut self.told {
            told.push(Told {
                start,
                end,
                field: Some(field),
                bits,
                free,
            });
        }
        bits
    }

    /// The background takes the bytes that the run looked at, as far as so
    /// many of them.
    fn asked(&mut self, input: &[u8], until: usize, to: &mut Found) {
        let Some(looked) = &mut self.looked else {
            return;
        };
        while looked.taken < looked.asked.len().min(until) {
            let (at, among) = looked.asked[looked.taken];
            looked.background[at] += self.estimate.byte(input, at, among, to);
            looked.taken += 1;
        }
    }

    /// What is determined of a leaf against the background of the files:
    /// all that is said of it, and as one of the values that fit where it
    /// stands, whatever else is said of it. It is taken when the run takes
    /// it, so that the decoder has what the estimate was made of.
    fn background(
        &mut self,
        input: &[u8],
        span: &Span,
        left: (u64, Tail),
        worth: &Worth,
        to: &mut Found,
    ) -> (f64, f64) {
        let field = span.field as usize;
        let bytes = span.start as usize..span.end as usize;
        if let Some(looked) = &mut self.looked {
            let Some(before) = looked.whole(bytes.start, span.field) else {
                // What the run looked at is told when the file is done. It
                // comes to nothing of the others.
                if matches!(worth, Worth::Asked) {
                    looked.leaves.push(*span);
                }
                return (0.0, 0.0);
            };
            self.asked(input, before, to);
        }
        let kind = self.kinds.kinds[field];
        let (fixed, each, values) = match worth {
            Worth::Asked => return (0.0, 0.0),
            Worth::Fixed => (true, field, 1),
            Worth::Bytes => (false, field, 0),
            Worth::Whole(..) => (false, field, 1),
            Worth::Wholes(each, _, values) => (false, *each, values.len()),
        };
        // The bits of a number, with its sign.
        let (word, signed) = match kind {
            Kind::Number(prim) | Kind::Column { of: prim, .. } => {
                let word = Word {
                    start: bytes.start,
                    taken: 0,
                    width: 8 * prim.size() as u8,
                    // One byte has none.
                    order: prim.order().unwrap_or(Order::Big),
                };
                (Some(word), prim.kind() == prim::Kind::Signed)
            }
            Kind::Bits {
                taken,
                width,
                order,
            } => {
                let word = Word {
                    start: bytes.start,
                    taken,
                    width,
                    order,
                };
                (Some(word), false)
            }
            _ => (None, false),
        };
        // A constant in more bytes or fewer than its width is these bytes.
        let word = word.filter(|word| {
            let reach = usize::from(word.taken) + usize::from(word.width);
            values > 0 && reach.div_ceil(8) * values == bytes.len()
        });
        let Some(word) = word else {
            return (self.estimate.bytes(input, bytes, fixed, to), 0.0);
        };
        let fit = self.kinds.fits.get(field).and_then(Option::as_ref);
        let allowed = self.kinds.allowed.get(each).and_then(Option::as_ref);
        let width = u32::from(word.width);
        let size = bytes.len() / values;
        let mut sum = (0.0, 0.0);
        for value in 0..values {
            let word = Word {
                start: word.start + value * size,
                ..word
            };
            let fits = match fit {
                Some(fit) => fit.ranges(left.0, left.1),
                None => [Some(fit::range(width, signed)), None],
            };
            let fits = || fits.into_iter().flatten();
            let as_fits = fit.map(|_| words(fits(), width));
            let as_said = allowed.map(|allowed| {
                let runs = fits().flat_map(|(first, last)| allowed.runs(first, last));
                words(runs, width)
            });
            let of_fit = as_fits.as_deref().map_or(May::Any, May::Words);
            let fitting = self.estimate.determines(input, word, of_fit);
            let of_all = match (fixed, as_said.as_deref()) {
                (true, _) => May::One,
                (false, Some(words)) => May::Words(words),
                (false, None) => of_fit,
            };
            sum.0 += self.estimate.word(input, word, of_all, to);
            sum.1 += fitting.unwrap_or(0.0);
        }
        sum
    }

    /// Counts a field that was found, and pays nothing.
    fn found(&self, field: usize, to: &mut Counts) -> f64 {
        // The file being coded is counted when it is done.
        let file = to.files + 1;
        if let Some(tally) = to.fields.get_mut(field) {
            tally.found += 1;
            if tally.last != file {
                tally.last = file;
                tally.files += 1;
            }
        }
        for place in self.places.get(field).into_iter().flatten() {
            if let Some(support) = to.places.get_mut(*place) {
                support.add(file);
            }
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
        let among = vec![None; kinds.len()];
        let kinds = Kinds {
            fits: vec![None; kinds.len()],
            allowed: vec![None; kinds.len()],
            holds: vec![Hold::Same; kinds.len()],
            kinds,
            fixed,
            among,
        };
        let read = Read { parsed, asks: None };
        let coded = Coding::of(kinds).file(input, &read, &mut counts);
        coded.expect("values that are counted");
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
    fn what_a_field_would_pay_is_counted_from_what_it_paid_for() {
        let kinds = Kinds {
            kinds: vec![
                Kind::Number(prim("u2le")),
                Kind::Bits {
                    taken: 0,
                    width: 3,
                    order: Order::Big,
                },
                Kind::Bytes,
                Kind::Column {
                    of: prim("u1"),
                    each: 0,
                },
            ],
            fixed: vec![false; 4],
            among: vec![None; 4],
            fits: vec![None; 4],
            allowed: vec![None; 4],
            holds: vec![Hold::Same; 4],
        };
        let paid = |read_bits: u64, paid: u64| Tally {
            read_bits,
            paid,
            ..Tally::default()
        };
        // Three numbers of 16 bits: all their bits, two bits each when
        // they are one of four, nothing when they are given.
        let number = paid(48, 3);
        assert_eq!(kinds.free_as(0, &Pay::Read, &number), 48.0);
        assert_eq!(kinds.free_as(0, &Pay::Among(4), &number), 6.0);
        assert_eq!(kinds.free_as(0, &Pay::Fixed, &number), 0.0);
        // One of all the values of the width is the width.
        assert_eq!(kinds.free_as(0, &Pay::Among(1 << 16), &number), 48.0);
        // Five fields of three bits, one of two values each.
        let bits = paid(15, 5);
        assert_eq!(kinds.free_as(1, &Pay::Read, &bits), 15.0);
        assert_eq!(kinds.free_as(1, &Pay::Among(2), &bits), 5.0);
        assert_eq!(kinds.free_as(1, &Pay::Among(8), &bits), 15.0);
        // Bytes are no number: they are their bits, or nothing.
        let bytes = paid(80, 2);
        assert_eq!(kinds.free_as(2, &Pay::Among(4), &bytes), 80.0);
        assert_eq!(kinds.free_as(2, &Pay::Fixed, &bytes), 0.0);
        // Numbers in a row are paid as another field: they are not given.
        let row = paid(64, 8);
        assert_eq!(kinds.free_as(3, &Pay::Fixed, &row), 64.0);
        assert_eq!(kinds.free_as(3, &Pay::Among(2), &row), 64.0);
        // A field that the plan has not.
        assert_eq!(kinds.free_as(9, &Pay::Read, &number), 0.0);
    }

    #[test]
    fn the_values_that_a_field_paid_for_are_counted() {
        // Two numbers of one byte, then four numbers in a row that are
        // paid as the first field.
        let kinds = vec![
            Kind::Number(prim("u1")),
            Kind::Column {
                of: prim("u1"),
                each: 0,
            },
        ];
        let found = [(0, 0, 1), (0, 1, 2), (1, 2, 6)];
        let counts = coded(kinds, &[7, 7, 1, 2, 3, 4], &found);
        let paid: Vec<(u64, u64)> = counts
            .fields
            .iter()
            .map(|tally| (tally.paid, tally.read_bits))
            .collect();
        assert_eq!(paid, [(2, 16), (4, 32)]);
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

    /// A value that a run takes and that is not counted would be free: no
    /// score is made of it, in any build.
    #[test]
    fn a_value_that_is_not_counted_is_an_error_of_the_scorer() {
        let description = |valid: &str| {
            let fields =
                format!("  - {{id: n, type: u1{valid}}}\n  - {{id: rest, size-eos: true}}\n");
            trame_testing::lowering::library(&format!("meta: {{id: t}}\nseq:\n{fields}"))
        };
        // What the rules say of it, with one value less in what is counted.
        let ruled = |valid: &str, wrong: &dyn Fn(&mut Ruled)| {
            let library = description(valid);
            let parser = parser(&library).expect("a parser");
            let mut ruled = rules::rules(&library, parser.lowered()).expect("rules");
            wrong(&mut ruled);
            let read = Reader::new(&parser, &ruled)
                .possible(b"\x05abc")
                .expect("read");
            let mut counts = Counts::new(parser.lowered().fields.len());
            let coded = Coding::new(parser.lowered(), ruled).file(b"\x05abc", &read, &mut counts);
            coded.map_err(|field| {
                let why = field.of(parser.lowered());
                assert_eq!(why.lack, Lack::Fault);
                why.to_string()
            })
        };
        let wrong = Err(
            "an error of the scorer: a value that a run took and that is not \
            among those counted, in t/n"
                .to_string(),
        );
        // Three bytes are left, and it would say that five follow it.
        let sizes = |ruled: &mut Ruled| ruled.fits[0] = Fit::sizes(8, false, (1, 0), 1);
        assert_eq!(ruled("", &|_| {}), Ok(()));
        assert_eq!(ruled("", &sizes), wrong);
        let allowed = |ruled: &mut Ruled| {
            let some = ruled.allowed.iter_mut().flatten().next();
            some.expect("some values").listed = Some(vec![4, 6]);
        };
        let valid = ", valid: {any-of: [4, 5, 6]}";
        assert_eq!(ruled(valid, &|_| {}), Ok(()));
        assert_eq!(ruled(valid, &allowed), wrong);
    }

    #[test]
    fn a_file_that_one_run_reads_and_not_the_other_is_an_error_of_the_scorer() {
        let library = trame_testing::lowering::library(
            "meta: {id: t}\nseq:\n  - {id: tag, contents: AB}\n  - {id: name, type: strz, encoding: ASCII}\n",
        );
        let parser = parser(&library).expect("a parser");
        let ruled = rules::rules(&library, parser.lowered()).expect("rules");
        let reader = Reader::new(&parser, &ruled);
        let parsed = || parser.fields(b"ABx\0").expect("a run").expect("read");
        assert!(reader.asked(b"ABx\0", parsed()).is_ok());
        let Err(Fault::Scorer(why)) = reader.asked(b"AXx\0", parsed()) else {
            panic!("another file");
        };
        let construct = "a file that the engine reads and that is refused byte by byte";
        assert_eq!((why.construct.as_str(), why.lack), (construct, Lack::Fault));
        assert!(matches!(Fault::Scorer(why).of(3), NoScore::Unscored(_)));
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

    /// Where nothing takes what may come next at each byte, asking it all the
    /// same changes nothing: the rules of values and those of bytes are one
    /// code.
    #[test]
    fn what_may_come_next_agrees_with_the_rules_of_values() {
        use trame_testing::{descriptions, drawn::drawn};
        let compared = std::cell::Cell::new([0u64; 3]);
        drawn(3000, 200, |c| {
            // Most say something of the bytes and read what is left, so that
            // more files are read, and determined.
            let mut drawing = match c.one_in(2) {
                true => descriptions::Drawing::new(c),
                false => descriptions::Drawing::default(),
            };
            for (at, keys) in [
                "type: b4",
                "type: u1, valid: {max: 9}",
                "size: w1",
                "type: b12, valid: {any-of: [0, 1, 16, 17, 256, 257]}",
                "type: u2, valid: {in-enum: true}, enum: kinds",
                "type: u1, repeat: expr, repeat-expr: 2, valid: {min: 1}",
                "type: u2le",
            ]
            .into_iter()
            .enumerate()
            {
                if at < 3 || c.one_in(3) {
                    drawing.then(&format!("w{at}"), keys);
                }
            }
            if !c.one_in(4) {
                drawing.then("rest", "size-eos: true");
            }
            let text = drawing.written();
            let file = descriptions::file(c, 24);
            let library = trame_testing::lowering::library(&text);
            let Ok(said) = rules::Said::of(&library) else {
                return;
            };
            let Ok(parser) = parser(&library) else {
                return;
            };
            let rules = || said.rules(parser.lowered());
            let (Ok(mut one), Ok(other)) = (rules(), rules()) else {
                return;
            };
            if one.asks || next::lacking(&parser.lowered().plan).is_some() {
                return;
            }
            one.asks = true;
            let taken = |ruled: Ruled| {
                let read = Reader::new(&parser, &ruled).possible(&file).ok()?;
                let mut counts = Counts::new(parser.lowered().fields.len());
                let coded = Coding::new(parser.lowered(), ruled).file(&file, &read, &mut counts);
                coded.expect("values that are counted");
                Some((counts, read.asks.map(|asks| asks.wholes.len())))
            };
            let (Some((asked, wholes)), Some((ruled, _))) = (taken(one), taken(other)) else {
                return;
            };
            let same = |one: f64, other: f64| (one - other).abs() < 1e-9 * one.max(1.0);
            assert!(
                same(asked.free_bits, ruled.free_bits) && same(asked.bits, ruled.bits),
                "{} and {}, {} and {}: {text}{file:?}",
                asked.free_bits,
                ruled.free_bits,
                asked.bits,
                ruled.bits
            );
            let [files, whole, determined] = compared.get();
            let given = 8.0 * file.len() as f64 - ruled.free_bits;
            compared.set([
                files + 1,
                whole + wholes.unwrap_or(0) as u64,
                determined + u64::from(given > 0.0),
            ]);
        });
        let [files, whole, determined] = compared.get();
        assert!(
            files > 50 && whole > 100 && determined > 50,
            "{files} {whole} {determined}"
        );
    }
}
