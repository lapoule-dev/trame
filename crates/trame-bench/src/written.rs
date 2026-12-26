//! The files of the corpus written back, with no change and with changes
//! drawn at random, and what that gave as a Markdown report.
//!
//! With no change a file has to give its bytes again. A change takes one
//! field that holds no other and gives it a value of the same kind, of
//! another length for a text or bytes. What is written was read again by the
//! engine ([`Parser::write_fields`]). It is held here to more: each field
//! that was not changed, and that nothing says was, has the bytes that it
//! had, and those that were changed have the value they were given.
//!
//! The same corpus, descriptions, seed and count give the same report.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;
use std::fs;
use std::num::NonZero;
use std::path::Path;

use trame_cli::{Change, NotWritten, Parser, Put};
use trame_core::lower::{Field, Reading};
use trame_core::plan::{Parsed, Span};
use trame_core::prim::Kind;

use crate::manifest::Entry;
use crate::read::Parsers;
use crate::store;
use crate::swapped;

/// The largest file that is changed.
pub const CHANGED: usize = 1 << 20;

/// What came of the changes of the files of a type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub files: usize,
    /// How many gave their bytes again with no change.
    pub same: usize,
    pub tried: usize,
    pub written: usize,
    /// How many of these changed other fields too.
    pub followed: usize,
    /// Why the others were not, each with how many.
    pub refused: BTreeMap<String, usize>,
    /// What is wrong, each with how to see it again.
    pub wrong: Vec<String>,
}

/// Numbers that look drawn at random, and are the same for one seed.
pub(crate) struct Drawn(u64);

impl Drawn {
    pub(crate) fn new(seed: u64) -> Drawn {
        Drawn(seed)
    }

    fn next(&mut self) -> u64 {
        // SplitMix64.
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut word = self.0;
        word = (word ^ (word >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        word ^ (word >> 31)
    }

    pub(crate) fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound.max(1) as u64) as usize
    }
}

/// Another value for a field of these bytes, or nothing for one that holds
/// others or that no value is written for.
fn other(field: &Field, bytes: &[u8], drawn: &mut Drawn) -> Option<Put> {
    let letters = |drawn: &mut Drawn, long: usize| -> Vec<u8> {
        (0..long).map(|_| b'a' + drawn.below(26) as u8).collect()
    };
    let long = (bytes.len() + drawn.below(9)).saturating_sub(4);
    match &field.reading {
        Reading::Number(prim) => {
            let word = prim.read(bytes)?;
            let step = 1 + drawn.below(5) as i128;
            Some(match prim.kind() {
                Kind::Float => Put::Float(drawn.below(1000) as f64 / 8.0),
                Kind::Unsigned => Put::Int((i128::from(word) - step).max(0)),
                Kind::Signed => Put::Int(i128::from(word as i64).saturating_sub(step).max(0)),
            })
        }
        Reading::Bits { width, .. } => {
            let bound = 1u64.checked_shl(u32::from(*width)).unwrap_or(u64::MAX);
            Some(Put::Int(i128::from(drawn.next() % bound)))
        }
        Reading::Bytes(_) => Some(Put::Bytes(letters(drawn, long))),
        Reading::Text { .. } => {
            let text = letters(drawn, long);
            Some(Put::Str(text.into_iter().map(char::from).collect()))
        }
        _ => None,
    }
}

/// Whether a field is worth what it was given: the start of its bytes for a
/// text in an encoding of one byte for each letter and for bytes.
fn is_worth(field: &Field, bytes: &[u8], to: &Put) -> bool {
    match (&field.reading, to) {
        (Reading::Number(prim), Put::Int(number)) => {
            let word = prim.read(bytes);
            word.is_some_and(|word| match prim.kind() {
                Kind::Signed => i128::from(word as i64) == *number,
                _ => i128::from(word) == *number,
            })
        }
        (Reading::Bytes(_), Put::Bytes(value)) => bytes.starts_with(value),
        // Any other is held by the units of `trame_core::write`.
        _ => true,
    }
}

/// Whether two fields are read from the same bytes, or from some that are
/// decoded from the same ones.
pub(crate) fn share(parsed: &Parsed, one: &Span, other: &Span) -> bool {
    // The stream of the bytes, then the one that it is decoded from.
    let places = |span: &Span| {
        let mut all = vec![];
        let mut at = Some(span.start..span.end);
        while let Some(range) = at {
            let stream = parsed
                .streams
                .iter()
                .rposition(|one| one.start <= range.start);
            at = stream.map(|stream| parsed.streams[stream].read.clone());
            at = at.filter(|read| !read.is_empty());
            all.push((stream, range));
        }
        all
    };
    let others = places(other);
    let same = places(one).into_iter().find_map(|(stream, range)| {
        let there = others.iter().find(|(other, _)| *other == stream)?;
        Some((range, there.1.clone()))
    });
    same.is_some_and(|(one, other)| one.start < other.end && other.start < one.end)
}

