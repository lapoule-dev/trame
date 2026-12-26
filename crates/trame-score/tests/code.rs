//! The two facts that the coders hold: what a sequence costs does not
//! depend on its order, and the probabilities of all that may come add up
//! to one.

use trame_score::code::{Bytes, Whole};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::tag;

/// The same things in another order, which the choices draw.
fn shuffled<T: Copy>(choices: &mut Choices, list: &[T]) -> Vec<T> {
    let mut left = list.to_vec();
    let mut other = Vec::new();
    while !left.is_empty() {
        other.push(left.swap_remove(choices.below(left.len())));
    }
    other
}

#[track_caller]
fn close(one: f64, other: f64, what: &str) {
    assert!(
        (one - other).abs() <= 1e-9 * one.abs().max(1.0),
        "{what}: {one} and {other}"
    );
}

#[tag(drawn)]
#[test]
fn what_bytes_cost_does_not_depend_on_their_order() {
    drawn(300, 80, |choices| {
        let bytes = choices.bytes(40);
        let other = shuffled(choices, &bytes);
        let (one, two) = (Bytes::new().take_all(&bytes), Bytes::new().take_all(&other));
        close(one, two, &format!("{bytes:?} as {other:?}"));
    });
}

/// Values of so many bits, few enough that some come twice.
fn values(choices: &mut Choices, width: u32) -> Vec<u64> {
    let count = choices.below(30);
    let among = 1usize << width.min(3);
    (0..count).map(|_| choices.below(among) as u64).collect()
}

#[tag(drawn)]
#[test]
fn what_values_cost_does_not_depend_on_their_order() {
    drawn(300, 80, |choices| {
        let width = choices.pick(&[1, 4, 8, 16, 64]);
        let values = values(choices, width);
        let other = shuffled(choices, &values);
        let cost = |values: &[u64]| {
            let mut coder = Whole::new(width);
            values.iter().map(|value| coder.take(*value)).sum::<f64>()
        };
        close(
            cost(&values),
            cost(&other),
            &format!("{values:?} as {other:?}"),
        );
    });
}

#[tag(drawn)]
#[test]
fn the_bytes_that_may_come_add_up_to_one() {
    drawn(200, 60, |choices| {
        let mut coder = Bytes::new();
        coder.take_all(&choices.bytes(60));
        let all: f64 = (0..=255).map(|byte| (-coder.cost(byte)).exp2()).sum();
        close(all, 1.0, "the sum");
    });
}

#[tag(drawn)]
#[test]
fn the_values_that_may_come_add_up_to_one() {
    drawn(200, 60, |choices| {
        let width = choices.pick(&[1, 2, 3, 8, 10]);
        let mut coder = Whole::new(width);
        for value in values(choices, width) {
            coder.take(value);
        }
        let all: f64 = (0..1u64 << width)
            .map(|value| (-coder.cost(value)).exp2())
            .sum();
        close(all, 1.0, "the sum");
    });
}
