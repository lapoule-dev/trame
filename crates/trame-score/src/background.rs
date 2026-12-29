//! The background of the files: how often each byte is found in them,
//! whatever stands around it.
//!
//! The evidence of a description is against bytes with no structure, each
//! any of 256 as likely ([`crate::evidence`]). Files have statistics of
//! their own: letters, zeros, small numbers. Such bytes are unlikely among
//! bytes that are all as likely, and a description that allows few values
//! somewhere has evidence for that alone: that a number is small is true of
//! any field in a file of zeros. So the same bits are counted a second time
//! against bytes that are each drawn alone, from one law for all the files,
//! whatever that law is ([`Background`]).
//!
//! # The code
//!
//! Both sides hold one estimate of the law, made of the bytes that were
//! coded before (Krichevsky and Trofimov 1981): each byte starts with one
//! half, and has one more each time it comes. With `c(b)` times the byte
//! `b` among `n`,
//!
//! ```text
//! p(b) = (c(b) + 1/2) / (n + 128)
//! ```
//!
//! The null codes each byte by it: `-log2 p(b)`. So does the code of what
//! the description allows, but where only a set `A` of values may come. The
//! decoder knows `A` before the value, as it does under the first code, and
//! it knows `p`. The value then costs `-log2 (p(v) / p(A))`, and what is
//! determined there is the difference,
//!
//! ```text
//! -log2 p(A)
//! ```
//!
//! which is never below nothing. The estimate goes on by the same bytes on
//! both sides, so nothing is left of it in the difference but these. With
//! `p` the same for each byte it is what the first code counts: `8` bits a
//! byte, less the logarithm of how many values there are.
//!
//! What a number, a run of bits or a byte of a text may be:
//!
//! - a number of several bytes is worth the product of `p` over its bytes,
//!   each byte counted before the next one. The bytes of a number may be
//!   taken in any order, since the estimate gives the same to the same
//!   bytes in another order. So `p(A)` of the values from one to another is
//!   added digit by digit from the highest, 256 of them at most each time,
//!   and no value is gone through;
//! - a list is the values that follow one another in it, as such ranges;
//! - bits inside a byte are worth what the bytes that have them are, among
//!   those that have the bits of it that are known. The byte is counted
//!   when all its bits are;
//! - bits that cross into other bytes go the same way when the highest are
//!   read first. When the lowest are, the order from the highest digit is
//!   not that of the bits as they become known, and the sum is not exact.
//!   A range of [`EACH`] values at most is then gone through, and of a
//!   longer one only the highest digit is looked at, with the most that
//!   the bytes between may add to it: that is more than `p(A)`, and
//!   determines less;
//! - what may come next in a text is a set of bytes, whose `p` are added.
//!
//! # The bound
//!
//! ```text
//! evidence = n H(x) - L(D) - description_bits - which_bits
//! ```
//!
//! is `k` or more with a chance of `2^-k` at most, for files whose bytes are
//! drawn each alone, by **any** law that is the same for all of them, and
//! whatever was tried to find `D`. Here `x` is the `n` bytes of the files
//! that are read, `H(x)` the entropy of how often each byte is found in
//! them, and `L(D)` their bits under the code of `D`.
//!
//! - `n H(x)` is what the files cost under the law that suits them best,
//!   so it is not more than their bits under the law `q` that they were
//!   drawn by.
//! - `L(D)` is the length of a code, whatever the estimate is: each value
//!   costs the logarithm of its share of what may come there. So
//!   `2^-L(D) / q(x)` has a mean of one at most over the files drawn by `q`,
//!   and so has its sum over the descriptions, each by `2^-description_bits`,
//!   and over the sets of files that may be read, each by `2^-which_bits`.
//! - Markov, as for the first evidence. Nothing is left over: there is no
//!   term for a law that is not known.
//!
//! # What the estimate costs
//!
//! The null of the code above, the estimate alone, takes more than `n H(x)`:
//! it has to learn the law. What it takes more is its **regret**, and the
//! evidence is what is determined, less that:
//!
//! ```text
//! evidence = determined - regret - description_bits - which_bits
//! ```
//!
//! It cannot be left out. Under the law of the estimate itself, the bound
//! holds without it. Under one fixed law it does not: a description that
//! says that all bytes are letters spares the estimate the other 230
//! values, which it takes time to rule out. A thousand letters drawn at
//! random give it 477 bits, and a hundred thousand 1230, with no structure
//! in them.
//!
//! The regret is known, and it has a bound. With `r(c)` the ratio
//! `(c+1)^(c+1) / (c^c (c + 1/2))`, which grows with `c` as `ln(1 + 1/c)`
//! is not less than `1 / (c + 1/2)`, the ratio of the best law to the
//! estimate is a product of such ratios for each byte, and is the largest
//! when all the bytes are one. So the regret of `n` bytes is at most
//!
//! ```text
//! log2 (Gamma(1/2) Gamma(n + 128) / (Gamma(128) Gamma(n + 1/2)))
//! ```
//!
//! | Bytes | At most |
//! |---|---|
//! | 1 kB | 574 bits, 0.57 a byte |
//! | 100 kB | 1410 bits, 0.014 a byte |
//! | 10 MB | 2256 bits, 0.0002 a byte |
//!
//! It is a cost of the files and of no description. Two descriptions that
//! read the same files have the same, and the one that is ahead is so with
//! it or without it; and nothing that a description says is charged with
//! it. What is determined of the fields and of the bytes that no leaf has
//! ([`Field::background_bits`](crate::Field::background_bits),
//! [`Paid::background_bits`](crate::Paid::background_bits)) adds up to what
//! is determined; less the regret, the bits of the description and those
//! that say which files are read, it is the evidence.
//!
//! # The order of the files
//!
//! The estimate gives the same to the same bytes in another order, so the
//! bits of the null and the regret do not depend on the order in which the
//! files are coded. What is determined does, a little: the estimate knows
//! more of the files when it comes to the last ones. The bound holds for
//! each order that was not chosen by what it gives.
//!
//! Files kept out are counted by an estimate of their own, which starts
//! anew: their law may be another one, and what was learned of the files
//! seen would be a regret with no bound. Packets of one network cost 135 000
//! bits more by the estimate that those of another left.
//!
//! # What it does not cover
//!
//! - Bytes that depend on their neighbours. A letter of a language says
//!   something of the next one, and a pixel of the one beside it. A
//!   description may have evidence for that alone, with no field in it.
//! - Files that are copies of one another, in whole or in part, and the
//!   rest of what the first evidence does not cover ([`crate::evidence`]).

