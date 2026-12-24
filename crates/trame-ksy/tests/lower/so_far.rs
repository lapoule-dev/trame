//! An array asked while its elements are read, and what an element is asked
//! for once it is read. The plans are run on bytes by the reference engine,
//! and what Kaitai reads was worked out by hand.

use trame_core::json::json;
use trame_core::lower::{Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

/// The data that a description gives of these bytes, but for the computed
/// instances, or `no match`, or why it is refused.
fn read(source: &str, input: &[u8]) -> String {
    let source = format!("meta: {{id: t, endian: le, encoding: UTF-8}}\n{source}");
    let library = Library::alone(import(&source).unwrap_or_else(|e| panic!("{e}\n{source}")));
    let lowered = match lower(&library) {
        Ok(lowered) => lowered,
        Err(refused) => {
            let refused = refused.iter().map(Unsupported::to_string);
            return refused.collect::<Vec<_>>().join("; ");
        }
    };
    assert_eq!(lowered.unread, Vec::<String>::new(), "{source}");
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(&lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

const INPUT: &[u8] = b"zyxwvuts";

const SO_FAR: &str =
    "expr/array that is still being read, for a value worked out when it is asked for";

/// Three structures of one byte that have this instance, then a byte that
/// is there when `asked` holds.
fn three(instance: &str, asked: &str) -> String {
    format!(
        "seq:
  - {{id: x, type: p, repeat: expr, repeat-expr: 3}}
  - {{id: z, type: u1, if: '{asked}'}}
types:
  p: {{seq: [{{id: a, type: u1}}], instances: {{{instance}}}}}"
    )
}

#[test]
fn what_an_element_says_of_its_array_is_worked_out_when_it_is_asked_for() {
    // Kaitai finds three elements, the last of which is 120, once all are
    // read. As each is read, there are fewer.
    let size = "n: {value: _parent.x.size}";
    let last = "n: {value: _parent.x.last.a}";
    let read_at = "n: {pos: _parent.x.size, type: u1}";
    let refused = [
        (size, "x.last.n == 3", "t/x"),
        (size, "x[0].n == 3", "t/z"),
        (last, "x.last.n == 120", "t/x"),
        (last, "x[1].n == 120", "t/z"),
        (read_at, "x.last.n == 119", "t/x"),
        (read_at, "x[0].n == 119", "t/z"),
        (
            "m: {value: _parent.x.size}, n: {value: m + 1}",
            "x.last.n == 4",
            "t/x",
        ),
    ];
    for (instance, asked, at) in refused {
        let given = read(&three(instance, asked), INPUT);
        assert_eq!(given, format!("{at}: {SO_FAR}"), "{instance}, {asked}");
    }
    // Asked for by nothing but the data, it is what it is in the end.
    assert_eq!(
        read(&three(read_at, "true"), INPUT),
        r#"{"x":[{"a":122,"n":119},{"a":121,"n":119},{"a":120,"n":119}],"z":119}"#
    );
}

#[test]
fn an_element_is_asked_of_its_array_as_the_next_one_is_read() {
    let refused = format!("t/x: {SO_FAR}");
    // By what ends the array: `x` has the element by then.
    let until = "seq:
  - {id: x, type: p, repeat: until, repeat-until: _.n == 3}
types:
  p: {seq: [{id: a, type: u1}], instances: {n: {value: _parent.x.size}}}";
    assert_eq!(read(until, INPUT), refused);
    // By what the next one is handed.
    let next = "seq:
  - {id: x, type: 'p(_index == 0 ? 0 : x[_index - 1].n)', repeat: expr, repeat-expr: 3}
types:
  p:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: u1}, {id: c, type: u1, if: i == 1}]
    instances: {n: {value: _parent.x.size}}";
    assert_eq!(read(next, INPUT), refused);
}

#[test]
fn what_an_element_says_of_its_array_goes_through_the_structures_between() {
    let source = |c: &str, instances: &str, asked: &str| {
        format!(
            "seq:
  - {{id: x, type: p, repeat: expr, repeat-expr: 2}}
  - {{id: z, type: u1, if: '{asked}'}}
types:
  p:
    seq: [{{id: a, type: q}}, {{id: c, type: u1, if: '{c}'}}]
    instances: {{{instances}}}
  q: {{seq: [{{id: b, type: u1}}], instances: {{n: {{value: _parent._parent.x.size}}}}}}"
        )
    };
    let refused = format!("t/x: {SO_FAR}");
    for (instances, asked) in [
        ("", "x.last.a.n == 2"),
        ("m: {value: a.n + 1}", "x.last.m == 3"),
    ] {
        assert_eq!(
            read(&source("false", instances, asked), INPUT),
            refused,
            "{asked}"
        );
    }
    // Asked for where the element is read, it is what the array is then: the
    // first element has none before it.
    assert_eq!(
        read(&source("a.n == 0", "", "true"), INPUT),
        r#"{"x":[{"a":{"b":122},"c":121},{"a":{"b":120}}],"z":119}"#
    );
}

#[test]
fn what_is_the_same_once_an_element_is_read_is_still_given_back() {
    // What the sequence of an element asks for is asked for there.
    let sequence = "seq:
  - {id: x, type: p, repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: x.last.c == 122}
types:
  p: {seq: [{id: a, type: u1}, {id: c, type: u1, if: _parent.x.size > 0}]}";
    assert_eq!(
        read(sequence, b"zyxwzv"),
        r#"{"x":[{"a":122},{"a":121,"c":120},{"a":119,"c":122}],"z":118}"#
    );
    // And so is an instance that it names.
    let instance = "seq:
  - {id: x, type: p, repeat: expr, repeat-expr: 2}
types:
  p: {seq: [{id: a, type: u1}, {id: c, type: u1, if: n == 121}], instances: {n: {pos: _parent.x.size, type: u1}}}";
    assert_eq!(
        read(instance, INPUT),
        r#"{"x":[{"a":122,"n":122},{"a":121,"c":120,"n":121}]}"#
    );
    // Another array, which is read whole.
    let other = "seq:
  - {id: y, type: u1, repeat: expr, repeat-expr: 2}
  - {id: x, type: p, repeat: expr, repeat-expr: 2}
  - {id: z, type: u1, if: 'x[0].n + x.last.n == 4 and x[1].m == 121'}
types:
  p: {seq: [{id: a, type: u1}], instances: {n: {value: _parent.y.size}, m: {value: _parent.y.last}}}";
    assert_eq!(
        read(other, INPUT),
        r#"{"y":[122,121],"x":[{"a":120},{"a":119}],"z":118}"#
    );
}

#[test]
fn an_element_asked_for_by_its_place_is_no_array_so_far() {
    // It is the same element once more are read.
    let place = "seq:
  - {id: x, type: p(_index), repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: x.last.n == 121}
types:
  p:
    params: [{id: i, type: u1}]
    seq: [{id: a, type: u1}]
    instances: {n: {value: 'i == 0 ? 0 : _parent.x[i - 1].a'}}";
    assert_eq!(
        read(place, INPUT),
        r#"{"x":[{"a":122},{"a":121},{"a":120}],"z":119}"#
    );
}

#[test]
fn a_value_used_at_once_and_later_is_refused_for_the_later_use() {
    // The two names say the same, and only one is asked for later.
    let source = "seq:
  - {id: x, type: p, parent: _root, repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: x.last.n == 3}
types:
  p:
    seq: [{id: a, type: u1}, {id: c, type: u1, if: _parent.x.size > 5}]
    instances: {n: {value: _root.x.size}}";
    assert_eq!(read(source, INPUT), format!("t/x: {SO_FAR}"));
}

#[test]
fn an_instance_that_is_read_where_the_array_says_is_refused_through_what_it_holds() {
    let source = "seq:
  - {id: x, type: p, repeat: expr, repeat-expr: 3}
  - {id: z, type: u1, if: x.last.i.b == 119}
types:
  p: {seq: [{id: a, type: u1}], instances: {i: {pos: _parent.x.size, type: q}}}
  q: {seq: [{id: b, type: u1}]}";
    assert_eq!(read(source, INPUT), format!("t/x: {SO_FAR}"));
}

#[test]
fn a_value_that_only_another_structure_asks_for_is_no_matter_for_the_array() {
    // `n` of `y.k` is asked for once `x` is read, and `n` of its elements by
    // nothing.
    let source = "seq:
  - {id: x, type: p, repeat: expr, repeat-expr: 3}
  - {id: y, type: w}
types:
  p: {seq: [{id: a, type: u1}], instances: {n: {value: _root.x.size}}}
  w: {seq: [{id: k, type: p}, {id: c, type: u1, if: k.n == 3}]}";
    assert_eq!(
        read(source, INPUT),
        r#"{"x":[{"a":122},{"a":121},{"a":120}],"y":{"k":{"a":119},"c":118}}"#
    );
}

#[test]
fn an_element_of_the_array_of_another_structure_is_refused_the_same_way() {
    let source = "seq:
  - {id: y, type: w}
  - {id: z, type: u1, if: 'y.x[0].n == 3'}
types:
  p: {seq: [{id: a, type: u1}], instances: {n: {value: _parent.x.size}}}
  w: {seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}]}";
    assert_eq!(read(source, INPUT), format!("t::w: {SO_FAR}"));
}

