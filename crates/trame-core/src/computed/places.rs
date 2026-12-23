//! Maps from places: numbers that this module gives, one after the other,
//! or addresses in the description.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// A map whose keys are made of a few such numbers.
///
/// It is looked into several times for each name of each expression, and
/// the hash of the standard library takes a large part of the time of a
/// file of many small structures. No text of a file or of a description is ever a
/// key: nobody chooses keys that meet.
pub(super) type Places<K, V> = HashMap<K, V, BuildHasherDefault<Mixed>>;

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
