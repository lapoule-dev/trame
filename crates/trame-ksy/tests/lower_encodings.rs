//! A string in the code pages 437, 1251 and 1252 or in Shift_JIS compared
//! with a constant: the constant is written in the encoding of the field,
//! and what cannot be written so is refused by name. The plans are run on
//! bytes by the reference engine.
//!
//! One description and one file are those of Kaitai's test suite, read
//! from its submodule when it is there. Everything else is written for
//! this file.

use std::path::Path;

use trame_core::encoding::Encoding;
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
    // A bound that is not ASCII is one of characters, whatever bytes write
    // them: the string is written again in UTF-8. Code page 932 has no such
    // character, and its strings are put in order with it all the same.
    let above = |name| held(2, name, "      min: '\"é\"'");
    // 0x82 is that character in code page 437, 0xe1 is ß and 0x9b is ¢.
    for (inside, holds) in [
        (&[0x82, 0x61][..], true),
        (&[0x82, 0x00], true),
        (&[0xe1, 0x61], false),
        (&[0x9b, 0x61], false),
        (b"zz", false),
    ] {
        let found = read(&above("IBM437"), inside);
        assert_eq!(found != "no match", holds, "{inside:02x?}");
    }
    assert_eq!(read(&above("SJIS"), &[0x82, 0xa0]), r#"{"x":"あ"}"#);
    assert_eq!(read(&above("SJIS"), b"zz"), "no match");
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
fn no_string_is_a_constant_that_its_code_page_cannot_write() {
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
    ];
    for (name, constant) in cases {
        let never = equal(4, name, constant);
        let among = format!("      any-of: ['\"aaaa\"', '\"{constant}\"']");
        let among = held(4, name, &among);
        for input in [
            &b"aaaa"[..],
            b"\\\\~~",
            b"\0\0\0\0",
            &[0x81, 0x60, 0x80, 0x5c],
        ] {
            let found = read(&never, input);
            assert_eq!(found, "no match", "{name} {constant} {input:x?}");
            let is = read(&among, input) != "no match";
            assert_eq!(is, input == b"aaaa", "{name} {constant} {input:x?}");
        }
    }
    // Neither is what stands for bytes that are no text: they are no string.
    for (name, constant, no_text) in [
        ("SJIS", "\u{fffd}", &[0x81][..]),
        ("SJIS", "こ\u{fffd}", &[0x82, 0xb1, 0x81]),
        ("UTF-8", "\u{fffd}", &[0xff]),
    ] {
        let input = [no_text, &[0; 4][no_text.len()..]].concat();
        assert_eq!(read(&equal(4, name, constant), &input), "no match");
        let among = held(
            4,
            name,
            &format!("      any-of: ['\"aaaa\"', '\"{constant}\"']"),
        );
        assert_eq!(read(&among, &input), "no match", "{name}");
        assert_ne!(read(&among, b"aaaa"), "no match", "{name}");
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
fn two_strings_are_written_again_only_where_their_bytes_do_not_say() {
    // How many of the two are, to be compared.
    let again = |name: &str, op: &str| {
        let field =
            |id: &str| format!("  - id: {id}\n    type: str\n    size: 4\n    encoding: {name}\n");
        let fields = [field("a"), field("b")].concat();
        let same = format!("  - id: same\n    size: 0\n    if: a {op} b\n");
        let lowered = lowered(&format!("meta:\n  id: t\nseq:\n{fields}{same}"));
        format!("{:?}", lowered.plan).matches("make: Make").count()
    };
    // The same text in either order; one character at two places.
    for name in ["UTF-16", "utf32", "SJIS", "windows-31j", "Big5"] {
        for op in ["==", "!=", "<"] {
            assert_eq!(again(name, op), 2, "{name} {op}");
        }
    }
    // Where the low byte comes first, bytes are not in the order of
    // characters; nor are they in UTF-16, past U+FFFF.
    for (name, ordered) in [
        ("UTF-16LE", 2),
        ("UTF-16BE", 2),
        ("UTF-32LE", 2),
        ("UTF-32BE", 0),
        ("GB2312", 2),
        ("GB18030", 2),
        ("EUC-JP", 2),
        ("UTF-8", 0),
        ("windows-1252", 0),
    ] {
        assert_eq!(again(name, "=="), 0, "{name}");
        assert_eq!(again(name, ">="), ordered, "{name}");
    }
}

/// Every string of so many bytes over these.
fn words(letters: &[u8], len: u32) -> Vec<Vec<u8>> {
    let letter = |number: usize, at: u32| letters[number / letters.len().pow(at) % letters.len()];
    let word = |number: usize| (0..len).map(|at| letter(number, at)).collect();
    (0..letters.len().pow(len)).map(word).collect()
}

#[test]
fn the_characters_of_bytes_that_are_text_are_those_of_the_text() {
    // Bytes that start characters, that end them, that do both.
    let several = [0x30, 0x39, 0x41, 0x81, 0x8e, 0x8f, 0xa1, 0xb0, 0xfe];
    let sixteen = [0x00, 0x41, 0xd8, 0xdc];
    let thirty_two = [0x00, 0x01, 0x41];
    for (name, letters, len) in [
        ("SJIS", &several[..], 4),
        ("EUC-JP", &several, 4),
        ("EUC-KR", &several, 4),
        ("Big5", &several, 4),
        ("GB2312", &several, 4),
        ("GBK", &several, 4),
        ("GB18030", &several, 4),
        ("UTF-8", &[0x41, 0xc3, 0xa9, 0xe2, 0x82, 0xac], 4),
        ("UTF-16LE", &sixteen, 6),
        ("UTF-16BE", &sixteen, 6),
        ("UTF-16", &sixteen, 6),
        ("UTF-16", &[0x00, 0x41, 0xff, 0xfe], 6),
        ("UTF-32LE", &thirty_two, 8),
        ("UTF-32BE", &thirty_two, 8),
        ("UTF-32", &[0x00, 0xff, 0xfe], 8),
    ] {
        let encoding = Encoding::named(name).unwrap();
        let field = format!(
            "meta:\n  id: t\nseq:\n  - id: x\n    type: str\n    size: {len}\n    encoding: {name}\n"
        );
        let count = lowered(&format!("{field}  - id: n\n    size: x.length\n"));
        let part = lowered(&format!(
            "{field}  - id: is\n    size: 1\n    if: 'x.substring(1, 2) == \"A\"'\n"
        ));
        // Where a plan stops once the string is read.
        let stop = |lowered: &Lowered, input: &[u8]| {
            let found = plan::run(&lowered.plan, input).unwrap();
            found.map(|found| found.end - len as usize)
        };
        let mut texts = 0;
        for word in words(letters, len) {
            let input = [&word[..], &[7; 8]].concat();
            let counted = stop(&count, &input).unwrap();
            let part = stop(&part, &input);
            let Some(text) = encoding.decode(&word) else {
                // Whatever is counted, there is an end to it.
                assert!(counted <= word.len(), "{name} {word:02x?}");
                continue;
            };
            texts += 1;
            assert_eq!(counted, text.chars().count(), "{name} {word:02x?}");
            // 1 when it is there and is the constant, 0 when it is not.
            let expected = text.chars().nth(1).map(|c| usize::from(c == 'A'));
            assert_eq!(part, expected, "{name} {word:02x?}");
        }
        assert!(texts > 0, "{name}");
    }
}

#[test]
fn a_long_string_is_measured_within_what_a_run_may_take() {
    let len = 300_000;
    for (name, unit) in [
        ("SJIS", &[0x88, 0x9f][..]),
        ("EUC-JP", &[0x8f, 0xb0, 0xa1]),
        ("GB18030", &[0x90, 0x30, 0x81, 0x30]),
        ("GB18030", b"a"),
        ("UTF-16", &[0xd8, 0x3d, 0xde, 0x00]),
        ("UTF-32", &[0, 0, 0, 0x61]),
    ] {
        let count = len / unit.len();
        let last = count - 1;
        let source = format!(
            "
meta:
  id: t
seq:
  - id: x
    type: str
    size: {len}
    encoding: {name}
  - id: is
    size: 1
    if: 'x.length == {count} and x.substring({last}, {count}) != \"a\"'
"
        );
        let input = [unit.repeat(count), vec![0]].concat();
        let found = plan::run(&lowered(&source).plan, &input).unwrap();
        let end = len + usize::from(unit != b"a" && unit != [0, 0, 0, 0x61]);
        assert_eq!(found.map(|found| found.end), Some(end), "{name}");
        // Past the end, there is no part.
        let past = u32::MAX;
        let source = source.replace(&format!("({last}, {count})"), &format!("({past}, {past})"));
        let found = plan::run(&lowered(&source).plan, &input).unwrap();
        assert!(found.is_none(), "{name}");
    }
}

#[test]
fn a_character_has_all_that_continues_it_even_where_that_is_not_text() {
    // "A", then what continues a character and not this one: the part is
    // not "A" alone. After it, "A" is.
    for (name, input) in [
        ("UTF-8", &[0x41, 0x80, 0x41][..]),
        ("UTF-16LE", &[0x41, 0, 0, 0xdc, 0x41, 0]),
        ("UTF-16BE", &[0, 0x41, 0xdc, 0, 0, 0x41]),
        ("UTF-16", &[0xff, 0xfe, 0x41, 0, 0, 0xdc, 0x41, 0]),
    ] {
        let source = format!(
            "
meta:
  id: t
seq:
  - id: x
    type: str
    size: {}
    encoding: {name}
  - id: first
    size: 0
    if: 'x.substring(0, 1) == \"A\"'
  - id: second
    size: 0
    if: 'x.substring(1, 2) == \"A\"'
",
            input.len()
        );
        let found = read(&source, input);
        assert!(!found.contains("\"first\""), "{name}: {found}");
        assert!(found.contains("\"second\""), "{name}: {found}");
    }
}

#[test]
fn a_string_is_ordered_against_ascii_as_its_characters_are() {
    let valid = "      min: '\"A\"'\n      max: '\"Aa\"'";
    for (name, letters, len) in [
        ("GB18030", &[0x30, 0x41, 0x61, 0x81, 0xfe][..], 4),
        ("UTF-8", &[0x41, 0x60, 0x61, 0x62, 0xc3, 0xa9], 4),
        ("UTF-16LE", &[0x00, 0x41, 0x61, 0xd8, 0xdc], 4),
        ("UTF-16BE", &[0x00, 0x41, 0x61, 0xd8, 0xdc], 4),
        ("UTF-16", &[0x00, 0x41, 0x61, 0xff, 0xfe], 4),
        ("UTF-16", &[0x00, 0x41, 0x61, 0xff, 0xfe], 6),
        ("UTF-32LE", &[0x00, 0x01, 0x41, 0x61], 4),
        ("UTF-32BE", &[0x00, 0x01, 0x41], 8),
        ("UTF-32", &[0x00, 0xff, 0xfe, 0x41], 8),
    ] {
        let encoding = Encoding::named(name).unwrap();
        let both = lowered(&held(len, name, valid));
        let least = lowered(&held(len, name, "      min: '\"Aa\"'"));
        let most = lowered(&held(len, name, "      max: '\"A\"'"));
        let mut seen = [0; 3];
        for word in words(letters, len as u32) {
            let holds = |lowered: &Lowered| plan::run(&lowered.plan, &word).unwrap().is_some();
            let Some(text) = encoding.decode(&word) else {
                continue;
            };
            let expected = [
                ("A"..="Aa").contains(&&text[..]),
                &text[..] >= "Aa",
                &text[..] <= "A",
            ];
            let found = [holds(&both), holds(&least), holds(&most)];
            assert_eq!(found, expected, "{name} {word:02x?} {text:?}");
            for (seen, holds) in seen.iter_mut().zip(expected) {
                *seen += usize::from(holds);
            }
        }
        assert!(seen.iter().sum::<usize>() > 0, "{name} {seen:?}");
    }
}
