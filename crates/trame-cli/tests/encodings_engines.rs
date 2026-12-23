//! What a plan does with a string in each encoding, by every engine: what
//! is asked of the string is true where it is true of the text.
//!
//! Each thing asked is written twice in a description: as the condition of
//! a field, which the plan works out from the bytes, and as the value of
//! an instance, which is worked out from the text that the data holds.
//! Both must be what is said here.
//!
//! The bytes are those that Python 3.13 writes: `text.encode(name)`.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The data of these bytes read with a description, which every engine
/// gives: nothing when they do not match.
fn data(source: &str, input: &[u8]) -> Option<String> {
    let library =
        Library::alone(import(source).unwrap_or_else(|error| panic!("{error}\n{source}")));
    let read = |engine| {
        let parser = Parser::new(&library, engine);
        let parser = parser.unwrap_or_else(|error| panic!("{error}\n{source}"));
        parser.parse(input).unwrap().map(|(_, data)| data)
    };
    let first = read(Engine::Reference);
    for engine in Engine::ALL {
        assert_eq!(read(engine), first, "{engine:?}\n{source}");
    }
    first
}

/// The bytes that these digits write.
fn hex(digits: &str) -> Vec<u8> {
    let (pairs, rest) = digits.as_bytes().as_chunks::<2>();
    assert!(rest.is_empty(), "{digits}");
    let byte = |pair: &[u8; 2]| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16);
    pairs.iter().map(|pair| byte(pair).unwrap()).collect()
}

/// Reads fields, then asks each of these things of them, by the plan and
/// of the data: each must be what is said beside it.
fn ask(fields: &str, input: &[u8], asked: &[(String, bool)]) {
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
    let data = data(&source, input).unwrap_or_else(|| panic!("no match\n{source}"));
    for (at, (asked, holds)) in asked.iter().enumerate() {
        let of_plan = data.contains(&format!("\"plan{at}\":"));
        assert_eq!(of_plan, *holds, "{asked} by the plan\n{fields}{data}");
        let of_data = data.contains(&format!("\"data{at}\":true"));
        assert_eq!(of_data, *holds, "{asked} of the data\n{fields}{data}");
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
        for (second, bytes_of) in [(*text, &bytes), (&reversed, &other)] {
            let fields = [("s", name), ("t", name)]
                .map(|(id, name)| string(id, name, bytes.len(), ""))
                .concat();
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
            ask(&fields, &[&bytes[..], bytes_of].concat(), &asked);
        }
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
            ask(&string("s", name, 2, ""), &bytes, &constants(constant));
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
