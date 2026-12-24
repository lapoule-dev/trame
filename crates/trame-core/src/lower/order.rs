//! Order: what `valid` says with `min` and `max` of bytes and of a string.
//!
//! Bytes are ordered as Kaitai orders them: by the first byte that
//! differs, each an unsigned number, and bytes that others start with come
//! before them. A plan has no memory for bytes, so the order is looked for
//! in the bytes ahead of the field, as what the field must be is: the
//! value is at least some bytes when it starts with them, or when, after
//! as many of them as it shares, it has a greater byte. It is at most some
//! bytes when it stops inside them, or has a smaller byte there.
//!
//! What is ordered is the value: the bytes of the field up to its
//! terminator, without its padding.
//!
//! A string is ordered by its characters, and how is for each language
//! Kaitai writes a parser in. Every one of them puts an ASCII character
//! before any other and orders ASCII as its bytes are, so a string is
//! ordered here against ASCII alone, and any other bound is refused. In
//! UTF-16 and in UTF-32 a character of ASCII is its byte among zeros
//! ([`zeros`]), and is looked at whole. In any other encoding it is its
//! byte, and other characters start with a byte from 0x80 on.

use crate::encoding::Encoding;
use crate::expr::Expr;
use crate::model::Valid;
use crate::plan::build::{ahead, byte, check, choice, end, lit, not, seq, skip, slot, sub};
use crate::plan::{ByteSet, Num, Op};

use super::bytes::measured;
use super::characters::{by_mark, zeros};
use super::constants::{Fixed, NOT_WRITTEN, writings};
use super::scope::Scope;
use super::{Cut, Lowerer};

/// How many bytes or characters a bound may have: a plan writes each of
/// them once for each one before it.
const LONGEST: usize = 64;

impl Lowerer<'_> {
    /// What is looked for ahead of bytes or a string that must be at least
    /// or at most a constant. `len` is how many bytes the field has, `cut`
    /// what is taken off them to get its value, and `encoding` that of a
    /// string.
    pub(super) fn within(
        &mut self,
        scope: &mut Scope,
        valid: &Valid,
        (sort, encoding): (&str, Option<&str>),
        len: &Num,
        cut: &Cut,
    ) -> Vec<Op> {
        let least = valid.min.as_ref();
        let most = valid.max.as_ref();
        let least = least.and_then(|least| self.bound(scope, (sort, encoding), least));
        let most = most.and_then(|most| self.bound(scope, (sort, encoding), most));
        // Bytes are looked at as the characters of an encoding of one byte.
        let encoding = encoding.and_then(Encoding::named);
        let encoding = encoding.unwrap_or(Encoding::Latin1);
        let mut held: Vec<Op> = Vec::new();
        held.extend(least.map(|least| {
            let least = |encoding| at_least(&least, zeros(encoding));
            ahead(by_mark(encoding, least))
        }));
        held.extend(most.map(|most| {
            let most = |encoding| at_most(&most, zeros(encoding));
            ahead(by_mark(encoding, most))
        }));
        if held.is_empty() {
            return Vec::new();
        }
        held.push(skip(Num::Left));
        if *cut == Cut::default() {
            return vec![ahead(sub(len.clone(), seq(held)))];
        }
        // The value is found first: it ends before the end of the field.
        let end = scope.borrow();
        let found = ahead(sub(len.clone(), measured(cut, end)));
        vec![found, ahead(sub(slot(end) - Num::Pos, seq(held)))]
    }

    /// The bytes of a bound, those of a string in ASCII, or nothing for one
    /// that is refused.
    fn bound(
        &mut self,
        scope: &Scope,
        (sort, encoding): (&str, Option<&str>),
        bound: &Expr,
    ) -> Option<Vec<u8>> {
        let bytes = match Fixed::of(bound).filter(|fixed| fixed.sort() == sort) {
            Some(Fixed::Bytes(bytes)) => Ok(bytes),
            Some(Fixed::Text(text)) => match writings(&text, encoding) {
                Ok(written) if written.is_empty() => Err(NOT_WRITTEN.to_string()),
                Ok(_) if text.is_ascii() => Ok(text.into_bytes()),
                Ok(_) => Err("valid/min or max on a string that is not ASCII".to_string()),
                Err(construct) => Err(construct),
            },
            None => Err(format!("valid/on {sort} with other than a constant")),
        };
        let bytes = bytes.and_then(|bytes| match bytes.len() > LONGEST {
            true => Err(format!("valid/min or max of more than {LONGEST} bytes")),
            false => Ok(bytes),
        });
        bytes
            .map_err(|construct| self.refuse(scope, construct))
            .ok()
    }
}

/// The bytes of a bound, each with so many zeros before it and after it.
fn among(bound: &[u8], [before, after]: [usize; 2]) -> Vec<u8> {
    let unit = |byte: &u8| [vec![0; before], vec![*byte], vec![0; after]].concat();
    bound.iter().flat_map(unit).collect()
}

/// Matches a byte of these, with zeros around it.
fn one_of(bytes: ByteSet, [before, after]: [usize; 2]) -> Op {
    match [before, after] {
        [0, 0] => byte(bytes),
        _ => seq([lit(&vec![0; before]), byte(bytes), lit(&vec![0; after])]),
    }
}

/// Matches the start of a value that is at least these bytes, each among
/// zeros.
fn at_least(least: &[u8], zeros: [usize; 2]) -> Op {
    // A greater one after as many of them as it shares: where there are
    // zeros, one that is there and is not up to it.
    let above = |(at, one): (usize, &u8)| {
        let above = match zeros {
            [0, 0] => byte(ByteSet::span(one.checked_add(1)?, u8::MAX)),
            _ => {
                let up_to = one_of(ByteSet::span(0, *one), zeros);
                seq([check(Num::Left.is_not(0)), not(up_to)])
            }
        };
        Some(seq([lit(&among(&least[..at], zeros)), above]))
    };
    let mut ways: Vec<Op> = least.iter().enumerate().filter_map(above).collect();
    // All of them: the value is these, or starts with them.
    ways.push(lit(&among(least, zeros)));
    choice(ways)
}

/// Matches a value that is at most these bytes, each among zeros.
fn at_most(most: &[u8], zeros: [usize; 2]) -> Op {
    let mut ways = Vec::new();
    for (at, one) in most.iter().enumerate() {
        let shared = || lit(&among(&most[..at], zeros));
        // It stops inside them, or has a smaller one there.
        ways.push(seq([shared(), end()]));
        if let Some(below) = one.checked_sub(1) {
            let below = one_of(ByteSet::span(0, below), zeros);
            ways.push(seq([shared(), below]));
        }
    }
    ways.push(seq([lit(&among(most, zeros)), end()]));
    choice(ways)
}
