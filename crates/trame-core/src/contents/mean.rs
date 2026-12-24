//! What a piece of text is worth: a number from its digits, and the
//! constants that the model states.

use super::Builder;
use crate::model::Constant;

pub(super) fn constant<'a>(to: &mut Builder<'a>, constant: &'a Constant) {
    match constant {
        Constant::Null => to.null(),
        Constant::Bool(value) => to.bool(*value),
        Constant::Str(text) => to.str(text),
        Constant::Infinite { negative: false } => to.float(f64::INFINITY),
        Constant::Infinite { negative: true } => to.float(f64::NEG_INFINITY),
        Constant::NotANumber => to.float(f64::NAN),
    }
}

/// The number that these bytes write in this base: a whole number when 64
/// bits hold it, with or without a sign, and the nearest float otherwise. In
/// base ten, one that has a point or a power of ten is a float.
pub(super) fn number(to: &mut Builder, bytes: &[u8], base: u32) -> Result<(), &'static str> {
    let (negative, digits) = match bytes {
        [b'-', digits @ ..] => (true, digits),
        [b'+', digits @ ..] => (false, digits),
        digits => (false, digits),
    };
    if base != 10 {
        let value = digits_in(digits, base)?;
        // Zero has no sign there.
        whole(to, negative && value != 0, value);
        return Ok(());
    }
    let (value, read) = digits_from(digits);
    match u64::try_from(value) {
        Ok(value) if read == digits.len() && read > 0 => {
            whole(to, negative, value.into());
            Ok(())
        }
        _ => {
            to.float(decimal(bytes, digits, negative)?);
            Ok(())
        }
    }
}

/// A whole number from its sign and the rest of it. Zero with a minus is a
/// float, the only one that keeps it.
fn whole(to: &mut Builder, negative: bool, value: u128) {
    match (u64::try_from(value), negative) {
        (Ok(value), false) => to.unsigned(value),
        (Ok(0), true) => to.float(-0.0),
        (Ok(value), true) if value <= 1 << 63 => to.signed((value as i64).wrapping_neg()),
        (_, false) => to.float(value as f64),
        (_, true) => to.float(-(value as f64)),
    }
}

/// The number that digits of a base other than ten write.
fn digits_in(digits: &[u8], base: u32) -> Result<u128, &'static str> {
    let mut value = 0u128;
    for byte in digits {
        let digit = char::from(*byte).to_digit(base);
        let digit = digit.ok_or("a character that is no digit of its base")?;
        let more = value.checked_mul(base.into());
        let more = more.and_then(|value| value.checked_add(digit.into()));
        value = more.ok_or("a number of more than 128 bits")?;
    }
    match digits.is_empty() {
        true => Err("a number without a digit"),
        false => Ok(value),
    }
}

const ONES: u64 = 0x0101_0101_0101_0101;

/// The number that eight digits write, when these are digits.
fn eight(bytes: [u8; 8]) -> Option<u64> {
    let word = u64::from_le_bytes(bytes);
    let high = |word: u64| word & (0xf0 * ONES);
    // From `0x30` to `0x3f`, and still so six further: from 0 to 9.
    if high(word) != 0x30 * ONES || high(word.wrapping_add(6 * ONES)) != 0x30 * ONES {
        return None;
    }
    // The first digit is the lowest byte: by twos, by fours, then all.
    let ones = word - 0x30 * ONES;
    let (low, high) = (0x00ff_00ff_00ff_00ff, 0x0000_ffff_0000_ffff);
    let twos = (ones & low) * 10 + (ones >> 8 & low);
    let fours = (twos & high) * 100 + (twos >> 16 & high);
    Some((fours & 0xffff_ffff) * 10_000 + (fours >> 32))
}

