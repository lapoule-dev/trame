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
//!
//! # No value costs more than its plain bits
//!
//! A code that learns pays for it: while it has seen little, or when
//! nothing comes back, it gives a value less than `2^-width`, and the value
//! costs more than the bits that it is read from. A field of numbers that
//! are all different would cost more under a description that says what
//! they are than under none.
//!
//! So each coder is the **mean of several codes**, one of which learns
//! nothing and gives every value its plain bits. The values seen so far
//! have a probability under each code, and theirs under the coder is the
//! mean of these. A decoder that knows the values seen so far knows what
//! each code gave them, so it knows the mean with any next value, and the
//! one without: their ratio is the probability of the next value. Each
//! code sums to one and is exchangeable, and so is their mean. The mean of
//! `k` probabilities is at least the highest over `k`: a sequence costs at
//! most `log2 k` bits more than under the best of the codes, in all and not
//! for each value. The values of a field never cost more than their plain
//! bits and `log2 k`.

use std::collections::HashMap;

/// What a value costs the mean of several codes, where `spent` is what the
/// values seen so far cost each code and `costs` what this one costs each:
/// the mean of the probabilities with it over the mean without.
fn mean<const N: usize>(spent: &[f64; N], costs: &[f64; N]) -> f64 {
    // Codes that agree on a value give it that probability, whatever they
    // gave the values before.
    if costs.iter().all(|cost| *cost == costs[0]) {
        return costs[0];
    }
    // Every power is of the code that is ahead or of one behind it: none is
    // above one.
    let least = spent.iter().copied().fold(f64::INFINITY, f64::min);
    let before: f64 = spent.iter().map(|spent| (least - spent).exp2()).sum();
    let with = spent.iter().zip(costs);
    let after: f64 = with
        .map(|(spent, cost)| (least - spent - cost).exp2())
        .sum();
    before.log2() - after.log2()
}

/// What a sequence costs the mean of several codes, from what it costs
/// each.
fn mean_of_all<const N: usize>(spent: &[f64; N]) -> f64 {
    let least = spent.iter().copied().fold(f64::INFINITY, f64::min);
    let sum: f64 = spent.iter().map(|spent| (least - spent).exp2()).sum();
    least + (N as f64).log2() - sum.log2()
}

/// The bits that say a length, or any whole number that is not negative,
/// when nothing is known of it: `2 * floor(log2(n + 1)) + 1`, the code of
/// Elias for `n + 1`.
pub fn length_bits(n: u64) -> f64 {
    f64::from(2 * (u128::from(n) + 1).ilog2() + 1)
}

/// The bits that say which `some` of `of` things they are, when nothing is
/// known of it: how many there are, from none to all, and which among the
/// sets of so many. It is a prefix code over the sets: `2^-bits` add up to
/// one over all of them.
pub fn which_bits(some: usize, of: usize) -> f64 {
    let rest = of.saturating_sub(some);
    let (few, many) = (some.min(rest), some.max(rest));
    let ways = (1..=few).map(|one| ((many + one) as f64 / one as f64).log2());
    ((some + rest) as f64 + 1.0).log2() + ways.sum::<f64>()
}

/// A coder of bytes, the mean of two codes:
///
/// - one that learns: `P(b) = (seen(b) + 1/2) / (n + 128)`, where `n` bytes
///   were seen so far;
/// - one that learns nothing: every byte costs 8 bits.
///
/// Bytes cost at most one bit more, in all, than under the better of the
/// two: never more than 8 bits each and one.
#[derive(Clone, Debug, PartialEq)]
pub struct Bytes {
    seen: [u64; 256],
    all: u64,
    /// What the bytes seen so far cost the code that learns.
    learned: f64,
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
            learned: 0.0,
        }
    }

    /// How many bytes it has seen.
    pub fn count(&self) -> u64 {
        self.all
    }

    /// What a byte costs the code that learns, now.
    fn learning(&self, byte: u8) -> f64 {
        let seen = self.seen[usize::from(byte)];
        ((self.all as f64 + 128.0) / (seen as f64 + 0.5)).log2()
    }

    /// What a byte costs now.
    pub fn cost(&self, byte: u8) -> f64 {
        let spent = [self.learned, 8.0 * self.all as f64];
        mean(&spent, &[self.learning(byte), 8.0])
    }

    /// What a byte costs now, and it is seen once more.
    pub fn take(&mut self, byte: u8) -> f64 {
        let cost = self.cost(byte);
        self.learned += self.learning(byte);
        self.seen[usize::from(byte)] += 1;
        self.all += 1;
        cost
    }

    /// What these bytes cost, one after the other.
    pub fn take_all(&mut self, bytes: &[u8]) -> f64 {
        bytes.iter().map(|byte| self.take(*byte)).sum()
    }
}