/// The first field that is not what it was, or what it was to be.
fn differs(
    parser: &Parser,
    (input, parsed): (&[u8], &Parsed),
    (written, again): (&[u8], &Parsed),
    changed: &Change,
    followed: &[usize],
) -> Option<usize> {
    let fields = &parser.lowered().fields;
    let made = |parsed: &Parsed, start: u64| {
        let mut streams = parsed.streams.iter().rev();
        streams
            .find(|one| one.start <= start)
            .is_some_and(|one| one.is_made())
    };
    if again.spans.len() != parsed.spans.len() {
        return Some(parsed.spans.len());
    }
    (0..parsed.spans.len()).find(|index| {
        let (old, new) = (&parsed.spans[*index], &again.spans[*index]);
        let field = &fields[old.field as usize];
        if old.inside != 0
            || matches!(field.reading, Reading::Worth(_) | Reading::LeftOut(_))
            || followed.contains(index)
            || made(parsed, old.start)
        {
            return false;
        }
        let bytes = again.bytes(written, new).unwrap_or_default();
        if *index == changed.field {
            return !is_worth(field, bytes, &changed.to);
        }
        let was = parsed.bytes(input, old).unwrap_or_default();
        // Bits of the same bytes, and fields that read the bytes again.
        let shares = |other: usize| share(parsed, old, &parsed.spans[other]);
        bytes != was && !shares(changed.field) && !followed.iter().any(|one| shares(*one))
    })
}

/// Why something is not written, by what the reason has that is not of one
/// file.
pub(crate) fn why(not: &NotWritten) -> String {
    // What it says of a truth, before the expression.
    let truth = |why: &str| {
        let (of, _) = why.split_once(": ")?;
        let (_, told) = of.split_once(" is ")?;
        told.contains(", and ").then(|| format!("it is {told}"))
    };
    match not {
        // What follows the last colon is the reason.
        NotWritten::Refused(why) => truth(why).unwrap_or_else(|| match why.rsplit_once(": ") {
            Some((_, why)) => why.to_string(),
            None => "what it says is said by something else".into(),
        }),
        NotWritten::ReadsAnother(Some(_)) => "it would be read otherwise".into(),
        NotWritten::ReadsAnother(None) => "it would not be read".into(),
        NotWritten::NotWorth(_) => "what comes would be worth something else".into(),
        NotWritten::NotBeside(_) => "what no value says of what comes has no place there".into(),
        NotWritten::Unheld(_) => "a relation would not hold".into(),
        NotWritten::Change(_, why) => why.clone(),
        why => why.to_string(),
    }
}

/// Writes one file back with no change, then with `count` changes.
pub fn file(parser: &Parser, name: &str, input: &[u8], seed: u64, count: usize, to: &mut Tally) {
    let Ok(Some(parsed)) = parser.fields(input) else {
        return;
    };
    to.files += 1;
    match parser.write_fields(input, &parsed, &[]) {
        Ok(same) if same.bytes == input && same.followed.is_empty() => to.same += 1,
        Ok(_) => to.wrong.push(format!("{name}: other bytes with no change")),
        Err(why) => to.wrong.push(format!("{name}: with no change: {why}")),
    }
    if input.len() > CHANGED || parsed.spans.is_empty() {
        return;
    }
    let fields = &parser.lowered().fields;
    let mut drawn = Drawn(seed ^ input.len() as u64);
    for _ in 0..count {
        // One field in many holds none: a few tries find one.
        let change = (0..64).find_map(|_| {
            let index = drawn.below(parsed.spans.len());
            let span = &parsed.spans[index];
            let bytes = parsed.bytes(input, span)?;
            let to = other(&fields[span.field as usize], bytes, &mut drawn)?;
            Some(Change {
                field: index,
                number: None,
                to,
            })
        });
        let Some(change) = change else {
            return;
        };
        to.tried += 1;
        let written = match parser.write_fields(input, &parsed, std::slice::from_ref(&change)) {
            Ok(written) => written,
            Err(why) => {
                *to.refused.entry(self::why(&why)).or_default() += 1;
                continue;
            }
        };
        to.written += 1;
        to.followed += usize::from(!written.followed.is_empty());
        let found = (&written.bytes[..], &written.fields);
        if let Some(index) = differs(parser, (input, &parsed), found, &change, &written.followed) {
            let path = |index| parser.path_of(&parsed, index);
            to.wrong.push(format!(
                "{name}: {} to {:?}: {} is not what it was to be",
                path(change.field),
                change.to,
                path(index),
            ));
        }
    }
}

