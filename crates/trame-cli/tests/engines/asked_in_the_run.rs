//! Instances that say where a stream stands, asked for by what a file may not
//! have: which of them asks first is only known when it is read. The values
//! are those of Kaitai's reader in Python.

use trame_testing::engines::read;
use trame_testing::tables::{bytes, table};

/// Descriptions with their bytes, and what every engine reads.
#[track_caller]
fn reads(lines: &str) {
    table(lines, |cells| {
        read(
            &format!("{{meta: {{id: t}}, {}}}", cells[0]),
            &bytes(cells[1]),
        )
    });
}

#[test]
fn one_that_a_field_may_ask_for_is_where_the_first_that_does_stands() {
    // Where no field does, it is where the stream stands once everything is read.
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 0 or w == 3}, {id: y, type: u1}], instances: {w: {pos: _io.pos, type: u1}} => 00 01 02 04 => {"n":0,"z":1,"y":2,"w":4}
        => 01 03 02 04 => {"n":1,"z":3,"y":2,"w":3}
        => 01 01 02 04 => {"n":1,"y":1,"w":1}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 0 or w == 3}, {id: y, type: u1, if: n < 2 or w == 1}, {id: x, type: u1, if: w == 1}, {id: v, type: u1}], instances: {w: {pos: _io.pos, type: u1}} => 00 02 03 01 04 => {"n":0,"z":2,"y":3,"x":1,"v":4,"w":1}
        => 02 01 03 01 04 => {"n":2,"y":1,"x":3,"v":1,"w":1}
        => 02 03 04 01 04 => {"n":2,"z":3,"v":4,"w":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 0 or w.a == 3}, {id: y, type: u1, if: w.b == 1}, {id: x, type: u1}], instances: {w: {pos: _io.pos, type: p}}, types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1}]}} => 00 02 01 03 04 => {"n":0,"z":2,"x":1,"w":{"a":1,"b":3}}
        => 02 03 01 03 04 => {"n":2,"z":3,"y":1,"x":3,"w":{"a":3,"b":1}}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: 'n == 0 or w[0] == 3'}, {id: y, type: u1, if: 'w[1] == 1'}, {id: x, type: u1}], instances: {w: {pos: _io.pos, type: u1, repeat: expr, repeat-expr: 2}} => 00 02 01 03 04 => {"n":0,"z":2,"x":1,"w":[1,3]}
        => 02 03 01 03 04 => {"n":2,"z":3,"y":1,"x":3,"w":[3,1]}
        seq: [{id: a, type: p}, {id: b, type: u1, if: a.w == 1}, {id: c, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 0 or w == 3}], instances: {w: {pos: _io.pos, type: u1}}}} => 00 03 01 03 04 05 => {"a":{"n":0,"z":3,"w":1},"b":1,"c":3}
        => 01 03 01 03 04 05 => {"a":{"n":1,"z":3,"w":3},"c":1}
        seq: [{id: a, type: p, repeat: expr, repeat-expr: 2}, {id: c, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 0 or w == 3}], instances: {w: {pos: _io.pos, type: u1}}}} => 01 03 00 04 06 07 => {"a":[{"n":1,"z":3,"w":3},{"n":0,"z":4,"w":7}],"c":6}
        seq: [{id: n, type: u1}, {id: z, size: 'n == 0 ? 1 : w'}, {id: y, type: u1}], instances: {w: {pos: _io.pos, type: u1}} => 00 02 03 04 => {"n":0,"z":"02","y":3,"w":4}
        => 01 02 03 04 05 => {"n":1,"z":"0203","y":4,"w":2}
        "#,
    );
}

