//! Specifications in the form of Kaitai Struct's test suite, read as data.
//! Those of these tests are written for them.

use std::path::Path;

use trame_ksy::kst::{Assert, Exception, Expected, Expects, Spec, load, parse};
use trame_testing::directory::Directory;
use trame_testing::tables::table;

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
imports: [three]
asserts:
  - actual: a.b[2].c  # another
    expected: 0x10
  - {actual: 'x.as<one::two>.y', expected: '\"text\"'}
  - actual: list
    expected: |
      [
        1, 2
      ]
  - {actual: bad, exception: SomeError}
",
    );
    let value = |text: &str| Expected::Value(text.into());
    let error = |name: &str, message: Option<&str>| Exception {
        name: name.into(),
        message: message.map(Into::into),
    };
    let asserts = [
        ("a.b[2].c", value("0x10")),
        ("x.as<one::two>.y", value("\"text\"")),
        ("list", value("[\n  1, 2\n]")),
        ("bad", Expected::Error(error("SomeError", None))),
    ];
    let expected = Spec {
        id: "one".into(),
        data: "two.bin".into(),
        imports: vec!["three".into()],
        expects: Expects::Data(
            asserts
                .map(|(actual, expected)| Assert {
                    actual: actual.into(),
                    expected,
                })
                .into(),
        ),
    };
    assert_eq!(spec, Ok(expected));
    // An expected error has a name and may have a message. With neither, the
    // bytes are read and nothing is said of the data.
    let expects = |rest: &str| read(&format!("id: a\ndata: b\n{rest}")).unwrap().expects;
    let named = error("Bad<u1>", None);
    assert_eq!(named.to_string(), "Bad<u1>");
    assert_eq!(expects("exception: Bad<u1>\n"), Expects::Error(named));
    let told = error("End", Some("3 bytes, not 2"));
    assert_eq!(told.to_string(), "End: 3 bytes, not 2");
    assert_eq!(
        expects("exception: {type: End, message: '3 bytes, not 2'}\n"),
        Expects::Error(told)
    );
    assert_eq!(expects(""), Expects::Data(Vec::new()));
}

#[test]
fn what_is_not_understood_is_an_error_with_its_line_and_its_key() {
    // Each `;` ends a line. What the YAML reader says is its own.
    table(
        "
        - a => line 1: not a mapping
        id: [ => line 2: YAML
        data: b => line 1: `id`: missing
        id: a => line 1: `data`: missing
        id: ../a; data: b => line 1: `id`: not a file name: ../a
        id: a; data: x/b => line 2: `data`: not a file name: x/b
        id: a; data: .. => line 2: `data`: not a file name: ..
        id: [a]; data: b => line 1: `id`: not text
        id: a; data: => line 2: `data`: empty
        id: a; data: b; skip: true => line 3: `skip`: unknown key
        id: a; data: b; data: c => line 3: `data`: written twice
        id: a; data: b; imports: c => line 3: `imports`: not a list
        id: a; data: b; asserts: c => line 3: `asserts`: not a list
        id: a; data: b; asserts: [x] => line 3: `asserts`: not a mapping
        id: a; data: b; asserts:;  - actual: x => line 4: `asserts/expected`: missing
        id: a; data: b; asserts:;  - actual: x;    about: 1 => line 5: `asserts/about`: unknown key
        id: a; data: b; asserts:;  - actual: x;    expected: [1] => line 5: `asserts/expected`: not text
        id: a; data: b; asserts:;  - actual: x;    expected: 1;    exception: E => line 6: `asserts/exception`: beside `expected`
        id: a; data: b; asserts: [{expected: 1}] => line 3: `asserts/actual`: missing
        id: a; data: b; exception: {message: m} => line 3: `exception/type`: missing
        id: a; data: b; exception: {type: E, code: 1} => line 3: `exception/code`: unknown key
        id: a; data: b; asserts: []; exception: E => line 4: `exception`: beside `asserts`: which of them is meant is not known
        ",
        |cells| {
            let error = read(&(cells[0].replace("; ", "\n").replace(';', "\n") + "\n")).unwrap_err();
            let error = error.strip_prefix("one.kst: ").unwrap();
            if cells[0] == "id: [" { format!("{}YAML", &error[..8]) } else { error.into() }
        },
    );
}

#[test]
fn a_specification_is_read_from_its_file() {
    let dir = Directory::of("== one.kst\nid: a\ndata: b\n== not.kst\nid: a\n");
    let [one, not, missing] = ["one.kst", "not.kst", "two.kst"].map(|name| dir.join(name));
    assert_eq!(load(&one).unwrap().id, "a");
    let error = load(&not).unwrap_err();
    assert_eq!((error.file, error.key.as_str()), (not, "data"));
    let error = load(&missing).unwrap_err();
    assert_eq!((error.file, error.line), (missing, 0));
}
