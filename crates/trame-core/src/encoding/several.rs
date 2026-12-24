//! The encodings in which a character is one byte or several: those of
//! Chinese, Japanese and Korean.
//!
//! The first byte says how many bytes a character is, with the second one
//! in GB18030 ([`length`]). A byte below 0x80 is itself, as in ASCII.
//!
//! `encoding_rs` holds the tables of the Encoding Standard, which are made
//! for the web: they have characters that the encodings of the same names
//! do not, and a few characters are not the same. What is taken here is
//! what Python (3.13) and Java (21) both give and, where the two do not
//! agree, what most of these do: Python, Java, Ruby, Perl, the C library
//! of GNU and the Encoding Standard. So a table is that of the standard
//! ([`standard`]), without the units that the encoding does not have
//! ([`has`]), and with the characters that are not the same there
//! ([`other`]). A place that is left to each user is no character, but in
//! GB18030, which has every character of Unicode.

use std::sync::OnceLock;

use super::Encoding;

/// The characters of an encoding.
struct Table {
    /// The character of each unit of one byte or of two, at the number
    /// that its bytes write; [`NONE`] for what is none.
    units: Vec<u16>,
    /// In EUC-JP, those of the units of three bytes, at the number that
    /// the last two write. Empty in the others.
    longer: Vec<u16>,
    /// Each character with the number that its bytes write, in order: as
    /// many times as it has units of one, two or three bytes.
    places: Vec<(char, u32)>,
}

/// What a table holds for a unit that is no character: the number of one
/// that no table has.
const NONE: u16 = 0xffff;

/// How many bytes the character that starts with this byte is, whether
/// they are one or not. The second byte matters in GB18030 alone.
pub(super) fn length(encoding: Encoding, first: u8, second: Option<u8>) -> usize {
    match (encoding, first) {
        (Encoding::ShiftJis, 0x81..=0x9f | 0xe0..=0xfc) => 2,
        (Encoding::EucJp, 0x8f) => 3,
        (Encoding::EucJp, 0x8e | 0xa1..=0xfe) => 2,
        (Encoding::EucKr | Encoding::Gb2312, 0xa1..=0xfe) => 2,
        (Encoding::Big5 | Encoding::Gbk, 0x81..=0xfe) => 2,
        (Encoding::Gb18030, 0x81..=0xfe) => match second {
            Some(b'0'..=b'9') => 4,
            _ => 2,
        },
        _ => 1,
    }
}

/// The text of bytes, or nothing when they are not text.
pub(super) fn decode(encoding: Encoding, bytes: &[u8]) -> Option<String> {
    let table = table(encoding);
    let mut text = String::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some(first) = rest.first() {
        let length = length(encoding, *first, rest.get(1).copied());
        let (unit, after) = rest.split_at_checked(length)?;
        text.push(match *unit {
            [first] => known(table.units[usize::from(first)])?,
            [first, second] => known(table.units[pair(first, second)])?,
            [_, second, third] => known(table.longer[pair(second, third)])?,
            _ => of_four(unit)?,
        });
        rest = after;
    }
    Some(text)
}

/// The bytes that are a character, at each place that it has.
pub(super) fn writings(encoding: Encoding, c: char) -> Vec<Vec<u8>> {
    let places = &table(encoding).places;
    let from = places.partition_point(|(known, _)| *known < c);
    let here = places[from..].iter().take_while(|(known, _)| *known == c);
    let mut writings: Vec<Vec<u8>> = here.map(|(_, number)| bytes_of(*number)).collect();
    if encoding == Encoding::Gb18030 && writings.is_empty() {
        writings.extend(in_four(c));
    }
    writings
}

/// Whether a character has two places in the table.
pub(super) fn writes_twice(encoding: Encoding) -> bool {
    let places = &table(encoding).places;
    places.windows(2).any(|two| two[0].0 == two[1].0)
}

/// The number that two bytes write.
fn pair(first: u8, second: u8) -> usize {
    usize::from(u16::from_be_bytes([first, second]))
}

/// The bytes that write a number, one at least and no more than it needs.
fn bytes_of(number: u32) -> Vec<u8> {
    let bytes = number.to_be_bytes();
    let from = bytes.iter().position(|byte| *byte != 0);
    bytes[from.unwrap_or(3)..].to_vec()
}

/// The character that a table holds, if it is one.
fn known(held: u16) -> Option<char> {
    match held {
        NONE => None,
        held => char::from_u32(held.into()),
    }
}

/// The table of an encoding: made once, by asking the table of the
/// standard for every unit.
fn table(encoding: Encoding) -> &'static Table {
    static TABLES: [OnceLock<Table>; 7] = [const { OnceLock::new() }; 7];
    let at = match encoding {
        Encoding::ShiftJis => 0,
        Encoding::Big5 => 1,
        Encoding::EucKr => 2,
        Encoding::EucJp => 3,
        Encoding::Gb2312 => 4,
        Encoding::Gbk => 5,
        _ => 6,
    };
    TABLES[at].get_or_init(|| made(encoding))
}

