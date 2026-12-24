//! Divisions that may be by zero: a number of a plan never fails by itself,
//! so a check goes before the operation that works one out.
//!
//! A value that a structure gives back, or is handed from above, is worked
//! out whether it is used or not, where Kaitai works it out only if it is
//! used. A check there would fail a file for a value that nothing asks
//! for. So such a value divides by a divisor that is never zero
//! ([`sound`]), and a second number says whether it is there: where the
//! divisor was zero it is not, and whoever uses the value fails then, as
//! for an element that is not in its array.

use crate::plan::build::check;
use crate::plan::{Num, NumOp, Op};

use super::fields::nothing;
use super::scope::Scope;

/// Whether a divisor may be zero: all but a constant other than zero, 1
/// shifted left, which keeps its bit however far it goes, and a divisor
/// made [`sound`].
fn may_be_zero(divisor: &Num) -> bool {
    match divisor {
        Num::Const(by) => *by == 0,
        Num::Bin(NumOp::Shl, one, _) => **one != Num::Const(1),
        Num::Bin(NumOp::Or, by, zero) => **zero != Num::clone(by).is(0),
        _ => true,
    }
}

/// The divisor of a value that is worked out whether it is used or not:
/// itself, or 1 where it is zero, and the value is then said not to be
/// there. Any other divisor is left as it is: a check goes before the
/// operation that divides by it ([`guard`]).
pub(super) fn sound(scope: &mut Scope, by: Num) -> Num {
    if scope.doubt.is_none() || !may_be_zero(&by) {
        return by;
    }
    scope.demand(by.clone().is_not(0), Vec::new());
    by.clone() | by.is(0)
}

/// Whether the second number of an operation is what the first is divided
/// by, with a sign or without.
fn divides_by(op: NumOp) -> bool {
    matches!(op, NumOp::Div | NumOp::Rem | NumOp::UDiv | NumOp::URem)
}

/// Adds the divisors of a number that may be zero, each once.
fn divisors(value: &Num, found: &mut Vec<Num>) {
    let Num::Bin(op, a, b) = value else {
        return;
    };
    divisors(a, found);
    divisors(b, found);
    if divides_by(*op) && may_be_zero(b) && !found.contains(b) {
        found.push(Num::clone(b));
    }
}

/// Whether working a number out may divide by zero.
pub(super) fn divides(value: &Num) -> bool {
    let mut found = Vec::new();
    divisors(value, &mut found);
    !found.is_empty()
}

/// A number that Kaitai works out only when `holds`, which is 0 or 1, is 1.
/// A plan works it out all the same and then drops it: where `holds` is 0,
/// each divisor that may be zero is made odd, so that nothing fails there.
pub(super) fn under(value: Num, holds: &Num) -> Num {
    let Num::Bin(op, a, b) = value else {
        return value;
    };
    let (a, mut b) = (under(*a, holds), under(*b, holds));
    if divides_by(op) && may_be_zero(&b) {
        b = b | holds.clone().is(0);
    }
    Num::Bin(op, Box::new(a), Box::new(b))
}

