//! Bytes that an instance joins, written.
//!
//! A run puts the bytes of a field of each element of a list end to end in
//! a stream that it makes, and reads an instance there. When what is read
//! there is another, the stream is cut again over those fields: each keeps
//! as many bytes as it had while there are some, and the last one takes
//! what is more. What says how long each is, and anything else that is said
//! of them, follows as for any field whose bytes are others, and the fields
//! whose bytes are others are told with what followed.
//!
//! Only the bytes of fields are cut again, and only fields that are bytes
//! as they stand: what an expression works out of an element has no place
//! in the file, and what has an end or a padding is not what was joined.
//!
//! When a file is made from its values, the elements say their bytes, and
//! what is given of the instance follows from them: it is not written.

use std::collections::{BTreeMap, HashSet};
use std::ops::Range;

use super::layout::{self, Patch};
use super::seen::Seen;
use super::{Edit, Refused, Undo, Writer, Written, layers};
use crate::computed::{Leaf, Read};
use crate::lower::{Cut, Reading};
use crate::plan::{Parsed, Span};

/// The fields that a stream was made of, in order: each by its place among
/// those of the run, and by the addresses of its bytes in the file that was
/// read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Parts(Vec<(usize, Range<u64>)>);

impl Parts {
    /// Puts the bytes that the stream has now in the place of those of its
    /// fields. Each field is given its bytes, those that it had too: another
    /// change of one of them is then a change of the same bytes, and is
    /// refused when it is not the same.
    ///
    /// The stream is one that was read, by its number, and its fields may be
    /// those of a file that others came in or went from: they are cut again
    /// only when they still hold what it had.
    pub(super) fn cut(
        &self,
        (input, parsed): (&[u8], &Parsed),
        (joined, new): (usize, &[u8]),
        patches: &mut [Vec<Patch>],
        field: usize,
    ) -> Result<(), Refused> {
        let refused = |why: &str| {
            let why = why.into();
            Err(Refused::Value { field, why })
        };
        let held = self.0.iter().map(|(_, at)| held(input, parsed, at));
        let held: Option<Vec<&[u8]>> = held.collect();
        if held.is_none_or(|held| held.concat() != layout::bytes_of(input, parsed, joined)) {
            return refused(OTHERS);
        }
        let Some(last) = self.0.len().checked_sub(1) else {
            return refused(NONE);
        };
        let mut to = 0;
        for (nth, (part, at)) in self.0.iter().enumerate() {
            let left = new.len() - to;
            let takes = match nth == last {
                true => left,
                false => long(at).min(left),
            };
            // One that had no byte and gets none is as it was, and nothing
            // may say what it would be decoded from.
            if at.is_empty() && takes == 0 {
                continue;
            }
            let (stream, at) = layout::place_of(parsed, at);
            // It was read before what it is joined in.
            if stream >= joined {
                return Err(Refused::Made { field });
            }
            patches[stream].push(Patch {
                at,
                bytes: new[to..to + takes].to_vec(),
                mask: None,
                field: *part,
            });
            to += takes;
        }
        Ok(())
    }

    /// What the stream becomes when some of its fields are others and
    /// nothing is changed in it: what takes the place of the bytes of each,
    /// as far as what is read in the stream still stands where it did.
    /// `field` is what is read there.
    pub(super) fn follow(
        &self,
        (input, parsed): (&[u8], &Parsed),
        joined: usize,
        patches: &[Vec<Patch>],
        field: usize,
    ) -> Vec<Patch> {
        let mut all = Vec::new();
        let mut from = 0;
        for (_, at) in &self.0 {
            let (stream, here) = layout::place_of(parsed, at);
            let is_in = |patch: &&Patch| match here.is_empty() {
                true => patch.at == here,
                false => patch.at.start < here.end && patch.at.end > here.start,
            };
            let mut others = patches[stream].iter().filter(is_in);
            if let Some(patch) = others.next() {
                // Of one that is changed in part, or twice, the run says.
                if others.next().is_some() || patch.at != here || patch.mask.is_some() {
                    return Vec::new();
                }
                all.push(Patch {
                    at: from..from + here.len(),
                    bytes: patch.bytes.clone(),
                    mask: None,
                    field,
                });
            }
            from += here.len();
        }
        if all.is_empty() {
            return all;
        }
        let start = layout::start_of(parsed, joined);
        let whole = start..start + layout::bytes_of(input, parsed, joined).len() as u64;
        let is_in = |span: &&Span| layout::stream_of(parsed, span.start) == joined;
        let is_one = |span: &Span| (span.start..span.end) == whole;
        let is_as_long = all.iter().all(|patch| patch.bytes.len() == patch.at.len());
        let is_decoded = parsed.streams.iter().any(|stream| {
            !stream.is_made() && layout::stream_of(parsed, stream.read.start) == joined
        });
        let is_known = start + from as u64 == whole.end
            && !is_decoded
            && (is_as_long || parsed.spans.iter().filter(is_in).all(is_one));
        if is_known { all } else { Vec::new() }
    }
}

