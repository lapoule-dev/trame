//! Text encodings: what the names that a description gives them mean, the
//! text that bytes are, and the bytes of a text.
//!
//! A name is matched whatever the case of its letters. These are known, and
//! no others:
//!
//! | Encoding | Names | Bytes that are not text |
//! |---|---|---|
//! | ASCII | `ASCII`, `US-ASCII` | a byte from 0x80 on |
//! | UTF-8 | `UTF-8`, `UTF8` | what RFC 3629 does not allow: a byte that starts or continues nothing, a character cut short or written longer than it needs, a surrogate, a number above U+10FFFF |
//! | UTF-16 | `UTF-16LE`, `UTF-16BE` | an odd number of bytes; a surrogate without its other half |
//! | ISO-8859-1 | `ISO-8859-1`, `ISO8859-1`, `LATIN1` | none: each byte is the character of its number |
//! | Code page 437 | `IBM437`, `CP437` | none |
//! | Windows-1251 | `WINDOWS-1251`, `CP1251` | 0x98 |
//! | Windows-1252 | `WINDOWS-1252`, `CP1252` | 0x81, 0x8D, 0x8F, 0x90, 0x9D |
//! | Shift_JIS | `SJIS`, `SHIFT_JIS` | 0x80, 0xA0, 0xFD, 0xFE, 0xFF; a first byte of two (0x81 to 0x9F, 0xE0 to 0xFC) that nothing follows, or that a byte outside 0x40 to 0x7E and 0x80 to 0xFC follows; a pair to which the table gives no character, those that start with 0xF0 to 0xF9 among them |
//!
//! UTF-16 is read in the order its name says, and a mark of order at its
//! start is a character as any other. `UTF-16` with no order is not known:
//! nothing says which order it is in.
//!
//! The four code pages are what the tables that Microsoft registered with
//! Unicode say, under
//! `https://www.unicode.org/Public/MAPPINGS/VENDORS/MICSFT/`: `PC/CP437.TXT`,
//! `WINDOWS/CP1251.TXT`, `WINDOWS/CP1252.TXT` and `WINDOWS/CP932.TXT`. A
//! byte that a table leaves undefined is not text: nothing is put in its
//! place. Their lower half is ASCII, the backslash and the tilde of code
//! page 932 included.
//!
//! Shift_JIS is code page 932, as in the Encoding Standard
//! (`https://encoding.spec.whatwg.org/#shift_jis`), which names it `sjis`
//! too: the pairs of its index are those of `CP932.TXT`. It is decoded by
//! `encoding_rs`, which follows that standard. Two things that the
//! standard decodes and that the table leaves undefined are not text here:
//! the byte 0x80, and the pairs that start with 0xF0 to 0xF9, which stand
//! for characters that each user defines.
//!
//! Decoding takes a time that grows as the number of bytes, and nothing in
//! it calls itself: the text of `n` bytes is at most `3 n` bytes of UTF-8.
//!
//! A text is written back as bytes only when no other bytes are this text:
//! then bytes are the text exactly when they are those bytes, and a
//! comparison of text is a comparison of bytes. That is every text an
//! encoding has, except in code page 932, where 396 characters stand at
//! two places of the table or at three: a text that holds one of them is
//! not written.

use std::collections::BTreeMap;
use std::sync::OnceLock;

/// An encoding of text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Encoding {
    Ascii,
    Utf8,
    Utf16Le,
    Utf16Be,
    /// ISO-8859-1.
    Latin1,
    /// Code page 437, of the IBM PC.
    Ibm437,
    Windows1251,
    Windows1252,
    /// Code page 932.
    ShiftJis,
}

