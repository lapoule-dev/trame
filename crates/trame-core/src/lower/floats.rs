//! What `valid` says of a float, with the integers of a plan.
//!
//! A plan has no float: one travels as its bits. Their order is that of
//! the floats all the same once the sign is set apart, because the other
//! bits grow with the size of the number. So a float has a place on a
//! line of integers: its bits without the sign, counted downwards below
//! zero. Two floats compare as their places do, and the two zeros are one
//! place. What is not a number has bits above those of every float: it
//! has no place, is equal to nothing and is in no range, so `valid` never
//! lets it pass.
//!
//! What a float is compared with is a number written out, which is given
//! its place when the plan is written. A float of four bytes is compared
//! as the number it is: a constant that no float of four bytes is stands
//! between two of them, and nothing is equal to it.

use std::cmp::Ordering;

use crate::expr::Expr;
use crate::model::{Number, Valid, What};
use crate::plan::build::{check, num, set, slot};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::scope::Scope;

/// The place of a float of eight bytes.
fn place(value: f64) -> i64 {
    let size = (value.to_bits() & (u64::MAX >> 1)) as i64;
    match value.is_sign_negative() {
        true => -size,
        false => size,
    }
}

/// The place of a float of four bytes among those of four bytes.
fn narrow(value: f32) -> i64 {
    let size = i64::from(value.to_bits() & (u32::MAX >> 1));
    match value.is_sign_negative() {
        true => -size,
        false => size,
    }
}

/// Where a number stands among the floats of a width: the place of the
/// greatest that is not above it, and that of the least that is not below
/// it. They are one place when the number is a float of that width.
fn around(value: f64, wide: bool) -> (i64, i64) {
    if wide {
        return (place(value), place(value));
    }
    let near = value as f32;
    let at = narrow(near);
    match f64::from(near).partial_cmp(&value) {
        Some(Ordering::Less) => (at, at + 1),
        Some(Ordering::Greater) => (at - 1, at),
        _ => (at, at),
    }
}

/// A number that a description writes out, as a float of eight bytes. One
/// below zero is read as one number, with its sign.
fn written(expr: &Expr) -> Result<f64, &'static str> {
    match expr {
        Expr::Float(value) => Ok(*value),
        // Every integer of 53 bits is a float.
        Expr::Int(value) if value.unsigned_abs() <= 1 << 53 => Ok(*value as f64),
        Expr::Int(_) => Err("valid/on a float with an integer of more than 53 bits"),
        _ => Err("valid/on a float with other than a number written out"),
    }
}

/// Whether a float that is read has eight bytes, and not four.
fn wide(what: &What) -> bool {
    match what {
        What::Number(Number::Exact(prim)) => prim.size() == 8,
        What::Number(Number::Default { bytes, .. }) => *bytes == 8,
        _ => false,
    }
}

impl Lowerer<'_> {
    /// Where a number that a float is compared with stands, or nothing
    /// for what is refused.
    fn beside(&mut self, scope: &Scope, expr: &Expr, wide: bool) -> Option<(i64, i64)> {
        let around = written(expr).map(|value| around(value, wide));
        around
            .map_err(|construct| self.refuse(scope, construct))
            .ok()
    }

    /// What a float must be, as checks after it: `bits` is the slot that
    /// keeps its bits, which is left with its place.
    pub(super) fn valid_float(
        &mut self,
        scope: &Scope,
        what: &What,
        valid: &Valid,
        bits: usize,
    ) -> Vec<Op> {
        let wide = wide(what);
        // Where the sign is, the other bits, and the bits of infinity.
        let (sign, rest, most) = match wide {
            true => (63, i64::MAX, f64::INFINITY.to_bits() as i64),
            false => (31, i64::from(i32::MAX), i64::from(f32::INFINITY.to_bits())),
        };
        let size = slot(bits) & rest;
        let below = (slot(bits) >> sign) & 1;
        let mut ops = vec![
            check(size.clone().at_most(most)),
            set(bits, size * (num(1) - below * 2)),
        ];
        let at = || slot(bits);
        let mut beside = |with: &Option<Expr>| {
            let with = with.as_ref();
            with.and_then(|with| self.beside(scope, with, wide))
        };
        if let Some((under, over)) = beside(&valid.eq) {
            ops.push(check(at().is(under) & i64::from(under == over)));
        }
        if let Some((_, over)) = beside(&valid.min) {
            ops.push(check(at().at_least(over)));
        }
        if let Some((under, _)) = beside(&valid.max) {
            ops.push(check(at().at_most(under)));
        }
        if !valid.any_of.is_empty() {
            let mut any: Num = num(0);
            for one in &valid.any_of {
                if let Some((under, over)) = self.beside(scope, one, wide) {
                    any = any | (at().is(under) & i64::from(under == over));
                }
            }
            ops.push(check(any));
        }
        ops
    }
}
