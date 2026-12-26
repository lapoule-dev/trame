//! The values of a column, as they stand in memory.

use std::ops::Range;

use super::Error;
use super::encode::start;
use super::thrift::bad;

/// The most bytes that the values of a chunk may be, all together: a few
/// bytes of indices can stand for a long value many times.
const MOST_BYTES: usize = 1 << 30;

/// The values that are there, one after the other, by their physical type.
/// Those of any length stand end to end in `all`; `ends` says where each
/// ends.
#[derive(Clone, Debug, PartialEq)]
pub enum Values {
    Boolean(Vec<bool>),
    Int32(Vec<i32>),
    Int64(Vec<i64>),
    Int96(Vec<[u8; 12]>),
    Float(Vec<f32>),
    Double(Vec<f64>),
    /// Bytes of any length, and those of a fixed one.
    Bytes {
        ends: Vec<usize>,
        all: Vec<u8>,
    },
    /// Bytes that the schema says are text.
    Text {
        ends: Vec<usize>,
        all: String,
    },
}

/// One value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value<'a> {
    Null,
    Boolean(bool),
    Int32(i32),
    Int64(i64),
    Int96(&'a [u8; 12]),
    Float(f32),
    Double(f64),
    Bytes(&'a [u8]),
    Text(&'a str),
}

pub fn short() -> Error {
    bad("a page too short for what it says")
}

/// Where the value `at` stands.
fn place(ends: &[usize], at: usize) -> Option<std::ops::Range<usize>> {
    let start = at.checked_sub(1).map_or(0, |before| ends[before]);
    Some(start..*ends.get(at)?)
}

impl Values {
    /// Texts, one after the other.
    pub fn text<T: AsRef<str>>(texts: impl IntoIterator<Item = T>) -> Values {
        let (mut ends, mut all) = (Vec::new(), String::new());
        for text in texts {
            all.push_str(text.as_ref());
            ends.push(all.len());
        }
        Values::Text { ends, all }
    }

    /// Bytes, one value after the other.
    pub fn bytes<T: AsRef<[u8]>>(values: impl IntoIterator<Item = T>) -> Values {
        let (mut ends, mut all) = (Vec::new(), Vec::new());
        for value in values {
            all.extend_from_slice(value.as_ref());
            ends.push(all.len());
        }
        Values::Bytes { ends, all }
    }

    /// The name of their type.
    pub fn name(&self) -> &'static str {
        match self {
            Values::Boolean(_) => "BOOLEAN",
            Values::Int32(_) => "INT32",
            Values::Int64(_) => "INT64",
            Values::Int96(_) => "INT96",
            Values::Float(_) => "FLOAT",
            Values::Double(_) => "DOUBLE",
            Values::Bytes { .. } => "bytes",
            Values::Text { .. } => "text",
        }
    }

    /// No value yet, of this physical type.
    pub fn none(physical: i64) -> Result<Values, Error> {
        Ok(match physical {
            0 => Values::Boolean(Vec::new()),
            1 => Values::Int32(Vec::new()),
            2 => Values::Int64(Vec::new()),
            3 => Values::Int96(Vec::new()),
            4 => Values::Float(Vec::new()),
            5 => Values::Double(Vec::new()),
            6 | 7 => Values::Bytes {
                ends: Vec::new(),
                all: Vec::new(),
            },
            other => return Err(bad(format!("refused: the physical type {other}"))),
        })
    }

    pub fn len(&self) -> usize {
        match self {
            Values::Boolean(all) => all.len(),
            Values::Int32(all) => all.len(),
            Values::Int64(all) => all.len(),
            Values::Int96(all) => all.len(),
            Values::Float(all) => all.len(),
            Values::Double(all) => all.len(),
            Values::Bytes { ends, .. } | Values::Text { ends, .. } => ends.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, at: usize) -> Option<Value<'_>> {
        Some(match self {
            Values::Boolean(all) => Value::Boolean(*all.get(at)?),
            Values::Int32(all) => Value::Int32(*all.get(at)?),
            Values::Int64(all) => Value::Int64(*all.get(at)?),
            Values::Int96(all) => Value::Int96(all.get(at)?),
            Values::Float(all) => Value::Float(*all.get(at)?),
            Values::Double(all) => Value::Double(*all.get(at)?),
            Values::Bytes { ends, all } => Value::Bytes(&all[place(ends, at)?]),
            Values::Text { ends, all } => Value::Text(&all[place(ends, at)?]),
        })
    }

    /// Adds `count` values written one after the other (PLAIN), of `width`
    /// bytes each if that is said.
    pub fn plain(
        &mut self,
        mut data: &[u8],
        count: usize,
        width: Option<usize>,
    ) -> Result<(), Error> {
        fn fixed<const N: usize, T>(
            out: &mut Vec<T>,
            data: &[u8],
            count: usize,
            value: impl Fn([u8; N]) -> T,
        ) -> Result<(), Error> {
            let values = data.as_chunks().0.get(..count).ok_or_else(short)?;
            out.extend(values.iter().map(|bytes| value(*bytes)));
            Ok(())
        }
        match self {
            Values::Boolean(out) => packed(data, 1, count, out, |bit| bit == 1),
            Values::Int32(out) => fixed(out, data, count, i32::from_le_bytes),
            Values::Int64(out) => fixed(out, data, count, i64::from_le_bytes),
            Values::Int96(out) => fixed(out, data, count, |bytes| bytes),
            Values::Float(out) => fixed(out, data, count, f32::from_le_bytes),
            Values::Double(out) => fixed(out, data, count, f64::from_le_bytes),
            Values::Bytes { ends, all } => {
                for _ in 0..count {
                    let length = match width {
                        Some(width) => width,
                        None => {
                            let (length, rest) = data.split_first_chunk().ok_or_else(short)?;
                            data = rest;
                            u32::from_le_bytes(*length) as usize
                        }
                    };
                    let (value, rest) = data.split_at_checked(length).ok_or_else(short)?;
                    data = rest;
                    all.extend_from_slice(value);
                    ends.push(all.len());
                }
                bounded(all.len())
            }
            Values::Text { .. } => unreachable!("text is made of bytes, at the end"),
        }
    }

    /// Adds `count` values, one or more, written as what differs from one to
    /// the next.
    pub fn delta(
        &mut self,
        how: Delta,
        data: &[u8],
        count: usize,
        width: Option<usize>,
    ) -> Result<(), Error> {
        fn lengths(data: &[u8], count: usize) -> Result<(Vec<usize>, &[u8]), Error> {
            let mut lengths = Vec::new();
            let length = |number| usize::try_from(number).unwrap_or(usize::MAX);
            let data = deltas(data, count, &mut lengths, length)?;
            Ok((lengths, data))
        }
        match (self, how) {
            // The numbers wrap around: the low half is the same whatever the
            // size they are computed in.
            (Values::Int32(out), Delta::Numbers) => {
                deltas(data, count, out, |number| number as i32)?;
            }
            (Values::Int64(out), Delta::Numbers) => {
                deltas(data, count, out, |number| number)?;
            }
            (Values::Bytes { ends, all }, Delta::Lengths) => {
                let (lengths, mut data) = lengths(data, count)?;
                for length in lengths {
                    let (value, rest) = data.split_at_checked(length).ok_or_else(short)?;
                    data = rest;
                    all.extend_from_slice(value);
                    ends.push(all.len());
                }
                bounded(all.len())?;
            }
            // Each keeps so many bytes of the one before, then has its own.
            (Values::Bytes { ends, all }, Delta::Prefixes) => {
                let (prefixes, data) = lengths(data, count)?;
                let (lengths, mut data) = lengths(data, count)?;
                // Known before anything is copied.
                let more = prefixes.iter().chain(&lengths);
                bounded(more.fold(all.len(), |all, more| all.saturating_add(*more)))?;
                let mut before = all.len();
                for (prefix, length) in prefixes.into_iter().zip(lengths) {
                    let start = all.len();
                    if prefix > start - before {
                        return Err(bad("a prefix longer than the value before"));
                    }
                    let (value, rest) = data.split_at_checked(length).ok_or_else(short)?;
                    data = rest;
                    if width.is_some_and(|width| width != prefix + length) {
                        return Err(bad("bytes of another length than the schema says"));
                    }
                    all.extend_from_within(before..before + prefix);
                    all.extend_from_slice(value);
                    ends.push(all.len());
                    before = start;
                }
            }
            _ => return Err(other_type()),
        }
        Ok(())
    }

    /// Adds `count` values whose first bytes come first, then the second
    /// ones (BYTE_STREAM_SPLIT).
    pub fn split(&mut self, data: &[u8], count: usize, width: Option<usize>) -> Result<(), Error> {
        fn fixed<const N: usize, T>(
            out: &mut Vec<T>,
            data: &[u8],
            count: usize,
            value: impl Fn([u8; N]) -> T,
        ) -> Result<(), Error> {
            let data = data.get(..count.saturating_mul(N)).ok_or_else(short)?;
            let of = |at: usize| std::array::from_fn(|byte| data[byte * count + at]);
            out.extend((0..count).map(|at| value(of(at))));
            Ok(())
        }
        match (self, width) {
            (Values::Int32(out), _) => fixed(out, data, count, i32::from_le_bytes),
            (Values::Int64(out), _) => fixed(out, data, count, i64::from_le_bytes),
            (Values::Float(out), _) => fixed(out, data, count, f32::from_le_bytes),
            (Values::Double(out), _) => fixed(out, data, count, f64::from_le_bytes),
            (Values::Bytes { ends, all }, Some(width)) => {
                let data = data.get(..count.saturating_mul(width)).ok_or_else(short)?;
                for at in 0..count {
                    all.extend(data[at..].iter().step_by(count));
                    ends.push(all.len());
                }
                bounded(all.len())
            }
            _ => Err(other_type()),
        }
    }

    /// Adds the values of a dictionary that stand at these places.
    pub fn picked(&mut self, dictionary: &Values, places: &[u32]) -> Result<(), Error> {
        let most = places.iter().copied().max();
        if most.is_some_and(|most| most as usize >= dictionary.len()) {
            return Err(bad("an index past the dictionary"));
        }
        fn pick<T: Copy>(out: &mut Vec<T>, from: &[T], places: &[u32]) {
            out.extend(places.iter().map(|at| from[*at as usize]));
        }
        match (self, dictionary) {
            (Values::Boolean(out), Values::Boolean(from)) => pick(out, from, places),
            (Values::Int32(out), Values::Int32(from)) => pick(out, from, places),
            (Values::Int64(out), Values::Int64(from)) => pick(out, from, places),
            (Values::Int96(out), Values::Int96(from)) => pick(out, from, places),
            (Values::Float(out), Values::Float(from)) => pick(out, from, places),
            (Values::Double(out), Values::Double(from)) => pick(out, from, places),
            (Values::Bytes { ends, all }, Values::Bytes { ends: e, all: from }) => {
                let place = |at: &u32| place(e, *at as usize).unwrap_or(0..0);
                let more = places.iter().map(|at| place(at).len());
                // Known before anything is copied.
                bounded(more.fold(all.len(), usize::saturating_add))?;
                for at in places {
                    all.extend_from_slice(&from[place(at)]);
                    ends.push(all.len());
                }
            }
            _ => return Err(bad("a dictionary of another type than its column")),
        }
        Ok(())
    }

    /// Adds these values of others of the same type.
    pub fn copy(&mut self, from: &Values, range: Range<usize>) {
        fn end_to_end(
            ends: &mut Vec<usize>,
            held: usize,
            from: &[usize],
            range: Range<usize>,
        ) -> Range<usize> {
            let bytes = start(from, range.start)..start(from, range.end);
            ends.extend(from[range].iter().map(|end| end - bytes.start + held));
            bytes
        }
        match (self, from) {
            (Values::Boolean(all), Values::Boolean(from)) => all.extend_from_slice(&from[range]),
            (Values::Int32(all), Values::Int32(from)) => all.extend_from_slice(&from[range]),
            (Values::Int64(all), Values::Int64(from)) => all.extend_from_slice(&from[range]),
            (Values::Int96(all), Values::Int96(from)) => all.extend_from_slice(&from[range]),
            (Values::Float(all), Values::Float(from)) => all.extend_from_slice(&from[range]),
            (Values::Double(all), Values::Double(from)) => all.extend_from_slice(&from[range]),
            (Values::Bytes { ends, all }, Values::Bytes { ends: e, all: from }) => {
                let bytes = end_to_end(ends, all.len(), e, range);
                all.extend_from_slice(&from[bytes]);
            }
            (Values::Text { ends, all }, Values::Text { ends: e, all: from }) => {
                let bytes = end_to_end(ends, all.len(), e, range);
                all.push_str(&from[bytes]);
            }
            _ => {}
        }
    }

    /// Whether these are the same values, to the bit: what is no number is
    /// the same as itself.
    pub fn same(&self, other: &Values) -> bool {
        match (self, other) {
            (Values::Float(one), Values::Float(other)) => {
                one.len() == other.len()
                    && one
                        .iter()
                        .zip(other)
                        .all(|(one, other)| one.to_bits() == other.to_bits())
            }
            (Values::Double(one), Values::Double(other)) => {
                one.len() == other.len()
                    && one
                        .iter()
                        .zip(other)
                        .all(|(one, other)| one.to_bits() == other.to_bits())
            }
            (one, other) => one == other,
        }
    }

    /// The same bytes, as text.
    pub fn into_text(self) -> Result<Values, Error> {
        let not = || bad("a string that is not UTF-8");
        match self {
            Values::Bytes { ends, all } => {
                let all = String::from_utf8(all).map_err(|_| not())?;
                // Text as a whole, and cut nowhere within a character.
                match ends.iter().all(|end| all.is_char_boundary(*end)) {
                    true => Ok(Values::Text { ends, all }),
                    false => Err(not()),
                }
            }
            other => Ok(other),
        }
    }
}

fn other_type() -> Error {
    bad("an encoding that is not for the type of its column")
}

/// What is written as differences.
#[derive(Clone, Copy, Debug)]
pub enum Delta {
    /// Numbers (DELTA_BINARY_PACKED).
    Numbers,
    /// The lengths of values that stand end to end after them
    /// (DELTA_LENGTH_BYTE_ARRAY).
    Lengths,
    /// How much of the value before each one starts with, then the rest of
    /// each as above (DELTA_BYTE_ARRAY).
    Prefixes,
}

/// A number in groups of seven bits, the lowest first, of which the last
/// starts at bit `most` or before.
fn varint(data: &mut &[u8], most: u32) -> Result<u64, Error> {
    let mut number = 0;
    for shift in (0..=most).step_by(7) {
        let (&byte, rest) = data.split_first().ok_or_else(short)?;
        *data = rest;
        number |= u64::from(byte & 127) << shift;
        if byte < 128 {
            return Ok(number);
        }
    }
    Err(bad("a number too long"))
}

/// Adds what `each` makes of `count` numbers, one or more, written as what
/// differs from one to the next (DELTA_BINARY_PACKED). Gives what comes
/// after.
///
/// They are in blocks: the least of its differences, then what each has
/// above it, packed in parts that have each their own width.
fn deltas<'a, T>(
    mut data: &'a [u8],
    count: usize,
    out: &mut Vec<T>,
    mut each: impl FnMut(i64) -> T,
) -> Result<&'a [u8], Error> {
    let zigzag = |number: u64| (number >> 1) as i64 ^ -((number & 1) as i64);
    let mut size = || Ok(usize::try_from(varint(&mut data, 63)?).unwrap_or(usize::MAX));
    let (block, parts, there): (usize, usize, usize) = (size()?, size()?, size()?);
    if there != count {
        return Err(bad("another number of values than the page says"));
    }
    let of_part = block.checked_div(parts).unwrap_or(0);
    if of_part == 0 || of_part % 8 != 0 || of_part * parts != block {
        return Err(bad("blocks of a size that cannot be"));
    }
    let mut last = zigzag(varint(&mut data, 63)?);
    out.push(each(last));
    let mut left = count - 1;
    while left > 0 {
        let least = zigzag(varint(&mut data, 63)?);
        let (widths, rest) = data.split_at_checked(parts).ok_or_else(short)?;
        data = rest;
        for width in widths.iter().map(|width| usize::from(*width)) {
            // The parts that nothing needs are not there.
            if left == 0 {
                break;
            }
            if width > 64 {
                return Err(bad("numbers of more than 64 bits"));
            }
            let size = (of_part / 8).saturating_mul(width);
            let (part, rest) = data.split_at_checked(size).ok_or_else(short)?;
            data = rest;
            let values = of_part.min(left);
            wide(part, width, values, |above| {
                last = last.wrapping_add(least).wrapping_add(above as i64);
                out.push(each(last));
            });
            left -= values;
        }
    }
    Ok(data)
}

