//! Which instances are left out with one that would have asked for them
//! before anything else.

use trame_testing::lowering::{data_of, described, lowered, refuses, unread, unreads};

const FIRST: &str =
    "instance/that depends on where the stream is, asked for before by one that is not read";

/// The instances that are left unread for that.
fn left_first(rest: &str) -> Vec<String> {
    let all = unread(&lowered(&described(rest)));
    let first = all.iter().filter_map(|one| {
        let (name, why) = one.split_once(" <- ")?;
        why.contains(FIRST).then(|| name.to_string())
    });
    first.collect()
}

#[test]
fn what_asks_first_from_its_own_bytes_says_where_it_is() {
    let of = |instances: &str| {
        left_first(&format!(
            "seq: [{{id: n, type: u1}}, {{id: y, type: u1}}]\ninstances: {{{instances}}}"
        ))
    };
    for (instances, wanted) in [
        (
            "k: {pos: 1, size: w}, w: {pos: _io.pos, type: u1}",
            &["t/w"][..],
        ),
        (
            "k: {pos: 1, type: u1, valid: {expr: n == 2 or w == 2}}, w: {pos: _io.pos, type: u1}",
            &["t/w"],
        ),
        // Through a value.
        (
            "k: {pos: 1, size: v + 1}, v: {value: w}, w: {pos: _io.pos, type: u1}",
            &["t/w"],
        ),
        // One that is asked for before is where everything ends.
        ("w: {pos: _io.pos, type: u1}, k: {pos: 1, size: w}", &[]),
        (
            "w: {pos: _io.pos, type: u1}, k: {pos: 1, size: w, if: k.size == 1}",
            &[],
        ),
        // So is one that is only asked for its place, and one that is the
        // same wherever it is asked for.
        (
            "k: {pos: w, type: u1, if: k == 1}, w: {pos: _io.pos, type: u1}",
            &[],
        ),
        (
            "k: {pos: 1, size: c + k.size}, c: {pos: 0, type: u1}, w: {pos: _io.pos + c, type: u1}",
            &[],
        ),
    ] {
        assert_eq!(of(instances), wanted, "{instances}");
    }
}

#[test]
fn so_does_what_it_reads_and_a_structure_inside() {
    let of = |instances: &str, types: &str| {
        left_first(&format!(
            "seq: [{{id: n, type: u1}}, {{id: x, type: x}}]\ninstances: {{{instances}}}\ntypes: {{{types}}}"
        ))
    };
    let x = "x: {seq: [{id: n, type: u1}]}";
    let k = "k: {pos: 3, type: p}, w: {pos: _io.pos, type: u1}";
    for (instances, types, wanted) in [
        (k, format!("{x}, p: {{seq: [{{id: a, type: u1}}, {{id: b, type: u1, if: _root.w == 2}}]}}"), &["t/w"][..]),
        // One that stands where another says is where that was asked for.
        (
            "k: {pos: 3, type: p}, v: {value: _io.pos}, w: {pos: v, type: u1}",
            format!("{x}, p: {{seq: [{{id: a, type: u1}}, {{id: b, type: u1, if: _root.v == 2}}]}}"),
            &["t/w"],
        ),
        // What an instance of what it reads asks for from its place.
        (
            "k: {pos: 3, type: p, if: k.n == 1}, w: {pos: _io.pos, type: u1}",
            format!("{x}, p: {{seq: [{{id: n, type: u1}}], instances: {{j: {{pos: 0, size: _root.w}}}}}}"),
            &["t/w"],
        ),
        // The instances of a structure that the sequence reads come first,
        // whatever their place in it.
        (
            "w: {pos: _io.pos, type: u1}",
            "x: {seq: [{id: n, type: u1}], instances: {a: {pos: 0, type: u1}, k: {pos: 1, size: _root.w}}}".to_string(),
            &["t/w"],
        ),
    ] {
        assert_eq!(of(instances, &types), wanted, "{instances} {types}");
    }
}

