//! Where everything stands once some bytes are others: the file, the
//! streams that are decoded from it, and the fields.

use super::Refused;
use crate::plan::{Parsed, Span, Stream};
use std::borrow::Cow;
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

/// The stream that some bytes are in, and where they are there.
pub(super) fn place_of(parsed: &Parsed, at: &Range<u64>) -> (usize, Range<usize>) {
    let stream = stream_of(parsed, at.start);
    let start = start_of(parsed, stream);
    let place = |address: u64| (address - start) as usize;
    (stream, place(at.start)..place(at.end))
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

/// Bytes that others take the place of, more or fewer of them.
struct Move {
    at: Range<usize>,
    long: usize,
    /// The field that they are of.
    of: usize,
    /// How much further what comes before it stands, and what comes after.
    before: isize,
    after: isize,
}

/// How the places of one stream move.
#[derive(Default)]
struct Moves {
    /// What is replaced, in order.
    all: Vec<Move>,
}

impl Moves {
    /// One that comes after all the others.
    fn push(&mut self, patch: &Patch) {
        let before = self.all.last().map_or(0, |last| last.after);
        let (at, long) = (patch.at.clone(), patch.bytes.len());
        self.all.push(Move {
            after: before + long as isize - at.len() as isize,
            at,
            long,
            of: patch.field,
            before,
        });
    }

    /// The new place of an address of a field: where it starts, or ends.
    /// Nothing when it stands inside bytes that are others.
    fn place(&self, address: usize, one: &Piece, spans: &[Span], is_end: bool) -> Option<usize> {
        let field = one.field;
        // Those that end before it.
        let past = self.all.partition_point(|one| one.at.end < address);
        let Some(next) = self.all.get(past) else {
            let last = self.all.last().map_or(0, |last| last.after);
            return address.checked_add_signed(last);
        };
        let mut place = address.checked_add_signed(next.before)?;
        let inside = spans.get(field).map_or(0, |span| span.inside as usize);
        for Move { at, long, of, .. } in &self.all[past..] {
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
    let mut bytes = Cow::Borrowed(old);
    // The bits of a byte first, which several fields may share.
    let mut set = Vec::new();
    for patch in &patches {
        let Some(mask) = &patch.mask else {
            continue;
        };
        set.resize(old.len(), 0u8);
        let bytes = bytes.to_mut();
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
    let mut from = 0;
    for patch in &patches {
        let bits = set.get(patch.at.clone());
        if patch.at.start < from || bits.is_some_and(|set| set.iter().any(|set| *set != 0)) {
            return Err(Refused::Overlap { field: patch.field });
        }
        from = patch.at.end;
    }
    let mut moves = Moves::default();
    // What is as long as what it replaces moves nothing.
    for patch in &patches {
        if patch.bytes.len() != patch.at.len() {
            moves.push(patch);
        }
    }
    let Some(last) = moves.all.last() else {
        let mut bytes = bytes.into_owned();
        for patch in patches {
            bytes[patch.at].copy_from_slice(&patch.bytes);
        }
        return Ok((bytes, moves));
    };
    let mut to = Vec::with_capacity(bytes.len().saturating_add_signed(last.after));
    let mut from = 0;
    for patch in patches {
        to.extend_from_slice(&bytes[from..patch.at.start]);
        to.extend_from_slice(&patch.bytes);
        from = patch.at.end;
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
    /// The fields that it was made of, for one that an instance joins: it
    /// is cut over them again, and decoded from no bytes of its own.
    pub parts: Option<&'s super::joined::Parts>,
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
        let mut own = std::mem::take(&mut patches[stream]);
        let source = stream
            .checked_sub(1)
            .and_then(|index| sources[index].as_ref());
        // What is joined, and is not changed itself, is what it is made of.
        let parts = source.and_then(|source| Some((source.parts?, source.field)));
        let is_asked = !own.is_empty();
        if let (Some((parts, field)), false) = (parts, is_asked) {
            own = parts.follow((input, parsed), stream, &patches, field);
        }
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
        if let Some(parts) = source.parts {
            if let (Some(new), true) = (new, is_asked) {
                parts.cut((input, parsed), (stream, new), &mut patches, source.field)?;
            }
            continue;
        }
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
    let is_there = |(one, start): (&Stream, &u64)| one.start == *start;
    let stays = all.iter().all(|(_, moves)| moves.all.is_empty())
        && parsed.streams.iter().zip(&starts[1..]).all(is_there);
    let new = |(field, span): (usize, &Span)| {
        let at = match is_number(span) {
            true => span.start..span.end,
            false => both(field, span.start..span.end)?,
        };
        Ok(Span {
            start: at.start,
            end: at.end,
            ..*span
        })
    };
    let spans = match stays {
        true => parsed.spans.clone(),
        false => parsed
            .spans
            .iter()
            .enumerate()
            .map(new)
            .collect::<Result<_, _>>()?,
    };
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

#[cfg(test)]
mod tests {
    use std::cmp::Ordering::{Equal, Greater, Less};

    use trame_testing::drawn::{Choices, drawn};

    use super::*;

    /// The new place of an address, by all that is replaced before it.
    fn place(patches: &[Patch], address: usize, is_end: bool, field: usize) -> Option<usize> {
        let mut place = address;
        for Patch {
            at,
            bytes,
            field: of,
            ..
        } in patches
        {
            let is_before = match (at.is_empty(), at.end.cmp(&address)) {
                (_, Less) | (false, Equal) => true,
                _ if at.start >= address && !at.is_empty() => false,
                (true, Equal) => *of != field || is_end,
                (true, Greater) => false,
                (false, Greater) if bytes.len() == at.len() => false,
                (false, Greater) => return None,
            };
            if is_before {
                place = place + bytes.len() - at.len();
            }
        }
        Some(place)
    }

    fn patches(choices: &mut Choices, long: usize) -> Vec<Patch> {
        let mut from = 0;
        let count = choices.below(6);
        let patch = |_| {
            let start = from + choices.below(long - from + 1);
            let end = start + choices.below((long - start).min(3) + 1);
            from = end;
            Patch {
                at: start..end,
                bytes: (0..choices.below(4)).map(|_| 0xf0).collect(),
                mask: None,
                field: choices.below(4),
            }
        };
        (0..count).map(patch).collect()
    }

    #[test]
    fn what_stands_after_other_bytes_moves_with_them() {
        drawn(3000, 40, |choices| {
            let old: Vec<u8> = (0..choices.below(12) as u8).collect();
            let mut all = patches(choices, old.len());
            all.sort_by_key(|patch| (patch.at.start, patch.at.end, patch.field));
            let (new, moves) = patched(&old, all.clone()).unwrap();
            let mut wanted = old.clone();
            for patch in all.iter().rev() {
                wanted.splice(patch.at.clone(), patch.bytes.iter().copied());
            }
            assert_eq!(new, wanted, "{all:?}");
            let one = Piece {
                field: choices.below(4),
                at: 0..0,
            };
            for address in 0..=old.len() {
                for is_end in [false, true] {
                    let is = moves.place(address, &one, &[], is_end);
                    let wanted = place(&all, address, is_end, one.field);
                    assert_eq!(is, wanted, "{address} {is_end} {} {all:?}", one.field);
                }
            }
        });
    }

    #[test]
    fn bytes_that_two_fields_say_otherwise_are_refused() {
        let patch = |at, bytes: &[u8], mask: Option<u8>, field| Patch {
            at,
            bytes: bytes.to_vec(),
            mask: mask.map(|mask| vec![mask]),
            field,
        };
        let put = |all: Vec<Patch>| patched(&[0x12, 0x34, 0x56], all).map(|(bytes, _)| bytes);
        let overlap = |field| Err(Refused::Overlap { field });
        let whole = patch(0..2, &[1, 2], None, 0);
        // One that begins in the other, as long as what it replaces or not.
        let same = patch(1..2, &[3], None, 1);
        assert_eq!(put(vec![whole.clone(), same.clone()]), overlap(1));
        let longer = patch(1..2, &[3, 4], None, 1);
        assert_eq!(put(vec![whole.clone(), longer]), overlap(1));
        assert_eq!(
            put(vec![whole.clone(), whole.clone()]),
            Ok(vec![1, 2, 0x56])
        );
        // Bits of a byte, with others of it, with the same and with all.
        let high = patch(1..2, &[0xf0], Some(0xf0), 2);
        let low = patch(1..2, &[0x05], Some(0x0f), 3);
        assert_eq!(put(vec![high.clone(), low]), Ok(vec![0x12, 0xf5, 0x56]));
        let other = patch(1..2, &[0xe0], Some(0xf0), 3);
        assert_eq!(put(vec![high.clone(), other]), overlap(3));
        assert_eq!(put(vec![high, same]), overlap(1));
    }
}
