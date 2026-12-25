//! A repeated choice of types where a round may read nothing: Kaitai adds
//! nothing to the array then. The values are those of its reader in Python.

use trame_testing::engines::read;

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
