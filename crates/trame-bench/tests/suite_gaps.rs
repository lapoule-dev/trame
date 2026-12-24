//! Rules of the `suite` command that its other tests do not hold: what the
//! report says of an error that did not come and of a value that no engine
//! works out, and how the evaluator reads a bit that is not set, a list, a
//! name of the specifications, the size of a type, a number seen as another
//! and a choice of types.

use std::fs;
use std::path::PathBuf;

use trame_bench::suite::{Engines, Judged, Outcome, Row, Verdict, read, render};

/// A suite with one description, `t`, in a directory of its own, removed at
/// the end.
struct Suite(PathBuf);

impl Suite {
    /// A description, bytes, and what is said of them after `data`.
    fn new(test: &str, description: &str, bytes: &[u8], said: &str) -> Suite {
        let name = format!("trame-suite-gaps-{}-{test}", std::process::id());
        let suite = Suite(std::env::temp_dir().join(name));
        let _ = fs::remove_dir_all(&suite.0);
        suite.write("formats/t.ksy", format!("meta:\n  id: t\n{description}"));
        suite.write("src/t.bin", bytes);
        suite.write("spec/ks/t.kst", format!("id: t\ndata: t.bin\n{said}"));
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

fn asserts(asserts: &[(&str, &str)]) -> String {
    let quoted = |text: &str| format!("'{}'", text.replace('\'', "''"));
    let one = |(actual, expected): &(&str, &str)| {
        let (actual, expected) = (quoted(actual), quoted(expected));
        format!("  - actual: {actual}\n    expected: {expected}\n")
    };
    format!("asserts:\n{}", asserts.iter().map(one).collect::<String>())
}

/// The row of a description with these asserts, each of them judged.
fn row(test: &str, description: &str, bytes: &[u8], said: &[(&str, &str)]) -> Row {
    let row = Suite::new(test, description, bytes, &asserts(said)).row();
    assert_eq!(row.asserts.len(), said.len(), "{row:?}");
    row
}

/// What judging these asserts gives.
fn judged(test: &str, description: &str, bytes: &[u8], said: &[(&str, &str)]) -> Vec<Judged> {
    row(test, description, bytes, said).asserts
}

/// Checks that every assert holds, and that the data alone says so.
fn all_hold(judged: &[Judged]) {
    for one in judged {
        assert_eq!(one.verdict, Verdict::Holds, "{one:?}");
        assert_eq!(one.engines, Engines::NotAsked, "{one:?}");
    }
}

fn found(one: &Judged) -> &str {
    match &one.verdict {
        Verdict::Fails(found) => found,
        other => panic!("{other:?} for {} == {}", one.actual, one.expected),
    }
}

fn form(one: &Judged) -> &str {
    match &one.verdict {
        Verdict::NotJudged(form) => form,
        other => panic!("{other:?} for {} == {}", one.actual, one.expected),
    }
}

/// What the engines could not say of an assert, each as the report writes
/// it.
fn refused(one: &Judged) -> Vec<String> {
    match &one.engines {
        Engines::Refuse(names) if !names.is_empty() => {
            names.iter().map(|name| format!("`{name}`")).collect()
        }
        other => panic!("{other:?} for {} == {}", one.actual, one.expected),
    }
}

/// The lines of a report under a title, to the next title.
fn part<'r>(report: &'r str, title: &str) -> Vec<&'r str> {
    let title = format!("## {title}");
    let from = report.lines().skip_while(|line| *line != title).skip(1);
    let lines: Vec<&str> = from.take_while(|line| !line.starts_with("## ")).collect();
    assert!(!lines.is_empty(), "no {title:?} in:\n{report}");
    lines
}

const BYTE: &str = "seq:\n  - {id: x, type: u1}\n";

/// A computed value that the evaluator works out and no engine does: the
/// length of a string joined from one piece more than a plan joins.
fn joined() -> String {
    let digits = "{x}".repeat(65);
    format!("{BYTE}instances:\n  many: {{value: 'f\"{digits}\".length'}}\n")
}