/// The number that the digits at the start of these bytes write, and how
/// many they are. Past 128 bits it stays where it is.
fn digits_from(bytes: &[u8]) -> (u128, usize) {
    let mut value = 0u128;
    let mut read = 0;
    let mut small = 0u64;
    // Nineteen digits at most are in 64 bits.
    while let Some(next) = bytes[read..].first_chunk()
        && read <= 8
        && let Some(next) = eight(*next)
    {
        small = small * 100_000_000 + next;
        read += 8;
    }
    while read < 19
        && let Some(digit) = bytes.get(read).map(|byte| byte.wrapping_sub(b'0'))
        && digit < 10
    {
        small = small * 10 + u64::from(digit);
        read += 1;
    }
    value += u128::from(small);
    while let Some(digit) = bytes.get(read).map(|byte| byte.wrapping_sub(b'0'))
        && digit < 10
    {
        value = value.saturating_mul(10).saturating_add(digit.into());
        read += 1;
    }
    (value, read)
}

/// The powers of ten that a float holds exactly.
const TENS: [f64; 23] = [
    1e0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10, 1e11, 1e12, 1e13, 1e14, 1e15, 1e16,
    1e17, 1e18, 1e19, 1e20, 1e21, 1e22,
];

/// The float nearest to what these bytes write, `digits` without their
/// sign.
fn decimal(bytes: &[u8], digits: &[u8], negative: bool) -> Result<f64, &'static str> {
    const NOT: &str = "not a number in base ten";
    let (before, whole) = digits_from(digits);
    let mut rest = &digits[whole..];
    let (mut after, mut places) = (0, 0);
    if let [b'.', fraction @ ..] = rest {
        (after, places) = digits_from(fraction);
        rest = &fraction[places..];
    }
    if whole + places == 0 {
        return Err(NOT);
    }
    let mut power = 0i64;
    if let [b'e' | b'E', exponent @ ..] = rest {
        let (down, exponent) = match exponent {
            [b'-', exponent @ ..] => (true, exponent),
            [b'+', exponent @ ..] => (false, exponent),
            exponent => (false, exponent),
        };
        let (value, read) = digits_from(exponent);
        if read == 0 {
            return Err(NOT);
        }
        power = i64::try_from(value).unwrap_or(i64::MAX);
        if down {
            power = -power;
        }
        rest = &exponent[read..];
    }
    if !rest.is_empty() {
        return Err(NOT);
    }
    // All the digits as one number, and the power of ten it is taken by:
    // where a float holds both exactly, one operation gives the nearest.
    if whole + places <= 19 {
        let all = before as u64 * 10u64.pow(places as u32) + after as u64;
        let by = power.saturating_sub(places as i64);
        let tens = usize::try_from(by.unsigned_abs()).ok();
        if let Some(tens) = tens.and_then(|tens| TENS.get(tens))
            && all <= 1 << 53
        {
            let value = match by < 0 {
                true => all as f64 / tens,
                false => all as f64 * tens,
            };
            return Ok(if negative { -value } else { value });
        }
    }
    let text = std::str::from_utf8(bytes).map_err(|_| NOT)?;
    let value: f64 = text.parse().map_err(|_| NOT)?;
    match value.is_finite() {
        true => Ok(value),
        false => Err("a number too large for a float"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contents::Kind;

    fn read(text: &str, base: u32) -> Result<String, &'static str> {
        let mut to = Builder::default();
        number(&mut to, text.as_bytes(), base)?;
        Ok(format!("{:?}", to.finish()))
    }

    #[test]
    fn eight_digits_are_read_at_once() {
        for (text, value) in [
            (b"00000000", 0),
            (b"12345678", 12_345_678),
            (b"99999999", 99_999_999),
            (b"10000009", 10_000_009),
        ] {
            assert_eq!(eight(*text), Some(value));
        }
        // Each byte that is no digit, in each of the eight places.
        for place in 0..8 {
            for byte in 0..=255u8 {
                let mut text = *b"12345678";
                text[place] = byte;
                let expected = std::str::from_utf8(&text)
                    .ok()
                    .filter(|_| byte.is_ascii_digit())
                    .and_then(|text| text.parse().ok());
                assert_eq!(eight(text), expected, "{byte} at {place}");
            }
        }
    }

    #[test]
    fn whole_numbers_stay_whole_as_far_as_64_bits_go() {
        for text in [
            "0",
            "7",
            "1234567",
            "12345678",
            "123456789",
            "1234567890123456",
            "9223372036854775807",
            "9223372036854775808",
            "18446744073709551615",
            "-1",
            "-9223372036854775807",
            "-9223372036854775808",
        ] {
            assert_eq!(read(text, 10).as_deref(), Ok(text));
        }
        assert_eq!(read("+12", 10).as_deref(), Ok("12"));
        let zeros = format!("{}42", "0".repeat(60));
        assert_eq!(read(&zeros, 10).as_deref(), Ok("42"));
        // One further is a float.
        for (text, float) in [
            ("18446744073709551616", 18446744073709551616.0),
            ("-9223372036854775809", -9223372036854775808.0),
            ("-0", -0.0),
            (&"9".repeat(300), 1e300),
        ] {
            assert_eq!(read(text, 10), Ok(format!("{float:?}")), "{text}");
        }
    }

    #[test]
    fn floats_are_the_nearest_to_what_is_written() {
        let mut state = 7u64;
        let mut next = |most: u64| {
            state = state
                .wrapping_mul(0x5851_f42d_4c95_7f2d)
                .wrapping_add(0x1405_7b7e_f767_814f);
            (state >> 33) % most
        };
        for _ in 0..20_000 {
            let mut text = String::new();
            if next(2) == 0 {
                text.push('-');
            }
            for _ in 0..=next(20) {
                text.push(char::from(b'0' + next(10) as u8));
            }
            text.push('.');
            for _ in 0..=next(20) {
                text.push(char::from(b'0' + next(10) as u8));
            }
            if next(2) == 0 {
                text += ["e", "E", "e-", "E+"][next(4) as usize];
                text += &next(280).to_string();
            }
            let expected: f64 = text.parse().unwrap();
            let mut to = Builder::default();
            number(&mut to, text.as_bytes(), 10).unwrap();
            let contents = to.finish();
            let Kind::Float(found) = contents.root().kind() else {
                panic!("{text}: {contents:?}");
            };
            assert_eq!(found.to_bits(), expected.to_bits(), "{text}");
        }
        for (text, expected) in [("1.", 1.0), (".5", 0.5), ("+.5e1", 5.0), ("5e-324", 5e-324)] {
            assert_eq!(read(text, 10), Ok(format!("{expected:?}")), "{text}");
        }
        assert_eq!(read("1e-999999999999999999999", 10).as_deref(), Ok("0.0"));
        for text in [
            "1e309",
            "-1e309",
            "1e99999999999999999999999",
            "123456789.5e400",
        ] {
            assert_eq!(
                read(text, 10),
                Err("a number too large for a float"),
                "{text}"
            );
        }
    }

    #[test]
    fn what_is_no_number_is_refused() {
        for text in [
            "", "-", "+", ".", "-.", "1e", "1e+", "1x", "1.2.3", "1.5e3x", "e5", "inf", "nan",
            "--1", "1_0", " 1", "1 ",
        ] {
            assert_eq!(read(text, 10), Err("not a number in base ten"), "{text}");
        }
        assert_eq!(read("", 16), Err("a number without a digit"));
        assert_eq!(
            read("1g", 16),
            Err("a character that is no digit of its base")
        );
        assert_eq!(
            read("8", 8),
            Err("a character that is no digit of its base")
        );
        assert_eq!(
            read(&"f".repeat(33), 16),
            Err("a number of more than 128 bits")
        );
    }

    #[test]
    fn other_bases_have_their_digits() {
        for (text, base, expected) in [
            ("ff", 16, "255"),
            ("FF", 16, "255"),
            ("-Ff", 16, "-255"),
            ("-0", 16, "0"),
            ("777", 8, "511"),
            ("101", 2, "5"),
            ("zz", 36, "1295"),
            ("ffffffffffffffff", 16, "18446744073709551615"),
            ("10000000000000000", 16, "1.8446744073709552e19"),
            ("-8000000000000000", 16, "-9223372036854775808"),
        ] {
            assert_eq!(read(text, base).as_deref(), Ok(expected), "{text}");
        }
    }
}