#[test]
fn one_that_another_stands_on_is_where_it_was_asked_for() {
    // The place of a structure above is worked out once too, and is where
    // the first instance inside it was.
    let of = |instances: &str, types: &str| {
        left_first(&format!(
            "seq: [{{id: x, type: p}}, {{id: b, type: u1}}]
instances: {{v: {{value: _io.pos}}}}
types: {{p: {{seq: [{{id: n, type: u1}}], instances: {{{instances}}}}}{types}}}"
        ))
    };
    let (k, y) = (
        "k: {pos: 0, size: _parent.v}",
        "y: {pos: _parent.v, type: u1}",
    );
    // So is that of any of several that may be around it.
    let other = ", r: {seq: [{id: x, type: p}], instances: {v: {value: _io.pos}}}";
    for types in ["", other] {
        assert_eq!(of(&format!("{k}, {y}"), types), ["t::p/y"], "{types}");
        assert_eq!(of(&format!("{y}, {k}"), types), [""; 0], "{types}");
    }
    // One that has its turn before what asks for it is where it says, for
    // what goes on from it too.
    let of = |instances: &str| {
        left_first(&format!(
            "seq: [{{id: n, type: u1}}, {{id: b, type: u1}}]\ninstances: {{{instances}}}"
        ))
    };
    let (i, v) = ("i: {pos: _io.pos, type: u1}", "v: {value: j + 1}");
    let j = "j: {pos: _io.pos, type: u1, valid: {expr: i < 9 or n < 9}}";
    assert_eq!(of(&format!("{i}, {v}, {j}")), [""; 0]);
    assert_eq!(of(&format!("{v}, {i}, {j}")), ["t/i", "t/j"]);
}

#[test]
fn one_that_a_field_asks_for_in_any_case_is_where_that_says() {
    let source = |seq: &str| {
        described(&format!(
            "seq: [{seq}]
types: {{p: {{seq: [{{id: n, type: u1}}], instances: {{k: {{pos: 0, size: w}}, w: {{pos: _io.pos, type: u1}}}}}}}}"
        ))
    };
    for (seq, wanted) in [
        (
            "{id: x, type: p}, {id: z, type: u1, if: x.w == 2}",
            r#"{"x":{"n":1,"w":2},"z":2}"#,
        ),
        (
            "{id: x, type: p, size: 2}, {id: z, type: u1, if: x.w == 2}",
            r#"{"x":{"n":1,"w":2},"z":3}"#,
        ),
    ] {
        let lowered = lowered(&source(seq));
        assert_eq!(data_of(&lowered, &[1, 2, 3, 4]), wanted, "{seq}");
        let unread = unread(&lowered);
        assert!(
            unread.len() == 1 && unread[0].starts_with("t::p/k <- "),
            "{unread:?}"
        );
    }
    // Of one that may not ask nothing says whether it does.
    refuses(
        &source("{id: x, type: p, size: 2}, {id: z, type: u1, if: $}"),
        &format!(
            "
            x.w == 2 => lowered
            x.n == 1 and x.w == 2 => t::p/w: {FIRST}
            "
        ),
    );
    refuses(
        &described(
            "seq: [{id: n, type: u1}, {id: y, type: u1, if: n == 1 and w == 2}]
instances: {k: {pos: 0, size: $}, w: {pos: _io.pos, type: u1}}",
        ),
        &format!(
            "
            n => lowered
            w => t/w: {FIRST}
            "
        ),
    );
    unreads(
        &described(
            "seq: [{id: n, type: u1}, {id: y, type: u1, if: w == 2}]
instances: {k: {pos: 0, size: w, if: $}, w: {pos: _io.pos, type: u1}}",
        ),
        "
        n == 1 => all read
        k.size == 1 => t/k <- t/k: instance/defined by itself
        ",
    );
}
