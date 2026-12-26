//! How generated code says what bytes a run makes, for `Op::Make`.
//!
//! What is constant, the pieces and the changes but for their numbers, is
//! written among the tables of the unit ([`written`]), an encoding by its
//! name. The numbers are worked out by the code and left where a rule leaves
//! what it gives back, in the order of `Make::nums`. The host puts the two
//! together ([`read`]).
//!
//! The writing is part of the code of a unit: a change to it raises
//! `emit::CODE`.

use crate::function::{chunk, count, take, take_chunk, take_count};
use trame_core::encoding::Encoding;
use trame_core::plan::{Change, Make, Part, Piece, Turn};

/// The kinds of pieces, as they are written.
const CONST: u8 = 0;
const AT: u8 = 1;
const BYTE: u8 = 2;
const SIGNED: u8 = 3;
const UNSIGNED: u8 = 4;
const WORD: u8 = 5;
const EACH: u8 = 6;

/// The kinds of changes, as they are written.
const ENCODING: u8 = 0;
const REVERSED: u8 = 1;
const BETWEEN: u8 = 2;

/// What is constant in bytes to make: how many pieces, then the kind of
/// each, and its bytes when they are constant; how many changes, then the
/// kind of each, and its two encodings when it is one of those.
pub(crate) fn written(make: &Make) -> Vec<u8> {
    let mut out = Vec::new();
    count(&mut out, make.pieces.len());
    for piece in &make.pieces {
        match piece {
            Piece::Const(bytes) => {
                out.push(CONST);
                chunk(&mut out, bytes);
            }
            Piece::At { .. } => out.push(AT),
            Piece::Byte(_) => out.push(BYTE),
            Piece::Word(_) => out.push(WORD),
            Piece::Decimal { signed: true, .. } => out.push(SIGNED),
            Piece::Decimal { signed: false, .. } => out.push(UNSIGNED),
            Piece::Each { .. } => out.push(EACH),
        }
    }
    count(&mut out, make.changes.len());
    for change in &make.changes {
        match change {
            Change::Encoding { from, to } => {
                out.push(ENCODING);
                chunk(&mut out, from.name().as_bytes());
                chunk(&mut out, to.name().as_bytes());
            }
            Change::Reversed => out.push(REVERSED),
            Change::Between { .. } => out.push(BETWEEN),
        }
    }
    out
}

fn take_kind(rest: &mut &[u8]) -> Option<u8> {
    take(rest, 1)?.first().copied()
}

fn take_encoding(rest: &mut &[u8]) -> Option<Encoding> {
    Encoding::named(str::from_utf8(take_chunk(rest)?).ok()?)
}

/// The pieces and the changes, from what [`written`] wrote and the numbers,
/// each asked for once, by its place and in order. Nothing when it is not
/// what [`written`] writes.
pub(crate) fn read(
    written: &[u8],
    number: impl Fn(usize) -> i64,
) -> Option<(Vec<Part<'_>>, Vec<Turn>)> {
    let mut rest = written;
    let mut asked = 0;
    let mut next = || {
        asked += 1;
        number(asked - 1)
    };
    let mut parts = Vec::new();
    for _ in 0..take_count(&mut rest)? {
        parts.push(match take_kind(&mut rest)? {
            CONST => Part::Const(take_chunk(&mut rest)?),
            AT => Part::At {
                pos: next(),
                len: next(),
            },
            BYTE => Part::Byte(next()),
            WORD => Part::Word(next()),
            kind @ (SIGNED | UNSIGNED) => Part::Decimal {
                value: next(),
                signed: kind == SIGNED,
            },
            EACH => Part::Each {
                last: next(),
                count: next(),
            },
            _ => return None,
        });
    }
    let mut turns = Vec::new();
    for _ in 0..take_count(&mut rest)? {
        turns.push(match take_kind(&mut rest)? {
            ENCODING => Turn::Encoding {
                from: take_encoding(&mut rest)?,
                to: take_encoding(&mut rest)?,
            },
            REVERSED => Turn::Reversed,
            BETWEEN => Turn::Between {
                from: next(),
                to: next(),
            },
            _ => return None,
        });
    }
    rest.is_empty().then_some((parts, turns))
}