/// Gives `each` `count` numbers of `width` bits, at most 64, packed with the
/// lowest bits first. They are all there.
fn wide(data: &[u8], width: usize, count: usize, mut each: impl FnMut(u64)) {
    let mask = ((1u128 << width) - 1) as u64;
    // Eight bytes hold the bits of a number wherever it starts in the first
    // one, up to this width.
    let narrow = width <= 57;
    for at in 0..count {
        let bit = at * width;
        let from = &data[bit / 8..];
        let word = match from.first_chunk() {
            Some(word) if narrow => u64::from_le_bytes(*word) >> (bit % 8),
            _ => {
                let all = from.iter().take(16).rev();
                let all = all.fold(0, |all, byte| all << 8 | u128::from(*byte));
                (all >> (bit % 8)) as u64
            }
        };
        each(word & mask);
    }
}

fn bounded(bytes: usize) -> Result<(), Error> {
    match bytes <= MOST_BYTES {
        true => Ok(()),
        false => Err(bad("refused: a chunk of too many bytes")),
    }
}

/// Adds what `each` makes of `count` numbers of `width` bits, at most 32,
/// packed with the lowest bits first.
fn packed<T>(
    data: &[u8],
    width: usize,
    count: usize,
    out: &mut Vec<T>,
    mut each: impl FnMut(u32) -> T,
) -> Result<(), Error> {
    if count.saturating_mul(width) > data.len().saturating_mul(8) {
        return Err(short());
    }
    let mask = (1u64 << width) - 1;
    out.extend((0..count).map(|at| {
        let bit = at * width;
        let from = &data[bit / 8..];
        let word = match from.first_chunk() {
            Some(word) => u64::from_le_bytes(*word),
            None => from.iter().rev().fold(0, |all, b| all << 8 | u64::from(*b)),
        };
        each((word >> (bit % 8) & mask) as u32)
    }));
    Ok(())
}

