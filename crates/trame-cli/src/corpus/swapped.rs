//! The files of the corpus written back with elements that go and that come,
//! drawn at random: one of a list is taken out, a copy of one comes at
//! another place or in the place of another, and a field that is there at
//! times is taken out. The report is that of [`super::written`].
//!
//! What is written was read again by the engine ([`Parser::edit`]). It is held
//! here to more, from the file as it was read before:
//!
//! - its values are those of the file, with these elements and without those,
//!   but for the fields that are told to have followed and for what the
//!   description works out;
//! - its bytes are those of the file, in the same way.
//!
//! What is copied goes with what no value says of it, as `parse --whole`
//! prints it.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use crate::{Comes, Edit, NotWritten, Parser, Put, Rewritten, given};
use trame_core::lower::Reading;
use trame_core::plan::{Parsed, Span};
use trame_core::write::Left;

use super::written::{CHANGED, Drawn, Tally, share, why};

/// A file and what is known of it.
struct Of<'f> {
    parser: &'f Parser,
    input: &'f [u8],
    parsed: Parsed,
    values: Put,
    left: Left,
    /// The lists that have an element, by their places among the fields.
    lists: Vec<usize>,
    /// What stands in the file.
    fields: Vec<usize>,
}

/// What is done to one list, by the places of the file.
#[derive(Debug)]
struct Draw {
    /// The list, or what is taken out: a field, or an element of a list.
    at: usize,
    path: String,
    goes: Option<usize>,
    /// The list that a copy comes from, which of its elements it is, and
    /// before which one it comes.
    comes: Option<(usize, usize, usize)>,
    /// Whether what comes is the new value of what was there.
    is_put: bool,
    is_field: bool,
}

/// A step of a path: `a[1]` is a name, then a number.
fn steps(path: &str) -> impl Iterator<Item = Result<usize, &str>> {
    path.split('.').flat_map(|part| {
        let (name, places) = part.split_once('[').unwrap_or((part, ""));
        let places = places.split(['[', ']']).filter(|place| !place.is_empty());
        let places = places.map(|place| Ok(place.parse().expect("a place")));
        [Err(name)].into_iter().chain(places)
    })
}

/// The value that a path leads to, and what none says of it.
fn value<'p>(mut value: &'p Put, left: &Left, path: &str) -> Option<(&'p Put, Left)> {
    let mut left = Some(left);
    for step in steps(path) {
        let place;
        (place, value) = match (value, step) {
            (Put::List(items), Ok(nth)) => (nth, items.get(nth)?),
            (Put::Map(items), Err(name)) => {
                let place = items.iter().position(|(one, _)| one == name)?;
                (place, &items[place].1)
            }
            _ => return None,
        };
        left = left.and_then(|left| left.inside.get(&place));
    }
    Some((value, left.cloned().unwrap_or_default()))
}

