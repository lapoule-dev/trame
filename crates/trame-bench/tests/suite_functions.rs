//! Functions of `process` in the benchmark: what the judge of the suite is
//! given, and what is said of a description that needs another.

use std::fs;
use std::path::{Path, PathBuf};

use trame_bench::read::{NotRun, Parsers};
use trame_bench::suite::{Engines, Outcome, Row, Verdict, read, read_from};

/// A suite with one description, `t`, in a directory of its own, removed at
/// the end.
struct Suite(PathBuf);

impl Suite {
    fn new(test: &str, description: &str, bytes: &[u8], said: &[(&str, &str)]) -> Suite {
        let name = format!("trame-suite-functions-{}-{test}", std::process::id());
        let suite = Suite(std::env::temp_dir().join(name));
        let _ = fs::remove_dir_all(&suite.0);
        let one = |(actual, expected): &(&str, &str)| {
            format!("  - actual: '{actual}'\n    expected: '{expected}'\n")
        };
        let asserts: String = said.iter().map(one).collect();
        for (path, content) in [
            (
                "formats/t.ksy",
                format!("meta:\n  id: t\n{description}").as_bytes(),
            ),
            ("src/t.bin", bytes),
            (
                "spec/ks/t.kst",
                format!("id: t\ndata: t.bin\nasserts:\n{asserts}").as_bytes(),
            ),
        ] {
            let path = suite.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        suite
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

#[test]
fn a_function_that_is_not_given_is_what_stands_in_the_way() {
    let description = "
seq:
  - {id: a, size: 1, process: gone(1)}
  - {id: b, size: 1, process: also.gone}
  - {id: c, size: 1, process: gone}
";
    let names = vec![
        "process/function that is not given: also.gone".to_string(),
        "process/function that is not given: gone".to_string(),
    ];
    let suite = Suite::new("gone", description, b"abc", &[("a", "[0]")]);
    assert_eq!(suite.row().outcome, Outcome::Refused(names.clone()));
    // Reading the corpus gives none.
    let parsers = Parsers::new(&suite.0.join("formats"), "t.ksy");
    for parser in [parsers.reference, parsers.compiled] {
        assert_eq!(parser.err(), Some(NotRun::Refused(names.clone())));
    }
}

#[test]
fn the_judge_and_what_it_asks_of_the_engines_have_the_functions_of_the_suite() {
    let description = "
seq:
  - {id: key, type: u1}
  - {id: up, size: 2, process: 'my_custom_fx(key, true, [1])'}
  - {id: down, size: 2, process: 'my_custom_fx(key, false, [1])'}
  - {id: deep, size: 1, process: nested.deeply.custom_fx(9)}
  - {id: none, size: 0, process: custom_fx_no_args, type: pair}
types:
  pair:
    seq:
      - {id: first, type: u1}
      - {id: second, type: u1}
instances:
  sum: {value: none.first + key}
";
    let said = [
        ("up", "[0x01, 0x12]"),
        ("down", "[0xfd, 0x0e]"),
        ("deep", "[0x5f, 0x20, 0x5f]"),
        ("none.first", "0x5f"),
        ("none.second", "0x5f"),
        // A computed value: the engines are asked for it from around the
        // description, which calls the functions there too.
        ("sum", "0x61"),
    ];
    let bytes = [2, 0xff, 0x10, 0xff, 0x10, 0x20];
    let row = Suite::new("given", description, &bytes, &said).row();
    assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
    assert_eq!(row.asserts[5].engines, Engines::Hold, "{row:?}");
    // They are asked: a value that is another one is told by both.
    let row = Suite::new("denied", description, &bytes, &[("sum", "1")]).row();
    assert_eq!(row.outcome, Outcome::Fails, "{row:?}");
    assert_eq!(row.asserts[0].engines, Engines::Deny, "{row:?}");
    // What is handed is what the functions of Kaitai take, and no other.
    for call in [
        "my_custom_fx(key)",
        "my_custom_fx(key, 1, [1])",
        "my_custom_fx(key, true, 1)",
        "nested.deeply.custom_fx",
        "custom_fx_no_args(1)",
    ] {
        let description =
            format!("seq:\n  - {{id: key, type: u1}}\n  - {{id: a, size: 1, process: '{call}'}}\n");
        let row = Suite::new("other", &description, &[1, 2], &[("key", "1")]).row();
        let told = matches!(&row.outcome, Outcome::NoMatch(why) if why.contains("handed ["));
        assert!(told, "{call}: {row:?}");
    }
}

#[test]
fn the_specifications_of_the_suite_that_call_functions_are_judged() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    if !suite.join("spec/ks").is_dir() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return;
    }
    let rows = read_from(&suite, &[]).unwrap();
    let row = |name: &str| rows.iter().find(|row| row.name == name).expect(name);
    for (name, asserts) in [
        ("process_custom", 3),
        ("process_custom_no_args", 1),
        ("process_term_struct", 3),
    ] {
        let row = row(name);
        assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
        assert_eq!(row.asserts.len(), asserts, "{name}");
    }
    // The two instances that read across streams stay unread, as in the
    // same description with `xor`.
    let custom = row("process_repeat_usertype_dynarg_custom");
    let xor = row("process_repeat_usertype_dynarg_xor");
    for row in [custom, xor] {
        assert_eq!(row.outcome, Outcome::NotJudged, "{row:?}");
        let holds = |one: &&_| matches!(one, Verdict::Holds);
        let held = row.asserts.iter().map(|one| &one.verdict).filter(holds);
        assert_eq!(held.count(), 3, "{row:?}");
        assert_eq!(row.unread.len(), 2, "{row:?}");
    }
}
