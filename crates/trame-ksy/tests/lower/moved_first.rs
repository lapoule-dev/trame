//! Instances that depend on where the stream is, and that find it moved: one
//! with no position of a structure above was asked for before their turn, or
//! one of what is inside moved the stream of what is around. Kaitai reads
//! them after that one; a plan leaves them unread, and says so.

use trame_testing::lowering::unreads;

const MOVED: &str = "expr/where a stream stands after an instance with no position";

const ELSEWHERE: &str = "instance/with no position, asked for where its stream may be elsewhere";

const WHERE: &str = "instance/with no position, beside an expression that asks where a stream is";

const SHARED: &str = "instance/with no position, in a stream that is not that of its structure";

const BESIDE: &str = "instance/with no position, beside another in what is read of its stream";

const SEVERAL: &str = "instance/with no position, one of several and asked for by an expression";

const TAKES: &str = "instance/with no position";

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
        ("TAKES", TAKES),
    ];
    let said = |rows: String, (name, of): (&str, &str)| {
        rows.replace(&format!(": {name}"), &format!(": {of}"))
    };
    let rows = names.into_iter().fold(rows.to_string(), said);
    unreads("{meta: {id: t}, seq: [$}", &rows);
}

#[test]
fn what_a_structure_above_moved_first_is_left_unread() {
    let y = "y: {pos: _io.pos, type: u1}";
    let i = "i: {value: 2 + _parent.u}";
    let u = "instances: {u: {type: u1}}";
    let p = format!("types: {{p: {{instances: {{{y}}}}}");
    let q = format!("q: {{instances: {{{i}}}}}}}");
    let moved = |at: &str| format!("{at}/y <- {at}/y: {MOVED}");
    let k = format!("t/u <- t/u: {ELSEWHERE}, t::p/k <- t/u: {ELSEWHERE}");
    let size_k = format!(
        "t/u <- t/u: {BESIDE}, {}, t::r/k <- t::r/k: {SHARED}",
        moved("t::p")
    );
    let r_k = format!("t/u <- t/u: {ELSEWHERE}, t::r/k <- t/u: {ELSEWHERE}");
    let (p_moved, r_moved) = (moved("t::p"), moved("t::r"));
    let u_p_k = r_k.replace(", t::r", &format!(", {p_moved}, t::r"));
    unreads(
        "{meta: {id: t}, seq: [$}",
        &format!(
            "
        {{id: g, type: q}}, {{id: h, type: p}}], {u}, {p}, {q} => {p_moved}
        {{id: h, type: p}}, {{id: g, type: q}}], {u}, {p}, {q} => all read
        {{id: g, type: q, size: 2}}, {{id: h, type: p}}], {u}, {p}, {q} => {p_moved}
        # In the order of the instances of one structure, and of each of several.
        {{id: g, type: p}}], {u}, types: {{p: {{instances: {{{i}, {y}}}}}}} => {p_moved}
        {{id: g, type: p}}], {u}, types: {{p: {{instances: {{{y}, {i}}}}}}} => all read
        {{id: g, type: p}}, {{id: h, type: p}}], {u}, types: {{p: {{instances: {{{y}, {i}}}}}}} => {p_moved}
        {{id: g, type: p, repeat: expr, repeat-expr: 2}}], {u}, types: {{p: {{instances: {{{y}, {i}}}}}}} => {p_moved}
        {{id: g, type: q}}, {{id: h, type: p}}], instances: {{u: {{type: u1}}, k: {{value: u}}}}, {p}, q: {{instances: {{i: {{value: _parent.k}}}}}}}} => {p_moved}
        # One that has a position puts the stream back, and one that has a condition asked for that before.
        {{id: g, type: p}}], {u}, types: {{p: {{instances: {{k: {{pos: _parent.u, type: u1}}, {y}}}}}}} => {k}
        {{id: g, type: p}}], {u}, types: {{p: {{instances: {{k: {{pos: 0, type: u1, if: _parent.u == 1}}, {y}}}}}}} => {k}, {p_moved}
        {{id: g, type: r}}, {{id: h, type: p}}], {u}, {p}, r: {{instances: {{k: {{pos: _parent.u, type: u1}}}}}}}} => {r_k}
        {{id: g, type: r, size: 2}}, {{id: h, type: p}}], {u}, {p}, r: {{instances: {{k: {{pos: _parent.u, type: u1}}}}}}}} => {u_p_k}
        {{id: g, type: r}}, {{id: j, type: r, size: 2}}, {{id: h, type: p}}], {u}, {p}, r: {{instances: {{k: {{pos: _parent.u, type: u1}}}}}}}} => {u_p_k}
        {{id: g, type: r}}, {{id: h, type: p}}], {u}, {p}, r: {{instances: {{k: {{size: _parent.u}}}}}}}} => {size_k}
        {{id: s, type: f, size: 2}}, {{id: g, type: r}}, {{id: h, type: p}}], {u}, {p}, r: {{instances: {{k: {{io: _root.s._io, pos: _parent.u, type: u1}}}}}}, f: {{seq: [{{id: a, type: u1}}]}}}} => {u_p_k}
        {{id: g, type: p, size: 3}}], {u}, types: {{p: {{instances: {{k: {{pos: _parent.u, type: u1}}, y: {{pos: _root._io.pos, type: u1, io: _root._io}}}}}}}} => {k}, {p_moved}
        # What a structure reads has its turn before the structure does.
        {{id: g, type: p}}], {u}, types: {{p: {{seq: [{{id: r, type: r}}], instances: {{{y}}}}}, r: {{instances: {{i: {{value: _parent._parent.u}}}}}}}} => {p_moved}
        {{id: g, type: p}}], {u}, types: {{p: {{seq: [{{id: r, type: r}}], instances: {{{i}}}}}, r: {{instances: {{{y}}}}}}} => all read
        {{id: g, type: p}}, {{id: h, type: p}}], {u}, types: {{p: {{seq: [{{id: r, type: r}}], instances: {{{i}}}}}, r: {{instances: {{{y}}}}}}} => {r_moved}
        # A field that asks does before all of them, and before what it reads after.
        {{id: x, type: q, size: 5}}, {{id: z, type: u1, if: x.u == 4}}], {p}, q: {{seq: [{{id: g, type: p}}], {u}}}}} => {p_moved}
        {{id: a, type: u1, if: u == 4}}, {{id: h, type: p}}], {u}, {p}, {q} => all read
        {{id: a, type: u1, if: u == 4}}, {{id: g, type: q}}, {{id: h, type: p}}], {u}, {p}, {q} => all read
        {{id: n, type: u1}}, {{id: a, type: u1, if: n == 1 and u == 4}}, {{id: h, type: p}}], {u}, {p}}} => all read
        # It moved its own stream, whoever says where that stands.
        {{id: g, type: q}}, {{id: h, type: p, size: 3}}], {u}, {p}, {q} => all read
        {{id: g, type: q}}, {{id: h, type: p, size: 3}}], {u}, types: {{p: {{instances: {{y: {{pos: _root._io.pos, type: u1, io: _root._io}}}}}}, {q} => t/u <- t/u: {WHERE}, {p_moved}
        "
        ),
    );
}