impl<'f> Of<'f> {
    /// Nothing when the values of the file are not printed.
    fn new(parser: &'f Parser, input: &'f [u8], parsed: Parsed) -> Option<Of<'f>> {
        let json = parser.data(input).ok()??.json;
        let rest = parser.rest(input, &parsed).ok();
        let whole = rest.and_then(|rest| given::whole(&json, &rest));
        let given = given::values(whole.as_ref().unwrap_or(&json)).ok()?;
        let has_elements = |index: &usize| {
            let span = &parsed.spans[*index];
            match &parser.lowered().fields[span.field as usize].reading {
                Reading::Array => span.inside > 0,
                Reading::Column { .. } => span.start < span.end,
                _ => false,
            }
        };
        let lists = (0..parsed.spans.len()).filter(has_elements).collect();
        let fields = parsed.spans.iter().enumerate().filter(|(_, span)| {
            let reading = &parser.lowered().fields[span.field as usize].reading;
            !matches!(reading, Reading::Worth(_) | Reading::LeftOut(_))
        });
        let fields: Vec<usize> = fields.map(|(field, _)| field).collect();
        if fields.is_empty() {
            return None;
        }
        Some(Of {
            parser,
            input,
            values: given.values,
            left: given.rest.map(|rest| rest.left).unwrap_or_default(),
            lists,
            fields,
            parsed,
        })
    }

    fn reading(&self, index: usize) -> &Reading {
        let field = self.parsed.spans[index].field;
        &self.parser.lowered().fields[field as usize].reading
    }

    /// Whether the elements of a list are not one after the other in it: they
    /// have a byte in common, as bits do, or what is found of them is decoded.
    fn is_mixed(&self, list: usize) -> bool {
        let of = &self.parsed.spans[list];
        let (mut next, end) = (list + 1, list + 1 + of.inside as usize);
        let mut last = of.start;
        while next < end {
            let span = &self.parsed.spans[next];
            if span.start < last || span.end > of.end {
                return true;
            }
            last = span.end;
            next += 1 + span.inside as usize;
        }
        false
    }

    /// Where each element of a list is, by their addresses.
    fn elements(&self, list: usize) -> Vec<Range<u64>> {
        let span = &self.parsed.spans[list];
        let mut starts = match self.reading(list) {
            Reading::Column { of, .. } => (span.start..span.end).step_by(of.size()).collect(),
            _ => {
                let (mut next, end) = (list + 1, list + 1 + span.inside as usize);
                let mut starts = Vec::new();
                while next < end {
                    starts.push(self.parsed.spans[next].start);
                    next += 1 + self.parsed.spans[next].inside as usize;
                }
                starts
            }
        };
        starts.push(span.end);
        starts.windows(2).map(|both| both[0]..both[1]).collect()
    }

    fn draw(&self, drawn: &mut Drawn) -> Draw {
        let none = Draw {
            at: 0,
            path: String::new(),
            goes: None,
            comes: None,
            is_put: false,
            is_field: true,
        };
        if self.lists.is_empty() || drawn.below(5) == 0 {
            let at = self.fields[drawn.below(self.fields.len())];
            let path = self.parser.path_of(&self.parsed, at);
            return Draw { at, path, ..none };
        }
        let at = self.lists[drawn.below(self.lists.len())];
        let count = self.elements(at).len();
        // Those of another list of the same field are copied too.
        let same = |one: &usize| self.parsed.spans[*one].field == self.parsed.spans[at].field;
        let others: Vec<usize> = self.lists.iter().copied().filter(same).collect();
        let from = others[drawn.below(others.len())];
        let nth = drawn.below(self.elements(from).len());
        let goes = drawn.below(count);
        let (goes, comes) = match drawn.below(4) {
            0 => (Some(goes), None),
            1 => (None, Some(drawn.below(count + 1))),
            // One in the place of another, and one that comes elsewhere.
            2 => (Some(goes), Some(goes)),
            _ => (Some(goes), Some(drawn.below(count + 1))),
        };
        Draw {
            at,
            path: self.parser.path_of(&self.parsed, at),
            goes,
            comes: comes.map(|place| (from, nth, place)),
            is_put: goes.is_some() && goes == comes && drawn.below(2) == 0,
            is_field: false,
        }
    }

    /// Writes the file with this done: nothing when that is not to be tried.
    fn write(&self, draw: &Draw, drawn: &mut Drawn) -> Option<Result<Rewritten, NotWritten>> {
        if draw.is_field {
            let written = self.parser.edit(self.input, &[Edit::Remove(&draw.path)]);
            return match &written {
                Err(why) if why.to_string().contains(ALWAYS) => None,
                _ => Some(written),
            };
        }
        let mut edits = Vec::new();
        let gone = draw.goes.map(|nth| format!("{}[{nth}]", draw.path));
        let (comes, place);
        if let Some((from, nth, before)) = draw.comes {
            let from = format!("{}[{nth}]", self.parser.path_of(&self.parsed, from));
            let (is, left) = value(&self.values, &self.left, &from)?;
            comes = Comes {
                is: is.clone(),
                left,
            };
            place = format!("{}[{before}]", draw.path);
            edits.push(match draw.is_put {
                true => return Some(self.parser.edit(self.input, &[Edit::Put(&place, &comes)])),
                false => Edit::Add(&place, &comes),
            });
        }
        if let Some(gone) = &gone {
            edits.insert(drawn.below(edits.len() + 1), Edit::Remove(gone));
        }
        Some(self.parser.edit(self.input, &edits))
    }

    /// What is wrong of a file that was written.
    fn wrong(&self, draw: &Draw, written: &Rewritten) -> Option<String> {
        let mut values = self.values.clone();
        if !change(&mut values, &draw.path, draw, |from, nth| {
            let from = format!("{}[{nth}]", self.parser.path_of(&self.parsed, from));
            Some(value(&self.values, &Left::default(), &from)?.0.clone())
        }) {
            return Some("its values are not known".into());
        }
        let json = match self.parser.data(&written.bytes) {
            Ok(Some(data)) => data.json,
            _ => return Some("it is not read".into()),
        };
        let again = given::values(&json).ok()?.values;
        let mut others = Vec::new();
        differ(&values, &again, &mut String::new(), &mut others);
        let path = |field: usize| self.parser.path_of(&written.fields, field);
        let told: BTreeSet<String> = written.followed.iter().map(|one| path(*one)).collect();
        others.retain(|(other, ..)| !is_among(&told, other));
        if !others.is_empty() {
            let known = self.known(draw, written);
            others.retain(|(other, ..)| match known.get(other) {
                Some(is_known) => !is_known,
                // Only the description says what it is worth.
                None => false,
            });
        }
        if let Some((other, was, is)) = others.first() {
            return Some(format!("{other} is {is:?}, not {was:?}, and is not told"));
        }
        let at = self.other_byte(draw, written)?;
        Some(format!("the byte {at} is another"))
    }

    /// Whether each field may be another without a word, by its path: one that
    /// the description works out, or that has bytes in common with one that
    /// is told.
    fn known(&self, draw: &Draw, written: &Rewritten) -> BTreeMap<String, bool> {
        let parsed = &written.fields;
        let paths = (0..parsed.spans.len()).map(|field| self.parser.path_of(parsed, field));
        let paths: Vec<String> = paths.collect();
        let mut told: Vec<Span> = written
            .followed
            .iter()
            .map(|one| parsed.spans[*one])
            .collect();
        if draw.is_put {
            // Its list is the one that was there.
            told.extend(match self.reading(draw.at) {
                Reading::Column { of, .. } => {
                    let list = parsed.spans[draw.at];
                    let start = list.start + (draw.goes.unwrap_or_default() * of.size()) as u64;
                    let end = start + of.size() as u64;
                    Some(Span { start, end, ..list })
                }
                _ => {
                    let is = format!("{}[{}]", draw.path, draw.goes.unwrap_or_default());
                    let field = paths.iter().position(|path| *path == is);
                    field.map(|field| parsed.spans[field])
                }
            });
        }
        let is_known = |span: &Span| {
            let reading = &self.parser.lowered().fields[span.field as usize].reading;
            matches!(reading, Reading::Worth(_) | Reading::LeftOut(_))
                || told.iter().any(|one| share(parsed, one, span))
        };
        let known = parsed.spans.iter().map(is_known);
        paths.into_iter().zip(known).collect()
    }

    /// The first byte that is another than in the file as it was, but for the
    /// fields that followed.
    fn other_byte(&self, draw: &Draw, written: &Rewritten) -> Option<usize> {
        let end = self.input.len() as u64;
        let span = &self.parsed.spans[draw.at];
        // What is decoded may be encoded in another way.
        if draw.is_field || span.start > end || span.end > end || self.is_mixed(draw.at) {
            return None;
        }
        let elements = self.elements(draw.at);
        let bytes = |range: &Range<u64>| match range.end <= end && range.start <= range.end {
            true => self.input.get(range.start as usize..range.end as usize),
            false => None,
        };
        let first = elements.first().map_or(span.start, |first| first.start);
        let mut wanted = self.input[..first as usize].to_vec();
        let mut came = 0..0;
        for nth in 0..=elements.len() {
            if let Some((from, of, before)) = draw.comes
                && before == nth
            {
                let start = wanted.len();
                wanted.extend(bytes(&self.elements(from)[of])?);
                came = start..wanted.len();
            }
            if nth < elements.len() && draw.goes != Some(nth) {
                wanted.extend(bytes(&elements[nth])?);
            }
        }
        wanted.extend(&self.input[span.end as usize..]);
        let new = &written.bytes;
        let mut known: Vec<Range<usize>> = Vec::new();
        for field in &written.followed {
            let span = &written.fields.spans[*field];
            let (mut start, mut end) = (span.start, span.end);
            // Where the bytes that it is decoded from are.
            while let Some(stream) =
                (written.fields.streams.iter().rev()).find(|stream| stream.start <= start)
            {
                (start, end) = (stream.read.start, stream.read.end);
                if stream.is_made() {
                    break;
                }
            }
            known.push(start as usize..end as usize);
        }
        // Bytes that no value says and that were not given are zeros.
        if !written.unsaid.is_empty() {
            known.push(came);
        }
        if wanted.len() != new.len() {
            // Digits may be more, and what is encoded longer.
            return (known.is_empty()).then_some(wanted.len().min(new.len()));
        }
        (0..new.len())
            .find(|at| wanted[*at] != new[*at] && !known.iter().any(|known| known.contains(at)))
    }
}

