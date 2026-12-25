//! Instances with no position that nothing asks for where the sequence is
//! read: whoever writes the data asks for the instances one after the other,
//! and each of these is read where the stream stands by then. The values are
//! those of Kaitai's reader in Python.

use trame_testing::engines::reads;

#[test]
fn each_starts_where_the_last_one_asked_for_ended() {
    // Another may ask for one before its turn: it is read from there, and a
    // place that was about to be gone to is gone back from.
    reads(
        r#"
        seq: [{id: z, type: u1}], instances: {a: {pos: 0, type: u1, if: w == 2}, y: {pos: _io.pos, type: u1}, w: {type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"a":1,"y":3,"w":2}
        seq: [{id: z, type: u1}], instances: {v: {value: w}, u: {type: u1}, w: {type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"v":2,"u":3,"w":2}
        seq: [{id: z, type: u1}], instances: {k: {pos: y, type: u1}, w: {type: u1}, y: {pos: _io.pos, type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"k":3,"w":2,"y":2}
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, x: {pos: _io.pos, type: u1}, u: {type: u2be}, y: {pos: _io.pos, type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"w":2,"x":3,"u":772,"y":5}
        seq: [{id: z, type: u1}], instances: {y: {pos: x - 1, type: u1}, w: {type: u1}, x: {type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"y":2,"w":2,"x":2}
        seq: [{id: z, type: u1}], instances: {y: {pos: x + w, type: u1}, w: {type: u1}, x: {type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"y":6,"w":3,"x":2}
        seq: [{id: z, type: u1}], instances: {y: {pos: _io.pos + w, type: u1}, w: {type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"y":4,"w":2}
        seq: [{id: z, type: u1}], instances: {y: {pos: w + _io.pos, type: u1}, w: {type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"y":5,"w":2}
        seq: [{id: z, type: u1}], instances: {u: {type: u1}, w: {type: u1}, q: {pos: 0, type: q}}, types: {q: {instances: {v: {value: _parent.w}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"u":2,"w":3,"q":{"v":3}}
        seq: [{id: z, type: u1}, {id: q, type: q}], instances: {w: {type: u1}}, types: {q: {instances: {v: {value: _parent.w}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"q":{"v":2},"w":2}
        seq: [{id: x, type: p, size: 4}, {id: b, type: u1}], types: {p: {seq: [{id: z, type: u1}], instances: {w: {type: u1}, y: {pos: _io.pos, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"z":1,"w":2,"y":3},"b":5}
        seq: [{id: z, type: u1}], instances: {w: {type: u1, if: z == 2}, y: {pos: _io.pos, type: u1}, x: {type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"y":2,"x":2}
        seq: [{id: z, type: u1}], instances: {w: {type: u1, if: z == 1}, y: {pos: _io.pos, type: u1}, x: {type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"w":2,"y":3,"x":3}
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, y: {pos: 0, type: u1, if: _io.eof}} => 01 02 => {"z":1,"w":2,"y":1}
        => 01 02 03 => {"z":1,"w":2}
        seq: [{id: z, type: u1}], instances: {y: {pos: 'z == 1 ? w : 0', type: u1}, w: {type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"y":3,"w":2}
        seq: [{id: z, type: u1}], instances: {y: {pos: 'z == 1 ? w : 0', type: u1}, k: {pos: _io.pos, type: u1}, w: {type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"y":3,"k":2,"w":2}
        seq: [{id: z, type: u1}], instances: {y: {pos: 0, type: u1, if: z == 1 and w == 2}, w: {type: u1}, k: {pos: _io.pos, type: u1}, u: {type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"y":1,"w":2,"k":3,"u":3}
        seq: [{id: z, type: u1}, {id: s, type: s, size: 3}], instances: {y: {io: s._io, pos: w - 5, type: u1}, w: {type: u1}, u: {type: u1}}, types: {s: {seq: [{id: q, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"z":1,"s":{"q":2},"y":2,"w":5,"u":6}
        seq: [{id: z, type: u1}], instances: {a: {pos: b % 3, type: u1}, b: {pos: 0, type: u1, if: w == 2}, w: {type: u1}, u: {type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"a":2,"b":1,"w":2,"u":2}
        "#,
    );
}

#[test]
fn what_is_said_from_the_place_of_another_is_no_turn() {
    // At the place of another it stands there, whatever was read before.
    reads(
        r#"
        seq: [{id: z, type: u1}], instances: {v: {value: q.w}, u: {type: u1}, w: {type: u1}, q: {pos: 0, type: q}}, types: {q: {seq: [{id: w, type: u1}]}} => 01 02 03 04 05 06 07 08 => {"z":1,"v":1,"u":2,"w":3,"q":{"w":1}}
        # not computed: ['v (t/v)']
        seq: [{id: z, type: u1}], instances: {a: {pos: 3, size: v}, v: {value: _io.pos}, y: {pos: v, type: u1}, w: {type: u1}} => 01 02 03 04 05 06 07 08 09 0a => {"z":1,"a":"040506","y":4,"w":2}
        # not computed: ['v (t/v)']
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, a: {pos: 3, size: v}, v: {value: _io.pos}, y: {pos: v, type: u1}} => 01 02 03 04 05 06 07 08 09 0a => {"z":1,"w":2,"a":"040506","y":4}
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, a: {pos: 3, size: _io.pos}, y: {pos: _io.pos, type: u1}} => 01 02 03 04 05 06 07 08 09 0a => {"z":1,"w":2,"a":"040506","y":3}
        seq: [{id: z, type: u1}, {id: s, type: s, size: 3}], instances: {b: {io: s._io, pos: 0, size: w, repeat: expr, repeat-expr: z}, w: {type: u1}, u: {type: u1}}, types: {s: {seq: [{id: q, type: u1}]}} => 01 02 03 04 01 06 07 08 => {"z":1,"s":{"q":2},"b":["02"],"w":1,"u":6}
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, l: {pos: 3, type: s(_io.pos), repeat: expr, repeat-expr: 2}, y: {pos: 'l[1].v', type: u1}}, types: {s: {params: [{id: p, type: u4}], seq: [{id: q, type: u1}], instances: {v: {value: p}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"w":2,"l":[{"q":4,"v":3},{"q":5,"v":4}],"y":5}
        "#,
    );
}

#[test]
fn what_goes_on_from_one_that_is_left_out_is_too() {
    // Where it would have ended is not known: Kaitai stops there.
    reads(
        r#"
        seq: [{id: z, type: u1}], instances: {w: {size: 9}, y: {pos: _io.pos + 2, type: u1}} => 01 02 03 04 05 => {"z":1}
        seq: [{id: z, type: u1}], instances: {w: {size: 2}, y: {pos: _io.pos + 1, type: u1}} => 01 02 03 04 05 => {"z":1,"w":"0203","y":5}
        "#,
    );
}

#[test]
fn one_that_starts_there_may_say_it() {
    // It is asked for where the last one ended, and starts there.
    reads(
        r#"
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, u: {type: u1, if: _io.pos == 2}} => 01 02 03 04 05 06 07 08 => {"z":1,"w":2,"u":3}
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, x: {type: u1, if: _io.pos != 2}, u: {type: u1, if: _io.pos == 2}} => 01 02 03 04 05 06 07 08 => {"z":1,"w":2,"u":3}
        seq: [{id: z, type: u1}], instances: {w: {type: u1, if: _io.pos == 1}, u: {type: u1, if: _io.pos == 2}, y: {pos: _io.pos, type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"w":2,"u":3,"y":4}
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, u: {type: p(_io.pos)}, y: {pos: _io.pos + 1, type: u1}}, types: {p: {params: [{id: h, type: u4}], seq: [{id: a, size: h}]}} => 01 02 03 04 05 06 07 08 => {"z":1,"w":2,"u":{"a":"0304"},"y":6}
        # not computed: ['v (t/v)']
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, u: {size: v, repeat: expr, repeat-expr: 2}, v: {value: _io.pos}, y: {pos: _io.pos, type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"w":2,"u":["0304","0506"],"y":7}
        # not computed: ['v (t/v)']
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, u: {size: 1, repeat: expr, repeat-expr: v}, v: {value: _io.pos}, y: {pos: _io.pos, type: u1}} => 01 02 03 04 05 06 07 08 => {"z":1,"w":2,"u":["03","04"],"y":5}
        "#,
    );
}

#[test]
fn who_asks_later_changes_nothing() {
    // What reads the structure last, and what is read later in it, ask
    // once it has its turn.
    reads(
        r#"
        seq: [{id: z, type: u1}, {id: x, type: p}], instances: {k: {pos: x.w % 2, type: u1}}, types: {p: {seq: [{id: z, type: u1}], instances: {w: {type: u1}, y: {pos: _io.pos, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"x":{"z":2,"w":3,"y":4},"k":2}
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, y: {pos: _io.pos, type: u1}, q: {pos: 0, type: q}}, types: {q: {instances: {v: {value: _parent.y}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"w":2,"y":3,"q":{"v":3}}
        "#,
    );
}

#[test]
fn what_an_element_says_is_of_when_it_was_read() {
    // An element that is read again says where its own stream stood.
    reads(
        r#"
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, l: {pos: 2, type: s, repeat: expr, repeat-expr: 3}, y: {pos: 'l[z].a + _io.pos', type: u1}}, types: {s: {seq: [{id: a, type: u1, if: _io.pos > 1}]}} => 01 02 03 01 05 06 07 08 => {"z":1,"w":2,"l":[{"a":3},{"a":1},{"a":5}],"y":1}
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, l: {pos: 2, type: s(_io.pos), repeat: expr, repeat-expr: 3}, y: {pos: 'l[z].v + _io.pos', type: u1}}, types: {s: {params: [{id: h, type: u4}], seq: [{id: a, type: u1}], instances: {v: {value: h}}}} => 01 02 00 01 05 06 07 08 => {"z":1,"w":2,"l":[{"a":0,"v":2},{"a":1,"v":3},{"a":5,"v":4}],"y":6}
        seq: [{id: z, type: u1}], instances: {w: {type: u1}, l: {pos: 2, size: _io.pos, repeat: expr, repeat-expr: 3}, y: {pos: 'l[z].size + _io.pos', type: u1}} => 01 02 00 01 05 06 07 08 01 02 00 01 05 06 07 08 => {"z":1,"w":2,"l":["0001","05060708","0102000105060708"],"y":7}
        seq: [{id: z, type: u1}, {id: l, size: _io.pos, repeat: expr, repeat-expr: 3}], instances: {w: {type: u1}, y: {pos: 'l[z].size + _io.pos', type: u1}} => 01 02 00 01 05 06 07 08 01 02 00 01 05 06 07 08 => {"z":1,"l":["02","0001","05060708"],"w":1,"y":1}
        "#,
    );
}

#[test]
fn who_is_computed_beside_changes_nothing_by_then() {
    // Something computed in another structure asks for the first of them
    // before they are read, or for the last of them once they are.
    reads(
        r#"
        seq: [{id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {value: _parent.x.w}}}, t2: {instances: {w: {type: u1}, u: {type: u1}}}} => 01 04 05 06 07 08 => {"a":{"i":1},"x":{"w":1,"u":4}}
        seq: [{id: x, type: t2, size: 4}, {id: a, type: a}], types: {a: {instances: {i: {value: _parent.x.u}}}, t2: {instances: {w: {type: u1}, u: {type: u1}}}} => 01 04 05 06 07 08 => {"x":{"w":1,"u":4},"a":{"i":4}}
        seq: [{id: m, type: h}], types: {h: {seq: [{id: x, type: t2, size: 4}, {id: a, type: a}]}, a: {instances: {i: {value: _parent.x.u}}}, t2: {instances: {w: {type: u1}, u: {type: u1}}}} => 01 04 05 06 07 08 => {"m":{"x":{"w":1,"u":4},"a":{"i":4}}}
        seq: [{id: x, type: t2, size: 2, repeat: expr, repeat-expr: 2}], instances: {i: {value: "x[0].u"}}, types: {t2: {instances: {w: {type: u1}, u: {type: u1}}}} => 01 04 05 06 07 08 => {"x":[{"w":1,"u":4},{"w":5,"u":6}],"i":4}
        seq: [{id: a, type: a}, {id: x, type: t2, size: 4}], types: {a: {instances: {i: {value: _parent.x.w}}}, t2: {instances: {w: {type: u1}, y: {pos: _io.pos, type: u1}}}} => 01 04 05 06 07 08 => {"a":{"i":1},"x":{"w":1,"y":4}}
        "#,
    );
}

#[test]
fn one_that_is_asked_for_through_another_structure_is_the_next() {
    // It is read where it would be, by one that is written before it and
    // names what is computed around.
    reads(
        r#"
        seq: [{id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {u: {type: u1}, i: {value: _parent.w % 4}, v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"g":{"u":2,"i":3,"v":3},"w":3}
        seq: [{id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {u: {type: u1}, v: {type: u1}, i: {value: _parent.w % 4}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"g":{"u":2,"v":3,"i":3},"w":3}
        seq: [{id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {value: _parent.w % 4}, v: {type: u1}, y: {pos: _io.pos, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"g":{"i":2,"v":2,"y":3},"w":2}
        seq: [{id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {pos: _parent.w % 4, type: u1}, v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"g":{"i":3,"v":2},"w":2}
        seq: [{id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {i: {value: _parent.w % 4}, v: {type: u1}, u: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"g":{"i":2,"v":2,"u":3},"w":2}
        seq: [{id: z, type: u1}, {id: g, type: p}], instances: {w: {value: g.v}}, types: {p: {instances: {u: {type: u1}, y: {pos: _io.pos, type: u1}, i: {value: _parent.w % 4}, v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"g":{"u":2,"y":3,"i":3,"v":3},"w":3}
        seq: [{id: z, type: u1}, {id: g, type: p, size: 3}, {id: h, type: q}], instances: {w: {value: g.v}}, types: {p: {instances: {u: {type: u1}, v: {type: u1}}}, q: {instances: {i: {value: _parent.w % 4}}}} => 01 02 03 04 05 06 07 08 => {"z":1,"g":{"u":2,"v":3},"h":{"i":3},"w":3}
        "#,
    );
}

#[test]
fn what_is_computed_inside_asks_for_the_first() {
    // It is read before the turn of any, and is the first of them anyway.
    reads(
        r#"
        seq: [{id: b, type: u1}, {id: f1, type: p1, size: 4}], instances: {q: {type: u2be}, f0: {type: u1}}, types: {p1: {seq: [{id: z, type: u1}], instances: {i: {value: "_parent.q"}}}} => 00 02 01 02 02 03 01 03 02 01 04 01 03 01 01 04 01 02 => {"b":0,"f1":{"z":2,"i":769},"q":769,"f0":3}
        seq: [{id: b, type: u1}, {id: f0, type: p0, size: 4}], instances: {s: {type: u1}, f1: {type: u1}}, types: {p0: {seq: [{id: z, type: u1}], instances: {w: {value: "_parent.s"}}}} => 02 02 01 00 05 04 00 05 00 03 05 01 02 01 05 02 05 03 02 03 01 05 04 => {"b":2,"f0":{"z":2,"w":4},"s":4,"f1":0}
        seq: [{id: f0, type: p0, size: 1}], instances: {k: {pos: 0, type: p0, size: 1}, s: {type: u1}, f1: {type: u1}}, types: {p0: {instances: {w: {value: "_parent.s"}}}} => 02 03 01 00 05 04 00 05 00 03 05 01 02 01 05 02 05 03 02 03 01 05 04 => {"f0":{"w":3},"k":{"w":3},"s":3,"f1":1}
        seq: [{id: a, type: u1}], instances: {k: {pos: 0, type: p0, size: 1}, s: {type: u1}, f1: {type: u1}}, types: {p0: {instances: {w: {value: "_parent.s"}}}} => 02 03 01 00 05 04 00 05 00 03 05 01 02 01 05 02 05 03 02 03 01 05 04 => {"a":2,"k":{"w":3},"s":3,"f1":1}
        seq: [{id: f0, type: p0, size: 1}], instances: {s: {type: u1, if: a == 1}, a: {pos: 0, type: u1}, f1: {type: u1}}, types: {p0: {instances: {w: {value: "_parent.s"}}}} => 02 03 01 00 05 04 00 05 00 03 05 01 02 01 05 02 05 03 02 03 01 05 04 => {"f0":{},"a":2,"f1":3}
        seq: [{id: f0, type: p0, size: 1}], instances: {s: {type: u1}, f1: {type: u1}}, types: {p0: {seq: [{id: a, type: u1}], instances: {w: {value: "a == 1 ? _parent.s : 0"}}}} => 02 03 01 00 05 04 00 05 00 03 05 01 02 01 05 02 05 03 02 03 01 05 04 => {"f0":{"a":2,"w":0},"s":3,"f1":1}
        seq: [{id: l, type: p0, size: 1, repeat: expr, repeat-expr: 2}], instances: {s: {type: u1}, f1: {type: u1}}, types: {p0: {seq: [{id: a, type: u1}], instances: {w: {value: "a == 1 ? _parent.s : 0"}}}} => 02 01 01 00 05 04 00 05 00 03 05 01 02 01 05 02 05 03 02 03 01 05 04 => {"l":[{"a":2,"w":0},{"a":1,"w":1}],"s":1,"f1":0}
        seq: [{id: x, type: p}], instances: {w: {type: u1}, u: {type: u1}}, types: {p: {seq: [{id: a, type: u1}], instances: {k: {value: _parent.w}}}} => 02 03 01 00 05 04 00 05 00 03 05 01 02 01 05 02 05 03 02 03 01 05 04 => {"x":{"a":2,"k":3},"w":3,"u":1}
        "#,
    );
}

#[test]
fn the_bits_left_go_to_the_one_that_is_read_next() {
    // The bits that are left of a byte go to the one that is read next, and
    // not to the one that is written first.
    reads(
        r#"
        seq: [{id: z, type: u1}, {id: c, type: b3}], instances: {v: {value: u}, x: {type: b5}, u: {type: u1}} => 03 44 05 01 02 00 04 00 02 01 00 02 02 04 02 => {"z":3,"c":2,"v":5,"x":0,"u":5}
        seq: [{id: z, type: u1}, {id: c, type: b8}], instances: {v: {value: x}, y: {type: u1}, u: {type: u1}, x: {type: b5}} => 03 44 05 01 02 00 04 00 02 01 00 02 02 04 02 => {"z":3,"c":68,"v":0,"y":1,"u":2,"x":0}
        seq: [{id: z, type: u1}, {id: c, type: b3}], instances: {v: {value: u}, x: {type: b5}, k: {pos: x, type: u1}, u: {type: u1}} => 03 44 05 01 02 00 04 00 02 01 00 02 02 04 02 => {"z":3,"c":2,"v":5,"x":0,"k":3,"u":5}
        "#,
    );
}
