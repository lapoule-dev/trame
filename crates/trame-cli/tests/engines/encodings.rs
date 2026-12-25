//! What a plan does with a string in each encoding, by every engine: what
//! is asked of the string is true where it is true of the text.
//!
//! Each thing asked is written twice in a description: as the condition of
//! a field, which the plan works out from the bytes, and as the value of
//! an instance, which is worked out from the text that the data holds.
//! Both must be what is said here.
//!
//! The bytes are those that Python 3.13 writes: `text.encode(name)`.

use trame_core::encoding::Encoding;
use trame_testing::agreement::{hex, json};
use trame_testing::engines::parsers;

/// The data of these bytes read with a description.
fn data(source: &str, input: &[u8]) -> Option<String> {
    json(&parsers(source), input)
}

/// Reads fields, then asks each of these things of them, by the plan and
/// of the data: each must be what is said beside it.
fn ask(fields: &str, input: &[u8], asked: &[(String, bool)]) {
    ask_each(fields, &[(input, asked)]);
}

/// Things asked of a string, and whether each holds.
type Asked = [(String, bool)];

/// The same of several inputs, each with what the same things are of it.
fn ask_each(fields: &str, cases: &[(&[u8], &Asked)]) {
    let asked = cases[0].1;
    let mut source = format!("meta:\n  id: t\n  endian: le\nseq:\n{fields}");
    for (at, (asked, _)) in asked.iter().enumerate() {
        source += &format!("  - id: plan{at}\n    size: 0\n    if: '{asked}'\n");
    }
    if !asked.is_empty() {
        source += "instances:\n";
    }
    for (at, (asked, _)) in asked.iter().enumerate() {
        source += &format!("  data{at}:\n    value: '{asked}'\n");
    }
    let parsers = parsers(&source);
    for (input, asked) in cases {
        let data = json(&parsers, input).unwrap_or_else(|| panic!("no match\n{source}"));
        for (at, (asked, holds)) in asked.iter().enumerate() {
            let of_plan = data.contains(&format!("\"plan{at}\":"));
            assert_eq!(of_plan, *holds, "{asked} by the plan\n{fields}{data}");
            let of_data = data.contains(&format!("\"data{at}\":true"));
            assert_eq!(of_data, *holds, "{asked} of the data\n{fields}{data}");
        }
    }
}

/// A string of so many bytes in an encoding, and more of what it is.
fn string(id: &str, encoding: &str, size: usize, keys: &str) -> String {
    format!("  - id: {id}\n    type: str\n    encoding: {encoding}\n    size: {size}\n{keys}")
}

/// Which constant a string `s` that is this text is, as it stands, reversed
/// and joined to another: what is asked, and whether it holds.
fn constants(text: &str) -> Vec<(String, bool)> {
    let mut shorter = text.to_string();
    shorter.pop();
    let reversed: String = text.chars().rev().collect();
    vec![
        (format!("s == \"{text}\""), true),
        (format!("s != \"{text}\""), false),
        (format!("s == \"{shorter}\""), false),
        (format!("s == \"{text}a\""), false),
        (format!("s == \"{shorter}z\""), false),
        (format!("s.reverse == \"{reversed}\""), true),
        (format!("s.reverse == \"{text}\""), reversed == text),
        (format!("(\"<\" + s) == \"<{text}\""), true),
        (format!("(s + \">\") == \"{text}\""), false),
        (format!("(s + s) == \"{text}{text}\""), true),
        (format!("(s + s) == \"{text}a{text}\""), false),
    ]
}

/// How long a string `s` that is this text is, and what its parts are.
fn measures(text: &str) -> Vec<(String, bool)> {
    let characters: Vec<char> = text.chars().collect();
    let count = characters.len();
    let mut asked = vec![
        (format!("s.length == {count}"), true),
        (format!("s.length == {}", count + 1), false),
    ];
    for from in 0..count {
        for to in from..=count {
            let part: String = characters[from..to].iter().collect();
            asked.push((format!("s.substring({from}, {to}) == \"{part}\""), true));
            asked.push((format!("s.substring({from}, {to}) == \"{part}a\""), false));
        }
    }
    asked
}