#[test]
fn what_keeps_the_engines_from_a_value_is_counted_once_for_each_assert() {
    let said = [("many", "65"), ("many", "65")];
    let row = row("counted", &joined(), &[1], &said);
    let names = refused(&row.asserts[0]);
    assert_eq!(refused(&row.asserts[1]), names, "{row:?}");
    let report = render(&[row], &[]);
    let counted = part(&report, "Computed values that no engine works out");
    // In one specification, for two asserts.
    for name in names {
        let line = format!("| {name} | 1 | 2 |");
        assert!(counted.contains(&line.as_str()), "{line:?} in:\n{report}");
    }
}

#[test]
fn a_failure_says_what_kept_the_engines_from_its_value() {
    let row = row("cannot-say", &joined(), &[1], &[("many", "2")]);
    assert_eq!(found(&row.asserts[0]), "65");
    let names = refused(&row.asserts[0]).join(", ");
    let report = render(&[row], &[]);
    let line = format!("| `t` | `many` | `65` | `2` | cannot say: {names} |");
    let failures = part(&report, "Failures");
    assert!(failures.contains(&line.as_str()), "{line:?} in:\n{report}");
}

#[test]
fn an_error_that_did_not_come_is_named_in_the_row_of_its_specification() {
    let said = "exception:\n  type: NotOne\n  message: it is two\n";
    let row = Suite::new("no-error", BYTE, &[2], said).row();
    assert_eq!(row.outcome, Outcome::NoError, "{row:?}");
    let report = render(&[row], &[]);
    let line = "| `t` | error expected, none given | - | 0 | `NotOne: it is two` |";
    let rows = part(&report, "Specifications");
    assert!(rows.contains(&line), "{line:?} in:\n{report}");
}

#[test]
fn a_bit_that_is_not_set_is_false_in_the_data() {
    let description = "
seq:
  - {id: 'off', type: b1}
  - {id: 'on', type: b1}
  - {id: rest, type: b6}
";
    let said = [("off", "false"), ("on", "true"), ("off", "true")];
    let judged = judged("bit", description, &[0b0100_0000], &said);
    all_hold(&judged[..2]);
    // The data holds it: what is found is told, and no engine is asked.
    assert_eq!(found(&judged[2]), "false");
    assert_eq!(judged[2].engines, Engines::NotAsked);
}

#[test]
fn a_list_is_the_one_expected_when_each_of_its_elements_is() {
    // What holds of one value holds of each in a list: a float that four
    // bytes hold is compared as four bytes, and a value that its enum does
    // not name is its number.
    let description = "
  endian: le
seq:
  - {id: singles, type: f4, repeat: expr, repeat-expr: 2}
  - {id: odds, type: u1, enum: kind, repeat: expr, repeat-expr: 2}
enums:
  kind: {1: one}
";
    let mut bytes = Vec::new();
    bytes.extend(0.3f32.to_le_bytes());
    bytes.extend(0.5f32.to_le_bytes());
    bytes.extend([8, 9]);
    let said = [("singles", "[0.3, 0.5]"), ("odds", "[8, 9]")];
    all_hold(&judged("lists", description, &bytes, &said));
    let singles = "[0.30000001192092896, 0.5]";
    let odds = "[8, which t::kind does not name, 9, which t::kind does not name]";
    let cases = [
        ("singles", "[0.3, 0.6]", singles),
        ("singles", "[0.3]", singles),
        ("odds", "[8, 7]", odds),
        ("odds", "[8, 9, 9]", odds),
    ];
    let said: Vec<(&str, &str)> = cases.iter().map(|case| (case.0, case.1)).collect();
    let judged = judged("other-lists", description, &bytes, &said);
    for (one, (.., told)) in judged.iter().zip(cases) {
        assert_eq!(found(one), told, "{one:?}");
    }
}

#[test]
fn null_is_a_name_as_another_in_the_expressions_of_a_description() {
    // Only a specification says `null` of what was not read. A description
    // may give the name to a field, and then names that field.
    let description = "
seq:
  - {id: 'null', type: u1}
instances:
  same: {value: 'null'}
";
    let judged = judged("null", description, &[5], &[("same", "5")]);
    assert_eq!(judged[0].verdict, Verdict::Holds, "{judged:?}");
}

