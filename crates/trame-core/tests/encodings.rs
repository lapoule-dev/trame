//! Text encodings: the names that are known, the bytes that are text in
//! each, the text they are, and the bytes of a text.
//!
//! The code pages of one byte are checked byte by byte against the
//! characters of the tables that Microsoft registered with Unicode
//! (`https://www.unicode.org/Public/MAPPINGS/VENDORS/MICSFT/`:
//! `PC/CP437.TXT`, `WINDOWS/CP1251.TXT`, `WINDOWS/CP1252.TXT`), written
//! out here as characters, and the two of Windows against the tables of
//! the Encoding Standard as well, which `encoding_rs` holds. Code page 932
//! is checked against what `WINDOWS/CP932.TXT` says: the bytes that are
//! characters alone, how many pairs are characters and how many characters
//! they are, and the characters at given places of the table.
//!
//! The bytes of Kaitai's test suite are read from its submodule when it is
//! there. Everything else is written for this file.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use trame_core::encoding::Encoding;
use trame_core::json::json;
use trame_core::lower::{Cut, Ender, Field, Lowered, Reading};
use trame_core::plan::{Parsed, Plan, Span};

/// The text of bytes in the encoding of this name.
fn text(name: &str, bytes: &[u8]) -> Option<String> {
    let encoding = Encoding::named(name).unwrap_or_else(|| panic!("{name} is not known"));
    encoding.decode(bytes)
}

/// The bytes of a text in the encoding of this name.
fn bytes_of(name: &str, text: &str) -> Option<Vec<u8>> {
    let encoding = Encoding::named(name).unwrap_or_else(|| panic!("{name} is not known"));
    encoding.encode(text)
}

