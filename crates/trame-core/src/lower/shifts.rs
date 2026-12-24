//! Shifts: by how much, and what a number is once it is shifted by 64 and
//! more.
//!
//! A shift of a plan is by the low six bits of its count, and one of a
//! description is by as much as it says. Shifted to the right by 64 and more,
//! a number is 0, or -1 when it is below zero. Shifted to the left by as
//! much, it has none of its 64 low bits left, which is what a plan keeps of
//! a result that 64 bits do not hold. A count below zero has no value: there
//! is no match, only where Kaitai looks for it.
//!
//! A count that is from 0 to 63 by what it is worked out from, as each one
//! that is written out is, is written as it is: nothing is asked of it.

use crate::expr::{BinOp, Expr};
use crate::plan::build::num;
use crate::plan::{Num, NumOp};

use super::Lowerer;
use super::floats::worked;
use super::once::either;
use super::scope::Scope;
use super::unsigned::{Span, Wide, compared, high_of, light, or, written};

/// By how much a number is shifted: never below zero.
struct Count(Wide);

impl Count {
    /// What a number is as a count: no match for one below zero.
    fn of(scope: &mut Scope, by: Wide) -> Count {
        if by.span.within(Span::SHIFT) {
            return Count(by);
        }
        let by = by.light(scope);
        if !by.span.unsigned() {
            scope.demand(compared(BinOp::Ge, &by, &written(0)), Vec::new());
        }
        Count(by)
    }

    /// Whether it is more than this.
    fn over(&self, most: i128) -> Num {
        match self.0.span.within(Span::new(0, most)) {
            true => num(0),
            false => compared(BinOp::Gt, &self.0, &written(most)),
        }
    }

    /// Itself, or a number whose low bits are all 1 where it is more than
    /// `most`.
    fn held(self, most: i128) -> Num {
        match self.over(most) {
            Num::Const(0) => self.0.low,
            over => worked(NumOp::Or, self.0.low, worked(NumOp::Sub, num(0), over)),
        }
    }
}

/// A number, or 0 where `past` is 1.
fn cleared(value: Num, past: Num) -> Num {
    match past {
        Num::Const(0) => value,
        past => worked(NumOp::And, value, worked(NumOp::Sub, past, num(1))),
    }
}

impl Lowerer<'_> {
    /// The 64 low bits of a number that is held with a sign, or shifted to
    /// the left, once it is shifted.
    pub(super) fn shift(&mut self, scope: &mut Scope, op: BinOp, a: Num, by: &Expr) -> Num {
        let by = self.full(scope, by);
        let by = Count::of(scope, by);
        match op {
            BinOp::Shr => a >> by.held(63),
            _ => {
                let past = by.over(63);
                cleared(a << by.0.low, past)
            }
        }
    }
}

/// A number worked out in full, shifted to the right: all it may then be is
/// `span`.
pub(super) fn shifted_right(scope: &mut Scope, value: Wide, by: Wide, span: Span) -> Wide {
    let by = Count::of(scope, by);
    if value.span.signed() || value.span.unsigned() {
        let low = match value.span.unsigned() {
            true => {
                let past = by.over(63);
                cleared(worked(NumOp::UShr, value.low, by.0.low), past)
            }
            false => worked(NumOp::Shr, value.low, by.held(63)),
        };
        let low = match span.lo >= 0 {
            true => low,
            false => light(scope, low),
        };
        let high = high_of(&low, span);
        return Wide { low, high, span };
    }
    let value = value.light(scope);
    let past = by.over(63);
    let past = light(scope, past);
    let by = by.held(127);
    let by = light(scope, by);
    let rest = worked(NumOp::Xor, by.clone(), num(63));
    let down = worked(NumOp::Shl, value.high.clone(), num(1));
    let down = worked(NumOp::Shl, down, rest);
    let low = worked(NumOp::UShr, value.low, by.clone()) | down;
    let high = worked(NumOp::Shr, value.high.clone(), by);
    match past {
        Num::Const(0) => Wide { low, high, span },
        past => {
            let high = light(scope, high);
            let sign = worked(NumOp::Shr, value.high, num(63));
            Wide {
                low: either(past.clone(), high.clone(), low),
                high: either(past, sign, high),
                span,
            }
        }
    }
}

/// The two halves of a number shifted to the left, which 64 bits hold with a
/// sign or without where the count may be 64 and more. There is no match
/// where 128 bits do not hold the result.
pub(super) fn shifted_left(scope: &mut Scope, value: Wide, by: Wide) -> (Num, Num) {
    let by = Count::of(scope, by);
    let past = by.over(63);
    // A shift by 64 less the count, in two steps: a shift is by less than
    // 64.
    let rest = worked(NumOp::Xor, by.0.low.clone(), num(63));
    let out = worked(NumOp::UShr, value.low.clone(), num(1));
    let out = worked(NumOp::UShr, out, rest);
    let high = worked(NumOp::Shl, value.high.clone(), by.0.low.clone()) | out;
    let low = worked(NumOp::Shl, value.low.clone(), by.0.low.clone());
    if let Num::Const(0) = past {
        return (low, high);
    }
    // Then its low bits are the high ones of the result, and they give the
    // number back as long as none of it is out.
    let (past, low) = (light(scope, past), light(scope, low));
    let back = worked(NumOp::Shr, low.clone(), by.0.low.clone());
    let sign = worked(NumOp::Shr, value.low.clone(), num(63));
    let same = worked(NumOp::Eq, back, value.low.clone()) & worked(NumOp::Eq, sign, value.high);
    let few = or(
        worked(NumOp::Eq, by.over(127), num(0)),
        worked(NumOp::Eq, value.low, num(0)),
    );
    let below = worked(NumOp::Eq, past.clone(), num(0));
    scope.demand(or(below, same & few), Vec::new());
    let high = either(past.clone(), low.clone(), high);
    (cleared(low, past), high)
}
