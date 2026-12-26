//! Functions of `process` in the benchmark: what the judge of the suite is
//! given, and what is said of a description that needs another.

use trame_bench::suite::{Engines, Outcome};
use trame_cli::corpus::read::{NotRun, Parsers};

use crate::{Suite, asserts, kaitai, row_of};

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
    let suite = Suite::new();
    suite.add("t", description, b"abc", &asserts(&[("a", "[0]")]));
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
    let row = row_of(description, &bytes, &said);
    assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
    assert_eq!(row.asserts[5].engines, Engines::Hold, "{row:?}");
    // They are asked: a value that is another one is told by both.
    let row = row_of(description, &bytes, &[("sum", "1")]);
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
        let suite = Suite::new();
        let row = suite.add("t", &description, &[1, 2], "").row();
        let told = matches!(&row.outcome, Outcome::NoMatch(why) if why.contains("handed ["));
        assert!(told, "{call}: {row:?}");
    }
}

#[test]
fn the_specifications_of_the_suite_that_call_functions_are_judged() {
    let Some(rows) = kaitai() else {
        return;
    };
    let row = |name: &str| rows.iter().find(|row| row.name == name).expect(name);
    for (name, asserts) in [
        ("process_custom", 3),
        ("process_custom_no_args", 1),
        ("process_term_struct", 3),
        // Instances that are read in the streams of decoded structures,
        // from outside them: with functions, and in the same description
        // with `xor` and with `rol` and `ror`.
        ("process_repeat_usertype_dynarg_custom", 5),
        ("process_repeat_usertype_dynarg_xor", 5),
        ("process_repeat_usertype_dynarg_rotate", 11),
    ] {
        let row = row(name);
        assert_eq!(row.outcome, Outcome::Passes(None), "{row:?}");
        assert_eq!(row.asserts.len(), asserts, "{name}");
        assert_eq!(row.unread, [""; 0], "{name}");
    }
}
