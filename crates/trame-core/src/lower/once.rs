//! What a description says once, written once.
//!
//! A number of a plan is written out where it is used: nothing in a plan
//! names a number from two places. A value that is used twice is so
//! written twice, and one that is used twice by a value that is itself
//! used twice, four times: a few lines of a description are then a plan
//! that takes a power of their number to write.
//!
//! A conditional is one of two numbers, chosen without a branch by a
//! condition that is 0 or 1. Written `other + (then - other) * cond`, it
//! says its else side twice, and conditions that follow one another, each
//! the else side of the one before, double at each. It is the same number
//! as `other * (1 - cond) + then * cond`, which says the condition twice
//! instead: [`either`] writes twice the lighter of the two.
//!
//! A computed instance is written out at each place that names it. One
//! that is made of [`HEAVY`] numbers or more is worked out once instead,
//! before the field that first names it, and kept in a slot of the rule:
//! the places that name it then read the slot, in that field and in those
//! after it. Kaitai too works an instance out once, when it is first
//! asked for. That is done only where it changes nothing of what the
//! plan reads ([`kept_once`]): any other value is written out as before,
//! within the bound of `work`.

use crate::plan::Num;
use crate::plan::build::num;

use super::divisions::divides;
use super::scope::{It, Scope};

/// `then` where `cond` is 1 and `other` where it is 0, without a branch.
///
/// The two ways to write it are one number whatever the three are, a
/// condition that is neither 0 nor 1 included: a plan adds and multiplies
/// modulo 2^64, where `other + (then - other) * cond` is
/// `other * (1 - cond) + then * cond`. The first is taken unless the
/// condition is the lighter: where the two weigh the same, and wherever
/// the else side is a number or a field, a conditional is written as it
/// always was.
pub(super) fn either(cond: Num, then: Num, other: Num) -> Num {
    match lighter(&cond, &other) {
        true => other * (num(1) - cond.clone()) + then * cond,
        false => other.clone() + (then - other) * cond,
    }
}

/// Whether a number is made of fewer numbers than another. It looks at no
/// more of either than the lighter one holds, so asking costs less than
/// what the answer saves.
fn lighter(one: &Num, other: &Num) -> bool {
    let (mut of_one, mut of_other) = (vec![one], vec![other]);
    loop {
        let (a, b) = match (of_one.pop(), of_other.pop()) {
            (Some(a), Some(b)) => (a, b),
            // The first has run out, and not the other.
            (None, Some(_)) => return true,
            (_, None) => return false,
        };
        if let Num::Bin(_, left, right) = a {
            of_one.extend([&**left, &**right]);
        }
        if let Num::Bin(_, left, right) = b {
            of_other.extend([&**left, &**right]);
        }
    }
}

/// How many numbers the value of a computed instance is made of before it
/// is kept in a slot.
///
/// A slot is one of the few a rule has, so a value is written out as long
/// as that costs little: one that names another twice is kept at each
/// eighth value of such a chain, and one that names it five times at each
/// fourth. What is written between two that are kept is then less than
/// this many numbers times what one value names.
pub(super) const HEAVY: usize = 256;

/// Whether the value of a computed instance, written since `mark`, is
/// kept in a slot before the field being written and read from there.
///
/// It is when that is the same number, and the same plan but for the
/// slot. What is put before the field must run before this place: it
/// does where the type is read, and in an instance read at a position,
/// not where a rule ends. The value must be the one it would be here:
/// it reads only slots that are filled before the field and stay as
/// they are, not the position, not the field being read, not what a
/// repetition counts, and nothing has to run first for it. And working
/// it out must not fail where it is not used: it divides by nothing that
/// may be zero.
pub(super) fn kept_once(scope: &Scope, value: &Num, mark: (usize, usize)) -> bool {
    let placed = scope.ahead || scope.needed.is_some();
    let own = scope.own || scope.index.is_some() || !matches!(scope.it, It::Nothing);
    let elsewhere = scope.home.is_some() || scope.again.is_some() || scope.key.0 != scope.ty;
    let unsure = scope.doubt.is_some() || !scope.among.is_empty();
    let plain = placed && !own && !elsewhere && !unsure && scope.before.len() == mark.0;
    plain && heavy_and_settled(scope, value) && !divides(value)
}

/// Whether a number is made of [`HEAVY`] numbers or more, none of which
/// is the position or a slot that the field being written fills.
fn heavy_and_settled(scope: &Scope, value: &Num) -> bool {
    let (mut size, mut left) = (0, vec![value]);
    while let Some(part) = left.pop() {
        size += 1;
        match part {
            Num::Pos | Num::Left | Num::Peek(_) | Num::Found => return false,
            Num::Slot(slot) if scope.busy.contains(slot) || scope.lasting.contains(slot) => {
                return false;
            }
            Num::Const(_) | Num::Slot(_) => {}
            Num::Bin(_, a, b) => left.extend([&**a, &**b]),
        }
    }
    size >= HEAVY
}