#[test]
fn neither_is_one_with_no_position_known_after_it() {
    let u = "instances: {u: {type: u1}}";
    let i = "i: {value: 2 + _parent.u}";
    let v = "v: {type: u1}";
    let beside = format!("t/u <- t/u: {BESIDE}");
    let both = format!("{beside}, t::p/v <- t::p/v: {ELSEWHERE}");
    unreads(
        "{meta: {id: t}, seq: [$}",
        &format!(
            "
        {{id: g, type: p}}], {u}, types: {{p: {{instances: {{{i}, {v}}}}}}} => {both}
        {{id: g, type: p}}], {u}, types: {{p: {{instances: {{{v}, {i}}}}}}} => {beside}
        {{id: g, type: q, size: 2}}, {{id: h, type: p}}], {u}, types: {{p: {{instances: {{{v}}}}}, q: {{instances: {{{i}}}}}}} => {both}
        "
        ),
    );
}

#[test]
fn what_is_inside_moves_the_stream_of_what_is_around() {
    let x = "instances: {x: {value: _io.pos}}";
    let y = "y: {pos: _parent.x, type: u1}";
    let v = "v: {type: u1}";
    let far = "y: {pos: _parent._io.pos, type: u1}";
    let p_shared = format!("t::p/v <- t::p/v: {SHARED}");
    let w = |at: &str| format!("{at}/v <- {at}/v: {WHERE}");
    let (p, r) = (w("t::p"), w("t::r"));
    let moved = format!("t::p/y <- t::p/y: {MOVED}");
    unreads(
        "{meta: {id: t}, seq: [$}",
        &format!(
            "
        {{id: g, type: p}}], {x}, types: {{p: {{instances: {{{v}, {y}}}}}}} => {p}, {moved}
        {{id: g, type: p}}], {x}, types: {{p: {{instances: {{{y}, {v}}}}}}} => {p}
        {{id: g, type: p, size: 3}}], {x}, types: {{p: {{instances: {{{v}, {y}}}}}}} => all read
        {{id: g, type: p}}], {x}, types: {{p: {{seq: [{{id: r, type: r}}], instances: {{{y}}}}}, r: {{instances: {{{v}}}}}}} => {moved}, {r}
        {{id: g, type: p}}, {{id: h, type: r}}], {x}, types: {{p: {{instances: {{{y}}}}}, r: {{instances: {{{v}}}}}}} => {r}
        {{id: g, type: p}}], {x}, types: {{p: {{seq: [{{id: a, type: u1, if: v == 1}}], instances: {{{v}, {y}}}}}}} => all read
        # The second is worked out after the last of the first is read.
        {{id: g, type: p}}], {x}, types: {{p: {{instances: {{{far}, {v}}}}}}} => {p}
        {{id: g, type: p}}, {{id: h, type: p}}], {x}, types: {{p: {{instances: {{{far}, {v}}}}}}} => {p_shared}, {moved}
        {{id: h, type: r}}, {{id: g, type: p}}], {x}, types: {{p: {{instances: {{{y}}}}}, r: {{instances: {{{v}}}}}}} => {moved}, t::r/v <- t::r/v: {SHARED}
        "
        ),
    );
}

#[test]
fn what_is_beside_moves_it_when_it_comes_first() {
    unreads_so(
        "
        # In the order in which they are read, and of one stream.
        {id: g, type: r}, {id: h, type: p}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _io.pos, type: u1}}}} => t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: SHARED
        {id: h, type: p}, {id: g, type: r}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _io.pos, type: u1}}}} => all read
        {id: m, type: m}], types: {m: {seq: [{id: h, type: p}, {id: g, type: r}]}, r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _io.pos, type: u1}}}} => all read
        {id: m, type: m, repeat: expr, repeat-expr: 2}], types: {m: {seq: [{id: h, type: p}, {id: g, type: r}]}, r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _io.pos, type: u1}}}} => t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: SHARED
        {id: g, type: r, size: 3}, {id: h, type: p}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _io.pos, type: u1}}}} => all read
        {id: g, type: p}, {id: h, type: p}], types: {p: {instances: {y: {pos: _io.pos, type: u1}, v: {type: u1}}}} => t::p/v <- t::p/v: SHARED, t::p/y <- t::p/y: MOVED
        {id: g, type: p, repeat: expr, repeat-expr: 2}], types: {p: {instances: {y: {pos: _io.pos, type: u1}, v: {type: u1}}}} => t::p/v <- t::p/v: SHARED, t::p/y <- t::p/y: MOVED
        {id: g, type: p, size: 2, repeat: expr, repeat-expr: 2}], types: {p: {instances: {y: {pos: _io.pos, type: u1}, v: {type: u1}}}} => all read
        # Asked for by what comes before that.
        {id: g, type: p}, {id: h, type: r}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {i: {value: _parent.h.v}, y: {pos: _io.pos, type: u1}}}} => t::p/y <- t::p/y: MOVED
        # What an instance reads has its turn with it.
        ], instances: {m: {pos: 0, type: p}, u: {type: u1}}, types: {p: {instances: {y: {pos: _io.pos, type: u1}}}} => all read
        ], instances: {u: {type: u1}, m: {pos: 0, type: p}}, types: {p: {instances: {y: {pos: _io.pos, type: u1}}}} => t::p/y <- t/m: MOVED
        ], instances: {u: {type: u1}, m: {pos: 0, type: p, size: 3}}, types: {p: {instances: {y: {pos: _io.pos, type: u1}}}} => all read
        ], instances: {u: {type: u1}, m: {pos: 0, type: p, size: 3}}, types: {p: {instances: {y: {pos: _root._io.pos, type: u1}}}} => t/u <- t/u: WHERE, t::p/y <- t::p/y: MOVED
        ], instances: {m: {pos: 0, type: p, size: 3}, u: {type: u1}}, types: {p: {instances: {y: {pos: _root._io.pos, type: u1}}}} => t/u <- t/u: WHERE
        {id: b, type: u1}], instances: {x: {pos: 1, type: p}, y: {pos: 1, type: q}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}, q: {instances: {z: {pos: _io.pos, type: u1}}}} => t::p/v <- t::p/v: SHARED, t::q/z <- t::q/z: MOVED
        {id: b, type: u1}], instances: {y: {pos: 1, type: q}, x: {pos: 1, type: p}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}, q: {instances: {z: {pos: _io.pos, type: u1}}}} => t::p/v <- t::p/v: SHARED
        {id: b, type: u1}], instances: {x: {pos: 1, type: p}, y: {pos: _io.pos, type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}} => t/y <- t/y: MOVED, t::p/v <- t::p/v: SHARED
        {id: b, type: u1}], instances: {y: {pos: _io.pos, type: u1}, x: {pos: 1, type: p}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}} => t::p/v <- t::p/v: SHARED
        {id: b, type: r, repeat: expr, repeat-expr: 2}], types: {r: {instances: {y: {pos: _io.pos, type: u1}, x: {pos: 1, type: p}}}, p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}} => t::p/v <- t::p/v: SHARED, t::r/y <- t::r/y: MOVED
        ",
    );
}