use std::ops::Range;

use serde::Serialize;
use trame_core::prim::Order;

use crate::mask_of;
use crate::next::Set;

/// Values of a range of bits, the lowest read first, that are gone through
/// one by one when they cross into another byte.
const EACH: u64 = 256;

/// What files cost against bytes that are drawn each alone, by the law that
/// suits these files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Background {
    /// The bits of the files under the estimate alone: how often each byte
    /// was found before.
    pub null_bits: f64,
    /// Their bits under the code of what the description allows, each value
    /// by the same estimate among those that may come.
    pub free_bits: f64,
    /// `null_bits - free_bits`: what the description determines.
    pub determined_bits: f64,
    /// What the estimate takes more than the law that suits the files best.
    pub regret_bits: f64,
    /// What is determined, less the regret, the bits of the description and
    /// those that say which files it reads.
    pub evidence_bits: f64,
}

/// What some files were found to be.
#[derive(Clone)]
pub(crate) struct Found {
    /// How often each byte was found.
    bytes: Box<[u64; 256]>,
    null_bits: f64,
    determined_bits: f64,
}

impl Default for Found {
    fn default() -> Found {
        Found {
            bytes: Box::new([0; 256]),
            null_bits: 0.0,
            determined_bits: 0.0,
        }
    }
}

impl Found {
    /// Counts what is determined of something that is worth so many bits:
    /// not more than that, but for the last digits of a sum.
    fn determine(&mut self, bits: f64, null: f64) -> f64 {
        let bits = bits.min(null);
        self.determined_bits += bits;
        bits
    }

