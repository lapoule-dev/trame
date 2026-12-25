//! What an array is while it is read, for what Kaitai works out then and
//! keeps: by every engine. The data in the tables is what the reader that
//! Kaitai's compiler writes gives.

use trame_testing::agreement;
use trame_testing::engines::{parsers, read};
use trame_testing::lowering::refuses;
use trame_testing::tables::{bytes, table};

/// Holds what every engine reads: `part => bytes => data`, the part being
/// what stands for `$` in the description.
#[track_caller]
fn reads(source: &str, lines: &str) {
    table(lines, |cells| match cells {
        [part, input] => read(&source.replace('$', part), &bytes(input)),
        _ => panic!("so many cells: {cells:?}"),
    });
}

/// Kaitai keeps the value that an instance has where it is first asked for:
/// what follows it here is what it gives, and a run that would work it out
/// again at each element would give another.
#[test]
fn an_instance_that_an_element_asks_for_is_not_worked_out_again() {
    refuses(
        "
meta: {id: t}
seq: [$, {id: z, type: u1}]
instances:
  k: {value: m - 1}
  m: {value: j}
  j: {value: x.size}
  l: {value: x.last}
  o: {value: 4, if: x.size == 1}
  f: {value: 'x[0]'}
types:
  p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: _parent.j == 1}]}
  q: {params: [{id: i, type: u1}], seq: [{id: a, type: u1, if: i == 1}]}
  r: {seq: [{id: a, type: u1}], instances: {v: {value: _parent.j}}}
",
        "
        # It is 1 at each element.
        {id: x, type: u1, repeat: until, repeat-until: j == 2} => t/x: STILL
        {id: x, type: u1, repeat: until, repeat-until: x.size == 3 or k == 1} => t/x: STILL
        {id: x, type: u1, repeat: until, repeat-until: x.size == 3 or o != 4} => t/x: STILL
        # It is the first that is read, at each.
        {id: x, type: u1, repeat: until, repeat-until: l == 0} => t/x: STILL
        {id: x, size: 1, repeat: until, repeat-until: 'l[0] == 0'} => t/x: STILL
        # It is 0 at each.
        {id: x, size: j + 1, repeat: expr, repeat-expr: 3} => t/x: STILL
        {id: x, type: u1, valid: {expr: j == 0}, repeat: expr, repeat-expr: 3} => t/x: STILL
        {id: x, type: p, repeat: expr, repeat-expr: 3} => t/x: STILL
        {id: x, type: q(j), repeat: expr, repeat-expr: 3} => t/x: STILL
        # It is the same whenever it is asked for.
        {id: x, type: u1, repeat: until, repeat-until: f == 122 or x.size == 3} => lowered
        # It is asked for once they are read.
        {id: x, type: r, repeat: expr, repeat-expr: 3}, {id: y, type: u1, if: j == 3} => lowered
        "
        .replace(
            "STILL",
            "expr/array that is still being read, for a value worked out when it is asked for",
        )
        .as_str(),
    );
}

#[test]
fn what_an_element_is_handed_is_what_its_array_was() {
    reads(
        "
meta: {id: t}
seq: [{id: x, $, repeat: expr, repeat-expr: 3}, {id: z, type: u1}]
types:
  p: {params: [{id: p, type: u1}], seq: [{id: a, type: u1}], instances: {v: {value: p}}}
",
        r#"
        # How many there were before it, and the last of them.
        type: p(x.size) => 01020309 => {"x":[{"a":1,"v":0},{"a":2,"v":1},{"a":3,"v":2}],"z":9}
        type: 'p(x.size > 0 ? x.last.a : 9)'
            => 01020309 => {"x":[{"a":1,"v":9},{"a":2,"v":1},{"a":3,"v":2}],"z":9}
        type: {switch-on: x.size, cases: {1: u1, _: p(x.size)}}
            => 01020309 => {"x":[{"a":1,"v":0},2,{"a":3,"v":2}],"z":9}
        "#,
    );
}