#[test]
fn the_stream_of_another_structure_is_moved_so_too() {
    unreads_so(
        "
        # By the instances of that structure, and of what it reads there.
        {id: x, type: q, size: 4}], instances: {k: {pos: x.i, type: u1}}, types: {q: {instances: {v: {type: u1}, i: {value: _io.pos}}}} => t/k <- t/k: MOVED, t::q/v <- t::q/v: WHERE
        {id: x, type: q, size: 4}], instances: {k: {pos: x.i, type: u1}}, types: {q: {instances: {i: {value: _io.pos}, v: {type: u1}}}} => t::q/v <- t::q/v: WHERE
        {id: x, type: q, size: 4}, {id: b, type: u1}], instances: {k: {pos: x.i, type: u1}}, types: {q: {instances: {v: {type: u1}, i: {pos: _io.pos, type: u1}}}} => t/k <- t::q/i: MOVED, t::q/i <- t::q/i: MOVED, t::q/v <- t::q/v: WHERE
        {id: x, type: q, size: 4}, {id: b, type: u1}], instances: {k: {pos: x.i, type: u1}}, types: {q: {instances: {i: {pos: _io.pos, type: u1}, v: {type: u1}}}} => t::q/v <- t::q/v: WHERE
        {id: x, type: p, size: 3}, {id: b, type: u1}], instances: {y: {pos: x._io.pos, type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}} => t/y <- t/y: MOVED, t::p/v <- t::p/v: WHERE
        {id: x, type: p, size: 4}], instances: {y: {pos: x._io.pos, type: u1}}, types: {p: {seq: [{id: q, type: r}]}, r: {instances: {v: {type: u1}}}} => t/y <- t/y: MOVED, t::r/v <- t::r/v: WHERE
        # In turn with what asks.
        {id: b, type: u1}], instances: {y: {pos: x._io.pos, type: u1}, x: {pos: 1, type: p, size: 3}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}} => t::p/v <- t::p/v: WHERE
        {id: b, type: u1}], instances: {x: {pos: 1, type: p, size: 3}, y: {pos: x._io.pos, type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}} => t/y <- t/y: MOVED, t::p/v <- t::p/v: WHERE
        {id: b, type: u1}], instances: {x: {pos: 1, type: p, size: 3}, y: {pos: x._io.pos, type: u1}}, types: {p: {seq: [{id: a, type: u1}, {id: c, type: u1, if: v == 5}], instances: {v: {type: u1}}}} => all read
        {id: h, type: p, size: 2}, {id: a, type: r, size: 2}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _root.a._io.pos, type: u1}}}} => t::r/v <- t::r/v: WHERE
        {id: a, type: r, size: 2}, {id: h, type: p, size: 2}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _root.a._io.pos, type: u1}}}} => t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: WHERE
        # A stream above is moved by what is read of it.
        {id: g, type: far, size: 2}, {id: h, type: p, size: 2}], types: {far: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _root._io.pos - 3, type: u1}}}} => t::far/v <- t::far/v: WHERE
        {id: g, type: far, size: 2}, {id: h, type: p, size: 2}, {id: a, type: r}], types: {far: {instances: {v: {type: u1}}}, r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _root._io.pos - 3, type: u1}}}} => t::far/v <- t::far/v: WHERE, t::r/v <- t::r/v: WHERE
        {id: a, type: r}, {id: g, type: far, size: 2}, {id: h, type: p, size: 2}], types: {far: {instances: {v: {type: u1}}}, r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _root._io.pos - 3, type: u1}}}} => t::far/v <- t::far/v: WHERE, t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: SHARED
        {id: a, type: r}, {id: h, type: p, size: 2}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _root.a._io.pos - 3, type: u1}}}} => t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: SHARED
        {id: g, type: p, size: 2, repeat: expr, repeat-expr: 2}], instances: {}, types: {p: {instances: {y: {pos: _root._io.pos - 3, type: u1}, v: {type: u1}}}} => t::p/v <- t::p/v: WHERE
        {id: a, type: q}, {id: h, type: p, size: 2}], types: {q: {instances: {v: {type: u1}}}, p: {seq: [{id: b, type: q}], instances: {y: {pos: _root._io.pos - 3, type: u1}}}} => t::p/y <- t::p/y: MOVED, t::q/v <- t::q/v: SHARED
        {id: a, type: u1}, {id: h, type: p, size: 3}], types: {p: {instances: {v: {type: u1}, y: {pos: _io.pos + _root._io.pos - 3, type: u1}}}} => t::p/v <- t::p/v: WHERE, t::p/y <- t::p/y: MOVED
        {id: a, type: u1}, {id: h, type: p, size: 3}], types: {p: {instances: {y: {pos: _io.pos + _root._io.pos - 3, type: u1}, v: {type: u1}}}} => t::p/v <- t::p/v: WHERE
        {id: h, type: p, size: 3, repeat: expr, repeat-expr: 2}], types: {p: {instances: {y: {pos: _io.pos + _root._io.pos - 6, type: u1}, v: {type: u1}}}} => t::p/v <- t::p/v: WHERE
        ",
    );
}

