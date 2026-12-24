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
    // In the sequence the first structure asks for it too, and has none.
    let input = [2, 7, b'a', b'b', b'c', b'd'];
    assert_eq!(read(&list("_parent.len"), &input), "no match");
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

/// A length, a piece read by the first type, and one read by a type in
/// between, which says what the parent of its piece is.
fn between(parent: &str) -> String {
    described(&format!(
        "
seq:
  - id: len
    type: u1
  - id: one
    type: piece
  - id: two
    type: between
types:
  between:
    seq:
      - id: piece
        type: piece
{parent}
  piece:
    seq:
      - id: data
        size: _parent.len
"
    ))
}

#[test]
fn the_parent_key_names_the_parent_of_what_a_field_reads() {
    // The piece of the type in between takes the length of the first
    // structure, as the piece that the first structure reads.
    assert_eq!(
        read(&between("        parent: _parent"), b"\x02abcd"),
        r#"{"len":2,"one":{"data":"6162"},"two":{"piece":{"data":"6364"}}}"#
    );
    assert_eq!(
        read(&between("        parent: _parent"), b"\x02abc"),
        "no match"
    );
    // So does `_root` there.
    assert_eq!(
        read(&between("        parent: _root"), b"\x02abcd"),
        r#"{"len":2,"one":{"data":"6162"},"two":{"piece":{"data":"6364"}}}"#
    );
    // Without the key the parent is the type in between, which has no
    // length.
    assert_eq!(
        refused(&between("")),
        ["t::between/piece: expr/name not found"]
    );
}

#[test]
fn a_parent_handed_down_reaches_every_node_of_a_tree() {
    // The tree of the guide of Kaitai: every node takes the size of its
    // chunk from the tree, which is the parent of the first node alone.
    let source = described(
        "
seq:
  - id: chunk_size
    type: u1
  - id: node
    type: node
types:
  node:
    seq:
      - id: chunk
        size: _parent.chunk_size
      - id: has_left
        type: u1
      - id: has_right
        type: u1
      - id: left
        type: node
        parent: _parent
        if: has_left != 0
      - id: right
        type: node
        parent: _parent
        if: has_right != 0
",
    );
    let input = b"\x02ab\x01\x01cd\x00\x00ef\x01\x00gh\x00\x00";
    assert_eq!(
        read(&source, input),
        concat!(
            r#"{"chunk_size":2,"node":{"chunk":"6162","has_left":1,"has_right":1,"#,
            r#""left":{"chunk":"6364","has_left":0,"has_right":0},"#,
            r#""right":{"chunk":"6566","has_left":1,"has_right":0,"#,
            r#""left":{"chunk":"6768","has_left":0,"has_right":0}}}}"#
        )
    );
    // A node cut short is no match, however deep.
    assert_eq!(read(&source, &input[..input.len() - 2]), "no match");
}

#[test]
fn a_field_names_the_parent_of_what_another_reads() {
    let source = |parent: &str| {
        described(&format!(
            "
seq:
  - id: head
    type: head
  - id: piece
    type: piece
    parent: {parent}
types:
  head:
    seq:
      - id: len
        type: u1
      - id: more
        type: more
  more:
    seq:
      - id: len
        type: u1
  piece:
    seq:
      - id: data
        size: _parent.len
"
        ))
    };
    assert_eq!(
        read(&source("head"), b"\x01\x02abc"),
        r#"{"head":{"len":1,"more":{"len":2}},"piece":{"data":"61"}}"#
    );
    // A field of a field.
    assert_eq!(
        read(&source("head.more"), b"\x01\x02abc"),
        r#"{"head":{"len":1,"more":{"len":2}},"piece":{"data":"6162"}}"#
    );
}

/// Sizes, a piece that takes one of them by its own first byte, and the
/// same read by a type in between.
fn sized(parent: &str, sizes: &str) -> String {
    described(&format!(
        "
seq:
  - id: sizes
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: one
    type: piece
  - id: two
    type: between
types:
  between:
    seq:
      - id: sizes
        type: u1
        repeat: expr
        repeat-expr: 1
      - id: piece
        type: piece
{parent}
  piece:
    seq:
      - id: which
        type: u1
      - id: data
        size: {sizes}[which]
"
    ))
}