/// Holds a string to be a constant, and bytes to be it once read as text.
fn hold(name: &str, bytes: &[u8], text: &str) {
    let raw = format!("  - id: raw\n    size: {}\n", bytes.len());
    let asked = [
        (format!("raw.to_s(\"{name}\") == \"{text}\""), true),
        (format!("raw.to_s(\"{name}\") == \"{text}a\""), false),
    ];
    ask(&raw, bytes, &asked);
    let held = |constant: &str| {
        let keys = format!("    valid: '\"{constant}\"'\n");
        let field = string("s", name, bytes.len(), &keys);
        data(&format!("meta:\n  id: t\nseq:\n{field}"), bytes)
    };
    assert!(held(text).is_some(), "{name} {text}");
    assert_eq!(held(&format!("a{text}")), None, "{name} {text}");
}

/// The encodings of one byte: a name of each, bytes, and their text.
const PAGES: &[(&str, &str, &str)] = &[
    ("ASCII", "4a2d42", "J-B"),
    ("ISO-8859-1", "44e96ae0", "Déjà"),
    ("latin2", "a3f364bc", "Łódź"),
    ("ISO8859-3", "c67520f869", "Ĉu ĝi"),
    ("latin-4", "f3ba6465", "ķēde"),
    ("cyrillic", "bfe0d8d2d5e2", "Привет"),
    ("ISO-8859-6", "d3e4c7e5", "سلام"),
    ("greek", "c3e5e9dc", "Γειά"),
    ("hebrew", "f9ece5ed", "שלום"),
    ("latin5", "41f061e7", "Ağaç"),
    ("L6", "debebf", "Þūŋ"),
    ("thai", "e4b7c2", "ไทย"),
    ("8859-13", "dee073f8", "Žąsų"),
    ("iso-celtic", "d079a2", "Ŵyḃ"),
    ("latin9", "3520a4bd", "5 €œ"),
    ("ISO_8859-16", "aa69fe", "Șiț"),
    ("windows-1250", "8f649f62b3", "Źdźbł"),
    ("cp1251", "b920a8", "№ Ё"),
    ("cp1252", "93358094", "“5€”"),
    ("cp1253", "bff1e180", "Ώρα€"),
    ("windows-1254", "49fefd6b", "Işık"),
    ("cp1255", "a4f9ece5", "₪שלו"),
    ("windows-1256", "818d2090", "پچ گ"),
    ("cp1257", "d0edfb6e", "Šķūn"),
    ("cp1258", "d0f56efe", "Đơn₫"),
    ("437", "c9cdab82", "╔═½é"),
    ("IBM866", "f0a6b0", "Ёж░"),
    ("koi8-r", "f0d2c9d7c5d4", "Привет"),
];

/// The encodings of two bytes to a unit, or four, by a name of each: those
/// that say an order, then those that a mark says, or nothing.
const WIDE: &[(&str, &str, &str)] = &[
    ("UTF-16LE", "e9003dd800de6100ac20", "é😀a€"),
    ("UTF_16BE", "00e9d83dde00006120ac", "é😀a€"),
    ("UTF-32-LE", "e900000000f6010061000000ac200000", "é😀a€"),
    ("utf32be", "000000e90001f60000000061000020ac", "é😀a€"),
    ("UTF-16", "fffee9003dd800de6100ac20", "é😀a€"),
    ("utf16", "feff00e9d83dde00006120ac", "é😀a€"),
    ("UTF_16", "00e9d83dde00006120ac", "é😀a€"),
    (
        "UTF-32",
        "fffe0000e900000000f6010061000000ac200000",
        "é😀a€",
    ),
    ("utf32", "0000feff000000e90001f60000000061000020ac", "é😀a€"),
    ("UTF_32", "000000e90001f60000000061000020ac", "é😀a€"),
    ("UTF-16", "fffefffe6100", "\u{feff}a"),
];

