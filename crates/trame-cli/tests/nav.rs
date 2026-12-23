//! What is above a structure, and what `valid` says of what is not an
//! integer, read by every engine: the library and the `trame` command give
//! the same data on the same bytes, whichever ran.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    Engine::ALL
        .map(|engine| Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}")))
}

/// The data of these bytes, which every engine gives: nothing when they do
/// not match.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.parse(input).unwrap());
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first.map(|(_, data)| data)
}

/// What `trame parse` and `trame check` print for a file, with the code
/// each ends with: the same under every engine.
fn said(test: &str, source: &str, input: &[u8]) -> [(Option<i32>, String); 2] {
    let name = format!("trame-cli-nav-{}-{test}", std::process::id());
    let dir: PathBuf = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("t.ksy"), source).unwrap();
    fs::write(dir.join("file"), input).unwrap();
    let run = |command: &str, engine: &str| {
        let output = Command::new(TRAME)
            .args([command, "--engine", engine, "t.ksy", "file"])
            .current_dir(&dir)
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
        )
    };
    let by = |engine: &str| [run("parse", engine), run("check", engine)];
    let reference = by("reference");
    assert_eq!(by("compiled"), reference, "compiled");
    assert_eq!(by("tiered"), reference, "tiered");
    fs::remove_dir_all(dir).unwrap();
    reference
}

/// What the command says of a file that is what the description says.
fn matched(data: &str, bytes: usize) -> [(Option<i32>, String); 2] {
    [
        (Some(0), format!("{data}\n")),
        (Some(0), format!("file: ok, {bytes} of {bytes} bytes\n")),
    ]
}

/// What it says of one that is not.
fn unmatched() -> [(Option<i32>, String); 2] {
    [(Some(1), "null\n".into()), (Some(1), "file: no\n".into())]
}

/// A list: each node holds the next one when its length is 2, then as many
/// bytes as the first node says.
const LIST: &str = "
meta:
  id: t
seq:
  - id: len
    type: u1
  - id: next
    type: t
    if: len == 2
  - id: body
    size: _root.len
";

#[test]
fn every_engine_hands_the_outermost_root_to_a_first_type_read_again() {
    let parsers = parsers(LIST);
    let nodes = [2, 2, 9, b'a', b'b', b'c', b'd', b'e', b'f'];
    let data = concat!(
        r#"{"len":2,"next":{"len":2,"next":{"len":9,"body":"6162"},"#,
        r#""body":"6364"},"body":"6566"}"#
    );
    assert_eq!(agreed(&parsers, &nodes).as_deref(), Some(data));
    // The node inside would be longer than the file by its own length.
    assert_eq!(agreed(&parsers, &[2, 1, b'a', b'b', b'c']), None);
    assert_eq!(said("root", LIST, &nodes), matched(data, 9));
    assert_eq!(
        said("root-no", LIST, &[2, 1, b'a', b'b', b'c']),
        unmatched()
    );
}

/// A tree whose nodes all take the size of their chunk from the tree: a
/// node hands its own parent down to its children. The last byte is read
/// by a piece with no parent, which asks its parent for a size when the
/// byte is 1.
const TREE: &str = "
meta:
  id: t
seq:
  - id: chunk_size
    type: u1
  - id: node
    type: node
  - id: last
    type: piece
    parent: false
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
  piece:
    seq:
      - id: code
        type: u1
      - id: more
        size: _parent.as<t>.chunk_size
        if: code == 1
";

#[test]
fn every_engine_hands_the_parent_that_the_parent_key_names() {
    let parsers = parsers(TREE);
    let tree = b"\x02ab\x01\x01cd\x00\x00ef\x01\x00gh\x00\x00\x00";
    let data = concat!(
        r#"{"chunk_size":2,"node":{"chunk":"6162","has_left":1,"has_right":1,"#,
        r#""left":{"chunk":"6364","has_left":0,"has_right":0},"#,
        r#""right":{"chunk":"6566","has_left":1,"has_right":0,"#,
        r#""left":{"chunk":"6768","has_left":0,"has_right":0}}},"#,
        r#""last":{"code":0}}"#
    );
    assert_eq!(agreed(&parsers, tree).as_deref(), Some(data));
    assert_eq!(said("parent", TREE, tree), matched(data, 18));
    // The piece asks a parent it has not for a size: no match, whatever
    // follows.
    let asked = b"\x02ab\x00\x00\x01xy";
    assert_eq!(agreed(&parsers, asked), None);
    assert_eq!(said("parent-no", TREE, asked), unmatched());
    // And it is read when it does not ask.
    let data = concat!(
        r#"{"chunk_size":2,"node":{"chunk":"6162","has_left":0,"has_right":0},"#,
        r#""last":{"code":3}}"#
    );
    assert_eq!(
        agreed(&parsers, b"\x02ab\x00\x00\x03").as_deref(),
        Some(data)
    );
}

