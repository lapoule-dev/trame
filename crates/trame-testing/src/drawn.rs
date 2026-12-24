//! Properties, held for inputs drawn at random.
//!
//! A test says what holds of every input, and [`drawn`] looks for one that
//! it does not hold of: what is drawn is made by choosing one thing after
//! the other, and the choices are then made fewer and smaller for as long as
//! the property fails, so that what is printed is the least that breaks it.
//!
//! ```
//! use trame_testing::drawn::drawn;
//!
//! drawn(100, 8, |choices| {
//!     let bytes = choices.bytes(4);
//!     let twice = [&bytes[..], &bytes[..]].concat();
//!     assert_eq!(twice.len(), 2 * bytes.len(), "{bytes:?}");
//! });
//! ```
//!
//! The message of the property says what was drawn: a list of choices would
//! say nothing. What is drawn is the same every time. `TRAME_SEED=7` draws others, and
//! `TRAME_CASES=20` twenty times as many.

use std::env;
use std::fmt::Debug;

use proptest::collection::vec;
use proptest::prelude::any;
use proptest::strategy::Strategy;
use proptest::test_runner::{Config, RngSeed, TestError, TestRunner};

/// What a property is made of: numbers, taken one after the other. Once
/// they are all taken the others are 0, so that a choice between several
/// has the simplest first.
pub struct Choices {
    list: Vec<u32>,
    at: usize,
}

impl Choices {
    /// These, for what is to be the same whatever is asked of [`drawn`].
    pub fn of(list: Vec<u32>) -> Choices {
        Choices { list, at: 0 }
    }

    /// A number below this one, which is not 0.
    pub fn below(&mut self, bound: usize) -> usize {
        let one = self.list.get(self.at).copied().unwrap_or(0);
        self.at += 1;
        // The smaller the choice, the smaller the number: less is simpler.
        ((u64::from(one) * bound as u64) >> 32) as usize
    }

    /// Whether what happens so seldom does: not once all is taken.
    pub fn one_in(&mut self, times: usize) -> bool {
        self.below(times) == times - 1
    }

    /// One of several, the simplest first.
    pub fn pick<T: Copy>(&mut self, among: &[T]) -> T {
        among[self.below(among.len())]
    }

    /// At most so many bytes. One in four is of those that end a range.
    pub fn bytes(&mut self, most: usize) -> Vec<u8> {
        let len = self.below(most + 1);
        (0..len).map(|_| self.byte()).collect()
    }

    /// A byte.
    pub fn byte(&mut self) -> u8 {
        match self.one_in(4) {
            true => self.pick(&[0, 0xff, 0x7f, 0x80, 1]),
            false => self.below(256) as u8,
        }
    }

    /// Whether choices are left: what repeats itself stops when none is.
    pub fn left(&self) -> bool {
        self.at < self.list.len()
    }
}

/// Holds a property of what so many choices make at most, for so many cases.
#[track_caller]
pub fn drawn(cases: u32, choices: usize, property: impl Fn(&mut Choices)) {
    held(cases, vec(any::<u32>(), 0..=choices), |list| {
        property(&mut Choices::of(list));
    });
}

/// Holds a property of what a strategy of `proptest` draws. When it fails,
/// what is printed is what the property says of the least it fails for.
#[track_caller]
pub fn held<S: Strategy>(cases: u32, of: S, property: impl Fn(S::Value))
where
    S::Value: Debug,
{
    let set = |name: &str| env::var(name).ok().map(|value| value.parse().unwrap());
    let seed = set("TRAME_SEED").unwrap_or(1);
    let config = Config {
        cases: cases * set("TRAME_CASES").unwrap_or(1) as u32,
        rng_seed: RngSeed::Fixed(seed),
        failure_persistence: None,
        max_shrink_iters: 4096,
        max_shrink_time: 20_000,
        ..Config::default()
    };
    let ran = TestRunner::new(config).run(&of, |value| {
        property(value);
        Ok(())
    });
    match ran {
        Ok(()) => {}
        // What was drawn is said by the property: the choices say nothing.
        Err(TestError::Fail(why, _)) => panic!("{why}\nTRAME_SEED={seed}"),
        Err(TestError::Abort(why)) => panic!("seed {seed}: {why}"),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::panic::{AssertUnwindSafe, catch_unwind};

    use super::*;
    use crate::tag;

    fn failure(run: impl FnOnce()) -> String {
        let why = catch_unwind(AssertUnwindSafe(run)).expect_err("it holds");
        why.downcast_ref::<String>().unwrap().clone()
    }

    #[tag(drawn)]
    #[test]
    fn what_breaks_a_property_is_made_as_small_as_it_can_be() {
        let why = failure(|| {
            drawn(200, 20, |choices| {
                let bytes = choices.bytes(10);
                assert!(bytes.iter().all(|byte| *byte < 9), "has {bytes:?}");
            });
        });
        assert_eq!(why, "has [9]\nTRAME_SEED=1");
    }

    #[tag(drawn)]
    #[test]
    fn as_many_cases_are_drawn_as_asked_and_the_same_each_time() {
        let draw = || {
            let all = RefCell::new(Vec::new());
            drawn(50, 9, |choices| all.borrow_mut().push(choices.bytes(8)));
            all.into_inner()
        };
        let all = draw();
        assert_eq!(all.len(), 50);
        assert_eq!(draw(), all);
        assert!(all.iter().any(|bytes| bytes.len() > 4), "{all:?}");
    }

    #[tag(drawn)]
    #[test]
    fn what_is_chosen_once_all_is_taken_is_the_simplest() {
        let ran = Cell::new(false);
        drawn(1, 0, |choices| {
            assert!(!choices.left());
            assert_eq!(choices.below(7), 0);
            assert_eq!(choices.pick(&[3, 4]), 3);
            assert!(!choices.one_in(2) && choices.bytes(9).is_empty());
            ran.set(true);
        });
        assert!(ran.get());
    }

    #[tag(drawn)]
    #[test]
    fn a_number_chosen_is_below_its_bound_and_can_be_any() {
        let seen = RefCell::new([0; 5]);
        drawn(300, 1, |choices| {
            if choices.left() {
                seen.borrow_mut()[choices.below(5)] += 1;
            }
        });
        assert!(seen.borrow().iter().all(|times| *times > 10), "{seen:?}");
    }
}