/// The encodings of one byte to a character or several, by a name of each.
const SEVERAL: &[(&str, &str, &str)] = &[
    ("SJIS", "61b1889f628740", "aｱ亜b①"),
    ("windows-31j", "93fa967b816079", "日本～y"),
    ("EUC-JP", "618eb1c6fc8fb0a162", "aｱ日丂b"),
    ("eucJP", "8fb0a1a1c1", "丂〜"),
    ("EUC-KR", "c7d161f9d362", "한a漢b"),
    ("Big5", "a4a461bb4fa374", "中a臺ㄅ"),
    ("GB2312", "d6d061b0a1", "中a啊"),
    ("GBK", "b7b161814062", "繁a丂b"),
    ("GB18030", "d6d06181308b329439fc363062", "中aö😀0b"),
];

#[test]
fn what_a_plan_asks_of_a_string_in_an_encoding_of_one_byte_is_true_of_its_text() {
    for (name, digits, text) in PAGES {
        let bytes = hex(digits);
        let asked = [constants(text), measures(text)].concat();
        ask(&string("s", name, bytes.len(), ""), &bytes, &asked);
        hold(name, &bytes, text);
    }
}

#[test]
fn a_string_in_an_encoding_of_wide_units_is_compared_with_constants() {
    for (name, digits, text) in WIDE {
        let bytes = hex(digits);
        let field = string("s", name, bytes.len(), "");
        ask(&field, &bytes, &constants(text));
        hold(name, &bytes, text);
        // One byte that is another one is no longer the text.
        let keys = format!("    valid: '\"{text}\"'\n");
        let source = string("s", name, bytes.len(), &keys);
        let source = format!("meta:\n  id: t\nseq:\n{source}");
        for at in 0..bytes.len() {
            let mut other = bytes.clone();
            other[at] ^= 1;
            assert_eq!(data(&source, &other), None, "{name} {other:02x?}");
        }
    }
}

#[test]
fn a_string_of_wide_units_ends_at_a_zero_as_wide_whatever_its_name() {
    for (name, digits, text) in WIDE {
        let bytes = hex(digits);
        // Kaitai looks for one zero byte where the name says no order.
        let width = match name.to_uppercase() {
            name if !name.ends_with('E') => continue,
            name if name.contains("16") => 2,
            _ => 4,
        };
        let input = [&bytes[..], &vec![0; width], &[7]].concat();
        let ended = format!("  - id: s\n    type: strz\n    encoding: {name}\n");
        let rest = "  - id: rest\n    size-eos: true\n";
        let mut asked = constants(text);
        asked.push(("rest.size == 1".to_string(), true));
        ask(&format!("{ended}{rest}"), &input, &asked);
        let last = asked.last_mut().unwrap();
        *last = (format!("rest.size == {}", width + 1), true);
        ask(
            &format!("{ended}    consume: false\n{rest}"),
            &input,
            &asked,
        );
        // The zero is part of the text, and comes after it.
        let kept = format!("{ended}    include: true\n{rest}");
        let asked = [(format!("s == \"{text}\\u0000\""), true)];
        ask(&kept, &input, &asked);
        // The stream ends first: an error, or the end of the text.
        let source = format!("meta:\n  id: t\nseq:\n{ended}");
        assert_eq!(data(&source, &bytes), None, "{name}");
        let open = format!("{ended}    eos-error: false\n");
        ask(&open, &bytes, &constants(text));
        // In counted bytes, whatever follows the zero.
        let sized = format!("{ended}    size: {}\n", input.len());
        ask(&sized, &input, &constants(text));
    }
}

