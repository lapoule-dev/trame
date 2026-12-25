//! Instances with no position of a structure whose last field is another that
//! has some: they start where the last of those ended. The values are those
//! of Kaitai's reader in Python.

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
fn they_start_where_those_of_the_last_field_ended() {
    // Those of the structure that is read last are asked for before those
    // of what holds it, through any number of them.
    reads(
        r#"
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {instances: {v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"v":1},"w":2}
        seq: [{id: x, type: p}], instances: {w: {type: u1}, u: {type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: u2be}, k: {pos: 0, type: u1}, s: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"v":515,"k":1,"s":4},"w":5,"u":6}
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {seq: [{id: r, type: r}], instances: {v: {type: u1}}}, r: {seq: [{id: a, type: u1}], instances: {i: {type: u1}, j: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"r":{"a":1,"i":2,"j":3},"v":4},"w":5}
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {seq: [{id: r, type: r}]}, r: {seq: [{id: a, type: u1}], instances: {i: {type: u1}, j: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"r":{"a":1,"i":2,"j":3}},"w":4}
        seq: [{id: x, type: p, size: 3}], instances: {w: {type: u1}}, types: {p: {instances: {v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"v":1},"w":4}
        seq: [{id: x, type: p}], instances: {k: {pos: x.v, type: u1}, w: {type: u1}}, types: {p: {instances: {v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"v":1},"k":2,"w":2}
        seq: [{id: x, type: p}], instances: {k: {pos: w, type: u1}, w: {type: u1}}, types: {p: {instances: {v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"v":1},"k":3,"w":2}
        seq: [{id: x, type: p}], instances: {w: {size: x.v}}, types: {p: {instances: {v: {type: u1}}}} => 02 02 03 04 05 06 07 08 => {"x":{"v":2},"w":"0203"}
        seq: [{id: x, type: p}], instances: {w: {type: q}, u: {type: u1}}, types: {p: {instances: {v: {type: u1}}}, q: {seq: [{id: a, type: u1}]}} => 02 02 03 04 05 06 07 08 => {"x":{"v":2},"w":{"a":2},"u":3}
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: strz, encoding: ASCII}}}} => 02 41 42 00 43 06 07 08 => {"x":{"a":2,"v":"AB"},"w":67}
        seq: [{id: x, type: p}], instances: {w: {size-eos: true}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {size-eos: true}}}} => 02 41 42 00 43 06 07 08 => {"x":{"a":2,"v":"41420043060708"},"w":""}
        seq: [{id: x, type: 'p(7)'}], instances: {w: {type: u1}}, types: {p: {params: [{id: k, type: u1}], instances: {v: {size: k - 5}}}} => 02 41 42 00 43 06 07 08 => {"x":{"v":"0241"},"w":66}
        seq: [{id: x, type: p}], instances: {w: {type: b3}, u: {type: u1}}, types: {p: {instances: {v: {type: u1}}}} => 01 A2 03 04 05 06 07 08 => {"x":{"v":1},"w":5,"u":3}
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {seq: [{id: a, type: b3}], instances: {v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":0,"v":2},"w":3}
        seq: [{id: x, type: p}], instances: {w: {io: _root._io, type: u1}}, types: {p: {instances: {v: {type: u1}}}} => 02 41 42 00 43 06 07 08 => {"x":{"v":2},"w":65}
        "#,
    );
}

#[test]
fn each_stream_goes_on_by_itself() {
    // Each of them goes on in its own stream, and another reader of the same
    // type that has nothing to read after it changes nothing.
    reads(
        r#"
        seq: [{id: l, type: h, size: 4, repeat: expr, repeat-expr: 2}], types: {h: {seq: [{id: x, type: p}], instances: {w: {type: u1}}}, p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"l":[{"x":{"a":1,"v":2},"w":3},{"x":{"a":5,"v":6},"w":7}]}
        seq: [{id: l, type: h, size: 4}, {id: m, type: h, size: 4}], types: {h: {seq: [{id: x, type: p}], instances: {w: {type: u1}}}, p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"l":{"x":{"a":1,"v":2},"w":3},"m":{"x":{"a":5,"v":6},"w":7}}
        seq: [{id: l, type: h, size: 4}, {id: m, type: h}], types: {h: {seq: [{id: x, type: p}], instances: {w: {type: u1}}}, p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"l":{"x":{"a":1,"v":2},"w":3},"m":{"x":{"a":5,"v":6},"w":7}}
        seq: [{id: n, type: u1}, {id: x, type: p}], instances: {w: {type: u1}, l: {pos: 0, type: p, size: 4, repeat: expr, repeat-expr: 2}}, types: {p: {seq: [{id: z, type: u1}], instances: {v: {type: u1}, u: {type: u1}}}} => 02 02 03 04 05 06 07 08 09 10 => {"n":2,"x":{"z":2,"v":3,"u":4},"w":5,"l":[{"z":2,"v":2,"u":3},{"z":5,"v":6,"u":7}]}
        seq: [{id: x, type: p}], instances: {k: {pos: 5, type: q, size: 1}, w: {type: u1}}, types: {p: {instances: {v: {type: u1}}}, q: {instances: {i: {type: u1}}}} => 02 02 03 04 05 06 07 08 => {"x":{"v":2},"k":{"i":6},"w":2}
        "#,
    );
}