/// A count that must be from 1 to 3, as a structure, then as many names,
/// each a structure whose string is above the one before.
const HELD: &str = "
meta:
  id: t
seq:
  - id: count
    type: num
    valid:
      expr: _.value >= 1 and _.value <= 3
  - id: names
    type: name
    repeat: expr
    repeat-expr: count.value
    valid:
      expr: _.len != 0 and (_index == 0 or _.len > names[_index - 1].len)
types:
  num:
    seq:
      - id: value
        type: u1
  name:
    seq:
      - id: len
        type: u1
      - id: body
        size: len
";

#[test]
fn every_engine_holds_a_structure_to_what_valid_says_of_it() {
    let parsers = parsers(HELD);
    let held = b"\x02\x01a\x02bc";
    let data = concat!(
        r#"{"count":{"value":2},"#,
        r#""names":[{"len":1,"body":"61"},{"len":2,"body":"6263"}]}"#
    );
    assert_eq!(agreed(&parsers, held).as_deref(), Some(data));
    assert_eq!(said("held", HELD, held), matched(data, 6));
    // A count of 4, a name that is empty, a name no longer than the one
    // before.
    for (test, input) in [
        ("held-count", &b"\x04\x01a\x02bc\x03def\x04ghij"[..]),
        ("held-empty", b"\x02\x00\x02bc"),
        ("held-order", b"\x02\x02ab\x02cd"),
    ] {
        assert_eq!(agreed(&parsers, input), None, "{test}");
        assert_eq!(said(test, HELD, input), unmatched(), "{test}");
    }
}

/// Bytes between a least and a greatest value, then a string that a zero
/// ends, at most `P1`.
const ORDERED: &str = "
meta:
  id: t
seq:
  - id: len
    type: u1
  - id: foo
    size: len
    valid:
      min: '[1, 80]'
      max: '[80, 255]'
  - id: name
    type: strz
    encoding: ASCII
    valid:
      max: '\"P1\"'
";

/// Every string of bytes over these, up to a length, the short ones first.
fn words(letters: &[u8], longest: usize) -> Vec<Vec<u8>> {
    let mut all = vec![Vec::new()];
    let mut from = 0;
    for _ in 0..longest {
        let until = all.len();
        for at in from..until {
            for letter in letters {
                all.push([&all[at][..], &[*letter]].concat());
            }
        }
        from = until;
    }
    all
}

#[test]
fn every_engine_orders_bytes_and_strings_the_same() {
    let parsers = parsers(ORDERED);
    let (least, most): (&[u8], &[u8]) = (&[1, 80], &[80, 255]);
    // Every value of up to three bytes over a few: the engines agree, and
    // on what the order of bytes is.
    for value in words(&[0, 1, 80, 255], 3) {
        let input = [&[value.len() as u8][..], &value, b"P\0"].concat();
        let within = &value[..] >= least && &value[..] <= most;
        assert_eq!(agreed(&parsers, &input).is_some(), within, "{value:?}");
    }
    // And every name of up to two characters.
    for name in words(b"0129OPQ", 2) {
        let input = [&[1, 80][..], &name, &[0]].concat();
        let within = name[..] <= b"P1"[..];
        assert_eq!(agreed(&parsers, &input).is_some(), within, "{name:?}");
    }
    let data = r#"{"len":2,"foo":"5001","name":"P0"}"#;
    let ordered = b"\x02P\x01P0\x00";
    assert_eq!(agreed(&parsers, ordered).as_deref(), Some(data));
    assert_eq!(said("ordered", ORDERED, ordered), matched(data, 6));
    let above = b"\x02P\x01P2\x00";
    assert_eq!(said("ordered-no", ORDERED, above), unmatched());
}

