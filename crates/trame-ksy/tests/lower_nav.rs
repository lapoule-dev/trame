//! What is above a structure: `_root` in a first type that reads itself.
//! The plans are run on bytes by the reference engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

fn library(sources: &[&str], imports: &[&[usize]]) -> Library {
    Library {
        roots: sources
            .iter()
            .map(|source| import(source).unwrap())
            .collect(),
        imports: imports.iter().map(|of| of.to_vec()).collect(),
    }
}

fn lowered_all(sources: &[&str], imports: &[&[usize]]) -> Lowered {
    lower(&library(sources, imports)).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

fn lowered(source: &str) -> Lowered {
    lowered_all(&[source], &[&[]])
}

fn refused(source: &str) -> Vec<String> {
    match lower(&library(&[source], &[&[]])) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// What a plan finds in these bytes: the data, then each instance left
/// out; `no match` when it does not match.
fn found(lowered: &Lowered, input: &[u8]) -> String {
    let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
        return "no match".into();
    };
    let mut out = json(lowered, &parsed, input).unwrap();
    for left in lowered.left_out(&parsed) {
        out.push_str(&format!("; {left}"));
    }
    out
}

/// The same for a description, once nothing is left unread.
fn read(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new());
    found(&lowered, input)
}

/// A description whose first type is `t`.
fn described(rest: &str) -> String {
    format!("meta:\n  id: t\n{rest}")
}

/// A list: each node holds the next one when its length is 2, then as
/// many bytes as `size` says.
fn list(size: &str) -> String {
    described(&format!(
        "
seq:
  - id: len
    type: u1
  - id: next
    type: t
    if: len == 2
  - id: body
    size: {size}
"
    ))
}