fn made(encoding: Encoding) -> Table {
    let mut units = vec![NONE; 1 << 16];
    for first in 0..=u8::MAX {
        match length(encoding, first, None) {
            1 => units[usize::from(first)] = of_standard(encoding, &[first]),
            2 => {
                for second in 0..=u8::MAX {
                    units[pair(first, second)] = of_standard(encoding, &[first, second]);
                }
            }
            _ => {}
        }
    }
    let mut longer = Vec::new();
    if encoding == Encoding::EucJp {
        longer = vec![NONE; 1 << 16];
        for (second, third) in (0xa1..=0xfe).flat_map(|a| (0xa1..=0xfe).map(move |b| (a, b))) {
            longer[pair(second, third)] = of_standard(encoding, &[0x8f, second, third]);
        }
    }
    let numbered = |(held, number): (&u16, u32)| Some((known(*held)?, number));
    let mut places: Vec<(char, u32)> = units.iter().zip(0..).filter_map(numbered).collect();
    places.extend(longer.iter().zip(0x8f0000..).filter_map(numbered));
    places.sort_unstable();
    Table {
        units,
        longer,
        places,
    }
}

/// What a table holds for a unit of one, two or three bytes.
fn of_standard(encoding: Encoding, unit: &[u8]) -> u16 {
    let number = unit
        .iter()
        .fold(0, |number, byte| number << 8 | u32::from(*byte));
    if let Some(other) = other(encoding, number) {
        return other;
    }
    let text = standard(encoding).decode_without_bom_handling_and_without_replacement(unit);
    let mut units = text.iter().flat_map(|text| text.encode_utf16());
    match (units.next(), units.next()) {
        (Some(held), None) if has(encoding, number, held) => held,
        _ => NONE,
    }
}

/// The encoding of the standard that a table is made from.
fn standard(encoding: Encoding) -> &'static encoding_rs::Encoding {
    match encoding {
        Encoding::ShiftJis => encoding_rs::SHIFT_JIS,
        Encoding::Big5 => encoding_rs::BIG5,
        Encoding::EucKr => encoding_rs::EUC_KR,
        Encoding::EucJp => encoding_rs::EUC_JP,
        Encoding::Gb2312 | Encoding::Gbk => encoding_rs::GBK,
        _ => encoding_rs::GB18030,
    }
}

/// Whether an encoding has this unit, which is this character in the table
/// of the standard. The units are given as the numbers that they write.
fn has(encoding: Encoding, unit: u32, held: u16) -> bool {
    // A byte alone that the standard says is the control character of the
    // same number, or the sign of the euro.
    if unit == 0x80 {
        return false;
    }
    let private = (0xe000..=0xf8ff).contains(&held);
    match encoding {
        Encoding::ShiftJis => !private,
        // What was added for Hong Kong, and by some makers.
        Encoding::Big5 => {
            let added = matches!(unit, 0x8000..=0xa0ff | 0xa3c0..=0xa3e1 | 0xc6a1..=0xc8ff);
            !added && unit < 0xf9d6
        }
        // What Windows added: the syllables that KS X 1001 does not have.
        Encoding::EucKr => unit < 0x80 || (unit >= 0xa1a1 && unit & 0xff >= 0xa1),
        // What NEC and IBM added.
        Encoding::EucJp => !matches!(unit, 0xada1..=0xadfe | 0xf9a1..=0xfcfe),
        // The rows of GB 2312, and what each has.
        Encoding::Gb2312 => {
            unit < 0x80
                || (unit & 0xff >= 0xa1
                    && matches!(unit,
                        0xa1a1..=0xa1fe
                        | 0xa2b1..=0xa2e2
                        | 0xa2e5..=0xa2ee
                        | 0xa2f1..=0xa2fc
                        | 0xa3a1..=0xa3fe
                        | 0xa4a1..=0xa4f3
                        | 0xa5a1..=0xa5f6
                        | 0xa6a1..=0xa6b8
                        | 0xa6c1..=0xa6d8
                        | 0xa7a1..=0xa7c1
                        | 0xa7d1..=0xa7f1
                        | 0xa8a1..=0xa8ba
                        | 0xa8c5..=0xa8e9
                        | 0xa9a4..=0xa9ef
                        | 0xb0a1..=0xd7f9
                        | 0xd8a1..=0xf7fe))
        }
        // What came with GB 18030.
        Encoding::Gbk => {
            let added = matches!(unit,
                0xa2e3
                | 0xa3a0
                | 0xa6d9..=0xa6df
                | 0xa6ec..=0xa6ed
                | 0xa6f3
                | 0xa8bc
                | 0xa8bf
                | 0xa989..=0xa995
                | 0xfe50..=0xfea0);
            !private && !added
        }
        _ => true,
    }
}