#[test]
fn so_is_one_whose_place_or_condition_says_so_through_another() {
    // What it asks for is read where it is, unless something asked for that before.
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 0 or w == 3}, {id: x, type: u1, if: k == 7}, {id: t, type: u1}], instances: {k: {pos: _io.pos, type: u1}, w: {pos: k, type: u1}} => 00 07 01 03 04 05 => {"n":0,"z":7,"t":1,"k":1,"w":7}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 0 or w == 3}, {id: x, type: u1, if: k == 3}, {id: t, type: u1}], instances: {k: {pos: _io.pos, type: u1}, w: {pos: k, type: u1}} => 01 03 01 03 04 05 => {"n":1,"z":3,"x":1,"t":3,"k":3,"w":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 0 or w == 3}, {id: x, type: u1}, {id: t, type: u1}], instances: {k: {pos: _io.pos, type: u1}, w: {pos: _io.pos, type: u1, if: k == 1}} => 00 03 01 04 01 05 => {"n":0,"z":3,"x":1,"t":4,"k":1,"w":1}
        => 00 03 01 04 05 01 => {"n":0,"z":3,"x":1,"t":4,"k":5}
        seq: [{id: g, type: p, size: 9}, {id: z, type: u1, if: g.i > 1}], types: {p: {seq: [{id: q, type: u1}, {id: f, type: u1, if: q == 0 or k < 0}], instances: {k: {pos: i, type: u1}, i: {pos: _io.pos, type: u1}}}} => 02 02 02 03 00 04 03 03 02 03 02 => {"g":{"q":2,"k":2,"i":2},"z":3}
        => 00 02 00 03 00 04 03 03 02 03 02 => {"g":{"q":0,"f":2,"k":0,"i":0}}
        seq: [{id: n, type: u1}, {id: z, size: 1, if: n == 1 and w == 2}, {id: y, type: u1}], instances: {k: {pos: 2, type: u1, if: n == 2 and w == 3}, w: {pos: _io.pos, type: u1}} => 02 02 03 04 05 06 07 08 => {"n":2,"y":2,"k":3,"w":3}
        => 03 02 03 04 05 06 07 08 => {"n":3,"y":2,"w":3}
        => 01 02 03 04 05 06 07 08 => {"n":1,"z":"02","y":3,"w":2}
        seq: [{id: a, type: p}, {id: c, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 0 or w == 3}], instances: {w: {pos: _io.pos, type: u1, if: n < 9}}}} => 00 03 01 03 04 05 => {"a":{"n":0,"z":3,"w":3},"c":1}
        => 09 03 01 03 04 05 => {"a":{"n":9},"c":3}
        "#,
    );
}

#[test]
fn what_one_asks_for_is_read_with_it_alone() {
    // One whose condition says no asks for nothing. One whose place was found in
    // any case is the same from there on, whether it was read before or not.
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 7 and (k == 1 or w == 1)}, {id: y, type: u1, if: w == 3 or k == 4}, {id: t, type: u1}], instances: {k: {pos: _io.pos, type: u1}, w: {pos: k, type: u1, if: n == 1}} => 00 04 01 03 04 05 06 => {"n":0,"y":4,"t":1,"k":4}
        => 01 03 01 03 04 05 06 => {"n":1,"y":3,"t":1,"k":3,"w":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 0 or w == 3}, {id: x, type: u1, if: k == 7}, {id: t, type: u1, repeat: until, repeat-until: _ == 4 or w == 3}], instances: {k: {pos: _io.pos, type: u1}, w: {pos: k, type: u1}} => 00 02 01 03 04 05 06 => {"n":0,"z":2,"t":[1,3,4],"k":1,"w":2}
        => 01 03 01 03 04 05 06 => {"n":1,"z":3,"t":[1],"k":3,"w":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 0 or w == 3}, {id: x, type: u1, if: k == 7}, {id: t, type: i}], instances: {k: {pos: _io.pos, type: u1}, w: {pos: k, type: u1}}, types: {i: {seq: [{id: v, type: u1}, {id: u, type: u1, if: v == 2 and _parent.w == 3}]}} => 00 02 01 03 04 05 06 => {"n":0,"z":2,"t":{"v":1},"k":1,"w":2}
        => 01 03 02 03 04 05 06 => {"n":1,"z":3,"t":{"v":2,"u":3},"k":3,"w":3}
        "#,
    );
}

