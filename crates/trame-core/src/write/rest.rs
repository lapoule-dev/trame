//! What the values of a file do not say of it.

use std::collections::BTreeMap;
use std::ops::Range;

use super::Refused;
use crate::hash::Hash;
use crate::lower::{Lowered, Reading};
use crate::model::Meaning;
use crate::plan::{Parsed, Span, run};

/// What the values of a file do not say of it: with it, the file that is made
/// from them is the same to the last byte.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rest {
    /// How long the file is, when that is said: it is refused when it is
    /// not. Nothing is asked of its length otherwise.
    pub long: Option<usize>,
    /// What decodes to other bytes, and that encoding these does not give
    /// back: the hash of what it decodes to, then the bytes of the file.
    pub encoded: Vec<(Hash, Vec<u8>)>,
    /// What stands with the values, and goes where they go.
    pub left: Left,
    /// What is other in the file than in what all this makes, in the order of
    /// the places, and the hash of what they are put in. It is another when a
    /// value is, and these bytes are then of another file: they are refused.
    pub other: Option<(Hash, Vec<Piece>)>,
}

/// What no value says of a structure, or of another value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Left {
    /// The bytes between those that its values say, in the order of the
    /// places. Those of a structure that takes the bytes of another one are
    /// with that one.
    pub gaps: Vec<Gap>,
    /// Those after the last that a value says.
    pub after: Option<Gap>,
    /// How a value that holds no others is written, when it is not as others
    /// of its worth are: its bytes, and those that stand for it otherwise.
    pub spelled: Option<(Vec<u8>, Vec<u8>)>,
    /// Of a value that is not what a relation of the description asks for, a
    /// checksum among others: what it is, and what it should be. It stays
    /// what it is while both are the same.
    pub unheld: Option<(String, String)>,
    /// The same for the values that it holds, by their places among them.
    pub inside: BTreeMap<usize, Left>,
}

/// Bytes that no value says, one run after the other: there is room for many,
/// and most are zeros.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gap(pub Vec<Run>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Run {
    /// So many zeros.
    Zeros(usize),
    Bytes(Vec<u8>),
}

/// As many zeros as this between others are counted. Fewer are bytes as the
/// others are.
const ZEROS: usize = 16;

impl Gap {
    pub(super) fn of(bytes: &[u8]) -> Gap {
        let mut all = Vec::new();
        let (mut from, mut at) = (0, 0);
        while at < bytes.len() {
            let zeros = bytes[at..].iter().take_while(|byte| **byte == 0).count();
            if zeros == bytes.len() || zeros >= ZEROS {
                if from < at {
                    all.push(Run::Bytes(bytes[from..at].to_vec()));
                }
                all.push(Run::Zeros(zeros));
                from = at + zeros;
            }
            at += zeros.max(1);
        }
        if from < bytes.len() {
            all.push(Run::Bytes(bytes[from..].to_vec()));
        }
        Gap(all)
    }

    /// How many bytes it is: the most that a length says, when its runs
    /// are more together, which no file holds.
    pub fn long(&self) -> usize {
        let all = self.0.iter().map(Run::long);
        all.fold(0, usize::saturating_add)
    }
}

impl Run {
    pub fn long(&self) -> usize {
        match self {
            Run::Zeros(long) => *long,
            Run::Bytes(bytes) => bytes.len(),
        }
    }
}

impl Left {
    pub fn is_empty(&self) -> bool {
        *self == Left::default()
    }

    /// Whether it has bytes of a structure, and not of what it holds.
    pub(super) fn has_bytes(&self) -> bool {
        !self.gaps.is_empty() || self.after.is_some()
    }

    /// The place of a value that is held, by the places that lead to it.
    pub fn at(&mut self, steps: &[usize]) -> &mut Left {
        let deeper = |left, step: &usize| -> &mut Left {
            let left: &mut Left = left;
            left.inside.entry(*step).or_default()
        };
        steps.iter().fold(self, deeper)
    }