/// Adds what `each` makes of `count` numbers of `width` bits, written in the
/// hybrid of runs and of packed bits.
pub fn hybrid<T: Copy>(
    mut data: &[u8],
    width: u32,
    mut count: usize,
    out: &mut Vec<T>,
    mut each: impl FnMut(u32) -> T,
) -> Result<(), Error> {
    if width > 32 {
        return Err(bad("numbers of more than 32 bits"));
    }
    let width = width as usize;
    while count > 0 {
        let header = varint(&mut data, 28)?;
        let number = (header >> 1) as usize;
        // A run repeats one value, on the bytes its width needs; packed bits
        // are by groups of 8 values.
        let (size, values) = match header & 1 {
            0 => (width.div_ceil(8), number.min(count)),
            _ => (
                number.saturating_mul(width),
                number.saturating_mul(8).min(count),
            ),
        };
        let (bytes, rest) = data.split_at_checked(size).ok_or_else(short)?;
        data = rest;
        if header & 1 == 0 {
            let value = bytes
                .iter()
                .rev()
                .fold(0, |all, b| all << 8 | u32::from(*b));
            out.resize(out.len() + values, each(value));
        } else {
            packed(bytes, width, values, out, &mut each)?;
        }
        count -= values;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use trame_testing::drawn::drawn;

    /// `numbers` of `width` bits in packed bits, zeros after them up to a
    /// whole group of 8.
    fn pack(numbers: &[u32], width: usize) -> Vec<u8> {
        let mut out = vec![0; numbers.len().div_ceil(8) * width];
        for (at, number) in numbers.iter().enumerate() {
            for bit in 0..width {
                let to = at * width + bit;
                out[to / 8] |= ((number >> bit & 1) as u8) << (to % 8);
            }
        }
        out
    }

    fn varint(mut number: usize, out: &mut Vec<u8>) {
        while number > 127 {
            out.push(number as u8 | 128);
            number >>= 7;
        }
        out.push(number as u8);
    }

    #[test]
    fn runs_and_packed_bits_are_read_whatever_their_width() {
        drawn(300, 400, |c| {
            let width = c.below(33);
            let mask = ((1u64 << width) - 1) as u32;
            let (mut data, mut numbers) = (Vec::new(), Vec::new());
            for _ in 0..c.below(5) {
                let mut number =
                    || u32::from_le_bytes([c.byte(), c.byte(), c.byte(), c.byte()]) & mask;
                let one = number();
                let groups = [one, number(), number()].map(|n| [n, one, n, 0, mask, n, one, n]);
                if c.one_in(2) {
                    let times = c.below(300);
                    varint(times << 1, &mut data);
                    data.extend(&one.to_le_bytes()[..width.div_ceil(8)]);
                    numbers.extend(std::iter::repeat_n(one, times));
                } else {
                    let groups = &groups.as_flattened()[..8 * c.below(4)];
                    varint((groups.len() / 8) << 1 | 1, &mut data);
                    data.extend(pack(groups, width));
                    numbers.extend(groups);
                }
            }
            // The last group may hold more than is asked for.
            numbers.truncate(numbers.len() - c.below(8).min(numbers.len()));
            let mut out = vec![7];
            hybrid(&data, width as u32, numbers.len(), &mut out, |n| n).unwrap();
            assert_eq!(out[1..], numbers, "{width} bits, {data:?}");
            let more = numbers.len() + 8;
            assert!(hybrid(&data, width as u32, more, &mut out, |n| n).is_err());
        });
    }

    /// `numbers` as DELTA_BINARY_PACKED, in blocks of `parts` parts of 32.
    fn differences(numbers: &[i64], parts: usize) -> Vec<u8> {
        fn long(mut number: u64, out: &mut Vec<u8>) {
            while number > 127 {
                out.push(number as u8 | 128);
                number >>= 7;
            }
            out.push(number as u8);
        }
        let zigzag = |number: i64| (number << 1 ^ number >> 63) as u64;
        let mut out = Vec::new();
        for size in [32 * parts, parts, numbers.len()] {
            long(size as u64, &mut out);
        }
        long(zigzag(numbers[0]), &mut out);
        let above: Vec<i64> = numbers
            .windows(2)
            .map(|two| two[1].wrapping_sub(two[0]))
            .collect();
        for block in above.chunks(32 * parts) {
            let least = *block.iter().min().unwrap();
            long(zigzag(least), &mut out);
            let block: Vec<u64> = block
                .iter()
                .map(|one| one.wrapping_sub(least) as u64)
                .collect();
            let width =
                |part: &[u64]| 64 - part.iter().fold(0, |all, one| all | one).leading_zeros();
            let widths: Vec<u32> = block.chunks(32).map(width).collect();
            out.extend((0..parts).map(|part| widths.get(part).map_or(0, |width| *width as u8)));
            for (part, width) in block.chunks(32).zip(widths) {
                let mut bits = vec![0; 4 * width as usize];
                for (at, number) in part.iter().enumerate() {
                    for bit in (0..width).filter(|bit| number >> bit & 1 == 1) {
                        let to = at * width as usize + bit as usize;
                        bits[to / 8] |= 1 << (to % 8);
                    }
                }
                out.extend(bits);
            }
        }
        out
    }

    #[test]
    fn differences_are_read_whatever_their_width() {
        drawn(300, 400, |c| {
            let shift = c.below(64);
            let mut number = || i64::from_le_bytes(std::array::from_fn(|_| c.byte())) >> shift;
            let few: Vec<i64> = (0..9).map(|_| number()).collect();
            let count = 1 + c.pick(&[0, 1, 31, 32, 33, 128, 300]);
            let numbers: Vec<i64> = (0..count).map(|_| c.pick(&few)).collect();
            let mut data = differences(&numbers, 1 + c.below(4));
            let end = data.len();
            data.extend(b"weft");
            let mut out = vec![7];
            let rest = deltas(&data, count, &mut out, |number| number);
            assert_eq!(rest, Ok(&b"weft"[..]));
            assert_eq!(out[1..], numbers);
            for count in [count + 1, count + 32] {
                assert!(deltas(&data, count, &mut out, |number| number).is_err());
            }
            let cut = &data[..c.below(end)];
            assert_eq!(deltas(cut, count, &mut out, |number| number), Err(short()));
            // The numbers of 32 bits are the low half of these.
            let mut low = Values::none(1).unwrap();
            low.delta(Delta::Numbers, &data, count, None).unwrap();
            let expected = numbers.iter().map(|number| *number as i32).collect();
            assert_eq!(low, Values::Int32(expected));
        });
    }

    #[test]
    fn differences_that_say_what_cannot_be_are_an_error() {
        let mut out = Vec::new();
        for (data, why) in [
            (&[32, 0, 2, 0][..], "blocks of a size that cannot be"),
            (&[33, 1, 2, 0], "blocks of a size that cannot be"),
            (&[4, 1, 2, 0], "blocks of a size that cannot be"),
            (&[65, 2, 2, 0], "blocks of a size that cannot be"),
            (
                &[32, 1, 3, 0],
                "another number of values than the page says",
            ),
            (&[32, 1, 2, 0, 0, 65], "numbers of more than 64 bits"),
            (&[0x80; 11], "a number too long"),
        ] {
            let read = deltas(data, 2, &mut out, |number| number);
            assert_eq!(read.map(|_| ()), Err(bad(why)), "{data:?}");
        }
        // So many parts of so many numbers of no bit.
        let huge = [vec![0xff; 9], vec![1], vec![1, 2, 0, 0, 0]].concat();
        assert!(deltas(&huge, 2, &mut out, |number| number).is_err());
    }

    #[test]
    fn prefixes_are_of_the_value_before_in_the_same_page() {
        let page = |prefixes: &[i64], lengths: &[i64], rest: &[u8]| {
            [
                differences(prefixes, 1),
                differences(lengths, 1),
                rest.to_vec(),
            ]
            .concat()
        };
        let mut values = Values::none(6).unwrap();
        let mut read = |page: &[u8], count, width| {
            let read = values.delta(Delta::Prefixes, page, count, width);
            read.map(|()| {
                (0..values.len())
                    .filter_map(|at| match values.get(at)? {
                        Value::Bytes(value) => Some(String::from_utf8(value.to_vec()).unwrap()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
        };
        let first = page(&[0, 3, 0], &[4, 1, 0], b"wefts");
        assert_eq!(read(&first, 3, None).unwrap(), ["weft", "wefs", ""]);
        let longer = Err(bad("a prefix longer than the value before"));
        assert_eq!(read(&page(&[1], &[1], b"a"), 1, None), longer);
        assert_eq!(read(&page(&[0, 2], &[1, 1], b"ab"), 2, None), longer);
        let many = Err(bad("refused: a chunk of too many bytes"));
        assert_eq!(read(&page(&[-1], &[1], b"a"), 1, None), many);
        let width = Err(bad("bytes of another length than the schema says"));
        assert_eq!(read(&page(&[0, 1], &[2, 2], b"abcd"), 2, Some(2)), width);
        assert_eq!(read(&page(&[0], &[2], b"a"), 1, None), Err(short()));
    }

    #[test]
    fn prefixes_give_no_more_than_the_bound() {
        let (long, times) = (1 << 20, MOST_BYTES >> 20);
        let prefixes: Vec<i64> = (0..=times as i64).map(|at| at.min(1) * long).collect();
        let lengths: Vec<i64> = prefixes.iter().map(|prefix| long - prefix).collect();
        let mut page = [differences(&prefixes, 1), differences(&lengths, 1)].concat();
        page.resize(page.len() + long as usize, b'x');
        let mut values = Values::none(6).unwrap();
        let error = values
            .delta(Delta::Prefixes, &page, times + 1, None)
            .unwrap_err();
        assert_eq!(error.0, "refused: a chunk of too many bytes");
        assert!(values.is_empty());
    }

    #[test]
    fn an_encoding_of_another_type_is_an_error() {
        for (physical, how) in [
            (5, Delta::Numbers),
            (6, Delta::Numbers),
            (1, Delta::Lengths),
            (2, Delta::Prefixes),
        ] {
            let mut values = Values::none(physical).unwrap();
            let read = values.delta(how, &differences(&[1], 1), 1, None);
            assert_eq!(read, Err(other_type()), "{physical} {how:?}");
        }
        for physical in [0, 3, 6] {
            let mut values = Values::none(physical).unwrap();
            assert_eq!(values.split(&[0; 16], 1, None), Err(other_type()));
        }
        let mut values = Values::none(1).unwrap();
        assert_eq!(values.split(&[0; 7], 2, None), Err(short()));
    }

    #[test]
    fn a_dictionary_gives_no_more_than_the_bound() {
        let mut dictionary = Values::none(6).unwrap();
        let long = 1 << 20;
        let mut value = (long as u32).to_le_bytes().to_vec();
        value.resize(4 + long, b'x');
        dictionary.plain(&value, 1, None).unwrap();
        let mut values = Values::none(6).unwrap();
        values.picked(&dictionary, &[0, 0]).unwrap();
        assert_eq!(values.len(), 2);
        let places = vec![0; MOST_BYTES / long - 1];
        let error = values.picked(&dictionary, &places).unwrap_err();
        assert_eq!(error.0, "refused: a chunk of too many bytes");
        // Known before anything was copied.
        assert_eq!(values.len(), 2);
        let error = values.picked(&dictionary, &[0, 1]).unwrap_err();
        assert_eq!(error.0, "an index past the dictionary");
    }

    #[test]
    fn values_that_are_not_all_there_are_an_error() {
        for (physical, width, data, count) in [
            (0, None, &[0xff][..], 9),
            (1, None, &[0; 7], 2),
            (3, None, &[0; 11], 1),
            (6, None, &[1, 0, 0, 0], 1),
            (6, None, &[1, 0, 0], 1),
            (7, Some(3), &[0; 5], 2),
        ] {
            let read = |count| Values::none(physical).unwrap().plain(data, count, width);
            assert_eq!(read(count), Err(short()), "{physical}");
            assert_eq!(read(count - 1), Ok(()), "{physical}");
        }
    }

    /// Two values that make a character together are no text apart.
    #[test]
    fn text_is_checked_value_by_value() {
        let text = |all: &[u8], ends: &[usize]| {
            let (all, ends) = (all.to_vec(), ends.to_vec());
            Values::Bytes { ends, all }.into_text()
        };
        let whole = text("a\u{e9}".as_bytes(), &[1, 3]).unwrap();
        assert_eq!(whole.get(1), Some(Value::Text("\u{e9}")));
        assert!(text("a\u{e9}".as_bytes(), &[2, 3]).is_err());
        assert!(text(&[0xe9], &[1]).is_err());
    }
}
