//! The values of a page, written in the encodings of the format: what
//! [`super::values`] reads.

use std::ops::Range;

use super::Encoding;
use super::tree::{varint, zigzag};
use super::values::Values;

/// How many numbers a block of DELTA_BINARY_PACKED holds, and each of its
/// parts.
const BLOCK: usize = 128;
const PART: usize = 32;

/// How many bits a number takes.
pub fn bits(most: u64) -> usize {
    (64 - most.leading_zeros()) as usize
}

/// Adds 8 numbers of `W` bits, packed with the lowest bits first.
fn pack<const W: usize>(numbers: &[u64; 8], out: &mut Vec<u8>) {
    let mut words = [0u64; 9];
    for (at, number) in numbers.iter().enumerate() {
        let bit = at * W;
        let wide = u128::from(*number) << (bit % 64);
        words[bit / 64] |= wide as u64;
        words[bit / 64 + 1] |= (wide >> 64) as u64;
    }
    let mut bytes = [0; 64];
    let (each, _) = bytes.as_chunks_mut();
    for (to, word) in each.iter_mut().zip(words) {
        *to = word.to_le_bytes();
    }
    out.extend_from_slice(&bytes[..W]);
}

type Pack = fn(&[u64; 8], &mut Vec<u8>);

macro_rules! packs {
    ($($width:literal)*) => { [$(pack::<$width>,)*] };
}

/// What packs numbers of so many bits.
const PACKS: [Pack; 65] = packs!(
    0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23 24 25 26 27 28 29 30 31 32
    33 34 35 36 37 38 39 40 41 42 43 44 45 46 47 48 49 50 51 52 53 54 55 56 57 58 59 60 61 62
    63 64
);

/// Adds numbers of `width` bits by groups of 8, zeros after the last ones.
fn packed(numbers: impl ExactSizeIterator<Item = u64>, width: usize, out: &mut Vec<u8>) {
    out.reserve(numbers.len().div_ceil(8) * width);
    let pack = PACKS[width];
    let (mut group, mut held) = ([0; 8], 0);
    for number in numbers {
        group[held] = number;
        held += 1;
        if held == 8 {
            pack(&group, out);
            held = 0;
        }
    }
    if held > 0 {
        group[held..].fill(0);
        pack(&group, out);
    }
}

/// A number that runs and packed bits are made of.
pub trait Small: Copy + PartialEq {
    fn wide(self) -> u64;
}

impl Small for u8 {
    fn wide(self) -> u64 {
        self.into()
    }
}

impl Small for u32 {
    fn wide(self) -> u64 {
        self.into()
    }
}

impl Small for bool {
    fn wide(self) -> u64 {
        self.into()
    }
}

/// Adds numbers of `width` bits, 1 to 32, in the hybrid of runs and of
/// packed bits.
pub fn hybrid<T: Small>(numbers: &[T], width: usize, out: &mut Vec<u8>) {
    // The shortest run that takes less room than packed bits, once these
    // have to start again after it.
    let of_run = 3 + width.div_ceil(8);
    let least = (8 * of_run / width + 1).next_multiple_of(8);
    let flush = |numbers: &[T], out: &mut Vec<u8>| {
        if !numbers.is_empty() {
            varint((numbers.len().div_ceil(8) as u64) << 1 | 1, out);
            packed(numbers.iter().map(|number| number.wide()), width, out);
        }
    };
    let (mut from, mut at) = (0, 0);
    while let Some(&one) = numbers.get(at) {
        let left = &numbers[at..];
        // Most of the time the next ones say that there is no run.
        let run = match left.get(7) {
            Some(last) if *last != one => 0,
            _ => left
                .iter()
                .position(|other| *other != one)
                .unwrap_or(left.len()),
        };
        // Packed bits are whole groups of 8, so that a run starts at one.
        if run >= least || (run == left.len() && from == at) {
            flush(&numbers[from..at], out);
            varint((run as u64) << 1, out);
            out.extend(&one.wide().to_le_bytes()[..width.div_ceil(8)]);
            at += run;
            from = at;
        } else {
            at = (at + 8).min(numbers.len());
        }
    }
    flush(&numbers[from..], out);
}

/// A number that is written as what it differs by from the one before
/// (DELTA_BINARY_PACKED). It wraps around, in as many bits as it has.
trait Differs: Copy + Ord {
    fn less(self, other: Self) -> Self;
    fn signed(self) -> i64;
    /// How far it is above another, which is not above it.
    fn above(self, least: Self) -> u64;
}