    /// How many bytes are given, those of what it holds included, and the
    /// zeros that are counted left out.
    pub fn count(&self) -> usize {
        let runs = self.gaps.iter().chain(&self.after).flat_map(|gap| &gap.0);
        let own = runs.map(|run| match run {
            Run::Zeros(_) => 0,
            Run::Bytes(bytes) => bytes.len(),
        });
        let spelled = self.spelled.iter().map(|(bytes, _)| bytes.len());
        let inside = self.inside.values().map(Left::count);
        own.chain(spelled).chain(inside).sum()
    }
}

/// Bytes of a file that stand for others.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Where these are in what was made.
    pub at: usize,
    /// How many they are.
    pub over: usize,
    pub bytes: Vec<u8>,
}

/// How many bytes that are the same may stand between two that are not in
/// what is kept of them.
const BETWEEN: usize = 16;

impl Rest {
    /// The file, from what its values make. It is refused when they are
    /// others, and when the length that is said for it is not one that it can
    /// have: shorter than what they make, where no piece says which bytes go,
    /// longer by more zeros that nothing says than there is `room` for, or
    /// another than the pieces make it where they say which bytes go and
    /// come. Where no piece is given nothing is added: it is the length of
    /// what they make.
    ///
    /// `room` is how many bytes that no value says may still be made once
    /// the values have made the file: the zeros that are added here are of
    /// the same count as those that are in it already.
    pub(super) fn put_in(&self, mut made: Vec<u8>, room: usize) -> Result<Vec<u8>, Refused> {
        let Some((of, bytes)) = &self.other else {
            // The file is what was made, which is as long as is said.
            return match self.long.filter(|long| *long != made.len()) {
                Some(given) => Err(Refused::Length {
                    given,
                    made: made.len(),
                    most: made.len(),
                }),
                None => Ok(made),
            };
        };
        if Hash::of(&made) != *of {
            return Err(Refused::OtherRest);
        }
        let is_in_place = bytes.iter().all(|one| one.over == one.bytes.len());
        if let (true, Some(long)) = (is_in_place, self.long) {
            // Where the end of the file is said, it is made that long. What
            // is added is given by a piece, or is a zero.
            let past = |one: &Piece| {
                let end = one.at.saturating_add(one.bytes.len());
                end.saturating_sub(one.at.max(made.len()))
            };
            let given = bytes.iter().map(past).fold(0, usize::saturating_add);
            let most = made.len().saturating_add(given).saturating_add(room);
            if long < made.len() || long > most {
                return Err(Refused::Length {
                    given: long,
                    made: made.len(),
                    most,
                });
            }
            made.resize(long, 0);
        }
        let file = self.pieces_in(made, bytes, is_in_place);
        let file = file.ok_or(Refused::OtherRest)?;
        // Pieces that are not as long as what they stand for say how long
        // the file is.
        match self.long.filter(|long| *long != file.len()) {
            None => Ok(file),
            Some(given) => Err(Refused::Pieces {
                given,
                made: file.len(),
            }),
        }
    }

    /// Puts pieces in what was made, which is as long as the file when they
    /// are as long as what they stand for.
    fn pieces_in(&self, mut made: Vec<u8>, bytes: &[Piece], is_in_place: bool) -> Option<Vec<u8>> {
        let mut from = 0;
        if is_in_place {
            for one in bytes {
                // They are in order.
                one.at.checked_sub(from)?;
                from = one.at.checked_add(one.over)?;
                made.get_mut(one.at..from)?.copy_from_slice(&one.bytes);
            }
            return Some(made);
        }
        let mut file = Vec::with_capacity(self.long.map_or(0, |long| long.min(made.len())));
        for one in bytes {
            file.extend(made.get(from..one.at)?);
            file.extend(&one.bytes);
            from = one.at.checked_add(one.over)?;
        }
        file.extend(made.get(from..)?);
        Some(file)
    }
}

