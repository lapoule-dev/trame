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
//! | UTF-16LE, UTF-16BE, UTF-16 | an odd number of bytes; a surrogate without its other half |
//! | UTF-32LE, UTF-32BE, UTF-32 | bytes that are not four by four; a surrogate, a number above U+10FFFF |
//! | ISO-8859-1 to ISO-8859-16, but ISO-8859-12 | a byte that the table has no character for: none in most of them |
//! | Windows-1250 to Windows-1258 | the same: 0x98 in Windows-1251; 0x81, 0x8D, 0x8F, 0x90 and 0x9D in Windows-1252 |
//! | Code pages 437 and 866, KOI8-R | none |
//! | Shift_JIS, Windows-31J | 0x80, 0xA0, 0xFD, 0xFE, 0xFF; a first byte of two (0x81 to 0x9F, 0xE0 to 0xFC) that nothing follows, or that a byte outside 0x40 to 0x7E and 0x80 to 0xFC follows; a pair to which the table gives no character, those that start with 0xF0 to 0xF9 among them |
//! | EUC-JP, EUC-KR, Big5, GB2312, GBK | the same, by the bytes and the table of each: a byte that is no character alone, a character cut short, a pair that has none |
//! | GB18030 | 0x80 and 0xFF; a character cut short; four bytes that are the number of no character |
//!
//! UTF-16 and UTF-32 are read in the order that the name says, and a mark
//! of order at the start is then a character as any other (U+FEFF). When
//! the name says no order, a mark at the start does and is not part of the
//! text: one mark, what follows it is text. Without a mark the high byte
//! comes first, as RFC 2781 has it and as Java and Perl read it; Python and
//! the C library of GNU take the order of the machine they run on.
//!
//! The encodings of one byte are in one table, in the module `pages`: what
//! Python and Java give for each byte, which is what the standards of ISO
//! and the tables that Microsoft registered with Unicode say. A byte that
//! a table leaves undefined is not text: nothing is put in its place.
//! Their lower half is ASCII, and so is that of code page 932, the
//! backslash and the tilde included.
//!
//! The encodings of one byte or several, those of Chinese, Japanese and
//! Korean, are in the module `several`, which says what table each has
//! where tools do not agree. Shift_JIS is code page 932, that is
//! Windows-31J, as in the Encoding Standard
//! (`https://encoding.spec.whatwg.org/#shift_jis`), in JavaScript, Go, Rust
//! and C#: the pairs of its index are those of `WINDOWS/CP932.TXT` under
//! `https://www.unicode.org/Public/MAPPINGS/VENDORS/MICSFT/`. Python,
//! Java, Ruby and Perl read the characters of JIS X 0208 alone under this
//! name, five marks of which are others (0x8160 is U+301C there and U+FF5E
//! here), and have code page 932 under its own. GB2312 is that standard
//! and no more, as in Python and Java; the Encoding Standard reads GBK
//! under this name.
//!
//! Decoding takes a time that grows as the number of bytes, and nothing in
//! it calls itself: the text of `n` bytes is at most `3 n` bytes of UTF-8.
//!
//! A text is written back as bytes only when no other bytes are this text:
//! then bytes are the text exactly when they are those bytes, and a
//! comparison of text is a comparison of bytes. That is every text an
//! encoding has, except in code page 932, where 396 characters stand at
//! two places of the table or at three, and in Big5, where four do: a text
//! that holds one of them is not written. Neither is any text in an
//! encoding that says no order: it may have the mark of one order before
//! it, that of the other, or none. All that a text can be is then asked
//! for ([`Encoding::writings`]): bytes are the text when they are one of
//! these.

mod names;
mod pages;
mod several;

use pages::{High, byte_of, char_of};
use serde::{Deserialize, Serialize, Serializer};

/// An encoding of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Encoding {
    Ascii,
    Utf8,
    Utf16Le,
    Utf16Be,
    /// UTF-16 in the order that the text says at its start.
    Utf16,
    Utf32Le,
    Utf32Be,
    /// UTF-32 in the order that the text says at its start.
    Utf32,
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
    /// Code page 932, by the name of Shift_JIS or by its own.
    ShiftJis,
    EucJp,
    EucKr,
    Big5,
    Gb2312,
    Gbk,
    Gb18030,
}

/// An encoding as a description names it, which may be known or not.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(from = "String")]
pub struct Charset {
    name: String,
    known: Option<Encoding>,
}

impl Charset {
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn known(&self) -> Option<Encoding> {
        self.known
    }
}