/// A coder of the bytes that come where a run stands, of which only some
/// may come each time ([`crate::next`]): the mean of two codes, as
/// [`Bytes`] is.
///
/// - one that learns: `P(b) = (seen(b) + 1/2) / s`, where `s` is the sum of
///   `seen(b') + 1/2` over the bytes `b'` that may come this time;
/// - one that learns nothing: each of the `k` bytes that may come costs
///   `log2 k` bits.
///
/// Both add up to one over the bytes that may come, whatever they are this
/// time, and so does their mean. Where any byte may come it is [`Bytes`]. A
/// byte that is the only one that may come costs nothing and teaches
/// nothing. Where what may come changes from one time to the next, what a
/// sequence costs depends on its order.
#[derive(Clone, Debug, PartialEq)]
pub struct Among {
    seen: [u32; 256],
    spent: [f64; 2],
}

impl Default for Among {
    fn default() -> Among {
        Among {
            seen: [0; 256],
            spent: [0.0; 2],
        }
    }
}

impl Among {
    fn costs(&self, byte: u8, may: impl Iterator<Item = u8>) -> [f64; 2] {
        let (mut all, mut count) = (0.0, 0u32);
        for one in may {
            all += f64::from(self.seen[usize::from(one)]) + 0.5;
            count += 1;
        }
        let seen = f64::from(self.seen[usize::from(byte)]) + 0.5;
        [(all / seen).log2(), f64::from(count).log2()]
    }

    /// What a byte costs now, among those that may come, which it is one of.
    pub fn cost(&self, byte: u8, may: impl Iterator<Item = u8>) -> f64 {
        mean(&self.spent, &self.costs(byte, may))
    }

    /// What a byte costs now, and it is seen once more.
    pub fn take(&mut self, byte: u8, may: impl Iterator<Item = u8>) -> f64 {
        let costs = self.costs(byte, may);
        let cost = mean(&self.spent, &costs);
        if costs[1] > 0.0 {
            self.spent = [self.spent[0] + costs[0], self.spent[1] + costs[1]];
            let seen = &mut self.seen[usize::from(byte)];
            *seen = seen.saturating_add(1);
        }
        cost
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
    let learned = (rising(128.0, all) - seen) / std::f64::consts::LN_2;
    mean_of_all(&[learned, 8.0 * all as f64])
}

/// A coder of whole values of a field that reads `width` bits. A value is
/// the bits that were read, as a number.
///
/// It is the mean of three codes:
///
/// - one that learns the values: `P(v) = (seen(v) + 2^-width) / (n + 1)`,
///   where `n` values were seen so far. A value that comes back is cheap,
///   and all the values never seen share `1 / (n + 1)`: a new one costs
///   `width + log2(n + 1)`;
/// - one that learns nothing: every value costs `width` bits;
/// - one that learns the bits of the values, eight at a time from the
///   lowest: each piece of `b` bits has
///   `P(p) = (seen(p) + 1/2) / (n + 2^(b - 1))` among the pieces at its
///   place, and a value costs the sum for its pieces. Values that never
///   come back but have bytes that do, as numbers that are small for their
///   width, are cheap under this one.
///
/// The values of a field cost at most `log2 3` bits more, in all, than
/// under the best of the three: never more than their width each. The first
/// code alone would pay a field whose values are all new more than its
/// bits, the more of them there are, and more than the same bytes of which
/// nothing is said.
///
/// # A field of which only some values are allowed
///
/// When the description allows `count` values of the field and no other
/// ([`Whole::among`]), the coder learns among these: `log2 count` takes the
/// place of the width. The code that learns the values gives each value
/// never seen `1 / count` of what they share, the plain code gives every
/// value `log2 count` bits, and the code of the pieces, which knows nothing
/// of the set, is left for the plain one. The values that may come are the
/// `count` that are allowed, and they add up to one: nothing is given away
/// that the description does not say, since a decoder that has the
/// description has the set. A value that is not allowed never comes: the
/// run refuses the file.
#[derive(Clone, Debug, PartialEq)]
pub struct Whole {
    seen: HashMap<u64, u64>,
    all: u64,
    width: u32,
    /// The bits of a value when nothing is learned: the width, or the
    /// logarithm of how many values are allowed.
    fresh: f64,
    /// Whether every value of the width is allowed.
    every: bool,
    /// How many times each piece was seen at each place: 256 counts for
    /// each place, the lowest bits first.
    pieces: Vec<u64>,
    /// What the values seen so far cost each of the three codes.
    spent: [f64; 3],
}

impl Whole {
    /// One that has seen nothing: every value costs `width` bits.
    pub fn new(width: u32) -> Whole {
        Whole {
            seen: HashMap::new(),
            all: 0,
            width,
            fresh: f64::from(width),
            every: true,
            pieces: vec![0; 256 * Whole::places(width)],
            spent: [0.0; 3],
        }
    }