#[test]
fn so_it_is_for_what_is_read_in_an_instance() {
    unreads_so(
        "
        # Its fields say where a stream outside stands, as it is named there or
        # handed.
        {id: a, type: u1}, {id: g, type: r}, {id: h, type: p, size: 2}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: 0, type: g}}}, g: {seq: [{id: b, type: u1, if: _root._io.pos == 3}]}} => t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: SHARED
        {id: a, type: u1}, {id: g, type: r}, {id: h, type: p, size: 2}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: 0, type: g}, q: {value: _root._io.pos}}}, g: {seq: [{id: b, type: u1, if: _parent.q == 3}]}} => t::p/y <- t::p/y: LATER, t::r/v <- t::r/v: SHARED
        {id: a, type: u1}, {id: g, type: r}, {id: h, type: p, size: 2}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: 0, type: g}}}, g: {seq: [{id: b, type: u1}, {id: c, type: u1, if: _root._io.eof}]}} => t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: SHARED
        {id: a, type: u1}, {id: g, type: r}, {id: h, type: p, size: 2}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: 0, size: 2, process: xor(_root._io.pos)}}}} => t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: SHARED
        {id: a, type: u1}, {id: g, type: r}, {id: h, type: p, size: 2}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: 0, type: g(_root._io)}}}, g: {params: [{id: s, type: io}], seq: [{id: b, type: u1, if: s.pos == 3}]}} => t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: SHARED
        {id: a, type: u1}, {id: g, type: r}, {id: h, type: p}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: 0, type: g(_root._io)}}}, g: {params: [{id: s, type: io}], seq: [{id: b, type: u1, if: s.pos == 0}]}} => t::r/v <- t::r/v: SHARED
        # Or it is handed the stream itself.
        {id: a, type: u1}, {id: g, type: r}, {id: h, type: p(_io)}], types: {r: {instances: {v: {type: u1}}}, p: {params: [{id: s, type: io}], instances: {y: {pos: s.pos, type: u1}}}} => t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: SHARED
        {id: a, type: u1}, {id: h, type: p(_io)}, {id: g, type: r}], types: {r: {instances: {v: {type: u1}}}, p: {params: [{id: s, type: io}], instances: {y: {pos: s.pos, type: u1}}}} => t::r/v <- t::r/v: WHERE
        {id: a, type: u1}, {id: g, type: r}, {id: h, type: p(_io), size: 2}], types: {r: {instances: {v: {type: u1}}}, p: {params: [{id: s, type: io}], instances: {y: {pos: s.pos - 2, type: u1}}}} => t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: SHARED
        {id: a, type: u1}, {id: h, type: p(_io), size: 2}, {id: g, type: r}], types: {r: {instances: {v: {type: u1}}}, p: {params: [{id: s, type: io}], instances: {y: {pos: s.pos - 2, type: u1}}}} => t::r/v <- t::r/v: WHERE
        {id: a, type: u1}, {id: g, type: r}, {id: h, type: p}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: 0, type: g(_root._io)}}}, g: {params: [{id: s, type: io}], instances: {i: {pos: s.pos, type: u1}}}} => t::g/i <- t::g/i: MOVED, t::r/v <- t::r/v: SHARED
        ",
    );
}

#[test]
fn what_a_field_asked_for_by_then_is_what_it_was() {
    unreads_so(
        "
        # Whatever the file says, itself or by another.
        {id: a, type: u1}, {id: z, type: u1, if: k == 1}, {id: g, type: r}, {id: h, type: p}], instances: {k: {value: _io.pos}}, types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _parent.k, type: u1}}}} => t::r/v <- t::r/v: SHARED
        {id: a, type: u1}, {id: z, type: u1, if: k == 1}, {id: g, type: r}, {id: h, type: p}], instances: {k: {value: j}, j: {value: _io.pos}}, types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _parent.k, type: u1}}}} => t::r/v <- t::r/v: SHARED
        {id: x, type: q, size: 4}], instances: {k: {pos: 1, type: u1, if: x.y == 1}}, types: {q: {seq: [{id: a, type: u1, if: y == 1}], instances: {v: {type: u1}, y: {pos: _io.pos, type: u1}}}} => t::q/v <- t::q/v: WHERE
        # Where it may not have, or where only a part of it was.
        {id: a, type: u1}, {id: z, type: u1, if: a == 2 or k == 1}, {id: g, type: r}, {id: h, type: p}], instances: {k: {value: _io.pos}}, types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _parent.k, type: u1}}}} => t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: SHARED
        {id: a, type: u1}, {id: z, type: u1, if: j == 1}, {id: g, type: r}, {id: h, type: p}], instances: {k: {value: j + _io.pos}, j: {value: _io.pos}}, types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _parent.k, type: u1}}}} => t::p/y <- t::p/y: MOVED, t::r/v <- t::r/v: SHARED
        ",
    );
}