/// The characters of the bytes from 0x80 on, sixteen to a row; `\0` for a
/// byte that the table leaves undefined.
type High = [&'static str; 8];

const CP437: High = [
    "ÇüéâäàåçêëèïîìÄÅ",
    "ÉæÆôöòûùÿÖÜ¢£¥₧ƒ",
    "áíóúñÑªº¿⌐¬½¼¡«»",
    "░▒▓│┤╡╢╖╕╣║╗╝╜╛┐",
    "└┴┬├─┼╞╟╚╔╩╦╠═╬╧",
    "╨╤╥╙╘╒╓╫╪┘┌█▄▌▐▀",
    "αßΓπΣσµτΦΘΩδ∞φε∩",
    "≡±≥≤⌠⌡÷≈°∙·√ⁿ²■\u{a0}",
];

const CP1251: High = [
    "ЂЃ‚ѓ„…†‡€‰Љ‹ЊЌЋЏ",
    "ђ‘’“”•–—\0™љ›њќћџ",
    "\u{a0}ЎўЈ¤Ґ¦§Ё©Є«¬\u{ad}®Ї",
    "°±Ііґµ¶·ё№є»јЅѕї",
    "АБВГДЕЖЗИЙКЛМНОП",
    "РСТУФХЦЧШЩЪЫЬЭЮЯ",
    "абвгдежзийклмноп",
    "рстуфхцчшщъыьэюя",
];

const CP1252: High = [
    "€\0‚ƒ„…†‡ˆ‰Š‹Œ\0Ž\0",
    "\0‘’“”•–—˜™š›œ\0žŸ",
    "\u{a0}¡¢£¤¥¦§¨©ª«¬\u{ad}®¯",
    "°±²³´µ¶·¸¹º»¼½¾¿",
    "ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏ",
    "ÐÑÒÓÔÕÖ×ØÙÚÛÜÝÞß",
    "àáâãäåæçèéêëìíîï",
    "ðñòóôõö÷øùúûüýþÿ",
];

/// The character of each byte in a table: ASCII, then the rows.
fn table(high: &High) -> Vec<Option<char>> {
    let high: Vec<char> = high.iter().flat_map(|row| row.chars()).collect();
    assert_eq!(high.len(), 128);
    let ascii = (0..0x80u8).map(|byte| Some(char::from(byte)));
    let high = high.iter().map(|c| Some(*c).filter(|c| *c != '\0'));
    ascii.chain(high).collect()
}

#[test]
fn a_name_is_known_whatever_its_case_and_no_other_is() {
    let known = [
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
    for (name, encoding) in known {
        assert_eq!(Encoding::named(name), Some(encoding), "{name}");
        let lower = name.to_ascii_lowercase();
        assert_eq!(Encoding::named(&lower), Some(encoding), "{lower}");
        // A name is the whole of it.
        for other in [format!(" {name}"), format!("{name} "), format!("{name}x")] {
            assert_eq!(Encoding::named(&other), None, "{other:?}");
        }
        assert_eq!(Encoding::named(&name[1..]), None, "{}", &name[1..]);
    }
    // As the two repositories of Kaitai write them.
    assert_eq!(Encoding::named("utf-16be"), Some(Encoding::Utf16Be));
    assert_eq!(Encoding::named("cp437"), Some(Encoding::Ibm437));
    assert_eq!(Encoding::named("cp1251"), Some(Encoding::Windows1251));
    assert_eq!(Encoding::named("windows-1252"), Some(Encoding::Windows1252));
    assert_eq!(Encoding::named("Shift_JIS"), Some(Encoding::ShiftJis));
    // No order is said; names that the suite makes up; names of encodings
    // that no description of the two repositories uses.
    let unknown = [
        "",
        "UTF-16",
        "UTF-32LE",
        "ASCII\\\\x",
        "UTF-8\\'x",
        "SJIS\\\"x",
        "IBM437\\nx",
        "SHIFT-JIS",
        "CP932",
        "437",
        "LATIN-1",
        "KOI8-R",
        "ÀSCII",
    ];
    for name in unknown {
        assert_eq!(Encoding::named(name), None, "{name:?}");
    }
}

#[test]
fn every_byte_of_a_code_page_of_one_byte_is_what_its_table_says() {
    let pages = [
        (["IBM437", "cp437"], &CP437, &[][..]),
        (["windows-1251", "cp1251"], &CP1251, &[0x98][..]),
        (
            ["windows-1252", "cp1252"],
            &CP1252,
            &[0x81, 0x8d, 0x8f, 0x90, 0x9d][..],
        ),
    ];
    for (names, high, undefined) in pages {
        let table = table(high);
        for name in names {
            let mut all = String::new();
            let mut none = Vec::new();
            for byte in 0..=u8::MAX {
                let expected = table[usize::from(byte)];
                let found = text(name, &[byte]);
                assert_eq!(found, expected.map(String::from), "{name} {byte:#04x}");
                match expected {
                    Some(c) => all.push(c),
                    None => none.push(byte),
                }
                // One byte that is not text, and none of them is, wherever
                // it stands.
                let around = [b'a', byte, b'z'];
                let expected = expected.map(|c| format!("a{c}z"));
                assert_eq!(text(name, &around), expected, "{name} {byte:#04x}");
            }
            assert_eq!(none, undefined, "{name}");
            // The bytes that are text, all at once.
            let defined: Vec<u8> = (0..=u8::MAX).filter(|b| !none.contains(b)).collect();
            assert_eq!(text(name, &defined), Some(all), "{name}");
            assert_eq!(text(name, &[]), Some(String::new()), "{name}");
        }
        // No character stands twice in a table.
        let characters: BTreeSet<char> = table.iter().flatten().copied().collect();
        assert_eq!(characters.len() + undefined.len(), 256, "{names:?}");
    }
}

#[test]
fn the_code_pages_of_windows_are_those_of_the_encoding_standard_but_for_undefined_bytes() {
    let pages = [
        ("windows-1251", encoding_rs::WINDOWS_1251),
        ("windows-1252", encoding_rs::WINDOWS_1252),
    ];
    for (name, standard) in pages {
        let mut undefined = 0;
        for byte in 0..=u8::MAX {
            let one = [byte];
            let theirs = standard.decode_without_bom_handling_and_without_replacement(&one);
            let theirs = theirs.unwrap_or_else(|| panic!("{name} {byte:#04x}"));
            match text(name, &[byte]) {
                Some(ours) => assert_eq!(ours, theirs, "{name} {byte:#04x}"),
                // The standard puts there the control character of the
                // same number.
                None => {
                    assert_eq!(theirs, char::from(byte).to_string(), "{name} {byte:#04x}");
                    assert!((0x80..0xa0).contains(&byte), "{name} {byte:#04x}");
                    undefined += 1;
                }
            }
        }
        assert_eq!(undefined, if name == "windows-1251" { 1 } else { 5 });
    }
}

#[test]
fn ascii_ends_at_0x7f_and_every_byte_is_a_character_of_iso_8859_1() {
    let all: Vec<u8> = (0..=u8::MAX).collect();
    let characters: String = (0..=u8::MAX).map(char::from).collect();
    for name in ["ASCII", "us-ascii"] {
        assert_eq!(
            text(name, &all[..0x80]).as_deref(),
            Some(&characters[..0x80])
        );
        for byte in 0x80..=u8::MAX {
            assert_eq!(text(name, &[byte]), None, "{byte:#04x}");
            assert_eq!(text(name, &[b'a', byte]), None, "{byte:#04x}");
        }
        assert_eq!(text(name, b""), Some(String::new()));
    }
    for name in ["ISO-8859-1", "iso8859-1", "Latin1"] {
        assert_eq!(text(name, &all), Some(characters.clone()));
        assert_eq!(text(name, &[0xe9, 0x80]).as_deref(), Some("é\u{80}"));
    }
}

#[test]
fn utf_8_is_what_rfc_3629_allows() {
    for name in ["UTF-8", "utf8"] {
        assert_eq!(text(name, "aé€😀".as_bytes()).as_deref(), Some("aé€😀"));
        assert_eq!(
            text(name, &[0xf4, 0x8f, 0xbf, 0xbf]).as_deref(),
            Some("\u{10ffff}")
        );
        let wrong: [&[u8]; 9] = [
            // A byte that continues nothing, and one that starts nothing.
            &[0x80],
            &[0xff],
            // Cut short, at the end and before another character.
            &[0xe3, 0x81],
            &[0xe3, 0x81, 0x61],
            // Longer than it needs: a slash in two bytes, a zero in two.
            &[0xc0, 0xaf],
            &[0xc0, 0x80],
            // A surrogate, and above the last character.
            &[0xed, 0xa0, 0x80],
            &[0xf4, 0x90, 0x80, 0x80],
            &[0x61, 0xe3, 0x81, 0x93, 0xfe],
        ];
        for bytes in wrong {
            assert_eq!(text(name, bytes), None, "{bytes:02x?}");
        }
    }
}

#[test]
fn utf_16_is_read_in_the_order_said_and_a_mark_of_order_is_a_character() {
    assert_eq!(
        text("UTF-16LE", &[0x61, 0, 0xac, 0x20]).as_deref(),
        Some("a€")
    );
    assert_eq!(
        text("utf-16be", &[0, 0x61, 0x20, 0xac]).as_deref(),
        Some("a€")
    );
    // The same bytes in the other order are other characters.
    assert_eq!(
        text("UTF-16BE", &[0x61, 0, 0xac, 0x20]).as_deref(),
        Some("愀갠")
    );
    // Two units for one character.
    assert_eq!(
        text("UTF-16LE", &[0x3d, 0xd8, 0x00, 0xde]).as_deref(),
        Some("😀")
    );
    assert_eq!(
        text("UTF-16BE", &[0xd8, 0x3d, 0xde, 0x00]).as_deref(),
        Some("😀")
    );
    assert_eq!(
        text("UTF-16LE", &[0xff, 0xfe, 0x61, 0]).as_deref(),
        Some("\u{feff}a")
    );
    assert_eq!(
        text("UTF-16BE", &[0xfe, 0xff, 0, 0x61]).as_deref(),
        Some("\u{feff}a")
    );
    assert_eq!(
        text("UTF-16BE", &[0xff, 0xfe, 0, 0x61]).as_deref(),
        Some("\u{fffe}a")
    );
    assert_eq!(text("UTF-16LE", &[]), Some(String::new()));
    let wrong: [&[u8]; 6] = [
        // Half a unit.
        &[0x61],
        &[0x61, 0, 0x62],
        // The first half of a pair alone, at the end and before a letter;
        // the second half first; two first halves.
        &[0x3d, 0xd8],
        &[0x3d, 0xd8, 0x61, 0],
        &[0x00, 0xde, 0x3d, 0xd8],
        &[0x3d, 0xd8, 0x3d, 0xd8],
    ];
    for bytes in wrong {
        assert_eq!(text("UTF-16LE", bytes), None, "{bytes:02x?}");
        let swapped: Vec<u8> = bytes
            .chunks(2)
            .flat_map(|unit| unit.iter().rev())
            .copied()
            .collect();
        assert_eq!(text("UTF-16BE", &swapped), None, "{swapped:02x?}");
    }
}

/// Whether a byte is the first of two in code page 932.
fn first_of_two(byte: u8) -> bool {
    matches!(byte, 0x81..=0x9f | 0xe0..=0xfc)
}

#[test]
fn a_byte_alone_in_shift_jis_is_ascii_or_a_katakana_of_half_width() {
    for name in ["SJIS", "sjis", "Shift_JIS"] {
        let mut characters = 0;
        for byte in 0..=u8::MAX {
            let expected = match byte {
                // The backslash and the tilde are themselves.
                0..=0x7f => Some(char::from(byte)),
                0xa1..=0xdf => char::from_u32(0xff61 + u32::from(byte - 0xa1)),
                // 0x80, 0xa0 and from 0xfd on are undefined; the others
                // are the first byte of two.
                _ => None,
            };
            assert_eq!(
                text(name, &[byte]),
                expected.map(String::from),
                "{byte:#04x}"
            );
            characters += usize::from(expected.is_some());
            if expected.is_none() && !first_of_two(byte) {
                // Undefined wherever it stands, and after it nothing is
                // read as text.
                assert_eq!(text(name, &[b'a', byte, b'z']), None, "{byte:#04x}");
                assert_eq!(text(name, &[byte, 0x40]), None, "{byte:#04x}");
            }
        }
        assert_eq!(characters, 128 + 63);
        assert_eq!(text(name, &[0x5c, 0x7e]).as_deref(), Some("\\~"));
        assert_eq!(text(name, &[0xb1, 0xdf]).as_deref(), Some("ｱﾟ"));
        assert_eq!(text(name, &[]), Some(String::new()));
    }
}

#[test]
fn the_pairs_of_shift_jis_are_those_of_code_page_932() {
    // Every pair of bytes: 7724 are one character, as in the table, and
    // they are 7326 characters, 396 of which stand at more than one place.
    let mut pairs = 0;
    let mut characters = BTreeSet::new();
    let mut twice = BTreeSet::new();
    for first in 0..=u8::MAX {
        for second in 0..=u8::MAX {
            let found = text("SJIS", &[first, second]);
            let alone = |byte: u8| text("SJIS", &[byte]);
            if !first_of_two(first) {
                // Two bytes that are each a character, or not text.
                let both = alone(first).zip(alone(second));
                let both = both.map(|(first, second)| first + &second);
                assert_eq!(found, both, "{first:#04x} {second:#04x}");
                continue;
            }
            let Some(found) = found else {
                continue;
            };
            let mut one = found.chars();
            let (Some(c), None) = (one.next(), one.next()) else {
                panic!("{first:#04x} {second:#04x}: {found:?}");
            };
            // The second byte of a pair, and the rows of the table: none
            // is of the user's own characters.
            assert!(matches!(second, 0x40..=0x7e | 0x80..=0xfc), "{second:#04x}");
            assert!(!matches!(first, 0x85 | 0x86 | 0xeb | 0xec | 0xef..=0xf9));
            assert!(
                !('\u{e000}'..='\u{f8ff}').contains(&c),
                "{first:#04x} {second:#04x}"
            );
            assert!(u32::from(c) > 0xa0, "{first:#04x} {second:#04x}");
            pairs += 1;
            if !characters.insert(c) {
                twice.insert(c);
            }
        }
    }
    assert_eq!((pairs, characters.len(), twice.len()), (7724, 7326, 396));
}

#[test]
fn shift_jis_gives_the_characters_of_code_page_932() {
    // Places of `CP932.TXT`: the first and the last pair, the first and
    // the last kanji of JIS X 0208, kana, and where Microsoft's table is
    // not that of JIS (the wave dash and the minus are of full width).
    let places: [(&[u8], &str); 20] = [
        (&[0x81, 0x40], "\u{3000}"),
        (&[0xfc, 0x4b], "黑"),
        (&[0x88, 0x9f], "亜"),
        (&[0xea, 0xa4], "熙"),
        (&[0x82, 0xa0], "あ"),
        (&[0x83, 0x40], "ァ"),
        (&[0x81, 0x5f], "＼"),
        (&[0x81, 0x60], "～"),
        (&[0x81, 0x61], "∥"),
        (&[0x81, 0x7c], "－"),
        (&[0x81, 0x7e], "×"),
        (&[0x81, 0x80], "÷"),
        (&[0x81, 0xfc], "◯"),
        // What NEC and IBM added.
        (&[0x87, 0x40], "①"),
        (&[0xed, 0x40], "纊"),
        (&[0xfa, 0x40], "ⅰ"),
        // One character at three places.
        (&[0x81, 0xca], "￢"),
        (&[0xee, 0xf9], "￢"),
        (&[0xfa, 0x54], "￢"),
        // One byte and two, one after the other.
        (
            &[0xb1, 0x61, 0x88, 0x9f, 0x5c, 0x82, 0xa0, 0x7e],
            "ｱa亜\\あ~",
        ),
    ];
    for (bytes, expected) in places {
        assert_eq!(
            text("SJIS", bytes).as_deref(),
            Some(expected),
            "{bytes:02x?}"
        );
        assert_eq!(text("shift_jis", bytes).as_deref(), Some(expected));
    }
}

#[test]
fn bytes_that_are_not_text_in_shift_jis() {
    let wrong: [&[u8]; 18] = [
        // Undefined bytes.
        &[0x80],
        &[0xa0],
        &[0xfd],
        &[0xfe],
        &[0xff],
        // The first byte of two, and nothing after it.
        &[0x82],
        &[0x82, 0xb1, 0x82],
        &[0x61, 0xfc],
        // A second byte that is none: below 0x40, 0x7f, above 0xfc.
        &[0x82, 0x20],
        &[0x82, 0x3f],
        &[0x82, 0x7f],
        &[0x82, 0xfd],
        // Pairs to which the table gives no character: between two that
        // have one, in a row that has none, and after the last.
        &[0x81, 0xad],
        &[0x82, 0x9e],
        &[0x85, 0x40],
        &[0xfc, 0x4c],
        // The characters of each user.
        &[0xf0, 0x40],
        &[0xf9, 0xfc],
    ];
    for bytes in wrong {
        assert_eq!(text("SJIS", bytes), None, "{bytes:02x?}");
        // Text around them changes nothing: a space is the second byte of
        // no pair.
        let around = [&[0x82, 0xb1][..], bytes, &[0x20][..]].concat();
        assert_eq!(text("SJIS", &around), None, "{around:02x?}");
    }
    // What the Encoding Standard decodes there, and trame does not: the
    // byte as a control character, the pair as a private character.
    let standard = |bytes: &[u8]| {
        let text =
            encoding_rs::SHIFT_JIS.decode_without_bom_handling_and_without_replacement(bytes);
        text.map(|text| text.into_owned())
    };
    assert_eq!(standard(&[0x80]).as_deref(), Some("\u{80}"));
    assert_eq!(standard(&[0xf0, 0x40]).as_deref(), Some("\u{e000}"));
    assert_eq!(standard(&[0xf9, 0xfc]).as_deref(), Some("\u{e757}"));
    assert_eq!(standard(&[0x82, 0xb1]).as_deref(), Some("こ"));
}

#[test]
fn many_bytes_are_decoded_and_one_that_is_not_text_at_their_end_is_found() {
    // A megabyte of each: the text is as long as the bytes say, three
    // bytes of UTF-8 for one at most.
    let many = 1 << 20;
    assert_eq!(
        text("IBM437", &vec![0xb0; many]).map(|text| text.len()),
        Some(3 * many)
    );
    assert_eq!(
        text("cp1251", &vec![0xc0; many]).map(|text| text.len()),
        Some(2 * many)
    );
    assert_eq!(
        text("cp1252", &vec![0x80; many]).map(|text| text.len()),
        Some(3 * many)
    );
    let kana = [0x82, 0xb1].repeat(many / 2);
    assert_eq!(
        text("SJIS", &kana).map(|text| text.len()),
        Some(3 * many / 2)
    );
    // One byte that is not text, at the very end.
    let mut wrong = vec![0xc0; many];
    wrong.push(0x98);
    assert_eq!(text("cp1251", &wrong), None);
    let mut cut = kana;
    cut.push(0x82);
    assert_eq!(text("SJIS", &cut), None);
}

/// One name of each encoding.
const EACH: [&str; 9] = [
    "ASCII",
    "UTF-8",
    "UTF-16LE",
    "UTF-16BE",
    "ISO-8859-1",
    "IBM437",
    "windows-1251",
    "windows-1252",
    "SJIS",
];

#[test]
fn a_text_is_written_in_ascii_utf_8_utf_16_and_iso_8859_1() {
    assert_eq!(
        bytes_of("ASCII", "a~\0\u{7f}"),
        Some(vec![0x61, 0x7e, 0, 0x7f])
    );
    assert_eq!(bytes_of("ASCII", "a\u{80}"), None);
    assert_eq!(bytes_of("ASCII", "é"), None);
    let all = "a\u{80}é€\u{fffd}😀";
    assert_eq!(bytes_of("UTF-8", all), Some(all.as_bytes().to_vec()));
    assert_eq!(
        bytes_of("ISO-8859-1", "a\u{80}é\u{ff}"),
        Some(vec![0x61, 0x80, 0xe9, 0xff])
    );
    assert_eq!(bytes_of("ISO-8859-1", "\u{100}"), None);
    assert_eq!(bytes_of("ISO-8859-1", "a€"), None);
    // A unit of sixteen bits in the order said, and two for a character
    // above U+FFFF.
    assert_eq!(
        bytes_of("UTF-16LE", "a€😀"),
        Some(vec![0x61, 0x00, 0xac, 0x20, 0x3d, 0xd8, 0x00, 0xde])
    );
    assert_eq!(
        bytes_of("UTF-16BE", "a€😀"),
        Some(vec![0x00, 0x61, 0x20, 0xac, 0xd8, 0x3d, 0xde, 0x00])
    );
    for name in EACH {
        assert_eq!(bytes_of(name, ""), Some(Vec::new()), "{name}");
        // What is ASCII is written in each, and read back.
        let written = bytes_of(name, "a z").unwrap();
        assert_eq!(text(name, &written).as_deref(), Some("a z"), "{name}");
    }
}

#[test]
fn a_character_of_a_code_page_of_one_byte_is_written_as_its_byte() {
    let pages = [
        ("IBM437", &CP437, 256),
        ("windows-1251", &CP1251, 255),
        ("windows-1252", &CP1252, 251),
    ];
    for (name, high, characters) in pages {
        let table = table(high);
        let mut known = BTreeSet::new();
        for byte in 0..=u8::MAX {
            let Some(c) = table[usize::from(byte)] else {
                continue;
            };
            assert_eq!(
                bytes_of(name, &c.to_string()),
                Some(vec![byte]),
                "{name} {c:?}"
            );
            known.insert(c);
        }
        assert_eq!(known.len(), characters, "{name}");
        // No other character has a byte: not the control character that
        // has the number of an undefined byte, and none of the rest of the
        // first plane.
        for c in ('\0'..='\u{ffff}').filter(|c| !known.contains(c)) {
            assert_eq!(bytes_of(name, &c.to_string()), None, "{name} {c:?}");
        }
        assert_eq!(bytes_of(name, "😀"), None, "{name}");
        // One character without a byte, and the text has no bytes.
        assert_eq!(bytes_of(name, "ab\u{fffd}"), None, "{name}");
        assert_eq!(bytes_of(name, "\u{3042}ab"), None, "{name}");
    }
    assert_eq!(bytes_of("cp437", "░▒▓"), Some(vec![0xb0, 0xb1, 0xb2]));
    assert_eq!(bytes_of("cp437", "a\u{a0}é"), Some(vec![0x61, 0xff, 0x82]));
    assert_eq!(
        bytes_of("cp1251", "При№"),
        Some(vec![0xcf, 0xf0, 0xe8, 0xb9])
    );
    assert_eq!(bytes_of("cp1251", "\u{98}"), None);
    assert_eq!(
        bytes_of("cp1252", "€5“”"),
        Some(vec![0x80, 0x35, 0x93, 0x94])
    );
    assert_eq!(bytes_of("cp1252", "\u{81}"), None);
    assert_eq!(bytes_of("cp1252", "é\u{9d}"), None);
}

#[test]
fn a_character_of_shift_jis_is_written_when_it_stands_at_one_place_only() {
    // The places of each character: every byte and every pair that is one
    // character.
    let one = |unit: &[u8]| {
        let text = text("SJIS", unit)?;
        let mut chars = text.chars();
        chars.next().filter(|_| chars.next().is_none())
    };
    let mut places: BTreeMap<char, Vec<Vec<u8>>> = BTreeMap::new();
    for first in 0..=u8::MAX {
        if let Some(c) = one(&[first]) {
            places.entry(c).or_default().push(vec![first]);
        }
        for second in 0..=u8::MAX {
            if let Some(c) = one(&[first, second]) {
                places.entry(c).or_default().push(vec![first, second]);
            }
        }
    }
    let (mut written, mut twice) = (0, 0);
    for (c, places) in &places {
        let found = bytes_of("SJIS", &c.to_string());
        match &places[..] {
            [only] => {
                assert_eq!(found.as_ref(), Some(only), "{c:?}");
                written += 1;
            }
            _ => {
                // Nothing says which of its places is meant.
                assert_eq!(found, None, "{c:?} at {places:02x?}");
                twice += 1;
            }
        }
    }
    // 191 bytes and 7326 characters of two bytes, 396 of which stand at
    // more than one place.
    assert_eq!((written, twice), (191 + 7326 - 396, 396));
    // No other character is written.
    for c in ('\0'..='\u{ffff}').filter(|c| !places.contains_key(c)) {
        assert_eq!(bytes_of("SJIS", &c.to_string()), None, "{c:?}");
    }

    assert_eq!(
        bytes_of("SJIS", "こんにちは"),
        Some(vec![
            0x82, 0xb1, 0x82, 0xf1, 0x82, 0xc9, 0x82, 0xbf, 0x82, 0xcd
        ])
    );
    assert_eq!(
        bytes_of("Shift_JIS", "ｱa亜\\あ~"),
        Some(vec![0xb1, 0x61, 0x88, 0x9f, 0x5c, 0x82, 0xa0, 0x7e])
    );
    assert_eq!(bytes_of("SJIS", "～①"), Some(vec![0x81, 0x60, 0x87, 0x40]));
    // At three places and at two; among other characters too.
    for text in ["￢", "∵", "ⅰ", "纊", "a￢", "￢a", "こ∵は"] {
        assert_eq!(bytes_of("SJIS", text), None, "{text}");
    }
    // What the table does not hold: what the Encoding Standard puts at
    // 0x80 and in the rows of each user, the yen and the overline that
    // JIS X 0201 has at 0x5C and 0x7E, the wave dash and the minus of JIS
    // X 0208, and characters that no table of Japan has.
    let none = [
        "\u{80}", "\u{e000}", "\u{e757}", "¥", "‾", "\u{301c}", "−", "€", "é", "\u{fffd}", "😀",
    ];
    for text in none {
        assert_eq!(bytes_of("SJIS", text), None, "{text:?}");
        assert_eq!(bytes_of("SJIS", &format!("こ{text}")), None, "{text:?}");
    }
}

#[test]
fn the_bytes_of_a_text_are_the_only_ones_that_are_this_text() {
    // Every byte and every pair of bytes, in each encoding: when they are
    // text, the text is written as these bytes, or it is not written.
    let all = || 0..=u8::MAX;
    let pairs = all().flat_map(|first| all().map(move |second| vec![first, second]));
    let units: Vec<Vec<u8>> = all().map(|byte| vec![byte]).chain(pairs).collect();
    for name in EACH {
        let (mut texts, mut unwritten) = (0, 0);
        for unit in &units {
            let Some(text) = text(name, unit) else {
                continue;
            };
            texts += 1;
            match bytes_of(name, &text) {
                Some(written) => assert_eq!(&written, unit, "{name} {text:?}"),
                None => unwritten += 1,
            }
        }
        // Only code page 932 has text that it does not write: the pairs
        // of the 396 characters that stand at several places, 794 pairs.
        assert_eq!(unwritten, if name == "SJIS" { 794 } else { 0 }, "{name}");
        assert!(texts > 0, "{name}");
    }
    // Longer text, there and back.
    let texts = [
        ("ASCII", "Some ASCII"),
        ("UTF-8", "aé€😀こんにちは"),
        ("UTF-16LE", "aé€😀こんにちは"),
        ("UTF-16BE", "aé€😀こんにちは"),
        ("ISO-8859-1", "déjà vu \u{85}"),
        ("IBM437", "╔═╗ déjà ½ ≥ α"),
        ("windows-1251", "Привет, мир № 5 — „да“"),
        ("windows-1252", "déjà vu — “€ 5” ™"),
        ("SJIS", "こんにちは、世界！ ABC ｱｲｳ 亜熙"),
    ];
    for (name, expected) in texts {
        let written = bytes_of(name, expected).unwrap_or_else(|| panic!("{name} {expected}"));
        assert_eq!(text(name, &written).as_deref(), Some(expected), "{name}");
    }
}

/// What one of the tables of unicode.org says: the character of each byte
/// and of each pair that has one.
fn said(table: &Path) -> BTreeMap<Vec<u8>, char> {
    let table = std::fs::read(table).unwrap_or_else(|error| panic!("{}: {error}", table.display()));
    let mut said = BTreeMap::new();
    // A line is a code, then its character when it has one, each as
    // `0x` and digits, then a comment.
    for line in String::from_utf8_lossy(&table).lines() {
        let mut numbers = line.split_whitespace().map_while(|word| {
            let digits = word.strip_prefix("0x")?;
            u32::from_str_radix(digits, 16).ok()
        });
        let (Some(code), Some(character)) = (numbers.next(), numbers.next()) else {
            continue;
        };
        let bytes = match u8::try_from(code) {
            Ok(byte) => vec![byte],
            Err(_) => u16::try_from(code).unwrap().to_be_bytes().to_vec(),
        };
        said.insert(bytes, char::from_u32(character).unwrap());
    }
    said
}

/// Every byte and every pair against the tables themselves, which are not
/// in this repository: fetch the four into a directory, and name it.
///
/// ```sh
/// at=https://www.unicode.org/Public/MAPPINGS/VENDORS/MICSFT
/// for table in PC/CP437 WINDOWS/CP1251 WINDOWS/CP1252 WINDOWS/CP932; do
///   curl -sS -o "$dir/${table#*/}.TXT" "$at/$table.TXT"
/// done
/// TRAME_ENCODING_TABLES="$dir" cargo test -p trame-core --test encodings -- --ignored
/// ```
#[test]
#[ignore = "reads the tables of unicode.org, which are fetched and not in the repository"]
fn every_byte_and_every_pair_is_what_the_tables_of_unicode_org_say() {
    let dir = std::env::var_os("TRAME_ENCODING_TABLES").expect("TRAME_ENCODING_TABLES");
    let tables = [
        ("IBM437", "CP437.TXT", 256, 0),
        ("windows-1251", "CP1251.TXT", 255, 0),
        ("windows-1252", "CP1252.TXT", 251, 0),
        ("SJIS", "CP932.TXT", 191, 7724),
    ];
    for (name, file, bytes, pairs) in tables {
        let said = said(&Path::new(&dir).join(file));
        let count = |length: usize| said.keys().filter(|code| code.len() == length).count();
        assert_eq!((count(1), count(2)), (bytes, pairs), "{file}");
        for first in 0..=u8::MAX {
            let expected = said.get(&[first][..]).map(|c| c.to_string());
            assert_eq!(text(name, &[first]), expected, "{name} {first:#04x}");
            // Two bytes are a pair only after a byte that is no character
            // alone: the first byte of two.
            for second in 0..=u8::MAX {
                let pair = [first, second];
                let alone = |byte: u8| said.get(&[byte][..]);
                let expected = match alone(first).zip(alone(second)) {
                    Some((first, second)) => Some(format!("{first}{second}")),
                    None if alone(first).is_some() => None,
                    None => said.get(&pair[..]).map(|c| c.to_string()),
                };
                assert_eq!(text(name, &pair), expected, "{name} {pair:02x?}");
            }
        }
    }
}

/// A file of Kaitai's test suite, when its submodule is there.
fn of_the_suite(name: &str) -> Option<Vec<u8>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests/src");
    let read = std::fs::read(path.join(name)).ok();
    if read.is_none() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
    }
    read
}