#[test]
fn a_computed_one_that_it_names_is_worked_out_where_it_is_first_asked_for() {
    // Its condition and what checks it ask for that where it is itself read.
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n > 2 and w > 1}, {id: y, type: u1}], instances: {w: {pos: 4, type: u1, if: k > 0}, k: {value: _io.pos}, i: {pos: k, type: u1}} => 02 03 02 00 04 01 => {"n":2,"y":3,"w":4,"i":2}
        => 03 03 02 00 04 01 => {"n":3,"z":3,"y":2,"w":4,"i":3}
        => 03 03 02 00 02 01 => {"n":3,"z":3,"y":2,"w":2,"i":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n > 2 and w > 1}, {id: y, type: u1}, {id: x, type: u1, if: w > 2}], instances: {w: {pos: 4, type: u1, if: j > 1}, k: {value: _io.pos}, j: {value: k + 1}, i: {pos: k, type: u1}} => 02 03 02 00 04 01 05 06 => {"n":2,"y":3,"x":2,"w":4,"i":2}
        => 03 03 02 00 04 01 05 06 => {"n":3,"z":3,"y":2,"x":0,"w":4,"i":3}
        => 03 03 02 00 02 01 05 06 => {"n":3,"z":3,"y":2,"w":2,"i":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n > 2 and w > 1}, {id: y, type: u1}, {id: x, type: u1, if: w > 2}], instances: {w: {pos: 4, type: u1, valid: {expr: k < 9}}, k: {value: _io.pos}, i: {pos: k, type: u1}} => 02 03 02 00 04 01 05 06 => {"n":2,"y":3,"x":2,"w":4,"i":1}
        => 03 03 02 00 04 01 05 06 => {"n":3,"z":3,"y":2,"x":0,"w":4,"i":1}
        => 03 03 02 00 02 01 05 06 => {"n":3,"z":3,"y":2,"w":2,"i":1}
        seq: [{id: a, type: p, size: 5}, {id: b, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: n > 2 and w > 1}, {id: y, type: u1}], instances: {w: {pos: 4, type: u1, if: k > 0}, k: {value: _io.pos}, i: {pos: k, type: u1}}}} => 02 03 02 00 04 01 => {"a":{"n":2,"y":3,"w":4,"i":2},"b":1}
        => 03 03 02 00 04 01 => {"a":{"n":3,"z":3,"y":2,"w":4,"i":3},"b":1}
        => 03 03 02 00 02 01 => {"a":{"n":3,"z":3,"y":2,"w":2,"i":3},"b":1}
        "#,
    );
}

#[test]
fn a_field_that_is_begun_may_ask_too() {
    // It stands past the bytes by then, and is no part of the field.
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: x, type: u1, valid: {expr: x == 3 or x == r}}, {id: d, type: u1}], instances: {r: {pos: _io.pos, type: u1}} => 00 03 02 03 04 => {"a":0,"x":3,"d":2,"r":3}
        => 00 02 02 03 04 => {"a":0,"x":2,"d":2,"r":2}
        => 00 02 03 03 04 => no match
        seq: [{id: a, type: u1}, {id: b, type: u1, if: a == 0 or r == 1, valid: {expr: r == 2}}, {id: d, type: u1}], instances: {r: {pos: _io.pos, type: u1}} => 00 03 02 03 04 05 => {"a":0,"b":3,"d":2,"r":2}
        => 01 01 02 03 04 05 => no match
        => 01 03 02 03 04 05 => {"a":1,"d":3,"r":3}
        "#,
    );
}