    /// One that has seen nothing, for a field of which the description
    /// allows `count` values only: every one of them costs `log2 count`
    /// bits. With as many values as the width has, it is [`Whole::new`].
    pub fn among(width: u32, count: u128) -> Whole {
        match Whole::every(width, count) {
            true => Whole::new(width),
            false => Whole {
                fresh: Whole::among_bits(width, count),
                every: false,
                pieces: Vec::new(),
                ..Whole::new(width)
            },
        }
    }

    /// Whether so many values are all those of a width.
    fn every(width: u32, count: u128) -> bool {
        1u128.checked_shl(width).is_none_or(|all| count >= all)
    }

    /// The bits of one value among `count` that are allowed of a width,
    /// all as likely: `log2 count`, and the width when every value is
    /// allowed.
    pub fn among_bits(width: u32, count: u128) -> f64 {
        match Whole::every(width, count) {
            true => f64::from(width),
            false => (count.max(1) as f64).log2(),
        }
    }

    /// The bits of a value when nothing is learned: the width, or the
    /// logarithm of how many values are allowed.
    pub fn fresh(&self) -> f64 {
        self.fresh
    }

    /// How many pieces of eight bits at most a value of this width has. A
    /// value is 64 bits at most.
    fn places(width: u32) -> usize {
        width.min(64).div_ceil(8) as usize
    }

    /// How many bits a value is read from.
    pub fn width(&self) -> u32 {
        self.width
    }

    /// How many values it has seen.
    pub fn count(&self) -> u64 {
        self.all
    }

    /// Where the count of the piece of a value at a place is, and how many
    /// bits the piece has.
    fn piece(&self, value: u64, place: usize) -> (usize, u32) {
        let bits = (self.width.min(64) - 8 * place as u32).min(8);
        let piece = (value >> (8 * place)) & ((1 << bits) - 1);
        (256 * place + piece as usize, bits)
    }

    /// What a value costs each of the three codes, now.
    fn costs(&self, value: u64) -> [f64; 3] {
        let all = self.all as f64;
        let fresh = self.fresh;
        let learning = match self.seen.get(&value) {
            // A value never seen is one of those allowed, once in `n + 1`.
            None => (all + 1.0).log2() + fresh,
            Some(seen) => (all + 1.0).log2() - (*seen as f64 + (-fresh).exp2()).log2(),
        };
        if !self.every {
            return [learning, fresh, fresh];
        }
        let piece = |place: usize| {
            let (at, bits) = self.piece(value, place);
            let half = f64::from(bits - 1).exp2();
            ((all + half) / (self.pieces[at] as f64 + 0.5)).log2()
        };
        let pieces = (0..Whole::places(self.width)).map(piece).sum();
        [learning, fresh, pieces]
    }

    /// What a value costs now.
    pub fn cost(&self, value: u64) -> f64 {
        mean(&self.spent, &self.costs(value))
    }

