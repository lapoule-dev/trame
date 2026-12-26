//! The different values of a column, and where each value stands among them.

use super::encode::{bits, start};
use super::values::Values;

/// No value yet.
const FREE: u32 = u32::MAX;

/// Numbers are spread by this one, made of the bits of the golden ratio.
const SPREAD: u64 = 0x9e37_79b9_7f4a_7c15;

/// The different values of a column, in the order in which they come.
pub struct Dictionary {
    pub values: Values,
    /// Those of the values of the column, from the first on. They are not
    /// all there when the dictionary became too large.
    pub places: Vec<u32>,
}

/// Where each of the values met stands, by a number made of it.
struct Slots {
    slots: Vec<u32>,
    /// How far down that number has to go to be the place of a slot.
    shift: u32,
}

impl Slots {
    fn new() -> Slots {
        Slots {
            slots: vec![FREE; 1 << 10],
            shift: 64 - 10,
        }
    }

    /// The slot of a value, whose number is `hash`: the one where it stands,
    /// or a free one. `is` says whether it is the value of a place.
    fn find(&self, hash: u64, is: impl Fn(usize) -> bool) -> usize {
        let mut slot = (hash >> self.shift) as usize;
        loop {
            match self.slots[slot] {
                FREE => return slot,
                place if is(place as usize) => return slot,
                _ => slot = (slot + 1) & (self.slots.len() - 1),
            }
        }
    }

    /// Takes a free slot. Twice as many are made when half of them are taken.
    fn take(&mut self, slot: usize, count: usize, hash: impl Fn(usize) -> u64) {
        self.slots[slot] = count as u32;
        if 2 * (count + 1) < self.slots.len() {
            return;
        }
        self.slots = vec![FREE; 2 * self.slots.len()];
        self.shift -= 1;
        for place in 0..=count {
            let slot = self.find(hash(place), |_| false);
            self.slots[slot] = place as u32;
        }
    }
}

/// When to stop.
struct Limits {
    /// The most bytes that the values of a dictionary take as they are
    /// written.
    most: usize,
    /// Whether it is only worth it when it is shorter.
    shorter: bool,
    count: usize,
}

impl Limits {
    /// Whether what comes of `count` values of the column, which would take
    /// `plain` bytes, is no shorter. It is looked at once a quarter of them are
    /// there, and at the end.
    fn longer(&self, count: usize, different: usize, held: usize, plain: usize) -> bool {
        if !self.shorter {
            return false;
        }
        if count != self.count.div_ceil(4) && count != self.count {
            return false;
        }
        let places = count * bits(different.max(2) as u64 - 1) / 8;
        held + places >= plain
    }
}

/// Gives each of these numbers its place among the different ones.
fn numbers<T: Copy>(
    all: &[T],
    limits: &Limits,
    word: impl Fn(T) -> u64,
) -> Option<(Vec<T>, Vec<u32>)> {
    let hash = |word: u64| word.wrapping_mul(SPREAD);
    let (mut slots, mut places) = (Slots::new(), Vec::with_capacity(all.len()));
    let mut kept: Vec<T> = Vec::new();
    for value in all {
        let one = word(*value);
        let slot = slots.find(hash(one), |place| word(kept[place]) == one);
        let mut place = slots.slots[slot];
        if place == FREE {
            if (kept.len() + 1) * size_of::<T>() > limits.most {
                break;
            }
            place = kept.len() as u32;
            kept.push(*value);
            slots.take(slot, kept.len() - 1, |place| hash(word(kept[place])));
        }
        places.push(place);
        let (held, plain) = (size_of_val(&kept[..]), places.len() * size_of::<T>());
        if limits.longer(places.len(), kept.len(), held, plain) {
            return None;
        }
    }
    Some((kept, places))
}

/// A number made of bytes, eight at a time.
fn mixed(bytes: &[u8]) -> u64 {
    let mix = |all: u64, word: u64| {
        let wide = u128::from(all ^ word) * u128::from(SPREAD);
        wide as u64 ^ (wide >> 64) as u64
    };
    let (words, last) = bytes.as_chunks();
    let all = words.iter().fold(bytes.len() as u64, |all, word| {
        mix(all, u64::from_le_bytes(*word))
    });
    let last = last
        .iter()
        .fold(0, |word, byte| word << 8 | u64::from(*byte));
    mix(all, last).wrapping_mul(SPREAD)
}

/// The same for bytes. `prefix` is how many more each takes when written.
fn slices(
    ends: &[usize],
    all: &[u8],
    limits: &Limits,
    prefix: usize,
) -> Option<(Vec<usize>, Vec<u8>, Vec<u32>)> {
    let (mut slots, mut places) = (Slots::new(), Vec::with_capacity(ends.len()));
    let (mut kept_ends, mut kept, mut hashes) = (Vec::new(), Vec::new(), Vec::new());
    let mut from = 0;
    for end in ends {
        let one = &all[from..*end];
        from = *end;
        let hash = mixed(one);
        let is = |place: usize| {
            hashes[place] == hash && kept[start(&kept_ends, place)..kept_ends[place]] == *one
        };
        let slot = slots.find(hash, is);
        let mut place = slots.slots[slot];
        if place == FREE {
            if kept.len() + one.len() + prefix * (hashes.len() + 1) > limits.most {
                break;
            }
            place = hashes.len() as u32;
            kept.extend_from_slice(one);
            kept_ends.push(kept.len());
            hashes.push(hash);
            slots.take(slot, hashes.len() - 1, |place| hashes[place]);
        }
        places.push(place);
        let count = places.len();
        let held = kept.len() + prefix * hashes.len();
        if limits.longer(count, hashes.len(), held, *end + prefix * count) {
            return None;
        }
    }
    Some((kept_ends, kept, places))
}

