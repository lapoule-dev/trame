//! Instances with no position after those of what a structure reads last:
//! where it is not known where these end, or whether they are read first,
//! those of the holder are left unread.

use trame_testing::lowering::unreads;

const MOVED: &str = "expr/where a stream stands after an instance with no position";

const ELSEWHERE: &str = "instance/with no position, asked for where its stream may be elsewhere";

const WHERE: &str = "instance/with no position, beside an expression that asks where a stream is";

const SHARED: &str = "instance/with no position, in a stream that is not that of its structure";

const BESIDE: &str = "instance/with no position, beside another in what is read of its stream";

const SEVERAL: &str = "instance/with no position, one of several and asked for by an expression";

const LATER: &str =
    "instance/that depends on where the stream is, asked for from another structure once it moved";

/// Holds what is unread of each sequence and the rest, where the capitals
/// stand for the constants above.
#[track_caller]
fn unreads_so(rows: &str) {
    let names = [
        ("MOVED", MOVED),
        ("ELSEWHERE", ELSEWHERE),
        ("WHERE", WHERE),
        ("SHARED", SHARED),
        ("BESIDE", BESIDE),
        ("SEVERAL", SEVERAL),
        ("LATER", LATER),
    ];
    let said = |rows: String, (name, of): (&str, &str)| {
        rows.replace(&format!(": {name}"), &format!(": {of}"))
    };
    let rows = names.into_iter().fold(rows.to_string(), said);
    unreads("{meta: {id: t}, seq: [$}", &rows);
}