#[test]
fn root_is_the_outermost_structure_where_the_first_type_reads_itself() {
    let nodes = list("_root.len");
    // The node inside takes its length from the first one, not from its
    // own, which is 7.
    assert_eq!(
        read(&nodes, &[2, 7, b'a', b'b', b'c', b'd']),
        r#"{"len":2,"next":{"len":7,"body":"6162"},"body":"6364"}"#
    );
    // And so does a node inside a node.
    assert_eq!(
        read(&nodes, &[2, 2, 9, b'a', b'b', b'c', b'd', b'e', b'f']),
        concat!(
            r#"{"len":2,"next":{"len":2,"next":{"len":9,"body":"6162"},"#,
            r#""body":"6364"},"body":"6566"}"#
        )
    );
    // The plan has a rule for the first structure and one for the type
    // as it is read again.
    let rules = &lowered(&nodes).plan.rules;
    let names: Vec<&str> = rules.iter().map(|rule| rule.name.as_str()).collect();
    assert_eq!(names, ["t", "t@again"]);
    // Alone, a structure is its own root.
    assert_eq!(read(&nodes, &[1, b'a', b'b']), r#"{"len":1,"body":"61"}"#);
    // Each node reading its own length is another description.
    assert_eq!(
        read(&list("len"), &[2, 1, b'a', b'b', b'c']),
        r#"{"len":2,"next":{"len":1,"body":"61"},"body":"6263"}"#
    );
    assert_eq!(read(&nodes, &[2, 1, b'a', b'b', b'c']), "no match");
}

#[test]
fn a_computed_value_of_a_node_names_the_outermost_root() {
    // What the suite of Kaitai asks of `nav_root_recursive`, made to
    // count: the body of the first node is as long as its `next` says the
    // root is.
    let source = format!(
        "{}instances:\n  root_len:\n    value: _root.len\n",
        list("next.root_len")
    )
    .replace(
        "    size: next.root_len\n",
        "    size: next.root_len\n    if: len == 2\n",
    );
    assert_eq!(
        read(&source, &[2, 7, b'a', b'b']),
        r#"{"len":2,"next":{"len":7},"body":"6162"}"#
    );
    assert_eq!(read(&source, &[2, 7, b'a']), "no match");
}

#[test]
fn a_type_read_under_a_node_is_handed_the_outermost_root() {
    let source = described(
        "
seq:
  - id: len
    type: u1
  - id: next
    type: t
    if: len == 2
  - id: tail
    type: part
types:
  part:
    seq:
      - id: body
        size: _root.len
",
    );
    assert_eq!(
        read(&source, &[2, 1, b'a', b'b', b'c', b'd']),
        concat!(
            r#"{"len":2,"next":{"len":1,"tail":{"body":"6162"}},"#,
            r#""tail":{"body":"6364"}}"#
        )
    );
}

#[test]
fn an_array_of_the_root_is_named_from_a_node_inside() {
    let sized = |size: &str| {
        described(&format!(
            "
seq:
  - id: n
    type: u1
  - id: sizes
    type: u1
    repeat: expr
    repeat-expr: n
  - id: next
    type: t
    if: n == 2
  - id: body
    size: {size}
"
        ))
    };
    // The node inside has one size, 5, and takes the second of the root.
    let expected = concat!(
        r#"{"n":2,"sizes":[1,3],"next":{"n":1,"sizes":[5],"body":"616263"},"#,
        r#""body":"64"}"#
    );
    let input = [2, 1, 3, 1, 5, b'a', b'b', b'c', b'd'];
    assert_eq!(read(&sized("_root.sizes[n % 2]"), &input), expected);
    // Seen as its own type, the root is the same structure.
    assert_eq!(read(&sized("_root.as<t>.sizes[n % 2]"), &input), expected);
    // An element with a constant for index is handed as a value.
    let expected = concat!(
        r#"{"n":2,"sizes":[1,3],"next":{"n":1,"sizes":[5],"body":"61"},"#,
        r#""body":"62"}"#
    );
    assert_eq!(read(&sized("_root.sizes[0]"), &input[..7]), expected);
    assert_eq!(read(&sized("_root.as<t>.sizes[0]"), &input[..7]), expected);
}

#[test]
fn the_stream_of_the_root_is_not_that_of_a_node_read_in_its_own_bytes() {
    let source = described(
        "
seq:
  - id: len
    type: u1
  - id: next
    size: len
    type: t
    if: len != 0
instances:
  here:
    pos: 0
    type: u1
  there:
    pos: 0
    io: _root._io
    type: u1
",
    );
    // The node is read in two bytes of its own: its first byte is 0, and
    // the first of the root is 2.
    assert_eq!(
        read(&source, &[2, 0, 9]),
        r#"{"len":2,"next":{"len":0,"here":0,"there":2},"here":2,"there":2}"#
    );
}

#[test]
fn the_parent_of_a_node_is_the_node_that_holds_it() {
    // `up` is asked of the node inside alone: the first structure has no
    // parent.
    let source = |up: &str| {
        format!(
            "{}    if: len == 2\ninstances:\n  up:\n    value: {up}\n",
            list("next.up")
        )
    };
    let expected = r#"{"len":2,"next":{"len":7},"body":"6162"}"#;
    assert_eq!(read(&source("_parent.len"), &[2, 7, b'a', b'b']), expected);
    // Seen as the first type, which a node and the first structure both
    // are.
    let seen = source("_parent.as<t>.len");
    assert_eq!(read(&seen, &[2, 7, b'a', b'b']), expected);
    // In the sequence the first structure would ask for it too.
    assert_eq!(
        refused(&list("_parent.len")),
        ["t/body: expr/_parent of a root"]
    );
}

#[test]
fn what_a_node_holds_names_the_array_of_its_parent() {
    // `part` is read by the first structure and by the nodes inside: its
    // parent is of one type all the same.
    let source = described(
        "
seq:
  - id: n
    type: u1
  - id: sizes
    type: u1
    repeat: expr
    repeat-expr: n
  - id: next
    type: t
    if: n == 2
  - id: tail
    type: part
types:
  part:
    seq:
      - id: body
        size: _parent.sizes[_parent.n - 1]
",
    );
    assert_eq!(
        read(&source, &[2, 1, 3, 1, 2, b'a', b'b', b'x', b'y', b'z']),
        concat!(
            r#"{"n":2,"sizes":[1,3],"next":{"n":1,"sizes":[2],"#,
            r#""tail":{"body":"6162"}},"tail":{"body":"78797a"}}"#
        )
    );
}

#[test]
fn a_first_type_read_from_another_description_starts_a_root() {
    let main = "
meta:
  id: main
  imports:
    - t
seq:
  - id: n
    type: u1
  - id: a
    type: t
  - id: b
    type: t
";
    let nodes = list("_root.len");
    let lowered = lowered_all(&[main, &nodes], &[&[1], &[]]);
    // `a` holds a node, which takes the length of `a`; `b` takes its own.
    assert_eq!(
        found(&lowered, &[9, 2, 1, b'x', b'y', b'z', b'w', 1, b'v']),
        concat!(
            r#"{"n":9,"a":{"len":2,"next":{"len":1,"body":"7879"},"body":"7a77"},"#,
            r#""b":{"len":1,"body":"76"}}"#
        )
    );
}

#[test]
fn an_instance_of_a_first_type_that_reads_itself_is_read_both_ways_or_neither() {
    let source = |extra: &str| {
        format!(
            "{}instances:\n  first:\n    pos: 0\n    type: u1\n{extra}",
            list("_root.len")
        )
    };
    assert_eq!(
        read(&source(""), &[2, 7, b'a', b'b', b'c', b'd']),
        concat!(
            r#"{"len":2,"next":{"len":7,"body":"6162","first":2},"#,
            r#""body":"6364","first":2}"#
        )
    );
    // One that no plan reads is said once, and is in neither.
    let lowered = lowered(&source("  nowhere:\n    type: u1\n"));
    assert_eq!(lowered.unread, ["t/nowhere"]);
    assert_eq!(
        found(&lowered, &[2, 7, b'a', b'b', b'c', b'd']),
        concat!(
            r#"{"len":2,"next":{"len":7,"body":"6162","first":2},"#,
            r#""body":"6364","first":2}"#
        )
    );
}

#[test]
fn a_first_type_that_reads_itself_with_no_end_is_an_error_and_not_a_crash() {
    let source = described("seq:\n  - id: a\n    type: u1\n  - id: next\n    type: t\n");
    let lowered = lowered(&source);
    // The file ends before the list does.
    assert_eq!(found(&lowered, &[1, 2, 3]), "no match");
    // A long one goes as deep as an engine goes: that is its bound.
    assert_eq!(
        plan::run(&lowered.plan, &[0; 4096]),
        Err(plan::Error::TooDeep)
    );
}
