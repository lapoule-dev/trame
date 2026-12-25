//! Streams that a type is handed, asked where they stand: that of the
//! structure around goes on being read, and is where it is when the type asks.
//! The values are those of Kaitai's reader in Python.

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
fn the_stream_of_the_structure_around_is_where_it_is_when_it_is_asked_for() {
    // A type with bytes of its own is read once they are passed over.
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: z, type: pa(_io)}], types: {pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 1}, {id: w, type: u1, if: p.pos == 2}]}} => 01 02 03 => {"a":1,"z":{"v":2,"w":3}}
        seq: [{id: a, type: u1}, {id: z, type: pa(_io), size: 2}], types: {pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 3}, {id: w, type: u1, if: p.pos == 2}]}} => 01 02 03 => {"a":1,"z":{"v":2}}
        seq: [{id: a, type: u1}, {id: z, type: pa(_io), repeat: expr, repeat-expr: 3}], types: {pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos != 2}, {id: w, type: u2be, if: p.pos == 2}]}} => 01 02 03 04 05 06 07 => {"a":1,"z":[{"v":2,"w":772},{"v":5},{"v":6}]}
        seq: [{id: a, type: u1}, {id: z, type: {switch-on: a, cases: {1: pa(_io), 2: pb(_io)}}}], types: {pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 1}]}, pb: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: not p.eof}, {id: w, type: u1, if: not p.eof}]}} => 01 02 03 => {"a":1,"z":{"v":2}}
        => 02 02 03 => {"a":2,"z":{"v":2,"w":3}}
        => 02 02 => {"a":2,"z":{"v":2}}
        seq: [{id: a, type: u1}, {id: z, type: pa(_io)}, {id: b, size: 0}], types: {pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: 'p.eof ? false : p.pos + p.size == 4'}]}} => 01 02 03 => {"a":1,"z":{"v":2},"b":""}
        "#,
    );
}

#[test]
fn one_of_a_structure_further_above_is_that_one() {
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: z, type: b(_io)}], types: {b: {params: [{id: o, type: io}], seq: [{id: c, type: u1}, {id: z, type: pa(o)}]}, pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 2}]}} => 01 02 03 04 => {"a":1,"z":{"c":2,"z":{"v":3}}}
        seq: [{id: a, type: u1}, {id: z, type: b(_io), size: 3}], types: {b: {params: [{id: o, type: io}], seq: [{id: c, type: u1}, {id: z, type: pa(o)}]}, pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 4}]}} => 01 02 03 04 => {"a":1,"z":{"c":2,"z":{"v":3}}}
        seq: [{id: a, type: u1}, {id: z, type: b}], types: {b: {seq: [{id: c, type: u1}, {id: z, type: pa(_parent._io)}]}, pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 2}]}} => 01 02 03 04 => {"a":1,"z":{"c":2,"z":{"v":3}}}
        seq: [{id: a, type: u1}, {id: z, type: b, size: 2}], types: {b: {seq: [{id: c, type: u1}, {id: z, type: pa(_root._io)}]}, pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 3}]}} => 01 02 03 04 => {"a":1,"z":{"c":2,"z":{"v":3}}}
        seq: [{id: a, type: u1}, {id: z, type: b, parent: _root}], types: {b: {seq: [{id: c, type: pa(_io), size: 1}]}, pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 2}]}} => 01 02 03 => {"a":1,"z":{"c":{"v":2}}}
        seq: [{id: a, type: u1}, {id: z, type: b, size: 1}], types: {b: {seq: [{id: z, type: pa(_parent)}]}, pa: {params: [{id: p, type: t}], seq: [{id: v, type: u1, if: p._io.pos == 2}]}} => 01 02 03 => {"a":1,"z":{"z":{"v":2}}}
        seq: [{id: a, type: u1}, {id: z, type: b, size: 1}], types: {b: {seq: [{id: z, type: pa(_root)}]}, pa: {params: [{id: p, type: struct}], seq: [{id: v, type: u1, if: p._io.pos == 2}]}} => 01 02 03 => {"a":1,"z":{"z":{"v":2}}}
        "#,
    );
}