/// The bytes that a file has where another has others, or none: a zero that
/// the other lacks is no difference, and what the other has past its end is
/// one piece that stands for nothing.
pub(super) fn others(made: &[u8], file: &[u8]) -> Vec<Piece> {
    let mut all: Vec<Range<usize>> = Vec::new();
    for (at, byte) in file.iter().enumerate() {
        if made.get(at).copied().unwrap_or(0) == *byte {
            continue;
        }
        match all.last_mut() {
            Some(last) if at - last.end <= BETWEEN => last.end = at + 1,
            _ => all.push(at..at + 1),
        }
    }
    let kept = all.into_iter().map(|range| Piece {
        at: range.start,
        over: range.len(),
        bytes: file[range].to_vec(),
    });
    // What was made past the end of the file is not in it: that is said.
    let past = made.len().saturating_sub(file.len());
    let cut = (past > 0).then(|| Piece {
        at: file.len(),
        over: past,
        bytes: Vec::new(),
    });
    kept.chain(cut).collect()
}

/// The same for a text, whose values are the same and stand elsewhere: what
/// is between two of them is looked at by itself, and so is each.
pub(super) fn of_text(lowered: &Lowered, made: &[u8], file: &[u8], parsed: &Parsed) -> Vec<Piece> {
    let again = run(&lowered.plan, made).ok().flatten();
    let old = again.map(|again| values(lowered, &again.spans));
    let mut new = values(lowered, &parsed.spans);
    let mut old = old.unwrap_or_default();
    if old.len() != new.len() {
        (old, new) = (Vec::new(), Vec::new());
    }
    let mut pieces: Vec<Piece> = Vec::new();
    let mut look = |old: Range<usize>, new: Range<usize>| {
        let (old_bytes, new_bytes) = (&made[old.clone()], &file[new]);
        let same = |(one, other): &(&u8, &u8)| one == other;
        let first = old_bytes.iter().zip(new_bytes).take_while(same).count();
        let (old_bytes, new_bytes) = (&old_bytes[first..], &new_bytes[first..]);
        let ends = old_bytes.iter().rev().zip(new_bytes.iter().rev());
        let last = ends.take_while(same).count();
        let (over, bytes) = (old_bytes.len() - last, &new_bytes[..new_bytes.len() - last]);
        let at = old.start + first;
        match pieces.last_mut() {
            _ if over == 0 && bytes.is_empty() => {}
            Some(one) if one.at + one.over == at => {
                one.over += over;
                one.bytes.extend(bytes);
            }
            _ => pieces.push(Piece {
                at,
                over,
                bytes: bytes.to_vec(),
            }),
        }
    };
    let (mut from, mut to) = (0, 0);
    for (old, new) in old.into_iter().zip(new) {
        look(from..old.start, to..new.start);
        (from, to) = (old.end, new.end);
        look(old, new);
    }
    look(from..made.len(), to..file.len());
    pieces
}

