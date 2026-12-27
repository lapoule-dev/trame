//! A format of the battery: its truth, and as many files of it as are asked.
//!
//! The truth is a description that the model holds. A file is made by the
//! writer from values that were drawn with the description
//! ([`super::piece`]), then read by the truth to its last byte and written
//! again to the same bytes: a file of which this is not so is a
//! [`Fault`], and is never passed over in silence.

use std::collections::{BTreeMap, HashSet};
use std::fmt;
use std::num::NonZero;
use std::ops::ControlFlow;
use std::sync::Arc;

use trame_cli::{Engine, Leaf, Making, Parser, batch};
use trame_core::hash::Hash;
use trame_core::model::{Attr, InstanceBody, Library, Type, What};
use trame_core::plan::{Parsed, Stream};
use trame_core::write::Put;

use super::families::Family;
use super::piece::{Bound, Draw, Piece, Place, Role, Says, Values};
use super::rng::{Rng, mix};

/// The longest that a file of the battery is, in bytes.
pub const MAX_FILE: usize = 64 * 1024;

/// How many times a file is drawn again at most, when it is too long or the
/// same as another.
pub const TRIES: u64 = 8;

/// How many files of a format a search may see, and how many are held.
pub const SEEN: usize = 200;
pub const HELD: usize = 100;

/// The first files of a format have nothing that is rare in it: a claim
/// that holds of them may fail on the others.
pub const NEVER_RARE: usize = 20;

/// A format with its truth.
pub struct Format {
    /// Made from its family, its level and its seed.
    pub name: String,
    pub family: Family,
    pub level: u8,
    pub seed: u64,
    /// The description that says what a file of the format is.
    pub truth: Library,
    /// Whether the writer makes every byte of its files. When not, some
    /// bytes are encoded by the code of the battery ([`Format::coded`]).
    pub by_writer: bool,
    /// The fields that code encodes, by their paths.
    pub coded: Vec<String>,
    /// The fields that read again, in sequence, bytes that other fields
    /// read at a position: the truth has them so that it reads a file to
    /// its last byte, and the writer is not given them.
    pub again: Vec<String>,
    /// What each field is for, by its path as a leaf tells it:
    /// `first::nested/name`. A field that is not here holds a payload, or
    /// is a constant.
    pub roles: BTreeMap<String, Role>,
    /// What says what: the path of a field, and that of the one it speaks
    /// of.
    pub relations: Vec<(Says, String, String)>,
    /// What about one file in a hundred has, and none of the first
    /// [`NEVER_RARE`].
    pub rare: Vec<String>,
    /// What it is made of, in words.
    pub notes: Vec<String>,
    values: Values,
    reader: Parser,
    writer: Parser,
}

/// Why a file of a format is not what it should be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// No values could be drawn.
    NotDrawn(String),
    /// The writer makes no file from the values.
    NotMade(String),
    /// The writer made a file in which something does not hold.
    Unheld(String),
    /// The truth refuses the file: it does not read it to its last byte,
    /// the file is not written again to the same bytes, or something that
    /// the truth states of it does not hold.
    NotPossible(String),
    /// Every draw was longer than [`MAX_FILE`].
    TooLong(usize),
    /// Every draw was a file that the format has already.
    Same,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::NotDrawn(why) => write!(f, "not drawn: {why}"),
            Fault::NotMade(why) => write!(f, "not made: {why}"),
            Fault::Unheld(why) => write!(f, "made with what does not hold: {why}"),
            Fault::NotPossible(why) => write!(f, "not possible: {why}"),
            Fault::TooLong(size) => write!(
                f,
                "{size} bytes after {TRIES} draws, and {MAX_FILE} is the most"
            ),
            Fault::Same => write!(f, "the same file after {TRIES} draws"),
        }
    }
}

impl std::error::Error for Fault {}

/// The path of a field as a leaf tells it ([`Leaf::path`]).
fn path(root: &str, place: &Place) -> String {
    match (place.holder.as_str(), place.holder.strip_prefix('=')) {
        ("", _) => format!("{root}/{}", place.field),
        (_, Some(composite)) => format!("{composite}/{}", place.field),
        (holder, None) => format!("{root}::{holder}/{}", place.field),
    }
}