#[test]
fn the_strings_of_the_suite_are_the_text_its_specifications_expect() {
    // `str_encodings.bin`: four strings, each after its length in two
    // bytes. `str_encodings.kst` says what each is.
    let Some(bytes) = of_the_suite("str_encodings.bin") else {
        return;
    };
    let mut rest = &bytes[..];
    let mut strings = Vec::new();
    while let [low, high, after @ ..] = rest {
        let (string, after) = after.split_at(usize::from(u16::from_le_bytes([*low, *high])));
        strings.push(string);
        rest = after;
    }
    let [ascii, utf8, sjis, ibm437] = strings[..] else {
        panic!("{strings:02x?}");
    };
    assert_eq!(text("ASCII", ascii).as_deref(), Some("Some ASCII"));
    assert_eq!(text("UTF-8", utf8).as_deref(), Some("こんにちは"));
    assert_eq!(text("SJIS", sjis).as_deref(), Some("こんにちは"));
    assert_eq!(text("IBM437", ibm437).as_deref(), Some("░▒▓"));
    assert_eq!((sjis.len(), ibm437.len()), (10, 3));
    // And each text is written as the bytes of the file.
    assert_eq!(bytes_of("ASCII", "Some ASCII").as_deref(), Some(ascii));
    assert_eq!(bytes_of("UTF-8", "こんにちは").as_deref(), Some(utf8));
    assert_eq!(bytes_of("SJIS", "こんにちは").as_deref(), Some(sjis));
    assert_eq!(bytes_of("IBM437", "░▒▓").as_deref(), Some(ibm437));
    // Each in the encoding of another is other text, or none.
    assert_eq!(text("IBM437", sjis).as_deref(), Some("é▒é±é╔é┐é═"));
    assert_eq!(text("SJIS", ibm437).as_deref(), Some("ｰｱｲ"));
    assert_eq!(text("windows-1252", ibm437).as_deref(), Some("°±²"));
    assert_eq!(text("cp1251", ibm437).as_deref(), Some("°±І"));
    assert_eq!(text("UTF-8", sjis), None);
    assert_eq!(text("SJIS", utf8).as_deref(), Some("縺薙ｓ縺ｫ縺｡縺ｯ"));
    assert_eq!(text("ASCII", ibm437), None);

    // `str_encodings_utf16.bin`: a length in four bytes, a mark of order,
    // then the same word, in each order.
    let Some(bytes) = of_the_suite("str_encodings_utf16.bin") else {
        return;
    };
    assert_eq!(
        text("UTF-16BE", &bytes[6..16]).as_deref(),
        Some("こんにちは")
    );
    assert_eq!(
        text("UTF-16LE", &bytes[22..32]).as_deref(),
        Some("こんにちは")
    );
    assert_eq!(
        text("UTF-16BE", &bytes[4..16]).as_deref(),
        Some("\u{feff}こんにちは")
    );
    let word = "\u{feff}こんにちは";
    assert_eq!(bytes_of("UTF-16BE", word).as_deref(), Some(&bytes[4..16]));
    assert_eq!(bytes_of("UTF-16LE", word).as_deref(), Some(&bytes[20..32]));
    assert_eq!(
        text("UTF-16LE", &bytes[20..32]).as_deref(),
        Some("\u{feff}こんにちは")
    );
}

