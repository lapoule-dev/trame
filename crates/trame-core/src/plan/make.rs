//! Bytes that a run makes: the pieces they are joined from, and the changes
//! made to the whole, for [`Op::Make`](super::Op::Make).
//!
//! Both engines make them in one place, [`Streams::make`](super::Streams::make),
//! so that they give the same bytes. What that costs, and what ends a run
//! there, is stated in the module above.
//!
//! Text that is made is UTF-8: two texts are the same when their bytes are,
//! and stand in the order of their characters. A change is made to what it
//! is given, whether that is text or not:
//!
//! - [`Change::Encoding`] reads the bytes as text in an encoding, which
//!   fails when they are none, as [`Encoding::decode`] says, and writes that
//!   text in another, which fails when it cannot, as [`Encoding::encode`]
//!   says. From UTF-8 to itself it changes nothing, and fails for bytes that
//!   are no text.
//! - [`Change::Reversed`] and [`Change::Between`] count characters of UTF-8
//!   as the length of a string is counted: a character is a byte that does
//!   not continue one, which 0x80 to 0xBF do, and those that continue it.
//!   Nothing else is asked of the bytes: what is not UTF-8 is cut the same
//!   way. Only bytes that start with one that continues a character are
//!   refused: it is in no character.

use super::Num;
use crate::encoding::Encoding;
use serde::{Deserialize, Serialize};

/// The most pieces one operation joins. More are joined from streams that
/// were made before.
pub const MAX_PIECES: usize = 64;

/// The most changes one operation makes.
pub const MAX_CHANGES: usize = 16;

/// What [`Op::Make`](super::Op::Make) makes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Make {
    /// Joined in this order, [`MAX_PIECES`] at most. None is no byte.
    pub pieces: Vec<Piece>,
    /// Made in this order to all that was joined, [`MAX_CHANGES`] at most.
    pub changes: Vec<Change>,
}

/// Bytes that others are joined to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Piece {
    /// These.
    Const(Vec<u8>),
    /// The `len` bytes that stand at the address `pos`: in the input, or in
    /// a stream of the run, whichever is being read. It fails when they do
    /// not stand there.
    At { pos: Num, len: Num },
    /// The byte that this number is. It fails for a number that is none.
    Byte(Num),
    /// The eight bytes of a number, the lowest first.
    Word(Num),
    /// A number in decimal: its digits, with no zero before them, after a
    /// `-` when it is below zero. It is read with a sign or without one.
    Decimal { value: Num, signed: bool },
    /// The bytes that each element of a list is, end to end, the first one
    /// first. The list is a chain of records, as a function is handed one of
    /// bytes ([`Held`](super::Held)): `last` is the address of its last
    /// record, which is not looked at when `count`, how many there are, is 0.
    /// It fails where a record or the bytes of one do not stand there.
    Each { last: Num, count: Num },
}

/// What is made of all the bytes that were joined, or of what the change
/// before gave.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Change {
    /// The same text, in another encoding.
    Encoding { from: Encoding, to: Encoding },
    /// The characters in the other order.
    Reversed,
    /// The characters from a place up to another, counted from 0. It fails
    /// when the text has not all of them, and when the places are not in
    /// order.
    Between { from: Num, to: Num },
}

impl Make {
    /// The numbers it works out, in order: those of the pieces, then those
    /// of the changes. A checked one has two for each at most.
    pub fn nums(&self) -> impl Iterator<Item = &Num> {
        let pieces = self.pieces.iter().map(|piece| match piece {
            Piece::Const(_) => [None, None],
            Piece::Byte(value) | Piece::Word(value) | Piece::Decimal { value, .. } => {
                [Some(value), None]
            }
            Piece::At { pos, len } => [Some(pos), Some(len)],
            Piece::Each { last, count } => [Some(last), Some(count)],
        });
        let changes = self.changes.iter().map(|change| match change {
            Change::Encoding { .. } | Change::Reversed => [None, None],
            Change::Between { from, to } => [Some(from), Some(to)],
        });
        pieces.chain(changes).flatten().flatten()
    }