#[test]
fn one_that_goes_back_moves_it_for_what_it_asks_for_next() {
    unreads_so(
        "
        {id: x, type: r}], instances: {v: {type: u1}}, types: {r: {instances: {k: {pos: 1, size: _parent.v + y}, y: {pos: _io.pos, type: u1}}}} => t/v <- t/v: ELSEWHERE, t::r/k <- t/v: ELSEWHERE; t::r/k: instance/that depends on where the stream is, asked for by a field that is begun, t::r/y <- t::r/y: MOVED
        {id: x, type: r}], instances: {v: {type: u1}}, types: {r: {instances: {k: {pos: '_parent.v + y', type: u1}, y: {pos: _io.pos, type: u1}}}} => t/v <- t/v: ELSEWHERE, t::r/k <- t/v: ELSEWHERE, t::r/y <- t::r/y: MOVED
        {id: x, type: r}], instances: {v: {type: u1}}, types: {r: {instances: {k: {pos: 1, type: g(_parent.v + y)}, y: {pos: _io.pos, type: u1}}}, g: {params: [{id: n, type: u1}]}} => t/v <- t/v: ELSEWHERE, t::r/k <- t/v: ELSEWHERE; t::r/k: instance/that depends on where the stream is, asked for by a field that is begun, t::r/y <- t::r/y: MOVED
        {id: x, type: r}], instances: {v: {type: u1}}, types: {r: {instances: {k: {size: _parent.v}, y: {pos: _io.pos, type: u1}}}} => t/v <- t/v: BESIDE, t::r/k <- t/v: BESIDE, t::r/y <- t/v: BESIDE
        {id: x, type: r, size: 4}, {id: b, type: u1}], instances: {v: {type: u1}}, types: {r: {instances: {k: {size: _parent.v}, y: {pos: _root._io.pos - 5, type: u1}}}} => t/v <- t/v: ELSEWHERE, t::r/k <- t::r/k: WHERE, t::r/y <- t::r/y: MOVED
        ",
    );
}

#[test]
fn whose_stream_it_is_says_who_moves_it() {
    unreads_so(
        "
        # Said by another structure, in the turn of what asks for that.
        {id: a, type: u1}], instances: {v: {type: u1}, y: {pos: x.i, type: u1}, x: {pos: 0, size: 2, type: q}}, types: {q: {instances: {i: {value: _parent._io.pos}}}} => t/v <- t/v: WHERE, t/y <- t/y: LATER
        {id: a, type: u1}], instances: {y: {pos: x.i, type: u1}, v: {type: u1}, x: {pos: 0, size: 2, type: q}}, types: {q: {instances: {i: {value: _parent._io.pos}}}} => t/v <- t/v: WHERE, t/y <- t/y: LATER
        {id: a, type: u1}], instances: {x: {pos: 0, size: 2, type: q}, v: {type: u1}, y: {pos: x.i, type: u1}}, types: {q: {instances: {i: {value: _parent._io.pos}}}} => t/v <- t/v: WHERE, t/y <- t/y: LATER
        # Any may move one that is handed.
        {id: a, type: u1}, {id: g, type: r}, {id: h, type: p(_io)}, {id: m, type: k}], types: {k: {instances: {y: {pos: _parent.h.i, type: u1}}}, r: {instances: {v: {type: u1}}}, p: {params: [{id: s, type: io}], instances: {i: {value: s.pos}}}} => t::k/y <- t/m: LATER, t::r/v <- t::r/v: SHARED
        {id: a, type: u1}, {id: h, type: p(_io)}, {id: g, type: r}, {id: m, type: k}], types: {k: {instances: {y: {pos: _parent.h.i, type: u1}}}, r: {instances: {v: {type: u1}}}, p: {params: [{id: s, type: io}], instances: {i: {value: s.pos}}}} => t::k/y <- t/m: LATER, t::r/v <- t::r/v: SHARED
        # What another says is not said here.
        {id: m, type: z(_io)}, {id: g, type: r}, {id: h, type: p, size: 2}], types: {z: {params: [{id: s, type: io}], instances: {i: {value: s.pos}}}, r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _io.pos, type: u1}}}} => t::r/v <- t::r/v: SHARED
        {id: g, type: r}, {id: h, type: p, size: 2}], types: {r: {instances: {v: {type: u1}}}, p: {instances: {y: {pos: _io.pos, type: u1}, i: {value: _root._io.pos}}}} => t::r/v <- t::r/v: SHARED
        # A field that asks for it in its turn has it where it stands.
        {id: x, type: p, size: 3}, {id: z, type: u1, if: k == 4}], instances: {k: {pos: x._io.pos, type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}}}} => t::p/v <- t::p/v: WHERE
        {id: x, type: p, size: 3}, {id: z, type: u1, if: k == 4}], instances: {k: {pos: x.w, type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {v: {type: u1}, w: {value: _io.pos}}}} => t::p/v <- t::p/v: WHERE
        ",
    );
}

