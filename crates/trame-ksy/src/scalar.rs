//! What a scalar written without quotes is in YAML 1.1, the YAML that a
//! description is written in: a number, a boolean, nothing, or a text.
//!
//! The importer keeps what is written ([`crate::yaml`]) and most keys ask
//! for one thing whatever it looks like. Where a number and a text mean two
//! things, it is looked up here.

/// A scalar written without quotes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Plain {
    /// `~`, `null`, or nothing at all.
    Null,
    Bool(bool),
    Int(i128),
    Float,
    Text,
}

/// What a scalar with no quotes is.
pub(crate) fn plain(written: &str) -> Plain {
    if let Some(value) = boolean(written) {
        return Plain::Bool(value);
    }
    if let Some(number) = whole(written) {
        return Plain::Int(number);
    }
    match written {
        "" | "~" | "null" | "Null" | "NULL" => Plain::Null,
        _ if is_float(written) => Plain::Float,
        _ => Plain::Text,
    }
}

/// The booleans, each in the three ways to write its letters.
pub(crate) fn boolean(written: &str) -> Option<bool> {
    match written {
        "true" | "True" | "TRUE" | "yes" | "Yes" | "YES" | "on" | "On" | "ON" => Some(true),
        "false" | "False" | "FALSE" | "no" | "No" | "NO" | "off" | "Off" | "OFF" => Some(false),
        _ => None,
    }
}

/// A sign, if there is one, and the rest.
fn signed(written: &str) -> (bool, &str) {
    match written.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, written.strip_prefix('+').unwrap_or(written)),
    }
}

/// A whole number: in base two (`0b11`), eight (`017`), ten, sixteen
/// (`0x1f`), or sixty (`1:30` is ninety), with `_` anywhere after its first
/// digit. One that 128 bits do not hold is none.
pub(crate) fn whole(written: &str) -> Option<i128> {
    let (below, digits) = signed(written);
    let (radix, digits) = match digits.as_bytes() {
        [b'0', b'b', ..] => (2, &digits[2..]),
        [b'0', b'x', ..] => (16, &digits[2..]),
        [b'0', _, ..] => (8, &digits[1..]),
        [b'0'..=b'9', ..] => (10, digits),
        _ => return None,
    };
    let mut parts = digits.split(':');
    let first = parts.next()?;
    let mut number = match first.bytes().all(|digit| digit == b'_') {
        // `0_` is zero, and `0x_` is no number.
        true if radix != 8 || first.is_empty() => return None,
        true => 0,
        false => i128::from_str_radix(&unsigned(first)?, radix).ok()?,
    };
    for part in parts {
        let sixtieth: i128 = match part.as_bytes() {
            [b'0'..=b'9'] | [b'0'..=b'5', b'0'..=b'9'] if radix == 10 => part.parse().ok()?,
            _ => return None,
        };
        number = number.checked_mul(60)?.checked_add(sixtieth)?;
    }
    Some(if below { -number } else { number })
}

/// Digits without the `_` between them. A sign is no digit.
fn unsigned(digits: &str) -> Option<String> {
    let digits = digits.replace('_', "");
    (!digits.starts_with(['+', '-'])).then_some(digits)
}

/// A number with a point, an exponent, or no finite value.
fn is_float(written: &str) -> bool {
    let (_, digits) = signed(written);
    if matches!(digits, ".inf" | ".Inf" | ".INF") || matches!(written, ".nan" | ".NaN" | ".NAN") {
        return true;
    }
    let all = |text: &str| text.bytes().all(|c| c.is_ascii_digit() || c == b'_');
    let starts = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
    let (mantissa, exponent) = match digits.split_once(['e', 'E']) {
        Some((mantissa, exponent)) => (mantissa, Some(signed(exponent).1)),
        None => (digits, None),
    };
    let exponent_is_one = exponent
        .is_none_or(|digits| !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()));
    let mantissa_is_one = match mantissa.split_once('.') {
        Some(("", part)) => starts(part) && all(part) && signed(written).1 == written,
        Some((whole, part)) => starts(whole) && all(whole) && all(part),
        None => exponent.is_some() && starts(mantissa) && all(mantissa),
    };
    mantissa_is_one && exponent_is_one
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_number_is_read_in_the_base_it_is_written_in() {
        for (written, number) in [
            ("0", 0),
            ("7", 7),
            ("-7", -7),
            ("+7", 7),
            ("1_000_", 1000),
            ("010", 8),
            ("-010", -8),
            ("0_17", 15),
            ("0_", 0),
            ("00", 0),
            ("0b101", 5),
            ("-0b1_1", -3),
            ("0x1f", 31),
            ("0x_FF", 255),
            ("1:30", 90),
            ("-1:0:5", -3605),
            ("12:59", 779),
        ] {
            assert_eq!(plain(written), Plain::Int(number), "{written}");
        }
    }

    #[test]
    fn what_is_no_number_is_a_text() {
        for written in [
            "a", "_1", "0x", "0x_", "0xg", "0X1f", "0B1", "0b2", "0b", "08", "0o17", "1-2", "--1",
            "0x-1", "0-1", "1:60", "1:", "1:001", "010:1", "-", "+", "1a", ".", "e5", "1e", "1e+",
            "1.2.3", "..5", "tRue", "y", "nULL", "3DI", ".e1", "-.5", "1e_5", ".Nan", "-.nan",
        ] {
            assert_eq!(plain(written), Plain::Text, "{written}");
        }
        // One digit more than 128 bits hold.
        let long = "9".repeat(39);
        assert_eq!(whole(&long), None);
    }

    #[test]
    fn a_float_has_a_point_or_an_exponent() {
        for written in [
            "1.5",
            "1.",
            "-0.5",
            ".5",
            "1e3",
            "1_0.0_1e-3",
            "+1E+5",
            ".inf",
            "-.INF",
            ".nan",
            "02.10",
            ".5e1",
        ] {
            assert_eq!(plain(written), Plain::Float, "{written}");
        }
    }

    #[test]
    fn booleans_and_nothing_have_their_words() {
        for written in ["true", "Yes", "ON"] {
            assert_eq!(plain(written), Plain::Bool(true), "{written}");
        }
        for written in ["FALSE", "no", "Off"] {
            assert_eq!(plain(written), Plain::Bool(false), "{written}");
        }
        for written in ["", "~", "null", "Null", "NULL"] {
            assert_eq!(plain(written), Plain::Null, "{written}");
        }
    }
}