#[test]
fn the_parent_key_says_of_which_type_a_parent_is() {
    // The array of a parent is named when the parent is of one type: the
    // first type here, for both pieces.
    let expected = concat!(
        r#"{"sizes":[1,2],"one":{"which":1,"data":"6162"},"#,
        r#""two":{"sizes":[0],"piece":{"which":0,"data":"63"}}}"#
    );
    let input = b"\x01\x02\x01ab\x00\x00c";
    for parent in ["_parent", "_root"] {
        let source = sized(&format!("        parent: {parent}"), "_parent.sizes");
        assert_eq!(read(&source, input), expected, "{parent}");
    }
    // An element past the end of the array of the parent is no match.
    let source = sized("        parent: _parent", "_parent.sizes");
    assert_eq!(read(&source, b"\x01\x02\x01ab\x00\x02c"), "no match");
    // Without the key the pieces have parents of two types.
    assert_eq!(
        refused(&sized("", "_parent.sizes")),
        ["t::piece/data: expr/element of an array"]
    );
    // With no parent in between, the parent is of the first type alone.
    let expected = concat!(
        r#"{"sizes":[1,2],"one":{"which":1,"data":"6162"},"#,
        r#""two":{"sizes":[0],"piece":{"which":7}}}"#
    );
    let source = sized("        parent: false", "_parent.sizes").replace(
        "        size: _parent.sizes[which]\n",
        "        size: _parent.sizes[which]\n        if: which < 2\n",
    );
    assert_eq!(read(&source, b"\x01\x02\x01ab\x00\x07"), expected);
}

/// A length, then two holders of a piece: one that is the parent of its
/// piece and one whose piece has no parent. A piece has more when its
/// code is 1, as long as the first structure says.
const PARENTLESS: &str = "
meta:
  id: t
seq:
  - id: len
    type: u1
  - id: held
    type: holder
  - id: bare
    type: bare
types:
  holder:
    seq:
      - id: piece
        type: piece
      - id: bare
        type: bare
  bare:
    seq:
      - id: piece
        type: piece
        parent: false
  piece:
    seq:
      - id: code
        type: u1
      - id: more
        size: _parent._parent.len
        if: code == 1
";

#[test]
fn a_structure_with_no_parent_is_read_as_long_as_it_asks_nothing_of_it() {
    assert_eq!(
        read(PARENTLESS, b"\x02\x01ab\x00\x00"),
        concat!(
            r#"{"len":2,"held":{"piece":{"code":1,"more":"6162"},"#,
            r#""bare":{"piece":{"code":0}}},"bare":{"piece":{"code":0}}}"#
        )
    );
    // A piece with no parent that asks its parent for a length is no
    // match: nothing is there to ask.
    assert_eq!(read(PARENTLESS, b"\x02\x00\x01ab\x00"), "no match");
    assert_eq!(read(PARENTLESS, b"\x02\x00\x00\x01ab"), "no match");
    // With a parent, `bare` would be asked for the length of its own
    // parent, which a holder has not.
    assert_eq!(
        refused(&PARENTLESS.replace("        parent: false\n", "")),
        ["t::holder/bare: expr/name not found"]
    );
}

#[test]
fn a_structure_with_no_parent_that_never_asks_is_a_structure_like_another() {
    let source = described(
        "
seq:
  - id: piece
    type: piece
    parent: false
  - id: byte
    size: 1
    parent: false
types:
  piece:
    seq:
      - id: code
        type: u1
",
    );
    // On a field that reads no structure the key says nothing.
    assert_eq!(
        read(&source, &[7, 8]),
        r#"{"piece":{"code":7},"byte":"08"}"#
    );
}

#[test]
fn what_a_structure_with_no_parent_hands_on_is_not_there_either() {
    // The piece has a parent, which has none: what the piece asks of the
    // parent of its parent is missing where it is used, and not before.
    let source = described(
        "
seq:
  - id: len
    type: u1
  - id: holder
    type: holder
    parent: false
types:
  holder:
    seq:
      - id: piece
        type: piece
  piece:
    seq:
      - id: code
        type: u1
      - id: more
        size: _parent._parent.len
        if: code == 1
",
    );
    assert_eq!(
        read(&source, &[2, 0]),
        r#"{"len":2,"holder":{"piece":{"code":0}}}"#
    );
    assert_eq!(read(&source, &[2, 1, b'a', b'b']), "no match");
    // With a parent the length is that of the first structure.
    assert_eq!(
        read(
            &source.replace("    parent: false\n", ""),
            &[2, 1, b'a', b'b']
        ),
        r#"{"len":2,"holder":{"piece":{"code":1,"more":"6162"}}}"#
    );
}

/// A head with two sizes and more of them, and a piece whose parent is
/// what `parent` names: it takes as many bytes as `size` says.
fn headed(parent: &str, size: &str) -> String {
    described(&format!(
        "
seq:
  - id: len
    type: u1
  - id: head
    type: head
  - id: heads
    type: head
    repeat: expr
    repeat-expr: 1
  - id: piece
    type: piece
    parent: {parent}
instances:
  alias:
    value: head
types:
  head:
    seq:
      - id: len
        type: u1
      - id: sizes
        type: u1
        repeat: expr
        repeat-expr: 2
      - id: more
        type: more
  more:
    seq:
      - id: sizes
        type: u1
        repeat: expr
        repeat-expr: 2
  piece:
    seq:
      - id: which
        type: u1
      - id: data
        size: {size}
"
    ))
}

