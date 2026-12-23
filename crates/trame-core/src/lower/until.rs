//! The rounds of a repetition that goes on until a condition holds.
//!
//! A slot says how the rounds stand: one more than where the round began,
//! below zero while the rounds go on, and above zero once the element
//! that makes the condition hold was read. A round that starts with it
//! above zero fails, and that ends the rounds.
//!
//! In a plan, a round that matches without moving ends its repetition
//! too, and what it found is not kept: its fields are not in the data.
//! That round may be the one whose element makes the condition hold, the
//! last element of the array. Strings that end before a byte that is not
//! taken are the case: the second is empty, and so would every one after
//! it be.
//!
//! So where the last round took no byte, its element is read once more
//! after the rounds, for the data to have it. What that round kept stays
//! as it left it: how many elements there are, what the last one was. The
//! element is read as that round read it, with the number of the round
//! put back for the time it takes. If it takes a byte this time, the
//! bytes are refused: it is not the element that the round read.
//!
//! A round that takes no byte and whose condition does not hold ends the
//! rounds all the same, and the bytes are refused, where Kaitai reads the
//! same element again: for ever when nothing but the place says what the
//! element is, or until `_index` makes the condition hold.

use std::ops::Range;

use crate::plan::build::{case, check, field, many, num, set, slot, switch_or};
use crate::plan::{Num, Op};

use super::fields::nothing;

/// Reads the elements of the field `id` until one makes `ended` hold.
/// `one` reads an element and works out what `ended` needs, `read` being
/// the operations that read the element: those before them keep what the
/// element before it was, which reading it once more must not change.
/// `counter` counts the elements read, and `state` is a slot for how the
/// rounds stand.
pub(super) fn rounds_until(
    state: usize,
    id: u32,
    (one, read): (Vec<Op>, Range<usize>),
    ended: Num,
    counter: Option<usize>,
) -> Vec<Op> {
    // Where the last round began, once it is the last.
    let began = || slot(state) - 1;
    let moved = |by: i64| counter.map(|counter| set(counter, slot(counter) + by));
    let mut again: Vec<Op> = moved(-1).into_iter().collect();
    again.extend(one[read].iter().cloned());
    again.extend(moved(1));
    again.push(check(Num::Pos.is(began())));
    let last = switch_or(Num::Pos.is(began()), [case(0, nothing())], Op::Seq(again));

    let mut round = vec![
        check(slot(state).at_most(0)),
        set(state, num(-1) - Num::Pos),
    ];
    round.extend(one);
    round.push(set(state, slot(state) * (num(1) - ended.is_not(0) * 2)));
    round.extend(moved(1));
    // Without the element that ends them, the rounds are no match: said
    // after the field, of which the last element is one.
    let rounds = field(id, Op::Seq(vec![many(Op::Seq(round)), last]));
    vec![set(state, 0), rounds, check(slot(state).above(0))]
}