#[test]
fn a_size_that_no_engine_gives_is_told_as_the_size_of_a_type() {
    // The evaluator has no size of a type, and a type that reads its
    // length has none for the engines: the assert is left, and what is
    // told is what it asks, by a bare name as by a member.
    let description = "
seq:
  - {id: items, type: item, repeat: eos}
types:
  item:
    seq:
      - {id: len, type: u1}
      - {id: body, size: len}
";
    let said = [
        ("_sizeof", "5"),
        ("items[0]._sizeof", "2"),
        ("_root._sizeof", "5"),
    ];
    for one in judged("size", description, &[1, 7, 2, 8, 9], &said) {
        assert_eq!(form(&one), "size of a type", "{one:?}");
        assert!(matches!(one.engines, Engines::Refuse(_)), "{one:?}");
    }
}

#[test]
fn a_float_is_not_seen_as_a_whole_number() {
    let cases = [
        ("1.5.as<u1>", "1", "an error: invalid 1.5 as u1"),
        ("2.0.as<s4>", "2", "an error: invalid 2.0 as s4"),
        ("0.5.as<u8>", "0.5", "an error: invalid 0.5 as u8"),
    ];
    let said: Vec<(&str, &str)> = cases.iter().map(|case| (case.0, case.1)).collect();
    let judged = judged("float-cast", BYTE, &[1], &said);
    for (one, (.., told)) in judged.iter().zip(cases) {
        assert_eq!(found(one), told, "{one:?}");
    }
}

#[test]
fn a_number_seen_as_one_of_several_bytes_keeps_its_value_within_their_bounds() {
    let said = [
        ("65535.as<u2>", "65535"),
        ("(-32768).as<s2>", "-32768"),
        ("32767.as<s2>", "32767"),
        ("0xffff_ffff.as<u4>", "0xffff_ffff"),
        ("(-0x8000_0000).as<s4>", "-0x8000_0000"),
        ("0x7fff_ffff.as<s4>", "0x7fff_ffff"),
        ("0xffff_ffff_ffff_ffff.as<u8>", "0xffff_ffff_ffff_ffff"),
        ("(-0x8000_0000_0000_0000).as<s8>", "-0x8000_0000_0000_0000"),
        ("0x7fff_ffff_ffff_ffff.as<s8>", "0x7fff_ffff_ffff_ffff"),
        // Eight bytes are the 64 low bits, read one way or the other.
        ("(-1).as<u8>", "0xffff_ffff_ffff_ffff"),
        ("(-0x8000_0000_0000_0000).as<u8>", "0x8000_0000_0000_0000"),
        ("0xffff_ffff_ffff_ffff.as<s8>", "-1"),
        ("0x8000_0000_0000_0000.as<s8>", "-0x8000_0000_0000_0000"),
        ("0x1_0000_0000_0000_0005.as<u8>", "5"),
        ("(-0x8000_0000_0000_0001).as<s8>", "0x7fff_ffff_ffff_ffff"),
    ];
    all_hold(&judged("wide-casts", BYTE, &[1], &said));
    let cases = [
        ("65536.as<u2>", "an error: invalid 65536 as u2"),
        ("32768.as<s2>", "an error: invalid 32768 as s2"),
        ("(-32769).as<s2>", "an error: invalid -32769 as s2"),
        ("0x1_0000_0000.as<u4>", "an error: invalid 4294967296 as u4"),
        ("0x8000_0000.as<s4>", "an error: invalid 2147483648 as s4"),
    ];
    let said: Vec<(&str, &str)> = cases.iter().map(|case| (case.0, "0")).collect();
    let judged = judged("wide-uncast", BYTE, &[1], &said);
    for (one, (_, told)) in judged.iter().zip(cases) {
        assert_eq!(found(one), told, "{one:?}");
    }
}

#[test]
fn a_choice_that_is_not_followed_says_its_value_then_the_key_of_a_case() {
    // The choice is on a field that was not read, and the key of its case
    // is a number: the two are compared as `==` compares them, the value
    // first. No engine says that something was not read, so what the
    // evaluator could not do is what is told.
    let description = "
seq:
  - {id: n, type: u1}
  - {id: kind, type: u1, if: n == 0}
  - id: body
    type:
      switch-on: kind
      cases:
        1: u1
        _: s1
";
    let judged = judged("choice", description, &[5, 7], &[("body", "null")]);
    let told = "evaluator: `==` does not apply to object and int";
    assert_eq!(form(&judged[0]), told, "{judged:?}");
    assert_eq!(judged[0].engines, Engines::NotAsked, "{judged:?}");
}
