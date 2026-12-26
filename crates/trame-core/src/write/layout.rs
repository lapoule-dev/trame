//! Where everything stands once some bytes are others: the file, the
//! streams that are decoded from it, and the fields.

use super::Refused;
use crate::plan::{Parsed, Span, Stream};
use std::ops::Range;

/// Bytes in the place of others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Patch {
    /// What it replaces, from the start of its stream.
    pub at: Range<usize>,
    pub bytes: Vec<u8>,
    /// The bits that it changes, when it leaves others as they are: it is
    /// then as long as what it replaces.
    pub mask: Option<Vec<u8>>,
    /// The field that they are of, by its place among those of the run.
    pub field: usize,
}

/// The input is stream 0, and the others follow.
pub(super) fn stream_of(parsed: &Parsed, address: u64) -> usize {
    parsed.streams.partition_point(|one| one.start <= address)
}

pub(super) fn start_of(parsed: &Parsed, stream: usize) -> u64 {
    match stream.checked_sub(1) {
        Some(index) => parsed.streams[index].start,
        None => 0,
    }
}

pub(super) fn bytes_of<'a>(input: &'a [u8], parsed: &'a Parsed, stream: usize) -> &'a [u8] {
    match stream.checked_sub(1) {
        Some(index) => &parsed.streams[index].bytes,
        None => input,
    }
}

/// Puts bytes in the place of others, by their addresses, wherever they are
/// decoded.
pub(super) fn put(
    parsed: &Parsed,
    patches: &mut [Vec<Patch>],
    at: Range<u64>,
    (bytes, mask): (Vec<u8>, Option<Vec<u8>>),
    field: usize,
) {
    let stream = stream_of(parsed, at.start);
    let start = start_of(parsed, stream);
    let patch = Patch {
        at: (at.start - start) as usize..(at.end - start) as usize,
        bytes,
        mask,
        field,
    };
    for (one, patches) in patches.iter_mut().enumerate() {
        if one == stream || (one != 0 && copies(parsed, one, stream)) {
            patches.push(patch.clone());
        }
    }
}

/// Whether two fields are read from the same bytes, or from some that are
/// decoded from the same ones.
pub(super) fn share(parsed: &Parsed, one: &Span, other: &Span) -> bool {
    // Its place in its stream, then in each that this one is decoded from.
    let places = |span: &Span| {
        let (mut all, mut at) = (Vec::new(), span.start..span.end);
        loop {
            let stream = stream_of(parsed, at.start);
            all.push((stream, at));
            match stream.checked_sub(1).map(|index| &parsed.streams[index]) {
                Some(from) if !from.is_made() => at = from.read.clone(),
                _ => return all,
            }
        }
    };
    let others = places(other);
    places(one).into_iter().any(|(stream, one)| {
        let there = others.iter().find(|(other, _)| *other == stream);
        there.is_some_and(|(_, other)| one.start < other.end && other.start < one.end)
    })
}

/// Whether two streams are the same bytes decoded twice.
pub(super) fn copies(parsed: &Parsed, one: usize, other: usize) -> bool {
    let (mut one, mut other) = (one, other);
    while one != other {
        if one == 0 || other == 0 {
            return false;
        }
        let (a, b) = (&parsed.streams[one - 1], &parsed.streams[other - 1]);
        if a.is_made() || b.is_made() || a.bytes.len() != b.bytes.len() {
            return false;
        }
        let from = (
            stream_of(parsed, a.read.start),
            stream_of(parsed, b.read.start),
        );
        let within =
            |read: &Range<u64>, of| (read.start - start_of(parsed, of), read.end - read.start);
        if within(&a.read, from.0) != within(&b.read, from.1) {
            return false;
        }
        (one, other) = from;
    }
    true
}

/// How the places of one stream move.
#[derive(Default)]
struct Moves {
    /// What is replaced, in order, with how many bytes take its place, and
    /// the field that they are of.
    all: Vec<(Range<usize>, usize, usize)>,
}

impl Moves {
    /// The new place of an address of a field: where it starts, or ends.
    /// Nothing when it stands inside bytes that are others.
    fn place(&self, address: usize, one: &Piece, spans: &[Span], is_end: bool) -> Option<usize> {
        let field = one.field;
        let inside = spans.get(field).map_or(0, |span| span.inside as usize);
        let mut place = address;
        for (at, long, of) in &self.all {
            if at.start > address {
                break;
            }
            let before = match (at.is_empty(), at.end.cmp(&address)) {
                (_, std::cmp::Ordering::Less) => true,
                (false, std::cmp::Ordering::Equal) => true,
                // Bytes where there were none: what is read before them
                // ends there, and what is read after them starts past them.
                (true, _) => match (field..=field.saturating_add(inside)).contains(of) {
                    true => is_end,
                    false => is_past(spans, one, *of, is_end),
                },
                (false, std::cmp::Ordering::Greater) if at.start == address => false,
                (false, std::cmp::Ordering::Greater) if *long == at.len() => false,
                (false, std::cmp::Ordering::Greater) => return None,
            };
            if before {
                place = place - at.len() + long;
            }
        }
        Some(place)
    }
}

