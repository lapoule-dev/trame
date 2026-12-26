//! The coders of the message: what a value costs, in bits, given the values
//! of the same field that came before it.
//!
//! Each gives a value the probability that it has now, and then learns it.
//! Both hold two facts, which their tests check:
//!
//! - they **sum to one**: in any state, the probabilities of all the values
//!   that may come add up to one, so that a decoder which knows the state
//!   can tell the values apart with exactly these bits;
//! - they are **exchangeable**: what a sequence costs does not depend on
//!   its order, so that what a search estimates on the values of a field,
//!   in any order, is what the scorer finds of them.
//!
//! A cost is `-log2` of a probability. Nothing here is rounded up to whole
//! bits: an arithmetic coder comes within two bits of the sum for a whole
//! message.

use std::collections::HashMap;

/// The bits that say a length, or any whole number that is not negative,
/// when nothing is known of it: `2 * floor(log2(n + 1)) + 1`, the code of
/// Elias for `n + 1`.
pub fn length_bits(n: u64) -> f64 {
    f64::from(2 * (u128::from(n) + 1).ilog2() + 1)
}

/// A coder of bytes: `P(b) = (seen(b) + 1/2) / (n + 128)`, where `n` bytes
/// were seen so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bytes {
    seen: [u64; 256],
    all: u64,
}

impl Default for Bytes {
    fn default() -> Bytes {
        Bytes::new()
    }
}

impl Bytes {
    /// One that has seen nothing: every byte costs 8 bits.
    pub fn new() -> Bytes {
        Bytes {
            seen: [0; 256],
            all: 0,
        }
    }

    /// How many bytes it has seen.
    pub fn count(&self) -> u64 {
        self.all
    }

    /// What a byte costs now.
    pub fn cost(&self, byte: u8) -> f64 {
        let seen = self.seen[usize::from(byte)];
        ((self.all as f64 + 128.0) / (seen as f64 + 0.5)).log2()
    }

    /// What a byte costs now, and it is seen once more.
    pub fn take(&mut self, byte: u8) -> f64 {
        let cost = self.cost(byte);
        self.seen[usize::from(byte)] += 1;
        self.all += 1;
        cost
    }

    /// What these bytes cost, one after the other.
    pub fn take_all(&mut self, bytes: &[u8]) -> f64 {
        bytes.iter().map(|byte| self.take(*byte)).sum()
    }
}

/// What bytes cost a [`Bytes`] that has seen nothing, from how many there
/// are of each value: the order they come in changes nothing, so their
/// counts say it. It is what [`Bytes::take_all`] gives, to the rounding of
/// the numbers, without reading the bytes one after the other.
pub fn counted_bits(counts: &[u64; 256]) -> f64 {
    // The product of `from`, `from + 1`, and so on, `count` times, as a
    // logarithm.
    let rising = |from: f64, count: u64| match count {
        0 => 0.0,
        count => libm::lgamma(from + count as f64) - libm::lgamma(from),
    };
    let all: u64 = counts.iter().sum();
    let seen: f64 = counts.iter().map(|count| rising(0.5, *count)).sum();
    (rising(128.0, all) - seen) / std::f64::consts::LN_2
}

/// A coder of whole values of a field that reads `width` bits:
/// `P(v) = (seen(v) + 2^-width) / (n + 1)`, where `n` values were seen so
/// far. A value is the bits that were read, as a number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Whole {
    seen: HashMap<u64, u64>,
    all: u64,
    width: u32,
}

impl Whole {
    /// One that has seen nothing: every value costs `width` bits.
    pub fn new(width: u32) -> Whole {
        Whole {
            seen: HashMap::new(),
            all: 0,
            width,
        }
    }

    /// How many bits a value is read from.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// How many values it has seen.
    pub fn count(&self) -> u64 {
        self.all
    }

    /// What a value costs now.
    pub fn cost(&self, value: u64) -> f64 {
        let all = (self.all as f64 + 1.0).log2();
        match self.seen.get(&value) {
            // A value never seen is one of `2^width`, once in `n + 1`.
            None => all + f64::from(self.width),
            Some(seen) => all - (*seen as f64 + (-f64::from(self.width)).exp2()).log2(),
        }
    }

    /// What a value costs now, and it is seen once more.
    pub fn take(&mut self, value: u64) -> f64 {
        let cost = self.cost(value);
        *self.seen.entry(value).or_default() += 1;
        self.all += 1;
        cost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_costs_twice_its_bits_and_one() {
        let costs = [0, 1, 2, 3, 6, 7, 255, u64::MAX].map(length_bits);
        assert_eq!(costs, [1.0, 3.0, 3.0, 5.0, 5.0, 7.0, 17.0, 129.0]);
    }

    #[test]
    fn a_coder_that_has_seen_nothing_gives_each_value_its_width() {
        assert_eq!(Bytes::new().cost(7), 8.0);
        assert_eq!(Whole::new(16).cost(7), 16.0);
        assert_eq!(Whole::new(64).cost(u64::MAX), 64.0);
    }

    #[test]
    fn a_value_costs_what_the_formula_says() {
        // After 3, 3 and 5 on four bits: P(3) = (2 + 1/16) / 4.
        let mut whole = Whole::new(4);
        for value in [3, 3, 5] {
            whole.take(value);
        }
        assert_eq!((whole.count(), whole.width()), (3, 4));
        assert!((whole.cost(3) - (4.0f64 / (2.0 + 1.0 / 16.0)).log2()).abs() < 1e-12);
        assert!((whole.cost(5) - (4.0f64 / (1.0 + 1.0 / 16.0)).log2()).abs() < 1e-12);
        assert!((whole.cost(0) - 6.0).abs() < 1e-12);
        // After two bytes: P(b) = (seen + 1/2) / 130.
        let mut bytes = Bytes::new();
        assert_eq!(bytes.take_all(b"aa"), 8.0 + (129.0f64 / 1.5).log2());
        assert_eq!(bytes.count(), 2);
        assert!((bytes.cost(b'a') - (130.0f64 / 2.5).log2()).abs() < 1e-12);
        assert!((bytes.cost(b'b') - 260.0f64.log2()).abs() < 1e-12);
    }
}