/// The names of the encodings, in capitals.
const NAMES: [(&str, Encoding); 17] = [
    ("ASCII", Encoding::Ascii),
    ("US-ASCII", Encoding::Ascii),
    ("UTF-8", Encoding::Utf8),
    ("UTF8", Encoding::Utf8),
    ("UTF-16LE", Encoding::Utf16Le),
    ("UTF-16BE", Encoding::Utf16Be),
    ("ISO-8859-1", Encoding::Latin1),
    ("ISO8859-1", Encoding::Latin1),
    ("LATIN1", Encoding::Latin1),
    ("IBM437", Encoding::Ibm437),
    ("CP437", Encoding::Ibm437),
    ("WINDOWS-1251", Encoding::Windows1251),
    ("CP1251", Encoding::Windows1251),
    ("WINDOWS-1252", Encoding::Windows1252),
    ("CP1252", Encoding::Windows1252),
    ("SJIS", Encoding::ShiftJis),
    ("SHIFT_JIS", Encoding::ShiftJis),
];

/// The characters of the bytes from 0x80 on; 0 for a byte that is none.
type High = [u16; 128];

const IBM437: High = [
    0x00c7, 0x00fc, 0x00e9, 0x00e2, 0x00e4, 0x00e0, 0x00e5, 0x00e7, 0x00ea, 0x00eb, 0x00e8, 0x00ef,
    0x00ee, 0x00ec, 0x00c4, 0x00c5, 0x00c9, 0x00e6, 0x00c6, 0x00f4, 0x00f6, 0x00f2, 0x00fb, 0x00f9,
    0x00ff, 0x00d6, 0x00dc, 0x00a2, 0x00a3, 0x00a5, 0x20a7, 0x0192, 0x00e1, 0x00ed, 0x00f3, 0x00fa,
    0x00f1, 0x00d1, 0x00aa, 0x00ba, 0x00bf, 0x2310, 0x00ac, 0x00bd, 0x00bc, 0x00a1, 0x00ab, 0x00bb,
    0x2591, 0x2592, 0x2593, 0x2502, 0x2524, 0x2561, 0x2562, 0x2556, 0x2555, 0x2563, 0x2551, 0x2557,
    0x255d, 0x255c, 0x255b, 0x2510, 0x2514, 0x2534, 0x252c, 0x251c, 0x2500, 0x253c, 0x255e, 0x255f,
    0x255a, 0x2554, 0x2569, 0x2566, 0x2560, 0x2550, 0x256c, 0x2567, 0x2568, 0x2564, 0x2565, 0x2559,
    0x2558, 0x2552, 0x2553, 0x256b, 0x256a, 0x2518, 0x250c, 0x2588, 0x2584, 0x258c, 0x2590, 0x2580,
    0x03b1, 0x00df, 0x0393, 0x03c0, 0x03a3, 0x03c3, 0x00b5, 0x03c4, 0x03a6, 0x0398, 0x03a9, 0x03b4,
    0x221e, 0x03c6, 0x03b5, 0x2229, 0x2261, 0x00b1, 0x2265, 0x2264, 0x2320, 0x2321, 0x00f7, 0x2248,
    0x00b0, 0x2219, 0x00b7, 0x221a, 0x207f, 0x00b2, 0x25a0, 0x00a0,
];

const WINDOWS_1251: High = [
    0x0402, 0x0403, 0x201a, 0x0453, 0x201e, 0x2026, 0x2020, 0x2021, 0x20ac, 0x2030, 0x0409, 0x2039,
    0x040a, 0x040c, 0x040b, 0x040f, 0x0452, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014,
    0x0000, 0x2122, 0x0459, 0x203a, 0x045a, 0x045c, 0x045b, 0x045f, 0x00a0, 0x040e, 0x045e, 0x0408,
    0x00a4, 0x0490, 0x00a6, 0x00a7, 0x0401, 0x00a9, 0x0404, 0x00ab, 0x00ac, 0x00ad, 0x00ae, 0x0407,
    0x00b0, 0x00b1, 0x0406, 0x0456, 0x0491, 0x00b5, 0x00b6, 0x00b7, 0x0451, 0x2116, 0x0454, 0x00bb,
    0x0458, 0x0405, 0x0455, 0x0457, 0x0410, 0x0411, 0x0412, 0x0413, 0x0414, 0x0415, 0x0416, 0x0417,
    0x0418, 0x0419, 0x041a, 0x041b, 0x041c, 0x041d, 0x041e, 0x041f, 0x0420, 0x0421, 0x0422, 0x0423,
    0x0424, 0x0425, 0x0426, 0x0427, 0x0428, 0x0429, 0x042a, 0x042b, 0x042c, 0x042d, 0x042e, 0x042f,
    0x0430, 0x0431, 0x0432, 0x0433, 0x0434, 0x0435, 0x0436, 0x0437, 0x0438, 0x0439, 0x043a, 0x043b,
    0x043c, 0x043d, 0x043e, 0x043f, 0x0440, 0x0441, 0x0442, 0x0443, 0x0444, 0x0445, 0x0446, 0x0447,
    0x0448, 0x0449, 0x044a, 0x044b, 0x044c, 0x044d, 0x044e, 0x044f,
];