/// The same field as plain bytes: what the writer is given of a field that
/// code encodes.
fn plainly(attr: &mut Attr) {
    attr.what = What::Bytes;
    attr.layers.clear();
    attr.process = None;
}

/// The field of this name among those of a type, read in order or on
/// demand.
fn field_mut<'a>(ty: &'a mut Type, name: &str) -> Option<&'a mut Attr> {
    let Type { seq, instances, .. } = ty;
    let read = instances.iter_mut().filter_map(|one| match &mut one.body {
        InstanceBody::Read { attr, .. } if one.id == name => Some(&mut **attr),
        _ => None,
    });
    let named = seq
        .iter_mut()
        .filter(|attr| attr.id.as_deref() == Some(name));
    named.chain(read).next()
}

/// A type of a library by the name that a place gives it: the first type
/// when the name is empty, a composite after `=`, else a type of the first.
fn type_mut<'a>(library: &'a mut Library, holder: &str) -> Option<&'a mut Type> {
    if let Some(composite) = holder.strip_prefix('=') {
        let others = library.roots.iter_mut().skip(1);
        return others.into_iter().find(|ty| ty.id == composite);
    }
    let first = library.roots.first_mut()?;
    match holder {
        "" => Some(first),
        holder => first.types.iter_mut().find(|ty| ty.id == holder),
    }
}

/// The description that a first type and composites make, and the same as
/// the writer is given it: the fields that code encodes are plain bytes
/// there, and those that only the truth has are not there.
pub fn described(
    first: Type,
    composites: &[Type],
    coded: &[Place],
    unwritten: &[Place],
) -> Result<(Library, Library), Bound> {
    let name = first.id.clone();
    let mut truth = Library::alone(first);
    for composite in composites {
        truth.define(composite.clone());
    }
    let mut written = truth.clone();
    let no_field = |place: &Place| {
        let place = path(&name, place);
        Bound::NotDrawn(format!("{place}: no such field"))
    };
    for place in coded {
        let attr = type_mut(&mut written, &place.holder);
        let attr = attr.and_then(|ty| field_mut(ty, &place.field));
        plainly(attr.ok_or_else(|| no_field(place))?);
    }
    for place in unwritten {
        let ty = type_mut(&mut written, &place.holder).ok_or_else(|| no_field(place))?;
        let before = ty.seq.len();
        ty.seq
            .retain(|attr| attr.id.as_deref() != Some(place.field.as_str()));
        if ty.seq.len() == before {
            return Err(no_field(place));
        }
    }
    Ok((truth, written))
}

/// Why a file is not what a description says, without what was found
/// there.
fn not_so(parser: &Parser, file: &[u8]) -> String {
    let why = parser.explain(file).ok().flatten();
    let Some((why, first)) = why.as_ref().and_then(|why| Some((why, why.tries.first()?))) else {
        return "not read: it is not what the description says".into();
    };
    let place = match first.field.as_str() {
        "" => format!("at byte {}", why.at),
        field => format!("at byte {}, in {field}", why.at),
    };
    let reason = first.reason.split(", found ").next().unwrap_or_default();
    format!("not read: {place}: {reason}")
}

/// Why nobody can say that a description reads a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unread {
    /// The description refuses it: it does not read it, or it states of it
    /// something that does not hold.
    Refused(String),
    /// The engine gave up on it: whether the description reads it is not
    /// known. It is neither read nor refused, and is counted apart.
    GaveUp(String),
}

impl fmt::Display for Unread {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Unread::Refused(why) => write!(f, "{why}"),
            Unread::GaveUp(why) => write!(f, "the engine gave up: {why}"),
        }
    }
}

