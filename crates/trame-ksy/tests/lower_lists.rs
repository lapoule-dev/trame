//! An element of a list written out, lowered and read.

use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library::alone(import(source).unwrap())
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| {
        let refused: Vec<String> = refused.iter().map(|one| one.to_string()).collect();
        panic!("{refused:?}")
    })
}

fn refused(source: &str) -> Vec<String> {
    let all = lower(&library(source)).expect_err("refused");
    all.iter().map(|one| one.to_string()).collect()
}

/// The data of an input that a description matches whole, with what was
/// left out of it; or that it does not match.
fn read(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) if parsed.end == input.len() => json(&lowered, &parsed, input).unwrap(),
        _ => "no match".into(),
    }
}

/// A number, another, and as many bytes as a list says for the first.
fn table(list: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: kind
    type: s1
  - id: n
    type: u1
  - id: body
    size: '{list}[kind]'
"
    )
}

#[test]
fn an_element_of_a_list_written_out_is_the_one_at_the_place_asked_for() {
    let source = table("[3, 1, 0, 2, n]");
    assert_eq!(
        read(&source, &[0, 9, 1, 2, 3]),
        r#"{"kind":0,"n":9,"body":"010203"}"#
    );
    assert_eq!(read(&source, &[1, 9, 1]), r#"{"kind":1,"n":9,"body":"01"}"#);
    assert_eq!(read(&source, &[2, 9]), r#"{"kind":2,"n":9,"body":""}"#);
    assert_eq!(
        read(&source, &[3, 9, 1, 2]),
        r#"{"kind":3,"n":9,"body":"0102"}"#
    );
    assert_eq!(read(&source, &[4, 1, 7]), r#"{"kind":4,"n":1,"body":"07"}"#);
    // Not the element of another place.
    assert_eq!(read(&source, &[1, 9, 1, 2, 3]), "no match");
    // Elements that are worked out from what is read.
    let source = table("[n, n + 1, n * 2]");
    assert_eq!(read(&source, &[0, 1, 7]), r#"{"kind":0,"n":1,"body":"07"}"#);
    assert_eq!(
        read(&source, &[1, 1, 7, 8]),
        r#"{"kind":1,"n":1,"body":"0708"}"#
    );
    assert_eq!(read(&source, &[2, 0]), r#"{"kind":2,"n":0,"body":""}"#);
    // A place that is worked out too.
    let source = table("[3, 1, 0, 2, n]").replace("[kind]", "[kind + n]");
    assert_eq!(
        read(&source, &[1, 2, 1, 2]),
        r#"{"kind":1,"n":2,"body":"0102"}"#
    );
}

#[test]
fn a_place_that_a_list_does_not_have_is_no_match() {
    let source = table("[3, 1, 0, 2, n]");
    assert_eq!(read(&source, &[4, 0]), r#"{"kind":4,"n":0,"body":""}"#);
    assert_eq!(read(&source, &[5, 0]), "no match");
    assert_eq!(read(&source, &[5, 3, 1, 2, 3]), "no match");
    assert_eq!(read(&source, &[0xff, 9]), "no match");
    assert_eq!(read(&source, &[0xff, 9, 1, 2]), "no match");
    assert_eq!(read(&source, &[0x80, 9]), "no match");
}

#[test]
fn every_element_of_a_list_is_worked_out_whichever_is_asked_for() {
    // A division by zero in an element is an error at any place.
    let source = table("[2, 8 / n]");
    assert_eq!(
        read(&source, &[0, 4, 1, 2]),
        r#"{"kind":0,"n":4,"body":"0102"}"#
    );
    assert_eq!(
        read(&source, &[1, 4, 1, 2]),
        r#"{"kind":1,"n":4,"body":"0102"}"#
    );
    assert_eq!(read(&source, &[1, 0, 1, 2]), "no match");
    assert_eq!(read(&source, &[0, 0, 1, 2]), "no match");
}

#[test]
fn a_long_list_is_written_out_no_deeper_than_a_plan_nests() {
    // A hundred elements: the element at each place is its own.
    let mut items: Vec<String> = (0..100).map(|place| (place % 7).to_string()).collect();
    items[0] = "n".into();
    let lowered = lowered(&table(&format!("[{}]", items.join(", "))));
    for place in 0..100_u8 {
        let body = vec![0xaa; usize::from(place % 7)];
        let input = [&[place, 0][..], &body].concat();
        let parsed = plan::run(&lowered.plan, &input).unwrap();
        assert_eq!(
            parsed.map(|parsed| parsed.end),
            Some(input.len()),
            "{place}"
        );
    }
    assert_eq!(
        plan::run(&lowered.plan, &[100, 0])
            .unwrap()
            .map(|parsed| parsed.end),
        None
    );
}

#[test]
fn an_element_of_a_list_is_a_value_like_another() {
    // In a condition, and handed to a structure that compares it.
    let source = "
meta:
  id: t
seq:
  - id: kind
    type: u1
  - id: sub
    type: sub([10, 20, 30, 1000][kind])
    if: wide == 1
instances:
  wide:
    value: '[0, 1, 1, 1000][kind]'
types:
  sub:
    params:
      - id: want
        type: u1
    seq:
      - id: got
        type: u1
        valid: want
";
    assert_eq!(read(source, &[0]), r#"{"kind":0}"#);
    assert_eq!(read(source, &[2, 30]), r#"{"kind":2,"sub":{"got":30}}"#);
    assert_eq!(read(source, &[2, 20]), "no match");
}

#[test]
fn what_a_list_cannot_give_is_refused_by_name() {
    let cases = [
        (r#"["a", "b"]"#, "expr/string"),
        ("[1.5, 2.5]", "expr/float"),
        ("[[1], [2]]", "expr/array"),
    ];
    for (list, expected) in cases {
        let refusals = refused(&table(list));
        assert_eq!(refusals, [format!("t/body: {expected}")], "{list}");
    }
    // What is asked of an element of a list is not read.
    let source = table("[1, n]").replace("[kind]", "[kind].to_s.length");
    assert!(!refused(&source).is_empty());
}

#[test]
fn a_list_of_bytes_gives_its_elements_as_a_list_of_numbers_does() {
    let source = table("[3, 1, 0, 2]");
    assert_eq!(
        read(&source, &[0, 9, 1, 2, 3]),
        r#"{"kind":0,"n":9,"body":"010203"}"#
    );
    assert_eq!(read(&source, &[2, 9]), r#"{"kind":2,"n":9,"body":""}"#);
    assert_eq!(
        read(&source, &[3, 9, 1, 2]),
        r#"{"kind":3,"n":9,"body":"0102"}"#
    );
    assert_eq!(read(&source, &[4, 9]), "no match");
    assert_eq!(read(&source, &[-1i8 as u8, 9]), "no match");
}
