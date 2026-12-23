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
//! ordered here against ASCII alone, in an encoding that writes ASCII as
//! itself. Any other bound is refused.

use crate::expr::Expr;
use crate::model::Valid;
use crate::plan::build::{ahead, byte, choice, end, lit, seq, skip, slot, sub};
use crate::plan::{ByteSet, Num, Op};

use super::bytes::measured;
use super::constants::{Fixed, encoded};
use super::scope::Scope;
use super::{Cut, Lowerer};

/// How many bytes a bound may have: a plan writes each of them once for
/// each byte before it.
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
        let mut held: Vec<Op> = Vec::new();
        held.extend(least.map(|least| ahead(at_least(&least))));
        held.extend(most.map(|most| ahead(at_most(&most))));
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

    /// The bytes of a bound, or nothing for one that is refused.
    fn bound(
        &mut self,
        scope: &Scope,
        (sort, encoding): (&str, Option<&str>),
        bound: &Expr,
    ) -> Option<Vec<u8>> {
        let bytes = match Fixed::of(bound).filter(|fixed| fixed.sort() == sort) {
            Some(Fixed::Bytes(bytes)) => Ok(bytes),
            Some(Fixed::Text(text)) => match encoded(&text, encoding) {
                Ok(bytes) if text.is_ascii() && bytes == text.as_bytes() => Ok(bytes),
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

/// Matches the start of a value that is at least these bytes.
fn at_least(least: &[u8]) -> Op {
    // A greater byte after as many of them as it shares.
    let above = |(at, one): (usize, &u8)| {
        let above = ByteSet::span(one.checked_add(1)?, u8::MAX);
        Some(seq([lit(&least[..at]), byte(above)]))
    };
    let mut ways: Vec<Op> = least.iter().enumerate().filter_map(above).collect();
    // All of them: the value is these bytes, or starts with them.
    ways.push(lit(least));
    choice(ways)
}

/// Matches a value that is at most these bytes.
fn at_most(most: &[u8]) -> Op {
    let mut ways = Vec::new();
    for (at, one) in most.iter().enumerate() {
        // It stops inside them, or has a smaller byte there.
        ways.push(seq([lit(&most[..at]), end()]));
        if let Some(below) = one.checked_sub(1) {
            let below = ByteSet::span(0, below);
            ways.push(seq([lit(&most[..at]), byte(below)]));
        }
    }
    ways.push(seq([lit(most), end()]));
    choice(ways)
}