/// The JSON of one string that is all of these bytes, in an encoding named
/// as a description would name it.
fn written(encoding: Option<&str>, cut: Cut, input: &[u8]) -> String {
    let reading = Reading::Text {
        encoding: encoding.map(str::to_string),
        cut,
    };
    let lowered = Lowered {
        plan: Plan {
            rules: Vec::new(),
            fields: vec!["x".into()],
        },
        fields: vec![Field {
            name: "x".into(),
            reading,
            names: None,
            instance: None,
        }],
        enums: Vec::new(),
        unread: Vec::new(),
        why_unread: Vec::new(),
    };
    let parsed = Parsed {
        end: input.len(),
        spans: vec![Span {
            start: 0,
            end: input.len() as u64,
            field: 0,
            inside: 0,
        }],
        streams: Vec::new(),
    };
    let json = json(&lowered, &parsed, input).unwrap();
    let value = json
        .strip_prefix("{\"x\":")
        .and_then(|rest| rest.strip_suffix('}'));
    value.unwrap_or_else(|| panic!("{json}")).to_string()
}

#[test]
fn the_data_holds_text_as_text_and_what_is_not_text_as_bytes_with_the_name_said() {
    let whole = Cut::default();
    let text = |encoding: &str, input: &[u8]| written(Some(encoding), whole, input);
    assert_eq!(text("SJIS", &[0x82, 0xb1, 0x82, 0xf1]), "\"こん\"");
    assert_eq!(text("Shift_JIS", &[0x82, 0xb1]), "\"こ\"");
    assert_eq!(text("IBM437", &[0xb0, 0xb1, 0xb2]), "\"░▒▓\"");
    assert_eq!(text("cp437", b"OS"), "\"OS\"");
    assert_eq!(text("cp1251", &[0xcf, 0xf0, 0xe8]), "\"При\"");
    assert_eq!(text("windows-1251", &[0xb9]), "\"№\"");
    assert_eq!(text("windows-1252", &[0x80, 0x31, 0xe9]), "\"€1é\"");
    assert_eq!(text("CP1252", &[0x93, 0x61, 0x94]), "\"“a”\"");
    // What a string of JSON cannot hold as it is, in any of them.
    assert_eq!(text("IBM437", b"a\"\\\n\x01"), r#""a\"\\\n\u0001""#);
    assert_eq!(text("SJIS", &[0x22, 0x5c, 0x82, 0xb1]), r#""\"\\こ""#);
    // Not text: the bytes, and the name as it was said.
    let raw = |name: &str, hex: &str| format!("{{\"encoding\":\"{name}\",\"bytes\":\"{hex}\"}}");
    assert_eq!(text("cp1251", &[0xcf, 0x98]), raw("cp1251", "cf98"));
    assert_eq!(text("Windows-1252", &[0x81]), raw("Windows-1252", "81"));
    assert_eq!(text("sjis", &[0x82, 0xb1, 0x82]), raw("sjis", "82b182"));
    assert_eq!(text("SJIS", &[0x80]), raw("SJIS", "80"));
    assert_eq!(text("SJIS", &[0xf0, 0x40]), raw("SJIS", "f040"));
    // An encoding that is not known, whatever its bytes: no order is
    // said, a name that the suite makes up, the name of no encoding here.
    assert_eq!(
        text("UTF-16", &[0xff, 0xfe, 0x61, 0]),
        raw("UTF-16", "fffe6100")
    );
    assert_eq!(text("IBM437\\nx", &[0xb0]), raw("IBM437\\\\nx", "b0"));
    assert_eq!(text("CP932", b"a"), raw("CP932", "61"));
    assert_eq!(
        written(None, whole, &[0xb0]),
        "{\"encoding\":null,\"bytes\":\"b0\"}"
    );
    // The value is cut before it is decoded: a terminator, then padding.
    let ended = |byte| Cut {
        pad: Some(0x20),
        terminator: Some(Ender {
            byte,
            width: 1,
            included: false,
        }),
    };
    assert_eq!(written(Some("IBM437"), ended(0), &[0xb0, 0, 0x98]), "\"░\"");
    assert_eq!(
        written(Some("cp1251"), ended(0), &[0xcf, 0x20, 0x20]),
        "\"П\""
    );
    // A terminator is a byte, wherever it stands: one that is the second
    // byte of a pair cuts the pair, and what is left is not text.
    let cut = written(Some("SJIS"), ended(0x41), &[0x82, 0xb1, 0x83, 0x41, 0x61]);
    assert_eq!(cut, raw("SJIS", "82b183"));
}