/// The fields of a file that a description reads, or why it does not read
/// it. A description **reads** a file when all this holds, and none of it
/// asks what a description costs:
///
/// - the reference engine finds the fields of the file, without giving up,
///   and gets to its last byte;
/// - nothing that is read at a position was left out of it: the engine
///   leaves out what it cannot read there and goes on, and here that file
///   is not read;
/// - the writer makes the same bytes again from the values of these fields
///   and from what no value says: a description that reads a file and
///   could not have written it does not say what the file is.
pub fn found(parser: &Parser, file: &[u8]) -> Result<Parsed, Unread> {
    let parsed = parser.fields(file);
    let parsed = parsed.map_err(|why| Unread::GaveUp(why.to_string()))?;
    let parsed = parsed.ok_or_else(|| Unread::Refused(not_so(parser, file)))?;
    let refused = |why: String| Err(Unread::Refused(why));
    if parsed.end != file.len() {
        return refused(format!("{} bytes read of {}", parsed.end, file.len()));
    }
    if let Some(left_out) = parser.left_out(&parsed).first() {
        return refused(format!("left out: {left_out}"));
    }
    let not_made = |why: String| Unread::Refused(format!("not made again: {why}"));
    let values = parser.values(file, &parsed);
    let values = values.map_err(|why| not_made(why.to_string()))?;
    let data = Put::from(values.contents.root());
    let rest = parser.rest(file, &parsed);
    let rest = rest.map_err(|why| not_made(why.to_string()))?;
    let how = Making {
        rest: Some(&rest),
        adjust: false,
    };
    let made = parser.make_with(&data, &how);
    match made.map_err(|why| not_made(why.to_string()))?.bytes == file {
        true => Ok(parsed),
        false => refused("made again with other bytes".into()),
    }
}

/// The leaves of a file under a description that reads it ([`found`]), or
/// why it does not.
pub fn read(parser: &Parser, file: &[u8]) -> Result<Vec<Leaf>, Unread> {
    Ok(parser.leaves(file, &found(parser, file)?))
}

/// The leaves of a file under a description that does not refuse it, or
/// why it refuses it: it does not read it ([`found`]), or something that it
/// states of it does not hold, as a checksum.
///
/// A file that is not written again to the same bytes is refused. One that
/// the engine gives up on, or of which it cannot check what is stated, is
/// not: nobody knows. That the scorer has no price for a description is no
/// refusal: nothing here asks it.
pub fn accepted(parser: &Parser, file: &[u8]) -> Result<Vec<Leaf>, Unread> {
    let parsed = found(parser, file).map_err(|why| match why {
        Unread::Refused(why) => Unread::Refused(format!("it does not read it: {why}")),
        gave_up @ Unread::GaveUp(_) => gave_up,
    })?;
    let unheld = parser.unheld(file, &parsed);
    match unheld.map_err(|why| why.to_string()).as_deref() {
        Ok([]) => Ok(parser.leaves(file, &parsed)),
        Ok([first, ..]) => Err(Unread::Refused(format!(
            "it states of it what does not hold: {first}"
        ))),
        Err(why) => Err(Unread::GaveUp(format!(
            "what it states of it is not checked: {why}"
        ))),
    }
}

/// Why a description refuses a file, when it does ([`accepted`]): nothing
/// of one that the engine gave up on.
pub fn refused(parser: &Parser, file: &[u8]) -> Option<String> {
    match accepted(parser, file) {
        Err(Unread::Refused(why)) => Some(why),
        Ok(_) | Err(Unread::GaveUp(_)) => None,
    }
}

/// Whether a description refuses a file ([`refused`]).
pub fn refuses(parser: &Parser, file: &[u8]) -> bool {
    refused(parser, file).is_some()
}

/// Why the truth of a format does not accept one of its files, the first
/// that it does not: a file of a format is one that its truth accepts, so
/// that nothing is measured against a truth that has any.
pub(super) fn not_own<'a>(
    truth: &Parser,
    files: impl IntoIterator<Item = &'a &'a [u8]>,
) -> Option<String> {
    let mut files = files.into_iter();
    let why = files.find_map(|file| accepted(truth, file).err())?;
    Some(match why {
        Unread::Refused(why) => format!("the truth refuses a file of its format: {why}"),
        Unread::GaveUp(why) => {
            format!("the engine gave up on a file of the format under its truth: {why}")
        }
    })
}

