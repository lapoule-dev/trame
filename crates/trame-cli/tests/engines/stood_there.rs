//! Where a stream stood when a computed instance was asked for, beside
//! instances with no position that moved it by then. The values are those of
//! Kaitai's reader in Python.

use trame_testing::engines::reads;

#[test]
fn it_is_told_by_what_was_read_between_two_fields() {
    reads(
        r#"
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: b, type: u1, if: v == 3}, {id: c, type: u1}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"c":2,"w":5,"v":3}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: b, type: u1}, {id: c, type: u1}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"c":2,"w":5,"v":5}
        seq: [{id: z, type: u1}, {id: a, size: v}, {id: b, type: u1, if: w == 2}, {id: c, type: u1}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":"05","b":2,"c":2,"w":2,"v":1}
        seq: [{id: z, type: u1}, {id: a, type: u1, repeat: expr, repeat-expr: w}, {id: b, type: u1, if: v == 5}, {id: c, type: u1}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 02 02 02 02 04 02 00 => {"z":1,"a":[2,2],"c":2,"w":2,"v":4}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: 'w == "AB"'}, {id: b, type: u1, if: v == 5}, {id: c, type: u1}], instances: {w: {type: strz, encoding: ASCII}, v: {value: _io.pos}} => 01 41 42 00 02 04 02 00 => {"z":1,"a":2,"b":4,"c":2,"w":"AB","v":5}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w.b == 5}, {id: b, type: u1, if: v == 5}, {id: c, type: u1}], instances: {w: {type: p}, v: {value: _io.pos}}, types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1}]}} => 01 41 05 00 02 04 02 00 => {"z":1,"a":0,"c":2,"w":{"a":65,"b":5},"v":4}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5 and u == 2}, {id: b, type: u1, if: v == 4}, {id: c, type: u1}], instances: {w: {type: u1}, u: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"c":4,"w":5,"u":2,"v":4}
        seq: [{id: z, type: u1}, {id: g, type: g, size: 5}], types: {g: {seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 2}, {id: b, type: u1, if: v == 3}], instances: {w: {type: u1}, v: {value: _io.pos}}}} => 01 05 02 02 02 04 02 00 => {"z":1,"g":{"z":5,"a":2,"b":2,"w":2,"v":3}}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 9}, {id: b, type: u1}, {id: c, type: u1, if: v == 3}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"b":2,"c":2,"w":5,"v":3}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: b, type: u1, if: v == 3}, {id: c, type: u1}], instances: {w: {type: u1}, v: {value: _io.pos}, x: {type: u1}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"c":2,"w":5,"v":3,"x":4}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: g, type: g}], instances: {w: {type: u1}, v: {value: _io.pos}}, types: {g: {seq: [{id: b, type: u1, if: _parent.v == 3}]}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"g":{"b":2},"w":5,"v":3}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: g, type: g}], instances: {w: {type: u1}, v: {value: g._io.pos}}, types: {g: {seq: [{id: b, type: u1}]}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"g":{"b":2},"w":5,"v":4}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: x, type: p}], instances: {w: {type: u1}}, types: {p: {seq: [{id: a, type: u1, if: _parent.w == 5}, {id: b, type: u1, if: y == 4}], instances: {u: {type: u1}, y: {value: _io.pos}}}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"x":{"a":2,"b":2,"u":4,"y":4},"w":5}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: 'w.size == 0'}, {id: b, type: u1, if: v == 2}, {id: c, type: u1}], instances: {w: {size: 0}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":5,"b":2,"c":2,"w":"","v":2}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: b, type: u1}, {id: c, type: u1, if: v == 3 and w == 5}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"w":5,"v":4}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: b, size: 0}, {id: c, type: u1, if: v == 3}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":"","c":2,"w":5,"v":3}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5, repeat: expr, repeat-expr: 2}, {id: c, type: u1, if: v == 4}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":[2,2],"c":2,"w":5,"v":4}
        seq: [{id: z, type: u1}, {id: a, type: u1, repeat: expr, repeat-expr: 2, if: v == 1}, {id: c, type: u1, if: w == 2}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":[5,2],"c":2,"w":2,"v":1}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 9}, {id: b, type: u1, if: _io.pos == 1}, {id: c, type: u1}, {id: d, type: u1, if: v == 3}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"c":2,"d":2,"w":5,"v":3}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: b, type: u1, if: _io.pos == 3 or v == 3}, {id: c, type: u1}, {id: d, type: u1, if: v == 4}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"c":2,"w":5,"v":5}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: b, type: u1, repeat: expr, repeat-expr: 2, if: q == 3}, {id: d, type: u1, if: v == 5}], instances: {w: {type: u1}, q: {value: _io.pos}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":[2,2],"d":4,"w":5,"q":3,"v":5}
        seq: [{id: a, type: u1, if: w == 5 and u == 2}, {id: b, type: u1, if: v == 3}, {id: c, type: u1}], instances: {u: {type: u1}, w: {type: u1}, v: {value: _io.pos}} => 05 02 02 02 04 02 00 => {"a":2,"b":2,"c":4,"u":2,"w":5,"v":3}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: g, type: g, size: 2}], instances: {w: {type: u1}, v: {value: _io.pos}}, types: {g: {seq: [{id: b, type: u1, if: _parent.v == 5}]}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"g":{"b":2},"w":5,"v":5}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: g, size: 1, process: xor(v)}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"g":"06","w":5,"v":4}
        seq: [{id: z, type: u1}, {id: a, type: {switch-on: w, cases: {5: u1, _: u2be}}}, {id: g, type: u1, if: v == 3}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"g":2,"w":5,"v":3}
        seq: [{id: z, type: u1}, {id: a, size: w}, {id: g, type: u1, if: v == 4}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 02 02 02 02 04 02 00 => {"z":1,"a":"0202","g":2,"w":2,"v":4}
        seq: [{id: z, type: u1}, {id: e, type: e}, {id: a, type: u1, if: w == 5}, {id: b, type: u1, if: v == 3}], instances: {w: {type: u1}, v: {value: _io.pos}}, types: {e: {}} => 01 05 02 02 02 04 02 00 => {"z":1,"e":{},"a":2,"b":2,"w":5,"v":3}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w.size == 9}, {id: b, type: u1, if: v == 1}], instances: {w: {size: 0}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"b":5,"w":"","v":1}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w.b == 5}, {id: b, type: u1, if: v == 3}], instances: {w: {type: p}, v: {value: _io.pos}}, types: {p: {seq: [{id: b, type: u1}], instances: {k: {pos: 5, type: u1}}}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"w":{"b":5,"k":4},"v":3}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w.b == 5}, {id: b, type: u1, if: v == 3}], instances: {w: {type: p}, v: {value: _io.pos}}, types: {p: {seq: [{id: b, type: u1}, {id: d, type: d}]}, d: {seq: [{id: l, type: u1, repeat: expr, repeat-expr: 0}]}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"w":{"b":5,"d":{"l":[]}},"v":3}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: x, type: p}, {id: d, type: u1, if: v == 5}], instances: {w: {type: u1}, v: {value: _io.pos}}, types: {p: {seq: [{id: a, type: u1, if: _io.pos == 3}, {id: b, type: u1, if: _parent.z == 1}]}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"x":{"a":2,"b":2},"d":4,"w":5,"v":5}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w.size == 9}, {id: b, type: u1, if: v == 1}], instances: {w: {size: z - 1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"b":5,"w":"","v":1}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w.b.length == 1}, {id: b, type: u1, if: v == 4}], instances: {w: {type: p}, v: {value: _io.pos}}, types: {p: {seq: [{id: b, type: strz, encoding: ASCII}]}} => 01 41 00 02 02 04 02 00 => {"z":1,"a":2,"b":2,"w":{"b":"A"},"v":4}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w.b.length == 1}, {id: b, type: u1, if: v == 4}], instances: {w: {type: p, size: 2}, v: {value: _io.pos}}, types: {p: {seq: [{id: b, type: str, size: 1, encoding: ASCII}]}} => 01 41 00 02 02 04 02 00 => {"z":1,"a":2,"b":2,"w":{"b":"A"},"v":4}
        "#,
    );
}

