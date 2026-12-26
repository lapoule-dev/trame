//! Values drawn at random, to be written as a text: numbers at the limits of
//! what holds them, and texts made of what some syntax gives a meaning to.

use trame_core::write::Put;

use crate::drawn::Choices;

const PIECES: &[&str] = &[
    "a", "word", " ", "-", ":", "#", "'", "\"", "\n", "\r", "\t", "~", "null", "true", "false",
    "nul", "tr", "T", "0", "1", "x", "0x", "0o", "7", ".", "e", "E", "+", ".inf", ".nan", "---",
    "...", "[", "]", "{", "}", ",", "&", "*", "!", "|", ">", "%", "@", "`", "?", "\\", "/", ";",
    "é", "€", "😀", "\u{1}", "\u{7f}", "\u{8}", "\u{c}", "\0", "\u{85}", "\u{2028}", ": ", " #",
    "- ",
];

/// Texts that are read as something else where nothing tells them apart, or
/// that are close to it.
const WORDS: &[&str] = &[
    "abc",
    "",
    "~",
    "null",
    "nulls",
    "n",
    "true",
    "False",
    "TRUE",
    "NULL",
    "0",
    "-0",
    "+0",
    "00",
    "0x1f",
    "0o17",
    "0x",
    "0xg",
    ".inf",
    "-.INF",
    "+.inf",
    ".nan",
    ".NaN",
    "1e400",
    "-1e999",
    "12345678901234567890123456789012345678901",
    "170141183460469231731687303715884105728",
    "0.1000",
    "123456789.1234567",
    "123456789012.1234567",
    "0.30000000000000004",
    "1.",
    ".5",
];

const FLOATS: &[f64] = &[
    0.5,
    0.0,
    -0.0,
    1.0,
    1e15,
    1e16,
    1e17,
    1e21,
    1e-5,
    1e-7,
    5e-324,
    0.1,
    123456789012345680.0,
    f64::MAX,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
];

const INTS: &[i128] = &[
    1,
    0,
    -1,
    7,
    10,
    255,
    i64::MAX as i128,
    u64::MAX as i128 + 1,
    i128::MAX,
    i128::MIN,
];

pub fn text(c: &mut Choices) -> String {
    let count = c.pick(&[0, 1, 1, 2, 2, 3, 3, 4, 5]);
    (0..count).map(|_| c.pick(PIECES)).collect()
}

fn float(c: &mut Choices) -> f64 {
    match c.below(4) {
        0 => c.pick(FLOATS),
        1 => c.below(100_000) as f64 / -1000.0,
        2 => c.below(1000) as f64 * 10_f64.powi(c.below(40) as i32 - 20),
        _ => f64::from_bits((c.below(1 << 32) as u64) << 32 | c.below(1 << 32) as u64),
    }
}

/// A value that holds no other.
pub fn scalar(c: &mut Choices) -> Put {
    match c.below(8) {
        0 => Put::Null,
        1 => Put::Bool(c.one_in(2)),
        2 => Put::Int(c.pick(INTS)),
        3 => Put::Float(float(c)),
        4 => Put::Word(c.pick(WORDS).into()),
        5 => Put::Word(text(c)),
        6 => Put::Said(text(c)),
        _ => Put::Str(text(c)),
    }
}

/// A value, which holds others at most so deep.
pub fn value(c: &mut Choices, deep: usize) -> Put {
    let count = |c: &mut Choices| 0..c.below(4);
    match c.below(6) {
        0 | 1 if deep > 0 => Put::List(count(c).map(|_| value(c, deep - 1)).collect()),
        2 | 3 if deep > 0 => {
            let one = |c: &mut Choices| (text(c), value(c, deep - 1));
            Put::Map(count(c).map(|_| one(c)).collect())
        }
        _ => scalar(c),
    }
}