impl Differs for i32 {
    fn less(self, other: i32) -> i32 {
        self.wrapping_sub(other)
    }
    fn signed(self) -> i64 {
        self.into()
    }
    fn above(self, least: i32) -> u64 {
        u64::from(self.wrapping_sub(least) as u32)
    }
}

impl Differs for i64 {
    fn less(self, other: i64) -> i64 {
        self.wrapping_sub(other)
    }
    fn signed(self) -> i64 {
        self
    }
    fn above(self, least: i64) -> u64 {
        self.wrapping_sub(least) as u64
    }
}

fn deltas<T: Differs>(mut numbers: impl ExactSizeIterator<Item = T>, out: &mut Vec<u8>) {
    for size in [BLOCK, BLOCK / PART, numbers.len()] {
        varint(size as u64, out);
    }
    let Some(mut last) = numbers.next() else {
        return out.push(0);
    };
    zigzag(last.signed(), out);
    while numbers.len() > 0 {
        let mut block = [last; BLOCK];
        let mut held = 0;
        for (to, number) in block.iter_mut().zip(&mut numbers) {
            *to = number.less(last);
            last = number;
            held += 1;
        }
        let block = &block[..held];
        let least = *block.iter().min().expect("one at least");
        zigzag(least.signed(), out);
        let width = |part: &[T]| {
            let all = part.iter().fold(0, |all, one| all | one.above(least));
            bits(all)
        };
        let mut widths = [0; BLOCK / PART];
        for (width_of, part) in widths.iter_mut().zip(block.chunks(PART)) {
            *width_of = width(part) as u8;
        }
        out.extend(widths);
        for (width, part) in widths.into_iter().zip(block.chunks(PART)) {
            let start = out.len();
            let width = usize::from(width);
            packed(part.iter().map(|one| one.above(least)), width, out);
            // The last part is as long as the others.
            out.resize(start + PART / 8 * width, 0);
        }
    }
}

/// Adds numbers, as their bytes from the lowest.
fn fixed<const N: usize, T: Copy>(values: &[T], out: &mut Vec<u8>, bytes: impl Fn(T) -> [u8; N]) {
    let start = out.len();
    out.resize(start + N * values.len(), 0);
    let (each, _) = out[start..].as_chunks_mut();
    for (to, value) in each.iter_mut().zip(values) {
        *to = bytes(*value);
    }
}

/// Adds the first bytes of them all, then the second ones, and so on.
fn split<const N: usize, T: Copy>(values: &[T], out: &mut Vec<u8>, bytes: impl Fn(T) -> [u8; N]) {
    let start = out.len();
    out.resize(start + N * values.len(), 0);
    if values.is_empty() {
        return;
    }
    let streams = out[start..].chunks_exact_mut(values.len());
    for (byte, stream) in streams.enumerate() {
        for (to, value) in stream.iter_mut().zip(values) {
            *to = bytes(*value)[byte];
        }
    }
}

/// Where the value `at` starts among the bytes of all.
pub fn start(ends: &[usize], at: usize) -> usize {
    at.checked_sub(1).map_or(0, |before| ends[before])
}

/// How many bytes two values start with that are the same.
fn common(one: &[u8], other: &[u8]) -> usize {
    let same = one
        .iter()
        .zip(other)
        .take_while(|(one, other)| one == other);
    same.count()
}

/// Whether an encoding is for the values of a physical type.
pub fn suits(encoding: Encoding, physical: i64) -> bool {
    match encoding {
        Encoding::Plain => true,
        Encoding::Rle => physical == 0,
        Encoding::Delta => matches!(physical, 1 | 2),
        Encoding::DeltaLengths => physical == 6,
        Encoding::DeltaPrefixes => matches!(physical, 6 | 7),
        Encoding::Split => matches!(physical, 1 | 2 | 4 | 5 | 7),
    }
}