#[test]
fn the_first_round_asks_for_all() {
    // Where there is no round nothing is asked for.
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: b, size: r, repeat: expr, repeat-expr: a}, {id: c, type: u1}], instances: {r: {pos: _io.pos, type: u1}} => 00 01 02 03 04 05 06 07 08 => {"a":0,"b":[],"c":1,"r":2}
        => 02 01 02 03 04 05 06 07 08 => {"a":2,"b":["01","02"],"c":3,"r":1}
        seq: [{id: a, type: u1}, {id: b, size: r, repeat: expr, repeat-expr: a, if: a < 2}, {id: c, type: u1}, {id: d, type: u1, if: r == 2}, {id: e, type: u1}], instances: {r: {pos: _io.pos, type: u1}} => 00 01 02 03 04 05 06 07 08 => {"a":0,"b":[],"c":1,"d":2,"e":3,"r":2}
        => 01 01 02 03 04 05 06 07 08 => {"a":1,"b":["01"],"c":2,"e":3,"r":1}
        => 02 01 02 03 04 05 06 07 08 => {"a":2,"c":1,"d":2,"e":3,"r":2}
        seq: [{id: a, type: u1}, {id: b, size: r, repeat: until, repeat-until: _io.pos > r + 2, if: a < 2}, {id: c, type: u1}, {id: d, type: u1, if: r == 2}, {id: e, type: u1}], instances: {r: {pos: _io.pos, type: u1}} => 00 01 02 03 04 05 06 07 08 => {"a":0,"b":["01","02","03"],"c":4,"e":5,"r":1}
        => 02 01 02 03 04 05 06 07 08 => {"a":2,"c":1,"d":2,"e":3,"r":2}
        seq: [{id: a, type: u1}, {id: b, size: r, repeat: eos, if: a < 2}], instances: {r: {pos: '_io.eof ? 0 : _io.pos', type: u1}} => 00 01 02 03 04 => {"a":0,"b":["01","02","03","04"],"r":1}
        => 01 => {"a":1,"b":[],"r":1}
        seq: [{id: a, type: u1}, {id: b, type: i, repeat: expr, repeat-expr: 'a == 1 ? r : 2'}, {id: c, type: u1}], instances: {r: {pos: _io.pos, type: u1}}, types: {i: {seq: [{id: d, size: _parent.r}]}} => 00 02 02 03 04 05 06 07 08 => {"a":0,"b":[{"d":"0202"},{"d":"0304"}],"c":5,"r":2}
        seq: [{id: a, type: u1}, {id: b, type: i, repeat: expr, repeat-expr: 'a == 1 ? r : 0'}, {id: c, type: u1}], instances: {r: {pos: _io.pos, type: u1}}, types: {i: {seq: [{id: d, size: _parent.r}]}} => 00 03 02 03 04 05 06 07 08 => {"a":0,"b":[],"c":3,"r":2}
        "#,
    );
}

#[test]
fn what_a_structure_is_handed_is_asked_for_where_that_uses_it_in_any_case() {
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: b, type: i, if: a == 0 or r == 1}, {id: c, type: u1}], instances: {r: {pos: _io.pos, type: u1}}, types: {i: {seq: [{id: d, size: _parent.r}]}} => 00 02 02 03 04 05 06 07 08 => {"a":0,"b":{"d":"0202"},"c":3,"r":2}
        => 03 03 02 03 04 05 06 07 08 => {"a":3,"c":3,"r":3}
        seq: [{id: a, type: u1}, {id: b, type: i, if: r == 3 or a == 0}, {id: c, type: u1, if: a == 2 or r == 3}, {id: e, type: u1}], instances: {r: {pos: _io.pos, type: u1}}, types: {i: {seq: [{id: d, type: u1}, {id: e, type: u1, if: _parent.r == 3}]}} => 00 02 02 03 04 05 06 07 08 => {"a":0,"b":{"d":2},"e":2,"r":2}
        "#,
    );
}

#[test]
fn a_type_of_either_byte_order_reads_it_in_the_one_it_has() {
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: p, type: q}, {id: y, type: u1, if: p.w == 2}, {id: x, type: u1}], types: {q: {meta: {endian: {switch-on: _root.n, cases: {1: le, 2: be}}}, seq: [{id: a, type: u1}, {id: z, type: u2, if: a == 1 and w == 2}], instances: {w: {pos: _io.pos, type: u2}}}} => 01 01 02 00 03 04 05 06 => {"n":1,"p":{"a":1,"z":2,"w":2},"y":3,"x":4}
        => 02 01 02 00 03 04 05 06 => {"n":2,"p":{"a":1,"w":512},"x":2}
        => 02 02 00 02 03 04 05 06 => {"n":2,"p":{"a":2,"w":2},"y":0,"x":2}
        "#,
    );
}