#[test]
fn that_of_a_structure_read_in_it_is_the_same() {
    // It is not where that structure ended: it goes on being read after it.
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: l, type: sub}, {id: z, type: b(l)}], types: {sub: {seq: [{id: q, type: u1}]}, b: {params: [{id: o, type: sub}], seq: [{id: c, type: u1}, {id: z, type: pa(o._io)}]}, pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 3}]}} => 01 02 03 04 => {"a":1,"l":{"q":2},"z":{"c":3,"z":{"v":4}}}
        seq: [{id: a, type: u1}, {id: z, type: pa(_io)}, {id: y, type: pa(z._io)}], types: {pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 1}, {id: w, type: u1, if: p.pos == 2}]}} => 01 02 03 => {"a":1,"z":{"v":2,"w":3},"y":{}}
        seq: [{id: a, type: u1}, {id: l, type: sub}, {id: z, type: pa(l._io)}], types: {sub: {seq: [{id: q, type: u1}]}, pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 2}, {id: w, type: u1, if: p.pos == 3}]}} => 01 02 03 04 => {"a":1,"l":{"q":2},"z":{"v":3,"w":4}}
        seq: [{id: a, type: u1}, {id: l, type: sub}, {id: z, type: pa(l)}], types: {sub: {seq: [{id: q, type: u1}]}, pa: {params: [{id: p, type: sub}], seq: [{id: v, type: u1, if: p._io.pos == 2}, {id: w, type: u1, if: p._io.pos == 3}]}} => 01 02 03 04 => {"a":1,"l":{"q":2},"z":{"v":3,"w":4}}
        seq: [{id: a, type: u1}, {id: l, type: big, size: 2}, {id: z, type: pa(l)}], types: {big: {seq: [{id: s, type: sub}]}, sub: {seq: [{id: q, type: u1}]}, pa: {params: [{id: p, type: big}], seq: [{id: v, type: u1, if: p.s._io.pos == 1}, {id: w, type: u1, if: p.s._io.pos == 3}]}} => 01 02 03 04 => {"a":1,"l":{"s":{"q":2}},"z":{"v":4}}
        seq: [{id: a, type: u1}, {id: l, type: big}, {id: z, type: pa(l)}], types: {big: {seq: [{id: s, type: sub}]}, sub: {seq: [{id: q, type: u1}]}, pa: {params: [{id: p, type: big}], seq: [{id: v, type: u1, if: p.s._io.pos == 2}, {id: w, type: u1, if: p.s._io.pos == 3}]}} => 01 02 03 04 => {"a":1,"l":{"s":{"q":2}},"z":{"v":3,"w":4}}
        seq: [{id: a, type: u1}, {id: l, type: sub}, {id: z, type: pa(l._io), size: 2}], types: {sub: {seq: [{id: q, type: u1}]}, pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 4}, {id: w, type: u1, if: p.pos == 2}]}} => 01 02 03 04 => {"a":1,"l":{"q":2},"z":{"v":3}}
        "#,
    );
}

#[test]
fn so_it_is_for_what_the_type_does_once_it_is_read() {
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: z, type: pa(_io)}, {id: b, type: u1}], types: {pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1}], instances: {i: {pos: p.pos, type: u1}, j: {pos: 0, size: p.pos}}}} => 01 02 03 04 05 06 07 => {"a":1,"z":{"v":2,"i":4,"j":""},"b":3}
        seq: [{id: a, type: u1}], instances: {z: {pos: 2, type: pa(_io)}}, types: {pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1, if: p.pos == 2}, {id: w, type: u1, if: p.pos == 4}]}} => 01 02 03 04 05 06 07 => {"a":1,"z":{"v":3}}
        seq: [{id: a, type: u1}, {id: z, type: pa(_io)}, {id: x, type: u1, if: z.w == 3}, {id: y, type: u1, if: z.w == 2}], types: {pa: {params: [{id: p, type: io}], seq: [{id: v, type: u1}], instances: {w: {value: p.pos}}}} => 01 02 03 04 05 => {"a":1,"z":{"v":2},"y":3}
        "#,
    );
}