/// Puts before each operation a check that none of the numbers it works out
/// divides by zero: a number of a plan never fails by itself.
pub(super) fn guard(op: &mut Op) {
    let mut found = Vec::new();
    match op {
        Op::Seq(items) | Op::Choice(items) => items.iter_mut().for_each(guard),
        Op::Tried { ways, past } => ways.iter_mut().chain(&mut past[..]).for_each(guard),
        Op::Many { body, .. }
        | Op::Ahead(body)
        | Op::Not(body)
        | Op::Also(body)
        | Op::Field { body, .. } => guard(body),
        // What a rule says it reads are numbers it was handed.
        Op::Open { numbers, body, .. } => {
            numbers.iter().for_each(|value| divisors(value, &mut found));
            guard(body);
        }
        Op::Times { count: value, body } | Op::Sub { len: value, body } => {
            divisors(value, &mut found);
            guard(body);
        }
        Op::At { pos, end, body } => {
            divisors(pos, &mut found);
            divisors(end, &mut found);
            guard(body);
        }
        Op::Decode { decoder, body } => {
            decoder.nums().for_each(|value| divisors(value, &mut found));
            guard(body);
        }
        Op::Switch { on, cases, default } => {
            divisors(on, &mut found);
            cases.iter_mut().for_each(|case| guard(&mut case.body));
            default.iter_mut().for_each(|body| guard(body));
        }
        Op::Call { args: numbers, .. } | Op::Again { numbers, .. } => {
            numbers.iter().for_each(|value| divisors(value, &mut found));
        }
        Op::Skip(value) | Op::Check(value) | Op::Let { value, .. } => divisors(value, &mut found),
        Op::Make { make, .. } => make.nums().for_each(|value| divisors(value, &mut found)),
        Op::Lit(_) | Op::Byte(_) | Op::Run { .. } | Op::Prim { .. } | Op::End => {}
    }
    if !found.is_empty() {
        let checks = found.into_iter().map(|divisor| check(divisor.is_not(0)));
        let guarded = std::mem::replace(op, nothing());
        *op = Op::Seq(checks.chain([guarded]).collect());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::Change;
    use crate::plan::build::{at, decimal, held, make, num, skip, slot};

    /// Both numbers of a place are guarded before it is gone to, and what is
    /// read there is guarded there.
    #[test]
    fn a_division_is_guarded_where_a_plan_reads_somewhere_else() {
        let mut op = at(slot(0) / slot(1), slot(2) % slot(3), skip(num(8) / slot(4)));
        guard(&mut op);
        let inside = Op::Seq(vec![check(slot(4).is_not(0)), skip(num(8) / slot(4))]);
        let expected = Op::Seq(vec![
            check(slot(1).is_not(0)),
            check(slot(3).is_not(0)),
            at(slot(0) / slot(1), slot(2) % slot(3), inside),
        ]);
        assert_eq!(op, expected);
    }

    /// So is every number that bytes are made with.
    #[test]
    fn a_division_is_guarded_where_a_plan_makes_bytes() {
        let part = Change::Between {
            from: num(0),
            to: slot(4) / slot(5),
        };
        let pieces = [held(slot(0), slot(1) / slot(2)), decimal(slot(0) % slot(3))];
        let made = make(pieces, [part], 0, 1);
        let mut op = made.clone();
        guard(&mut op);
        let nonzero = |kept| check(slot(kept).is_not(0));
        let checks = [2, 3, 5].map(nonzero).into_iter();
        assert_eq!(op, Op::Seq(checks.chain([made]).collect()));
    }

    /// A divisor that is 1 where it would be zero has nothing to check, and
    /// only that one: a number that is another's where it is zero may
    /// still be zero.
    #[test]
    fn a_divisor_that_is_one_where_it_is_zero_is_not_guarded() {
        let made = |by: Num| by.clone() | by.is(0);
        let sound = slot(0) / made(slot(1)) + slot(2) % made(slot(3) + slot(4));
        assert!(!divides(&sound));
        let mut op = skip(sound.clone());
        guard(&mut op);
        assert_eq!(op, skip(sound.clone()));
        assert_eq!(under(sound.clone(), &slot(9)), sound);
        let other = slot(0) / (slot(1) | slot(2).is(0));
        assert!(divides(&other));
        let mut op = skip(other.clone());
        guard(&mut op);
        let divisor = slot(1) | slot(2).is(0);
        assert_eq!(op, Op::Seq(vec![check(divisor.is_not(0)), skip(other)]));
    }

    /// Under a condition only a divisor that may be zero is changed: a sum,
    /// or a division by a constant, is the number it was.
    #[test]
    fn only_a_divisor_that_may_be_zero_is_made_odd_under_a_condition() {
        let holds = slot(9);
        let odd = |divisor: Num| divisor | holds.clone().is(0);
        let same = [
            slot(0) + slot(1),
            slot(0) * slot(1),
            slot(0) / num(4),
            slot(0) % num(4),
            slot(0) / (num(1) << slot(1)),
            slot(0),
        ];
        for value in same {
            assert_eq!(under(value.clone(), &holds), value);
        }
        assert_eq!(under(slot(0) / slot(1), &holds), slot(0) / odd(slot(1)));
        assert_eq!(under(slot(0) % slot(1), &holds), slot(0) % odd(slot(1)));
        assert_eq!(under(num(8) / num(0), &holds), num(8) / odd(num(0)));
        // At any depth, on either side, and in a divisor too.
        assert_eq!(
            under(slot(0) / slot(1) + (slot(2) + slot(3)) % slot(4), &holds),
            slot(0) / odd(slot(1)) + (slot(2) + slot(3)) % odd(slot(4))
        );
        assert_eq!(
            under(slot(0) / (slot(1) / slot(2)), &holds),
            slot(0) / odd(slot(1) / odd(slot(2)))
        );
    }
}