/// The character of a unit that is not the one of the standard.
fn other(encoding: Encoding, unit: u32) -> Option<u16> {
    let others: &[(u32, u16)] = match encoding {
        Encoding::Big5 => &BIG5,
        Encoding::EucJp => &EUC_JP,
        Encoding::Gb2312 => &GB2312,
        Encoding::Gb18030 => &GB18030,
        _ => &[],
    };
    let found = others.iter().find(|(known, _)| *known == unit);
    let found = found.map(|(_, held)| *held);
    found.or_else(|| kana(unit).filter(|_| encoding == Encoding::Big5))
}

/// Marks that the standard gives other forms of.
const BIG5: [(u32, u16); 11] = [
    (0xa145, 0x2022),
    (0xa14e, 0xff64),
    (0xa1c2, 0x203e),
    (0xa1e3, 0x223c),
    (0xa1f2, 0x2641),
    (0xa1f3, 0x2609),
    (0xa241, 0xff0f),
    (0xa242, 0xff3c),
    (0xa244, 0x00a5),
    (0xa246, 0x00a2),
    (0xa247, 0x00a3),
];

/// The marks of JIS X 0208, where the standard has those of Windows.
const EUC_JP: [(u32, u16); 6] = [
    (0xa1c1, 0x301c),
    (0xa1c2, 0x2016),
    (0xa1dd, 0x2212),
    (0xa1f1, 0x00a2),
    (0xa1f2, 0x00a3),
    (0xa2cc, 0x00ac),
];

const GB2312: [(u32, u16); 2] = [(0xa1a4, 0x30fb), (0xa1aa, 0x2015)];

/// One unit that the standard has as a space, and those of four bytes
/// whose characters changed places with others in the edition of 2022.
const GB18030: [(u32, u16); 19] = [
    (0xa3a0, 0xe5e5),
    (0x82359037, 0xe81e),
    (0x82359038, 0xe826),
    (0x82359039, 0xe82b),
    (0x82359130, 0xe82c),
    (0x82359131, 0xe832),
    (0x82359132, 0xe843),
    (0x82359133, 0xe854),
    (0x82359134, 0xe864),
    (0x84318236, 0xe78d),
    (0x84318237, 0xe78f),
    (0x84318238, 0xe78e),
    (0x84318239, 0xe790),
    (0x84318330, 0xe791),
    (0x84318331, 0xe792),
    (0x84318332, 0xe793),
    (0x84318333, 0xe794),
    (0x84318334, 0xe795),
    (0x84318335, 0xe796),
];

/// The end of the marks of Big5, from 0xC6A1 to 0xC7FC: kana, Cyrillic
/// and numbers, which the standard has in another order. Each run of
/// characters that follow each other is its first one, and how many.
const KANA: [(u16, u16); 14] = [
    (0x30fe, 1),
    (0x309d, 2),
    (0x3005, 1),
    (0x3041, 83),
    (0x30a1, 86),
    (0x0414, 2),
    (0x0401, 1),
    (0x0416, 7),
    (0x0423, 13),
    (0x0430, 6),
    (0x0451, 1),
    (0x0436, 26),
    (0x2460, 10),
    (0x2474, 10),
];

/// The character of a unit of Big5 at its place among [`KANA`].
fn kana(unit: u32) -> Option<u16> {
    let row = (unit >> 8).checked_sub(0xc6)?;
    let place = match unit & 0xff {
        second @ 0x40..=0x7e => second - 0x40,
        second @ 0xa1..=0xfe => second - 0xa1 + 63,
        _ => return None,
    };
    // The first half of the first row has something else.
    let mut place = u16::try_from((row * 157 + place).checked_sub(63)?).ok()?;
    for (first, count) in KANA {
        match place.checked_sub(count) {
            Some(after) => place = after,
            None => return Some(first + place),
        }
    }
    None
}

/// The character of four bytes, in GB18030.
fn of_four(unit: &[u8]) -> Option<char> {
    let number = unit
        .iter()
        .fold(0, |number, byte| number << 8 | u32::from(*byte));
    if let Some(other) = other(Encoding::Gb18030, number) {
        return known(other);
    }
    let text = encoding_rs::GB18030.decode_without_bom_handling_and_without_replacement(unit)?;
    let mut characters = text.chars();
    characters.next().filter(|_| characters.next().is_none())
}

/// The four bytes that are a character, in GB18030: for one that has no
/// shorter unit.
fn in_four(c: char) -> Option<Vec<u8>> {
    let moved = GB18030.iter().find(|(_, held)| known(*held) == Some(c));
    if let Some((number, _)) = moved {
        return Some(bytes_of(*number));
    }
    let mut buffer = [0; 4];
    let (unit, _, failed) = encoding_rs::GB18030.encode(c.encode_utf8(&mut buffer));
    let unit = (!failed).then(|| unit.into_owned());
    unit.filter(|unit| unit.len() == 4 && of_four(unit) == Some(c))
}