#[test]
fn what_is_computed_beside_may_ask_first() {
    unreads_so(
        "
        # Before the turn of the first of them, or of one that starts there.
        {id: a, type: a}, {id: x, type: t2}], types: {a: {instances: {i: {value: _parent.x.u}}}, t2: {instances: {w: {type: u1}, u: {type: u1}}}} => t::t2/u <- t::t2/u: SEVERAL, t::t2/w <- t::t2/w: SEVERAL
        {id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {value: _parent.x.u}}}, t2: {instances: {w: {type: u1}, u: {type: u1}}}} => t::t2/u <- t::t2/u: SEVERAL, t::t2/w <- t::t2/w: SEVERAL
        {id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {value: _parent.x.u}}}, t2: {instances: {w: {pos: _io.pos, type: u1}, u: {type: u1}}}} => t::t2/w <- t::t2/w: MOVED
        {id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {pos: _parent.x.u, type: u1}}}, t2: {instances: {w: {pos: _io.pos, type: u1}, u: {type: u1}}}} => t::t2/w <- t::t2/w: MOVED
        {id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {pos: _parent.x.u, type: u1}}}, t2: {instances: {w: {type: u1}, u: {type: u1}}}} => t::a/i <- t::t2/u: SEVERAL, t::t2/u <- t::t2/u: SEVERAL, t::t2/w <- t::t2/w: SEVERAL
        {id: x, type: h, repeat: expr, repeat-expr: 2}], types: {h: {seq: [{id: x, type: t2, size: 2}, {id: a, type: a}]}, a: {instances: {i: {value: '_root.x[1].x.u'}}}, t2: {instances: {w: {type: u1}, u: {type: u1}}}} => t::t2/u <- t::t2/u: SEVERAL, t::t2/w <- t::t2/w: SEVERAL
        {id: a, type: a}], instances: {x: {pos: 1, type: t2}}, types: {a: {instances: {i: {value: _parent.x.u}}}, t2: {instances: {w: {type: u1}, u: {type: u1}}}} => t::t2/u <- t::t2/u: SHARED, t::t2/w <- t::t2/w: SHARED
        {id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {value: _parent.x.y}}}, t2: {instances: {w: {type: u1}, y: {pos: _io.pos, type: u1}}}} => t::t2/y <- t::t2/y: MOVED
        # What says where they start, itself or by another, may be after it.
        {id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {value: _parent.x.u}}}, t2: {instances: {y: {pos: _io.pos, type: u1}, w: {type: u1}, u: {type: u1}}}} => t::t2/u <- t::t2/u: SEVERAL, t::t2/w <- t::t2/w: SEVERAL, t::t2/y <- t::t2/y: MOVED
        {id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {value: _parent.x.u}}}, t2: {instances: {k: {pos: j, type: u1}, j: {value: _io.pos}, u: {type: u1}, w: {type: u1}}}} => t::t2/k <- t::t2/k: MOVED
        {id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {value: _parent.x.u}}}, t2: {instances: {k: {pos: j, type: u1}, j: {value: _io.pos}, w: {type: u1}, u: {type: u1}}}} => t::t2/k <- t::t2/k: MOVED, t::t2/u <- t::t2/u: SEVERAL, t::t2/w <- t::t2/w: SEVERAL
        # For the first of them, and in its turn.
        {id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {value: _parent.x.w}}}, t2: {instances: {w: {type: u1}, u: {type: u1}}}} => all read
        {id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {value: _parent.x.w}}}, t2: {instances: {w: {type: u1}, y: {pos: _io.pos, type: u1}}}} => all read
        # Once the structure has had its turn.
        {id: x, type: t2, size: 4}], instances: {k: {value: x.u}}, types: {t2: {instances: {w: {type: u1}, u: {type: u1}}}} => all read
        {id: x, type: t2, size: 4}, {id: a, type: a}], types: {a: {instances: {i: {value: _parent.x.u}}}, t2: {instances: {w: {type: u1}, u: {type: u1}}}} => all read
        {id: m, type: h}], types: {h: {seq: [{id: x, type: t2, size: 4}, {id: a, type: a}]}, a: {instances: {i: {value: _parent.x.u}}}, t2: {instances: {w: {type: u1}, u: {type: u1}}}} => all read
        {id: x, type: t2, size: 2, repeat: expr, repeat-expr: 2}, {id: a, type: a}], types: {a: {instances: {i: {value: '_parent.x[0].u'}}}, t2: {instances: {w: {type: u1}, u: {type: u1}}}} => all read
        {id: x, type: t2, size: 2, repeat: expr, repeat-expr: 2}], instances: {i: {value: 'x[0].u'}}, types: {t2: {instances: {w: {type: u1}, u: {type: u1}}}} => all read
        # One that is computed says where the last starts.
        {id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {value: _parent.x.w}}}, t2: {instances: {v: {value: u}, w: {type: u1}, u: {type: u1}}}} => t::t2/u <- t::t2/u: SEVERAL, t::t2/w <- t::t2/w: SEVERAL
        ",
    );
}

#[test]
fn what_is_computed_around_may_ask_for_one_by_then() {
    unreads_so(
        "
        # For one of the type, that is written before it: another is read between,
        # or the stream is put back.
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {h: {type: u1}, i: {pos: _parent.w % 4, type: u1}, u: {type: u1}, v: {type: u1}}}} => t::p/h <- t::p/h: SEVERAL, t::p/i <- t::p/v: SEVERAL, t::p/u <- t::p/u: SEVERAL, t::p/v <- t::p/v: SEVERAL
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {pos: _parent.w % 4, type: u1}, v: {type: u1}, u: {type: u1}}}} => t::p/i <- t::p/v: SEVERAL, t::p/u <- t::p/u: SEVERAL, t::p/v <- t::p/v: SEVERAL
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {pos: _parent.w % 4, type: u1}, u: {type: u1}, v: {type: u1}}}} => t::p/i <- t::p/v: SEVERAL, t::p/u <- t::p/u: SEVERAL, t::p/v <- t::p/v: SEVERAL
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {value: _parent.w % 4}, u: {type: u1}, v: {type: u1}}}} => t::p/u <- t::p/u: SEVERAL, t::p/v <- t::p/v: SEVERAL
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {pos: 0, type: u1, if: _parent.w == 2}, v: {type: u1}, u: {type: u1}}}} => t::p/i <- t::p/v: SEVERAL, t::p/u <- t::p/u: SEVERAL, t::p/v <- t::p/v: SEVERAL
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {pos: 0, type: u1, if: _parent.w == 2}, u: {type: u1}, v: {type: u1}}}} => t::p/i <- t::p/v: SEVERAL, t::p/u <- t::p/u: SEVERAL, t::p/v <- t::p/v: SEVERAL
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: x + 1}, x: {value: g.v}}, types: {p: {instances: {i: {value: _parent.w % 4}, u: {type: u1}, v: {type: u1}}}} => t::p/u <- t::p/u: SEVERAL, t::p/v <- t::p/v: SEVERAL
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {u: {type: u1}, i: {pos: _parent.w % 4, type: u1}, v: {type: u1}}}} => t::p/i <- t::p/v: SEVERAL, t::p/u <- t::p/u: SEVERAL, t::p/v <- t::p/v: SEVERAL
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {u: {type: u1}, i: {pos: _parent.w % 4, type: u1}, v: {type: u1}, x: {type: u1}}}} => t::p/i <- t::p/v: SEVERAL, t::p/u <- t::p/u: SEVERAL, t::p/v <- t::p/v: SEVERAL, t::p/x <- t::p/x: SEVERAL
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {value: u + _parent.w}, v: {type: u1}, u: {type: u1}}}} => t::p/u <- t::p/u: SEVERAL, t::p/v <- t::p/v: SEVERAL
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {value: _parent.w + u}, u: {type: u1}, v: {type: u1}}}} => t::p/u <- t::p/u: SEVERAL, t::p/v <- t::p/v: SEVERAL
        # It is asked for at the place of another.
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {pos: 0, size: _parent.w}, v: {type: u1}}}} => t::p/i <- t::p/v: ELSEWHERE, t::p/v <- t::p/v: ELSEWHERE
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {pos: 0, size: _parent.w}, v: {type: u1}, u: {type: u1}}}} => t::p/i <- t::p/v: SEVERAL, t::p/u <- t::p/u: SEVERAL, t::p/v <- t::p/v: SEVERAL
        # It is the next one anyway: only what is said between is not known.
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {u: {type: u1}, i: {value: _parent.w % 4}, v: {type: u1}}}} => all read
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {value: _parent.w % 4}, v: {type: u1}, y: {pos: _io.pos, type: u1}}}} => all read
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {pos: _parent.w % 4, type: u1}, y: {pos: _io.pos, type: u1}, v: {type: u1}}}} => t::p/y <- t::p/y: MOVED
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {pos: _parent.w % 4, type: u1}, v: {type: u1}}}} => all read
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {value: _parent.w % 4}, v: {type: u1}, u: {type: u1}}}} => all read
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {u: {type: u1}, i: {value: _parent.w % 4}, y: {pos: _io.pos, type: u1}, v: {type: u1}}}} => t::p/y <- t::p/y: MOVED
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {u: {type: u1}, y: {pos: _io.pos, type: u1}, i: {value: _parent.w % 4}, v: {type: u1}}}} => all read
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {value: _parent.w % 4}, y: {pos: _io.pos, type: u1}, v: {type: u1}}}} => t::p/y <- t::p/y: MOVED
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {pos: _parent.w % 4, type: u1}, v: {type: u1}, y: {pos: _io.pos, type: u1}}}} => t::p/y <- t::p/y: MOVED
        # What asks for it is of another structure, and has its turn after.
        {id: z, type: u1}, {id: g, type: p, size: 3}, {id: h, type: q}], instances: {w: {value: g.v}}, types: {p: {instances: {u: {type: u1}, v: {type: u1}}}, q: {instances: {i: {value: _parent.w % 4}}}} => all read
        # What is written after it asks for nothing new.
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {u: {type: u1}, v: {type: u1}, i: {value: _parent.w % 4}}}} => all read
        {id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}, x: {type: u1}}, types: {p: {instances: {v: {type: u1}, i: {pos: _parent.w % 4, type: u1}}}} => all read
        ",
    );
}