    /// What this is of a description of so many bits, with those that say
    /// which files it reads.
    pub(crate) fn of(&self, described: f64, which_bits: f64) -> Background {
        // The estimate is one of the laws, and none is better than the
        // best: what is below nothing is the last digits of the sums.
        let regret = (self.null_bits - best(&self.bytes)).max(0.0);
        Background {
            null_bits: self.null_bits,
            free_bits: self.null_bits - self.determined_bits,
            determined_bits: self.determined_bits,
            regret_bits: regret,
            evidence_bits: self.determined_bits - regret - described - which_bits,
        }
    }
}

/// The bits of bytes found so often, under the law that suits them best:
/// each as likely as it is found.
fn best(found: &[u64; 256]) -> f64 {
    let all: u64 = found.iter().sum();
    let bits = |&count: &u64| count as f64 * (all as f64 / count as f64).log2();
    found.iter().filter(|count| **count > 0).map(bits).sum()
}

/// The estimate: twice as often as each byte was found, and one more. The
/// sums of the first ones are kept as a tree of Fenwick, so that those of
/// bytes that follow one another are eight steps.
#[derive(Clone)]
pub(crate) struct Law {
    of: [u64; 256],
    sums: [u64; 257],
    all: u64,
}

impl Law {
    pub(crate) fn new() -> Law {
        let mut sums = [0; 257];
        for (at, sum) in sums.iter_mut().enumerate().skip(1) {
            *sum = 1 << at.trailing_zeros();
        }
        Law {
            of: [1; 256],
            sums,
            all: 256,
        }
    }

    /// The byte was found once more.
    fn add(&mut self, byte: u8) {
        self.of[usize::from(byte)] += 2;
        self.all += 2;
        let mut at = usize::from(byte) + 1;
        while at < self.sums.len() {
            self.sums[at] += 2;
            at += 1 << at.trailing_zeros();
        }
    }

    /// The bytes below this one, together.
    fn below(&self, byte: usize) -> u64 {
        let (mut at, mut sum) = (byte, 0);
        while at > 0 {
            sum += self.sums[at];
            at &= at - 1;
        }
        sum
    }

    /// The bytes from one to another, together.
    fn span(&self, first: u8, last: u8) -> u64 {
        self.below(usize::from(last) + 1) - self.below(usize::from(first))
    }

    /// The bytes that have the bits of this one under a mask, together.
    fn like(&self, byte: u8, mask: u8) -> u64 {
        match mask {
            0 => self.all,
            0xff => self.of[usize::from(byte)],
            _ => {
                let its = (0..=255u8).filter(|other| (other ^ byte) & mask == 0);
                its.map(|other| self.of[usize::from(other)]).sum()
            }
        }
    }
}

/// What may come where some bits are read.
#[derive(Clone, Copy)]
pub(crate) enum May<'a> {
    /// Anything.
    Any,
    /// What is there, and nothing else.
    One,
    /// The words from one to another, for each of these.
    Words(&'a [(u64, u64)]),
}

/// Bits of a file that are one number.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Word {
    /// The byte where it starts, and how many bits of it come before.
    pub start: usize,
    pub taken: u8,
    pub width: u8,
    pub order: Order,
}

/// The bits of a number that are in one byte.
#[derive(Clone, Copy, Debug)]
struct Digit {
    at: usize,
    mask: u8,
}

impl Digit {
    /// What the bits of a byte are as a digit.
    fn of(self, byte: u8) -> u64 {
        u64::from((byte & self.mask) >> self.mask.trailing_zeros().min(7))
    }

    /// The bits of a byte that are this digit.
    fn bits(self, digit: u64) -> u8 {
        (digit as u8) << self.mask.trailing_zeros().min(7)
    }

    fn width(self) -> u32 {
        self.mask.count_ones()
    }
}

impl Word {
    /// Its digits, in the order in which they are read.
    fn digits(self) -> impl Iterator<Item = Digit> {
        let reach = usize::from(self.taken) + usize::from(self.width);
        let digit = move |place| Digit {
            at: self.start + place,
            mask: mask_of(place, self.taken, self.width, self.order),
        };
        (0..reach.div_ceil(8)).map(digit)
    }
}

/// The word whose bits are all there are, for a width.
fn ones(width: u32) -> u64 {
    u64::MAX.checked_shr(64 - width).unwrap_or(0)
}

/// The estimate, and what is known of the file being coded.
pub(crate) struct Estimate {
    law: Law,
    /// The bits of each byte that are known.
    known: Vec<u8>,
}

