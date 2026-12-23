//! Text encodings: what the names that a description gives them mean, the
//! text that bytes are, and the bytes of a text.
//!
//! A name is matched whatever the case of its letters, by the list of the
//! module `names`. These are known, and no others:
//!
//! | Encoding | Bytes that are not text |
//! |---|---|
//! | ASCII | a byte from 0x80 on |
//! | UTF-8 | what RFC 3629 does not allow: a byte that starts or continues nothing, a character cut short or written longer than it needs, a surrogate, a number above U+10FFFF |
//! | UTF-16LE, UTF-16BE | an odd number of bytes; a surrogate without its other half |
//! | ISO-8859-1 to ISO-8859-16, but ISO-8859-12 | a byte that the table has no character for: none in most of them |
//! | Windows-1250 to Windows-1258 | the same: 0x98 in Windows-1251; 0x81, 0x8D, 0x8F, 0x90 and 0x9D in Windows-1252 |
//! | Code pages 437 and 866, KOI8-R | none |
//! | Shift_JIS | 0x80, 0xA0, 0xFD, 0xFE, 0xFF; a first byte of two (0x81 to 0x9F, 0xE0 to 0xFC) that nothing follows, or that a byte outside 0x40 to 0x7E and 0x80 to 0xFC follows; a pair to which the table gives no character, those that start with 0xF0 to 0xF9 among them |
//!
//! UTF-16 is read in the order its name says, and a mark of order at its
//! start is a character as any other. `UTF-16` with no order is not known:
//! nothing says which order it is in.
//!
//! The encodings of one byte are in one table, in the module `pages`: what
//! Python and Java give for each byte, which is what the standards of ISO
//! and the tables that Microsoft registered with Unicode say. A byte that
//! a table leaves undefined is not text: nothing is put in its place.
//! Their lower half is ASCII, and so is that of code page 932, the
//! backslash and the tilde included.
//!
//! Shift_JIS is code page 932, as in the Encoding Standard
//! (`https://encoding.spec.whatwg.org/#shift_jis`), which names it `sjis`
//! too: the pairs of its index are those of `WINDOWS/CP932.TXT` under
//! `https://www.unicode.org/Public/MAPPINGS/VENDORS/MICSFT/`. It is
//! decoded by `encoding_rs`, which follows that standard. Two things that
//! the standard decodes and that the table leaves undefined are not text
//! here: the byte 0x80, and the pairs that start with 0xF0 to 0xF9, which
//! stand for characters that each user defines.
//!
//! Decoding takes a time that grows as the number of bytes, and nothing in
//! it calls itself: the text of `n` bytes is at most `3 n` bytes of UTF-8.
//!
//! A text is written back as bytes only when no other bytes are this text:
//! then bytes are the text exactly when they are those bytes, and a
//! comparison of text is a comparison of bytes. That is every text an
//! encoding has, except in code page 932, where 396 characters stand at
//! two places of the table or at three: a text that holds one of them is
//! not written. All that it can be is then asked for ([`Encoding::writings`]):
//! bytes are the text when they are one of these.

mod names;
mod pages;

use std::collections::BTreeMap;
use std::sync::OnceLock;

use pages::{High, byte_of, char_of};

/// An encoding of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Encoding {
    Ascii,
    Utf8,
    Utf16Le,
    Utf16Be,
    /// ISO-8859-1.
    Latin1,
    Iso8859_2,
    Iso8859_3,
    Iso8859_4,
    Iso8859_5,
    Iso8859_6,
    Iso8859_7,
    Iso8859_8,
    Iso8859_9,
    Iso8859_10,
    Iso8859_11,
    Iso8859_13,
    Iso8859_14,
    Iso8859_15,
    Iso8859_16,
    Windows1250,
    Windows1251,
    Windows1252,
    Windows1253,
    Windows1254,
    Windows1255,
    Windows1256,
    Windows1257,
    Windows1258,
    /// Code page 437, of the IBM PC.
    Ibm437,
    /// Code page 866, Cyrillic.
    Ibm866,
    Koi8R,
    /// Code page 932.
    ShiftJis,
}

impl Encoding {
    /// The encoding of this name, when it is known.
    pub fn named(name: &str) -> Option<Encoding> {
        names::named(name)
    }

    /// How its characters are written.
    fn form(self) -> Form {
        match self {
            Encoding::Utf8 => Form::Utf8,
            Encoding::Utf16Le => Form::Utf16(Order::Little),
            Encoding::Utf16Be => Form::Utf16(Order::Big),
            Encoding::ShiftJis => Form::ShiftJis,
            _ => Form::Page(pages::page(self)),
        }
    }

    /// Whether each byte is a character in it, or none.
    pub(crate) fn is_of_one_byte(self) -> bool {
        matches!(self.form(), Form::Page(_))
    }

