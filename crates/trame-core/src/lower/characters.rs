//! The characters of a string in its bytes: what counts them, passes over
//! them and reads the number that they write, in each encoding.
//!
//! Each is done at the start of a view that is the string. Kaitai does
//! not read bytes that are not text in the encoding; what is done with
//! them here is this:
//!
//! - In UTF-8 and in UTF-16 a character starts where nothing is continued,
//!   and has all that continues it: the bytes 0x80 to 0xBF, the second
//!   half of a pair.
//! - In UTF-32 it is four bytes, and bytes that are left are none.
//! - Where the first byte says how many bytes a character is, it is that
//!   many, or one byte when they are not all there.
//!
//! A string whose encoding says no order may start with a mark that says
//! it, which is not part of the string. Everything is then done after the
//! mark, in the order that it says ([`by_mark`]).

use crate::encoding::Encoding;
use crate::plan::build::{
    ahead, byte, bytes, check, choice, end, lit, many, not, num, opt, peek, seq, set, skip, slot,
    times,
};
use crate::plan::{ByteSet, Num, Op};

/// What a slot holds for a string that writes no number: no string that a
/// file can hold writes it without wrapping.
pub(super) const NOT_A_NUMBER: i64 = i64::MIN;

/// The bytes that continue a character of UTF-8.
const INSIDE: ByteSet = ByteSet::span(0x80, 0xbf);

/// What is done to a string: what `each` gives for its encoding or, when
/// that says no order, for the order that the string says itself, once its
/// mark is passed over. Nothing is tried in another order when that does
/// not match.
pub(super) fn by_mark(encoding: Encoding, each: impl Fn(Encoding) -> Op) -> Op {
    let Some(ways) = encoding.marks() else {
        return each(encoding);
    };
    let marks = ways.iter().filter(|(mark, _)| !mark.is_empty());
    let none = || marks.clone().map(|(mark, _)| not(lit(mark)));
    let way = |(mark, order): &(&[u8], Encoding)| match mark.is_empty() {
        true => Op::Seq(none().chain([each(*order)]).collect()),
        false => seq([lit(mark), each(*order)]),
    };
    choice(ways.iter().map(way).collect::<Vec<_>>())
}

/// The zeros that an encoding which says its order puts before the byte of
/// a character of ASCII, and after it: how many.
pub(super) fn zeros(encoding: Encoding) -> [usize; 2] {
    let zero = encoding.encode("0").unwrap_or_default();
    let at = zero.iter().position(|byte| *byte == b'0');
    at.map_or([0, 0], |at| [at, zero.len() - at - 1])
}

/// What keeps in a slot how many characters a string is. It does not move.
pub(super) fn count(encoding: Encoding, kept: usize) -> Op {
    let next = || set(kept, slot(kept) + 1);
    let counted = |encoding| {
        let one = match encoding {
            _ if quarters(encoding) => return set(kept, Num::Left >> 2),
            Encoding::Utf8 => seq([bytes(INSIDE), byte(INSIDE.inverted()), next()]),
            Encoding::Utf16Le | Encoding::Utf16Be => {
                let more = set(kept, slot(kept) + second_half(encoding).is(0));
                seq([check(Num::Left.at_least(2)), more, skip(2)])
            }
            _ => seq([one(encoding), next()]),
        };
        seq([set(kept, 0), many(one)])
    };
    ahead(by_mark(encoding, counted))
}

/// What passes over so many characters of a string whose encoding says its
/// order: no match when it has fewer.
fn passed(encoding: Encoding, count: u32) -> Op {
    let count = i64::from(count);
    match encoding {
        _ if quarters(encoding) => skip(4 * count),
        _ if encoding.is_of_one_byte() => skip(count),
        _ => times(count, one(encoding)),
    }
}

/// What passes over one character, in an encoding where they are not all
/// as wide.
fn one(encoding: Encoding) -> Op {
    match encoding {
        Encoding::Utf8 => seq([byte(INSIDE.inverted()), bytes(INSIDE)]),
        Encoding::Utf16Le | Encoding::Utf16Be => {
            let unit = |second: bool| {
                let half = second_half(encoding).is(i64::from(second));
                seq([check(Num::Left.at_least(2)), check(half), skip(2)])
            };
            seq([unit(false), many(unit(true))])
        }
        _ => {
            // The widest first: in GB18030 the second byte says that there
            // are four, and other bytes that start four start two.
            let starts = |second: Option<u8>, width: usize| {
                let starts = |first: &u8| encoding.width(*first, second) == width;
                let first: Vec<u8> = (0..=u8::MAX).filter(starts).collect();
                (!first.is_empty()).then(|| byte(ByteSet::of(&first)))
            };
            let four = starts(Some(b'0'), 4).map(|first| {
                let digit = ByteSet::span(b'0', b'9');
                seq([first, byte(digit), skip(2)])
            });
            let fewer = [3, 2].into_iter().filter_map(|width| {
                let first = starts(None, width)?;
                Some(seq([first, skip(width as i64 - 1)]))
            });
            choice(
                four.into_iter()
                    .chain(fewer)
                    .chain([skip(1)])
                    .collect::<Vec<_>>(),
            )
        }
    }
}