#[test]
fn two_strings_of_wide_units_are_the_same_when_their_bytes_are() {
    for (name, digits, text) in WIDE.iter().filter(|(name, ..)| name.ends_with(['E', 'e'])) {
        let bytes = hex(digits);
        let fields = ["s", "t"]
            .map(|id| string(id, name, bytes.len(), ""))
            .concat();
        for at in 0..=bytes.len() {
            // The last byte of a unit or the first: still text, or not.
            let mut other = bytes.clone();
            if let Some(byte) = other.get_mut(at) {
                *byte ^= 1;
            }
            let source = format!(
                "meta:\n  id: t\nseq:\n{fields}  - id: same\n    size: 0\n    if: s == t\n"
            );
            let input = [&bytes[..], &other].concat();
            let found = data(&source, &input).unwrap();
            assert_eq!(found.contains("same"), at == bytes.len(), "{name} {text}");
        }
    }
}

#[test]
fn a_number_is_read_from_a_string_in_an_encoding_of_one_byte() {
    for (name, digits, _) in PAGES {
        let mut asked = Vec::new();
        for (text, radix, number) in [("-129", 10, -129), ("+7f", 16, 127), ("0", 2, 0)] {
            let of_ten = format!("s.to_i == {number}");
            let of_other = format!("s.to_i({radix}) == {number}");
            let fields = string("s", name, text.len(), "");
            asked.clear();
            asked.push((of_other, true));
            if radix == 10 {
                asked.push((of_ten, true));
            }
            ask(&fields, text.as_bytes(), &asked);
        }
        // What is not a number has no answer: no match.
        let bytes = hex(digits);
        let field = string("s", name, bytes.len(), "");
        let source =
            format!("meta:\n  id: t\nseq:\n{field}  - id: x\n    size: 0\n    if: s.to_i == 1\n");
        assert_eq!(data(&source, &bytes), None, "{name}");
    }
}

#[test]
fn two_strings_in_an_encoding_of_one_byte_are_in_the_order_of_their_characters() {
    for (name, digits, text) in PAGES {
        let bytes = hex(digits);
        let mut other: Vec<u8> = bytes.clone();
        other.reverse();
        let reversed: String = text.chars().rev().collect();
        let fields = [("s", name), ("t", name)]
            .map(|(id, name)| string(id, name, bytes.len(), ""))
            .concat();
        let cases = [(*text, &bytes), (&reversed, &other)].map(|(second, bytes_of)| {
            let asked = [
                ("s == t".to_string(), *text == second),
                ("s != t".to_string(), *text != second),
                ("s < t".to_string(), *text < second),
                ("s >= t".to_string(), *text >= second),
                (
                    "(s + \"a\") > t".to_string(),
                    format!("{text}a").as_str() > second,
                ),
            ];
            ([&bytes[..], bytes_of].concat(), asked)
        });
        ask_each(
            &fields,
            &cases
                .each_ref()
                .map(|(input, asked)| (&input[..], &asked[..])),
        );
    }
}

#[test]
fn a_string_in_an_encoding_of_one_byte_is_held_between_two_of_ascii() {
    for (name, digits, text) in PAGES {
        let bytes = hex(digits);
        for (keys, holds) in [
            ("min: '\"A\"'", *text >= "A"),
            ("min: '\"~\"'", *text >= "~"),
            ("max: '\"~\"'", *text <= "~"),
            ("max: '\"A\"'", *text <= "A"),
        ] {
            let field = string(
                "s",
                name,
                bytes.len(),
                &format!("    valid:\n      {keys}\n"),
            );
            let found = data(&format!("meta:\n  id: t\nseq:\n{field}"), &bytes);
            assert_eq!(found.is_some(), holds, "{name} {keys}");
        }
    }
}

#[test]
fn a_string_in_an_encoding_of_one_byte_ends_at_one_zero() {
    for (name, digits, text) in PAGES {
        let bytes = hex(digits);
        let input = [&bytes[..], &[0, 0, 7]].concat();
        let ended = format!("  - id: s\n    type: strz\n    encoding: {name}\n");
        let fields = format!("{ended}  - id: rest\n    size-eos: true\n");
        let asked = [
            (format!("s == \"{text}\""), true),
            (format!("s.length == {}", text.chars().count()), true),
            ("rest.size == 2".to_string(), true),
        ];
        ask(&fields, &input, &asked);
        // In a count of bytes: what follows the zero is dropped.
        let size = input.len();
        let fields = format!("{ended}    size: {size}\n");
        ask(&fields, &input, &asked[..2]);
    }
}

