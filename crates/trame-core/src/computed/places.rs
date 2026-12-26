//! Maps from places: numbers that this module gives, one after the other,
//! or addresses in the description.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

use super::At;

/// A map whose keys are made of a few such numbers.
///
/// It is looked into several times for each name of each expression, and
/// the hash of the standard library takes a large part of the time of a
/// file of many small structures. No text of a file or of a description is ever a
/// key: nobody chooses keys that meet.
pub(super) type Places<K, V> = HashMap<K, V, BuildHasherDefault<Mixed>>;

/// What is known at some places of a file, found by their numbers and mostly
/// without a hash. They are asked for in the order of the file or so: an
/// index takes four bytes for each place up to them, a part of what the field
/// there takes. One that is far after all the others is in a map.
pub(super) struct AtPlaces<T> {
    /// One more than where that of each place is, or zero.
    near: Vec<u32>,
    far: Places<At, u32>,
    all: Vec<T>,
}

/// How many places after the last of the index there may be in it at once,
/// when it is short. When it is longer, it is made twice as long at most.
const NEAR: usize = 1 << 10;

impl<T> AtPlaces<T> {
    pub fn new() -> AtPlaces<T> {
        AtPlaces {
            near: Vec::new(),
            far: Places::default(),
            all: Vec::new(),
        }
    }

    pub fn get(&self, at: At) -> Option<&T> {
        let nth = match self.near.get(at as usize) {
            Some(&nth) if nth != 0 => nth,
            _ if self.far.is_empty() => return None,
            _ => *self.far.get(&at)?,
        };
        self.all.get(nth as usize - 1)
    }

    /// Puts something at a place where there is nothing.
    pub fn insert(&mut self, at: At, one: T) {
        self.all.push(one);
        let nth = self.all.len() as u32;
        let (place, long) = (at as usize, self.near.len());
        if place >= long.max(NEAR) * 2 {
            self.far.insert(at, nth);
            return;
        }
        if place >= long {
            self.near.resize(place + 1, 0);
        }
        self.near[place] = nth;
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Mixed(u64);

impl Mixed {
    fn mix(&mut self, number: u64) {
        // An odd number whose bits are those of the golden ratio.
        let mixed = (self.0.rotate_left(5) ^ number).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        self.0 = mixed ^ (mixed >> 32);
    }
}

impl Hasher for Mixed {
    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.mix(u64::from(*byte));
        }
    }

    fn write_u32(&mut self, number: u32) {
        self.mix(u64::from(number));
    }

    fn write_u64(&mut self, number: u64) {
        self.mix(number);
    }

    fn write_usize(&mut self, number: usize) {
        self.mix(number as u64);
    }

    fn write_isize(&mut self, number: isize) {
        self.mix(number as u64);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use std::collections::hash_map::Entry;

    use trame_testing::drawn::drawn;

    use super::*;

    #[test]
    fn what_is_put_at_a_place_is_found_there_alone() {
        drawn(500, 100, |choices| {
            let (mut is, mut wanted) = (AtPlaces::new(), HashMap::new());
            for nth in 0..choices.below(20) {
                // Near, about where they are no more, or as far as there are.
                let at = match choices.below(4) {
                    0 => 2 * NEAR - 20 + choices.below(40),
                    1 => At::MAX as usize - choices.below(40),
                    _ => choices.below(40),
                } as At;
                if let Entry::Vacant(free) = wanted.entry(at) {
                    is.insert(at, nth);
                    free.insert(nth);
                }
                let [near, far] = [2 * NEAR as At - 20, At::MAX - 40];
                for at in (0..50).chain(near..near + 50).chain(far..=At::MAX) {
                    assert_eq!(is.get(at), wanted.get(&at), "{at} of {wanted:?}");
                }
                assert!(is.near.len() <= 4 * NEAR, "{wanted:?}");
            }
        });
    }
}
