//! What `valid` says of what is not an integer: a structure, bytes and
//! strings in an order, a float. The plans are run on bytes by the
//! reference engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, Unsupported, lower};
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

/// What a description finds in these bytes: the data, then each instance
/// left out; `no match` when they are not what it says.
fn read(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new());
    let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
        return "no match".into();
    };
    let mut out = json(&lowered, &parsed, input).unwrap();
    for left in lowered.left_out(&parsed) {
        out.push_str(&format!("; {left}"));
    }
    out
}

/// A description whose first type is `t`, with a number and a counted
/// string as types.
fn described(rest: &str) -> String {
    format!(
        "meta:\n  id: t\n{rest}
types:
  num:
    seq:
      - id: value
        type: u1
  text:
    seq:
      - id: len
        type: u1
      - id: body
        size: len
        type: str
        encoding: ASCII
"
    )
}

#[test]
fn what_holds_of_a_structure_is_said_by_an_expression() {
    let source = described(
        "
seq:
  - id: count
    type: num
    valid:
      expr: _.value >= 1 and _.value <= 3
  - id: magic
    type: text
    valid:
      expr: _.body == 'abc' or _.body == 'x'
",
    );
    assert_eq!(
        read(&source, b"\x02\x03abc"),
        r#"{"count":{"value":2},"magic":{"len":3,"body":"abc"}}"#
    );
    assert_eq!(
        read(&source, b"\x03\x01x"),
        r#"{"count":{"value":3},"magic":{"len":1,"body":"x"}}"#
    );
    // A number of the structure out of what the expression allows.
    assert_eq!(read(&source, b"\x00\x03abc"), "no match");
    assert_eq!(read(&source, b"\x04\x03abc"), "no match");
    // A string of the structure that is neither constant.
    assert_eq!(read(&source, b"\x02\x03abd"), "no match");
    assert_eq!(read(&source, b"\x02\x02ab"), "no match");
}

#[test]
fn an_expression_names_the_structure_it_is_said_of_by_its_field() {
    // The computed value is worked out from the field the expression is
    // on, which is read by then.
    let source = described(
        "
seq:
  - id: raw
    type: num
    valid:
      expr: kind != 0
  - id: again
    type: num
    valid:
      expr: again.value == raw.value
instances:
  kind:
    value: 'raw.value == 5 ? 1 : raw.value == 6 ? 2 : 0'
",
    );
    assert_eq!(
        read(&source, &[5, 5]),
        r#"{"raw":{"value":5},"again":{"value":5}}"#
    );
    assert_eq!(
        read(&source, &[6, 6]),
        r#"{"raw":{"value":6},"again":{"value":6}}"#
    );
    assert_eq!(read(&source, &[7, 7]), "no match");
    assert_eq!(read(&source, &[5, 6]), "no match");
    // A field after it is still not read.
    let early = source.replace("again.value == raw.value", "last.value == 1")
        + "  last:\n    seq:\n      - id: value\n        type: u1\n";
    let early = early.replace("instances:\n", "  - id: last\n    type: last\ninstances:\n");
    assert_eq!(
        refused(&early),
        ["t/again: expr/field that is not read yet"]
    );
}

#[test]
fn every_structure_of_a_repetition_is_held_to_the_expression() {
    // Each number is above the one before it.
    let source = described(
        "
seq:
  - id: items
    type: num
    repeat: eos
    valid:
      expr: _index == 0 or _.value > items[_index - 1].value
",
    );
    assert_eq!(
        read(&source, &[1, 2, 5]),
        r#"{"items":[{"value":1},{"value":2},{"value":5}]}"#
    );
    assert_eq!(read(&source, &[1, 2, 2]), "no match");
    assert_eq!(read(&source, &[3, 2]), "no match");
}

#[test]
fn a_structure_is_held_to_the_expression_only_where_it_is_read() {
    let source = described(
        "
seq:
  - id: kind
    type: u1
  - id: body
    type:
      switch-on: kind
      cases:
        1: num
        2: text
    if: kind != 0
    valid:
      expr: 'kind == 1 ? _.as<num>.value == 7 : _.as<text>.len == 2'
  - id: last
    type: u1
",
    );
    assert_eq!(
        read(&source, &[1, 7, 9]),
        r#"{"kind":1,"body":{"value":7},"last":9}"#
    );
    assert_eq!(
        read(&source, b"\x02\x02ab\x09"),
        r#"{"kind":2,"body":{"len":2,"body":"ab"},"last":9}"#
    );
    assert_eq!(read(&source, &[1, 8, 9]), "no match");
    assert_eq!(read(&source, b"\x02\x01a\x09"), "no match");
    // Nothing is read, and nothing is asked.
    assert_eq!(read(&source, &[0, 8]), r#"{"kind":0,"last":8}"#);
}

#[test]
fn an_instance_whose_structure_does_not_hold_is_left_out() {
    let source = described(
        "
seq:
  - id: n
    type: u1
instances:
  first:
    pos: 0
    type: num
    valid:
      expr: _.value == 1
",
    );
    assert_eq!(read(&source, &[1]), r#"{"n":1,"first":{"value":1}}"#);
    assert_eq!(
        read(&source, &[2]),
        r#"{"n":2}; first (t/first): the bytes at its position do not match"#
    );
}

#[test]
fn a_structure_is_not_compared_as_a_whole() {
    for valid in [
        "    valid: 1",
        "    valid:\n      eq: 1",
        "    valid:\n      min: 1",
        "    valid:\n      max: 1",
        "    valid:\n      any-of: [1, 2]",
        "    valid:\n      in-enum: true",
        // With an expression that could be said.
        "    valid:\n      min: 1\n      expr: _.value == 1",
    ] {
        let source = described(&format!("seq:\n  - id: one\n    type: num\n{valid}\n"));
        assert_eq!(refused(&source), ["t/one: valid/on a structure"], "{valid}");
    }
}
