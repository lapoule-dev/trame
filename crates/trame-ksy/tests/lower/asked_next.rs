//! What is refused of instances with no position that the field after their
//! structure asks for. What is read rightly is held against Kaitai in the
//! tests of the engines.

use trame_testing::lowering::refuses;

#[test]
fn it_is_read_there_when_nothing_else_moves_the_stream() {
    let shared = "instance/with no position, in a stream that is not that of its structure";
    let rows = "
        # Nothing says that it asks, or it does once it has begun.
        x, type: p}, {id: z, type: u1, repeat: until, repeat-until: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, valid: x.w}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: x.a == 1 and x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: 'x.a == 1 ? x.w == 2 : false'}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: x.j == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {j: {value: w}, w: {type: u1}}}} => t::p/w: SHARED
        # It asks for another that moves the stream, before or after.
        x, type: p}, {id: z, type: u1, if: x.w == 2 and x.u == 3}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}, u: {type: u1}}}} => t::p/u: SHARED; t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: v == 2 and x.w == 2}, {id: e, type: u1}], instances: {v: {type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: k == 3 and x.w == 2}, {id: e, type: u1}], instances: {k: {pos: x.w, type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: x.k == 3 and x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {k: {pos: w, type: u1}, w: {type: u1}}}} => t::p/w: SHARED
        # What asks for it goes elsewhere, or has asked by then.
        x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {k: {pos: w, type: u1}, w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: r}], instances: {w: {type: u1}}}, r: {seq: [{id: c, type: u1, if: _parent.w == 1}, {id: d, type: u1}]}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: r}], instances: {w: {type: u1}}}, r: {meta: {endian: {switch-on: _parent.w, cases: {1: be, _: le}}}, seq: [{id: c, type: u2}]}} => t::p/w: SHARED
        x, type: p}, {id: z, type: q, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}, q: {seq: [{id: c, size: _parent.x.w}]}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: r}], instances: {w: {type: u1}}}, r: {seq: [{id: c, type: u1}, {id: d, type: u1, if: _parent.w == 1}]}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: k + x.w == 5}, {id: e, type: u1}], instances: {k: {pos: x.w, type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        # Where the stream stands is asked for beside it, or of it.
        x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}, y: {pos: _io.pos, type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: x.w == 2 and _io.pos == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: _io.pos == 1 and x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: _io.pos + x.w == 3}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: x.w == 2 and x._io.pos == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        # Part of a byte is left.
        x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: b3}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: x.w == 0}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: b3}}}} => t::p/w: SHARED
        h, type: b4}, {id: x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: x.w == 3}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}, {id: b, type: b3}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        # It is not the next field, the structure may not be there, is one of
        # several, or is read by others.
        x, type: p}, {id: b, type: u1}, {id: z, type: u1, if: x.w == 3}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p, if: true}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p, repeat: expr, repeat-expr: 1}, {id: z, type: u1, if: 'x[0].w == 2'}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], instances: {k: {pos: 3, type: p}}, types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        x, type: p}, {id: y, type: q}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}, q: {seq: [{id: z, type: u1, if: _parent.x.w == 2}]}} => t::p/w: SHARED
        x, type: p}, {id: z, type: u1, if: x.w == 2}, {id: y, type: p, size: 1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        n, type: u1}, {id: x, type: {switch-on: n, cases: {1: p}}}, {id: z, type: u1, if: x.w == 2}, {id: e, type: u1}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {type: u1}}}} => t::p/w: SHARED
        ";
    refuses(
        "{meta: {id: t, bit-endian: be}, seq: [{id: $}",
        &rows.replace("SHARED", shared),
    );
}
