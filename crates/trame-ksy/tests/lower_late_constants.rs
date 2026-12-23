//! Bytes and strings compared with constants where they are not read yet,
//! lowered to plans, and the plans run on bytes by the reference engine.
//!
//! A structure that is read first asks the one above it for a value of a
//! structure that is read after: the rule above reads itself ahead to hand
//! the answer, and is told which constants the value is compared with.

use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

fn lowered(source: &str) -> Lowered {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    lower(&library).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

/// The data a plan finds in these bytes, or `no match`.
fn data_of(lowered: &Lowered, input: &[u8]) -> String {
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// A structure that is read first, with these fields after its one byte:
/// each may ask the structure above for what `holder` reads, which is read
/// after it. Then these fields, and `holder`: a number, a byte as bytes
/// and a byte as a string, with names for each.
fn asking(child: &str, more: &str) -> Lowered {
    lowered(&format!(
        "meta:
  id: t
seq:
  - id: child
    type: child
  - id: holder
    type: holder
{more}types:
  child:
    seq:
      - id: v
        type: u1
    instances:
{child}  holder:
    seq:
      - id: n
        type: u1
      - id: name
        size: 1
      - id: word
        type: str
        size: 1
        encoding: ASCII
    instances:
      plus:
        value: n + 1
      seen:
        value: n.as<u1>
      same:
        value: name
      said:
        value: word
"
    ))
}

/// An instance of the structure read first: three bytes from the start
/// of the input when a condition on the structure above holds, and two
/// when it does not. Kaitai reads it once everything is read.
fn when(id: &str, cond: &str) -> String {
    format!("      {id}:\n        pos: 0\n        size: '_parent.{cond} ? 3 : 2'\n")
}

/// What the instance `x` of the structure read first holds on each of
/// three inputs, as the data writes it: what `holder` reads differs in
/// each. Three bytes where the condition holds, two where it does not.
fn held(found: &Lowered) -> [String; 3] {
    [[9, 1, 1, b'a'], [9, 1, 2, b'b'], [9, 1, 3, b'b']].map(|input| {
        let data = data_of(found, &input);
        let from = data
            .find(r#""x":""#)
            .unwrap_or_else(|| panic!("no x in {data}"))
            + 5;
        data[from..from + data[from..].find('"').unwrap()].to_string()
    })
}

/// The same as three truths: whether the condition holds on each input.
fn holds(cond: &str) -> [bool; 3] {
    let found = asking(&when("x", cond), "");
    assert_eq!(found.unread, [""; 0], "{cond}");
    held(&found).map(|x| match x.len() {
        6 => true,
        4 => false,
        _ => panic!("{cond}: {x}"),
    })
}

/// The instances that a plan leaves unread, and the constructs that keep
/// them so.
fn unread_of(lowered: &Lowered) -> (Vec<String>, Vec<String>) {
    let why = lowered.why_unread.iter().flatten();
    let constructs = why.map(|refused| refused.construct.clone()).collect();
    (lowered.unread.clone(), constructs)
}

#[test]
fn bytes_and_strings_read_after_they_are_asked_are_compared_with_what_is_said() {
    // The inputs hold the bytes `01`, `02`, `03` and the strings `a`, `b`,
    // `b`.
    for (cond, expected) in [
        ("holder.name == [1]", [true, false, false]),
        ("holder.name == [2]", [false, true, false]),
        ("holder.name != [1]", [false, true, true]),
        ("holder.word == \"a\"", [true, false, false]),
        ("holder.word == \"b\"", [false, true, true]),
        ("holder.word != \"b\"", [true, false, false]),
        // A computed instance that names them is compared as they are.
        ("holder.same == [3]", [false, false, true]),
        ("holder.said == \"b\"", [false, true, true]),
        // With one constant or another.
        (
            "holder.name == [1] or _parent.holder.name == [3]",
            [true, false, true],
        ),
        (
            "holder.word == \"a\" and _parent.holder.name == [1]",
            [true, false, false],
        ),
        // A constant that no input holds.
        ("holder.name == [4]", [false, false, false]),
    ] {
        assert_eq!(holds(cond), expected, "{cond}");
    }
}

#[test]
fn a_number_read_after_it_is_asked_is_compared_as_one() {
    // The inputs hold the number 1, and what it gives is 2.
    for (cond, expected) in [
        ("holder.n == 1", [true, true, true]),
        ("holder.n == 2", [false, false, false]),
        ("holder.plus == 2", [true, true, true]),
        ("holder.seen != 1", [false, false, false]),
    ] {
        assert_eq!(holds(cond), expected, "{cond}");
    }
}

#[test]
fn every_structure_that_asks_is_answered_for_the_constant_it_says() {
    // Two instances of the structure read first, each with a constant.
    let both = [
        when("x", "holder.name == [1]"),
        when("y", "holder.name == [2]"),
    ]
    .concat();
    let found = asking(&both, "");
    assert_eq!(found.unread, [""; 0]);
    let datas = [[9, 1, 1, b'a'], [9, 1, 2, b'b'], [9, 1, 3, b'b']].map(|input| {
        let data = data_of(&found, &input);
        data[..data.find(r#""holder""#).unwrap()].to_string()
    });
    assert_eq!(
        datas,
        [
            r#"{"child":{"v":9,"x":"090101","y":"0901"},"#,
            r#"{"child":{"v":9,"x":"0901","y":"090102"},"#,
            r#"{"child":{"v":9,"x":"0901","y":"0901"},"#,
        ]
    );
    // One that asks later than the value is read, and the structure above
    // once it is read, with another constant.
    let other = "  - id: other\n    size: 1\n    if: holder.word == \"b\"\n";
    let found = asking(&when("x", "holder.word == \"a\""), other);
    assert_eq!(found.unread, [""; 0]);
    let datas = [[9, 1, 1, b'a', 7], [9, 1, 2, b'b', 7]].map(|input| data_of(&found, &input));
    assert_eq!(
        datas,
        [
            r#"{"child":{"v":9,"x":"090101"},"holder":{"n":1,"name":"01","word":"a"}}"#,
            r#"{"child":{"v":9,"x":"0901"},"holder":{"n":1,"name":"02","word":"b"},"other":"07"}"#,
        ]
    );
}

#[test]
fn what_is_compared_with_a_constant_of_another_sort_is_refused_by_name() {
    // Asked later than it is read as where it is read: the instance that
    // asks is left unread, and the lowering does not stop.
    for (cond, construct) in [
        ("holder.n == [1]", "expr/a number compared with bytes"),
        ("holder.seen == [1]", "expr/a number compared with bytes"),
        (
            "holder.plus == [1]",
            "expr/a computed value compared with bytes",
        ),
        ("holder.n == \"a\"", "expr/a number compared with a string"),
        (
            "holder.plus != \"a\"",
            "expr/a computed value compared with a string",
        ),
        ("holder.name == \"a\"", "expr/bytes compared with a string"),
        ("holder.word == [1]", "expr/a string compared with bytes"),
    ] {
        let found = asking(&when("x", cond), "");
        let (unread, why) = unread_of(&found);
        assert_eq!(unread, ["t::child/x"], "{cond}");
        assert_eq!(why, [construct], "{cond}");
        let data = data_of(&found, &[9, 1, 1, b'a']);
        let expected = r#"{"child":{"v":9},"holder":{"n":1,"name":"01","word":"a"}}"#;
        assert_eq!(data, expected, "{cond}");
    }
}