/// The head `[1, 2]` with more `[3, 0]`, then one in an array, `[2, 1]`
/// with more `[0, 0]`, and a piece.
fn headed_file(piece: &[u8]) -> Vec<u8> {
    [&[9, 7, 1, 2, 3, 0, 8, 2, 1, 0, 0][..], piece].concat()
}

/// What is read of that file before the piece.
const HEADED: &str = concat!(
    r#"{"len":9,"head":{"len":7,"sizes":[1,2],"more":{"sizes":[3,0]}},"#,
    r#""heads":[{"len":8,"sizes":[2,1],"more":{"sizes":[0,0]}}],"#
);

#[test]
fn a_parent_named_by_a_field_is_of_the_type_that_the_field_reads() {
    let piece = |data: &str| format!(r#"{HEADED}"piece":{{"which":0,"data":"{data}"}}}}"#);
    let input = headed_file(b"\x00abc");
    // An array of the parent is that of the structure the field holds.
    let source = headed("head", "_parent.sizes[which]");
    assert_eq!(read(&source, &input), piece("61"));
    // A field of a field.
    let source = headed("head.more", "_parent.sizes[which]");
    assert_eq!(read(&source, &input), piece("616263"));
    // From the root.
    let source = headed("_root.head.more", "_parent.sizes[which]");
    assert_eq!(read(&source, &input), piece("616263"));
    // An element with a constant for index is handed whole.
    let source = headed("head", "_parent.sizes[1]");
    assert_eq!(read(&source, &input), piece("6162"));
    assert_eq!(read(&source, &headed_file(b"\x00a")), "no match");
}

#[test]
fn a_number_of_a_parent_needs_no_type() {
    let piece = |data: &str| format!(r#"{HEADED}"piece":{{"which":0,"data":"{data}"}}}}"#);
    let input = headed_file(b"\x00abcdefghi");
    // A computed value that is a structure, an element of an array: the
    // number is that of what the key names.
    for (parent, data) in [
        ("alias", "61626364656667"),
        ("heads[0]", "6162636465666768"),
        ("heads.last", "6162636465666768"),
        ("_root", "616263646566676869"),
    ] {
        let source = headed(parent, "_parent.len");
        assert_eq!(read(&source, &input), piece(data), "{parent}");
    }
    // Of what type they are is not worked out: an array of such a parent
    // is refused.
    for parent in ["alias", "heads[0]"] {
        assert_eq!(
            refused(&headed(parent, "_parent.sizes[which]")),
            ["t::piece/data: expr/element of an array"],
            "{parent}"
        );
    }
}

#[test]
fn a_parent_that_is_not_a_structure_is_refused_where_it_is_asked() {
    for (parent, size, expected) in [
        ("len", "_parent.len", "t/piece: expr/method: len"),
        ("1 + 1", "_parent.len", "t/piece: expr/method: len"),
        ("heads", "_parent.len", "t/piece: expr/array: len"),
        ("_io", "_parent.len", "t/piece: expr/stream: len"),
        (
            "heads",
            "_parent.sizes[which]",
            "t/piece: expr/array: sizes",
        ),
        (
            "len",
            "_parent.sizes[which]",
            "t::piece/data: expr/element of an array",
        ),
    ] {
        assert_eq!(refused(&headed(parent, size)), [expected], "{parent}");
    }
    // A piece that asks nothing of it is read all the same.
    let piece = format!(r#"{HEADED}"piece":{{"which":5,"data":"61"}}}}"#);
    assert_eq!(read(&headed("len", "1"), &headed_file(b"\x05a")), piece);
}

#[test]
fn the_parent_of_a_parent_is_known_whatever_the_order_of_the_types() {
    // `between` is written before the type that reads it: its parent is
    // known only once every type is seen.
    let source = described(
        "
seq:
  - id: late
    type: late
types:
  between:
    seq:
      - id: piece
        type: piece
        parent: _parent
  piece:
    seq:
      - id: which
        type: u1
      - id: data
        size: _parent.sizes[which]
  late:
    seq:
      - id: sizes
        type: u1
        repeat: expr
        repeat-expr: 2
      - id: between
        type: between
",
    );
    assert_eq!(
        read(&source, b"\x01\x02\x01ab"),
        r#"{"late":{"sizes":[1,2],"between":{"piece":{"which":1,"data":"6162"}}}}"#
    );
}

#[test]
fn an_array_of_a_parent_is_named_only_when_every_parent_is_of_one_known_type() {
    // Two pieces: the parent of the first is the first structure, that of
    // the second is what the key names.
    let source = |parent: &str| {
        described(&format!(
            "
seq:
  - id: sizes
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: head
    type: head
  - id: one
    type: piece
  - id: two
    type: piece
    parent: {parent}
instances:
  alias:
    value: head
types:
  head:
    seq:
      - id: sizes
        type: u2le
        repeat: expr
        repeat-expr: 1
  piece:
    seq:
      - id: which
        type: u1
      - id: data
        size: _parent.sizes[which]
"
        ))
    };
    assert_eq!(
        read(&source("_root"), b"\x01\x02\x05\x00\x00a\x01bc"),
        concat!(
            r#"{"sizes":[1,2],"head":{"sizes":[5]},"#,
            r#""one":{"which":0,"data":"61"},"two":{"which":1,"data":"6263"}}"#
        )
    );
    // A head has sizes of two bytes each: a parent of another type, and
    // one whose type is not worked out, which may be of another type.
    for parent in ["head", "alias"] {
        assert_eq!(
            refused(&source(parent)),
            ["t::piece/data: expr/element of an array"],
            "{parent}"
        );
    }
}

/// A tag whose body goes on for as long as the tag says: the body asks
/// the first type for the tag that it is part of.
fn tagged(size: &str, more: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: tag
    type: tag
{more}types:
  tag:
    seq:
      - id: len
        type: u1
      - id: body
        type: body
      - id: after
        type: u1
  body:
    seq:
      - id: kind
        type: u1
      - id: rest
        size: {size}
"
    )
}

#[test]
fn a_structure_is_named_through_the_field_that_holds_it_while_it_is_read() {
    // The length is that of the tag being read: nothing of the first type
    // is read whole yet.
    let source = tagged("_root.tag.len - _io.pos", "");
    assert_eq!(
        read(&source, &[5, 9, 1, 2, 3, 7]),
        r#"{"tag":{"len":5,"body":{"kind":9,"rest":"010203"},"after":7}}"#
    );
    assert_eq!(
        read(&source, &[2, 9, 7]),
        r#"{"tag":{"len":2,"body":{"kind":9,"rest":""},"after":7}}"#
    );
    assert_eq!(read(&source, &[9, 9, 1, 2, 3, 7]), "no match");
    // The same through the parent, from the type the field reads and from
    // a type under it.
    let source = tagged("_parent.body.kind", "");
    assert_eq!(
        read(&source, &[5, 2, 1, 2, 7]),
        r#"{"tag":{"len":5,"body":{"kind":2,"rest":"0102"},"after":7}}"#
    );
    let source = tagged("_parent._parent.tag.len", "");
    assert_eq!(
        read(&source, &[2, 9, 1, 2, 7]),
        r#"{"tag":{"len":2,"body":{"kind":9,"rest":"0102"},"after":7}}"#
    );
}

#[test]
fn a_structure_named_through_its_holder_has_only_what_is_read_so_far() {
    // What comes after in the structure is not read yet, there as
    // anywhere.
    let refusals = refused(&tagged("_root.tag.after", ""));
    assert_eq!(refusals, ["t::tag/body: expr/field that is not read yet"]);
    // The structure itself is not a number.
    let refusals = refused(&tagged("_root.tag", ""));
    assert_eq!(refusals, ["t/tag: expr/a structure as a value"]);
}

#[test]
fn a_type_that_two_fields_read_is_not_named_through_one_of_them() {
    // In the second tag the name is the first, which is read whole: in
    // the first it is not read yet, and one rule reads both.
    let other = "  - id: other\n    type: tag\n";
    let refusals = refused(&tagged("_root.tag.len - 1", other));
    assert_eq!(refusals, ["t/tag: expr/field that is not read yet"]);
    // Nor a type read several times by one field, whose name is a list.
    let source = tagged("_root.tag.len - 1", "").replace(
        "    type: tag\n",
        "    type: tag\n    repeat: expr\n    repeat-expr: 2\n",
    );
    assert_eq!(refused(&source), ["t/tag: expr/array: len"]);
    // A field that reads a choice of types names one only where all of them
    // are that one.
    let chosen = |cases: &str| {
        tagged("_root.tag.len - 1", "").replace(
            "    type: tag\n",
            &format!("    type:\n      switch-on: 1\n      cases:\n{cases}"),
        )
    };
    let refusals = refused(&chosen("        1: tag\n        2: body\n"));
    assert!(
        refusals.contains(&"t/tag: expr/field of a choice of types".into()),
        "{refusals:?}"
    );
    let source = chosen("        1: tag\n        2: tag\n");
    assert_eq!(
        read(&source, &[2, 9, 1, 7]),
        r#"{"tag":{"len":2,"body":{"kind":9,"rest":"01"},"after":7}}"#
    );
    // A parent that a key names is not the structure that reads.
    let keyed = tagged("_parent.body.kind", "").replace(
        "        type: body\n",
        "        type: body\n        parent: _root\n",
    );
    assert_eq!(refused(&keyed), ["t/tag: expr/name not found"]);
}