/// Written as its name, which says the rest.
impl Serialize for Charset {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        self.name.serialize(to)
    }
}

impl<N: Into<String>> From<N> for Charset {
    fn from(name: N) -> Charset {
        let name = name.into();
        let known = Encoding::named(&name);
        Charset { name, known }
    }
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
            Encoding::Utf32Le => Form::Utf32(Order::Little),
            Encoding::Utf32Be => Form::Utf32(Order::Big),
            Encoding::Utf16 => Form::Marked(&UTF_16),
            Encoding::Utf32 => Form::Marked(&UTF_32),
            Encoding::ShiftJis
            | Encoding::EucJp
            | Encoding::EucKr
            | Encoding::Big5
            | Encoding::Gb2312
            | Encoding::Gbk
            | Encoding::Gb18030 => Form::Several,
            _ => Form::Page(pages::page(self)),
        }
    }

    /// Whether each byte is a character in it, or none.
    pub(crate) fn is_of_one_byte(self) -> bool {
        matches!(self.form(), Form::Page(_))
    }

    /// The marks of order that a text may start with, and none, each with
    /// the encoding of what follows it: when the name says no order.
    pub(crate) fn marks(self) -> Option<&'static Marks> {
        match self.form() {
            Form::Marked(ways) => Some(ways),
            _ => None,
        }
    }

    /// How many bytes the character that starts with these bytes is, where
    /// one is a byte or several by a table: the second byte matters in
    /// GB18030 alone.
    pub(crate) fn width(self, first: u8, second: Option<u8>) -> usize {
        several::length(self, first, second)
    }

    /// Whether no text has two writings in it: two strings are then the
    /// same when their bytes are, and only then.
    pub(crate) fn writes_once(self) -> bool {
        match self.form() {
            Form::Marked(_) => false,
            Form::Several => !several::writes_twice(self),
            _ => true,
        }
    }

    /// Every encoding.
    pub fn all() -> impl Iterator<Item = Encoding> {
        names::all()
    }

    /// The first of its names. It is what stands for the encoding in keys
    /// and in stored code, so it does not change.
    pub fn name(self) -> &'static str {
        names::first(self)
    }

    /// The text that these bytes are, or nothing when they are not text in
    /// this encoding.
    pub fn decode(self, bytes: &[u8]) -> Option<String> {
        match self.form() {
            Form::Page(high) => bytes.iter().map(|byte| char_of(high, *byte)).collect(),
            Form::Utf8 => utf8(bytes).map(str::to_string),
            Form::Utf16(order) => utf16(bytes, order),
            Form::Utf32(order) => utf32(bytes, order),
            Form::Marked(ways) => {
                let mut ways = ways.iter();
                let (rest, order) =
                    ways.find_map(|(mark, order)| Some((bytes.strip_prefix(*mark)?, order)))?;
                order.decode(rest)
            }
            Form::Several => several::decode(self, bytes),
        }
    }

    /// The bytes of a text: the only ones that are this text in this
    /// encoding. Nothing when the encoding cannot write the text, or can
    /// write it in more than one way.
    ///
    /// Code page 932 and Big5 write some characters in more than one way,
    /// and an encoding that says no order every text.
    pub fn encode(self, text: &str) -> Option<Vec<u8>> {
        match self.form() {
            Form::Page(high) => text.chars().map(|c| byte_of(high, c)).collect(),
            Form::Utf8 => Some(text.into()),
            Form::Utf16(order) => {
                let units = text.encode_utf16();
                Some(units.flat_map(|unit| order.of_two(unit)).collect())
            }
            Form::Utf32(order) => {
                let characters = text.chars().map(u32::from);
                Some(characters.flat_map(|c| order.of_four(c)).collect())
            }
            // With the mark of an order, that of the other, or none.
            Form::Marked(_) => None,
            Form::Several => {
                let mut bytes = Vec::new();
                for c in text.chars() {
                    match &several::writings(self, c)[..] {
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
    /// characters that each stand at two places has 2 to the `n`. It takes
    /// a time that grows as the text does, and as `most`.
    pub fn writings(self, text: &str, most: usize) -> Option<Vec<Vec<u8>>> {
        match self.form() {
            Form::Several => {}
            Form::Marked(ways) => {
                let way = |(mark, order): &(&[u8], Encoding)| {
                    let written = [mark, &order.encode(text)?[..]].concat();
                    // A text that starts with a mark needs one before it.
                    let is = self.decode(&written).as_deref() == Some(text);
                    is.then_some(written)
                };
                let writings: Vec<_> = ways.iter().filter_map(way).collect();
                return Some(writings).filter(|writings| writings.len() <= most);
            }
            _ => {
                let only: Vec<_> = self.encode(text).into_iter().collect();
                return Some(only).filter(|only| only.len() <= most);
            }
        }
        let units: Vec<_> = text.chars().map(|c| several::writings(self, c)).collect();
        if units.iter().any(Vec::is_empty) {
            return Some(Vec::new());
        }
        let mut ways = std::iter::once(1).chain(units.iter().map(Vec::len));
        ways.try_fold(1, |all, here| Some(all * here).filter(|all| *all <= most))?;
        let mut writings = vec![Vec::new()];
        for units in units {
            if let [only] = &units[..] {
                writings.iter_mut().for_each(|written| written.extend(only));
                continue;
            }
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
    /// Four bytes for each character.
    Utf32(Order),
    /// In an order that a mark at the start says: each mark, with the
    /// encoding of what follows it, the first that is there being taken.
    Marked(&'static Marks),
    /// One byte or several, by tables of their own.
    Several,
}

/// The marks of order of an encoding, then no mark.
pub(crate) type Marks = [(&'static [u8], Encoding); 3];

const UTF_16: Marks = [
    (&[0xff, 0xfe], Encoding::Utf16Le),
    (&[0xfe, 0xff], Encoding::Utf16Be),
    (&[], Encoding::Utf16Be),
];

const UTF_32: Marks = [
    (&[0xff, 0xfe, 0, 0], Encoding::Utf32Le),
    (&[0, 0, 0xfe, 0xff], Encoding::Utf32Be),
    (&[], Encoding::Utf32Be),
];

/// Which byte of a unit comes first.
#[derive(Clone, Copy)]
enum Order {
    Little,
    Big,
}

impl Order {
    fn two(self, unit: [u8; 2]) -> u16 {
        match self {
            Order::Little => u16::from_le_bytes(unit),
            Order::Big => u16::from_be_bytes(unit),
        }
    }

    fn of_two(self, unit: u16) -> [u8; 2] {
        match self {
            Order::Little => unit.to_le_bytes(),
            Order::Big => unit.to_be_bytes(),
        }
    }

    fn four(self, unit: [u8; 4]) -> u32 {
        match self {
            Order::Little => u32::from_le_bytes(unit),
            Order::Big => u32::from_be_bytes(unit),
        }
    }

    fn of_four(self, unit: u32) -> [u8; 4] {
        match self {
            Order::Little => unit.to_le_bytes(),
            Order::Big => unit.to_be_bytes(),
        }
    }
}

/// Pairs of bytes as the units of UTF-16, in an order.
fn utf16(bytes: &[u8], order: Order) -> Option<String> {
    let (pairs, rest) = bytes.as_chunks::<2>();
    let units = pairs.iter().map(|pair| order.two(*pair));
    let text = char::decode_utf16(units).collect::<Result<String, _>>();
    text.ok().filter(|_| rest.is_empty())
}

/// Four bytes for each character, in an order.
fn utf32(bytes: &[u8], order: Order) -> Option<String> {
    let (units, rest) = bytes.as_chunks::<4>();
    let characters = units.iter().map(|unit| char::from_u32(order.four(*unit)));
    let text: Option<String> = characters.collect();
    text.filter(|_| rest.is_empty())
}

/// These bytes as text, when they are UTF-8.
pub(crate) fn utf8(bytes: &[u8]) -> Option<&str> {
    // Under one block there is nothing to win, and a call to lose.
    match bytes.len() < 64 {
        true => str::from_utf8(bytes).ok(),
        false => simdutf8::basic::from_utf8(bytes).ok(),
    }
}

#[cfg(test)]
mod tests {
    use trame_testing::drawn::{Choices, drawn};

    use super::utf8;

    /// Characters of each length, some of them cut or with a byte that is
    /// not theirs, beside what the standard library says.
    #[test]
    fn bytes_are_text_when_the_standard_library_says_so() {
        drawn(20_000, 90, |c: &mut Choices| {
            let characters = (0..c.below(80)).map(|_| c.pick(&['a', '\u{7f}', 'é', '€', '😀']));
            let mut bytes = characters.collect::<String>().into_bytes();
            if !bytes.is_empty() && c.one_in(2) {
                let at = c.below(bytes.len());
                match c.one_in(2) {
                    true => bytes.truncate(at),
                    false => bytes[at] = c.byte(),
                }
            }
            assert_eq!(utf8(&bytes), str::from_utf8(&bytes).ok(), "{bytes:x?}");
        });
    }
}