/// What is said of a field that is not there at times.
const ALWAYS: &str = "it is always there";

/// Whether a path is one of these, or is of something in one.
fn is_among(all: &BTreeSet<String>, path: &str) -> bool {
    let ends = path.char_indices().filter(|(_, one)| "[.".contains(*one));
    let ends = ends.map(|(at, _)| at).chain([path.len()]);
    ends.into_iter().any(|end| all.contains(&path[..end]))
}

/// Does to the values what is done to the file.
fn change(
    values: &mut Put,
    path: &str,
    draw: &Draw,
    copy: impl Fn(usize, usize) -> Option<Put>,
) -> bool {
    let mut of = values;
    let all: Vec<_> = steps(path).collect();
    for (at, step) in all.iter().enumerate() {
        let goes = draw.is_field && at + 1 == all.len();
        of = match (of, step) {
            (Put::List(items), Ok(nth)) if *nth < items.len() => {
                if goes {
                    items.remove(*nth);
                    return true;
                }
                &mut items[*nth]
            }
            (Put::Map(items), Err(name)) => {
                let Some(place) = items.iter().position(|(one, _)| one == name) else {
                    return false;
                };
                if goes {
                    items.remove(place);
                    return true;
                }
                &mut items[place].1
            }
            _ => return false,
        };
    }
    let Put::List(items) = of else {
        return false;
    };
    let mut new = Vec::new();
    for nth in 0..=items.len() {
        if let Some((from, of, before)) = draw.comes
            && before == nth
        {
            let Some(copy) = copy(from, of) else {
                return false;
            };
            new.push(copy);
        }
        if nth < items.len() && draw.goes != Some(nth) {
            new.push(items[nth].clone());
        }
    }
    *items = new.into();
    true
}