/// Bytes of a file that a description reads through a decoding: the body
/// of a field under a `process` or under a layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coded {
    pub start: usize,
    pub end: usize,
    /// The path of the field, as a leaf tells it; empty when the run read
    /// no field where the decoded stream starts.
    pub field: String,
}

/// The encoded bodies of a file under a description: each run of bytes of
/// the file that the run decoded a stream from, in their order. What is
/// decoded from a stream, as under a second layer, is not in the file and
/// is not here. None in a file that the description does not read.
pub fn encoded(parser: &Parser, file: &[u8]) -> Vec<Coded> {
    let Ok(Some(parsed)) = parser.fields(file) else {
        return Vec::new();
    };
    let len = file.len() as u64;
    let names = &parser.lowered().plan.fields;
    // A stream that was made is decoded from no byte, as one of an empty
    // body is: neither is a run of bytes of the file.
    let decoded = |stream: &&Stream| stream.read.start < stream.read.end;
    // The field of a body is the first that is read where the stream that
    // was decoded from it starts, or under a second layer where the stream
    // decoded from that one starts.
    let field = |stream: &Stream| {
        let mut at = stream.start;
        for _ in 0..=parsed.streams.len() {
            if let Some(span) = parsed.spans.iter().find(|span| span.start == at) {
                return names.get(span.field as usize).cloned();
            }
            let under = |next: &&Stream| decoded(next) && next.read.start == at;
            at = parsed.streams.iter().find(under)?.start;
        }
        None
    };
    let in_file = |stream: &&Stream| decoded(stream) && stream.read.end <= len;
    let mut all: Vec<Coded> = (parsed.streams.iter().filter(in_file))
        .map(|stream| Coded {
            start: stream.read.start as usize,
            end: stream.read.end as usize,
            field: field(stream).unwrap_or_default(),
        })
        .collect();
    all.sort_by_key(|coded| (coded.start, coded.end));
    all.dedup_by_key(|coded| (coded.start, coded.end));
    all
}

/// A parser that the reference engine runs, or why the description gives
/// none.
pub fn parser(library: &Library) -> Result<Parser, Bound> {
    Parser::new(library, Engine::Reference).map_err(|error| Bound::Refused(error.to_string()))
}

impl Format {
    /// The format that a piece is, alone in a file.
    pub fn of(
        name: String,
        (family, level, seed): (Family, u8, u64),
        piece: Piece,
    ) -> Result<Format, Bound> {
        let root = Type {
            id: name.clone(),
            seq: piece.seq,
            instances: piece.instances,
            types: piece.types,
            enums: piece.enums,
            ..Type::default()
        };
        let (truth, written) = described(root, &piece.composites, &piece.coded, &piece.unwritten)?;
        let roles = piece.roles.iter();
        let relations = piece.relations.iter();
        Ok(Format {
            reader: parser(&truth)?,
            writer: parser(&written)?,
            truth,
            by_writer: piece.coded.is_empty(),
            coded: piece.coded.iter().map(|place| path(&name, place)).collect(),
            again: (piece.unwritten.iter())
                .map(|place| path(&name, place))
                .collect(),
            roles: roles
                .map(|(place, role)| (path(&name, place), *role))
                .collect(),
            relations: relations
                .map(|one| (one.says, path(&name, &one.field), path(&name, &one.of)))
                .collect(),
            rare: piece.rare,
            notes: piece.notes,
            values: {
                let fields = piece.fields;
                Arc::new(move |draw| Ok(Put::Map(fields(draw)?)))
            },
            name,
            family,
            level,
            seed,
        })
    }

    /// A format whose truth is a description that is given whole, with what
    /// draws the values of a file of it.
    pub fn whole(
        name: String,
        (family, level, seed): (Family, u8, u64),
        truth: Library,
        values: Values,
        notes: Vec<String>,
    ) -> Result<Format, Bound> {
        Ok(Format {
            reader: parser(&truth)?,
            writer: parser(&truth)?,
            truth,
            by_writer: true,
            coded: Vec::new(),
            again: Vec::new(),
            roles: BTreeMap::new(),
            relations: Vec::new(),
            rare: Vec::new(),
            notes,
            values,
            name,
            family,
            level,
            seed,
        })
    }

