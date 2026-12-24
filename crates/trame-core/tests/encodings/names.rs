//! Every name of every encoding, whatever its capitals.
//!
//! The names of ISO 8859 are made here from their numbers; the others are
//! written out. Two names are of one encoding when `Encoding::named` gives
//! the same, and every encoding has at least one name here.

use std::collections::HashSet;

use trame_core::encoding::Encoding;

/// The names of each encoding that a list of its own holds.
const NAMES: &[&[&str]] = &[
    &[
        "ASCII", "US-ASCII", "US_ASCII", "IBM367", "cp367", "csASCII", "iso-ir-6",
    ],
    &[
        "UTF-8",
        "UTF8",
        "UTF_8",
        "ISO-10646/UTF-8",
        "ISO-10646/UTF8",
        "cp65001",
        "csUTF8",
        "unicode-1-1-utf-8",
        "unicode-2-0-utf-8",
    ],
    &["UTF-16", "UTF16", "UTF_16", "csUTF16"],
    &["UTF-32", "UTF32", "UTF_32", "csUTF32"],
    &["windows-1250", "cp1250", "cswindows1250"],
    &["windows-1251", "cp1251", "cswindows1251"],
    &["windows-1252", "cp1252", "cswindows1252"],
    &["windows-1253", "cp1253", "cswindows1253"],
    &["windows-1254", "cp1254", "cswindows1254"],
    &["windows-1255", "cp1255", "cswindows1255"],
    &["windows-1256", "cp1256", "cswindows1256"],
    &["windows-1257", "cp1257", "cswindows1257"],
    &["windows-1258", "cp1258", "cswindows1258"],
    &["IBM437", "cp437", "437", "csPC8CodePage437"],
    &["IBM866", "cp866", "866", "csIBM866"],
    &["KOI8-R", "KOI8_R", "csKOI8R"],
    &[
        "Shift_JIS",
        "Shift-JIS",
        "ShiftJIS",
        "S-JIS",
        "S_JIS",
        "SJIS",
        "PCK",
        "csShiftJIS",
        "windows-31j",
        "csWindows31J",
        "cp932",
        "MS932",
        "windows-932",
    ],
    &["EUC-JP", "eucJP", "EUC_JP", "csEUCPkdFmtJapanese"],
    &[
        "EUC-KR",
        "EUCKR",
        "EUC_KR",
        "csEUCKR",
        "korean",
        "iso-ir-149",
    ],
    &["Big5", "csBig5"],
    &["GB2312", "csGB2312", "EUC-CN", "EUC_CN", "eucCN"],
    &["GBK", "cp936", "MS936", "windows-936", "csGBK"],
    &["GB18030", "csGB18030"],
];

/// The names of an encoding whose units have an order: `#` stands for 16 or
/// 32, `@` for the order, `LE` or `BE`.
const WIDE: [&str; 8] = [
    "UTF-#@", "UTF#@", "UTF_#@", "UTF-#-@", "UTF#-@", "UTF_#_@", "UTF#_@", "csUTF#@",
];

/// The parts of ISO 8859: the number of each, the number of its Latin
/// alphabet, and its names that say neither.
const PARTS: [(u8, Option<u8>, &[&str]); 15] = [
    (
        1,
        Some(1),
        &[
            "csISOLatin1",
            "iso-ir-100",
            "IBM819",
            "cp819",
            "windows-28591",
        ],
    ),
    (
        2,
        Some(2),
        &["csISOLatin2", "iso-ir-101", "IBM1111", "windows-28592"],
    ),
    (3, Some(3), &["csISOLatin3", "iso-ir-109", "windows-28593"]),
    (4, Some(4), &["csISOLatin4", "iso-ir-110", "windows-28594"]),
    (
        5,
        None,
        &[
            "cyrillic",
            "csISOLatinCyrillic",
            "iso-ir-144",
            "windows-28595",
        ],
    ),
    (
        6,
        None,
        &[
            "arabic",
            "csISOLatinArabic",
            "iso-ir-127",
            "windows-28596",
            "ECMA-114",
            "ASMO-708",
        ],
    ),
    (
        7,
        None,
        &[
            "greek",
            "greek8",
            "csISOLatinGreek",
            "iso-ir-126",
            "windows-28597",
            "ECMA-118",
            "ELOT_928",
        ],
    ),
    (
        8,
        None,
        &["hebrew", "csISOLatinHebrew", "iso-ir-138", "windows-28598"],
    ),
    (9, Some(5), &["csISOLatin5", "iso-ir-148", "windows-28599"]),
    (10, Some(6), &["csISOLatin6", "iso-ir-157"]),
    (11, None, &["thai", "csTIS620", "TIS-620"]),
    (13, Some(7), &["csISO885913", "windows-28603"]),
    (14, Some(8), &["csISO885914", "iso-ir-199", "iso-celtic"]),
    (15, Some(9), &["csISO885915", "windows-28605"]),
    (16, Some(10), &["csISO885916"]),
];

