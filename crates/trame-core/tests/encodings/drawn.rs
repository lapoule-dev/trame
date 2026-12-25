//! What holds of every encoding, on bytes and texts drawn at random: the
//! bytes of a text are those of its characters one after the other, and a
//! text is written as the bytes that are this text. What each character is
//! has its tables beside this.

use std::cell::Cell;

use trame_core::encoding::Encoding;
use trame_testing::drawn::{Choices, drawn};
use trame_testing::tag;

/// The ranges that a character is drawn from: ASCII first, then those of
/// one table or another, then those that few have or none.
const RANGES: [(u32, u32); 12] = [
    (0x20, 0x7e),
    (0, 0x1f),
    (0x7f, 0xff),
    (0x100, 0x24f),
    (0x370, 0x5ff),
    (0xe01, 0xe3a),
    (0x2010, 0x25a0),
    (0x3000, 0x30ff),
    (0x4e00, 0x9fff),
    (0xac00, 0xd7a3),
    (0xe000, 0xffff),
    (0x10000, 0x10ffff),
];

/// Characters at two places of a table or more, and marks of order.
const MARKED: [char; 8] = ['∵', '￢', 'ⅰ', '纊', '十', '╞', '\u{feff}', '\u{fffe}'];

fn character(c: &mut Choices) -> char {
    if c.one_in(6) {
        return c.pick(&MARKED);
    }
    let (first, last) = c.pick(&RANGES);
    let number = first + c.below((last - first + 1) as usize) as u32;
    char::from_u32(number).unwrap()
}

/// The bytes of one character, or some that may be none.
fn unit(c: &mut Choices, encoding: Encoding) -> Vec<u8> {
    if !c.one_in(4) {
        let text = character(c).to_string();
        let mut writings = encoding.writings(&text, 3).unwrap();
        if !writings.is_empty() {
            return writings.swap_remove(c.below(writings.len()));
        }
    }
    let byte = |c: &mut Choices| match c.below(3) {
        0 => c.byte(),
        // Where the first bytes and the second ones of the tables start and
        // end, and the halves of a pair of UTF-16.
        _ => c.pick(&[
            0, 0x40, 0x7e, 0x7f, 0x80, 0x81, 0x8e, 0x8f, 0xa0, 0xa1, 0xd8, 0xdc, 0xdf, 0xf0, 0xfe,
            0xff,
        ]),
    };
    (0..1 + c.below(4)).map(|_| byte(c)).collect()
}

/// The text of bytes, one character after the other: the first bytes that
/// are a character by themselves, then the same of what follows them.
fn one_by_one(encoding: Encoding, mut bytes: &[u8]) -> Option<String> {
    let mut text = String::new();
    while !bytes.is_empty() {
        let first = (1..=bytes.len().min(4)).find_map(|len| {
            let (first, rest) = bytes.split_at(len);
            encoding.decode(first).map(|c| (c, rest))
        });
        let (character, rest) = first?;
        assert_eq!(character.chars().count(), 1, "{}", encoding.name());
        text += &character;
        bytes = rest;
    }
    Some(text)
}

/// The mark of the order that an encoding is, in its own bytes.
const ORDERS: [(Encoding, &[u8], Encoding); 6] = [
    (Encoding::Utf16, &[], Encoding::Utf16Be),
    (Encoding::Utf16, &[0xfe, 0xff], Encoding::Utf16Be),
    (Encoding::Utf16, &[0xff, 0xfe], Encoding::Utf16Le),
    (Encoding::Utf32, &[], Encoding::Utf32Be),
    (Encoding::Utf32, &[0, 0, 0xfe, 0xff], Encoding::Utf32Be),
    (Encoding::Utf32, &[0xff, 0xfe, 0, 0], Encoding::Utf32Le),
];

