//! What an array is while it is read, for what Kaitai works out then and
//! keeps: by every engine. The data in the tables is what the reader that
//! Kaitai's compiler writes gives.

use trame_testing::agreement;
use trame_testing::engines::{self, parsers, read};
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
/// a run that would work it out again at each element would give another. The
/// data does not say of what is no size what it was.
#[test]
fn an_instance_that_a_key_asks_for_is_what_it_was_then() {
    engines::reads(
        r#"
        seq: [{id: x, type: u1, repeat: until, repeat-until: x.size == 3 or m == 2}, {id: z, type: u1, if: m == 1}], instances: {m: {value: x.size}}
            => 05 06 07 08 09 => {"x":[5,6,7],"z":8,"m":1}
        seq: [{id: x, type: u1, repeat: until, repeat-until: 'x.size == 4 or x.size > 1 and m == 9'}, {id: z, type: u1, if: m == 6}], instances: {m: {value: x.last}}
            => 05 06 07 08 09 0a => {"x":[5,6,7,8],"z":9}
        => 05 06 09 08 07 06 => {"x":[5,6,9,8],"z":7}
        seq: [{id: n, type: u1}, {id: x, type: u1, repeat: expr, repeat-expr: 3, valid: {expr: 'n == 1 or k == 6'}}, {id: z, type: u1, if: k == 8}], instances: {m: {value: x.last}, k: {value: m + 1}}
            => 01 05 06 07 08 => {"n":1,"x":[5,6,7],"z":8}
        => 02 05 06 07 08 => {"n":2,"x":[5,6,7]}
        => 02 06 06 07 08 => no match
        seq: [{id: n, type: u1}, {id: x, type: {switch-on: 'n > 1 ? m : 1', cases: {1: u1, _: u2le}}, repeat: expr, repeat-expr: 2}, {id: z, type: u1, if: m == 2}], instances: {m: {value: x.size}}
            => 01 05 06 07 08 => {"n":1,"x":[5,6],"z":7,"m":2}
        => 02 05 06 07 08 09 => {"n":2,"x":[1541,2055],"m":0}
        seq: [{id: x, size: 'x.size == 0 ? 1 : m', repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: m == 1}], instances: {m: {value: x.size}}
            => 05 06 07 08 => {"x":["05","06","07"],"z":8,"m":1}
        seq: [{id: x, type: p, repeat: until, repeat-until: x.size == 3 or m == 7}, {id: z, type: u1, if: m == 5}], instances: {m: {value: x.last.a}}, types: {p: {seq: [{id: a, type: u1}]}}
            => 05 06 07 08 => {"x":[{"a":5},{"a":6},{"a":7}],"z":8}
        => 07 05 => {"x":[{"a":7}]}
        seq: [{id: s, type: q, repeat: expr, repeat-expr: 2}, {id: z, type: u1, if: 's[0].m == 1 and s.last.m == 1'}], types: {q: {seq: [{id: x, type: u1, repeat: until, repeat-until: x.size == 2 or m == 2}], instances: {m: {value: x.size}}}}
            => 05 06 07 08 09 => {"s":[{"x":[5,6],"m":1},{"x":[7,8],"m":1}],"z":9}
        seq: [{id: x, type: u1, repeat: until, repeat-until: x.size == 3 or k == 1}, {id: z, type: u1, if: j == 1}], instances: {k: {value: m - 1}, m: {value: j}, j: {value: x.size}}
            => 05 06 07 08 09 => {"x":[5,6,7],"z":8,"k":0,"m":1,"j":1}
        seq: [{id: n, type: u1}, {id: x, type: u1, if: n > 0, repeat: until, repeat-until: x.size == 3 or m == 2}], instances: {m: {value: x.size}}
            => 01 05 06 07 => {"n":1,"x":[5,6,7]}
        "#,
    );
}

/// Where a stream stood when an instance was first asked for, the data finds
/// by asking what the run asked: a key of an element sees the elements before
/// it, and that one once it is read.
#[test]
fn who_asked_first_is_found_in_the_array_as_it_was() {
    engines::reads(
        r#"
        seq: [{id: n, type: u1}, {id: x, type: p, repeat: until, repeat-until: '_index == 3 or x.size > 1 and j != 3'}, {id: z, type: u1, if: j == 5}], instances: {j: {value: _io.pos}}, types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1}]}}
            => 00 02 03 03 04 00 => {"n":0,"x":[{"a":2,"b":3},{"a":3,"b":4}],"z":0,"j":5}
        seq: [{id: n, type: u1}, {id: x, type: u1, repeat: expr, repeat-expr: 3, valid: {expr: 'x.size < 2 or j != 1'}}], instances: {j: {value: _io.pos}}
            => 00 02 03 03 => {"n":0,"x":[2,3,3],"j":3}
        seq: [{id: n, type: u1}, {id: x, size: 'x.size < 2 ? 1 : j', repeat: expr, repeat-expr: 3}], instances: {j: {value: _io.pos}}
            => 00 02 03 04 05 06 07 => {"n":0,"x":["02","03","040506"],"j":3}
        "#,
    );
}

/// The same where a run would work it out again: what follows it here is
/// what Kaitai gives.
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
        # It is 4 at each element, whatever its `if` says by then.
        {id: x, type: u1, repeat: until, repeat-until: x.size == 3 or o != 4} => t/x: STILL
        # It is the bytes of the first that is read, at each.
        {id: x, size: 1, repeat: until, repeat-until: 'l[0] == 0'} => t/x: STILL
        # It is 0 at each, where an element may ask for it or not.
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
