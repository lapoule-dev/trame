//! The names of the encodings.
//!
//! A name is matched whatever the case of its letters, and is the whole of
//! what a description says: nothing is taken off it. The names are those
//! that Kaitai's compiler knows an encoding by, and for the encodings that
//! it hands to each language as they are named, those that the languages
//! know them by.

use super::Encoding;

/// The names of each encoding, in capitals. The first stands for it
/// ([`first`]); the other names of the parts of ISO 8859 that are written
/// with a number are read by [`part`].
const NAMES: [(Encoding, &[&str]); 42] = [
    (
        Encoding::Ascii,
        &[
            "ASCII", "US-ASCII", "US_ASCII", "IBM367", "CP367", "CSASCII", "ISO-IR-6",
        ],
    ),
    (
        Encoding::Utf8,
        &[
            "UTF-8",
            "UTF8",
            "UTF_8",
            "CP65001",
            "CSUTF8",
            "ISO-10646/UTF-8",
            "ISO-10646/UTF8",
            "UNICODE-1-1-UTF-8",
            "UNICODE-2-0-UTF-8",
        ],
    ),
    (
        Encoding::Utf16Le,
        &[
            "UTF-16LE",
            "UTF16LE",
            "UTF_16LE",
            "UTF-16-LE",
            "UTF16-LE",
            "UTF_16_LE",
            "UTF16_LE",
            "CSUTF16LE",
        ],
    ),
    (
        Encoding::Utf16Be,
        &[
            "UTF-16BE",
            "UTF16BE",
            "UTF_16BE",
            "UTF-16-BE",
            "UTF16-BE",
            "UTF_16_BE",
            "UTF16_BE",
            "CSUTF16BE",
        ],
    ),
    (Encoding::Utf16, &["UTF-16", "UTF16", "UTF_16", "CSUTF16"]),
    (
        Encoding::Utf32Le,
        &[
            "UTF-32LE",
            "UTF32LE",
            "UTF_32LE",
            "UTF-32-LE",
            "UTF32-LE",
            "UTF_32_LE",
            "UTF32_LE",
            "CSUTF32LE",
        ],
    ),
    (
        Encoding::Utf32Be,
        &[
            "UTF-32BE",
            "UTF32BE",
            "UTF_32BE",
            "UTF-32-BE",
            "UTF32-BE",
            "UTF_32_BE",
            "UTF32_BE",
            "CSUTF32BE",
        ],
    ),
    (Encoding::Utf32, &["UTF-32", "UTF32", "UTF_32", "CSUTF32"]),
    (
        Encoding::Latin1,
        &[
            "ISO-8859-1",
            "CSISOLATIN1",
            "ISO-IR-100",
            "IBM819",
            "CP819",
            "WINDOWS-28591",
        ],
    ),
    (
        Encoding::Iso8859_2,
        &[
            "ISO-8859-2",
            "CSISOLATIN2",
            "ISO-IR-101",
            "IBM1111",
            "WINDOWS-28592",
        ],
    ),
    (
        Encoding::Iso8859_3,
        &["ISO-8859-3", "CSISOLATIN3", "ISO-IR-109", "WINDOWS-28593"],
    ),
    (
        Encoding::Iso8859_4,
        &["ISO-8859-4", "CSISOLATIN4", "ISO-IR-110", "WINDOWS-28594"],
    ),
    (
        Encoding::Iso8859_5,
        &[
            "ISO-8859-5",
            "CYRILLIC",
            "CSISOLATINCYRILLIC",
            "ISO-IR-144",
            "WINDOWS-28595",
        ],
    ),
    (
        Encoding::Iso8859_6,
        &[
            "ISO-8859-6",
            "ARABIC",
            "CSISOLATINARABIC",
            "ISO-IR-127",
            "WINDOWS-28596",
            "ECMA-114",
            "ASMO-708",
        ],
    ),
    (
        Encoding::Iso8859_7,
        &[
            "ISO-8859-7",
            "GREEK",
            "GREEK8",
            "CSISOLATINGREEK",
            "ISO-IR-126",
            "WINDOWS-28597",
            "ECMA-118",
            "ELOT_928",
        ],
    ),
    (
        Encoding::Iso8859_8,
        &[
            "ISO-8859-8",
            "HEBREW",
            "CSISOLATINHEBREW",
            "ISO-IR-138",
            "WINDOWS-28598",
        ],
    ),
    (
        Encoding::Iso8859_9,
        &["ISO-8859-9", "CSISOLATIN5", "ISO-IR-148", "WINDOWS-28599"],
    ),
    (
        Encoding::Iso8859_10,
        &["ISO-8859-10", "CSISOLATIN6", "ISO-IR-157"],
    ),
    (
        Encoding::Iso8859_11,
        &["ISO-8859-11", "THAI", "CSTIS620", "TIS-620"],
    ),
    (
        Encoding::Iso8859_13,
        &["ISO-8859-13", "CSISO885913", "WINDOWS-28603"],
    ),
    (
        Encoding::Iso8859_14,
        &["ISO-8859-14", "CSISO885914", "ISO-IR-199", "ISO-CELTIC"],
    ),
    (
        Encoding::Iso8859_15,
        &["ISO-8859-15", "CSISO885915", "WINDOWS-28605"],
    ),
    (Encoding::Iso8859_16, &["ISO-8859-16", "CSISO885916"]),
    (
        Encoding::Windows1250,
        &["WINDOWS-1250", "CP1250", "CSWINDOWS1250"],
    ),
    (
        Encoding::Windows1251,
        &["WINDOWS-1251", "CP1251", "CSWINDOWS1251"],
    ),
    (
        Encoding::Windows1252,
        &["WINDOWS-1252", "CP1252", "CSWINDOWS1252"],
    ),
    (
        Encoding::Windows1253,
        &["WINDOWS-1253", "CP1253", "CSWINDOWS1253"],
    ),
    (
        Encoding::Windows1254,
        &["WINDOWS-1254", "CP1254", "CSWINDOWS1254"],
    ),
    (
        Encoding::Windows1255,
        &["WINDOWS-1255", "CP1255", "CSWINDOWS1255"],
    ),
    (
        Encoding::Windows1256,
        &["WINDOWS-1256", "CP1256", "CSWINDOWS1256"],
    ),
    (
        Encoding::Windows1257,
        &["WINDOWS-1257", "CP1257", "CSWINDOWS1257"],
    ),
    (
        Encoding::Windows1258,
        &["WINDOWS-1258", "CP1258", "CSWINDOWS1258"],
    ),
    (
        Encoding::Ibm437,
        &["IBM437", "CP437", "437", "CSPC8CODEPAGE437"],
    ),
    (Encoding::Ibm866, &["IBM866", "CP866", "866", "CSIBM866"]),
    (Encoding::Koi8R, &["KOI8-R", "KOI8_R", "CSKOI8R"]),
    (
        Encoding::ShiftJis,
        &[
            "SHIFT_JIS",
            "SHIFT-JIS",
            "SHIFTJIS",
            "S-JIS",
            "S_JIS",
            "SJIS",
            "PCK",
            "CSSHIFTJIS",
            "WINDOWS-31J",
            "CSWINDOWS31J",
            "CP932",
            "MS932",
            "WINDOWS-932",
        ],
    ),
    (
        Encoding::EucJp,
        &["EUC-JP", "EUCJP", "EUC_JP", "CSEUCPKDFMTJAPANESE"],
    ),
    (
        Encoding::EucKr,
        &[
            "EUC-KR",
            "EUCKR",
            "EUC_KR",
            "CSEUCKR",
            "KOREAN",
            "ISO-IR-149",
        ],
    ),
    (Encoding::Big5, &["BIG5", "CSBIG5"]),
    (
        Encoding::Gb2312,
        &["GB2312", "CSGB2312", "EUC-CN", "EUC_CN", "EUCCN"],
    ),
    (
        Encoding::Gbk,
        &["GBK", "CP936", "MS936", "WINDOWS-936", "CSGBK"],
    ),
    (Encoding::Gb18030, &["GB18030", "CSGB18030"]),
];