impl Estimate {
    pub(crate) fn new() -> Estimate {
        Estimate {
            law: Law::new(),
            known: Vec::new(),
        }
    }

    /// Another file, of so many bytes, of which nothing is known.
    pub(crate) fn file(&mut self, length: usize) {
        self.known.clear();
        self.known.resize(length, 0);
    }

    /// Takes bytes that follow one another, which are `fixed` or anything:
    /// what is determined of them.
    pub(crate) fn bytes(
        &mut self,
        input: &[u8],
        bytes: Range<usize>,
        fixed: bool,
        to: &mut Found,
    ) -> f64 {
        let null = self.read(input, bytes.map(|at| Digit { at, mask: 0xff }), to);
        match fixed {
            true => to.determine(null, null),
            false => 0.0,
        }
    }

    /// Takes what is left of a file: anything may come there.
    pub(crate) fn rest(&mut self, input: &[u8], to: &mut Found) {
        self.bytes(input, 0..input.len(), false, to);
    }

    /// Takes a byte that is one of these, which all have the bits of it
    /// that are known: what is determined of it.
    pub(crate) fn byte(&mut self, input: &[u8], at: usize, may: Set, to: &mut Found) -> f64 {
        let (byte, known) = (input[at], self.known[at]);
        let its: u64 = may
            .bytes()
            .map(|other| self.law.of[usize::from(other)])
            .sum();
        let share = its as f64 / self.law.like(byte, known) as f64;
        let null = self.read(input, [Digit { at, mask: 0xff }].into_iter(), to);
        to.determine(worth(share), null)
    }

    /// Takes a number, where this may come: what is determined of it.
    pub(crate) fn word(&mut self, input: &[u8], word: Word, may: May, to: &mut Found) -> f64 {
        let determined = self.determines(input, word, may);
        let null = self.read(input, word.digits(), to);
        to.determine(determined.unwrap_or(null), null)
    }

    /// What this says of a number that is not taken yet: none when it is
    /// all that the number is worth.
    pub(crate) fn determines(&self, input: &[u8], word: Word, may: May) -> Option<f64> {
        match may {
            May::Any => Some(0.0),
            May::One => None,
            May::Words(words) => Some(worth(self.share(input, word, words))),
        }
    }

    /// The bits of what is read, each by what is known before it. What was
    /// known already is worth nothing. A byte is counted once all its bits
    /// are known.
    fn read(&mut self, input: &[u8], read: impl Iterator<Item = Digit>, to: &mut Found) -> f64 {
        let mut bits = 0.0;
        for Digit { at, mask } in read {
            let (byte, known) = (input[at], self.known[at]);
            let now = known | mask;
            if now == known {
                continue;
            }
            let among = self.law.like(byte, known) as f64;
            bits += (among / self.law.like(byte, now) as f64).log2();
            self.known[at] = now;
            if now == 0xff {
                self.law.add(byte);
                to.bytes[usize::from(byte)] += 1;
            }
        }
        to.null_bits += bits;
        bits
    }

    /// The share of these words among all that the number may be, or more
    /// than it: see the module.
    fn share(&self, input: &[u8], word: Word, words: &[(u64, u64)]) -> f64 {
        let mut digits: Vec<Digit> = word.digits().collect();
        let mut done = Vec::with_capacity(digits.len());
        let whole = |digit: &Digit| digit.mask == 0xff && self.known[digit.at] == 0;
        // The digits from the highest, where each is worth the same then as
        // in the order in which it is read.
        if word.order == Order::Little {
            if digits.len() > 1 && !digits.iter().all(whole) {
                let shares = words.iter().map(|&(first, last)| match last - first {
                    0..EACH => (first..=last)
                        .map(|one| self.chance(input, &digits, one))
                        .sum(),
                    _ => self.at_most(&digits, first, last),
                });
                return shares.sum();
            }
            digits.reverse();
        }
        let shares = words.iter().map(|&(first, last)| {
            done.clear();
            self.range(input, &digits, (first, last), &mut done)
        });
        shares.sum()
    }

