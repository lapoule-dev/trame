//! A file with other fields in the place of some, before anything follows from
//! that: the bytes, and what a run would find if nothing else said another
//! thing of them.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use super::{File, Leaf, Refused, Writer, layout};
use crate::computed::{At, Of};
use crate::plan::{Parsed, Span, Stream};

/// How the places of the fields move, when some come where others were.
#[derive(Clone, Copy, Debug)]
pub(super) struct Moved {
    /// The place of the first that comes, or went.
    pub at: usize,
    pub gone: usize,
    pub come: usize,
    /// The first of those that the ones that come are copies of, by the place
    /// that it had.
    pub like: Option<usize>,
}

/// Something that has the place of a field in it, in a map.
pub(super) trait Leaves<T>:
    IntoIterator<Item = (Leaf, T)> + FromIterator<(Leaf, T)>
{
}
impl<T> Leaves<T> for BTreeMap<Leaf, T> {}
impl<T> Leaves<T> for HashMap<Leaf, T> {}

impl Moved {
    /// The new place of a field, but for one that went.
    pub fn to(&self, field: usize) -> Option<usize> {
        match field.checked_sub(self.at) {
            None => Some(field),
            Some(past) => Some(self.at + self.come + past.checked_sub(self.gone)?),
        }
    }

    /// The place that a field had, but for one that came.
    pub fn from(&self, field: usize) -> Option<usize> {
        let back = Moved {
            gone: self.come,
            come: self.gone,
            ..*self
        };
        back.to(field)
    }

    pub fn leaves<T, M: Leaves<T>>(&self, all: M) -> M {
        let all = all.into_iter();
        let all = all.filter_map(|((field, number), one)| Some(((self.to(field)?, number), one)));
        all.collect()
    }

    pub fn of(&self, of: Of) -> Option<Of> {
        Some(match of {
            Of::Read((field, number)) => Of::Read((self.to(field)?, number)),
            Of::Absent(by, place) => match (by as usize).checked_sub(1) {
                Some(field) => Of::Absent(self.to(field)? as At + 1, place),
                None => of,
            },
        })
    }

    /// These fields, and the copies of those of them that have one.
    pub fn fields(&self, all: &mut Vec<usize>) {
        let copies = all.iter().filter_map(|field| {
            let past = field.checked_sub(self.like?)?;
            (past < self.come).then_some(self.at + past)
        });
        let copies: Vec<usize> = copies.collect();
        *all = all.iter().filter_map(|field| self.to(*field)).collect();
        all.extend(copies);
        all.sort_unstable();
    }

    /// The values that the fields were given: none for one that comes.
    pub fn given(&self, all: &mut Vec<Option<At>>) {
        let none = vec![None; self.come];
        all.splice(self.at..self.at + self.gone, none);
    }
}

/// Fields that come where others were: one, with those that it holds, or
/// none.
pub(super) struct Splice {
    /// The field that they are in.
    pub holder: Option<usize>,
    /// The place of the first that goes, and of the first that comes.
    pub at: usize,
    pub gone: usize,
    /// The addresses of the bytes that go, where the others come.
    pub place: Range<u64>,
    pub bytes: Vec<u8>,
    /// Their places are counted from the start of these bytes.
    pub spans: Vec<Span>,
    /// What is decoded for them, whose addresses follow these bytes.
    pub streams: Vec<Stream>,
}

/// The streams that go with some fields, and where those of others come.
fn streams_of(parsed: &Parsed, before: &[Span], gone: &[Span], is_number: Is<'_>) -> Range<usize> {
    let last = |spans: &[Span]| {
        let places = spans.iter().filter(|span| !is_number(span));
        let streams = places.map(|span| layout::stream_of(parsed, span.start));
        streams.max().unwrap_or(0)
    };
    let from = last(before);
    from..last(gone).max(from)
}

type Is<'s> = &'s dyn Fn(&Span) -> bool;

/// A run with other streams in the place of some, whose bytes are still those
/// that they were: nothing when a field that stays is in one that goes, by
/// its place among the fields. The new ones are read from no byte yet.
fn with_streams(
    input: &[u8],
    mut parsed: Parsed,
    gone: Range<usize>,
    come: &[Stream],
    is_number: Is<'_>,
) -> Result<Parsed, usize> {
    if gone.is_empty() && come.is_empty() {
        return Ok(parsed);
    }
    let old = parsed.clone();
    let made = |stream: &Stream| Stream {
        read: stream.start..stream.start,
        ..stream.clone()
    };
    parsed.streams.splice(gone.clone(), come.iter().map(made));
    let mut start = input.len() as u64 + 1;
    for stream in &mut parsed.streams {
        if stream.is_made() {
            stream.read = start..start;
        }
        stream.start = start;
        start += stream.bytes.len() as u64 + 1;
    }
    let mut spans = std::mem::take(&mut parsed.spans);
    let moved = |address: u64| {
        let stream = match layout::stream_of(&old, address) {
            stream if stream <= gone.start => stream,
            stream if stream <= gone.end => return None,
            stream => stream - gone.len() + come.len(),
        };
        let within = address - layout::start_of(&old, layout::stream_of(&old, address));
        Some(layout::start_of(&parsed, stream) + within)
    };
    for (field, span) in spans.iter_mut().enumerate() {
        if !is_number(span) {
            span.start = moved(span.start).ok_or(field)?;
            span.end = moved(span.end).ok_or(field)?;
        }
    }
    let reads = parsed.streams.iter().map(|stream| match stream.is_made() {
        true => Some(stream.read.clone()),
        false => Some(moved(stream.read.start)?..moved(stream.read.end)?),
    });
    let reads: Option<Vec<_>> = reads.collect();
    let reads = reads.ok_or(spans.len())?;
    for (stream, read) in parsed.streams.iter_mut().zip(reads) {
        stream.read = read;
    }
    parsed.spans = spans;
    Ok(parsed)
}

