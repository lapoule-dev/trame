//! A repeated choice of types where a round may read nothing: Kaitai adds
//! nothing to the array then. The values are those of its reader in Python.

use trame_testing::engines::{read, reads};

/// An array of the types that a choice on the round names, asked `asked`.
fn array(cases: &str, rounds: &str, asked: &str) -> String {
    format!(
        "
meta: {{id: t, endian: le, encoding: ASCII}}
seq:
  - {{id: a, type: {{switch-on: _index, cases: {{{cases}}}}}, {rounds}}}
  - {{id: there, size: 0, if: '{asked}'}}
  - {{id: rest, size-eos: true, type: rest}}
types:
  rest: {{}}
  p: {{seq: [{{id: x, type: u1}}]}}
"
    )
}

/// Whether a condition on the array holds, in a plan.
#[track_caller]
fn holds(cases: &str, rounds: &str, asked: &str, input: &[u8]) -> bool {
    let read = read(&array(cases, rounds, asked), input);
    read.contains(r#""there""#)
}

const FOUR: &str = "repeat: expr, repeat-expr: 4";

#[test]
fn a_round_that_reads_nothing_adds_nothing() {
    let numbers = "1: u1, 3: u1";
    let bytes = b"\x07\x05";
    for (asked, expected) in [
        ("a.size == 2", true),
        ("a.size == 4", false),
        ("a[0] == 7", true),
        ("a[1] == 5", true),
        ("a.first == 7 and a.last == 5", true),
        ("a[a.size - 1] == a.last", true),
        ("a.min == 5 and a.max == 7", true),
    ] {
        assert_eq!(holds(numbers, FOUR, asked, bytes), expected, "{asked}");
    }
    // The first round reads nothing: what the least one is starts later.
    assert!(holds("2: u1", FOUR, "a.min == 7", b"\x07"));
    assert!(holds("2: f4", FOUR, "a.max == 1.5", b"\0\0\xc0\x3f"));
}

#[test]
fn so_it_is_of_structures_and_of_numbers_with_a_sign_or_without() {
    let bytes = b"\x07\x05";
    assert!(holds("1: p, 3: p", FOUR, "a[1].x == 5", bytes));
    assert!(holds(
        "1: p, 3: p",
        FOUR,
        "a.size == 2 and a.first.x == 7",
        bytes
    ));
    let wide = b"\xff\xff\xff\xff\xff\xff\xff\xff\xfe";
    assert!(holds(
        "1: u8, 2: s1",
        FOUR,
        "a[0] == 0xffffffffffffffff and a[1] == -2",
        wide
    ));
}

#[test]
fn the_array_so_far_is_that_of_the_elements() {
    let rounds = "repeat: until, repeat-until: a.size == 2";
    assert!(holds("0: u1, 1: u1", rounds, "a[1] == 5", b"\x07\x05"));
}

#[test]
fn the_round_before_is_not_the_element_before() {
    // The second round reads nothing: what the third one read is the second
    // element, and there is no third one.
    let on = |asked: &str| {
        format!(
            "
meta: {{id: t}}
seq:
  - id: a
    type: {{switch-on: '_index == 1 ? 0 : _index < 3 ? 1 : {asked}', cases: {{1: u1}}}}
    repeat: expr
    repeat-expr: 4
"
        )
    };
    let bytes = b"\x01\x01\x01";
    assert_eq!(read(&on("a[_index - 2]"), bytes), r#"{"a":[1,1,1]}"#);
    assert_eq!(read(&on("a[_index - 1]"), bytes), "no match");
}

/// A round that adds nothing leaves the last element what it was, whichever
/// of the types it is of.
#[test]
fn the_last_element_is_the_last_that_was_added() {
    reads(
        r#"
        seq: [{id: t, size: 4, type: ns}, {id: x, type: {switch-on: 't.n[_index]', cases: {1: one, 2: two}}, repeat: expr, repeat-expr: 4}, {id: z, size: x.last.as<one>.a}], types: {ns: {seq: [{id: n, type: u1, repeat: eos}]}, one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u1}]}}
            => 01 01 00 00 01 02 07 08 => {"t":{"n":[1,1,0,0]},"x":[{"a":1},{"a":2}],"z":"0708"}
        => 00 02 01 00 01 02 07 08 => {"t":{"n":[0,2,1,0]},"x":[{"b":1},{"a":2}],"z":"0708"}
        => 01 02 00 00 01 02 07 08 => no match
        => 00 00 00 00 01 02 => no match
        seq: [{id: t, size: 4, type: ns}, {id: x, type: {switch-on: 't.n[_index]', cases: {1: one, 2: two}}, repeat: until, repeat-until: '_.as<one>.a == 2 or _index == 3'}, {id: z, type: u1}], types: {ns: {seq: [{id: n, type: u1, repeat: eos}]}, one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u1}]}}
            => 01 00 00 01 01 02 07 => {"t":{"n":[1,0,0,1]},"x":[{"a":1},{"a":2}],"z":7}
        => 01 00 01 00 01 02 07 => {"t":{"n":[1,0,1,0]},"x":[{"a":1},{"a":2}],"z":7}
        => 01 00 00 00 01 07 => {"t":{"n":[1,0,0,0]},"x":[{"a":1}],"z":7}
        seq: [{id: n, type: u1}, {id: h, type: hold, repeat: expr, repeat-expr: 2}], types: {ns: {seq: [{id: n, type: u1, repeat: eos}]}, hold: {seq: [{id: t, size: 2, type: ns}, {id: x, type: {switch-on: 't.n[_index]', cases: {1: one, 2: two}}, repeat: expr, repeat-expr: _parent.n}, {id: z, type: u1, if: x.last.as<one>.a == 2}]}, one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u1}]}}
            => 02 01 00 02 07 00 01 02 08 => {"n":2,"h":[{"t":{"n":[1,0]},"x":[{"a":2}],"z":7},{"t":{"n":[0,1]},"x":[{"a":2}],"z":8}]}
        => 02 01 00 02 07 00 00 08 => no match
        seq: [{id: n, type: u1}, {id: d, size: 2, type: ns}], instances: {x: {pos: 3, type: {switch-on: 'd.n[_index]', cases: {1: one, 2: two}}, repeat: expr, repeat-expr: n}, y: {value: x.last.as<one>.a}}, types: {ns: {seq: [{id: n, type: u1, repeat: eos}]}, one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u1}]}}
            => 02 01 00 05 06 => {"n":2,"d":{"n":[1,0]},"x":[{"a":5}],"y":5}
        => 02 00 01 05 06 => {"n":2,"d":{"n":[0,1]},"x":[{"a":5}],"y":5}
        "#,
    );
}
