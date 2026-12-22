//! What a name names in an expression, and when a number that depends on
//! where the stream is gets kept: cases that the other tests of the
//! lowering leave out, found by breaking the code.

use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

fn lowered(source: &str) -> Lowered {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![vec![]],
    };
    lower(&library).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

/// The data a description finds in these bytes, once nothing is left
/// unread.
fn data(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new());
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(&lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// A description whose first type is `t`, little-endian.
fn described(rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n{rest}")
}

#[test]
fn an_instance_is_named_in_a_type_that_has_parameters() {
    // A parameter of another name hides nothing.
    let source = described(
        "
seq:
  - id: a
    type: u1
  - id: b
    type: inner(a)
types:
  inner:
    params:
      - id: more
        type: u1
    seq:
      - id: x
        size: len + more
    instances:
      len:
        pos: 0
        type: u1
",
    );
    assert_eq!(
        data(&source, &[1, 7, 8, 9]),
        r#"{"a":1,"b":{"x":"0708","len":1}}"#
    );
    // A parameter of the same name is the one that is named.
    let hidden = source
        .replace("id: more", "id: len")
        .replace("len + more", "len");
    assert_eq!(
        data(&hidden, &[1, 7, 8, 9]),
        r#"{"a":1,"b":{"x":"07","len":1}}"#
    );
    let mut other = vec![2, 7, 8, 9];
    assert_eq!(data(&hidden, &other), r#"{"a":2,"b":{"x":"0708","len":2}}"#);
    // The instance is still read, where it says: it is not what `x` is as
    // long as.
    other[0] = 3;
    assert_eq!(
        data(&hidden.replace("pos: 0", "pos: 3"), &other),
        r#"{"a":3,"b":{"x":"070809","len":9}}"#
    );
}

#[test]
fn a_sum_with_the_place_in_the_stream_is_that_of_when_it_was_first_asked_for() {
    // `next` is asked for first where the type starts, by a field that is
    // never there, and kept: after the fields the place is another.
    let source = described(
        "
seq:
  - id: skipped
    size: 1
  - id: one
    type: part
types:
  part:
    seq:
      - id: save
        size: 0
        if: next < 0
      - id: a
        type: u1
      - id: b
        type: u1
    instances:
      next:
        value: _io.pos + 1
      again:
        pos: next
        type: u1
",
    );
    let input = [9, 1, 2, 3, 4, 5];
    assert_eq!(
        data(&source, &input),
        r#"{"skipped":"09","one":{"a":1,"b":2,"again":2}}"#
    );
    let turned = source.replace("_io.pos + 1", "1 + _io.pos");
    assert_eq!(data(&turned, &input), data(&source, &input));
    // Asked for by nothing before the fields are read, it is one past them.
    let later = source.replace(
        "      - id: save\n        size: 0\n        if: next < 0\n",
        "",
    );
    assert_eq!(
        data(&later, &input),
        r#"{"skipped":"09","one":{"a":1,"b":2,"again":4}}"#
    );
}