/// The files of a corpus, by their types: those whose type has a
/// description. `elements`: what changes are the elements of their lists
/// ([`crate::swapped`]), and not the values of fields.
pub fn corpus(
    entries: &[Entry],
    store: &Path,
    descriptions: &Path,
    (seed, count): (u64, usize),
    elements: bool,
) -> BTreeMap<String, Tally> {
    by_type(
        entries,
        store,
        descriptions,
        |[_, parser], name, input, to| match elements {
            true => swapped::file(parser, name, input, seed, count, to),
            false => file(parser, name, input, seed, count, to),
        },
    )
}

/// What each file of a corpus gives, by their types: the parsers are those of
/// the reference engine and of compiled code. The types are read side by side.
pub fn by_type<T: Default + Send + PartialEq>(
    entries: &[Entry],
    store: &Path,
    descriptions: &Path,
    file: impl Fn([&Parser; 2], &str, &[u8], &mut T) + Sync,
) -> BTreeMap<String, T> {
    by_type_on(
        trame_cli::batch::cores(),
        entries,
        store,
        descriptions,
        file,
    )
}

/// As [`by_type`], with so many types at a time.
pub(crate) fn by_type_on<T: Default + Send + PartialEq>(
    cores: NonZero<usize>,
    entries: &[Entry],
    store: &Path,
    descriptions: &Path,
    file: impl Fn([&Parser; 2], &str, &[u8], &mut T) + Sync,
) -> BTreeMap<String, T> {
    let mut types: HashMap<&str, Vec<&Entry>> = HashMap::new();
    for entry in entries {
        types.entry(&entry.kind).or_default().push(entry);
    }
    let types: Vec<(&str, Vec<&Entry>)> = types.into_iter().collect();
    let of = |at: usize| {
        let (kind, entries) = &types[at];
        let mut tally = T::default();
        let parsers = Parsers::new(descriptions, kind);
        if let (Ok(reference), Ok(compiled)) = (parsers.reference, parsers.compiled) {
            for entry in entries {
                if let Ok(input) = fs::read(store::place(store, entry)) {
                    file([&reference, &compiled], &entry.path, &input, &mut tally);
                }
            }
        }
        tally
    };
    let mut all = BTreeMap::new();
    trame_cli::batch::in_order(types.len(), cores, of, |at, tally| {
        if tally != T::default() {
            all.insert(types[at].0.to_string(), tally);
        }
        std::ops::ControlFlow::Continue(())
    });
    all
}

/// The report.
pub fn render(all: &BTreeMap<String, Tally>) -> String {
    let mut text = String::from(
        "| Type | Files | Same bytes | Changes | Written | Others changed too |\n|---|---:|---:|---:|---:|---:|\n",
    );
    let mut sum = Tally::default();
    for (kind, tally) in all {
        let Tally {
            files,
            same,
            tried,
            written,
            followed,
            ..
        } = tally;
        let _ = writeln!(
            text,
            "| {kind} | {files} | {same} | {tried} | {written} | {followed} |"
        );
        sum.files += files;
        sum.same += same;
        sum.tried += tried;
        sum.written += written;
        sum.followed += followed;
        for (why, count) in &tally.refused {
            *sum.refused.entry(why.clone()).or_default() += count;
        }
        sum.wrong
            .extend(tally.wrong.iter().map(|wrong| format!("{kind}: {wrong}")));
    }
    let Tally {
        files,
        same,
        tried,
        written,
        followed,
        ..
    } = sum;
    let _ = writeln!(
        text,
        "| **all** | {files} | {same} | {tried} | {written} | {followed} |"
    );
    let mut refused: Vec<_> = sum.refused.into_iter().collect();
    refused.sort_by_key(|(why, count)| (std::cmp::Reverse(*count), why.clone()));
    text.push_str("\n| Why a change is not written | Changes |\n|---|---:|\n");
    for (why, count) in refused {
        let _ = writeln!(text, "| {why} | {count} |");
    }
    let _ = writeln!(text, "\nWrong: {}", sum.wrong.len());
    for wrong in sum.wrong {
        let _ = writeln!(text, "- {wrong}");
    }
    text
}