#[test]
fn the_size_of_a_type_asks_before_what_it_is_handed() {
    // Its bytes are found first, and what it is handed is worked out past
    // them: what both ask for is what it is where the bytes start.
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: z, type: pa(w), size: w + 1}], instances: {w: {value: _io.pos}}, types: {pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":{"v":"02"},"w":1}
        seq: [{id: n, type: u1}, {id: z, type: pa(w), size: w * 2}, {id: y, size: w}], instances: {w: {value: _io.pos}}, types: {pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":{"v":"02"},"y":"04","w":1}
        seq: [{id: n, type: u1}, {id: z, type: pa(w), size: v}], instances: {w: {value: _io.pos}, v: {value: w + 1}}, types: {pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":{"v":"02"},"w":1,"v":2}
        seq: [{id: n, type: u1}, {id: z, type: pa(v), size: w + 1}], instances: {w: {value: _io.pos}, v: {value: w}}, types: {pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":{"v":"02"},"w":1,"v":1}
        seq: [{id: n, type: u1}, {id: z, type: pa(v), size: w + 1}], instances: {w: {value: _io.pos}, v: {value: _io.pos - 2}}, types: {pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":{"v":"02"},"w":1,"v":1}
        seq: [{id: n, type: u1}, {id: z, type: pb, size: w + 1}], instances: {w: {value: _io.pos}}, types: {pb: {seq: [{id: v, size: _parent.w}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":{"v":"02"},"w":1}
        seq: [{id: n, type: u1}, {id: z, type: pa(w), size: w + 1, if: n == 4}], instances: {w: {value: _io.pos}}, types: {pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":{"v":"02"},"w":1}
        seq: [{id: n, type: u1}, {id: z, type: pa(w), size: w + 1, if: n == 4}, {id: y, size: w}], instances: {w: {value: _io.pos}}, types: {pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":{"v":"02"},"y":"04","w":1}
        seq: [{id: n, type: u1}, {id: z, type: pa(w), size: w + 1, if: n == 5}, {id: y, size: w}], instances: {w: {value: _io.pos}}, types: {pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"y":"02","w":1}
        seq: [{id: n, type: u1}, {id: z, type: pc(w), size: w + 1, repeat: expr, repeat-expr: 2}], instances: {w: {value: _io.pos}}, types: {pc: {params: [{id: p, type: u4}], seq: [{id: v, type: u1, if: p == 2}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":[{},{}],"w":1}
        seq: [{id: n, type: u1}, {id: z, type: pc(w), size: 2, repeat: expr, repeat-expr: w}], instances: {w: {value: _io.pos}}, types: {pc: {params: [{id: p, type: u4}], seq: [{id: v, type: u1, if: p == 2}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":[{}],"w":1}
        seq: [{id: n, type: u1}, {id: z, size: w + 1, type: {switch-on: n, cases: {4: pa(w), 5: pc(w)}}}], instances: {w: {value: _io.pos}}, types: {pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}, pc: {params: [{id: p, type: u4}], seq: [{id: v, type: u1, if: p == 2}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":{"v":"02"},"w":1}
        seq: [{id: n, type: u1}, {id: z, type: pa(k), size: k}], instances: {k: {pos: _io.pos, type: u1}}, types: {pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":{"v":"0203"},"k":2}
        seq: [{id: n, type: u1}, {id: z, type: pa(k), size: k + 1}, {id: y, size: k}], instances: {k: {pos: _io.pos, type: u1}}, types: {pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":{"v":"0203"},"y":"0506","k":2}
        seq: [{id: n, type: u1}, {id: z, type: pa(_io.pos - 2), size: w + 1}], instances: {w: {value: _io.pos}}, types: {pa: {params: [{id: p, type: u4}], seq: [{id: v, size: p}]}} => 04 02 03 04 05 06 07 08 => {"n":4,"z":{"v":"02"},"w":1}
        seq: [{id: n, type: u1}, {id: z, type: pb, size: k + 1, if: n < 5}, {id: x, type: u1}], instances: {v: {value: _io.pos % 3 + 1}, k: {pos: _io.pos + 1, type: u1}}, types: {pb: {seq: [{id: q, type: u1, if: _parent.v > 1}]}} => 04 02 02 03 01 01 04 => {"n":4,"z":{"q":2},"x":1,"v":2,"k":2}
        seq: [{id: n, type: u1}, {id: x, type: u1, if: n == 4 and k == 2}, {id: z, type: pb, size: k + 1}], instances: {v: {value: _io.pos % 3 + 1}, k: {pos: _io.pos, type: u1}}, types: {pb: {seq: [{id: q, type: u1, if: _parent.v > 1}]}} => 04 02 02 03 01 01 04 => {"n":4,"x":2,"z":{"q":2},"v":3,"k":2}
        "#,
    );
}

#[test]
fn the_size_of_a_type_asks_first_for_strings_and_lists_too() {
    // A string and a list that are worked out, or read, are once as well.
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: z, type: pa(k), size: k.length}, {id: y, size: k.to_i}], instances: {k: {value: _io.pos.to_s}}, types: {pa: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":{"v":"02"},"y":"61","k":"1"}
        seq: [{id: n, type: u1}, {id: z, type: pa(k), size: k.length + 1}, {id: y, size: k.to_i}], instances: {k: {value: _io.pos.to_s}}, types: {pa: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":{"v":"02"},"y":"62","k":"1"}
        seq: [{id: n, type: u1}, {id: z, type: pa(k), size: k.to_i}, {id: y, size: k.to_i}], instances: {k: {value: _io.pos.to_s}}, types: {pa: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":{"v":"02"},"y":"61","k":"1"}
        seq: [{id: n, type: u1}, {id: z, type: "pd(w, k)", size: k.length + w}, {id: y, size: "k.to_i + w"}], instances: {k: {value: _io.pos.to_s}, w: {value: _io.pos}}, types: {pd: {params: [{id: p, type: u4}, {id: q, type: str}], seq: [{id: v, size: "q.length + p - 1"}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":{"v":"02"},"y":"6263","k":"1","w":1}
        seq: [{id: n, type: u1}, {id: z, type: "pd(w, k)", size: w + 1}, {id: y, size: "k.to_i"}], instances: {k: {value: _io.pos.to_s}, w: {value: _io.pos}}, types: {pd: {params: [{id: p, type: u4}, {id: q, type: str}], seq: [{id: v, size: "q.length + p - 1"}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":{"v":"02"},"y":"626364","k":"3","w":1}
        seq: [{id: n, type: u1}, {id: z, type: pa(k), size: w + 1}, {id: y, size: "k.to_i"}], instances: {k: {value: _io.pos.to_s}, w: {value: k.length}}, types: {pa: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":{"v":"02"},"y":"62","k":"1","w":1}
        seq: [{id: n, type: u1}, {id: z, type: pa(k), size: w + 1}, {id: y, size: "k.to_i"}], instances: {k: {value: w.to_s}, w: {value: _io.pos}}, types: {pa: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":{"v":"02"},"y":"62","k":"1","w":1}
        seq: [{id: n, type: u1}, {id: z, type: pa(k), size: k.length}, {id: y, size: k.length}], instances: {k: {pos: _io.pos, type: str, encoding: ASCII, size: 2}}, types: {pa: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":{"v":"0261"},"y":"6263","k":"\u0002a"}
        seq: [{id: n, type: u1}, {id: z, type: pa(k), size: k.length + 1}, {id: y, size: k.length}], instances: {k: {pos: _io.pos, type: str, encoding: ASCII, size: 2}}, types: {pa: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":{"v":"0261"},"y":"6364","k":"\u0002a"}
        seq: [{id: n, type: u1}, {id: z, type: pb(l), size: "l[0] + 1"}, {id: y, size: "l[1]"}], instances: {l: {value: "[_io.pos, _io.pos + 1]"}}, types: {pb: {params: [{id: p, type: "u1[]"}], seq: [{id: v, size: p.first}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":{"v":"02"},"y":"6263","l":[1,2]}
        seq: [{id: n, type: u1}, {id: z, type: pb(l), size: "l.first + 1"}, {id: y, size: "l.last"}], instances: {l: {pos: _io.pos, type: u1, repeat: expr, repeat-expr: 1}}, types: {pb: {params: [{id: p, type: "u1[]"}], seq: [{id: v, size: p.first}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":{"v":"0261"},"y":"6364","l":[2]}
        seq: [{id: n, type: u1}, {id: z, type: pa(k), size: k.length, if: n == 4}, {id: y, size: k.to_i}], instances: {k: {value: _io.pos.to_s}}, types: {pa: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":{"v":"02"},"y":"61","k":"1"}
        seq: [{id: n, type: u1}, {id: z, type: pa(k), size: k.length, if: n == 5}, {id: y, size: k.to_i}], instances: {k: {value: _io.pos.to_s}}, types: {pa: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"y":"02","k":"1"}
        seq: [{id: n, type: u1}, {id: z, type: pa(k), size: k.to_i, repeat: expr, repeat-expr: 2}, {id: y, size: k.to_i}], instances: {k: {value: _io.pos.to_s}}, types: {pa: {params: [{id: p, type: str}], seq: [{id: v, size: p.length}]}} => 04 02 61 62 63 64 65 66 67 68 69 6a 6b 6c 6d 6e 6f => {"n":4,"z":[{"v":"02"},{"v":"61"}],"y":"62","k":"1"}
        seq: [{id: n, type: u1}, {id: z, type: pe(s), size: s.a + 1}, {id: y, size: s.a}], instances: {s: {pos: _io.pos, type: q}}, types: {pe: {params: [{id: p, type: q}], seq: [{id: v, size: p.a}]}, q: {seq: [{id: a, type: u1}]}} => 04 02 61 62 63 64 65 => {"n":4,"z":{"v":"0261"},"y":"6364","s":{"a":2}}
        "#,
    );
}

#[test]
fn what_the_bytes_of_one_ask_for_is_what_was_asked_before() {
    // `w` asks for `k` from its own bytes once everything is read, and is
    // written where `z` may ask for it: what is known of `k` by then is kept.
    reads(
        r#"
        seq: [{id: g, type: p, size: 6}, {id: b, type: u1, if: g.k > 0}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: k > 0 and w > 0}], instances: {w: {pos: 0, type: u1, valid: {expr: k < 9}}, k: {pos: _io.pos, type: u1}}}} => 03 03 02 01 04 02 03 03 01 01 02 00 01 03 03 => {"g":{"n":3,"z":3,"w":3,"k":3},"b":3}
        seq: [{id: g, type: p, size: 6}, {id: b, type: u1, if: g.k > 0}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: n > 2 and w > 0}], instances: {w: {pos: 0, type: u1, if: k < 9}, k: {pos: _io.pos, type: u1}}}} => 03 03 02 01 04 02 03 03 01 01 02 00 01 03 03 => {"g":{"n":3,"z":3,"w":3,"k":3},"b":3}
        => 02 03 02 01 04 02 03 03 01 01 02 00 01 03 03 => {"g":{"n":2,"w":2,"k":3},"b":3}
        seq: [{id: g, type: p, size: 6}, {id: b, type: u1, if: g.n > 0}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: n > 2 and w > 0}], instances: {w: {pos: 0, type: u1, valid: {expr: k < 9}}, k: {pos: _io.pos, type: u1}}}} => 02 03 02 01 04 02 03 03 01 01 02 00 01 03 03 => {"g":{"n":2,"w":2,"k":3},"b":3}
        seq: [{id: g, type: p, size: 6}, {id: b, type: u1, if: g.k > 0}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: n > 2 and w > 0}, {id: y, type: u1, if: k > 0}], instances: {w: {pos: 0, type: u1, valid: {expr: k < 9}}, k: {pos: _io.pos, type: u1}}}} => 02 03 02 01 04 02 03 03 01 01 02 00 01 03 03 => {"g":{"n":2,"y":3,"w":2,"k":3},"b":3}
        "#,
    );
}