    /// The share of the numbers from one to another, by their digits from
    /// the highest, when these bytes were read since the law was made.
    fn range(
        &self,
        input: &[u8],
        digits: &[Digit],
        (first, last): (u64, u64),
        done: &mut Vec<u8>,
    ) -> f64 {
        let Some((digit, rest)) = digits.split_first() else {
            return 1.0;
        };
        let below: u32 = rest.iter().map(|digit| digit.width()).sum();
        if (first, last) == (0, ones(below + digit.width())) {
            return 1.0;
        }
        let rests = ones(below);
        let (mut low, mut high) = (first >> below, last >> below);
        // A digit at one end, with the numbers after it that are within.
        let mut end = |at: u64, within: (u64, u64)| {
            let share = self.digit(input, *digit, (at, at), done);
            if share == 0.0 {
                return 0.0;
            }
            let known = self.known[digit.at];
            let is_done = known != 0xff && known | digit.mask == 0xff;
            if is_done {
                done.push(input[digit.at] & known | digit.bits(at));
            }
            let share = share * self.range(input, rest, within, done);
            if is_done {
                done.pop();
            }
            share
        };
        if low == high {
            return end(low, (first & rests, last & rests));
        }
        let mut sum = 0.0;
        if first & rests != 0 {
            sum += end(low, (first & rests, rests));
            low += 1;
        }
        if last & rests != rests {
            sum += end(high, (0, last & rests));
            high -= 1;
        }
        if low <= high {
            sum += self.digit(input, *digit, (low, high), done);
        }
        sum
    }

    /// The share of the digits from one to another, among those that the
    /// known bits of the byte leave.
    fn digit(&self, input: &[u8], digit: Digit, (low, high): (u64, u64), done: &[u8]) -> f64 {
        let (byte, known) = (input[digit.at], self.known[digit.at]);
        let within = |byte: u8| (low..=high).contains(&digit.of(byte));
        if digit.mask == 0xff && known == 0 {
            let more = done.iter().filter(|byte| within(**byte)).count() as u64;
            let its = self.law.span(low as u8, high as u8) + 2 * more;
            return its as f64 / (self.law.all + 2 * done.len() as u64) as f64;
        }
        let (mut its, mut all) = (0, 0);
        for other in (0..=255u8).filter(|other| (other ^ byte) & known == 0) {
            let more = done.iter().filter(|byte| **byte == other).count() as u64;
            let weight = self.law.of[usize::from(other)] + 2 * more;
            all += weight;
            its += u64::from(within(other)) * weight;
        }
        its as f64 / all as f64
    }

    /// The share of one number whose lowest digits are read first.
    fn chance(&self, input: &[u8], digits: &[Digit], number: u64) -> f64 {
        let (mut share, mut left, mut done) = (1.0, number, Vec::with_capacity(digits.len()));
        for digit in digits {
            let at = left & ones(digit.width());
            share *= self.digit(input, *digit, (at, at), &done);
            left = left.checked_shr(digit.width()).unwrap_or(0);
            let known = self.known[digit.at];
            if known != 0xff && known | digit.mask == 0xff {
                done.push(input[digit.at] & known | digit.bits(at));
            }
        }
        share
    }

    /// What the numbers from one to another have at most, their lowest
    /// digits being read first: the share of their highest digits, were
    /// each byte read before to add to them.
    fn at_most(&self, digits: &[Digit], first: u64, last: u64) -> f64 {
        let Some((digit, before)) = digits.split_last() else {
            return 1.0;
        };
        if self.known[digit.at] != 0 {
            return 1.0;
        }
        let below: u32 = before.iter().map(|digit| digit.width()).sum();
        let tops = (first >> below)..=(last >> below);
        let its = (0..=255u8).filter(|byte| tops.contains(&digit.of(*byte)));
        let its: u64 = its.map(|byte| self.law.of[usize::from(byte)]).sum();
        let more = 2 * before.len() as u64;
        (its + more) as f64 / (self.law.all + more) as f64
    }
}

/// The bits that a share is worth, nothing for one that is all.
fn worth(share: f64) -> f64 {
    0.0 - share.min(1.0).log2()
}

