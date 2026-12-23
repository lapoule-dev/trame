//! Text in the code pages 437, 1251 and 1252 and in Shift_JIS, read by
//! every engine: the library and the `trame` command give it as text, the
//! same whichever ran, and as its bytes when it is not text. A string in
//! one of them is compared with a constant by every engine alike.
//!
//! The descriptions and the bytes of Kaitai's test suite are read from its
//! submodule when it is there. The other descriptions and bytes are
//! written for this file.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    Engine::ALL
        .map(|engine| Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}")))
}

/// The data of these bytes, which every engine gives: nothing when they do
/// not match.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.parse(input).unwrap());
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first.map(|(_, data)| data)
}

/// Kaitai's own suite, when its submodule is there.
fn kaitai() -> Option<PathBuf> {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    if !suite.join("formats").is_dir() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return None;
    }
    Some(suite)
}

/// The data of a file of the suite read with one of its descriptions,
/// which every engine gives.
fn of_the_suite(suite: &Path, description: &str, file: &str) -> String {
    let description = suite.join("formats").join(description);
    let input = fs::read(suite.join("src").join(file)).unwrap();
    let parsers = Engine::ALL.map(|engine| {
        let dirs = [suite.join("formats")];
        Parser::load_from(&description, &dirs, engine).unwrap_or_else(|error| panic!("{error}"))
    });
    agreed(&parsers, &input).expect("the file is what its description says")
}

/// What `trame parse` prints for a file, with the code it ends with, under
/// each engine.
fn printed(description: &Path, file: &Path) -> (Option<i32>, String) {
    let run = |engine: &str| {
        let output = Command::new(TRAME)
            .args(["parse", "--engine", engine])
            .args([description, file])
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
        )
    };
    let reference = run("reference");
    assert_eq!(run("compiled"), reference, "compiled");
    assert_eq!(run("tiered"), reference, "tiered");
    reference
}