/// The same through the structures and the arrays that an element holds. What
/// nothing asks for is worked out in the end, and so is what an instance that
/// is read is handed.
#[test]
fn what_is_inside_an_element_is_handed_what_the_array_was() {
    reads(
        "
meta: {id: t}
seq: [{id: x, type: n, repeat: expr, repeat-expr: 2}, {id: y, type: p(x.size), repeat: expr, repeat-expr: 2}]
instances: {j: {value: x.size}}
types:
  p: {params: [{id: p, type: u1}], seq: [{id: a, type: u1}], instances: {v: {value: p}}}
  n:
    seq: [{id: b, type: h, repeat: expr, repeat-expr: 2}, {id: c, type: p($)}]
    instances: {far: {pos: 0, type: p(_parent.x.size)}, w: {value: _parent.x.size}, near: {pos: w, type: o}, at: {pos: _parent.j, type: u1}}
  o: {seq: [{id: e, type: p(_parent.w)}]}
  h: {seq: [{id: d, type: p(_parent.b.size * 10 + _root.x.size)}], instances: {w: {value: _parent.b.size}}}
",
        r#"
        b.size
            => 0102030405060708 =>
                {"x":[{"b":[{"d":{"a":1,"v":0},"w":2},{"d":{"a":2,"v":10},"w":2}],"c":{"a":3,"v":2},"far":{"a":1,"v":2},"w":2,"near":{"e":{"a":3,"v":2}},"at":3},{"b":[{"d":{"a":4,"v":1},"w":2},{"d":{"a":5,"v":11},"w":2}],"c":{"a":6,"v":2},"far":{"a":1,"v":2},"w":2,"near":{"e":{"a":3,"v":2}},"at":3}],"y":[{"a":7,"v":2},{"a":8,"v":2}],"j":2}
        _parent.x.size
            => 0102030405060708 =>
                {"x":[{"b":[{"d":{"a":1,"v":0},"w":2},{"d":{"a":2,"v":10},"w":2}],"c":{"a":3,"v":0},"far":{"a":1,"v":2},"w":2,"near":{"e":{"a":3,"v":2}},"at":3},{"b":[{"d":{"a":4,"v":1},"w":2},{"d":{"a":5,"v":11},"w":2}],"c":{"a":6,"v":1},"far":{"a":1,"v":2},"w":2,"near":{"e":{"a":3,"v":2}},"at":3}],"y":[{"a":7,"v":2},{"a":8,"v":2}],"j":2}
        "#,
    );
}

/// When an instance of the element was asked for, the data does not say: the
/// value is told and not given. Kaitai has 0, 1 and 2 for each. The plan
/// knows it of what it hands at that moment, and records it.
#[test]
fn what_an_element_asks_of_its_array_while_it_is_read_is_told() {
    let source = "
meta: {id: t}
seq: [{id: x, type: p, repeat: expr, repeat-expr: 3}]
types:
  p: {seq: [{id: a, type: u1}, {id: c, type: u1, if: $}], instances: {m: {value: _parent.x.size}, n: {value: m + 1}, far: {pos: 0, type: q(_parent.x.size)}}}
  q: {params: [{id: p, type: u1}], instances: {v: {value: p}}}
";
    let given = |cond: &str| {
        let parsers = parsers(&source.replace('$', cond));
        let data = agreement::found(&parsers, b"\x01\x02\x03\x04").unwrap();
        let told = data.uncomputed.iter().map(ToString::to_string);
        (data.json, told.collect::<Vec<_>>())
    };
    let why = "not known how to work it out: array that was being read when asked";
    let (json, told) = given("m == 1");
    assert_eq!(
        json,
        r#"{"x":[{"a":1,"far":{"v":3}},{"a":2,"c":3,"far":{"v":3}},{"a":4,"far":{"v":3}}]}"#
    );
    let of = |name: &str| format!("x/0/{name}): {why}, and so are 2 others");
    assert_eq!(told, [of("m (t::p/m"), of("n (t::p/n")]);
    // Through an instance that names another.
    assert_eq!(given("n == 2"), (json, told));
    let (json, told) = given("far.v == 1");
    assert_eq!(
        json,
        r#"{"x":[{"a":1,"m":3,"n":4,"far":{"v":0}},{"a":2,"c":3,"m":3,"n":4,"far":{"v":1}},{"a":4,"m":3,"n":4,"far":{"v":2}}]}"#
    );
    assert!(told.is_empty(), "{told:?}");
}