#[test]
fn two_types_of_one_array_are_handed_its_size_for_uses_of_their_own() {
    // One uses it in its sequence, and the other once something asks.
    let source = |asked: &str| {
        format!(
            "seq:
  - {{id: x, type: {{switch-on: _index % 2, cases: {{0: p, 1: q}}}}, repeat: expr, repeat-expr: 2}}
  - {{id: z, type: u1, if: '{asked}'}}
types:
  p: {{seq: [{{id: a, type: u1}}, {{id: c, type: u1, if: _parent.x.size == 0}}]}}
  q: {{seq: [{{id: a, type: u1}}], instances: {{n: {{value: _parent.x.size}}}}}}"
        )
    };
    let refused = format!("t/x: {SO_FAR}");
    assert_eq!(read(&source("x.last.as<q>.n == 2"), INPUT), refused);
    assert_eq!(
        read(&source("true"), INPUT),
        r#"{"x":[{"a":122,"c":121},{"a":120}],"z":119}"#
    );
}

#[test]
fn an_instance_that_asks_for_what_the_array_changes_is_left_out_alone() {
    // Nothing that is read needs `j`: what `x` holds is read as it is in the
    // end, where `j` would have it as it was while `x` was read.
    let left_out = |asked: &str, types: &str, given: &str| {
        let source = format!(
            "meta: {{id: t, endian: le}}
seq:
  - {{id: x, type: p, repeat: expr, repeat-expr: 3}}
instances:
  j: {{pos: {asked} - 119, type: u1}}
types:
{types}"
        );
        let lowered = lower(&Library::alone(import(&source).unwrap())).unwrap();
        assert_eq!(lowered.unread, ["t/j"]);
        let why: Vec<_> = lowered.why_unread[0]
            .iter()
            .map(Unsupported::to_string)
            .collect();
        assert_eq!(why, [format!("t/x: {SO_FAR}")]);
        let parsed = plan::run(&lowered.plan, INPUT).unwrap().unwrap();
        assert_eq!(json(&lowered, &parsed, INPUT).unwrap(), given);
    };
    left_out(
        "x.last.i.b",
        "  p: {seq: [{id: a, type: u1}], instances: {i: {pos: _parent.x.size, type: q}}}
  q: {seq: [{id: b, type: u1}]}",
        r#"{"x":[{"a":122,"i":{"b":119}},{"a":121,"i":{"b":119}},{"a":120,"i":{"b":119}}]}"#,
    );
    // The same through a structure between.
    left_out(
        "x.last.a.i",
        "  p: {seq: [{id: a, type: q}]}
  q: {seq: [{id: b, type: u1}], instances: {i: {pos: _parent._parent.x.size, type: u1}}}",
        r#"{"x":[{"a":{"b":122,"i":119}},{"a":{"b":121,"i":119}},{"a":{"b":120,"i":119}}]}"#,
    );
}