/// The bytes that a field is read from, by their addresses: for one that is
/// decoded, those that decode to it.
struct Piece {
    field: usize,
    at: Range<u64>,
}

/// Whether a place of a field moves with the bytes that another one takes
/// where it had none, there: the other neither holds it nor is in it.
fn is_past(spans: &[Span], one: &Piece, other: usize, is_end: bool) -> bool {
    let (field, one) = (one.field, &one.at);
    if field >= spans.len() {
        return true;
    }
    if one.is_empty() || !is_end {
        let is_after = || follows(spans, (field, one.start), other) || is_after(spans, one, other);
        return field > other || is_after();
    }
    // It ends there: it does with the least of the fields read before that
    // has its bytes, for they may be read again, from an instance.
    let ends = |at: &usize| {
        let span = &spans[*at];
        span.end == one.end && span.start <= one.start && span.start < span.end
    };
    let around = (0..other).filter(ends).max_by_key(|at| spans[*at].start);
    around.map_or(field > other, |around| holds(spans, around, other))
}

fn is_in(spans: &[Span], holder: usize, field: usize) -> bool {
    (holder..=holder + spans[holder].inside as usize).contains(&field)
}

/// Whether a field that comes before another, and ends where that one stands
/// with no byte, has it in its bytes: it holds it, or it holds the bytes
/// that are read again where the other is.
fn holds(spans: &[Span], field: usize, other: usize) -> bool {
    let one = &spans[field];
    let mut held = (field..other).filter(|at| is_in(spans, *at, other));
    held.any(|at| at == field || (one.start..one.end).contains(&spans[at].start))
}

/// Whether a field starts where one ends that has another in its bytes.
fn follows(spans: &[Span], (field, start): (usize, u64), other: usize) -> bool {
    let mut before = (0..field.min(other)).filter(|at| {
        let span = &spans[*at];
        span.end == start && span.start < span.end && !is_in(spans, *at, field)
    });
    before.any(|at| holds(spans, at, other))
}

/// Whether a field that was read before one that had no byte, and that starts
/// where that one is, has nothing of what is read from there on: it stands
/// after it then, and keeps its bytes.
fn is_after(spans: &[Span], one: &Range<u64>, other: usize) -> bool {
    let is_in = |span: &Span| span.start < span.end && one.contains(&span.start);
    !one.is_empty() && !spans[other.min(spans.len())..].iter().any(is_in)
}

/// Puts patches in the bytes of a stream.
fn patched(old: &[u8], mut patches: Vec<Patch>) -> Result<(Vec<u8>, Moves), Refused> {
    let mut bytes = old.to_vec();
    // The bits of a byte first, which several fields may share.
    let mut set = vec![
        0u8;
        if patches.iter().any(|one| one.mask.is_some()) {
            old.len()
        } else {
            0
        }
    ];
    for patch in &patches {
        let Some(mask) = &patch.mask else {
            continue;
        };
        for ((at, new), mask) in patch.at.clone().zip(&patch.bytes).zip(mask) {
            if (bytes[at] ^ new) & mask & set[at] != 0 {
                return Err(Refused::Overlap { field: patch.field });
            }
            bytes[at] = bytes[at] & !mask | new & mask;
            set[at] |= mask;
        }
    }
    patches.retain(|patch| patch.mask.is_none());
    patches.sort_by_key(|patch| (patch.at.start, patch.at.end, patch.field));
    // What is read twice is changed once.
    patches.dedup_by(|b, a| a.at == b.at && a.bytes == b.bytes && !a.at.is_empty());
    let mut moves = Moves::default();
    let mut to = Vec::with_capacity(bytes.len());
    let mut from = 0;
    for patch in patches {
        let bits = set.get(patch.at.clone());
        if patch.at.start < from || bits.is_some_and(|set| set.iter().any(|set| *set != 0)) {
            return Err(Refused::Overlap { field: patch.field });
        }
        to.extend_from_slice(&bytes[from..patch.at.start]);
        to.extend_from_slice(&patch.bytes);
        from = patch.at.end;
        moves.all.push((patch.at, patch.bytes.len(), patch.field));
    }
    to.extend_from_slice(&bytes[from..]);
    Ok((to, moves))
}