#[test]
fn it_is_left_out_where_nothing_says_who_was_asked_first() {
    // An instance that starts where a field would have, bits of a byte, a
    // structure with some of its own, one that is repeated or not there, and
    // those that are read once everything else is: `v` and `q` are not told.
    reads(
        r#"
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 9}, {id: b, type: u1, if: v == 2}, {id: c, type: u1}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"b":2,"c":2,"w":5}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: b, type: u1, if: v == 3}, {id: c, type: b4}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"c":0,"w":5}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: x, type: p}, {id: d, type: u1, if: v == 5}], instances: {w: {type: u1}, v: {value: _io.pos}}, types: {p: {seq: [{id: a, type: u1, if: u == 2}], instances: {u: {type: u1}}}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"x":{"a":2,"u":2},"d":4,"w":5}
        seq: [{id: z, type: u1}, {id: x, type: p}, {id: d, type: u1, if: v == 3}], instances: {v: {value: _io.pos}}, types: {p: {seq: [{id: a, type: u1, if: u == 5}], instances: {u: {type: u1}}}} => 01 05 02 02 02 04 02 00 => {"z":1,"x":{"a":2,"u":5},"d":2}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: 'w.size == 2'}, {id: b, type: u1, if: v == 4}, {id: c, type: u1}], instances: {w: {type: u1, repeat: expr, repeat-expr: 2}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"c":4,"w":[5,2]}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: b, type: u1, if: v == 3}, {id: c, type: u1}], instances: {w: {type: u1}, u: {type: u1, if: z == 3}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"c":2,"w":5}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w.b == 5}, {id: b, type: u1, if: v == 3}], instances: {w: {type: p}, v: {value: _io.pos}}, types: {p: {seq: [{id: b, type: u1}], instances: {k: {type: u1}}}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"w":{"b":5}}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w.b == 5}, {id: b, type: u1, if: v == 3}], instances: {w: {type: p}, v: {value: _io.pos}}, types: {p: {seq: [{id: b, type: u1}, {id: c, type: u1, if: k == 5}], instances: {k: {type: u1}}}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"w":{"b":5,"k":2}}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 9}, {id: b, type: u1, if: _io.pos == 1 or v == 2}, {id: c, type: u1}, {id: d, type: u1, if: v == 2}], instances: {w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"b":2,"c":2,"d":2,"w":5}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 9}, {id: b, type: u1, if: 'l[_io.pos] == 5 or v == 2'}, {id: c, type: u1}, {id: d, type: u1, if: v == 2}], instances: {l: {value: '[1, 5, 6]'}, w: {type: u1}, v: {value: _io.pos}} => 01 05 02 02 02 04 02 00 => {"z":1,"b":2,"c":2,"d":2,"l":"010506","w":5}
        seq: [{id: z, type: u1}, {id: b, type: u1}, {id: c, type: u1}], instances: {q: {value: _io.pos}, w: {type: u1}, v: {value: w}} => 01 05 02 02 02 04 02 00 => {"z":1,"b":5,"c":2,"w":2,"v":2}
        seq: [{id: z, type: u1}, {id: x, type: p}, {id: d, type: u1, if: v == 3}, {id: c, type: u1}], instances: {v: {value: _io.pos}}, types: {p: {seq: [{id: a, type: u1, if: u == 9}], instances: {u: {type: u1}}}} => 01 05 02 02 02 04 02 00 => {"z":1,"x":{"u":5},"c":2}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: x, type: p}, {id: d, type: u1, if: v == 9}], instances: {w: {type: u1}, v: {value: _io.pos}}, types: {p: {seq: [{id: a, type: u1, if: u == 9}], instances: {u: {type: u1}}}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"x":{"u":2},"w":5}
        seq: [{id: z, type: u1}, {id: a, type: u1}], instances: {y: {pos: 0, type: p}, v: {value: _io.pos}}, types: {p: {seq: [{id: q, type: u1}], instances: {k: {type: u1}}}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":5,"y":{"q":1}}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: w == 5}, {id: c, type: u1}], instances: {w: {type: u1}, y: {pos: 0, type: p}, v: {value: _io.pos}}, types: {p: {seq: [{id: q, type: u1}], instances: {k: {type: u1}}}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"c":2,"w":5,"y":{"q":1}}
        "#,
    );
}
