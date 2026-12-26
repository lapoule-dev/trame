//! Instances that may be nothing: where the condition is known to hold they
//! cost what the others do, and what is not said of them is refused by name.
//! What is read is held against Kaitai in the tests of the engines.

use trame_core::plan::{Num, Op};
use trame_testing::lowering::{lowered, refused, refuses};

/// What a field is read under: `j` has this `if`, or none.
fn asked(cond: &str, under: &str) -> Num {
    let source = format!(
        "{{meta: {{id: t}}, seq: [{{id: a, type: u1}}, {{id: b, type: u1}}, {{id: z, type: u1, if: '{cond}'}}],
          instances: {{j: {{value: b{under}}}, k: {{value: a == 9}}}}}}"
    );
    let Op::Seq(all) = lowered(&source).plan.rules.remove(0).body else {
        panic!("a rule of several fields");
    };
    let on = all.into_iter().find_map(|op| match op {
        Op::Switch { on, .. } => Some(on),
        _ => None,
    });
    on.expect("a field under a condition")
}

#[test]
fn a_condition_that_is_known_to_hold_is_not_asked() {
    let under = ", if: a == 9";
    for cond in [
        "a == 9 and j < 3",
        "not (a != 9) and j < 3",
        "a != 9 or j < 3",
        "a == 9 ? j < 3 : b == 4",
        "k and j < 3",
        "k and j == 3",
    ] {
        assert_eq!(asked(cond, under), asked(cond, ""), "{cond}");
    }
    let least = |cond: &str| asked(cond, ", if: a >= 2") == asked(cond, "");
    assert!(least("a >= 3 and j == 3"));
    assert!(!least("a >= 1 and j == 3"));
    let other = |cond: &str| asked(cond, ", if: a != 2") == asked(cond, "");
    assert!(other("a == 3 and j == 3"));
    assert!(!other("a == 2 and j == 3"));
    for cond in ["j == 3", "a == 8 and j == 3", "a == 9 or j == 3"] {
        assert_ne!(asked(cond, under), asked(cond, ""), "{cond}");
    }
}

#[test]
fn what_a_list_or_a_choice_says_of_one_is_refused() {
    let list = "t/z: expr/instance that may be nothing, where a plan needs a value";
    refuses(
        "{meta: {id: t}, seq: [{id: a, type: u1}, {id: z, $}], instances: {j: {value: 2, if: a == 9}, k: {value: '[j, 300]'}}}",
        &format!(
            "
        type: u1, if: 'k[1] == 300' => {list}
        type: u1, if: 'k.min == 2' => {list}
        size: '[a, 300].max - 300' => lowered
        type: {{switch-on: a, cases: {{j: u1, 3: u2be}}}} => {list}
        type: {{switch-on: j, cases: {{a: u1, 3: u2be}}}} => {list}
        type: {{switch-on: j, cases: {{1: u1, 3: u2be}}}} => lowered
        "
        ),
    );
}

/// A list in a list that is nothing as its `if` says is an element of that
/// one, and there is no list where one cannot be made: a number says one of
/// the two.
#[test]
fn a_list_that_is_nothing_in_two_ways_is_refused_in_another() {
    let both = "t/z: expr/instance that may be nothing, where a plan needs a value";
    refuses(
        "{meta: {id: t}, seq: [{id: a, type: u1}, {id: f, type: s, if: a > 2}, {id: m, type: u1, repeat: expr, repeat-expr: 2}, {id: z, size: 'all[1].size'}],
          instances: {l: {value: f.l, if: $}, all: {value: '[l, m]'}}, types: {s: {seq: [{id: l, type: u1, repeat: expr, repeat-expr: 2}]}}}",
        &format!("a == 9 => {both}\na > 2 => lowered"),
    );
    // By the name of another instance too.
    refuses(
        "{meta: {id: t}, seq: [{id: a, type: u1}, {id: f, type: s, if: a > 2}, {id: m, type: u1, repeat: expr, repeat-expr: 2}, {id: z, size: 'all[1].size'}],
          instances: {l: {value: f.l, if: $}, k: {value: l}, all: {value: '[k, m]'}}, types: {s: {seq: [{id: l, type: u1, repeat: expr, repeat-expr: 2}]}}}",
        &format!("a == 9 => {both}\na > 2 => lowered"),
    );
}

/// What is written of a comparison names both sides more than once: one in
/// another in another grows, up to a limit.
#[test]
fn what_would_take_too_much_to_write_is_refused() {
    let nested = |deep: usize| {
        let cond = (0..deep).fold("j".to_string(), |one, _| format!("({one} and k) == k"));
        format!(
            "{{meta: {{id: t}}, seq: [{{id: a, type: u1}}, {{id: z, type: u1, if: '{cond}'}}],
              instances: {{j: {{value: true, if: a == 9}}, k: {{value: true, if: a == 8}}}}}}"
        )
    };
    let long = ["t/z: expr/instances that may be nothing, in too many parts"];
    lowered(&nested(4));
    assert_eq!(refused(&nested(8)), long);
    assert_eq!(refused(&nested(28)), long);
}

/// A choice that is made on where the stream stands takes a case or not by
/// when it is asked for.
#[test]
fn a_choice_that_may_take_a_case_later_is_refused() {
    refuses(
        "{meta: {id: t}, seq: [{id: a, type: u1}, {id: z, type: u1, if: r == 0}], instances: {r: {pos: 0, type: {switch-on: $, cases: {1: u1}}}}}",
        "
        a => lowered
        _io.pos => t/z: expr/instance that may be nothing, where a plan needs a value
        ",
    );
}