const WINDOWS_1252: High = [
    0x20ac, 0x0000, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021, 0x02c6, 0x2030, 0x0160, 0x2039,
    0x0152, 0x0000, 0x017d, 0x0000, 0x0000, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014,
    0x02dc, 0x2122, 0x0161, 0x203a, 0x0153, 0x0000, 0x017e, 0x0178, 0x00a0, 0x00a1, 0x00a2, 0x00a3,
    0x00a4, 0x00a5, 0x00a6, 0x00a7, 0x00a8, 0x00a9, 0x00aa, 0x00ab, 0x00ac, 0x00ad, 0x00ae, 0x00af,
    0x00b0, 0x00b1, 0x00b2, 0x00b3, 0x00b4, 0x00b5, 0x00b6, 0x00b7, 0x00b8, 0x00b9, 0x00ba, 0x00bb,
    0x00bc, 0x00bd, 0x00be, 0x00bf, 0x00c0, 0x00c1, 0x00c2, 0x00c3, 0x00c4, 0x00c5, 0x00c6, 0x00c7,
    0x00c8, 0x00c9, 0x00ca, 0x00cb, 0x00cc, 0x00cd, 0x00ce, 0x00cf, 0x00d0, 0x00d1, 0x00d2, 0x00d3,
    0x00d4, 0x00d5, 0x00d6, 0x00d7, 0x00d8, 0x00d9, 0x00da, 0x00db, 0x00dc, 0x00dd, 0x00de, 0x00df,
    0x00e0, 0x00e1, 0x00e2, 0x00e3, 0x00e4, 0x00e5, 0x00e6, 0x00e7, 0x00e8, 0x00e9, 0x00ea, 0x00eb,
    0x00ec, 0x00ed, 0x00ee, 0x00ef, 0x00f0, 0x00f1, 0x00f2, 0x00f3, 0x00f4, 0x00f5, 0x00f6, 0x00f7,
    0x00f8, 0x00f9, 0x00fa, 0x00fb, 0x00fc, 0x00fd, 0x00fe, 0x00ff,
];

impl Encoding {
    /// The encoding of this name, when it is known.
    pub fn named(name: &str) -> Option<Encoding> {
        let named = |(known, _): &&(&str, Encoding)| known.eq_ignore_ascii_case(name);
        NAMES.iter().find(named).map(|(_, encoding)| *encoding)
    }

    /// The text that these bytes are, or nothing when they are not text in
    /// this encoding.
    pub fn decode(self, bytes: &[u8]) -> Option<String> {
        match self {
            Encoding::Ascii => Some(bytes).filter(|bytes| bytes.is_ascii()).map(latin1),
            Encoding::Utf8 => std::str::from_utf8(bytes).ok().map(str::to_string),
            Encoding::Utf16Le => utf16(bytes, u16::from_le_bytes),
            Encoding::Utf16Be => utf16(bytes, u16::from_be_bytes),
            Encoding::Latin1 => Some(latin1(bytes)),
            Encoding::Ibm437 => page(&IBM437, bytes),
            Encoding::Windows1251 => page(&WINDOWS_1251, bytes),
            Encoding::Windows1252 => page(&WINDOWS_1252, bytes),
            Encoding::ShiftJis => shift_jis(bytes),
        }
    }

