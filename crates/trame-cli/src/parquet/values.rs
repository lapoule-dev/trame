//! The values of a column, as they stand in memory.

use super::Error;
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
        let mut header = 0u64;
        for shift in (0..).step_by(7) {
            let (&byte, rest) = data.split_first().ok_or_else(short)?;
            data = rest;
            if shift > 28 {
                return Err(bad("a run too long"));
            }
            header |= u64::from(byte & 127) << shift;
            if byte < 128 {
                break;
            }
        }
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