#[test]
fn what_is_computed_inside_may_ask_first() {
    unreads_so(
        "
        # For the first of them: nothing changes but for what says where the stream
        # stands by its turn.
        {id: b, type: u1}, {id: f1, type: p1, size: 4}], instances: {q: {type: u2be}, f0: {type: u1}}, types: {p1: {seq: [{id: z, type: u1}], instances: {i: {value: '_parent.q'}}}} => all read
        {id: b, type: u1}, {id: f0, type: p0, size: 4}], instances: {s: {type: u1}, f1: {type: u1}}, types: {p0: {seq: [{id: z, type: u1}], instances: {w: {value: '_parent.s'}}}} => all read
        {id: f0, type: p0, size: 1}], instances: {k: {pos: 0, type: p0, size: 1}, s: {type: u1}, f1: {type: u1}}, types: {p0: {instances: {w: {value: '_parent.s'}}}} => all read
        {id: a, type: u1}], instances: {k: {pos: 0, type: p0, size: 1}, s: {type: u1}, f1: {type: u1}}, types: {p0: {instances: {w: {value: '_parent.s'}}}} => all read
        {id: f0, type: p0, size: 1}], instances: {s: {type: u1}, f1: {type: u1}}, types: {p0: {seq: [{id: a, type: u1}], instances: {w: {value: 'a == 1 ? _parent.s : 0'}}}} => all read
        {id: f0, type: p0, size: 1}], instances: {s: {type: u1}, y: {pos: _io.pos, type: u1}, f1: {type: u1}}, types: {p0: {instances: {w: {value: '_parent.s'}}}} => t/y <- t/y: MOVED
        {id: f0, type: p0, size: 1}], instances: {y: {pos: _io.pos, type: u1}, s: {type: u1}, f1: {type: u1}}, types: {p0: {instances: {w: {value: '_parent.s'}}}} => t/y <- t/y: MOVED
        # For another, or for several.
        {id: b, type: u1}, {id: f0, type: p0, size: 4}], instances: {f1: {type: u1}, s: {type: u1}}, types: {p0: {seq: [{id: z, type: u1}], instances: {w: {value: '_parent.s'}}}} => t/f1 <- t/f1: SEVERAL, t/s <- t/s: SEVERAL
        {id: f0, type: p0, size: 1}], instances: {s: {type: u1}, f1: {type: u1}, g: {type: u1}}, types: {p0: {instances: {w: {value: '_parent.f1 + _parent.s'}}}} => t/f1 <- t/f1: SEVERAL, t/g <- t/g: SEVERAL, t/s <- t/s: SEVERAL
        {id: f0, type: p0, size: 1}], instances: {s: {type: u1}, f1: {type: u1}, g: {type: u1}}, types: {p0: {instances: {w: {value: '_parent.s + _parent.f1'}}}} => t/f1 <- t/f1: SEVERAL, t/g <- t/g: SEVERAL, t/s <- t/s: SEVERAL
        {id: a, type: u1}], instances: {k: {pos: 0, type: p0, size: 1}, f1: {type: u1}, s: {type: u1}}, types: {p0: {instances: {w: {value: '_parent.s'}}}} => t/f1 <- t/f1: SEVERAL, t/s <- t/s: SEVERAL
        {id: a, type: u1}], instances: {f1: {type: u1}, k: {pos: 0, type: p0, size: 1}, s: {type: u1}}, types: {p0: {instances: {w: {value: '_parent.s'}}}} => t/f1 <- t/f1: SEVERAL, t/s <- t/s: SEVERAL
        {id: a, type: u1}], instances: {f1: {type: u1}, k: {pos: 0, type: p0, size: 1}, s: {type: u1}, g: {type: u1}}, types: {p0: {instances: {w: {value: '_parent.g'}}}} => t/f1 <- t/f1: SEVERAL, t/g <- t/g: SEVERAL, t/s <- t/s: SEVERAL
        {id: f0, type: p0, size: 1}], instances: {s: {size: f1}, f1: {type: u1}}, types: {p0: {instances: {w: {value: '_parent.s.size'}}}} => t/f1 <- t/f1: SEVERAL, t/s <- t/s: SEVERAL
        {id: f0, type: p0, size: 1}], instances: {s: {size: f1}, f1: {type: u1}}, types: {p0: {instances: {w: {value: '_parent.f1'}}}} => t/f1 <- t/f1: SEVERAL, t/s <- t/s: SEVERAL
        # At the place of an instance: the stream is put back.
        {id: x, type: p}], instances: {w: {type: u1}, u: {type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {k: {pos: _parent.w % 4, type: u1}}}} => t/u <- t/u: SEVERAL, t/w <- t/w: SEVERAL, t::p/k <- t/w: SEVERAL
        ",
    );
}