    /// The pieces and the changes, each number worked out by `num`.
    pub(super) fn worked_out<'a>(
        &'a self,
        num: impl Fn(&Num) -> i64,
    ) -> (Vec<Part<'a>>, Vec<Turn>) {
        let part = |piece: &'a Piece| match piece {
            Piece::Const(bytes) => Part::Const(bytes),
            Piece::At { pos, len } => Part::At {
                pos: num(pos),
                len: num(len),
            },
            Piece::Byte(value) => Part::Byte(num(value)),
            Piece::Word(value) => Part::Word(num(value)),
            Piece::Decimal { value, signed } => Part::Decimal {
                value: num(value),
                signed: *signed,
            },
            Piece::Each { last, count } => Part::Each {
                last: num(last),
                count: num(count),
            },
        };
        let turn = |change: &Change| match change {
            Change::Encoding { from, to } => Turn::Encoding {
                from: *from,
                to: *to,
            },
            Change::Reversed => Turn::Reversed,
            Change::Between { from, to } => Turn::Between {
                from: num(from),
                to: num(to),
            },
        };
        let parts = self.pieces.iter().map(part).collect();
        (parts, self.changes.iter().map(turn).collect())
    }
}

/// A [`Piece`] with its numbers worked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part<'a> {
    Const(&'a [u8]),
    At { pos: i64, len: i64 },
    Byte(i64),
    Word(i64),
    Decimal { value: i64, signed: bool },
    Each { last: i64, count: i64 },
}

/// A [`Change`] with its numbers worked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Encoding { from: Encoding, to: Encoding },
    Reversed,
    Between { from: i64, to: i64 },
}

/// Why bytes could not be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unmade {
    /// A piece is not bytes of the run: `len` bytes from the address `pos`.
    Piece { pos: i64, len: i64 },
    /// A piece is one byte, and this number is none.
    Byte(i64),
    /// The bytes are not text in this encoding.
    NotText(Encoding),
    /// This encoding cannot write the text, or can write it in more than
    /// one way.
    NotWritten(Encoding),
    /// The text has not these characters, from a place up to another.
    NoPart { from: i64, to: i64 },
}

/// The room that a number takes in decimal at most, its sign included.
pub(super) const DIGITS: usize = 20;

/// A number in decimal, written at the end of this room.
pub(super) fn decimal(value: i64, signed: bool, room: &mut [u8; DIGITS]) -> &[u8] {
    let below = signed && value < 0;
    let mut left = match below {
        true => value.unsigned_abs(),
        false => value as u64,
    };
    let mut at = room.len();
    let mut put = |byte| {
        at -= 1;
        room[at] = byte;
    };
    loop {
        put(b'0' + (left % 10) as u8);
        left /= 10;
        if left == 0 {
            break;
        }
    }
    if below {
        put(b'-');
    }
    &room[at..]
}

impl Turn {
    /// What the change makes of these bytes: a few times as many at most.
    pub(super) fn of(self, bytes: &[u8]) -> Result<Vec<u8>, Unmade> {
        match self {
            Turn::Encoding { from, to } => {
                let text = from.decode(bytes).ok_or(Unmade::NotText(from))?;
                to.encode(&text).ok_or(Unmade::NotWritten(to))
            }
            Turn::Reversed => Ok(reversed(characters(bytes)?)),
            Turn::Between { from, to } => {
                let part = between(characters(bytes)?, from, to);
                part.ok_or(Unmade::NoPart { from, to })
            }
        }
    }
}

/// Whether a byte of UTF-8 continues a character.
fn continues(byte: u8) -> bool {
    byte & 0xc0 == 0x80
}

/// These bytes, when they can be cut in characters.
fn characters(bytes: &[u8]) -> Result<&[u8], Unmade> {
    match bytes.first().is_some_and(|first| continues(*first)) {
        true => Err(Unmade::NotText(Encoding::Utf8)),
        false => Ok(bytes),
    }
}

/// The characters in the other order.
fn reversed(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut end = text.len();
    for start in (0..text.len()).rev() {
        if !continues(text[start]) {
            out.extend_from_slice(&text[start..end]);
            end = start;
        }
    }
    out
}

/// The characters from a place up to another, when the text has them.
fn between(text: &[u8], from: i64, to: i64) -> Option<Vec<u8>> {
    let from = usize::try_from(from).ok()?;
    let more = usize::try_from(to).ok()?.checked_sub(from)?;
    // Where each character starts, then where the last one ends.
    let starts = (0..text.len()).filter(|at| !continues(text[*at]));
    let mut starts = starts.chain([text.len()]);
    let start = starts.nth(from)?;
    let end = match more.checked_sub(1) {
        None => start,
        Some(before) => starts.nth(before)?,
    };
    Some(text[start..end].to_vec())
}
