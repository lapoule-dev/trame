//! Where the stream of another structure stands, asked through its name. The
//! values are those of Kaitai's reader in Python, but that it reads a member
//! of any type of a choice as one of the type it was read as: here it is no
//! match where another type was read.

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
fn one_type_of_a_choice_with_no_bytes_of_its_own_has_the_stream_around() {
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {1: one, 2: two}}}, {id: y, size: x.as<one>._io.pos}], types: {one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u1}]}} => 01 02 03 04 05 => {"n":1,"x":{"a":2},"y":"0304"}
        => 02 02 03 04 05 => no match
        => 03 02 03 04 05 => no match
        seq: [{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {1: one, 2: two}}}, {id: y, type: u1, if: n == 1 and x.as<one>._io.pos == 2}], types: {one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u1}]}} => 01 02 03 04 05 => {"n":1,"x":{"a":2},"y":3}
        => 02 02 03 04 05 => {"n":2,"x":{"b":2}}
        => 03 02 03 04 05 => {"n":3}
        seq: [{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {1: one, 2: two}}}, {id: m, type: u1}, {id: y, type: u1, if: x.as<one>._io.pos == 3}], types: {one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u1}]}} => 01 02 03 04 05 => {"n":1,"x":{"a":2},"m":3,"y":4}
        seq: [{id: n, type: u1}, {id: w, type: wrap, size: 3}, {id: y, size: w.x.as<one>._io.pos}], types: {wrap: {seq: [{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {1: one, 2: two}}}]}, one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u1}]}} => 01 01 02 03 04 05 => {"n":1,"w":{"n":1,"x":{"a":2}},"y":"0405"}
        => 01 02 02 03 04 05 => no match
        seq: [{id: n, type: u1}, {id: w, type: wrap}, {id: y, size: w.x.as<one>._io.pos}], types: {wrap: {seq: [{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {1: one, 2: two}}}]}, one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u1}]}} => 01 01 02 03 04 05 => {"n":1,"w":{"n":1,"x":{"a":2}},"y":"030405"}
        => 01 02 02 03 04 05 => no match
        seq: [{id: n, type: u1}, {id: x, type: {switch-on: n, cases: {1: one, 2: two}}}, {id: y, type: u1}], instances: {i: {pos: x.as<one>._io.pos, type: u1}}, types: {one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u1}]}} => 01 02 03 04 05 => {"n":1,"x":{"a":2},"y":3,"i":4}
        => 02 02 03 04 05 => {"n":2,"x":{"b":2},"y":3}
        seq: [{id: n, type: u1}, {id: x, if: n != 3, type: {switch-on: n, cases: {1: one, 2: two}}}, {id: y, size: 'x.as<one>._io.eof ? 0 : 1'}], types: {one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u1}]}} => 01 02 03 04 05 => {"n":1,"x":{"a":2},"y":"03"}
        => 03 02 03 04 05 => no match
        => 01 02 => {"n":1,"x":{"a":2},"y":""}
        "#,
    );
}