/// A float of four bytes in a range, then one of eight that is one of two
/// numbers.
const FLOATS: &str = "
meta:
  id: t
  endian: le
seq:
  - id: foo
    type: f4
    valid:
      min: -0.1
      max: 0.375
  - id: bar
    type: f8
    valid:
      any-of: [0, -2.5]
";

#[test]
fn every_engine_compares_floats_the_same() {
    let parsers = parsers(FLOATS);
    let singles = [
        0.0_f32,
        -0.0,
        0.375,
        0.37500003,
        -0.1,
        -0.10000001,
        f32::MIN_POSITIVE,
        -f32::MIN_POSITIVE,
        f32::MAX,
        f32::MIN,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
        -f32::NAN,
    ];
    let doubles = [
        0.0_f64,
        -0.0,
        -2.5,
        2.5,
        -2.5000000000000004,
        f64::NAN,
        f64::MIN,
    ];
    for foo in singles {
        for bar in doubles {
            let input = [&foo.to_le_bytes()[..], &bar.to_le_bytes()].concat();
            let within = f64::from(foo) >= -0.1 && f64::from(foo) <= 0.375;
            let among = bar == 0.0 || bar == -2.5;
            let found = agreed(&parsers, &input).is_some();
            assert_eq!(found, within && among, "{foo:e} {bar:e}");
        }
    }
    let data = r#"{"foo":0.375,"bar":-2.5}"#;
    let input = [&0.375_f32.to_le_bytes()[..], &(-2.5_f64).to_le_bytes()].concat();
    assert_eq!(agreed(&parsers, &input).as_deref(), Some(data));
    assert_eq!(said("floats", FLOATS, &input), matched(data, 12));
    let above = [&0.5_f32.to_le_bytes()[..], &(-2.5_f64).to_le_bytes()].concat();
    assert_eq!(said("floats-no", FLOATS, &above), unmatched());
}

/// A tag whose body goes on for as long as the tag says, as the tags of
/// ID3 do: the body asks the first type for the tag it is part of.
const HELD_HERE: &str = "
meta:
  id: t
seq:
  - id: tag
    type: tag
types:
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
        size: _root.tag.len - _io.pos
";

#[test]
fn every_engine_names_a_structure_through_the_field_that_holds_it() {
    let parsers = parsers(HELD_HERE);
    let data = r#"{"tag":{"len":5,"body":{"kind":9,"rest":"010203"},"after":7}}"#;
    let input = [5, 9, 1, 2, 3, 7];
    assert_eq!(agreed(&parsers, &input).as_deref(), Some(data));
    assert_eq!(said("held-here", HELD_HERE, &input), matched(data, 6));
    // A length that is too long, or shorter than what is read already.
    for out in [&[9, 9, 1, 2, 3, 7][..], &[1, 9, 7]] {
        assert_eq!(agreed(&parsers, out), None);
    }
    assert_eq!(said("held-here-no", HELD_HERE, &[9, 9, 1, 7]), unmatched());
}

/// As many bytes as a list written out says for a number that is read.
const LISTED: &str = "
meta:
  id: t
seq:
  - id: kind
    type: s1
  - id: n
    type: u1
  - id: body
    size: '[3, n, 12 / n, 0][kind]'
";

#[test]
fn every_engine_takes_the_same_element_of_a_list_written_out() {
    let parsers = parsers(LISTED);
    // Every place, in the list and out of it, with a number that divides
    // and one that cannot.
    for kind in -2_i8..6 {
        for n in [0_u8, 1, 4] {
            let lens = [3, n, 12_u8.checked_div(n).unwrap_or(0), 0];
            let len = usize::try_from(kind).ok().and_then(|at| lens.get(at));
            let len = len.filter(|_| n != 0);
            let body = vec![7; usize::from(len.copied().unwrap_or(0))];
            let input = [&[kind as u8, n][..], &body].concat();
            assert_eq!(
                agreed(&parsers, &input).is_some(),
                len.is_some(),
                "{kind} {n}"
            );
        }
    }
    let data = r#"{"kind":2,"n":4,"body":"070707"}"#;
    let input = [2, 4, 7, 7, 7];
    assert_eq!(agreed(&parsers, &input).as_deref(), Some(data));
    assert_eq!(said("listed", LISTED, &input), matched(data, 5));
    assert_eq!(said("listed-no", LISTED, &[4, 4]), unmatched());
}