/// Where the values are that hold no others.
fn values(lowered: &Lowered, spans: &[Span]) -> Vec<Range<usize>> {
    let mut all = Vec::new();
    let mut next = 0;
    while let Some(span) = spans.get(next) {
        next += 1;
        let reading = lowered.fields.get(span.field as usize);
        match reading.map(|field| &field.reading) {
            None
            | Some(
                Reading::Structure
                | Reading::Array
                | Reading::Means(Meaning::List | Meaning::Map)
                | Reading::Worth(_)
                | Reading::LeftOut(_),
            ) => {}
            Some(_) => {
                all.push(span.start as usize..span.end as usize);
                next += span.inside as usize;
            }
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::write::make::ROOM;

    fn piece(at: usize, over: usize, bytes: &[u8]) -> Piece {
        let bytes = bytes.to_vec();
        Piece { at, over, bytes }
    }

    fn rest(made: &[u8], long: usize, bytes: Vec<Piece>) -> Rest {
        Rest {
            long: Some(long),
            encoded: Vec::new(),
            left: Left::default(),
            other: Some((Hash::of(made), bytes)),
        }
    }

    #[test]
    fn bytes_are_put_in_the_place_of_others() {
        let made = b"abcdef";
        let put = |long, pieces: Vec<Piece>| rest(made, long, pieces).put_in(made.to_vec(), ROOM);
        assert_eq!(put(6, vec![]).unwrap(), made);
        // In place, the file ends where it is said to.
        assert_eq!(put(8, vec![piece(1, 1, b"X")]).unwrap(), b"aXcdef\0\0");
        assert_eq!(put(8, vec![piece(7, 1, b"X")]).unwrap(), b"abcdef\0X");
        // More or fewer than there were.
        let two = vec![piece(0, 0, b"__"), piece(2, 3, b"X")];
        assert_eq!(put(6, two.clone()).unwrap(), b"__abXf");
        // Not as long as it is said to be: the pieces say how long it is.
        let with_pieces = Refused::Pieces { given: 7, made: 6 };
        assert_eq!(put(7, two), Err(with_pieces));
        // Out of order, or past the end.
        let other = Err(Refused::OtherRest);
        assert_eq!(put(6, vec![piece(3, 1, b"X"), piece(2, 1, b"X")]), other);
        assert_eq!(put(6, vec![piece(6, 1, b"X")]), other);
        assert_eq!(put(6, vec![piece(usize::MAX, 1, b"X")]), other);
        assert_eq!(put(6, vec![piece(2, usize::MAX, b"X")]), other);
        // What other values make.
        assert_eq!(
            rest(made, 6, vec![]).put_in(b"abcdeg".to_vec(), ROOM),
            other
        );
    }

    /// The length that is said cuts nothing of what was made, and adds no
    /// more zeros than there is room for.
    #[test]
    fn the_length_of_a_file_is_one_that_it_can_have() {
        let made = b"abcdef";
        let put = |long, pieces: Vec<Piece>| rest(made, long, pieces).put_in(made.to_vec(), 4);
        let refused = |given, most| {
            let made = made.len();
            Err(Refused::Length { given, made, most })
        };
        // Shorter: bytes that values say would go, and nothing says which.
        assert_eq!(put(3, vec![]), refused(3, 10));
        assert_eq!(put(5, vec![piece(1, 1, b"X")]), refused(5, 10));
        // A piece says which.
        assert_eq!(put(3, vec![piece(3, 3, b"")]).unwrap(), b"abc");
        // Longer by so many zeros at most: what a piece gives is none.
        assert_eq!(put(10, vec![]).unwrap(), b"abcdef\0\0\0\0");
        assert_eq!(put(11, vec![]), refused(11, 10));
        let given = || vec![piece(8, 2, b"XY")];
        assert_eq!(put(12, given()).unwrap(), b"abcdef\0\0XY\0\0");
        assert_eq!(put(13, given()), refused(13, 12));
        // Of a piece, only what it gives past the end of what was made: what
        // it gives before is where other bytes were.
        let inside = || vec![piece(1, 2, b"XY")];
        assert_eq!(put(10, inside()).unwrap(), b"aXYdef\0\0\0\0");
        assert_eq!(put(11, inside()), refused(11, 10));
        let across = || vec![piece(5, 3, b"XYZ")];
        assert_eq!(put(12, across()).unwrap(), b"abcdeXYZ\0\0\0\0");
        assert_eq!(put(13, across()), refused(13, 12));
        let far_piece = || vec![piece(usize::MAX, 2, b"XY")];
        assert_eq!(put(11, far_piece()), refused(11, 10));
        // The room is what making the file left: none adds nothing.
        let left = |room, long| rest(made, long, vec![]).put_in(made.to_vec(), room);
        assert_eq!(left(0, 6).unwrap(), made);
        assert_eq!(left(0, 7), refused(7, 6));
        assert_eq!(left(1, 7).unwrap(), b"abcdef\0");
        assert_eq!(left(1, 8), refused(8, 7));
        // The bound that is stated: nothing is made that long first.
        let far = |long| rest(made, long, vec![]).put_in(made.to_vec(), ROOM);
        let most = made.len() + ROOM;
        assert_eq!(far(most + 1), refused(most + 1, most));
        assert_eq!(far(usize::MAX), refused(usize::MAX, most));
    }

    /// With no piece, the length that is said is that of what was made:
    /// nothing is added to it, and nothing goes. None that is said asks for
    /// none, with pieces too.
    #[test]
    fn a_length_said_alone_is_that_of_what_was_made() {
        let made = b"abcdef";
        let put = |long: Option<usize>| {
            let other = None;
            let alone = Rest {
                long,
                other,
                ..rest(made, 0, vec![])
            };
            alone.put_in(made.to_vec(), ROOM)
        };
        let refused = |given| {
            let (made, most) = (made.len(), made.len());
            Err(Refused::Length { given, made, most })
        };
        assert_eq!(put(Some(6)).unwrap(), made);
        assert_eq!(put(None).unwrap(), made);
        for other in [0, 5, 7, usize::MAX] {
            assert_eq!(put(Some(other)), refused(other));
        }
        let with = |bytes: Vec<Piece>| {
            let long = None;
            let pieces = Rest {
                long,
                ..rest(made, 0, bytes)
            };
            pieces.put_in(made.to_vec(), ROOM)
        };
        assert_eq!(with(vec![piece(1, 1, b"X")]).unwrap(), b"aXcdef");
        let two = vec![piece(0, 0, b"__"), piece(2, 3, b"X")];
        assert_eq!(with(two).unwrap(), b"__abXf");
        assert_eq!(with(vec![piece(7, 1, b"X")]), Err(Refused::OtherRest));
    }

    /// Runs that are more together than a length says are as long as the
    /// most that one says, and not what is left of their sum.
    #[test]
    fn a_gap_is_no_shorter_for_being_past_what_a_length_says() {
        let long = |runs: &[Run]| Gap(runs.to_vec()).long();
        assert_eq!(long(&[]), 0);
        assert_eq!(
            long(&[Run::Zeros(3), Run::Bytes(vec![7, 8]), Run::Zeros(1)]),
            6
        );
        assert_eq!(
            long(&[Run::Zeros(usize::MAX - 1), Run::Zeros(1)]),
            usize::MAX
        );
        assert_eq!(long(&[Run::Zeros(usize::MAX), Run::Zeros(2)]), usize::MAX);
        let far = [
            Run::Zeros(usize::MAX),
            Run::Bytes(vec![7]),
            Run::Zeros(usize::MAX),
        ];
        assert_eq!(long(&far), usize::MAX);
    }

    #[test]
    fn what_is_other_is_kept_with_what_is_close_to_it() {
        let made = [0; 60];
        let mut file = [0; 70];
        for at in [3, 5, 5 + BETWEEN + 1, 5 + 2 * BETWEEN + 3, 65] {
            file[at] = 1;
        }
        let found = others(&made, &file);
        let places: Vec<_> = found.iter().map(|one| (one.at, one.over)).collect();
        assert_eq!(places, [(3, 20), (40, 1), (65, 1)]);
        assert_eq!(
            rest(&made, 70, found).put_in(made.to_vec(), ROOM).unwrap(),
            file
        );
    }

    #[test]
    fn what_was_made_past_the_end_of_a_file_is_said_to_go() {
        let (made, file) = (b"abcdef", b"aXc");
        let found = others(made, file);
        assert_eq!(found, [piece(1, 1, b"X"), piece(3, 3, b"")]);
        assert_eq!(
            rest(made, 3, found).put_in(made.to_vec(), ROOM).unwrap(),
            file
        );
        // Nothing goes of what is no longer than the file.
        assert_eq!(others(file, file), []);
        assert_eq!(others(file, made), [piece(1, 5, b"bcdef")]);
    }
}
