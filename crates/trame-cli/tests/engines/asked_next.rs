//! Instances with no position that the field after their structure asks for:
//! they are read where the structure ended, and the field starts where they
//! end. The values are those of Kaitai's reader in Python.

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
fn the_field_starts_where_it_ends() {
    // The field starts where the instance ends, whichever way it asks.
    reads(
        r#"
        seq: [{id: x, type: p}, {id: z, type: u1, if: x.w == 122}], types: {p: {instances: {w: {type: u1}}}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":{"w":122},"z":121}
        => 79 79 78 77 76 75 74 73 72 71 => {"x":{"w":121}}
        seq: [{id: x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}, k: {pos: 0, type: u1}, j: {value: w}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2,"k":1,"j":2},"z":3,"e":4}
        seq: [{id: x, type: p}, {id: z, size: x.w}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2},"z":"0304","e":5}
        seq: [{id: x, type: p}, {id: z, type: u1, repeat: expr, repeat-expr: x.w}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2},"z":[3,4],"e":5}
        seq: [{id: x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, size: _io.pos}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2},"z":3,"e":"040506"}
        seq: [{id: x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], instances: {k: {pos: x.w, type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2},"z":3,"e":4,"k":3}
        seq: [{id: l, type: h, repeat: expr, repeat-expr: 2}, {id: e, type: u1}], types: {h: {seq: [{id: x, type: p}, {id: z, type: u1, if: x.w == 2}]}, p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"l":[{"x":{"a":1,"w":2},"z":3},{"x":{"a":4,"w":5}}],"e":6}
        seq: [{id: x, type: p}, {id: z, type: u1, if: x.w.c == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: r}}}, r: {seq: [{id: c, type: u1}, {id: d, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":{"c":2,"d":3}},"z":4,"e":5}
        seq: [{id: x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1, if: a == 1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2},"z":3,"e":4}
        seq: [{id: x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1, if: a == 2}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1},"e":2}
        seq: [{id: x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1, valid: 2}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2},"z":3,"e":4}
        seq: [{id: x, type: p}, {id: y, type: 'q(x.w)'}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}, q: {params: [{id: n, type: u1}], seq: [{id: z, size: n}]}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2},"y":{"z":"0304"},"e":5}
        seq: [{id: x, type: p}, {id: z, type: u1, if: 'x.w == 2 ? true : false'}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2},"z":3,"e":4}
        seq: [{id: x, type: p}, {id: z, type: u1, if: 'x.a + x.w == 3'}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2},"z":3,"e":4}
        seq: [{id: x, type: p}, {id: z, type: {switch-on: x.w, cases: {2: u1, 3: u2be}}}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2},"z":3,"e":4}
        "#,
    );
}

#[test]
fn others_may_ask_for_it_too() {
    // Before it, by the same name in another structure, and after it.
    reads(
        r#"
        seq: [{id: q, type: r}, {id: b, type: u1, if: q.w == 2}, {id: x, type: p}, {id: z, type: u1, if: x.w == 5}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}, r: {seq: [{id: w, type: u1}]}} => 02 02 03 05 06 07 08 09 => {"q":{"w":2},"b":2,"x":{"a":3,"w":5},"z":6,"e":7}
        seq: [{id: x, type: p}, {id: z, type: u1, repeat: expr, repeat-expr: x.w}, {id: e, type: u1, repeat: until, repeat-until: _ >= x.w}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2},"z":[3,4],"e":[5]}
        seq: [{id: l, type: 'h(_index)', repeat: expr, repeat-expr: 2}], types: {h: {params: [{id: i, type: u1}], seq: [{id: b, type: u1, if: 'i > 0 and _parent.l[0].x.w == 3'}, {id: x, type: p}, {id: z, type: u1, if: x.w < 4}]}, p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => 01 03 03 04 05 06 07 08 => {"l":[{"x":{"a":1,"w":3},"z":3},{"b":4,"x":{"a":5,"w":6}}]}
        "#,
    );
}

#[test]
fn a_member_of_the_same_name_is_not_the_instance() {
    // Nothing asks for `x.w` there: Kaitai reads it once all is read, and it
    // is left out here, as what follows the structure moved the stream.
    reads(
        r#"
        seq: [{id: q, type: r}, {id: x, type: p}, {id: z, type: u1, if: q.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}, r: {seq: [{id: w, type: u1}]}} => 02 02 03 04 05 06 07 08 => {"q":{"w":2},"x":{"a":2},"z":3,"e":4}
        "#,
    );
}