/// The names of every encoding, one list for each.
fn every_name() -> Vec<Vec<String>> {
    let mut every: Vec<Vec<String>> = Vec::new();
    every.extend(
        NAMES
            .iter()
            .map(|names| names.iter().map(|name| name.to_string()).collect()),
    );
    for bits in ["16", "32"] {
        for order in ["LE", "BE"] {
            let name = |name: &&str| name.replace('#', bits).replace('@', order);
            every.push(WIDE.iter().map(name).collect());
        }
    }
    for (number, latin, others) in PARTS {
        let before = [
            "ISO-8859-",
            "ISO8859-",
            "ISO_8859-",
            "ISO8859",
            "ISO_8859_",
            "ISO8859_",
            "8859_",
            "8859-",
            "8859",
        ];
        let latins = ["latin", "latin-", "latin_", "L"];
        let mut names: Vec<String> = before
            .iter()
            .map(|before| format!("{before}{number}"))
            .collect();
        if let Some(latin) = latin {
            names.extend(latins.iter().map(|before| format!("{before}{latin}")));
        }
        names.extend(others.iter().map(|name| name.to_string()));
        every.push(names);
    }
    every
}

#[test]
fn every_name_of_an_encoding_is_known_whatever_its_capitals() {
    let mut encodings = HashSet::new();
    let mut names = HashSet::new();
    for one in every_name() {
        let first = Encoding::named(&one[0]);
        assert!(first.is_some(), "{}", one[0]);
        for name in &one {
            assert_eq!(Encoding::named(name), first, "{name}");
            assert_eq!(Encoding::named(&name.to_uppercase()), first, "{name}");
            assert_eq!(Encoding::named(&name.to_lowercase()), first, "{name}");
            // A name is the whole of it.
            for other in [format!(" {name}"), format!("{name} "), format!("{name}x")] {
                assert_eq!(Encoding::named(&other), None, "{other:?}");
            }
            assert!(names.insert(name.to_uppercase()), "{name} is there twice");
        }
        assert!(encodings.insert(first), "{} is there twice", one[0]);
    }
    assert_eq!(encodings.len(), NAMES.len() + 4 + PARTS.len());
}

#[test]
fn a_name_that_says_no_encoding_is_not_known() {
    let unknown = [
        "",
        " ",
        "-",
        "ISO",
        "ISO-",
        "ISO-8859",
        "ISO-8859-",
        "ISO-8859-0",
        // A part that was never made, and one past the last.
        "ISO-8859-12",
        "ISO-8859-17",
        "8859_12",
        // A number written another way.
        "ISO-8859-02",
        "ISO-8859-+2",
        "ISO-8859--2",
        "ISO-8859- 2",
        "ISO-8859-2 ",
        "ISO-8859-258",
        "ISO--8859-2",
        "ISO 8859-2",
        "latin",
        "latin0",
        "latin11",
        "latin01",
        "L",
        "L11",
        "L-1",
        "LATIN5X",
        "windows-1249",
        "windows-1259",
        "windows1252",
        "UTF",
        "UTF-7",
        "UTF-16ME",
        "IBM",
        "IBM43",
        "cp",
        "KOI8-U",
        "MACINTOSH",
        "ÀSCII",
        "ASCII\0",
        // Those that the suite of Kaitai makes up.
        "ASCII\\\\x",
        "UTF-8\\'x",
        "SJIS\\\"x",
        "IBM437\\nx",
    ];
    for name in unknown {
        assert_eq!(Encoding::named(name), None, "{name:?}");
    }
}