#[test]
fn what_is_not_known_to_end_there_is_left_unread() {
    unreads_so(
        "
        # What is computed inside, or in another place, asks for it first.
        {id: x, type: p}], instances: {w: {type: u1}}, types: {p: {instances: {v: {type: u1}, k: {value: _parent.w}}}} => t/w <- t/w: BESIDE
        {id: x, type: p}], instances: {w: {type: u1}}, types: {p: {instances: {k: {value: _parent.w}, v: {type: u1}}}} => t/w <- t/w: BESIDE, t::p/v <- t::p/v: ELSEWHERE
        {id: l, type: h, size: 4, repeat: expr, repeat-expr: 2}], types: {h: {seq: [{id: x, type: p}], instances: {k: {value: x.v}, w: {type: u1}, i: {value: w}}}, p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}, u: {type: u1}}}} => t::h/w <- t::h/w: BESIDE, t::p/u <- t::p/u: ELSEWHERE, t::p/v <- t::p/v: ELSEWHERE
        {id: l, type: h, size: 4, repeat: expr, repeat-expr: 2}], types: {h: {seq: [{id: x, type: p}], instances: {w: {type: u1}}}, p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}, k: {value: _parent.w}}}} => t::h/w <- t::h/w: BESIDE, t::p/v <- t::p/v: ELSEWHERE
        # The stream is put back after what is computed around asks for one.
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}, x: {type: u1}}, types: {p: {instances: {i: {pos: _parent.w % 4, type: u1}, v: {type: u1}}}} => t/x <- t/x: BESIDE
        # What says where the stream stands does so after them.
        {id: x, type: p}], instances: {w: {type: u1}, y: {pos: _io.pos, type: u1}}, types: {p: {instances: {v: {type: u1}}}} => t/y <- t/y: MOVED
        {id: x, type: p}], instances: {y: {pos: _io.pos, type: u1}, w: {type: u1}}, types: {p: {instances: {v: {type: u1}}}} => t/y <- t/y: MOVED
        {id: n, type: u1}, {id: x, type: p}], instances: {w: {type: u1}, i: {pos: x._io.pos, type: u1}}, types: {p: {seq: [{id: z, type: u1}], instances: {v: {type: u1}, u: {type: u1}}}} => t/i <- t/i: MOVED, t/w <- t/w: WHERE, t::p/u <- t::p/u: WHERE, t::p/v <- t::p/v: WHERE
        {id: g, type: h, size: 5}, {id: e, type: u1}], instances: {w: {type: u1}}, types: {h: {seq: [{id: x, type: p}], instances: {w: {type: u1}, y: {pos: _io.pos, type: u1}}}, p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}} => t::h/y <- t::h/y: MOVED
        # What is read last may not be there, or is another.
        {id: x, type: p, if: false}], instances: {w: {type: u1}}, types: {p: {instances: {v: {type: u1}}}} => t/w <- t/w: BESIDE
        {id: n, type: u1}, {id: x, type: {switch-on: n, cases: {1: p, 2: q}}}], instances: {w: {type: u1}}, types: {p: {instances: {v: {type: u1}}}, q: {seq: [{id: a, type: u1}], instances: {v: {type: u2be}, u: {type: u1}}}} => t/w <- t/w: BESIDE
        {id: x, type: t2}], instances: {w: {type: u1}}, types: {t2: {seq: [{id: n, type: u1}, {id: y, type: t2, if: n < 3}], instances: {v: {type: u1}}}} => t/w <- t/w: BESIDE, t::t2/v <- t::t2/v: BESIDE
        {id: k, size: 2, type: q}, {id: x, type: p}], instances: {w: {type: u1}}, types: {p: {instances: {v: {io: _root.k._io, type: u1}}}, q: {seq: [{id: a, type: u1}]}} => t/w <- t/w: ELSEWHERE, t::p/v <- t::p/v: instance/with no position
        # The file says where those inside are read, or nothing does.
        {id: n, type: u1}, {id: x, type: p}], instances: {w: {type: u1}}, types: {p: {seq: [{id: z, type: u1, if: _parent.n == 1 and v == 2}], instances: {v: {type: u1}, u: {type: u1}}}} => t/w <- t/w: BESIDE
        {id: l, type: r, size: 2, repeat: expr, repeat-expr: 2}, {id: x, type: p}], instances: {w: {type: u1}}, types: {r: {seq: [{id: a, type: u1}]}, p: {instances: {v: {type: u1, if: '_root.l[0]._io.pos > 0'}}}} => t/w <- t/w: WHERE, t::p/v <- t::p/v: WHERE
        # Part of a byte is left.
        {id: x, type: p}], instances: {w: {type: u1}}, types: {p: {instances: {v: {type: b3}}}} => t/w <- t/w: instance/with no position, before or after part of a byte, t::p/v <- t::p/v: instance/with no position, before or after part of a byte
        {id: x, type: p}], instances: {w: {type: b3}, u: {type: b5}}, types: {p: {instances: {v: {type: u1}}}} => t/u <- t/u: instance/with no position, before or after part of a byte, t/w <- t/w: instance/with no position, before or after part of a byte
        {id: x, type: p}], instances: {w: {type: u1}}, types: {p: {seq: [{id: a, type: b3}], instances: {v: {type: b5}}}} => t/w <- t/w: instance/with no position, before or after part of a byte, t::p/v <- t::p/v: instance/with no position, before or after part of a byte
        # Others are read there that are not of the last field, once or without end.
        {id: n, type: u1}, {id: x, type: p}], instances: {w: {type: u1}, x2: {pos: 0, type: p}}, types: {p: {seq: [{id: z, type: u1}], instances: {v: {type: u1}, u: {type: u1}}}} => t/w <- t/w: BESIDE, t::p/u <- t::p/u: BESIDE, t::p/v <- t::p/v: BESIDE
        {id: g, type: p1}], instances: {w: {type: u1}, u: {type: u1}}, types: {p1: {seq: [{id: g, type: p2}, {id: e, type: u1}], instances: {v: {type: u2be, if: '_io.pos > 3'}}}, p2: {seq: [{id: z, type: u1}], instances: {m: {type: u1}}}} => t/u <- t/u: BESIDE, t/w <- t/w: BESIDE, t::p1/v <- t::p1/v: BESIDE, t::p2/m <- t::p2/m: SHARED
        {id: x, type: p}], instances: {k: {pos: 5, type: q}, w: {type: u1}}, types: {p: {instances: {v: {type: u1}}}, q: {instances: {i: {type: u1}}}} => t/w <- t/w: BESIDE, t::p/v <- t::p/v: BESIDE, t::q/i <- t::q/i: SHARED
        {id: x, type: p}], instances: {w: {type: q}, u: {type: u1}}, types: {p: {instances: {v: {type: u1}}}, q: {instances: {i: {type: u1}}}} => t/u <- t/u: BESIDE, t::p/v <- t::p/v: BESIDE, t::q/i <- t::q/i: SHARED
        {id: x, type: p}], instances: {w: {type: u1}}, types: {p: {seq: [{id: y, type: p}], instances: {k: {pos: 0, type: q}}}, q: {instances: {v: {type: u1}}}} => t/w <- t/w: BESIDE, t::q/v <- t::q/v: SHARED
        ",
    );
}