/// Why a stream is not cut over fields that are not what it was made of.
const OTHERS: &str = "the elements that it joins are others now: what it reads in them \
                      is not changed at the same time";

/// Why it is not cut over none.
const NONE: &str = "it joins the bytes of no element: there is none to hold what it has now";

fn long(at: &Range<u64>) -> usize {
    (at.end - at.start) as usize
}

/// The bytes between two addresses, in the file or in a stream.
fn held<'a>(input: &'a [u8], parsed: &'a Parsed, at: &Range<u64>) -> Option<&'a [u8]> {
    let (stream, at) = layout::place_of(parsed, at);
    layout::bytes_of(input, parsed, stream).get(at)
}

/// Whether a stream is one that an instance joins: it is decoded from no
/// bytes of its own.
pub(super) fn is_joined(undo: &Undo) -> bool {
    matches!(undo, Undo::Joined(_) | Undo::NotJoined(_))
}

/// Adds to the fields that followed those that a stream was cut over
/// again, and whose bytes are others: `edits` has what was asked, and what
/// is told already.
pub(super) fn tell(
    keys: &[Option<(usize, Undo)>],
    (input, parsed): (&[u8], &Parsed),
    (bytes, fields): (&[u8], &Parsed),
    edits: &BTreeMap<Leaf, Edit>,
    followed: &mut Vec<usize>,
) {
    let all = keys.iter().flatten().filter_map(|(_, undo)| match undo {
        Undo::Joined(parts) => Some(parts),
        _ => None,
    });
    for (part, _) in all.flat_map(|parts| &parts.0) {
        let is_known = edits.keys().any(|(field, _)| field == part);
        let was = parsed.bytes(input, &parsed.spans[*part]);
        if !is_known && was != fields.bytes(bytes, &fields.spans[*part]) {
            followed.push(*part);
        }
    }
    followed.sort_unstable();
    followed.dedup();
}

impl Writer<'_> {
    /// Gives the stream that a run made for an instance that joins how it
    /// is written. The instance is read there, or in what the first of
    /// what decodes it is decoded from.
    pub(super) fn join<'v>(
        &self,
        parsed: &Parsed,
        seen: &Seen<'v>,
        (index, read): (usize, &Read<'v>),
        keys: &mut [Option<(usize, Undo)>],
    ) {
        let stream = layout::stream_of(parsed, parsed.spans[index].start);
        let last = stream.checked_sub(1);
        let decoded = last.and_then(|last| layers::streams(parsed, last, read.attr()));
        let made = match decoded.as_ref().and_then(|all| all.first()) {
            Some(first) => layout::read_from(parsed, *first).0.checked_sub(1),
            None => last,
        };
        let Some(made) = made.filter(|made| parsed.streams[*made].is_made()) else {
            return;
        };
        if keys[made].is_none() {
            keys[made] = Some((index, self.joined(parsed, seen, read)));
        }
    }

    /// The fields whose bytes hold what these ones are read in, in a file
    /// that was written: those that an instance joins, for one that is in
    /// such an instance, and those that these are in the same way.
    pub(super) fn joined_for(&self, written: &Written, all: &[usize]) -> Vec<usize> {
        let fields = &written.fields;
        let made = |field: usize| self.made_for(fields, &fields.spans[field]);
        let mut left: Vec<usize> = all.iter().filter_map(|field| made(*field)).collect();
        if left.is_empty() {
            return Vec::new();
        }
        let keys = self.keys_of(&written.bytes, fields);
        let (mut parts, mut done) = (Vec::new(), HashSet::new());
        while let Some(stream) = left.pop() {
            if !done.insert(stream) {
                continue;
            }
            if let Some((_, Undo::Joined(of))) = &keys[stream - 1] {
                let of = of.0.iter().map(|(part, _)| *part);
                left.extend(of.clone().filter_map(made));
                parts.extend(of);
            }
        }
        parts
    }

    /// How the stream that an instance joins is written: the fields that it
    /// is cut over, or why it is not.
    fn joined<'v>(&self, parsed: &Parsed, seen: &Seen<'v>, read: &Read<'v>) -> Undo {
        let (_, fields) = seen.file;
        let Some(parts) = seen.values.joined_from(read) else {
            let why = "it joins bytes that an expression works out of the elements: \
                       they are no field, and are not written";
            return Undo::NotJoined(why.into());
        };
        let is_whole = |part: &usize| {
            let field = fields.spans[*part].field as usize;
            let reading = self.lowered.fields.get(field).map(|field| &field.reading);
            matches!(reading, Some(Reading::Bytes(cut)) if *cut == Cut::default())
        };
        if !parts.iter().all(is_whole) {
            let why = "it joins bytes that are not those of a field as they stand in \
                       the file: an end or a padding is cut from them";
            return Undo::NotJoined(why.into());
        }
        // Where they stood in the file that was read: what replaces them is
        // put there.
        let at = |part: usize| parsed.spans[part].start..parsed.spans[part].end;
        Undo::Joined(Parts(
            parts.into_iter().map(|part| (part, at(part))).collect(),
        ))
    }
}

#[cfg(test)]
mod tests;
