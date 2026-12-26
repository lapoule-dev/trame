//! What no value says of a file, looked for in the file that the values were
//! read from.

use std::ops::Range;

use super::given::Given;
use super::layout::{bytes_of, start_of, stream_of};
use super::{Left, Put};
use crate::computed::{At, FIRST};
use crate::lower::Lowered;
use crate::plan::{Parsed, Span};

/// A file that was read, and where each of its values is.
pub(super) struct Original<'f> {
    input: &'f [u8],
    parsed: &'f Parsed,
    /// The addresses of each value, by its place among those that are given.
    values: Vec<Option<Range<u64>>>,
}

impl<'f> Original<'f> {
    /// `given` is what the file is worth.
    pub fn new(
        lowered: &Lowered,
        input: &'f [u8],
        parsed: &'f Parsed,
        given: &Given<'_>,
    ) -> Original<'f> {
        let mut values = vec![None; given.how_many()];
        let mut left = vec![(FIRST, 0..parsed.spans.len())];
        while let Some((at, within)) = left.pop() {
            let spans = kids(&parsed.spans, within);
            let held = given.held(at);
            let mut found = |kid: At, index: usize| {
                let Span {
                    start, end, inside, ..
                } = parsed.spans[index];
                values[kid as usize] = Some(start..end);
                left.push((kid, index + 1..index + 1 + inside as usize));
            };
            match given.get(at) {
                Some(Put::Map(items)) => {
                    // They are in the same order, but for some.
                    let mut next = 0;
                    for index in spans {
                        let field = &lowered.fields[parsed.spans[index].field as usize];
                        let named = (0..items.len()).map(|past| (next + past) % items.len());
                        let is_it = |step: &usize| items[*step].0 == field.name;
                        if let Some(step) = named.into_iter().find(is_it) {
                            held.get(step).into_iter().for_each(|kid| found(kid, index));
                            next = step + 1;
                        }
                    }
                }
                Some(Put::List(items)) if spans.len() == items.len() => {
                    for (kid, index) in held.iter().zip(spans) {
                        found(kid, index);
                    }
                }
                // Numbers that are one field.
                Some(Put::List(items)) if spans.is_empty() && !items.is_empty() => {
                    let Some(all) = values[at as usize].clone() else {
                        continue;
                    };
                    let long = (all.end - all.start) / items.len() as u64;
                    for (index, kid) in held.iter().enumerate() {
                        let start = all.start + index as u64 * long;
                        values[kid as usize] = Some(start..start + long);
                    }
                }
                _ => {}
            }
        }
        Original {
            input,
            parsed,
            values,
        }
    }

    /// The bytes of a value: those of the file for its first structure.
    pub fn bytes(&self, at: At) -> Option<&'f [u8]> {
        if at == FIRST {
            return Some(self.input);
        }
        let range = self.values.get(at as usize)?.clone()?;
        let stream = stream_of(self.parsed, range.start);
        let start = start_of(self.parsed, stream);
        let bytes = bytes_of(self.input, self.parsed, stream);
        let place = |address: u64| usize::try_from(address.checked_sub(start)?).ok();
        bytes.get(place(range.start)?..place(range.end)?)
    }
}

/// The fields right under a place: those of a run in this range that no other
/// one of it holds.
fn kids(spans: &[Span], within: Range<usize>) -> Vec<usize> {
    let (mut next, mut all) = (within.start, Vec::new());
    while next < within.end {
        all.push(next);
        next += 1 + spans[next].inside as usize;
    }
    all
}

/// All that was found, in one tree.
pub(super) fn gathered(given: &Given<'_>, found: Vec<(At, Left)>) -> Left {
    let mut all = Left::default();
    for (at, left) in found {
        let into = all.at(&given.steps(at));
        if left.has_bytes() {
            (into.gaps, into.after) = (left.gaps, left.after);
        }
        into.spelled = left.spelled.or(into.spelled.take());
    }
    all
}

/// The bytes of a window that no value says, those of the windows in it left
/// out: between those that one says, then where the last of these ends.
pub(super) fn gaps(said: &[u8], held: &[Range<usize>]) -> (Vec<Range<usize>>, usize) {
    let last = said.iter().rposition(|mask| *mask != 0);
    let end = held.iter().map(|one| one.end).max().unwrap_or(0);
    let end = end.max(last.map_or(0, |last| last + 1));
    let mut held = held.to_vec();
    held.sort_by_key(|one| one.start);
    let (mut held, mut at) = (held.into_iter().peekable(), 0);
    let mut all: Vec<Range<usize>> = Vec::new();
    while at < end {
        if let Some(one) = held.next_if(|one| one.start <= at) {
            at = at.max(one.end);
            continue;
        }
        if said[at] != 0xff {
            match all.last_mut() {
                Some(last) if last.end == at => last.end += 1,
                _ => all.push(at..at + 1),
            }
        }
        at += 1;
    }
    (all, end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaps_are_between_what_is_said_and_in_no_other_window() {
        let said = [0xff, 0, 0, 0x0f, 0xff, 0, 0, 0, 0xff, 0, 0];
        assert_eq!(gaps(&said, &[]), (vec![1..4, 5..8], 9));
        // One window is within a gap, another follows the last that is said.
        assert_eq!(gaps(&said, &[6..7, 9..10]), (vec![1..4, 5..6, 7..8], 10));
        // They may stand on one another, and hold nothing.
        let held = [1..6, 2..3, 5..5, 5..8];
        assert_eq!(gaps(&said, &held), (vec![], 9));
        assert_eq!(gaps(&[0, 0], &[]), (vec![], 0));
        assert_eq!(gaps(&[], &[]), (vec![], 0));
    }
}