#[test]
fn a_string_in_an_encoding_of_several_bytes_is_compared_with_constants() {
    for (name, digits, text) in SEVERAL {
        let bytes = hex(digits);
        let field = string("s", name, bytes.len(), "");
        ask(&field, &bytes, &constants(text));
        hold(name, &bytes, text);
        // It ends at one zero byte, which is no part of a character.
        let input = [&bytes[..], &[0, 7]].concat();
        let ended = format!(
            "  - id: s\n    type: strz\n    encoding: {name}\n  - id: rest\n    size-eos: true\n"
        );
        let mut asked = constants(text);
        asked.push(("rest.size == 1".to_string(), true));
        ask(&ended, &input, &asked);
        // One byte that is another one is no longer the text.
        let keys = format!("    valid: '\"{text}\"'\n");
        let source = string("s", name, bytes.len(), &keys);
        let source = format!("meta:\n  id: t\nseq:\n{source}");
        for at in 0..bytes.len() {
            let mut other = bytes.clone();
            other[at] ^= 1;
            assert_eq!(data(&source, &other), None, "{name} {other:02x?}");
        }
    }
}

#[test]
fn a_constant_at_two_places_of_a_table_is_found_at_each() {
    // As many texts as there are bytes that are this constant.
    for (name, constant, places) in [
        ("Big5", "十", ["a2cc", "a451"]),
        ("Big5", "／", ["a1fe", "a241"]),
        ("windows-31j", "ⅰ", ["eeef", "fa40"]),
    ] {
        for place in places {
            let bytes = hex(place);
            let asked = [constants(constant), measures(constant)].concat();
            ask(&string("s", name, 2, ""), &bytes, &asked);
            hold(name, &bytes, constant);
        }
    }
}

#[test]
fn two_strings_of_several_bytes_are_the_same_when_their_bytes_are() {
    for (name, digits, _) in SEVERAL {
        // Two strings are not compared where a character has two places.
        if ["SJIS", "windows-31j", "Big5"].contains(name) {
            continue;
        }
        let bytes = hex(digits);
        let fields = ["s", "t"]
            .map(|id| string(id, name, bytes.len(), ""))
            .concat();
        let source =
            format!("meta:\n  id: t\nseq:\n{fields}  - id: same\n    size: 0\n    if: s == t\n");
        let mut other = bytes.clone();
        other[0] ^= 1;
        for (second, is) in [(&bytes, true), (&other, false)] {
            let found = data(&source, &[&bytes[..], second].concat()).unwrap();
            assert_eq!(found.contains("same"), is, "{name}");
        }
    }
}

#[test]
fn a_string_of_more_than_a_byte_to_a_character_is_measured_in_characters() {
    for (name, digits, text) in WIDE.iter().chain(SEVERAL) {
        let bytes = hex(digits);
        let field = string("s", name, bytes.len(), "");
        ask(&field, &bytes, &measures(text));
        // A part that goes past the end has no answer: no match.
        let count = text.chars().count();
        for (from, to, answers) in [
            (0, count, true),
            (0, count + 1, false),
            (count + 1, count + 1, false),
        ] {
            let asked =
                format!("  - id: x\n    size: 0\n    if: s.substring({from}, {to}) == \"a\"\n");
            let source = format!("meta:\n  id: t\nseq:\n{field}{asked}");
            assert_eq!(
                data(&source, &bytes).is_some(),
                answers,
                "{name} {from} {to}"
            );
        }
    }
}

