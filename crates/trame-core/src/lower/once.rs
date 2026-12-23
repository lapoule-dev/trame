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

use crate::plan::Num;
use crate::plan::build::num;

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
