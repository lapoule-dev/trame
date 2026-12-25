//! Instances with no position that read whole bytes where bits of one are
//! left: these bits are read by nothing, whether the field that asks for the
//! instance is there or not. The values are those of Kaitai's reader in
//! Python.

use trame_testing::engines::reads;

#[test]
fn whole_bytes_that_a_field_asks_for_first_pass_the_bits_left() {
    reads(
        r#"
        seq: [{id: x, type: b3}, {id: z, type: u1, if: w == 121}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":120,"w":121}
        seq: [{id: x, type: b3}, {id: z, type: u1, if: w == 1}, {id: y, type: b4}, {id: q, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"y":7,"q":8,"w":121}
        seq: [{id: x, type: b3}, {id: z, type: b5, if: w == 1}, {id: y, type: b4}, {id: q, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"y":7,"q":8,"w":121}
        seq: [{id: x, type: b3}, {id: z, type: b5, if: w == 121}, {id: y, type: b4}, {id: q, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":15,"y":0,"q":14,"w":121}
        seq: [{id: x, type: b3}, {id: z, type: b5, if: q.size == 2}, {id: y, type: b4}], instances: {q: {size: 2}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":14,"y":14,"q":"7978"}
        seq: [{id: x, type: b3}, {id: z, type: b5, if: q.a == 121}, {id: y, type: b4}], instances: {q: {type: p}}, types: {p: {seq: [{id: a, type: u1}]}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":15,"y":0,"q":{"a":121}}
        seq: [{id: x, type: b3}, {id: r, type: b2, if: x == 1}, {id: z, type: b5, if: w == 121}, {id: y, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":15,"y":0,"w":121}
        seq: [{id: x, type: b3}, {id: r, type: b2, if: x == 3}, {id: z, type: b5, if: w == 121}, {id: y, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"r":3,"z":15,"y":0,"w":121}
        seq: [{id: x, type: b8}, {id: r, type: b2, if: x == 3}, {id: z, type: b5, if: w == 121}, {id: y, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":122,"z":15,"y":0,"w":121}
        seq: [{id: x, type: b3, repeat: expr, repeat-expr: 3}, {id: z, type: b5, if: w == 120}, {id: y, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":[3,6,4],"z":14,"y":14,"w":120}
        seq: [{id: a, type: u1}, {id: g, type: p}, {id: h, type: b4}], types: {p: {seq: [{id: x, type: b3}, {id: z, type: b5, if: w == 120}, {id: y, type: b4}], instances: {w: {type: u1}}}} => 7A 79 78 77 76 75 74 73 72 71 => {"a":122,"g":{"x":3,"z":14,"y":14,"w":120},"h":14}
        seq: [{id: a, type: b2}, {id: g, type: p}, {id: h, type: b4}], types: {p: {seq: [{id: x, type: b3}, {id: z, type: b5, if: w == 121}, {id: y, type: b4}], instances: {w: {type: u1}}}} => 7A 79 78 77 76 75 74 73 72 71 => {"a":1,"g":{"x":7,"z":15,"y":0,"w":121},"h":14}
        seq: [{id: a, type: b2}, {id: g, type: p}, {id: h, type: b4}], types: {p: {seq: [{id: x, type: b3}, {id: z, type: b5, if: w == 1}], instances: {w: {type: u1}}}} => 7A 79 78 77 76 75 74 73 72 71 => {"a":1,"g":{"x":7,"w":121},"h":7}
        seq: [{id: x, type: b3}, {id: z, type: b5, if: v == 121}, {id: y, type: b4}], instances: {w: {type: u1}, v: {value: w}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":15,"y":0,"w":121,"v":121}
        seq: [{id: k, type: u1, if: w == 1}, {id: x, type: b3}, {id: z, type: b5, if: w == 122}, {id: y, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":25,"y":7,"w":122}
        seq: [{id: x, type: b3}, {id: z, type: b5, repeat: expr, repeat-expr: w - 119}, {id: y, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":[15,1],"y":13,"w":121}
        seq: [{id: x, type: b3}, {id: z, type: b5, repeat: expr, repeat-expr: w - 121}, {id: y, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":[],"y":7,"w":121}
        seq: [{id: x, type: b3}, {id: z, type: {switch-on: w, cases: {121: b5, _: u1}}}, {id: y, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":15,"y":0,"w":121}
        seq: [{id: x, type: b3}, {id: z, type: p(w)}, {id: y, type: b4}], instances: {w: {type: u1}}, types: {p: {params: [{id: n, type: u1}], seq: [{id: a, type: b4, if: n == 121}]}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":{"a":7},"y":8,"w":121}
        seq: [{id: x, type: b3le}, {id: z, type: b5le, if: w == 121}, {id: y, type: b4le}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":2,"z":24,"y":11,"w":121}
        seq: [{id: x, type: b3}, {id: z, type: b5, if: w == 121}, {id: y, type: b4}, {id: q, type: b4, if: _io.pos == 3}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":15,"y":0,"w":121}
        seq: [{id: x, type: b3}, {id: z, type: b5, if: _io.pos == 1}, {id: y, type: b4, if: w == 121}, {id: q, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":26,"y":7,"q":8,"w":121}
        seq: [{id: x, type: b3}, {id: z, size: w - 119}, {id: y, type: b4}], instances: {w: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":"7877","y":7,"w":121}
        seq: [{id: n, type: b3}, {id: m, type: b5, if: w > 0}], instances: {w: {type: u1}} => 01 01 01 01 01 => {"n":0,"m":0,"w":1}
        seq: [{id: n, type: b3}, {id: m, type: b5, if: w == 1}], instances: {w: {type: u1}} => 01 01 01 01 01 => {"n":0,"m":0,"w":1}
        seq: [{id: n, type: b3}, {id: m, type: b5, if: w == 1}], instances: {w: {type: u1}} => 2F 05 A0 01 01 => {"n":1,"w":5}
        seq: [{id: n, type: b3}, {id: m, type: b5, if: w == 5}], instances: {w: {type: u1}} => 2F 05 A0 01 01 => {"n":1,"m":20,"w":5}
        seq: [{id: a, type: b2}, {id: g, type: p}, {id: h, type: b4}], types: {p: {seq: [{id: x, type: b3}, {id: z, type: b5, if: w == 1}, {id: y, type: b2, if: w == 121}], instances: {w: {type: u1}}}} => 7A 79 78 77 76 75 74 73 72 71 => {"a":1,"g":{"x":7,"y":1,"w":121},"h":14}
        seq: [{id: a, type: b2}, {id: g, type: p}, {id: h, type: b4}], types: {p: {seq: [{id: x, type: b3, if: _parent.a == 1}, {id: z, type: b5, if: w == 1}], instances: {w: {type: u1}}}} => 7A 79 78 77 76 75 74 73 72 71 => {"a":1,"g":{"x":7,"w":121},"h":7}
        seq: [{id: a, type: b2}, {id: g, type: p}, {id: h, type: b4}], types: {p: {seq: [{id: x, type: b3, if: _parent.a == 0}, {id: z, type: b5, if: w == 1}], instances: {w: {type: u1}}}} => 7A 79 78 77 76 75 74 73 72 71 => {"a":1,"g":{"w":121},"h":7}
        seq: [{id: a, type: b2}, {id: g, type: p, repeat: expr, repeat-expr: 2}, {id: h, type: b4}], types: {p: {seq: [{id: x, type: b3}, {id: z, type: b5, if: w != 1}], instances: {w: {type: u1}}}} => 7A 79 78 77 76 75 74 73 72 71 => {"a":1,"g":[{"x":7,"z":15,"w":121},{"x":0,"z":14,"w":119}],"h":12}
        seq: [{id: x, type: b3}, {id: z, type: b5, if: w + v == 241}, {id: y, type: b4}], instances: {w: {type: u1}, v: {type: u1}} => 7A 79 78 77 76 75 74 73 72 71 => {"x":3,"z":14,"y":14,"w":121,"v":120}
        seq: [{id: g, type: p, size: 4}, {id: h, type: u1, if: g.w == 120}], types: {p: {seq: [{id: a, type: u1}, {id: x, type: b3}, {id: z, type: b5, if: w == 120}], instances: {w: {type: u1}}}} => 7A 79 78 77 76 75 74 73 72 71 => {"g":{"a":122,"x":3,"z":14,"w":120},"h":118}
        "#,
    );
}