/// Values from one to another, as the words that a number of so many bits
/// has for them: those below nothing come after the others.
pub(crate) fn words(values: impl Iterator<Item = (i128, i128)>, width: u32) -> Vec<(u64, u64)> {
    let mut words = Vec::new();
    for (first, last) in values {
        if first < 0 {
            let end = last.min(-1);
            words.push((first as u64 & ones(width), end as u64 & ones(width)));
        }
        if last >= 0 {
            words.push((first.max(0) as u64, last as u64));
        }
    }
    words
}

/// The most that the regret of so many bytes is: that of one byte which
/// comes back each time.
#[cfg(test)]
pub(crate) fn most_regret(bytes: u64) -> f64 {
    let each = (0..bytes).map(|at| ((at + 128) as f64 / (at as f64 + 0.5)).log2());
    each.sum()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use trame_testing::drawn::{Choices, drawn};

    use super::*;

    /// An estimate that found some bytes, few of them different.
    fn drawn_estimate(c: &mut Choices, length: usize) -> Estimate {
        let mut estimate = Estimate::new();
        for _ in 0..c.below(12) {
            let byte = c.pick(&[0, 1, 2, 0x12, 0x80, 0xff]);
            (0..c.below(40)).for_each(|_| estimate.law.add(byte));
        }
        estimate.file(length);
        estimate
    }

    /// The bytes of a number, its lowest bits after those that come before
    /// it in its first byte: these ones.
    fn written(word: Word, value: u64, around: u8) -> Vec<u8> {
        let mut bytes: Vec<u8> = Vec::new();
        let mut digits: Vec<Digit> = word.digits().collect();
        bytes.resize(digits.len(), around);
        if word.order == Order::Big {
            digits.reverse();
        }
        let mut left = value;
        for digit in digits {
            bytes[digit.at] =
                bytes[digit.at] & !digit.mask | digit.bits(left & ones(digit.width()));
            left = left.checked_shr(digit.width()).unwrap_or(0);
        }
        bytes
    }

    /// What a number is worth to the null, among all.
    fn chance(estimate: &Estimate, word: Word, file: &[u8]) -> f64 {
        let mut estimate = Estimate {
            law: estimate.law.clone(),
            known: estimate.known.clone(),
        };
        let bits = estimate.read(file, word.digits(), &mut Found::default());
        (-bits).exp2()
    }

    #[test]
    fn the_bytes_that_were_found_are_counted_by_halves() {
        let mut law = Law::new();
        assert_eq!((law.all, law.span(0, 255), law.span(7, 7)), (256, 256, 1));
        for byte in [7, 7, 200, 0, 255] {
            law.add(byte);
        }
        assert_eq!((law.all, law.span(0, 255)), (266, 266));
        let spans = [law.span(0, 7), law.span(1, 6), law.span(200, 255)];
        assert_eq!(spans, [14, 6, 60]);
        // Those that end by the same four bits: sixteen, one of them twice.
        let like = [law.like(7, 0xff), law.like(7, 0), law.like(0x17, 0x0f)];
        assert_eq!(like, [5, 266, 20]);
    }

    /// The share of a range of numbers is the sum of those of its numbers,
    /// of whole bytes and of bits, in both orders, whatever is known of the
    /// first byte: exactly, or no less where it is said so.
    #[test]
    fn the_share_of_a_range_is_that_of_its_numbers() {
        let seen = Cell::new([0usize; 2]);
        drawn(200, 60, |c| {
            let (taken, width) = c.pick(&[
                (0, 8),
                (0, 16),
                (0, 12),
                (3, 5),
                (3, 13),
                (2, 10),
                (4, 3),
                (7, 9),
            ]);
            let word = Word {
                start: 0,
                taken,
                width,
                order: c.pick(&[Order::Big, Order::Little]),
            };
            let around = c.byte();
            let mut estimate = drawn_estimate(c, usize::from(taken + width).div_ceil(8));
            // The bits before it are known, as in a file where they were read.
            estimate.known[0] = !mask_of(0, taken, 8 - taken, word.order);
            let all: Vec<f64> = (0..1u64 << width)
                .map(|value| chance(&estimate, word, &written(word, value, around)))
                .collect();
            let sum =
                |(first, last): (u64, u64)| all[first as usize..=last as usize].iter().sum::<f64>();
            let near = |one: f64, other: f64| (one - other).abs() < 1e-9;
            assert!(near(sum((0, ones(width.into()))), 1.0), "{word:?}");
            let file = written(word, 0, around);
            for _ in 0..8 {
                let mut ends = [0, 0].map(|_| c.below(all.len()) as u64);
                if c.one_in(3) {
                    ends[1] = ends[0] + c.below(3) as u64;
                }
                ends = ends.map(|end| end.min(ones(width.into())));
                ends.sort_unstable();
                let range = (ends[0], ends[1]);
                let share = estimate.share(&file, word, &[range]);
                let crosses =
                    word.order == Order::Little && (taken, width) != (0, 16) && taken + width > 8;
                let [exact, more] = seen.get();
                match crosses && range.1 - range.0 >= EACH {
                    false => {
                        assert!(near(share, sum(range)), "{word:?} {range:?}");
                        seen.set([exact + 1, more]);
                    }
                    true => {
                        assert!(share >= sum(range) - 1e-9, "{word:?} {range:?}");
                        seen.set([exact, more + 1]);
                    }
                }
            }
            // Two ranges are worth what they are together.
            let two = [(1, 2), (5, 7)];
            assert!(near(
                estimate.share(&file, word, &two),
                sum(two[0]) + sum(two[1])
            ));
        });
        let [exact, more] = seen.get();
        assert!(exact > 500 && more > 50, "{exact} {more}");
    }

    /// Numbers that are too many to go through, by what is known of them.
    #[test]
    fn a_range_of_a_long_number_is_added_by_its_digits() {
        let mut estimate = Estimate::new();
        (0..1000).for_each(|_| estimate.law.add(0));
        estimate.file(8);
        for order in [Order::Big, Order::Little] {
            let word = Word {
                start: 0,
                taken: 0,
                width: 64,
                order,
            };
            let share = |first, last| estimate.share(&[0; 8], word, &[(first, last)]);
            assert_eq!(share(0, u64::MAX), 1.0);
            // The highest four bytes are zeros, each counted before the
            // next: 2001 halves of 2256, then 2003 of 2258.
            let zeros = (0..4).map(|at| (2001.0 + 2.0 * at as f64) / (2256.0 + 2.0 * at as f64));
            let zeros: f64 = zeros.product();
            assert!((share(0, ones(32)) - zeros).abs() < 1e-12);
            assert!((share(1 << 32, u64::MAX) + zeros - 1.0).abs() < 1e-12);
            // One number of the last ones is not lost in a sum.
            let one = share(u64::MAX, u64::MAX);
            assert!(one > 0.0 && one < 1e-20, "{one}");
        }
    }

    /// What the module says of the regret, and that no bytes have more.
    #[test]
    fn the_regret_is_the_most_when_one_byte_comes_back() {
        let of = |file: &[u8]| {
            let mut estimate = Estimate::new();
            let mut found = Found::default();
            estimate.file(file.len());
            estimate.rest(file, &mut found);
            found.of(0.0, 0.0)
        };
        for (bytes, most) in [(1000, 574), (100_000, 1410), (10_000_000, 2256)] {
            assert_eq!(most_regret(bytes).round() as i32, most);
        }
        let same = of(&[7; 1000]);
        assert!((same.regret_bits - most_regret(1000)).abs() < 1e-6);
        assert!((same.regret_bits - same.null_bits).abs() < 1e-9);
        assert_eq!(same.evidence_bits, -same.regret_bits);
        drawn(200, 400, |c| {
            let most = 1 + c.below(255);
            let file: Vec<u8> = (0..1 + c.below(390)).map(|_| c.below(most) as u8).collect();
            let regret = of(&file).regret_bits;
            let bound = most_regret(file.len() as u64);
            assert!((0.0..=bound + 1e-6).contains(&regret), "{regret} {bound}");
        });
    }

    #[test]
    fn values_below_nothing_are_the_last_words() {
        let of = |values: &[(i128, i128)], width| words(values.iter().copied(), width);
        assert_eq!(of(&[(-2, 3)], 8), [(254, 255), (0, 3)]);
        assert_eq!(of(&[(-128, -1)], 8), [(128, 255)]);
        assert_eq!(of(&[(4, 9), (12, 12)], 16), [(4, 9), (12, 12)]);
        assert_eq!(of(&[(0, u64::MAX.into())], 64), [(0, u64::MAX)]);
    }
}