#[tag(drawn)]
#[test]
fn bytes_are_one_text_or_none_and_the_text_is_written_as_these_bytes() {
    const CASES: u32 = 1500;
    const MOST: usize = 1 << 6;
    let encodings: Vec<Encoding> = Encoding::all().collect();
    let (texts, several) = (Cell::new(0), Cell::new(0));
    drawn(CASES, 60, |c| {
        let named = c.pick(&encodings);
        // Where the name says no order, a mark does.
        let marks: Vec<_> = ORDERS.iter().filter(|(of, ..)| *of == named).collect();
        let (mark, encoding) = match marks.is_empty() {
            true => (&[][..], named),
            false => {
                let (_, mark, encoding) = marks[c.below(marks.len())];
                (*mark, *encoding)
            }
        };
        let bytes: Vec<u8> = (0..c.below(6)).flat_map(|_| unit(c, encoding)).collect();
        let what = format!("{}: {mark:x?} {bytes:x?}", named.name());
        let whole = [mark, &bytes].concat();
        let expected = match mark.is_empty()
            && marks
                .iter()
                .any(|(_, m, _)| m.len() > 1 && bytes.starts_with(m))
        {
            // Its first character is taken for a mark.
            true => return,
            false => one_by_one(encoding, &bytes),
        };
        let found = named.decode(&whole);
        assert_eq!(found, expected, "{what}");
        let Some(text) = found else {
            return;
        };
        texts.set(texts.get() + 1);
        // The bytes of a text are all that is this text.
        let Some(writings) = named.writings(&text, MOST) else {
            return;
        };
        several.set(several.get() + usize::from(writings.len() > 1));
        assert!(writings.contains(&whole), "{what} {text:?} {writings:x?}");
        let distinct = |(at, one): (usize, &Vec<u8>)| !writings[..at].contains(one);
        assert!(
            writings.iter().enumerate().all(distinct),
            "{what} {writings:x?}"
        );
        for written in &writings {
            assert_eq!(named.decode(written).as_ref(), Some(&text), "{what}");
        }
        let only = match &writings[..] {
            [only] if marks.is_empty() => Some(only.clone()),
            _ => None,
        };
        assert_eq!(named.encode(&text), only, "{what} {text:?}");
    });
    let (texts, several) = (texts.get(), several.get());
    assert!(
        texts > CASES as usize / 3 && several > CASES as usize / 50,
        "{texts} {several}"
    );
}

#[tag(drawn)]
#[test]
fn a_text_is_written_when_each_of_its_characters_is() {
    const CASES: u32 = 1500;
    let encodings: Vec<Encoding> = Encoding::all().collect();
    let written = Cell::new(0);
    drawn(CASES, 40, |c| {
        let encoding = c.pick(&encodings);
        let text: String = (0..c.below(5)).map(|_| character(c)).collect();
        let what = || format!("{}: {text:?}", encoding.name());
        let one = |c: char| encoding.encode(&c.to_string());
        let expected: Option<Vec<Vec<u8>>> = text.chars().map(one).collect();
        let found = encoding.encode(&text);
        if matches!(encoding, Encoding::Utf16 | Encoding::Utf32) {
            assert_eq!(found, None, "{}", what());
        } else {
            assert_eq!(found, expected.map(|bytes| bytes.concat()), "{}", what());
        }
        if let Some(bytes) = found {
            assert_eq!(encoding.decode(&bytes).as_ref(), Some(&text), "{}", what());
            written.set(written.get() + 1);
        }
        // As many writings as the places of each make together.
        if !matches!(encoding, Encoding::Utf16 | Encoding::Utf32) {
            let places = |c: char| encoding.writings(&c.to_string(), 3).unwrap().len();
            let count: usize = text.chars().map(places).product();
            let writings = |most| encoding.writings(&text, most).map(|all| all.len());
            assert_eq!(writings(count), Some(count), "{}", what());
            if count > 0 {
                assert_eq!(writings(count - 1), None, "{}", what());
            }
        }
    });
    assert!(written.get() > CASES as usize / 5, "{}", written.get());
}
