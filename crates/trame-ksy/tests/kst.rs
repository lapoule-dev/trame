//! Specifications in the form of Kaitai Struct's test suite, read as data.
//! Those of these tests are written for them.

use std::fs;
use std::path::Path;

use trame_ksy::kst::{Assert, Exception, Expected, Expects, Spec, load, parse};

fn read(source: &str) -> Result<Spec, String> {
    parse(Path::new("one.kst"), source).map_err(|error| error.to_string())
}

#[test]
fn a_specification_says_what_is_read_with_what_and_what_that_gives() {
    let spec = read(
        "
# A comment.
id: one
data: two.bin
imports:
  - three
asserts:
  - actual: a.b[2].c  # another
    expected: 0x10
  - actual: 'x.as<one::two>.y'
    expected: '\"text\"'
  - actual: list
    expected: |
      [
        1, 2
      ]
  - actual: bad
    exception: SomeError
",
    );
    let value = |actual: &str, expected: &str| Assert {
        actual: actual.into(),
        expected: Expected::Value(expected.into()),
    };
    let expected = Spec {
        id: "one".into(),
        data: "two.bin".into(),
        imports: vec!["three".into()],
        expects: Expects::Data(vec![
            value("a.b[2].c", "0x10"),
            value("x.as<one::two>.y", "\"text\""),
            value("list", "[\n  1, 2\n]"),
            Assert {
                actual: "bad".into(),
                expected: Expected::Error(Exception {
                    name: "SomeError".into(),
                    message: None,
                }),
            },
        ]),
    };
    assert_eq!(read_ok(spec), expected);
}

fn read_ok(spec: Result<Spec, String>) -> Spec {
    spec.unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn an_expected_error_has_a_name_and_may_have_a_message() {
    let error = |source: &str| match read_ok(read(source)).expects {
        Expects::Error(error) => (error.to_string(), error.name, error.message),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        error("id: a\ndata: b\nexception: Bad<u1>\n"),
        ("Bad<u1>".into(), "Bad<u1>".into(), None)
    );
    let source = "id: a\ndata: b\nexception:\n  type: End\n  message: 3 bytes, not 2\n";
    let expected = (
        "End: 3 bytes, not 2".to_string(),
        "End".to_string(),
        Some("3 bytes, not 2".to_string()),
    );
    assert_eq!(error(source), expected);
    // With neither, the bytes are read and nothing is said of the data.
    let spec = read_ok(read("id: a\ndata: b\n"));
    assert_eq!(spec.expects, Expects::Data(Vec::new()));
    assert!(spec.imports.is_empty());
}

#[test]
fn what_is_not_understood_is_an_error_with_its_line_and_its_key() {
    let of = |rest: &str| format!("id: a\ndata: b\n{rest}");
    let assert = |rest: &str| of(&format!("asserts:\n  - actual: x\n{rest}"));
    let cases = [
        ("- a\n".into(), "line 1: not a mapping"),
        ("id: [\n".into(), "line 2: "),
        ("data: b\n".into(), "line 1: `id`: missing"),
        ("id: a\n".into(), "line 1: `data`: missing"),
        (
            "id: ../a\ndata: b\n".into(),
            "line 1: `id`: not a file name: ../a",
        ),
        (
            "id: a\ndata: x/b\n".into(),
            "line 2: `data`: not a file name: x/b",
        ),
        (
            "id: a\ndata: ..\n".into(),
            "line 2: `data`: not a file name: ..",
        ),
        ("id: [a]\ndata: b\n".into(), "line 1: `id`: not text"),
        ("id: a\ndata:\n".into(), "line 2: `data`: empty"),
        (of("skip: true\n"), "line 3: `skip`: unknown key"),
        (of("data: c\n"), "line 3: `data`: written twice"),
        (of("imports: c\n"), "line 3: `imports`: not a list"),
        (of("asserts: c\n"), "line 3: `asserts`: not a list"),
        (of("asserts: [x]\n"), "line 3: `asserts`: not a mapping"),
        (assert(""), "line 4: `asserts/expected`: missing"),
        (
            assert("    about: 1\n"),
            "line 5: `asserts/about`: unknown key",
        ),
        (
            assert("    expected: [1]\n"),
            "line 5: `asserts/expected`: not text",
        ),
        (
            assert("    expected: 1\n    exception: E\n"),
            "line 6: `asserts/exception`: beside `expected`",
        ),
        (
            of("asserts:\n  - expected: 1\n"),
            "line 4: `asserts/actual`: missing",
        ),
        (
            of("exception:\n  message: m\n"),
            "line 4: `exception/type`: missing",
        ),
        (
            of("exception:\n  type: E\n  code: 1\n"),
            "line 5: `exception/code`: unknown key",
        ),
        (
            of("asserts: []\nexception: E\n"),
            "line 4: `exception`: beside `asserts`: which of them is meant is not known",
        ),
    ];
    for (source, expected) in cases {
        let error = read(&source).expect_err(&source);
        // What the YAML reader says is its own.
        let expected = format!("one.kst: {expected}");
        match expected.ends_with(": ") {
            true => assert!(error.starts_with(&expected), "{error}"),
            false => assert_eq!(error, expected, "{source}"),
        }
    }
}

#[test]
fn a_specification_is_read_from_its_file() {
    let dir = std::env::temp_dir().join(format!("trame-kst-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("one.kst");
    fs::write(&file, "id: a\ndata: b\n").unwrap();
    assert_eq!(load(&file).unwrap().id, "a");
    fs::write(&file, "id: a\n").unwrap();
    let error = load(&file).unwrap_err();
    assert_eq!((error.file, error.key.as_str()), (file, "data"));
    let missing = load(&dir.join("two.kst")).unwrap_err();
    assert_eq!((missing.line, missing.file), (0, dir.join("two.kst")));
    fs::remove_dir_all(&dir).unwrap();
}