/// The parts of ISO 8859: the number of each, and the number that it has
/// among those of the Latin alphabet, 0 for the others.
const PARTS: [(Encoding, u8, u8); 15] = [
    (Encoding::Latin1, 1, 1),
    (Encoding::Iso8859_2, 2, 2),
    (Encoding::Iso8859_3, 3, 3),
    (Encoding::Iso8859_4, 4, 4),
    (Encoding::Iso8859_5, 5, 0),
    (Encoding::Iso8859_6, 6, 0),
    (Encoding::Iso8859_7, 7, 0),
    (Encoding::Iso8859_8, 8, 0),
    (Encoding::Iso8859_9, 9, 5),
    (Encoding::Iso8859_10, 10, 6),
    (Encoding::Iso8859_11, 11, 0),
    (Encoding::Iso8859_13, 13, 7),
    (Encoding::Iso8859_14, 14, 8),
    (Encoding::Iso8859_15, 15, 9),
    (Encoding::Iso8859_16, 16, 10),
];

/// The encoding that a name says.
pub(super) fn named(name: &str) -> Option<Encoding> {
    let said = |names: &[&str]| names.iter().any(|known| known.eq_ignore_ascii_case(name));
    let known = NAMES.iter().find(|(_, names)| said(names));
    known.map(|(encoding, _)| *encoding).or_else(|| part(name))
}

/// Every encoding.
pub(super) fn all() -> impl Iterator<Item = Encoding> {
    NAMES.iter().map(|(encoding, _)| *encoding)
}

/// The first name of an encoding.
pub(super) fn first(encoding: Encoding) -> &'static str {
    let own = |(known, _): &&(Encoding, &[&'static str])| *known == encoding;
    let found = NAMES.iter().find(own);
    found.expect("every encoding has a name").1[0]
}

/// The part of ISO 8859 that a name says by its number: `ISO-8859-2` with
/// or without `ISO`, and with `-`, `_` or nothing before each number; or
/// by its number among those of the Latin alphabet: `LATIN2`, `LATIN-2`,
/// `LATIN_2`, `L2`.
fn part(name: &str) -> Option<Encoding> {
    let name = name.to_ascii_uppercase();
    let latin = name.strip_prefix("LATIN").map(unmarked);
    if let Some(latin) = latin.or_else(|| name.strip_prefix('L')) {
        let latin = number(latin)?;
        let is = |(_, _, known): &&(Encoding, u8, u8)| *known == latin;
        return PARTS.iter().find(is).map(|(encoding, ..)| *encoding);
    }
    let rest = name.strip_prefix("ISO").map_or(&name[..], unmarked);
    let part = number(unmarked(rest.strip_prefix("8859")?))?;
    let is = |(_, known, _): &&(Encoding, u8, u8)| *known == part;
    PARTS.iter().find(is).map(|(encoding, ..)| *encoding)
}

/// What follows the mark that may stand before a number.
fn unmarked(rest: &str) -> &str {
    rest.strip_prefix(['-', '_']).unwrap_or(rest)
}

/// A number as it is written: no sign, and no zero before it.
fn number(written: &str) -> Option<u8> {
    let number: u8 = written.parse().ok().filter(|number| *number > 0)?;
    (number.to_string() == written).then_some(number)
}