/// A text in each encoding whose units are several bytes: UTF-16 and
/// UTF-32 in either order, and with each mark or none where the name says
/// no order.
fn wide(text: &str) -> Vec<(&'static str, Vec<u8>)> {
    let two = |order: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(order).collect::<Vec<_>>();
    let four = |order: fn(u32) -> [u8; 4]| {
        let numbers = text.chars().map(u32::from);
        numbers.flat_map(order).collect::<Vec<_>>()
    };
    let [le, be] = [two(u16::to_le_bytes), two(u16::to_be_bytes)];
    let [le4, be4] = [four(u32::to_le_bytes), four(u32::to_be_bytes)];
    vec![
        ("UTF-16", [&[0xff, 0xfe], &le[..]].concat()),
        ("UTF-16", [&[0xfe, 0xff], &be[..]].concat()),
        ("UTF-16", be.clone()),
        ("UTF-32", [&[0xff, 0xfe, 0, 0], &le4[..]].concat()),
        ("UTF-32", [&[0, 0, 0xfe, 0xff], &be4[..]].concat()),
        ("UTF-32", be4.clone()),
        ("UTF-16LE", le),
        ("UTF-16BE", be),
        ("UTF-32LE", le4),
        ("UTF-32BE", be4),
    ]
}

#[test]
fn a_number_is_read_from_a_string_of_more_than_a_byte_to_a_character() {
    for (text, radix, number) in [
        ("0", 10, Some(0)),
        ("-129", 10, Some(-129)),
        ("+7f", 16, Some(127)),
        ("7F0a", 16, Some(0x7f0a)),
        ("zZ9", 36, Some(35 * 36 * 36 + 35 * 36 + 9)),
        // No number: no digit, one of another radix, what is no digit at
        // the start, inside or at the end.
        ("", 10, None),
        ("-", 10, None),
        ("+-1", 10, None),
        ("12", 2, None),
        ("a1", 10, None),
        ("1é2", 10, None),
        ("12 ", 10, None),
        ("1\u{130}", 10, None),
        ("1\u{3100}", 10, None),
    ] {
        let several = SEVERAL
            .iter()
            .map(|(name, ..)| (*name, text.as_bytes().to_vec()));
        let several = several.filter(|_| text.is_ascii());
        for (name, bytes) in wide(text).into_iter().chain(several) {
            let field = string("s", name, bytes.len(), "");
            match number {
                Some(number) => {
                    let asked = [
                        (format!("s.to_i({radix}) == {number}"), true),
                        (format!("s.to_i({radix}) == {}", number + 1), false),
                    ];
                    ask(&field, &bytes, &asked);
                }
                None => {
                    let asked = format!("  - id: x\n    size: 0\n    if: s.to_i({radix}) == 1\n");
                    let source = format!("meta:\n  id: t\nseq:\n{field}{asked}");
                    assert_eq!(data(&source, &bytes), None, "{name} {text:?}");
                }
            }
        }
    }
    // Zeros around a digit that are not all there, or not zeros.
    for (name, digits) in [
        ("UTF-16LE", "310032"),
        ("UTF-16BE", "003100"),
        ("UTF-16LE", "31003201"),
        ("UTF-16BE", "00310132"),
        ("UTF-32LE", "310000003200"),
        ("UTF-32BE", "0000003100000100"),
        ("UTF-16LE", "0031"),
        ("UTF-16", "3100"),
        ("UTF-16", "fffe0031"),
        ("UTF-16", "feff3100"),
        ("UTF-16", "fefffeff0031"),
        ("UTF-32", "31000000"),
    ] {
        let bytes = hex(digits);
        let field = string("s", name, bytes.len(), "");
        let source =
            format!("meta:\n  id: t\nseq:\n{field}  - id: x\n    size: 0\n    if: s.to_i != 1\n");
        assert_eq!(data(&source, &bytes), None, "{name} {digits}");
    }
}

