//! How the `suite` command judges text in the code pages 437, 1251 and 1252
//! and in Shift_JIS: text is compared as text, bytes that are not text in
//! their encoding are a value found, and only text in an encoding that
//! trame does not know is left unjudged.
//!
//! The specifications of Kaitai's own suite are read from its submodule
//! when it is there. The other descriptions and bytes are written for this
//! file.

use std::fs;
use std::path::{Path, PathBuf};

use trame_bench::suite::{Engines, Judged, Outcome, Row, Verdict, read, read_from};

/// A suite with one description, `t`, in a directory of its own, removed at
/// the end.
struct Suite(PathBuf);

impl Suite {
    fn new(test: &str, description: &str, bytes: &[u8], said: &[(&str, &str)]) -> Suite {
        let name = format!("trame-suite-encodings-{}-{test}", std::process::id());
        let suite = Suite(std::env::temp_dir().join(name));
        let _ = fs::remove_dir_all(&suite.0);
        let quoted = |text: &str| format!("'{}'", text.replace('\'', "''"));
        let one = |(actual, expected): &(&str, &str)| {
            let (actual, expected) = (quoted(actual), quoted(expected));
            format!("  - actual: {actual}\n    expected: {expected}\n")
        };
        let asserts: String = said.iter().map(one).collect();
        suite.write("formats/t.ksy", format!("meta:\n  id: t\n{description}"));
        suite.write("src/t.bin", bytes);
        suite.write(
            "spec/ks/t.kst",
            format!("id: t\ndata: t.bin\nasserts:\n{asserts}"),
        );
        suite
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn row(&self) -> Row {
        let [row] = <[Row; 1]>::try_from(read(&self.0).unwrap()).unwrap();
        row
    }
}

impl Drop for Suite {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// What judging these asserts gives.
fn judged(test: &str, description: &str, bytes: &[u8], said: &[(&str, &str)]) -> Row {
    let row = Suite::new(test, description, bytes, said).row();
    assert_eq!(row.asserts.len(), said.len(), "{row:?}");
    row
}

/// What was found where an assert does not hold.
fn found(one: &Judged) -> &str {
    match &one.verdict {
        Verdict::Fails(found) => found,
        other => panic!("{other:?} for {} == {}", one.actual, one.expected),
    }
}

/// Why an assert is not judged.
fn form(one: &Judged) -> &str {
    match &one.verdict {
        Verdict::NotJudged(form) => form,
        other => panic!("{other:?} for {} == {}", one.actual, one.expected),
    }
}

/// A string of three bytes in each encoding, by one of its names.
const PAGES: &str = "
seq:
  - {id: dos, type: str, size: 3, encoding: cp437}
  - {id: pc, type: str, size: 3, encoding: IBM437}
  - {id: cyrillic, type: str, size: 3, encoding: cp1251}
  - {id: russian, type: str, size: 3, encoding: Windows-1251}
  - {id: western, type: str, size: 3, encoding: windows-1252}
  - {id: latin, type: str, size: 3, encoding: CP1252}
  - {id: kana, type: str, size: 3, encoding: SJIS}
  - {id: kanji, type: str, size: 3, encoding: Shift_JIS}
";

#[test]
fn text_in_a_code_page_is_compared_as_text() {
    let bytes = [
        [0xb0, 0xb1, 0xb2],
        [0x81, 0x62, 0x65],
        [0xcf, 0xf0, 0xe8],
        [0xb9, 0x20, 0x35],
        [0x80, 0x35, 0x30],
        [0x93, 0x61, 0x94],
        [0x82, 0xb1, 0x61],
        [0x61, 0x88, 0x9f],
    ]
    .concat();
    let said = [
        ("dos", "\"░▒▓\""),
        ("pc", "\"übe\""),
        ("cyrillic", "\"При\""),
        ("russian", "\"№ 5\""),
        ("western", "\"€50\""),
        ("latin", "\"“a”\""),
        ("kana", "\"こa\""),
        ("kanji", "\"a亜\""),
    ];
    let row = judged("text", PAGES, &bytes, &said);
    assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
    for one in &row.asserts {
        assert_eq!(one.verdict, Verdict::Holds, "{one:?}");
        // The value is in the data: no engine is asked for it.
        assert_eq!(one.engines, Engines::NotAsked, "{one:?}");
    }
    // Other text is expected: what was found is said as text.
    let said = [
        ("dos", "\"▓▒░\""),
        ("kana", "\"こb\""),
        ("western", "\"50\""),
    ];
    let row = judged("other", PAGES, &bytes, &said);
    assert_eq!(row.outcome, Outcome::Fails, "{row:?}");
    let told: Vec<&str> = row.asserts.iter().map(found).collect();
    assert_eq!(told, ["\"░▒▓\"", "\"こa\"", "\"€50\""]);
}

#[test]
fn bytes_that_are_not_text_in_a_code_page_are_a_value_found() {
    // 0x98 is undefined in code page 1251, 0x81 and 0x9d in code page
    // 1252; the pair of the first Japanese string is cut, and 0x80 in the
    // second is undefined. Every byte is a character of code page 437.
    let bytes = [
        [0xff, 0x00, 0x7f],
        [0x9b, 0x9c, 0x9d],
        [0xcf, 0x98, 0xe8],
        [0x98, 0x20, 0x35],
        [0x81, 0x35, 0x30],
        [0x93, 0x61, 0x9d],
        [0x61, 0x61, 0x82],
        [0x80, 0x88, 0x9f],
    ]
    .concat();
    let said = [
        ("pc", "\"¢£¥\""),
        ("cyrillic", "\"При\""),
        ("russian", "\"№ 5\""),
        ("western", "\"€50\""),
        ("latin", "\"“a”\""),
        ("kana", "\"aa\""),
        ("kanji", "\"亜\""),
    ];
    let row = judged("bytes", PAGES, &bytes, &said);
    assert_eq!(row.outcome, Outcome::Fails, "{row:?}");
    assert_eq!(row.asserts[0].verdict, Verdict::Holds, "{row:?}");
    // The bytes of the string, which are no string: the assert is judged,
    // and does not hold.
    let told: Vec<&str> = row.asserts[1..].iter().map(found).collect();
    let expected = [
        "bytes [0xcf, 0x98, 0xe8]",
        "bytes [0x98, 0x20, 0x35]",
        "bytes [0x81, 0x35, 0x30]",
        "bytes [0x93, 0x61, 0x9d]",
        "bytes [0x61, 0x61, 0x82]",
        "bytes [0x80, 0x88, 0x9f]",
    ];
    assert_eq!(told, expected);
    // The bytes themselves may be what is expected.
    let said = [
        ("cyrillic", "[0xcf, 0x98, 0xe8]"),
        ("kana", "[0x61, 0x61, 0x82]"),
    ];
    let row = judged("as-bytes", PAGES, &bytes, &said);
    assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
}

#[test]
fn text_in_an_encoding_that_is_not_known_is_still_not_judged() {
    // An encoding that trame has no table for, a name that Kaitai's suite
    // makes up, and no encoding at all.
    let description = r#"
seq:
  - {id: wide, type: str, size: 2, encoding: KOI8-U}
  - {id: odd, type: str, size: 1, encoding: 'SJIS\"x'}
  - {id: bare, type: str, size: 1}
  - {id: known, type: str, size: 1, encoding: SJIS}
"#;
    let said = [
        ("wide", "\"a\""),
        ("odd", "\"a\""),
        ("bare", "\"a\""),
        ("known", "\"a\""),
    ];
    let row = judged("unknown", description, &[0x61, 0, 0x61, 0x61, 0x61], &said);
    assert_eq!(row.outcome, Outcome::NotJudged, "{row:?}");
    let told: Vec<&str> = row.asserts[..2].iter().map(form).collect();
    let expected = [
        "text in KOI8-U, which trame gives as bytes",
        "text in SJIS\\\"x, which trame gives as bytes",
    ];
    assert_eq!(told, expected);
    assert_eq!(row.asserts[3].verdict, Verdict::Holds, "{row:?}");
}

/// Kaitai's own suite, when its submodule is there, read with its gallery
/// beside it for the one description that imports from there.
fn kaitai() -> Option<Vec<Row>> {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    if !suite.join("spec/ks").is_dir() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return None;
    }
    let gallery = suite.join("../formats");
    let dirs: Vec<PathBuf> = gallery
        .join("common")
        .is_dir()
        .then_some(gallery)
        .into_iter()
        .collect();
    Some(read_from(&suite, &dirs).unwrap())
}

#[test]
fn the_specifications_of_the_suite_on_text_in_sjis_and_ibm437_are_judged() {
    let Some(rows) = kaitai() else {
        return;
    };
    let row = |name: &str| rows.iter().find(|row| row.name == name).expect(name);
    // Four strings each, two of them in SJIS and in IBM437: all are what
    // the specification expects.
    for name in ["str_encodings", "str_encodings_default"] {
        let row = row(name);
        assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
        assert_eq!(row.asserts.len(), 4, "{row:?}");
        for one in &row.asserts {
            assert_eq!(one.verdict, Verdict::Holds, "{one:?}");
        }
    }
    // Seven comparisons of those strings, each a computed value. All are
    // judged and hold. The last one makes a string of bytes, which the
    // evaluator does not do: the engines do, the bytes being written in
    // the description.
    let row = row("expr_str_encodings");
    assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
    let verdict = |one: &Judged| match &one.verdict {
        Verdict::Holds => format!("{} holds", one.actual),
        Verdict::Fails(found) => format!("{} fails: {found}", one.actual),
        Verdict::NotJudged(form) => format!("{}: {form}", one.actual),
    };
    let verdicts: Vec<String> = row.asserts.iter().map(verdict).collect();
    let expected = [
        "str1_eq holds",
        "str2_eq holds",
        "str3_eq holds",
        "str3_eq_str2 holds",
        "str4_eq holds",
        "str4_gt_str_calc holds",
        "str4_gt_str_from_bytes holds",
    ];
    assert_eq!(verdicts, expected);
    // The engines work out the two comparisons with a constant in SJIS
    // and in IBM437 as well, and find what the evaluator finds.
    let engines = |actual: &str| {
        let one = row.asserts.iter().find(|one| one.actual == actual);
        &one.expect(actual).engines
    };
    assert_eq!(*engines("str3_eq"), Engines::Hold);
    assert_eq!(*engines("str4_eq"), Engines::Hold);
    assert_eq!(*engines("str4_gt_str_from_bytes"), Engines::Hold);
    // The description that holds each string to a constant is read: it
    // has no asserts, and passes.
    let held = rows.iter().find(|row| row.name == "valid_eq_str_encodings");
    let held = held.expect("valid_eq_str_encodings");
    assert_eq!(held.outcome, Outcome::Passes(None), "{held:?}");
    assert_eq!(held.error, None, "{held:?}");
    // No text is left as bytes anywhere in the suite for an encoding that
    // trame knows.
    for row in &rows {
        for one in &row.asserts {
            if let Verdict::NotJudged(form) = &one.verdict {
                let left = ["IBM437", "SJIS"].map(|name| format!("text in {name}, which"));
                assert!(!left.iter().any(|left| form.starts_with(left)), "{row:?}");
            }
        }
    }
}