/// The dictionary of a column, of `most` bytes at most. With `shorter`, none
/// when it looks like it would not be shorter than the values.
pub fn dictionary(values: &Values, fixed: bool, most: usize, shorter: bool) -> Option<Dictionary> {
    let limits = Limits {
        most,
        shorter,
        count: values.len(),
    };
    let prefix = if fixed { 0 } else { 4 };
    let of = |values, places| Dictionary { values, places };
    match values {
        // A bit is shorter than any index.
        Values::Boolean(_) => None,
        Values::Int32(all) => numbers(all, &limits, |one| u64::from(one as u32))
            .map(|(kept, places)| of(Values::Int32(kept), places)),
        Values::Int64(all) => numbers(all, &limits, |one| one as u64)
            .map(|(kept, places)| of(Values::Int64(kept), places)),
        Values::Float(all) => numbers(all, &limits, |one| u64::from(one.to_bits()))
            .map(|(kept, places)| of(Values::Float(kept), places)),
        Values::Double(all) => numbers(all, &limits, f64::to_bits)
            .map(|(kept, places)| of(Values::Double(kept), places)),
        Values::Int96(all) => {
            let ends: Vec<usize> = (1..=all.len()).map(|count| 12 * count).collect();
            let (_, kept, places) = slices(&ends, all.as_flattened(), &limits, 0)?;
            Some(of(Values::Int96(kept.as_chunks().0.to_vec()), places))
        }
        Values::Bytes { ends, all } => slices(ends, all, &limits, prefix)
            .map(|(ends, all, places)| of(Values::Bytes { ends, all }, places)),
        Values::Text { ends, all } => slices(ends, all.as_bytes(), &limits, prefix)
            .map(|(ends, all, places)| of(Values::Bytes { ends, all }, places)),
    }
}

#[cfg(test)]
mod tests {
    use super::super::values::Value;
    use super::*;
    use trame_testing::drawn::drawn;

    /// Whether the places of a dictionary are those of the values: as many as
    /// it says.
    fn gives_back(values: &Values, dictionary: &Dictionary) -> bool {
        let bytes = |value: Option<Value>| match value {
            Some(Value::Text(text)) => format!("{:?}", text.as_bytes()),
            Some(Value::Bytes(bytes)) => format!("{bytes:?}"),
            // Zeros of both signs are two values.
            other => format!("{other:?}"),
        };
        let all = dictionary.places.iter().enumerate();
        all.into_iter().all(|(at, place)| {
            bytes(values.get(at)) == bytes(dictionary.values.get(*place as usize))
        })
    }

    #[test]
    fn each_value_stands_where_it_is_said_and_once() {
        drawn(200, 400, |c| {
            let different = c.pick(&[1, 2, 5, 40, 700, 3000]);
            let count = c.pick(&[0, 1, 7, 300, 5000]);
            let mut seed = c.below(1 << 30) as u64;
            let mut number = || {
                seed = seed.wrapping_mul(SPREAD).wrapping_add(1);
                (seed >> 32) % different
            };
            let numbers: Vec<u64> = (0..count).map(|_| number()).collect();
            let text = |one: &u64| "ab".repeat(*one as usize % 9) + &one.to_string();
            let values = match c.below(5) {
                0 => Values::Int32(numbers.iter().map(|one| -(*one as i32)).collect()),
                1 => Values::Int64(numbers.iter().map(|one| (*one as i64) << 40).collect()),
                2 => Values::Double(numbers.iter().map(|one| *one as f64 / -4.0).collect()),
                3 => Values::Int96(numbers.iter().map(|one| [*one as u8; 12]).collect()),
                _ => {
                    let mut all = String::new();
                    let ends = numbers.iter().map(|one| {
                        all += &text(one);
                        all.len()
                    });
                    Values::Text {
                        ends: ends.collect(),
                        all,
                    }
                }
            };
            let most = c.pick(&[1 << 20, 100, 0]);
            let made = dictionary(&values, false, most, false).unwrap();
            assert!(gives_back(&values, &made), "{values:?}");
            // In the order in which they come, and all of them if they fit.
            let mut next = 0;
            for place in &made.places {
                assert!(*place <= next);
                next = next.max(place + 1);
            }
            assert_eq!(next as usize, made.values.len());
            assert!(made.places.len() == values.len() || most < 1 << 20);
            // One that is asked to be shorter has all of them, or is none.
            if let Some(shorter) = dictionary(&values, false, 1 << 20, true) {
                assert_eq!(shorter.places.len(), values.len());
            }
        });
    }

    #[test]
    fn a_dictionary_is_kept_where_it_is_shorter() {
        let made = |different: i64, shorter| {
            let values = (0..10_000).map(|at| (at * 7919) % different);
            dictionary(&Values::Int64(values.collect()), false, 1 << 20, shorter).is_some()
        };
        assert!(made(10, true) && made(1000, true));
        assert!(!made(10_000, true) && made(10_000, false));
        assert!(dictionary(&Values::Boolean(vec![true; 9]), false, 99, false).is_none());
    }
}