#[test]
fn one_that_names_the_stream_may_have_moved_it() {
    unreads_so(
        "
        # One of what its fields read names its stream.
        {id: a, type: u1}, {id: x, type: p, size: 2}], instances: {y: {pos: _io.pos, type: u1}}, types: {p: {seq: [{id: b, type: u1}], instances: {w: {io: _root._io, type: u1}}}} => t/y <- t/y: MOVED, t::p/w <- t::p/w: TAKES
        {id: a, type: u1}, {id: x, type: p, size: 2}], instances: {y: {pos: _io.pos, type: u1}}, types: {p: {seq: [{id: b, type: u1}], instances: {w: {io: _parent._io, type: u1}}}} => t/y <- t/y: MOVED, t::p/w <- t::p/w: TAKES
        {id: a, type: u1}, {id: x, type: p, size: 2}], instances: {y: {value: _io.pos}, s: {pos: y, type: u1}}, types: {p: {seq: [{id: b, type: u1}], instances: {w: {io: _parent._io, type: u1}}}} => t/s <- t/s: MOVED, t::p/w <- t::p/w: TAKES
        {id: a, type: u1}], instances: {m: {pos: 1, size: 2, type: p}, y: {pos: _io.pos, type: u1}}, types: {p: {seq: [{id: b, type: u1}], instances: {w: {io: _root._io, type: u1}}}} => t/y <- t/y: MOVED, t::p/w <- t::p/w: TAKES
        # One of what is read beside, or there in some files only.
        {id: a, type: u1}, {id: x, type: p, size: 2}, {id: c, type: q}], types: {q: {seq: [{id: b, type: u1}], instances: {y: {pos: _io.pos, type: u1}}}, p: {seq: [{id: b, type: u1}], instances: {w: {io: _root._io, type: u1}}}} => t::p/w <- t::p/w: TAKES, t::q/y <- t::q/y: MOVED
        {id: a, type: u1}, {id: m, type: p, size: 2, if: a == 1}, {id: v, type: u1}], instances: {y: {pos: _io.pos, type: u1}}, types: {p: {seq: [{id: b, type: u1}], instances: {w: {io: _root._io, type: u1, if: b == 3}}}} => t/y <- t/y: MOVED, t::p/w <- t::p/w: TAKES
        {id: a, type: u1}, {id: y, type: 'q(_io)', size: 2}], instances: {i: {pos: _io.pos, type: u1}}, types: {q: {params: [{id: s, type: io}], seq: [{id: b, type: u1}], instances: {w: {io: s, type: u1}}}} => t/i <- t/i: MOVED, t::q/w <- t::q/w: TAKES
        # It is asked for before, whatever its turn.
        {id: a, type: u1}, {id: x, type: q}, {id: m, type: p, size: 2}], types: {q: {instances: {k: {value: _parent.m.w}, y: {pos: _io.pos, type: u1}}}, p: {seq: [{id: b, type: u1}], instances: {w: {io: _root._io, type: u1}}}} => t::p/w <- t::p/w: TAKES, t::q/y <- t::q/y: MOVED
        {id: a, type: u1}], instances: {k: {value: m.w}, y: {pos: _io.pos, type: u1}, m: {pos: 1, size: 2, type: p}}, types: {p: {seq: [{id: b, type: u1}], instances: {w: {io: _root._io, type: u1}}}} => t/y <- t/y: MOVED, t::p/w <- t::p/w: TAKES
        # The stream of another structure is named, by both.
        {id: a, type: u1}, {id: x, type: q, size: 2}, {id: m, type: p, size: 2}], instances: {y: {pos: x._io.pos, type: u1}}, types: {q: {seq: [{id: a, type: u1}]}, p: {seq: [{id: b, type: u1}], instances: {w: {io: _root.x._io, type: u1}}}} => t/y <- t/y: MOVED, t::p/w <- t::p/w: TAKES
        # From the bytes of the instance, its size or what it is handed.
        {id: a, type: u1}, {id: m, type: p, size: 2}, {id: x, type: q, size: 2}], instances: {y: {pos: 0, size: 5, type: r}}, types: {q: {seq: [{id: d, type: u1}]}, r: {seq: [{id: c, size: _root.x._io.pos}]}, p: {seq: [{id: b, type: u1}], instances: {w: {io: _root.x._io, type: u1}}}} => t/y <- t/y: MOVED, t::p/w <- t::p/w: TAKES
        {id: a, type: u1}, {id: m, type: p, size: 2}, {id: x, type: q, size: 2}], instances: {y: {pos: 0, size: x._io.pos}}, types: {q: {seq: [{id: d, type: u1}]}, p: {seq: [{id: b, type: u1}], instances: {w: {io: _root.x._io, type: u1}}}} => t/y <- t/y: MOVED, t::p/w <- t::p/w: TAKES
        {id: a, type: u1}, {id: m, type: p, size: 2}, {id: x, type: q, size: 2}], instances: {y: {pos: 0, size: 5, type: 'r(x._io.pos)'}}, types: {q: {seq: [{id: d, type: u1}]}, r: {params: [{id: n, type: u4}], seq: [{id: c, size: n}]}, p: {seq: [{id: b, type: u1}], instances: {w: {io: _root.x._io, type: u1}}}} => t/y <- t/y: MOVED, t::p/w <- t::p/w: TAKES
        {id: a, type: u1}, {id: m, type: p, size: 2}, {id: x, type: q, size: 2}], instances: {y: {pos: 0, size: 5, if: x._io.pos == 1}}, types: {q: {seq: [{id: d, type: u1}]}, p: {seq: [{id: b, type: u1}], instances: {w: {io: _root.x._io, type: u1}}}} => t/y <- t/y: MOVED, t::p/w <- t::p/w: TAKES
        ",
    );
}
