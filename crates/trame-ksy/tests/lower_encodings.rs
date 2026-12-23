//! A string in the code pages 437, 1251 and 1252 or in Shift_JIS compared
//! with a constant: the constant is written in the encoding of the field,
//! and what cannot be written so is refused by name. The plans are run on
//! bytes by the reference engine.
//!
//! One description and one file are those of Kaitai's test suite, read
//! from its submodule when it is there. Everything else is written for
//! this file.

use std::path::Path;

use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_WRITINGS, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

fn refused(source: &str) -> Vec<String> {
    match lower(&library(source)) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// What a description finds in these bytes: the data, or `no match` when
/// they are not what it says.
fn read(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new());
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(&lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// A string of some bytes in an encoding, held to what `valid` says.
fn held(size: usize, encoding: &str, valid: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: x
    type: str
    size: {size}
    encoding: {encoding}
    valid:
{valid}
"
    )
}

/// A string held to one constant.
fn equal(size: usize, encoding: &str, constant: &str) -> String {
    held(size, encoding, &format!("      eq: '\"{constant}\"'"))
}

#[test]
fn a_string_in_a_code_page_is_held_to_a_constant_written_in_that_code_page() {
    // The constant, the name of the encoding as a description may write
    // it, and the bytes that are this text there.
    let cases: [(&str, &[&str], &[u8]); 8] = [
        ("░▒▓", &["IBM437", "cp437", "Cp437"], &[0xb0, 0xb1, 0xb2]),
        (
            "При№",
            &["windows-1251", "CP1251"],
            &[0xcf, 0xf0, 0xe8, 0xb9],
        ),
        ("€5”", &["windows-1252", "cp1252"], &[0x80, 0x35, 0x94]),
        (
            "こんにちは",
            &["SJIS", "sjis", "Shift_JIS"],
            &[0x82, 0xb1, 0x82, 0xf1, 0x82, 0xc9, 0x82, 0xbf, 0x82, 0xcd],
        ),
        // One byte and two in the same string.
        ("aｱ亜", &["SJIS"], &[0x61, 0xb1, 0x88, 0x9f]),
        // The same character, at the byte of each code page.
        ("é", &["IBM437"], &[0x82]),
        ("é", &["windows-1252"], &[0xe9]),
        ("Ж", &["cp1251"], &[0xc6]),
    ];
    for (constant, names, bytes) in cases {
        for name in names {
            let source = equal(bytes.len(), name, constant);
            let expected = format!(r#"{{"x":"{constant}"}}"#);
            assert_eq!(read(&source, bytes), expected, "{name} {constant}");
            // Any byte that is another one is another text, or none.
            for at in 0..bytes.len() {
                for other in [0x00, 0x20, 0x41, 0x82, 0x98, 0xb1, 0xe9, 0xff] {
                    let mut input = bytes.to_vec();
                    input[at] = other;
                    let same = other == bytes[at];
                    let found = read(&source, &input);
                    assert_eq!(found == expected, same, "{name} {input:02x?}");
                    assert!(same || found == "no match", "{name} {input:02x?}");
                }
            }
        }
        // The bytes of the constant in UTF-8 are not the constant.
        if !constant.is_ascii() {
            let source = equal(constant.len(), names[0], constant);
            assert_eq!(read(&source, constant.as_bytes()), "no match", "{constant}");
        }
    }
    // The byte of one code page is not the constant in another.
    assert_eq!(read(&equal(1, "IBM437", "é"), &[0xe9]), "no match");
    assert_eq!(read(&equal(1, "windows-1252", "é"), &[0x82]), "no match");
}

#[test]
fn a_string_in_a_code_page_is_held_to_one_of_several_constants() {
    let valid = "      any-of: ['\"こ\"', '\"ab\"', '\"ｱｲ\"']";
    let source = held(2, "SJIS", valid);
    assert_eq!(read(&source, &[0x82, 0xb1]), r#"{"x":"こ"}"#);
    assert_eq!(read(&source, b"ab"), r#"{"x":"ab"}"#);
    assert_eq!(read(&source, &[0xb1, 0xb2]), r#"{"x":"ｱｲ"}"#);
    assert_eq!(read(&source, &[0x82, 0xb2]), "no match");
    assert_eq!(read(&source, &[0xb1, 0xb1]), "no match");
    // A constant alone is the same as `eq`.
    let source = "
meta:
  id: t
seq:
  - id: x
    type: str
    size: 3
    encoding: IBM437
    valid: '\"░▒▓\"'
";
    assert_eq!(read(source, &[0xb0, 0xb1, 0xb2]), r#"{"x":"░▒▓"}"#);
    assert_eq!(read(source, &[0xb0, 0xb1, 0xb1]), "no match");
}

#[test]
fn a_string_in_a_code_page_chooses_what_is_read_after_it() {
    // A comparison in a condition, and a choice of types on the string.
    let source = "
meta:
  id: t
seq:
  - id: kind
    type: str
    size: 2
    encoding: SJIS
  - id: flag
    type: u1
    if: kind == \"あ\"
  - id: body
    type:
      switch-on: kind
      cases:
        '\"あ\"': one
        '\"ｱa\"': two
types:
  one:
    seq:
      - id: byte
        type: u1
  two:
    seq:
      - id: word
        type: str
        size: 2
        encoding: cp1251
        valid: '\"да\"'
";
    assert_eq!(
        read(source, &[0x82, 0xa0, 7, 9]),
        r#"{"kind":"あ","flag":7,"body":{"byte":9}}"#
    );
    assert_eq!(
        read(source, &[0xb1, 0x61, 0xe4, 0xe0]),
        r#"{"kind":"ｱa","body":{"word":"да"}}"#
    );
    // The word is another one.
    assert_eq!(read(source, &[0xb1, 0x61, 0xe4, 0xe1]), "no match");
    // Neither constant: no flag, and no type for the body.
    assert_eq!(read(source, &[0x82, 0xa1, 7, 9]), r#"{"kind":"ぃ"}"#);
}

#[test]
fn a_string_in_a_code_page_is_ordered_against_ascii() {
    // The bytes of a code page are ordered as its characters are against
    // ASCII: a byte from 0x80 on is a character above every one of ASCII,
    // or the first byte of one.
    let valid = "      min: '\"b\"'\n      max: '\"y\"'";
    for name in ["IBM437", "cp1251", "windows-1252", "SJIS"] {
        let source = held(2, name, valid);
        for inside in [&b"b "[..], b"ba", b"mm", b"xz", &[0x78, 0xb1]] {
            assert_ne!(read(&source, inside), "no match", "{name} {inside:02x?}");
        }
        for outside in [&b"a~"[..], b"ya", b"zz", &[0x61, 0xb1], &[0xb1, 0x61]] {
            assert_eq!(read(&source, outside), "no match", "{name} {outside:02x?}");
        }
    }
    // The first byte of two in Shift_JIS, and the two together.
    let source = held(2, "SJIS", valid);
    assert_eq!(read(&source, &[0x82, 0xa0]), "no match");
    assert_eq!(
        read(&held(3, "SJIS", valid), &[0x63, 0x82, 0xa0]),
        r#"{"x":"cあ"}"#
    );
    // A bound that is not ASCII is still not written out.
    for name in ["IBM437", "SJIS"] {
        let refusals = refused(&held(2, name, "      min: '\"é\"'"));
        let expected = match name {
            "IBM437" => "t/x: valid/min or max on a string that is not ASCII",
            // Code page 932 has no such character.
            _ => "t/x: encoding/cannot write a constant",
        };
        assert_eq!(refusals, [expected], "{name}");
    }
}

#[test]
fn the_value_compared_is_the_one_without_its_terminator_and_its_padding() {
    let field = |about: &str, constant: &str| {
        format!(
            "
meta:
  id: t
seq:
  - id: x
    type: {about}
    valid: '\"{constant}\"'
  - id: after
    type: u1
"
        )
    };
    // Up to a zero.
    let source = field("strz\n    encoding: SJIS", "こ");
    assert_eq!(
        read(&source, &[0x82, 0xb1, 0, 5]),
        r#"{"x":"こ","after":5}"#
    );
    assert_eq!(read(&source, &[0x82, 0xb2, 0, 5]), "no match");
    assert_eq!(read(&source, &[0x82, 0xb1, 0x61, 0, 5]), "no match");
    // In counted bytes, padded with spaces.
    let source = field(
        "str\n    size: 5\n    pad-right: 0x20\n    encoding: cp437",
        "░▒▓",
    );
    assert_eq!(
        read(&source, &[0xb0, 0xb1, 0xb2, 0x20, 0x20, 5]),
        r#"{"x":"░▒▓","after":5}"#
    );
    assert_eq!(
        read(&source, &[0xb0, 0xb1, 0xb2, 0x20, 0x21, 5]),
        "no match"
    );
    // A terminator that is the second byte of a pair ends the string
    // there, as it ends any bytes: the string is never the character, and
    // no input is valid.
    let about = "str\n    size: 2\n    terminator: 0x41\n    encoding: SJIS";
    let source = field(about, "ア");
    assert_eq!(read(&source, &[0x83, 0x41, 5]), "no match");
    assert_eq!(read(&source, &[0x83, 0x42, 5]), "no match");
    // Without the constant, the string is cut there and is not text.
    let free = source.replace("    valid: '\"ア\"'\n", "");
    assert_eq!(
        read(&free, &[0x83, 0x41, 5]),
        r#"{"x":{"encoding":"SJIS","bytes":"83"},"after":5}"#
    );
    assert_eq!(read(&free, &[0x83, 0x42, 5]), r#"{"x":"ィ","after":5}"#);
}

#[test]
fn a_constant_that_a_code_page_cannot_write_is_refused() {
    let cannot = ["t/x: encoding/cannot write a constant"];
    let cases = [
        // No such character in the code page.
        ("IBM437", "€"),
        ("cp437", "あ"),
        ("cp1251", "é"),
        ("windows-1252", "Ж"),
        ("windows-1252", "a\u{3b1}"),
        ("SJIS", "é"),
        ("SJIS", "€"),
        // The yen and the overline, which code page 932 does not have at
        // 0x5C and 0x7E, and the wave dash, which it has as another
        // character.
        ("SJIS", "¥"),
        ("SJIS", "‾"),
        ("SJIS", "\u{301c}"),
        // What bytes that are not text may be read as.
        ("IBM437", "\u{fffd}"),
        ("SJIS", "こ\u{fffd}"),
    ];
    for (name, constant) in cases {
        assert_eq!(
            refused(&equal(4, name, constant)),
            cannot,
            "{name} {constant}"
        );
        let among = format!("      any-of: ['\"a\"', '\"{constant}\"']");
        assert_eq!(refused(&held(4, name, &among)), cannot, "{name} {constant}");
    }
    // The same character where it stands at one place only is written.
    assert_eq!(
        read(&equal(2, "SJIS", "～"), &[0x81, 0x60]),
        r#"{"x":"～"}"#
    );
}

/// Where three characters stand in code page 932.
const TWICE: [(&str, &[[u8; 2]]); 3] = [
    ("￢", &[[0x81, 0xca], [0xee, 0xf9], [0xfa, 0x54]]),
    ("∵", &[[0x81, 0xe6], [0x87, 0x9a], [0xfa, 0x5b]]),
    ("ⅰ", &[[0xee, 0xef], [0xfa, 0x40]]),
];

#[test]
fn a_constant_is_found_in_every_way_that_an_encoding_writes_it() {
    for (constant, places) in TWICE {
        let around = format!("a{constant}b");
        let source = equal(4, "SJIS", &around);
        let compared = format!(
            "
meta:
  id: t
seq:
  - id: x
    type: str
    size: 4
    encoding: SJIS
  - id: same
    size: 0
    if: x == \"{around}\"
  - id: raw
    size: 4
  - id: made
    size: 0
    if: raw.to_s(\"SJIS\") == \"{around}\"
"
        );
        // Every pair that starts as one of its places, and every one that
        // ends so.
        let halves = places.iter().flat_map(|[first, second]| {
            let ends = (0..=u8::MAX).map(|end| [*first, end]);
            ends.chain((0..=u8::MAX).map(|start| [start, *second]))
        });
        let mut found = 0;
        for [first, second] in halves {
            let input = [b'a', first, second, b'b'];
            let is = places.contains(&[first, second]);
            let data = read(&source, &input);
            assert_eq!(data != "no match", is, "{constant} {input:02x?}");
            let twice = [input, input].concat();
            let data = read(&compared, &twice);
            assert_eq!(data.contains("\"same\""), is, "{constant} {input:02x?}");
            assert_eq!(data.contains("\"made\""), is, "{constant} {input:02x?}");
            found += usize::from(is);
        }
        assert!(found >= 2 * places.len(), "{constant}");
    }
}

#[test]
fn a_constant_written_in_several_ways_is_the_value_before_its_terminator_and_padding() {
    // The second byte of one place ends the string, that of the others
    // does not; and the last byte of one is the padding.
    let source = |keys: &str| {
        let field = "    type: str\n    size: 4\n    encoding: SJIS\n";
        format!("meta:\n  id: t\nseq:\n  - id: x\n{field}{keys}    valid: '\"￢\"'\n")
    };
    for (keys, value, holds) in [
        ("    terminator: 0x54\n", [0x81, 0xca, 0x54, 0x61], true),
        ("    terminator: 0x54\n", [0xee, 0xf9, 0x54, 0x54], true),
        ("    terminator: 0x54\n", [0xfa, 0x54, 0x54, 0x54], false),
        ("    pad-right: 0xf9\n", [0x81, 0xca, 0xf9, 0xf9], true),
        ("    pad-right: 0xf9\n", [0xee, 0xf9, 0xf9, 0xf9], false),
        ("    pad-right: 0xf9\n", [0xfa, 0x54, 0xf9, 0xf9], true),
        ("    pad-right: 0xf9\n", [0xfa, 0x54, 0xf9, 0xf8], false),
    ] {
        let found = read(&source(keys), &value) != "no match";
        assert_eq!(found, holds, "{keys}{value:02x?}");
    }
}

#[test]
fn a_constant_written_in_too_many_ways_is_refused() {
    // Each of these characters stands at two places: 2 to the 6 ways, and
    // 2 to the 7.
    let ways = |count: usize| equal(2 * count, "SJIS", &"ⅰ".repeat(count));
    let input = [0xee, 0xef, 0xfa, 0x40].repeat(3);
    assert_ne!(read(&ways(6), &input), "no match");
    let expected = [format!(
        "t/x: encoding/a constant written in more than {MAX_WRITINGS} ways"
    )];
    assert_eq!(MAX_WRITINGS, 64);
    assert_eq!(refused(&ways(7)), expected);
    // As many as there can be do not take longer to refuse.
    assert_eq!(refused(&ways(10_000)), expected);
}

#[test]
fn a_constant_in_another_encoding_is_still_refused_by_the_name_of_the_encoding() {
    // Names that are not known.
    for name in ["KOI8-U", "CP950", "IBM4370"] {
        let expected = [format!("t/x: encoding/{name}")];
        assert_eq!(refused(&equal(1, name, "a")), expected, "{name}");
        let ordered = held(1, name, "      min: '\"a\"'");
        assert_eq!(refused(&ordered), expected, "{name}");
    }
}

#[test]
fn the_description_of_the_suite_with_constants_in_sjis_and_ibm437_is_lowered() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    let Ok(source) = std::fs::read_to_string(suite.join("formats/valid_eq_str_encodings.ksy"))
    else {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return;
    };
    assert_eq!(refused(&source), ["lowered"]);
    let input = std::fs::read(suite.join("src/str_encodings.bin")).unwrap();
    let expected = concat!(
        r#"{"len_of_1":10,"str1":"Some ASCII","len_of_2":15,"str2":"こんにちは","#,
        r#""len_of_3":10,"str3":"こんにちは","len_of_4":3,"str4":"░▒▓"}"#
    );
    assert_eq!(read(&source, &input), expected);
    // Each string is held to its constant: any byte of one that changes
    // makes the file other than what the description says. The strings in
    // SJIS and in IBM437 are the last thirteen bytes, but for the length
    // of the second.
    assert_eq!(input.len(), 46);
    for at in (31..41).chain(43..46) {
        let mut other = input.clone();
        other[at] ^= 1;
        assert_eq!(read(&source, &other), "no match", "byte {at}");
    }
}

#[test]
fn two_strings_are_not_compared_where_a_text_has_two_writings() {
    let refused = |name: &str, op: &str| {
        let field =
            |id: &str| format!("  - id: {id}\n    type: str\n    size: 4\n    encoding: {name}\n");
        let fields = [field("a"), field("b")].concat();
        let same = format!("  - id: same\n    size: 0\n    if: a {op} b\n");
        refused(&format!("meta:\n  id: t\nseq:\n{fields}{same}"))
    };
    // The same text in either order; one character at two places.
    for name in ["UTF-16", "utf32", "SJIS", "windows-31j", "Big5"] {
        let same = [format!(
            "t/same: encoding/{name} for strings compared with each other"
        )];
        assert_eq!(refused(name, "=="), same);
        assert_eq!(refused(name, "!="), same);
        let order = format!("t/same: encoding/{name} for strings put in order");
        assert_eq!(refused(name, "<"), [order]);
    }
    // Where the low byte comes first, bytes are not in the order of
    // characters; nor are they in UTF-16, past U+FFFF.
    for (name, expected) in [
        ("UTF-16LE", Some("UTF-16LE")),
        ("UTF-16BE", Some("UTF-16BE")),
        ("UTF-32LE", Some("UTF-32LE")),
        ("UTF-32BE", None),
        ("GB2312", Some("GB2312")),
        ("GB18030", Some("GB18030")),
        ("EUC-JP", Some("EUC-JP")),
    ] {
        assert_eq!(refused(name, "=="), ["lowered"]);
        let expected = match expected {
            Some(name) => format!("t/same: encoding/{name} for strings put in order"),
            None => "lowered".to_string(),
        };
        assert_eq!(refused(name, ">="), [expected]);
    }
}
