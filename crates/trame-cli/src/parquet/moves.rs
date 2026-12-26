//! Where the bytes of a file go when some parts of it are written again, at
//! their place.

use std::ops::Range;

use super::Error;
use super::chunk;
use super::thrift::{self, bad};
use super::tree::{I64, Struct, Tree};

/// A part of the file that these bytes take the place of.
struct Edit<'a> {
    place: Range<usize>,
    by: &'a [u8],
}

/// The parts of a file up to its footer: those that are written again, those
/// that are taken out, and those that stay.
pub struct Moves<'a> {
    /// In their order, none on another.
    edits: Vec<Edit<'a>>,
    /// Where the first byte of each of them goes.
    starts: Vec<usize>,
    kept: Vec<Range<usize>>,
    /// Where the footer starts, and where it goes.
    end: usize,
    pub to: usize,
}

impl<'a> Moves<'a> {
    /// None of the parts that stay moves on another, and nothing is written
    /// over them: a file that has two parts at the same place is refused.
    /// Parts that have no byte are at the end.
    pub fn new(
        edits: impl IntoIterator<Item = (Range<usize>, &'a [u8])>,
        kept: impl IntoIterator<Item = Range<usize>>,
        end: usize,
    ) -> Result<Moves<'a>, Error> {
        let edits = edits.into_iter().map(|(place, by)| Edit {
            place: if place.is_empty() { end..end } else { place },
            by,
        });
        let mut edits: Vec<Edit> = edits.collect();
        let kept: Vec<_> = kept.into_iter().filter(|place| !place.is_empty()).collect();
        edits.sort_by_key(|edit| edit.place.start);
        let again = edits.iter().map(|edit| (edit.place.clone(), true));
        let stays = kept.iter().map(|place| (place.clone(), false));
        let mut all: Vec<_> = again.chain(stays).collect();
        all.sort_by_key(|(place, _)| (place.start, place.end));
        // Where the parts before end: those that are written again, and all.
        let mut before = (4, 4);
        for (place, is_edit) in all {
            let over = if is_edit { before.1 } else { before.0 };
            if place.start < over || place.end > end {
                return Err(bad(format!(
                    "refused: the bytes from {} to {} of the file are in two parts of it",
                    place.start, place.end
                )));
            }
            before.1 = before.1.max(place.end);
            if is_edit {
                before.0 = before.0.max(place.end);
            }
        }
        let (mut starts, mut to, mut from) = (Vec::new(), 0, 0);
        for edit in &edits {
            to += edit.place.start - from;
            starts.push(to);
            to += edit.by.len();
            from = edit.place.end;
        }
        let to = to + end - from;
        Ok(Moves {
            edits,
            starts,
            kept,
            end,
            to,
        })
    }

    /// How many bytes stay that are in no part.
    pub fn nameless(&self) -> usize {
        let edits = self.edits.iter().map(|edit| &edit.place);
        let mut all: Vec<_> = edits.chain(&self.kept).collect();
        all.sort_by_key(|place| place.start);
        let (mut from, mut count) = (4, 0);
        for place in all {
            count += place.start.saturating_sub(from);
            from = from.max(place.end);
        }
        count + self.end - from
    }

    /// Where a byte that stays goes.
    pub fn stays(&self, at: usize) -> usize {
        let edits = self.edits.partition_point(|edit| edit.place.end <= at);
        match edits.checked_sub(1) {
            None => at,
            Some(last) => {
                let edit = &self.edits[last];
                self.starts[last] + edit.by.len() + (at - edit.place.end)
            }
        }
    }

    /// Where the bytes go that take the place of others.
    pub fn starts(&self, by: &[u8]) -> usize {
        let same = |edit: &Edit| std::ptr::eq(edit.by, by);
        let at = self.edits.iter().position(same);
        at.map_or(self.to, |at| self.starts[at])
    }

    /// The file up to its footer.
    pub fn apply(&self, file: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.to);
        let mut from = 0;
        for edit in &self.edits {
            out.extend_from_slice(&file[from..edit.place.start]);
            out.extend_from_slice(edit.by);
            from = edit.place.end;
        }
        out.extend_from_slice(&file[from..self.end]);
        out
    }

    /// Gives a field that is the place of a part that stays the one where it
    /// goes. A place of 0 is that of nothing.
    pub fn shift(&self, of: &mut Struct, id: i64) {
        let at = of.int(id).and_then(|at| usize::try_from(at).ok());
        if let Some(at) = at.filter(|at| (1..=self.end).contains(at)) {
            of.set(id, I64, Tree::Int(self.stays(at) as i64));
        }
    }
}

/// So many bytes from there, which are in the file.
fn part(file: &[u8], start: i64, length: i64) -> Result<Range<usize>, Error> {
    let [from, length_of] = [start, length].map(|number| usize::try_from(number).ok());
    let place = from.zip(length_of).and_then(|(start, length)| {
        let end = start.checked_add(length)?;
        (end <= file.len()).then_some(start..end)
    });
    let why = || {
        bad(format!(
            "{length} bytes at {start}, which the file does not have"
        ))
    };
    place.ok_or_else(why)
}

/// Where the pages of a column are.
pub fn pages(file: &[u8], chunk: &Struct) -> Result<Range<usize>, Error> {
    let of = |id| chunk.structure(3)?.int(id);
    let (Some(data), Some(length)) = (of(9), of(7)) else {
        return Err(bad("a column without its metadata"));
    };
    part(file, chunk::first(data, of(11)), length)
}

/// Where a part of the page index of a column is, if it is there: the field
/// that says where it starts comes before that of its length.
pub fn index(file: &[u8], chunk: &Struct, id: i64) -> Result<Option<Range<usize>>, Error> {
    match (chunk.int(id), chunk.int(id + 1)) {
        (None, None) => Ok(None),
        (Some(start), Some(length)) => part(file, start, length).map(Some),
        _ => Err(bad(
            "a part of its page index without its place or its length",
        )),
    }
}

/// Where the Bloom filter of a column is, if it has one: its header says its
/// length, which the footer of an older file does not.
pub fn filter(file: &[u8], chunk: &Struct) -> Result<Option<Range<usize>>, Error> {
    let of = |id| chunk.structure(3)?.int(id);
    let Some(start) = of(14) else {
        return Ok(None);
    };
    let from = part(file, start, 0)?.start;
    let used = thrift::structure(&file[from..], |header, used| {
        let used = i64::try_from(used).unwrap_or(i64::MAX);
        Ok(used.saturating_add(header.integer(1)?))
    })?;
    part(file, start, used).map(Some)
}
