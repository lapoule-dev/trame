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

/// What is asked of a string `s` that is this text, and whether it holds:
/// which text it is, how long, reversed, its parts, and joined to another.
fn of_text(text: &str) -> Vec<(String, bool)> {
    let characters: Vec<char> = text.chars().collect();
    let count = characters.len();
    let part = |from: usize, to: usize| characters[from..to].iter().collect::<String>();
    let reversed: String = characters.iter().rev().collect();
    let mut asked = vec![
        (format!("s == \"{text}\""), true),
        (format!("s != \"{text}\""), false),
        (format!("s == \"{}\"", part(0, count - 1)), false),
        (format!("s == \"{text}a\""), false),
        (format!("s == \"{}a\"", part(0, count - 1)), false),
        (format!("s.length == {count}"), true),
        (format!("s.length == {}", count + 1), false),
        (format!("s.reverse == \"{reversed}\""), true),
        (format!("s.reverse == \"{text}\""), reversed == text),
        (format!("(\"<\" + s) == \"<{text}\""), true),
        (format!("(s + \">\") == \"{text}\""), false),
    ];
    for from in 0..count {
        for to in from..=count {
            let part = part(from, to);
            asked.push((format!("s.substring({from}, {to}) == \"{part}\""), true));
            asked.push((format!("s.substring({from}, {to}) == \"{part}a\""), false));
        }
    }
    asked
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

#[test]
fn what_a_plan_asks_of_a_string_in_an_encoding_of_one_byte_is_true_of_its_text() {
    for (name, digits, text) in PAGES {
        let bytes = hex(digits);
        ask(&string("s", name, bytes.len(), ""), &bytes, &of_text(text));
        // Bytes read as text, and a string held to be a constant.
        let raw = format!("  - id: raw\n    size: {}\n", bytes.len());
        let asked = [
            (format!("raw.to_s(\"{name}\") == \"{text}\""), true),
            (format!("raw.to_s(\"{name}\") == \"{text}a\""), false),
        ];
        ask(&raw, &bytes, &asked);
        let held = string(
            "s",
            name,
            bytes.len(),
            &format!("    valid: '\"{text}\"'\n"),
        );
        ask(&held, &bytes, &[]);
        let source = |keys: &str| {
            let fields = string("s", name, bytes.len(), keys);
            format!("meta:\n  id: t\nseq:\n{fields}")
        };
        let other = source(&format!("    valid: '\"a{text}\"'\n"));
        assert_eq!(data(&other, &bytes), None, "{name}");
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