    /// What a value costs now, and it is seen once more.
    pub fn take(&mut self, value: u64) -> f64 {
        let costs = self.costs(value);
        let cost = mean(&self.spent, &costs);
        for (spent, cost) in self.spent.iter_mut().zip(costs) {
            *spent += cost;
        }
        for place in 0..self.pieces.len() / 256 {
            let (at, _) = self.piece(value, place);
            self.pieces[at] += 1;
        }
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
        // 3, 3 and 5 on four bits. The code that learns the values gives
        // them 1/16, then (1 + 1/16) / 2, then (1/16) / 3; the one that
        // learns nothing 1/16 each; the one that learns the pieces, of
        // which there is one of four bits, (1/2) / 8, (3/2) / 9 and
        // (1/2) / 10. They cost the mean of the three products.
        let mut whole = Whole::new(4);
        let cost: f64 = [3, 3, 5].map(|value| whole.take(value)).iter().sum();
        assert_eq!((whole.count(), whole.width()), (3, 4));
        let learned = (1.0 / 16.0) * (17.0 / 32.0) * (1.0 / 48.0);
        let fixed = 1.0f64 / 4096.0;
        let pieces = (1.0 / 16.0) * (1.5 / 9.0) * (0.5 / 10.0);
        let all =
            |learned: f64, fixed: f64, pieces: f64| -((learned + fixed + pieces) / 3.0).log2();
        assert!((cost - all(learned, fixed, pieces)).abs() < 1e-12);
        // What comes next: the same mean with it, over the mean without.
        let with = |learning: f64, piece: f64| {
            all(learned * learning, fixed / 16.0, pieces * piece) - cost
        };
        assert!((whole.cost(3) - with((2.0 + 1.0 / 16.0) / 4.0, 2.5 / 11.0)).abs() < 1e-12);
        assert!((whole.cost(5) - with((1.0 + 1.0 / 16.0) / 4.0, 1.5 / 11.0)).abs() < 1e-12);
        assert!((whole.cost(0) - with(1.0 / 64.0, 0.5 / 11.0)).abs() < 1e-12);
        // Two bytes: the code that learns gives them (1/2) / 128, then
        // (3/2) / 129, and the other 1/256 each.
        let mut bytes = Bytes::new();
        let learned = (0.5 / 128.0) * (1.5 / 129.0);
        let both = |learned: f64, fixed: f64| -((learned + fixed) / 2.0).log2();
        let cost = bytes.take_all(b"aa");
        assert!((cost - both(learned, 65536f64.recip())).abs() < 1e-12);
        assert_eq!(bytes.count(), 2);
        let with = |learning: f64| both(learned * learning, 65536f64.recip() / 256.0) - cost;
        assert!((bytes.cost(b'a') - with(2.5 / 130.0)).abs() < 1e-12);
        assert!((bytes.cost(b'b') - with(0.5 / 130.0)).abs() < 1e-12);
    }

    /// Values of a width that are all different, as many as asked.
    fn different(width: u32, count: u64) -> Vec<u64> {
        let mask = u64::MAX >> (64 - width);
        // An odd multiplier takes different numbers to different values.
        let values = (0..count).map(|at| at.wrapping_mul(0x9e37_79b9_7f4a_7c15) & mask);
        values.collect()
    }

    #[test]
    fn values_that_never_come_back_cost_their_width_and_two_bits_at_most() {
        for (width, count) in [(8, 256), (16, 5000), (32, 5000), (64, 5000)] {
            let values = different(width, count);
            let mut whole = Whole::new(width);
            let cost: f64 = values.iter().map(|value| whole.take(*value)).sum();
            let plain = f64::from(width) * count as f64;
            assert!(cost <= plain + 3f64.log2() + 1e-6, "{width}: {cost}");
            // The code that learns the values alone pays `log2(n + 1)` more
            // for each: thousands of bits.
            let learning: f64 = (1..=count).map(|seen| (seen as f64).log2()).sum();
            assert!(learning > 1600.0 && cost < plain + learning - 1500.0);
            // And what comes next costs its width, not more.
            assert!(
                whole.cost(values[0] ^ 1) <= f64::from(width) + 1.0,
                "{width}"
            );
        }
        // Bytes that take every value as often: 8 bits each and one.
        let mut bytes = Bytes::new();
        let all: Vec<u8> = (0..5120u32).map(|at| at as u8).collect();
        let cost = bytes.take_all(&all);
        assert!(cost <= 8.0 * 5120.0 + 1.0 && cost > 8.0 * 5120.0, "{cost}");
        let mut counts = [20; 256];
        assert!((counted_bits(&counts) - cost).abs() < 1e-6);
        // Where the code that learns is the better one, it is the cost.
        counts = [0; 256];
        counts[7] = 5120;
        let same = Bytes::new().take_all(&[7; 5120]);
        assert!(
            same < 900.0 && (counted_bits(&counts) - same).abs() < 1e-6,
            "{same}"
        );
    }

    #[test]
    fn values_that_come_back_cost_what_the_code_that_learns_says() {
        for width in [8, 16, 32, 64] {
            let mut whole = Whole::new(width);
            let cost: f64 = (0..1000).map(|_| whole.take(7)).sum();
            let small = (-f64::from(width)).exp2();
            let learned: f64 = (1..1000u32)
                .map(|seen| (f64::from(seen) + 1.0).log2() - (f64::from(seen) + small).log2())
                .sum();
            let most = f64::from(width) + learned + 3f64.log2();
            assert!(
                cost <= most + 1e-6 && cost < f64::from(width) + 12.0,
                "{cost}"
            );
        }
    }