impl Writer<'_> {
    /// Puts fields in the place of others.
    pub(super) fn spliced(
        &self,
        input: &[u8],
        parsed: &Parsed,
        splice: Splice,
    ) -> Result<File, Refused> {
        let Splice {
            holder,
            at,
            gone,
            place,
            bytes,
            spans,
            streams,
        } = splice;
        let keys = self.look(input, parsed, |values, reads| {
            self.keys(parsed, values, reads)
        });
        let moved = Moved {
            at,
            gone,
            come: spans.len(),
            like: None,
        };
        let is_number = |span: &Span| self.is_number(span);
        let (before, after) = parsed.spans.split_at(at);
        let of_gone = streams_of(parsed, before, &after[..gone], &is_number);
        let keys = keys.into_iter().map(|key| {
            let (field, undo) = key?;
            Some((moved.to(field)?, undo))
        });
        let mut keys: Vec<_> = keys.collect();
        keys.splice(of_gone.clone(), vec![None; streams.len()]);
        // They have no byte yet, but for those of the ones that go.
        let mut was = parsed.clone();
        let empty = spans.iter().enumerate().map(|(nth, span)| match nth {
            _ if self.is_number(span) => *span,
            0 => Span {
                start: place.start,
                end: place.end,
                ..*span
            },
            _ => Span {
                start: place.start,
                end: place.start,
                ..*span
            },
        });
        was.spans.splice(at..at + gone, empty);
        for index in 0..holder.map_or(0, |holder| holder + 1) {
            let inside = &mut was.spans[index].inside;
            if index + *inside as usize >= holder.unwrap_or_default() {
                *inside = *inside - gone as u32 + spans.len() as u32;
            }
        }
        let first = of_gone.start;
        let was = with_streams(input, was, of_gone, &streams, &is_number)
            .map_err(|field| Refused::Overlap { field })?;
        let long = bytes.len() as u64;
        let mut patches = vec![Vec::new(); was.streams.len() + 1];
        // No stream that comes or goes is before the one that it is in.
        layout::put(&was, &mut patches, place, (bytes, None), at);
        let (bytes, mut now) = self.lay(input, &was, patches, &keys)?;
        if spans.is_empty() {
            return Ok((bytes, now));
        }
        // A field that is read elsewhere stands where the first of them is.
        let start = now.spans[at].start;
        let starts: Vec<u64> = now.streams[first..]
            .iter()
            .map(|stream| stream.start)
            .collect();
        let placed = |address: u64| match address <= long {
            true => start + address,
            false => {
                let nth = streams.partition_point(|one| one.start <= address) - 1;
                starts[nth] + address - streams[nth].start
            }
        };
        for (to, span) in now.spans[at..].iter_mut().zip(&spans) {
            if !self.is_number(span) {
                (to.start, to.end) = (placed(span.start), placed(span.end));
            }
        }
        for (to, stream) in now.streams[first..].iter_mut().zip(&streams) {
            to.read = match stream.is_made() {
                true => to.start..to.start,
                false => placed(stream.read.start)..placed(stream.read.end),
            };
        }
        Ok((bytes, now))
    }

    /// The file with a list that has one element more, at its end and like its
    /// last: nothing when that one is not all its own bytes.
    pub(super) fn longer(
        &self,
        input: &[u8],
        parsed: &Parsed,
        list: usize,
    ) -> Result<Option<(File, Moved)>, Refused> {
        let spans = &parsed.spans;
        let end = list + spans[list].inside as usize;
        let (mut last, mut before) = (list + 1, None);
        while last <= end && last + (spans[last].inside as usize) < end {
            (last, before) = (last + 1 + spans[last].inside as usize, Some(last));
        }
        let Some(one) = spans.get(last).filter(|_| last <= end).copied() else {
            return Ok(None);
        };
        let is_in =
            |span: &Span| (one.start..=one.end).contains(&span.start) && span.end <= one.end;
        let all = &spans[last..=end];
        let shares = before.is_some_and(|before| spans[before].end > one.start);
        // Something of its own is decoded.
        let is_read = |stream: &Stream| {
            let read = &stream.read;
            !read.is_empty() && one.start <= read.start && read.end <= one.end
        };
        let is_its_own = all.iter().all(|span| self.is_number(span) || is_in(span));
        let bytes = parsed.bytes(input, &one);
        let Some(bytes) = bytes.filter(|bytes| {
            !bytes.is_empty() && is_its_own && !shares && !parsed.streams.iter().any(is_read)
        }) else {
            return Ok(None);
        };
        let from = |span: &Span| match self.is_number(span) {
            true => *span,
            false => Span {
                start: span.start - one.start,
                end: span.end - one.start,
                ..*span
            },
        };
        let splice = Splice {
            holder: Some(list),
            at: end + 1,
            gone: 0,
            place: one.end..one.end,
            bytes: bytes.to_vec(),
            spans: all.iter().map(from).collect(),
            streams: Vec::new(),
        };
        let moved = Moved {
            at: end + 1,
            gone: 0,
            come: all.len(),
            like: Some(last),
        };
        Ok(Some((self.spliced(input, parsed, splice)?, moved)))
    }
}
