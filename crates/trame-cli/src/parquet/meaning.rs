//! What a schema says of the values of a column beyond their type: a value
//! that is given and that it leaves no room for is refused.

use std::cmp::Ordering;

use super::encode::start;
use super::order::wholes;
use super::schema::{Leaf, Limit};
use super::values::Values;

/// The most digits of a decimal whose values are looked at.
const MOST_DIGITS: u32 = 4096;

/// The greatest number of so many digits and the least one, as whole numbers
/// of several bytes, the highest first.
fn digits(count: u32) -> [Vec<u8>; 2] {
    // From the lowest byte: ten to that power, less one.
    let mut most = vec![0u8];
    for _ in 0..count {
        let mut over = 9;
        for byte in &mut most {
            over += u32::from(*byte) * 10;
            *byte = over as u8;
            over >>= 8;
        }
        if over > 0 {
            most.push(over as u8);
        }
    }
    most.push(0);
    // The opposite is what every bit turned gives, and one.
    let mut over = 1;
    let least = most.iter().map(|byte| {
        over += u32::from(!byte);
        let byte = over as u8;
        over >>= 8;
        byte
    });
    let mut least: Vec<u8> = least.collect();
    least.reverse();
    most.reverse();
    [least, most]
}

/// The first of these values that a column cannot have, and why.
pub fn refused(leaf: &Leaf, values: &Values) -> Option<(usize, String)> {
    let limit = leaf.said.limit?;
    let between = |least: i64, most: i64| {
        let (at, one) = match values {
            Values::Int32(all) => {
                let out = |one: &i32| !(least..=most).contains(&i64::from(*one));
                let at = all.iter().position(out)?;
                (at, i64::from(all[at]))
            }
            Values::Int64(all) => {
                let at = all.iter().position(|one| !(least..=most).contains(one))?;
                (at, all[at])
            }
            _ => return None,
        };
        Some((at, format!("{one} is not from {least} to {most}")))
    };
    match (limit, values) {
        (Limit::Nothing, _) => {
            let why = "the schema says that each value is null";
            (!values.is_empty()).then(|| (0, why.into()))
        }
        (Limit::Between(least, most), _) => between(least, most),
        (Limit::Digits(count), Values::Int32(_) | Values::Int64(_)) => {
            let above = 10i64.checked_pow(count)?;
            between(1 - above, above - 1)
        }
        (Limit::Digits(count), Values::Bytes { ends, all }) => {
            if count > MOST_DIGITS {
                let why = format!("it is of {count} digits, and up to {MOST_DIGITS} are looked at");
                return (!ends.is_empty()).then_some((0, why));
            }
            let [least, most] = digits(count);
            let one = |at: usize| &all[start(ends, at)..ends[at]];
            let out = |at: &usize| {
                let one = one(*at);
                wholes(one, &least) == Ordering::Less || wholes(one, &most) == Ordering::Greater
            };
            let at = (0..ends.len()).find(out)?;
            let one: String = one(at).iter().map(|byte| format!("{byte:02x}")).collect();
            Some((at, format!("{one} is not a decimal of {count} digits")))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::schema::Annotation;
    use super::*;

    fn why(limit: Limit, values: Values) -> Option<(usize, String)> {
        let leaf = Leaf {
            name: "a".into(),
            physical: 1,
            width: 0,
            defined: 0,
            lists: vec![],
            text: false,
            said: Annotation {
                limit: Some(limit),
                ..Annotation::default()
            },
        };
        refused(&leaf, &values)
    }

    #[test]
    fn a_value_that_the_schema_leaves_no_room_for_is_refused() {
        let ints = |all: &[i32]| Values::Int32(all.to_vec());
        let longs = |all: &[i64]| Values::Int64(all.to_vec());
        let byte = Limit::Between(-128, 127);
        assert_eq!(why(byte, ints(&[-128, 127])), None);
        let said = Some((1, "128 is not from -128 to 127".into()));
        assert_eq!(why(byte, ints(&[0, 128, 300])), said);
        assert_eq!(why(byte, longs(&[0, 128])), said);
        assert_eq!(why(Limit::Digits(3), ints(&[999, -999])), None);
        let said = Some((0, "-1000 is not from -999 to 999".into()));
        assert_eq!(why(Limit::Digits(3), ints(&[-1000])), said);
        // As many digits as there may be.
        assert_eq!(why(Limit::Digits(19), longs(&[i64::MIN])), None);
        assert_eq!(why(Limit::Nothing, ints(&[])), None);
        let said = "the schema says that each value is null";
        assert_eq!(why(Limit::Nothing, ints(&[1])), Some((0, said.into())));
    }

    #[test]
    fn a_decimal_has_no_more_digits_than_its_column() {
        // Whole numbers of 16 bytes, on as few as they need and on all.
        for count in [1, 2, 3, 9, 18, 19, 38] {
            let most = 10i128.pow(count) - 1;
            for (one, fits) in [
                (most, true),
                (-most, true),
                (most + 1, false),
                (-most - 1, false),
                (0, true),
            ] {
                let all = one.to_be_bytes();
                let fill = if one < 0 { 0xff } else { 0 };
                let same = |two: &[u8]| two[0] == fill && (two[1] ^ fill) < 128;
                let from = all.windows(2).take_while(|two| same(two)).count();
                for bytes in [&all[..], &all[from..]] {
                    let why = why(Limit::Digits(count), Values::bytes([bytes]));
                    assert_eq!(why.is_none(), fits, "{one} on {} bytes", bytes.len());
                }
            }
        }
        let said = "03e8 is not a decimal of 3 digits";
        let two = Values::bytes([&b"\x07"[..], b"\x03\xe8"]);
        assert_eq!(why(Limit::Digits(3), two), Some((1, said.into())));
        let none = Values::bytes([b"\x00"]);
        let said = "it is of 4097 digits, and up to 4096 are looked at";
        assert_eq!(why(Limit::Digits(4097), none), Some((0, said.into())));
    }
}