#[test]
fn that_of_an_instance_read_in_another_stream_is_where_that_one_stands() {
    // At a place of the stream it names, it leaves it where it was. What
    // cannot be read there has no stream to ask.
    reads(
        r#"
        seq: [{id: x, type: p, size: 3}, {id: z, size: x.w._io.pos}], types: {p: {seq: [{id: a, size: 2, type: sub}], instances: {w: {io: a._io, pos: 0, type: sub}}}, sub: {seq: [{id: q, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"x":{"a":{"q":1},"w":{"q":1}},"z":"04"}
        seq: [{id: x, type: p}, {id: z, size: 'x.w._io.eof ? 2 : 1'}], types: {p: {seq: [{id: a, size: 2, type: sub}], instances: {w: {io: a._io, pos: 0, type: sub}}}, sub: {seq: [{id: q, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"x":{"a":{"q":1},"w":{"q":1}},"z":"03"}
        seq: [{id: y, type: b}, {id: z, size: y.x.w._io.pos}], types: {b: {seq: [{id: x, type: p}]}, p: {seq: [{id: a, size: 2, type: sub}], instances: {w: {io: a._io, pos: 0, type: sub}}}, sub: {seq: [{id: q, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"y":{"x":{"a":{"q":1},"w":{"q":1}}},"z":"03"}
        seq: [{id: a, size: 2, type: sub}, {id: z, size: w._io.pos}], instances: {w: {io: a._io, pos: 1, type: sub}, k: {pos: w._io.pos + 3, type: u1}}, types: {sub: {seq: [{id: q, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"a":{"q":1},"z":"03","w":{"q":2},"k":5}
        seq: [{id: a, size: 2, type: sub}, {id: z, size: w._io.pos}], instances: {w: {io: a._io, pos: 2, type: sub}}, types: {sub: {seq: [{id: q, type: u1}]}} => 01 02 03 04 05 06 07 08 => no match
        seq: [{id: a, size: 2, type: sub}, {id: z, type: k(w)}, {id: y, type: k(w)}], instances: {w: {io: a._io, pos: 0, type: sub}}, types: {k: {params: [{id: p, type: sub}], seq: [{id: v, size: p._io.pos + 1}]}, sub: {seq: [{id: q, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"a":{"q":1},"z":{"v":"0304"},"y":{"v":"0506"},"w":{"q":1}}
        "#,
    );
}

#[test]
fn asking_where_the_stream_of_an_instance_stands_is_asking_for_it() {
    // Its place is that of when it was first asked for.
    reads(
        r#"
        seq: [{id: x, type: p}, {id: z0, type: u1, if: x.w._io.pos > 1}, {id: z1, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {w: {pos: _io.pos % 2, type: two, size: 2}}}, two: {seq: [{id: q, type: u1}, {id: r, type: u1}]}} => 04 03 02 03 01 01 04 04 => {"x":{"q":4,"w":{"q":3,"r":2}},"z0":3,"z1":2}
        seq: [{id: x, type: p}, {id: z0, type: u1, if: x.w._io.eof}, {id: z1, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {w: {pos: _io.pos % 2, type: two, size: 2}}}, two: {seq: [{id: q, type: u1}, {id: r, type: u1}]}} => 04 03 02 03 01 01 04 04 => {"x":{"q":4,"w":{"q":3,"r":2}},"z0":3,"z1":2}
        seq: [{id: x, type: p}, {id: z0, type: u1, if: x.v > 1}, {id: z1, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {w: {pos: _io.pos % 2, type: two, size: 2}, v: {value: w._io.pos}}}, two: {seq: [{id: q, type: u1}, {id: r, type: u1}]}} => 04 03 02 03 01 01 04 04 => {"x":{"q":4,"w":{"q":3,"r":2},"v":2},"z0":3,"z1":2}
        seq: [{id: x, type: p}, {id: z0, type: u1, if: x.k > 1}, {id: z1, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {w: {pos: _io.pos % 2, type: two, size: 2}, k: {pos: w._io.pos, type: u1}}}, two: {seq: [{id: q, type: u1}, {id: r, type: u1}]}} => 04 03 02 03 01 01 04 04 => {"x":{"q":4,"w":{"q":3,"r":2},"k":2},"z0":3,"z1":2}
        "#,
    );
}

#[test]
fn what_is_read_again_in_another_stream_knows_how_long_its_own_is() {
    // What the element is read with is worked out as it is where the array is
    // read: how long the stream of the type is does not change.
    reads(
        r#"
        seq: [{id: b, size: 2, type: one}, {id: z, type: u1, if: 'l[1].v == 2'}, {id: y, type: u1}], instances: {l: {io: b._io, pos: 0, type: 'r(_io.size)', repeat: expr, repeat-expr: 2}}, types: {r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k == 8}]}, one: {seq: [{id: v, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"b":{"v":1},"z":3,"y":4,"l":[{"v":1},{"v":2}]}
        seq: [{id: b, size: 2, type: one}, {id: z, type: u1, if: 'l[1].v == 3'}, {id: y, type: u1}], instances: {l: {io: b._io, pos: 0, type: 'r(_io.size)', repeat: expr, repeat-expr: 2}}, types: {r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k == 8}]}, one: {seq: [{id: v, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"b":{"v":1},"y":3,"l":[{"v":1},{"v":2}]}
        seq: [{id: b, size: 2, type: one}, {id: z, type: u1, if: 'l.last.v == 2 and l[0].v == 1'}, {id: y, type: u1}], instances: {l: {io: b._io, pos: 0, type: 'r(_io.size * 2)', repeat: expr, repeat-expr: 2}}, types: {r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k == 16}]}, one: {seq: [{id: v, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"b":{"v":1},"z":3,"y":4,"l":[{"v":1},{"v":2}]}
        seq: [{id: b, size: 2, type: one}, {id: z, type: u1, if: 'l[1].v == 2'}, {id: y, type: u1}], instances: {l: {io: b._io, pos: 0, type: 'one', repeat: expr, repeat-expr: 2, size: _io.size - 7}}, types: {r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k == 8}]}, one: {seq: [{id: v, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"b":{"v":1},"z":3,"y":4,"l":[{"v":1},{"v":2}]}
        seq: [{id: b, size: 2, type: one}, {id: z, type: u1, if: 'l[1] == 2'}, {id: y, type: u1}], instances: {l: {io: b._io, pos: 0, type: 'u1', repeat: expr, repeat-expr: 2, if: _io.size == 8}}, types: {r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k == 8}]}, one: {seq: [{id: v, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"b":{"v":1},"z":3,"y":4,"l":[1,2]}
        seq: [{id: x, type: p, size: 4}, {id: z, type: u1, if: 'x.l[1].v == 2'}], types: {p: {seq: [{id: b, size: 2, type: one}], instances: {l: {io: b._io, pos: 0, type: 'r(_io.size)', repeat: expr, repeat-expr: 2}}}, r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k == 4}]}, one: {seq: [{id: v, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"x":{"b":{"v":1},"l":[{"v":1},{"v":2}]},"z":5}
        seq: [{id: x, type: p}, {id: z, type: u1, if: 'x.l[1].v == 2'}], types: {p: {seq: [{id: b, size: 2, type: one}], instances: {l: {io: b._io, pos: 0, type: 'r(_io.size)', repeat: expr, repeat-expr: 2}}}, r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k == 8}]}, one: {seq: [{id: v, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"x":{"b":{"v":1},"l":[{"v":1},{"v":2}]},"z":3}
        seq: [{id: x, type: p, size: 4}, {id: z, type: u1, if: 'x.l[1].v == 2'}], types: {p: {seq: [{id: b, size: 2, type: one}, {id: c, type: u1, if: 'l[1].v == 2'}], instances: {l: {io: b._io, pos: 0, type: 'r(_io.size)', repeat: expr, repeat-expr: 2}}}, r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k == 4}]}, one: {seq: [{id: v, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"x":{"b":{"v":1},"c":3,"l":[{"v":1},{"v":2}]},"z":5}
        seq: [{id: b, size: 2, type: one}, {id: z, type: u1, if: 'l[1].v == 2'}, {id: y, type: u1}], instances: {l: {pos: 0, type: 'r(_io.size)', repeat: expr, repeat-expr: 2}}, types: {r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k == 8}]}, one: {seq: [{id: v, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"b":{"v":1},"z":3,"y":4,"l":[{"v":1},{"v":2}]}
        seq: [{id: n, type: u1}, {id: x, type: p, size: 4}, {id: z, type: u1, if: 'x.l[n].v == 3'}], types: {p: {seq: [{id: b, size: 2, type: one}], instances: {l: {io: b._io, pos: 0, type: 'r(_io.size)', repeat: expr, repeat-expr: 2}}}, r: {params: [{id: k, type: u4}], seq: [{id: v, type: u1, if: k == 4}]}, one: {seq: [{id: v, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"n":1,"x":{"b":{"v":2},"l":[{"v":2},{"v":3}]},"z":6}
        "#,
    );
}