    /// The text that these bytes are, or nothing when they are not text in
    /// this encoding.
    pub fn decode(self, bytes: &[u8]) -> Option<String> {
        match self.form() {
            Form::Page(high) => bytes.iter().map(|byte| char_of(high, *byte)).collect(),
            Form::Utf8 => std::str::from_utf8(bytes).ok().map(str::to_string),
            Form::Utf16(order) => utf16(bytes, order),
            Form::ShiftJis => shift_jis(bytes),
        }
    }

    /// The bytes of a text: the only ones that are this text in this
    /// encoding. Nothing when the encoding cannot write the text, or can
    /// write it in more than one way.
    ///
    /// Only code page 932 writes a character in more than one way: 396 of
    /// its characters stand at two places of its table, or at three.
    pub fn encode(self, text: &str) -> Option<Vec<u8>> {
        match self.form() {
            Form::Page(high) => text.chars().map(|c| byte_of(high, c)).collect(),
            Form::Utf8 => Some(text.into()),
            Form::Utf16(order) => Some(text.encode_utf16().flat_map(|u| order.write(u)).collect()),
            Form::ShiftJis => {
                let mut bytes = Vec::new();
                for c in text.chars() {
                    match &shift_jis_units().get(&c)?[..] {
                        [only] => bytes.extend(only),
                        _ => return None,
                    }
                }
                Some(bytes)
            }
        }
    }

    /// All the bytes that are a text: none when the encoding cannot write
    /// it. Nothing when there are more than `most`: a text of `n`
    /// characters that each stand at two places has 2 to the `n`.
    pub fn writings(self, text: &str, most: usize) -> Option<Vec<Vec<u8>>> {
        let Form::ShiftJis = self.form() else {
            let only: Vec<_> = self.encode(text).into_iter().collect();
            return Some(only).filter(|only| only.len() <= most);
        };
        let units = |c: char| shift_jis_units().get(&c);
        if text.chars().any(|c| units(c).is_none()) {
            return Some(Vec::new());
        }
        let ways = text.chars().filter_map(units).map(Vec::len);
        let mut ways = std::iter::once(1).chain(ways);
        ways.try_fold(1, |all, here| Some(all * here).filter(|all| *all <= most))?;
        let mut writings = vec![Vec::new()];
        for units in text.chars().filter_map(units) {
            let then = |before: &Vec<u8>| {
                let before = before.clone();
                units.iter().map(move |unit| [&before[..], unit].concat())
            };
            writings = writings.iter().flat_map(then).collect();
        }
        Some(writings)
    }
}

/// How the characters of an encoding are written.
enum Form {
    /// One byte for each: ASCII, then a table.
    Page(&'static High),
    Utf8,
    /// Units of two bytes, one or two for a character.
    Utf16(Order),
    ShiftJis,
}

/// Which byte of a unit comes first.
#[derive(Clone, Copy)]
enum Order {
    Little,
    Big,
}

impl Order {
    fn read(self, unit: [u8; 2]) -> u16 {
        match self {
            Order::Little => u16::from_le_bytes(unit),
            Order::Big => u16::from_be_bytes(unit),
        }
    }

    fn write(self, unit: u16) -> [u8; 2] {
        match self {
            Order::Little => unit.to_le_bytes(),
            Order::Big => unit.to_be_bytes(),
        }
    }
}

/// Pairs of bytes as the units of UTF-16, in an order.
fn utf16(bytes: &[u8], order: Order) -> Option<String> {
    let (pairs, rest) = bytes.as_chunks::<2>();
    let units = pairs.iter().map(|pair| order.read(*pair));
    let text = char::decode_utf16(units).collect::<Result<String, _>>();
    text.ok().filter(|_| rest.is_empty())
}

/// The text of bytes in code page 932.
fn shift_jis(bytes: &[u8]) -> Option<String> {
    let text = encoding_rs::SHIFT_JIS.decode_without_bom_handling_and_without_replacement(bytes)?;
    // What the standard gives where the table says nothing: the byte 0x80
    // as the character of its number, and the pairs left to each user as
    // private characters.
    let made_up = |c: char| c == '\u{80}' || ('\u{e000}'..='\u{e757}').contains(&c);
    Some(text.into_owned()).filter(|text| !text.contains(made_up))
}

/// The bytes of each character of code page 932, one or two, at each place
/// of the table where it stands. They are found by decoding every byte and
/// every pair, once.
fn shift_jis_units() -> &'static BTreeMap<char, Vec<Vec<u8>>> {
    static UNITS: OnceLock<BTreeMap<char, Vec<Vec<u8>>>> = OnceLock::new();
    UNITS.get_or_init(|| {
        let mut units: BTreeMap<char, Vec<Vec<u8>>> = BTreeMap::new();
        let all = || 0..=u8::MAX;
        let pairs = all().flat_map(|first| all().map(move |second| vec![first, second]));
        for unit in all().map(|byte| vec![byte]).chain(pairs) {
            let text = shift_jis(&unit).unwrap_or_default();
            let mut chars = text.chars();
            // Two bytes that are two characters are no pair.
            if let (Some(c), None) = (chars.next(), chars.next()) {
                units.entry(c).or_default().push(unit);
            }
        }
        units
    })
}