/// What a stream is decoded from.
pub(super) struct Source<'s> {
    /// The field that is decoded, by its place among those of the run.
    pub field: usize,
    /// The bytes that decode to others: nothing when it cannot be worked
    /// out. It is given nothing when they are the same.
    pub encode: Box<Encode<'s>>,
}

pub(super) type Encode<'s> = dyn Fn(Option<&[u8]>) -> Result<Option<Vec<u8>>, Refused> + 's;

/// The file with these patches in each of its streams, and what a run finds
/// in it if it finds the same fields. `sources` says what each stream is
/// decoded from, when it is known, and `is_number` which fields stand
/// nowhere: their span is a number.
pub(super) fn lay_out(
    input: &[u8],
    parsed: &Parsed,
    mut patches: Vec<Vec<Patch>>,
    sources: &[Option<Source<'_>>],
    is_number: &dyn Fn(&Span) -> bool,
) -> Result<(Vec<u8>, Parsed), Refused> {
    let count = parsed.streams.len() + 1;
    let mut all: Vec<(Vec<u8>, Moves)> = Vec::with_capacity(count);
    // What a stream is decoded from comes before it.
    for stream in (0..count).rev() {
        let own = std::mem::take(&mut patches[stream]);
        let first = own.first().map(|patch| patch.field);
        let new = patched(bytes_of(input, parsed, stream), own)?;
        all.push(new);
        let Some(index) = stream.checked_sub(1) else {
            break;
        };
        let new = first.map(|_| &all[all.len() - 1].0[..]);
        let Some(source) = &sources[index] else {
            match first {
                Some(field) => return Err(Refused::Made { field }),
                None => continue,
            }
        };
        let Some(bytes) = (source.encode)(new)? else {
            continue;
        };
        let (from, at) = read_from(parsed, index);
        if bytes_of(input, parsed, from)[at.clone()] != bytes {
            patches[from].push(Patch {
                at,
                bytes,
                mask: None,
                field: source.field,
            });
        }
    }
    all.reverse();
    let mut starts = vec![0u64];
    for (bytes, _) in &all[..count - 1] {
        starts.push(starts[starts.len() - 1] + bytes.len() as u64 + 1);
    }
    let moved = |address: u64, one: &Piece, is_end: bool| {
        let stream = stream_of(parsed, address);
        let from = (address - start_of(parsed, stream)) as usize;
        let to = all[stream].1.place(from, one, &parsed.spans, is_end);
        to.map(|to| starts[stream] + to as u64)
            .ok_or(Refused::Overlap { field: one.field })
    };
    let both = |field: usize, at: Range<u64>| {
        let one = Piece { field, at };
        Ok(moved(one.at.start, &one, false)?..moved(one.at.end, &one, true)?)
    };
    let mut spans = Vec::with_capacity(parsed.spans.len());
    for (field, span) in parsed.spans.iter().enumerate() {
        let at = match is_number(span) {
            true => span.start..span.end,
            false => both(field, span.start..span.end)?,
        };
        spans.push(Span {
            start: at.start,
            end: at.end,
            ..*span
        });
    }
    let after_all = both(parsed.spans.len(), parsed.end as u64..parsed.end as u64)?;
    let end = after_all.end as usize;
    let mut streams = Vec::with_capacity(count - 1);
    for (index, was) in parsed.streams.iter().enumerate() {
        let start = starts[index + 1];
        let field = sources[index].as_ref().map_or(0, |source| source.field);
        streams.push(Stream {
            start,
            bytes: Vec::new(),
            read: match was.is_made() {
                true => start..start,
                false => both(field, was.read.clone())?,
            },
        });
    }
    let mut all = all.into_iter().map(|(bytes, _)| bytes);
    let input = all.next().unwrap_or_default();
    for (stream, bytes) in streams.iter_mut().zip(all) {
        stream.bytes = bytes;
    }
    Ok((
        input,
        Parsed {
            end,
            spans,
            streams,
        },
    ))
}

/// The stream that one is decoded from, and which of its bytes.
pub(super) fn read_from(parsed: &Parsed, index: usize) -> (usize, Range<usize>) {
    let read = &parsed.streams[index].read;
    let from = stream_of(parsed, read.start);
    let start = start_of(parsed, from);
    (
        from,
        (read.start - start) as usize..(read.end - start) as usize,
    )
}