/// Whether every character is four bytes.
fn quarters(encoding: Encoding) -> bool {
    matches!(encoding, Encoding::Utf32Le | Encoding::Utf32Be)
}

/// 1 when the unit of UTF-16 that follows is the second half of a pair, 0
/// when it is not or when nothing follows.
fn second_half(encoding: Encoding) -> Num {
    let high = u32::from(encoding == Encoding::Utf16Le);
    (peek(high) & 0xfc).is(0xdc)
}

/// What keeps in a slot which of these constants a part of a string is,
/// from one character up to another: the number of the constant, 0 for
/// none of them, -1 when the string has no such part. `fixed` gives each
/// constant as its bytes in an encoding, and its number. It does not move.
pub(super) fn part_is(
    encoding: Encoding,
    kept: usize,
    [from, to]: [u32; 2],
    fixed: impl Fn(Encoding) -> Vec<(Vec<u8>, i64)>,
) -> Op {
    let part = |encoding| {
        // What follows the part does not continue its last character.
        let whole = match encoding {
            Encoding::Utf8 => Some(not(byte(INSIDE))),
            Encoding::Utf16Le | Encoding::Utf16Be => Some(check(second_half(encoding).is(0))),
            _ => None,
        };
        let is = |(written, number): (Vec<u8>, i64)| {
            let mut is = vec![lit(&written)];
            is.extend(whole.clone());
            is.push(set(kept, number));
            Op::Seq(is)
        };
        let mut which: Vec<Op> = fixed(encoding).into_iter().map(is).collect();
        which.push(set(kept, 0));
        let there = seq([
            passed(encoding, from),
            ahead(passed(encoding, to - from)),
            choice(which),
        ]);
        choice([there, set(kept, -1)])
    };
    ahead(by_mark(encoding, part))
}

/// The bytes that are digits in a radix: letters in either case past 9.
fn digits(radix: u8) -> ByteSet {
    let figures = ByteSet::span(b'0', b'0' + radix.min(10) - 1);
    match radix.checked_sub(11) {
        Some(letters) => figures
            .and_span(b'a', b'a' + letters)
            .and_span(b'A', b'A' + letters),
        None => figures,
    }
}

/// What keeps in a slot the number that a string writes in a radix from 2
/// to 36, or [`NOT_A_NUMBER`], as for one that 64 bits do not hold. The
/// sign and the digits are those of ASCII, each as the encoding writes it.
/// It does not move.
pub(super) fn number(encoding: Encoding, kept: usize, radix: &Num) -> Op {
    let held = || slot(kept);
    let read = |encoding: Encoding| {
        let [before, after] = zeros(encoding);
        // One that is worked out says of each digit whether it is one.
        let (most, known) = match radix {
            Num::Const(radix @ 2..=36) => (*radix as u8, true),
            _ => (36, false),
        };
        let digit = digits(most);
        // A letter is worth 25 more than the digit that has its five low
        // bits.
        let worth = || match most > 10 {
            true => (peek(0) & 31) + (peek(0) >> 6) * 25 - 16,
            false => peek(0) - i64::from(b'0'),
        };
        let is_one = (!known).then(|| check(worth().below(radix.clone())));
        // A digit that takes the number past 64 bits is not read: there is
        // no such number in a plan.
        let room = match radix {
            Num::Const(radix @ 2..=36) => num(i64::MAX / radix),
            _ => num(i64::MAX) / radix.clone(),
        };
        let room = check(held().at_most(room));
        let more = set(kept, held() * radix.clone() + worth());
        let within = check(held().at_least(0));
        let zeros = |count: usize| (count > 0).then(|| lit(&vec![0; count]));
        let mut first: Vec<Op> = zeros(before).into_iter().collect();
        let mut one = first.clone();
        first.push(byte(digit));
        one.push(ahead(byte(digit)));
        one.extend(is_one);
        one.extend([room, more, within, skip(1)]);
        one.extend(zeros(after));
        let first = ahead(Op::Seq(first));
        let one = many(Op::Seq(one));
        let number = || seq([set(kept, 0), first.clone(), one.clone(), end()]);
        let sign = |sign: &str| lit(&encoding.encode(sign).unwrap_or_default());
        let below = seq([sign("-"), number(), set(kept, num(0) - held())]);
        let above = seq([opt(sign("+")), number()]);
        choice([below, above, set(kept, NOT_A_NUMBER)])
    };
    ahead(by_mark(encoding, read))
}