/// Adds these values in an encoding that suits them ([`suits`]). Those of a
/// fixed length take `width` bytes each.
pub fn values(
    values: &Values,
    range: Range<usize>,
    encoding: Encoding,
    width: Option<usize>,
    out: &mut Vec<u8>,
) {
    let (ends, all) = match values {
        Values::Boolean(all) => {
            let all = &all[range];
            return match encoding {
                Encoding::Rle => {
                    // Its length comes before it.
                    let start = out.len();
                    out.extend([0; 4]);
                    hybrid(all, 1, out);
                    let length = (out.len() - start - 4) as u32;
                    out[start..start + 4].copy_from_slice(&length.to_le_bytes());
                }
                _ => {
                    let start = out.len();
                    packed(all.iter().map(|one| one.wide()), 1, out);
                    out.truncate(start + all.len().div_ceil(8));
                }
            };
        }
        Values::Int32(all) => {
            let all = &all[range];
            return match encoding {
                Encoding::Delta => deltas(all.iter().copied(), out),
                Encoding::Split => split(all, out, i32::to_le_bytes),
                _ => fixed(all, out, i32::to_le_bytes),
            };
        }
        Values::Int64(all) => {
            let all = &all[range];
            return match encoding {
                Encoding::Delta => deltas(all.iter().copied(), out),
                Encoding::Split => split(all, out, i64::to_le_bytes),
                _ => fixed(all, out, i64::to_le_bytes),
            };
        }
        Values::Float(all) => {
            return match encoding {
                Encoding::Split => split(&all[range], out, f32::to_le_bytes),
                _ => fixed(&all[range], out, f32::to_le_bytes),
            };
        }
        Values::Double(all) => {
            return match encoding {
                Encoding::Split => split(&all[range], out, f64::to_le_bytes),
                _ => fixed(&all[range], out, f64::to_le_bytes),
            };
        }
        Values::Int96(all) => return fixed(&all[range], out, |bytes| bytes),
        Values::Bytes { ends, all } => (ends, &all[..]),
        Values::Text { ends, all } => (ends, all.as_bytes()),
    };
    let bytes = &all[start(ends, range.start)..start(ends, range.end)];
    let one = |at: usize| &all[start(ends, at)..ends[at]];
    let length = |at: usize| one(at).len() as i32;
    match (encoding, width) {
        (Encoding::DeltaLengths, _) => {
            deltas(range.map(length), out);
            out.extend_from_slice(bytes);
        }
        (Encoding::DeltaPrefixes, _) => {
            let first = range.start;
            let prefix = |at: usize| match at == first {
                true => 0,
                false => common(one(at - 1), one(at)) as i32,
            };
            let prefixes: Vec<i32> = range.clone().map(prefix).collect();
            deltas(prefixes.iter().copied(), out);
            let left = range.clone().zip(&prefixes);
            deltas(left.map(|(at, prefix)| length(at) - prefix), out);
            for (at, prefix) in range.zip(&prefixes) {
                out.extend_from_slice(&one(at)[*prefix as usize..]);
            }
        }
        (Encoding::Split, Some(width)) => {
            for byte in 0..width {
                out.extend(bytes[byte.min(bytes.len())..].iter().step_by(width));
            }
        }
        (_, Some(_)) => out.extend_from_slice(bytes),
        (_, None) => {
            out.reserve(bytes.len() + 4 * range.len());
            for at in range {
                out.extend_from_slice(&(length(at) as u32).to_le_bytes());
                out.extend_from_slice(one(at));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::values::{self, Delta};
    use super::*;
    use trame_testing::drawn::{Choices, drawn};

    const ALL: [Encoding; 6] = [
        Encoding::Plain,
        Encoding::Rle,
        Encoding::Delta,
        Encoding::DeltaLengths,
        Encoding::DeltaPrefixes,
        Encoding::Split,
    ];

    /// Numbers that repeat themselves here and there, of so many bits.
    fn numbers(c: &mut Choices, width: usize) -> Vec<u64> {
        let mut out = Vec::new();
        for _ in 0..c.below(6) {
            let number = |c: &mut Choices| {
                let all = u64::from_le_bytes(std::array::from_fn(|_| c.byte()));
                all.checked_shr(64 - width as u32).unwrap_or(0)
            };
            let (one, few) = (number(c), [number(c), number(c), number(c)]);
            let count = c.pick(&[1, 7, 8, 9, 40, 127, 128, 300]);
            match c.one_in(2) {
                true => out.extend(vec![one; count]),
                false => out.extend((0..count).map(|_| c.pick(&few))),
            }
        }
        out
    }

    #[test]
    fn runs_and_packed_bits_are_read_as_they_were() {
        drawn(300, 2000, |c| {
            let width = 1 + c.below(32);
            let numbers: Vec<u32> = numbers(c, width).iter().map(|one| *one as u32).collect();
            let (mut data, mut out) = (Vec::new(), Vec::new());
            hybrid(&numbers, width, &mut data);
            values::hybrid(&data, width as u32, numbers.len(), &mut out, |n| n).unwrap();
            assert_eq!(out, numbers, "{width} bits: {data:?}");
            // Packed bits, and their length, are always at hand.
            let packed = numbers.len().div_ceil(8) * width;
            assert!(data.len() <= packed + 5, "{width} bits: {numbers:?}");
        });
        // A run takes the bytes of one number and of its length.
        let mut data = Vec::new();
        hybrid(&[5u8; 1000], 3, &mut data);
        assert_eq!(data, [0xd0, 15, 5]);
        data.clear();
        hybrid::<u8>(&[], 3, &mut data);
        assert_eq!(data, [0; 0]);
    }

    /// Whatever the encoding, the values between two places are read as they
    /// were, and those of the others are not there.
    #[test]
    fn values_are_read_as_they_were() {
        drawn(400, 2000, |c| {
            let width = c.below(65);
            let numbers = numbers(c, width);
            let bytes = numbers.iter().map(|one| one.to_le_bytes());
            let fixed = c.one_in(2);
            let all = match c.below(6) {
                0 => Values::Int32(numbers.iter().map(|one| *one as i32).collect()),
                1 => Values::Int64(numbers.iter().map(|one| *one as i64).collect()),
                2 => Values::Boolean(numbers.iter().map(|one| one & 1 == 1).collect()),
                3 => Values::Float(numbers.iter().map(|one| *one as f32).collect()),
                4 => Values::Double(numbers.iter().map(|one| *one as f64).collect()),
                _ if fixed => Values::bytes(bytes),
                // Nothing at all, for some of them.
                _ => Values::bytes(bytes.map(|bytes| bytes[..bytes[0] as usize % 9].to_vec())),
            };
            let (physical, of) = match &all {
                Values::Boolean(_) => (0, None),
                Values::Int32(_) => (1, None),
                Values::Int64(_) => (2, None),
                Values::Float(_) => (4, None),
                Values::Double(_) => (5, None),
                _ if fixed => (7, Some(8)),
                _ => (6, None),
            };
            let suited = ALL.into_iter();
            let suited: Vec<Encoding> = suited.filter(|one| suits(*one, physical)).collect();
            let encoding = c.pick(&suited);
            let from = c.below(numbers.len() + 1);
            let range = from..from + c.below(numbers.len() - from + 1);
            let mut data = vec![];
            values(&all, range.clone(), encoding, of, &mut data);
            let mut expected = Values::none(physical).unwrap();
            expected.copy(&all, range.clone());
            let mut read = Values::none(physical).unwrap();
            let count = range.len();
            match (encoding, &mut read) {
                // The reader asks for none of them.
                _ if count == 0 => {}
                (Encoding::Rle, Values::Boolean(out)) => {
                    let (length, data) = data.split_first_chunk().unwrap();
                    assert_eq!(u32::from_le_bytes(*length) as usize, data.len());
                    values::hybrid(data, 1, count, out, |one| one == 1).unwrap();
                }
                (Encoding::Split, read) => read.split(&data, count, of).unwrap(),
                (Encoding::Plain | Encoding::Rle, read) => read.plain(&data, count, of).unwrap(),
                (encoding, read) => {
                    let how = match encoding {
                        Encoding::Delta => Delta::Numbers,
                        Encoding::DeltaLengths => Delta::Lengths,
                        _ => Delta::Prefixes,
                    };
                    read.delta(how, &data, count, of).unwrap();
                }
            }
            assert_eq!(read, expected, "{encoding:?} {range:?} of {all:?}");
        });
    }

    #[test]
    fn an_encoding_is_for_some_types() {
        let of = |encoding| (0..8).filter(move |physical| suits(encoding, *physical));
        let all = ALL.map(|encoding| of(encoding).collect::<Vec<i64>>());
        let expected: [&[i64]; 6] = [
            &[0, 1, 2, 3, 4, 5, 6, 7],
            &[0],
            &[1, 2],
            &[6],
            &[6, 7],
            &[1, 2, 4, 5, 7],
        ];
        assert_eq!(all, expected);
    }
}