    /// The parser of the truth, which the reference engine runs.
    pub fn reader(&self) -> &Parser {
        &self.reader
    }

    /// Whether the file at this place has what is rare in the format: none
    /// of the first [`NEVER_RARE`], one at least of the files seen after
    /// them, one at least of the files held, and about one in a hundred of
    /// all the others.
    pub fn is_rare(&self, index: usize) -> bool {
        if index < NEVER_RARE {
            return false;
        }
        let seen = NEVER_RARE as u64 + mix(self.seed, 0xa) % (SEEN - NEVER_RARE) as u64;
        let held = SEEN as u64 + mix(self.seed, 0xb) % HELD as u64;
        let index = index as u64;
        index == seen || index == held || mix(self.seed, 0x100 + index).is_multiple_of(100)
    }

    /// The file at a place, drawn for the `again`-th time. It is made by the
    /// writer, and is [`MAX_FILE`] bytes at most.
    fn drawn(&self, index: usize, again: u64) -> Result<Vec<u8>, Fault> {
        let mut size = 0;
        for attempt in 0..TRIES {
            let seed = mix(mix(self.seed, index as u64), again * TRIES + attempt);
            let mut rng = Rng::new(seed);
            // A file that was too long is drawn smaller.
            let scale = (rng.below(8) as u32).saturating_sub(attempt as u32);
            let mut draw = Draw {
                rng: &mut rng,
                rare: self.is_rare(index),
                scale,
            };
            let values = (self.values)(&mut draw).map_err(Fault::NotDrawn)?;
            let made = self.writer.make(&values);
            let made = made.map_err(|why| Fault::NotMade(why.to_string()))?;
            if let Some(unheld) = made.unheld.first() {
                return Err(Fault::Unheld(format!("{unheld:?}")));
            }
            if let Some(not_so) = made.not_so.first() {
                return Err(Fault::Unheld(format!("{not_so:?}")));
            }
            if made.bytes.len() <= MAX_FILE {
                return Ok(made.bytes);
            }
            size = made.bytes.len();
        }
        Err(Fault::TooLong(size))
    }

    /// The file at a place, whatever the others are.
    pub fn file(&self, index: usize) -> Result<Vec<u8>, Fault> {
        self.drawn(index, 0)
    }

    /// The leaves of a file under the truth, which does not refuse it
    /// ([`accepted`]): a file of which it is an error is not one of the
    /// format.
    pub fn leaves(&self, file: &[u8]) -> Result<Vec<Leaf>, Fault> {
        accepted(&self.reader, file).map_err(|why| Fault::NotPossible(why.to_string()))
    }

    /// The first files of the format, each with its leaves, drawn on so many
    /// threads. No two are the same: one that is the same as
    /// another before it is drawn again, [`TRIES`] times at most. Each is
    /// possible, or is a fault that is told with its place.
    pub fn files(&self, count: usize, threads: NonZero<usize>) -> Vec<Result<Made, Fault>> {
        let mut all = Vec::with_capacity(count);
        let mut known = HashSet::new();
        let one = |index: usize, again: u64| {
            let bytes = self.drawn(index, again)?;
            let leaves = self.leaves(&bytes)?;
            Ok(Made { bytes, leaves })
        };
        batch::in_order(
            count,
            threads,
            |index| one(index, 0),
            |index, mut made: Result<Made, Fault>| {
                let mut again = 0;
                while let Ok(file) = &made
                    && !known.insert(Hash::of(&file.bytes))
                {
                    again += 1;
                    made = match again < TRIES {
                        true => one(index, again),
                        false => Err(Fault::Same),
                    };
                }
                all.push(made);
                ControlFlow::Continue(())
            },
        );
        all
    }
}

/// A file of a format.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub bytes: Vec<u8>,
    /// Its leaves under the truth ([`trame_cli::Parser::leaves`]).
    pub leaves: Vec<Leaf>,
}