    #[test]
    fn floats_that_never_come_back_cost_what_their_bytes_say() {
        // Whole 64ths: every value is new, and most of the bits of each are
        // the same.
        let doubles: Vec<u64> = (1..=2000u32)
            .map(|at| (f64::from(at) / 64.0).to_bits())
            .collect();
        let mut whole = Whole::new(64);
        let cost: f64 = doubles.iter().map(|value| whole.take(*value)).sum();
        assert!(cost < 26.0 * 2000.0, "{cost}");
        let floats: Vec<u64> = (1..=2000u16)
            .map(|at| u64::from((f32::from(at) / 64.0).to_bits()))
            .collect();
        let mut whole = Whole::new(32);
        let cost: f64 = floats.iter().map(|value| whole.take(*value)).sum();
        assert!(cost < 22.0 * 2000.0, "{cost}");
        // Doubles drawn over all their bits cost 64 bits each.
        let mut whole = Whole::new(64);
        let cost: f64 = different(64, 2000)
            .iter()
            .map(|value| whole.take(*value))
            .sum();
        assert!(cost <= 64.0 * 2000.0 + 3f64.log2() + 1e-6, "{cost}");
    }

    #[test]
    fn a_coder_among_some_values_gives_them_all_there_is() {
        // Three values are allowed of the 256 of a byte.
        let allowed = [1u64, 2, 9];
        let mut whole = Whole::among(8, 3);
        assert_eq!((whole.fresh(), whole.cost(9)), (3f64.log2(), 3f64.log2()));
        for value in [1, 1, 9, 1, 2, 1] {
            // Before each value, those that may come add up to one.
            let all: f64 = allowed
                .iter()
                .map(|value| (-whole.cost(*value)).exp2())
                .sum();
            assert!((all - 1.0).abs() < 1e-12, "{all}");
            whole.take(value);
        }
        // Values that all come as often cost `log2 3` each, and the bits of
        // the mean of the codes at most.
        let mut whole = Whole::among(8, 3);
        let cost: f64 = (0..300).map(|at| whole.take(allowed[at % 3])).sum();
        assert!(cost <= 300.0 * 3f64.log2() + 3f64.log2() + 1e-9, "{cost}");
        // One value allowed costs nothing, and as many as the width has are
        // every value.
        let mut one = Whole::among(16, 1);
        assert_eq!((one.take(7), one.take(7), one.cost(7)), (0.0, 0.0, 0.0));
        assert_eq!(Whole::among(8, 256), Whole::new(8));
        assert_eq!(Whole::among(64, u128::MAX), Whole::new(64));
        // A range of a wide type: its logarithm.
        assert_eq!(Whole::among(64, 1 << 40).cost(5), 40.0);
    }

    #[test]
    fn a_cost_is_a_number_however_far_one_code_is_ahead() {
        let mut whole = Whole::new(64);
        for value in 0..50_000u64 {
            let cost = whole.take(value.wrapping_mul(0x9e37_79b9_7f4a_7c15));
            assert!(cost.is_finite() && cost >= 0.0, "{cost}");
        }
        let mut whole = Whole::new(64);
        for _ in 0..50_000 {
            let cost = whole.take(7);
            assert!(cost.is_finite() && cost >= 0.0, "{cost}");
        }
        assert!(whole.cost(8).is_finite());
        // A field that reads no bit has one value, which costs nothing.
        let mut none = Whole::new(0);
        assert_eq!((none.take(0), none.take(0)), (0.0, 0.0));
    }

    #[test]
    fn bytes_that_may_come_add_up_to_one_whatever_they_are() {
        let mut coder = Among::default();
        let sets: [&[u8]; 4] = [b"ab", b"abcdef", b"c", b"fa"];
        for (turn, byte) in b"aabcccfbafaca".iter().enumerate() {
            for set in sets {
                let costs = set.iter().map(|b| coder.cost(*b, set.iter().copied()));
                let sum: f64 = costs.map(|cost| (-cost).exp2()).sum();
                assert!((sum - 1.0).abs() < 1e-9, "{sum}");
            }
            let set = sets
                .iter()
                .cycle()
                .skip(turn)
                .find(|set| set.contains(byte));
            let set = set.expect("a set with it");
            let cost = coder.cost(*byte, set.iter().copied());
            assert_eq!(coder.take(*byte, set.iter().copied()), cost);
        }
        // The only one that may come costs nothing, and is not learned.
        let before = coder.clone();
        assert_eq!(coder.take(7, [7].into_iter()), 0.0);
        assert_eq!(coder, before);
        // Where any byte may come it is the coder of bytes.
        let (mut among, mut bytes) = (Among::default(), Bytes::new());
        for byte in b"what comes next" {
            let cost = among.take(*byte, 0..=255);
            assert!((cost - bytes.take(*byte)).abs() < 1e-9);
        }
    }
}