    /// The bytes of a text: the only ones that are this text in this
    /// encoding. Nothing when the encoding cannot write the text, or can
    /// write it in more than one way.
    ///
    /// Only code page 932 writes a character in more than one way: 396 of
    /// its characters stand at two places of its table, or at three.
    pub fn encode(self, text: &str) -> Option<Vec<u8>> {
        let units = |order: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(order).collect();
        match self {
            Encoding::Ascii => Some(text).filter(|text| text.is_ascii()).map(Into::into),
            Encoding::Utf8 => Some(text.into()),
            Encoding::Utf16Le => Some(units(u16::to_le_bytes)),
            Encoding::Utf16Be => Some(units(u16::to_be_bytes)),
            Encoding::Latin1 => text.chars().map(|c| u8::try_from(c).ok()).collect(),
            Encoding::Ibm437 => text.chars().map(|c| byte_of(&IBM437, c)).collect(),
            Encoding::Windows1251 => text.chars().map(|c| byte_of(&WINDOWS_1251, c)).collect(),
            Encoding::Windows1252 => text.chars().map(|c| byte_of(&WINDOWS_1252, c)).collect(),
            Encoding::ShiftJis => {
                let mut bytes = Vec::new();
                for c in text.chars() {
                    bytes.extend(shift_jis_units().get(&c)?.as_ref()?);
                }
                Some(bytes)
            }
        }
    }
}

/// Each byte as the character of its number.
fn latin1(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| char::from(*byte)).collect()
}

/// Pairs of bytes as the units of UTF-16, in an order.
fn utf16(bytes: &[u8], order: fn([u8; 2]) -> u16) -> Option<String> {
    let (pairs, rest) = bytes.as_chunks::<2>();
    let units = pairs.iter().map(|pair| order(*pair));
    let text = char::decode_utf16(units).collect::<Result<String, _>>();
    text.ok().filter(|_| rest.is_empty())
}

/// The character of a byte in a code page of one byte: ASCII, then the
/// table.
fn char_of(high: &High, byte: u8) -> Option<char> {
    let Some(at) = byte.checked_sub(0x80).map(usize::from) else {
        return Some(char::from(byte));
    };
    match high[at] {
        0 => None,
        code => char::from_u32(u32::from(code)),
    }
}

/// The byte of a character in a code page of one byte. No character stands
/// twice in a table.
fn byte_of(high: &High, c: char) -> Option<u8> {
    if c.is_ascii() {
        return u8::try_from(c).ok();
    }
    (0x80..=u8::MAX).find(|byte| char_of(high, *byte) == Some(c))
}

/// The text of bytes in a code page of one byte.
fn page(high: &High, bytes: &[u8]) -> Option<String> {
    bytes.iter().map(|byte| char_of(high, *byte)).collect()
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

/// The bytes of each character of code page 932, one or two; none for a
/// character that stands at several places of the table. It is found by
/// decoding every byte and every pair, once.
fn shift_jis_units() -> &'static BTreeMap<char, Option<Vec<u8>>> {
    static UNITS: OnceLock<BTreeMap<char, Option<Vec<u8>>>> = OnceLock::new();
    UNITS.get_or_init(|| {
        let mut units = BTreeMap::new();
        let all = || 0..=u8::MAX;
        let pairs = all().flat_map(|first| all().map(move |second| vec![first, second]));
        for unit in all().map(|byte| vec![byte]).chain(pairs) {
            let text = shift_jis(&unit).unwrap_or_default();
            let mut chars = text.chars();
            // Two bytes that are two characters are no pair.
            if let (Some(c), None) = (chars.next(), chars.next()) {
                let twice = |known: &mut Option<Vec<u8>>| *known = None;
                units.entry(c).and_modify(twice).or_insert(Some(unit));
            }
        }
        units
    })
}