#[test]
fn every_engine_gives_the_strings_of_the_suite_as_text() {
    let Some(suite) = kaitai() else {
        return;
    };
    // What `str_encodings.kst` expects of the four strings.
    let strings = concat!(
        r#""len_of_2":15,"str2":"こんにちは","len_of_3":10,"str3":"こんにちは","#,
        r#""len_of_4":3,"str4":"░▒▓""#
    );
    let flat = format!(r#"{{"len_of_1":10,"str1":"Some ASCII",{strings}}}"#);
    let file = "str_encodings.bin";
    assert_eq!(of_the_suite(&suite, "str_encodings.ksy", file), flat);
    // This one compares them, as `expr_str_encodings.kst` expects.
    let compared = concat!(
        r#""str1_eq":true,"str2_eq":true,"str3_eq":true,"str3_eq_str2":true,"#,
        r#""str4_eq":true,"str4_gt_str_calc":true,"str4_gt_str_from_bytes":true"#
    );
    assert_eq!(
        of_the_suite(&suite, "expr_str_encodings.ksy", file),
        format!(r#"{{"len_of_1":10,"str1":"Some ASCII",{strings},{compared}}}"#)
    );
    // Three strings in a structure, the first two in the encoding of the
    // description.
    assert_eq!(
        of_the_suite(&suite, "str_encodings_default.ksy", file),
        format!(r#"{{"len_of_1":10,"str1":"Some ASCII","rest":{{{strings}}}}}"#)
    );
    // The command prints the same, in UTF-8.
    let description = suite.join("formats/str_encodings.ksy");
    let printed = printed(&description, &suite.join("src").join(file));
    assert_eq!(printed, (Some(0), format!("{flat}\n")));
}

#[test]
fn every_engine_gives_bytes_for_the_names_that_the_suite_makes_up() {
    let Some(suite) = kaitai() else {
        return;
    };
    // The names of four encodings, each with something after it: the
    // suite expects them to be unknown. The bytes are those of the strings
    // above, and each name is given as it was written.
    let raw = |name: &str, hex: &str| format!(r#"{{"v":{{"encoding":"{name}","bytes":"{hex}"}}}}"#);
    let expected = format!(
        r#"{{"len_of_1":10,"str1":{},"len_of_2":15,"str2":{},"len_of_3":10,"str3":{},"len_of_4":3,"str4":{}}}"#,
        raw(r"ASCII\\\\x", "536f6d65204153434949"),
        raw(r"UTF-8\\'x", "e38193e38293e381abe381a1e381af"),
        raw(r#"SJIS\\\"x"#, "82b182f182c982bf82cd"),
        raw(r"IBM437\\nx", "b0b1b2"),
    );
    let data = of_the_suite(
        &suite,
        "str_encodings_escaping_enc.ksy",
        "str_encodings.bin",
    );
    assert_eq!(data, expected);
    // UTF-16 in each order, after a mark of order read apart: as before.
    assert_eq!(
        of_the_suite(&suite, "str_encodings_utf16.ksy", "str_encodings_utf16.bin"),
        concat!(
            r#"{"len_be":12,"be_bom_removed":{"bom":65279,"str":"こんにちは"},"#,
            r#""len_le":12,"le_bom_removed":{"bom":65279,"str":"こんにちは"}}"#
        )
    );
}

/// A string in each code page, each after its length; the first two in the
/// encoding of the description, the third up to a zero.
const PAGES: &str = "
meta:
  id: t
  encoding: cp437
seq:
  - id: n
    type: u1
  - id: dos
    type: str
    size: n
  - id: name
    type: strz
  - id: m
    type: u1
  - id: cyrillic
    type: str
    size: m
    encoding: cp1251
  - id: western
    type: str
    size: 4
    encoding: windows-1252
    pad-right: 0x20
  - id: kana
    type: str
    size-eos: true
    encoding: Shift_JIS
";

#[test]
fn every_engine_gives_text_in_each_code_page() {
    let parsers = parsers(PAGES);
    let input = [
        &[3, 0xb0, 0xb1, 0xb2][..],
        // "Größe", ended by a zero.
        &[0x47, 0x72, 0x94, 0xe1, 0x65, 0],
        // "Привет".
        &[6, 0xcf, 0xf0, 0xe8, 0xe2, 0xe5, 0xf2],
        // "€5" and two spaces of padding.
        &[0x80, 0x35, 0x20, 0x20],
        // "ｱ亜a".
        &[0xb1, 0x88, 0x9f, 0x61],
    ]
    .concat();
    assert_eq!(
        agreed(&parsers, &input).as_deref(),
        Some(concat!(
            r#"{"n":3,"dos":"░▒▓","name":"Größe","m":6,"cyrillic":"Привет","#,
            r#""western":"€5","kana":"ｱ亜a"}"#
        ))
    );
}

#[test]
fn every_engine_gives_the_bytes_of_what_is_not_text_in_its_code_page() {
    let parsers = parsers(PAGES);
    // 0x98 is undefined in code page 1251 and 0x81 in code page 1252; the
    // last pair of the Japanese is cut. Every byte is a character of code
    // page 437.
    let input = [
        &[2, 0xe0, 0x01][..],
        &[0x9b, 0],
        &[2, 0xcf, 0x98],
        &[0x81, 0x20, 0x20, 0x20],
        &[0x82, 0xb1, 0x82],
    ]
    .concat();
    assert_eq!(
        agreed(&parsers, &input).as_deref(),
        Some(concat!(
            r#"{"n":2,"dos":"α\u0001","name":"¢","m":2,"#,
            r#""cyrillic":{"encoding":"cp1251","bytes":"cf98"},"#,
            r#""western":{"encoding":"windows-1252","bytes":"81"},"#,
            r#""kana":{"encoding":"Shift_JIS","bytes":"82b182"}}"#
        ))
    );
    // The file is what the description says all the same: what is not
    // text is found, and given as it is.
    let checked = parsers
        .each_ref()
        .map(|parser| parser.check(&input).unwrap());
    assert_eq!(checked, [Some(input.len()); 3]);
}

#[test]
fn every_engine_gives_bytes_for_utf_16_in_no_order() {
    // Nothing says in which order `UTF-16` is: the bytes are given with
    // the name, whether or not a mark of order starts them.
    let source = "
meta:
  id: t
seq:
  - id: marked
    type: str
    size: 4
    encoding: UTF-16
  - id: ordered
    type: str
    size: 2
    encoding: UTF-16LE
";
    let parsers = parsers(source);
    assert_eq!(
        agreed(&parsers, &[0xff, 0xfe, 0x61, 0, 0x62, 0]).as_deref(),
        Some(r#"{"marked":{"encoding":"UTF-16","bytes":"fffe6100"},"ordered":"b"}"#)
    );
}

/// A string in each code page held to a constant, one that chooses what
/// follows, and one that is ordered.
const HELD: &str = "
meta:
  id: t
seq:
  - id: dos
    type: str
    size: 3
    encoding: IBM437
    valid: '\"░▒▓\"'
  - id: cyrillic
    type: strz
    encoding: cp1251
    valid:
      any-of: ['\"да\"', '\"нет\"']
  - id: western
    type: str
    size: 4
    pad-right: 0x20
    encoding: windows-1252
    valid: '\"€5\"'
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
        encoding: Shift_JIS
        valid:
          min: '\"b\"'
          max: '\"y\"'
";

#[test]
fn every_engine_compares_a_string_in_a_code_page_with_its_constant() {
    let parsers = parsers(HELD);
    let start = [
        &[0xb0, 0xb1, 0xb2][..],
        &[0xe4, 0xe0, 0],
        &[0x80, 0x35, 0x20, 0x20],
    ]
    .concat();
    let with = |rest: &[u8]| [&start[..], rest].concat();
    let found = r#"{"dos":"░▒▓","cyrillic":"да","western":"€5","#;
    assert_eq!(
        agreed(&parsers, &with(&[0x82, 0xa0, 7, 9])),
        Some(format!(
            r#"{found}"kind":"あ","flag":7,"body":{{"byte":9}}}}"#
        ))
    );
    assert_eq!(
        agreed(&parsers, &with(&[0xb1, 0x61, 0x63, 0xb1])),
        Some(format!(r#"{found}"kind":"ｱa","body":{{"word":"cｱ"}}}}"#))
    );
    // Neither constant: nothing is chosen.
    assert_eq!(
        agreed(&parsers, &with(&[0x82, 0xa1])),
        Some(format!(r#"{found}"kind":"ぃ"}}"#))
    );
    // The other word of the two.
    let other = [&[0xb0, 0xb1, 0xb2][..], &[0xed, 0xe5, 0xf2, 0], &start[6..]].concat();
    assert_eq!(
        agreed(&parsers, &[&other[..], &[0x82, 0xa1]].concat()),
        Some(r#"{"dos":"░▒▓","cyrillic":"нет","western":"€5","kind":"ぃ"}"#.into())
    );
    // A word above the greatest, which starts with the first byte of two.
    assert_eq!(agreed(&parsers, &with(&[0xb1, 0x61, 0x82, 0xa0])), None);
    assert_eq!(agreed(&parsers, &with(&[0xb1, 0x61, 0x61, 0x7a])), None);
    // Each constant: one byte of it that is another, and no engine reads
    // the file.
    for at in [0, 1, 2, 3, 4, 6, 7, 8, 9] {
        let mut input = with(&[0x82, 0xa0, 7, 9]);
        input[at] ^= 0x10;
        assert_eq!(agreed(&parsers, &input), None, "byte {at}");
    }
}

#[test]
fn every_engine_holds_the_strings_of_the_suite_to_their_constants() {
    let Some(suite) = kaitai() else {
        return;
    };
    // `valid_eq_str_encodings.ksy`: the four strings, each held to what
    // `str_encodings.kst` expects of it, in its own encoding.
    let description = "valid_eq_str_encodings.ksy";
    let file = "str_encodings.bin";
    let expected = concat!(
        r#"{"len_of_1":10,"str1":"Some ASCII","len_of_2":15,"str2":"こんにちは","#,
        r#""len_of_3":10,"str3":"こんにちは","len_of_4":3,"str4":"░▒▓"}"#
    );
    assert_eq!(of_the_suite(&suite, description, file), expected);
    let description = suite.join("formats").join(description);
    let file = suite.join("src").join(file);
    assert_eq!(
        printed(&description, &file),
        (Some(0), format!("{expected}\n"))
    );
    // A byte of the string in SJIS, then one of the string in IBM437, is
    // another: no engine reads the file.
    let input = fs::read(&file).unwrap();
    let parsers = Engine::ALL.map(|engine| {
        let dirs = [suite.join("formats")];
        Parser::load_from(&description, &dirs, engine).unwrap_or_else(|error| panic!("{error}"))
    });
    assert_eq!(agreed(&parsers, &input).as_deref(), Some(expected));
    for at in (31..41).chain(43..46) {
        let mut other = input.clone();
        other[at] ^= 1;
        assert_eq!(agreed(&parsers, &other), None, "byte {at}");
    }
}