#[test]
fn where_the_last_of_them_ended_is_what_the_file_says() {
    // One that is not there leaves the stream where it was, and one that a
    // field asks for is read by then.
    reads(
        r#"
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {instances: {v: {type: u1, if: _root._io.size == 3}}}} => 01 02 03 04 05 06 07 08 => {"x":{},"w":1}
        seq: [{id: x, type: p}], instances: {w: {type: u1, if: x.v == 1}, u: {type: u1}}, types: {p: {instances: {v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"v":1},"w":2,"u":3}
        => 02 02 03 04 05 06 07 08 => {"x":{"v":2},"u":2}
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {seq: [{id: z, type: u1, if: v == 1}], instances: {v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"z":2,"v":1},"w":3}
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {seq: [{id: z, type: u1, if: v == 1}], instances: {v: {type: u1}, u: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"z":2,"v":1,"u":3},"w":4}
        seq: [{id: a, type: u1, if: 'w > 3'}, {id: g, type: p1}], instances: {w: {type: u1}, u: {type: u1}}, types: {p1: {seq: [{id: e, type: u1}], instances: {v: {type: u2be, if: '_io.pos > 3'}}}} => 03 04 00 01 00 01 02 02 02 02 02 00 05 02 00 01 => {"g":{"e":4},"w":3,"u":0}
        seq: [{id: a, type: u1, if: 'w > 3'}, {id: g, type: p1}], instances: {w: {type: u1}, u: {type: u1}}, types: {p1: {seq: [{id: e, type: u1}], instances: {v: {type: u2be}}}} => 03 04 00 01 00 01 02 02 02 02 02 00 05 02 00 01 => {"g":{"e":4,"v":1},"w":3,"u":0}
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: u1, valid: 65}, u: {type: u1}}}} => 02 41 42 00 43 06 07 08 => {"x":{"a":2,"v":65,"u":66},"w":0}
        "#,
    );
}

#[test]
fn what_starts_where_one_that_fails_ends_is_left_out() {
    // It has no end: Kaitai goes on from wherever the stream was left.
    reads(
        r#"
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {instances: {v: {size: 9}}}} => 01 02 03 04 05 06 07 08 => {"x":{}}
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: u1, valid: 9}}}} => 02 41 42 00 43 06 07 08 => {"x":{"a":2}}
        => 02 09 42 00 43 06 07 08 => {"x":{"a":2,"v":9},"w":66}
        "#,
    );
}

#[test]
fn one_that_is_asked_for_before_its_turn_moves_what_follows() {
    // At the place of another, or by what is computed around: the stream is
    // put back in the first case, and goes on in the second.
    reads(
        r#"
        seq: [{id: x, type: p}], instances: {u: {type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {i: {pos: h % 4, type: u1}, h: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"i":3,"h":2},"u":2}
        seq: [{id: x, type: p}], instances: {u: {type: u1}}, types: {p: {seq: [{id: r, type: r}], instances: {i: {pos: h % 4, type: u1}, h: {type: u1}}}, r: {seq: [{id: a, type: u1}], instances: {j: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"r":{"a":1,"j":2},"i":4,"h":3},"u":3}
        seq: [{id: g, type: h}], instances: {i: {value: g.w}}, types: {h: {seq: [{id: x, type: p}], instances: {w: {type: u1}}}, p: {instances: {v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"g":{"x":{"v":1},"w":2},"i":2}
        seq: [{id: g, type: h}], instances: {i: {value: g.w}, u: {type: u1}}, types: {h: {seq: [{id: x, type: p}], instances: {w: {type: u1}}}, p: {instances: {v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"g":{"x":{"v":1},"w":2},"i":2,"u":3}
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {instances: {v: {type: u1, repeat: until, repeat-until: _io.pos == 3}}}} => 01 02 03 04 05 06 07 08 => {"x":{"v":[1,2,3]},"w":4}
        seq: [{id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}, x: {type: u1}}, types: {p: {instances: {i: {value: _parent.w % 4}, v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"g":{"i":2,"v":2},"w":2,"x":3}
        seq: [{id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}, x: {type: u1}}, types: {p: {instances: {i: {value: _parent.w % 4}, v: {type: u1}, u: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"g":{"i":2,"v":2,"u":3},"w":2,"x":4}
        seq: [{id: z, type: q}, {id: g, type: p}], instances: {w: {value: g.v}, x: {type: u1}}, types: {q: {seq: [{id: a, type: u1}], instances: {i: {value: _parent.w % 4}}}, p: {instances: {v: {type: u1}, u: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"z":{"a":1,"i":2},"g":{"v":2,"u":3},"w":2,"x":4}
        "#,
    );
}