#[test]
fn a_string_of_more_than_a_byte_to_a_character_is_held_between_two_of_ascii() {
    for (name, digits, text) in WIDE.iter().chain(SEVERAL) {
        let bytes = hex(digits);
        let first = text.chars().next().filter(char::is_ascii);
        let first = first.map_or("~".to_string(), String::from);
        for bound in ["A", "a", "~", "", &first] {
            for (key, holds) in [("min", *text >= bound), ("max", *text <= bound)] {
                let keys = format!("    valid:\n      {key}: '\"{bound}\"'\n");
                let field = string("s", name, bytes.len(), &keys);
                let found = data(&format!("meta:\n  id: t\nseq:\n{field}"), &bytes);
                assert_eq!(found.is_some(), holds, "{name} {key} {bound}");
            }
        }
    }
    for (text, holds) in [
        ("A", true),
        ("Ab", true),
        ("b", true),
        ("bz", true),
        ("bz0", false),
        ("b{", false),
        ("c", false),
        ("bé", false),
        ("@z", false),
        ("", false),
        ("A\u{ffff}", true),
        ("A😀", true),
        ("😀", false),
    ] {
        for (name, bytes) in wide(text) {
            let keys = "    valid:\n      min: '\"A\"'\n      max: '\"bz\"'\n";
            let field = string("s", name, bytes.len(), keys);
            let found = data(&format!("meta:\n  id: t\nseq:\n{field}"), &bytes);
            assert_eq!(found.is_some(), holds, "{name} {text}");
        }
    }
}

/// Encodings of every form: of one byte, of several, that write a
/// character in two ways, or that say no order.
const EVERY_FORM: [&str; 9] = [
    "UTF-8",
    "ISO-8859-1",
    "windows-1252",
    "IBM437",
    "UTF-16LE",
    "UTF-16",
    "UTF-32LE",
    "Shift_JIS",
    "Big5",
];

#[test]
fn strings_in_two_encodings_are_compared_as_text() {
    // The last two are in the order of their characters and not in that of
    // their code units.
    let texts = ["", "a", "ab", "\u{e9}", "\u{2252}", "\u{ff5e}", "\u{1f600}"];
    let conds = ["a == b", "a < b", "a >= b", "a + b == b + a"];
    let writings = |encoding: &str, text| {
        let encoding = Encoding::named(encoding).unwrap();
        encoding.writings(text, 64).unwrap()
    };
    // Each with the next, then with the one four further on.
    let count = EVERY_FORM.len();
    let pairs = [1, 4].map(|by| (0..count).map(move |at| (at, (at + by) % count)));
    let mut answers = [0; 2];
    for (one, other) in pairs.into_iter().flatten() {
        let (one, other) = (EVERY_FORM[one], EVERY_FORM[other]);
        let mut source = "meta: {id: t}\nseq:\n".to_string();
        for (id, encoding) in [("a", one), ("b", other)] {
            source += &format!(
                "  - {{id: n{id}, type: u1}}\n  - {{id: {id}, type: str, size: n{id}, encoding: {encoding}}}\n"
            );
        }
        for (at, cond) in conds.iter().enumerate() {
            source += &format!("  - {{id: same{at}, size: 0, if: {cond}}}\n");
        }
        let parsers = parsers(&source);
        for (a, b) in texts.iter().flat_map(|a| texts.map(|b| (*a, b))) {
            let expected = [a == b, a < b, a >= b, [a, b].concat() == [b, a].concat()];
            let written = writings(one, a).into_iter();
            for (first, second) in
                written.flat_map(|a| writings(other, b).into_iter().map(move |b| (a.clone(), b)))
            {
                let len = |bytes: &[u8]| [bytes.len() as u8];
                let input = [&len(&first)[..], &first, &len(&second), &second].concat();
                let data = json(&parsers, &input).unwrap();
                let found = [0, 1, 2, 3].map(|at| data.contains(&format!("\"same{at}\"")));
                assert_eq!(found, expected, "{a:?} in {one}, {b:?} in {other}");
                let held = expected.iter().filter(|held| **held).count();
                answers = [answers[0] + 4 - held, answers[1] + held];
            }
        }
        // Bytes that are no text are no match, where they are written again.
        if one == "UTF-16LE" {
            assert_eq!(json(&parsers, b"\x01a\x00"), None, "{other}");
        }
    }
    assert!(answers.iter().all(|count| *count > 500), "{answers:?}");
}