/// A number, which may come where it is written as a float or as a text.
fn is_number(put: &Put) -> Option<f64> {
    match put {
        Put::Int(number) => Some(*number as f64),
        Put::Float(number) => Some(*number),
        Put::Word(text) | Put::Said(text) => text.parse().ok(),
        _ => None,
    }
}

/// The path of a value that is not the same in two files, and what it is in
/// each that has it.
type Other<'p> = (String, Option<&'p Put>, Option<&'p Put>);

/// The values that are not the same in both.
fn differ<'p>(one: &'p Put, other: &'p Put, path: &mut String, to: &mut Vec<Other<'p>>) {
    let long = path.len();
    match (one, other) {
        (Put::List(all), Put::List(others)) if all.len() == others.len() => {
            for (nth, (one, other)) in all.iter().zip(others).enumerate() {
                path.push_str(&format!("[{nth}]"));
                differ(one, other, path, to);
                path.truncate(long);
            }
        }
        (Put::Map(all), Put::Map(others)) => {
            let mut left: Vec<&(String, Put)> = others.iter().collect();
            for (name, one) in all {
                if long > 0 {
                    path.push('.');
                }
                path.push_str(name);
                match left.iter().position(|(other, _)| other == name) {
                    Some(at) => differ(one, &left.remove(at).1, path, to),
                    None => to.push((path.clone(), Some(one), None)),
                }
                path.truncate(long);
            }
            let dot = if long > 0 { "." } else { "" };
            let left = left.into_iter();
            to.extend(left.map(|(name, is)| (format!("{path}{dot}{name}"), None, Some(is))));
        }
        _ if one == other || is_number(one).is_some_and(|one| is_number(other) == Some(one)) => {}
        _ => to.push((path.clone(), Some(one), Some(other))),
    }
}

/// Writes one file back with nothing done to it, then `count` times with
/// elements that go or come.
pub fn file(parser: &Parser, name: &str, input: &[u8], seed: u64, count: usize, to: &mut Tally) {
    let Ok(Some(parsed)) = parser.fields(input) else {
        return;
    };
    to.files += 1;
    match parser.edit(input, &[]) {
        Ok(same) if same.bytes == input && same.followed.is_empty() => to.same += 1,
        Ok(_) => to.wrong.push(format!("{name}: other bytes with no change")),
        Err(why) => to.wrong.push(format!("{name}: with no change: {why}")),
    }
    if input.len() > CHANGED {
        return;
    }
    let Some(of) = Of::new(parser, input, parsed) else {
        return;
    };
    let mut drawn = Drawn::new(seed ^ input.len() as u64);
    for _ in 0..count {
        // Most fields are always there: a few tries find one that is not.
        let tried = (0..16).find_map(|_| {
            let draw = of.draw(&mut drawn);
            let written = of.write(&draw, &mut drawn)?;
            Some((draw, written))
        });
        let Some((draw, written)) = tried else {
            continue;
        };
        to.tried += 1;
        match written {
            Err(not) => *to.refused.entry(why(&not)).or_default() += 1,
            Ok(written) => {
                to.written += 1;
                to.followed += usize::from(!written.followed.is_empty());
                if let Some(why) = of.wrong(&draw, &written) {
                    to.wrong.push(format!("{name}: {draw:?}: {why}"));
                }
            }
        }
    }
}
