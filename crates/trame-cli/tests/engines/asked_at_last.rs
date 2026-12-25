//! Instances that say where a stream stands, and that nothing asks for where
//! the sequences are read: Kaitai works them out once everything is read, as
//! whoever writes the data asks for them. The values are those of its reader
//! in Python.

use trame_testing::engines::{read, reads};
use trame_testing::tables::bytes;

#[test]
fn what_nothing_asks_for_stands_where_the_stream_does_at_last() {
    // The place is that of the end of the stream's own structure, whichever structure has the instance.
    reads(
        r#"
        seq: [{id: a, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":7},"b":6}
        seq: [{id: a, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.size - _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":8},"b":6}
        seq: [{id: a, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: 0, type: u1, if: _io.eof}, j: {pos: 1, type: u1, if: not _io.eof}}}} => 05 06 => {"a":{"q":5,"i":5},"b":6}
        seq: [{id: a, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: 0, type: u1, if: _io.eof}, j: {pos: 1, type: u1, if: not _io.eof}}}} => 05 06 07 => {"a":{"q":5,"j":6},"b":6}
        seq: [{id: a, type: p}, {id: b, type: b3}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: 0, type: u1, if: _io.eof}, j: {pos: _io.pos - 1, type: u1, if: not _io.eof}}}} => 05 06 => {"a":{"q":5,"j":6},"b":0}
        seq: [{id: a, type: p, repeat: expr, repeat-expr: 3}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos - q, type: u1}}}} => 01 02 03 04 => {"a":[{"q":1,"i":4},{"q":2,"i":3},{"q":3,"i":2}],"b":4}
        seq: [{id: a, type: r}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, r: {seq: [{id: c, type: p}, {id: d, type: u1}]}} => 05 06 07 08 09 => {"a":{"c":{"q":5,"i":8},"d":6},"b":7}
        seq: [{id: a, type: r, size: 3}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, r: {seq: [{id: c, type: p}, {id: d, type: u1}]}} => 05 06 07 08 09 => {"a":{"c":{"q":5,"i":7},"d":6},"b":8}
        seq: [{id: a, type: r, size: 4}, {id: b, type: p, size: 2}, {id: c, type: r}, {id: d, type: p}, {id: e, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, r: {seq: [{id: c, type: p}, {id: d, type: u1}]}} => 00 01 02 03 04 05 06 07 08 09 0a 0b 0c => {"a":{"c":{"q":0,"i":2},"d":1},"b":{"q":4,"i":5},"c":{"c":{"q":6,"i":10},"d":7},"d":{"q":8,"i":10},"e":9}
        "#,
    );
}

#[test]
fn so_it_does_for_what_an_instance_reads() {
    // An instance puts its stream back once it is read.
    reads(
        r#"
        seq: [{id: b, type: u1}], instances: {a: {pos: 3, type: p}}, types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"b":5,"a":{"q":8,"i":6}}
        seq: [{id: b, type: r}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, r: {seq: [{id: b, type: u1}], instances: {a: {pos: 3, type: p}}}} => 05 06 07 08 09 => {"b":{"b":5,"a":{"q":8,"i":7}},"c":6}
        seq: [{id: x, type: far, size: 3}, {id: b, type: u1}], instances: {a: {io: x._io, pos: 1, type: p}}, types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, far: {seq: [{id: q, type: u1}]}} => 05 06 07 08 09 => {"x":{"q":5},"b":8,"a":{"q":6,"i":6}}
        seq: [{id: x, type: r}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, r: {seq: [{id: q, type: u1}], instances: {a: {io: _root._io, pos: 1, type: p}}}} => 05 06 07 08 09 => {"x":{"q":5,"a":{"q":6,"i":7}},"b":6}
        seq: [{id: x, type: far, size: 3}, {id: a, type: p}, {id: b, type: u1}], types: {far: {seq: [{id: q, type: u1}]}, p: {seq: [{id: q, type: u1}], instances: {i: {io: _root.x._io, pos: 0, size: '_io.pos == 5 ? 1 : 2'}}}} => 05 06 07 08 09 => {"x":{"q":5},"a":{"q":8,"i":"05"},"b":9}
        seq: [{id: a, type: p}], types: {p: {seq: [{id: q, type: u1}], instances: {k: {pos: 0, type: s}, w: {type: u1}}}, s: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"k":{"q":5,"i":6},"w":6}}
        "#,
    );
}

#[test]
fn what_is_asked_for_right_after_keeps_the_place_it_had() {
    // The field after a structure asks first, and what others of its type have is where the stream stands at last.
    reads(
        r#"
        seq: [{id: a, type: p}, {id: b, type: u1, if: a.i == 6}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, j: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":6,"j":8},"b":6,"c":7}
        seq: [{id: a, type: p}, {id: b, type: u1, if: a.j == 6}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, j: {pos: i, type: u1}}}} => 05 01 07 08 09 => {"a":{"q":5,"i":1,"j":1},"c":1}
        seq: [{id: a, type: p}, {id: e, type: p}, {id: b, type: u1, if: e.i == 6}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":8},"e":{"q":6,"i":7},"c":7}
        seq: [{id: a, type: p}, {id: b, type: u1, if: a.i == 6}, {id: z, type: u1}], instances: {k: {pos: 2, type: p}}, types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":6},"b":6,"z":7,"k":{"q":7,"i":8}}
        seq: [{id: a, type: r}, {id: b, type: u1, if: a.c.i == 7}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}, r: {seq: [{id: d, type: u1}, {id: c, type: p}]}} => 05 06 07 08 09 => {"a":{"d":5,"c":{"q":6,"i":7}},"b":7,"c":8}
        seq: [{id: a, type: p, repeat: until, repeat-until: _.i == 7}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":[{"q":5,"i":6},{"q":6,"i":7}],"c":7}
        seq: [{id: a, type: p, size: 2, repeat: expr, repeat-expr: 2}, {id: b, type: u1, if: 'a[1].i == 8'}, {id: c, type: p}, {id: d, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}} => 05 06 07 08 09 0a 01 => {"a":[{"q":5,"i":6},{"q":7,"i":8}],"b":9,"c":{"q":10},"d":1}
        "#,
    );
}

#[test]
fn the_stream_of_a_structure_above_goes_on_too() {
    // It is past the bytes of the structure that asks when that ends, and further on at last.
    reads(
        r#"
        seq: [{id: a, type: p, size: 2}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":8},"b":7}
        seq: [{id: a, type: p, size: 2}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: 0, type: u1, if: _parent._io.eof}}}} => 05 06 07 => {"a":{"q":5,"i":5},"b":7}
        seq: [{id: a, type: p, size: 2}, {id: b, type: u1, if: a.i == 7}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":7},"b":7,"c":8}
        seq: [{id: a, type: p, size: 1}, {id: e, type: p, size: 1}, {id: b, type: u1, if: e.i == 7}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}} => 05 06 07 08 09 => {"a":{"q":5,"i":9},"e":{"q":6,"i":7},"b":7,"c":8}
        seq: [{id: a, type: r, size: 3}, {id: b, type: u1, if: a.c.i == 8}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}, r: {seq: [{id: c, type: p, size: 1}, {id: d, type: u1}]}} => 05 06 07 08 09 => {"a":{"c":{"q":5,"i":8},"d":6},"b":8,"c":9}
        seq: [{id: a, type: r, size: 3}, {id: c, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}, r: {seq: [{id: c, type: p, size: 1}, {id: d, type: u1, if: c.i == 8}]}} => 05 06 07 08 09 => {"a":{"c":{"q":5,"i":8},"d":6},"c":8}
        seq: [{id: b, type: u1}], instances: {a: {pos: 3, type: p, size: 2}}, types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}} => 05 06 07 08 09 => {"b":5,"a":{"q":8,"i":6}}
        seq: [{id: a, type: p, size: 2, repeat: until, repeat-until: _.i == 9}, {id: b, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}} => 05 06 07 08 09 08 07 => {"a":[{"q":5,"i":7},{"q":7,"i":9}],"b":9}
        seq: [{id: b, type: u1}, {id: a, type: p, size: 2}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos, type: u1}}}} => 05 06 07 08 09 => {"b":5,"a":{"q":6,"i":8}}
        "#,
    );
}

#[test]
fn an_instance_says_from_its_own_bytes_where_a_stream_above_stands() {
    // The plan is elsewhere by then, and that stream is where it was.
    reads(
        r#"
        seq: [{id: q, type: u1}, {id: s, type: u1}, {id: y0, type: pa, size: 2}, {id: t, type: u1}], types: {pa: {seq: [{id: a0, type: u1}], instances: {l: {pos: 0, size: _parent._io.pos % 3}}}} => 05 04 04 01 01 02 01 02 03 00 => {"q":5,"s":4,"y0":{"a0":4,"l":"0401"},"t":1}
        seq: [{id: q, type: u1}, {id: s, type: u1}, {id: y0, type: pa, size: 2}, {id: t, type: u1}], types: {pa: {seq: [{id: a0, type: u1}], instances: {l: {pos: 0, type: u1, valid: {expr: _parent._io.pos == 5}}}}} => 05 04 04 01 01 02 01 02 03 00 => {"q":5,"s":4,"y0":{"a0":4,"l":4},"t":1}
        seq: [{id: q, type: u1}, {id: s, type: u1}, {id: y0, type: pa, size: 2}, {id: t, type: u1}], types: {pa: {seq: [{id: a0, type: u1}], instances: {l: {pos: 0, type: b}}}, b: {seq: [{id: a1, type: u1, if: _root._io.pos == 5}]}} => 05 04 04 01 01 02 01 02 03 00 => {"q":5,"s":4,"y0":{"a0":4,"l":{"a1":4}},"t":1}
        seq: [{id: q, type: u1}, {id: s, type: u1}, {id: y0, type: pa, size: 2}, {id: t, type: u1}], types: {pa: {seq: [{id: a0, type: u1}], instances: {l: {pos: 0, type: b}}}, b: {seq: [{id: a1, type: u1, if: _parent._parent._io.pos == 5}]}} => 05 04 04 01 01 02 01 02 03 00 => {"q":5,"s":4,"y0":{"a0":4,"l":{"a1":4}},"t":1}
        seq: [{id: q, type: u1}, {id: s, type: u1}, {id: y0, type: pa}, {id: t, type: u1}], types: {pa: {seq: [{id: a0, type: u1}], instances: {l: {pos: 0, size: _parent._io.pos % 3}}}} => 05 04 04 01 01 02 01 02 03 00 => {"q":5,"s":4,"y0":{"a0":4,"l":""},"t":1}
        seq: [{id: q, type: u1}, {id: s, type: u1}, {id: y0, type: pa}, {id: t, type: u1}], types: {pa: {seq: [{id: a0, type: u1}], instances: {l: {pos: 2, size: _parent._io.pos % 3}}}} => 05 04 04 01 01 02 01 02 03 00 => {"q":5,"s":4,"y0":{"a0":4,"l":"0401"},"t":1}
        seq: [{id: q, type: u1}, {id: s, type: u1}, {id: y0, type: pa, size: 2}, {id: t, type: u1}], types: {pa: {seq: [{id: a0, type: u1}], instances: {i: {value: _parent._io.pos}, l: {pos: 0, size: i % 3}}}} => 05 04 04 01 01 02 01 02 03 00 => {"q":5,"s":4,"y0":{"a0":4,"l":"0401"},"t":1}
        seq: [{id: q, type: u1}, {id: s, type: u1}, {id: y0, type: pa, size: 2}, {id: t, type: u1, if: y0.l.size > 0}], types: {pa: {seq: [{id: a0, type: u1}], instances: {l: {pos: 0, size: _parent._io.pos % 3}}}} => 05 04 04 01 01 02 01 02 03 00 => {"q":5,"s":4,"y0":{"a0":4,"l":"04"},"t":1}
        seq: [{id: q, type: u1}, {id: s, type: u1}, {id: y0, type: pa, size: 2}, {id: t, type: u1}], instances: {l: {pos: 0, size: y0._io.pos}}, types: {pa: {seq: [{id: a0, type: u1}]}} => 05 04 04 01 01 02 01 02 03 00 => {"q":5,"s":4,"y0":{"a0":4},"t":1,"l":"05"}
        seq: [{id: q, type: u1}, {id: s, type: u1}, {id: y0, type: pa, size: 2}, {id: t, type: u1}], types: {pa: {seq: [{id: a0, type: u1}], instances: {l: {pos: 0, size: _parent._io.pos % 3, if: a0 == 4}}}} => 05 04 04 01 01 02 01 02 03 00 => {"q":5,"s":4,"y0":{"a0":4,"l":"0401"},"t":1}
        "#,
    );
}

#[test]
fn one_asked_for_by_then_keeps_where_a_stream_above_stood() {
    // Another instance may ask for it from its own bytes. What a file may not
    // ask for is where that stream stands at last in the files that do not.
    reads(
        r#"
        seq: [{id: g0, type: p, size: 6}, {id: g1, type: u1}], types: {p: {seq: [{id: q, type: u1}, {id: f0, type: u1}, {id: h, type: u1, if: i2 > 2}], instances: {i0: {value: _parent._io.pos % 6}, i1: {pos: i0 % 6, type: u1}, i2: {pos: 3, type: u1, valid: {expr: i0 < 9 and q < 9}}}}} => 02 01 03 01 02 02 00 02 04 04 01 02 04 => {"g0":{"q":2,"f0":1,"i1":2,"i2":1},"g1":0}
        seq: [{id: g0, type: p, size: 6}, {id: g1, type: u1}], types: {p: {seq: [{id: q, type: u1}, {id: f0, type: u1}, {id: h, type: u1, if: i0 > 2}], instances: {i0: {value: _parent._io.pos % 6}, i1: {pos: i0 % 6, type: u1}}}} => 02 01 03 01 02 02 00 02 04 04 01 02 04 => {"g0":{"q":2,"f0":1,"i1":2},"g1":0}
        seq: [{id: g0, type: p, size: 6}, {id: g1, type: u1}], types: {p: {seq: [{id: q, type: u1}, {id: f0, type: u1}, {id: h, type: u1, if: i2.size > 2}], instances: {i0: {value: _parent._io.pos % 6}, i1: {pos: i0 % 6, type: u1}, i2: {pos: 3, size: i0}}}} => 02 01 03 01 02 02 00 02 04 04 01 02 04 => {"g0":{"q":2,"f0":1,"i1":2,"i2":""},"g1":0}
        seq: [{id: g0, type: p, size: 6}, {id: g1, type: u1}], types: {p: {seq: [{id: q, type: u1}, {id: f0, type: u1}, {id: h, type: u1, if: i2 > 2}], instances: {i0: {pos: _parent._io.pos % 6, type: u1}, i1: {pos: i0 % 6, type: u1}, i2: {pos: 3, type: u1, valid: {expr: i0 < 9}}}}} => 02 01 03 01 02 02 00 02 04 04 01 02 04 => {"g0":{"q":2,"f0":1,"i0":2,"i1":3,"i2":1},"g1":0}
        seq: [{id: g0, type: p, size: 6}, {id: g1, type: u1}], types: {p: {seq: [{id: q, type: u1}, {id: f0, type: u1}, {id: h, type: u1, if: q > 2 and i0 > 2}, {id: k, type: u1, if: i0 > 9}], instances: {i0: {value: _parent._io.pos % 6}, i1: {pos: i0 % 6, type: u1}}}} => 02 01 03 01 02 02 00 02 04 04 01 02 04 => {"g0":{"q":2,"f0":1,"i1":2},"g1":0}
        seq: [{id: g0, type: p, size: 6}, {id: g1, type: u1}], types: {p: {seq: [{id: q, type: u1}, {id: f0, type: u1}, {id: k, type: u1, if: i3 > 9}], instances: {i0: {value: _parent._io.pos % 6}, i3: {value: i0 + 1}, i1: {pos: i0 % 6, type: u1}, i2: {pos: i3 % 6, type: u1}}}} => 02 01 03 01 02 02 00 02 04 04 01 02 04 => {"g0":{"q":2,"f0":1,"i1":2,"i2":1},"g1":0}
        seq: [{id: g0, type: p, size: 6}, {id: g1, type: u1}], types: {p: {seq: [{id: q, type: u1}, {id: f0, type: u1}, {id: k, type: u1, if: i3 > 9}], instances: {i0: {value: _parent._io.pos % 6}, i3: {value: 'q > 1 ? i0 : 1'}, i2: {pos: i3 % 6, type: u1}}}} => 02 01 03 01 02 02 00 02 04 04 01 02 04 => {"g0":{"q":2,"f0":1,"i2":2},"g1":0}
        seq: [{id: g0, type: p, size: 6}, {id: g1, type: u1}], types: {p: {seq: [{id: q, type: u1}, {id: f0, type: c}], instances: {i0: {value: _parent._io.pos % 6}, i2: {pos: i0 % 6, type: u1}}}, c: {seq: [{id: r, type: u1, if: _parent.i0 < 9}]}} => 02 01 03 01 02 02 00 02 04 04 01 02 04 => {"g0":{"q":2,"f0":{"r":1},"i2":2},"g1":0}
        seq: [{id: g0, type: p, size: 6}, {id: g1, type: u1, if: g0.j > 1}], types: {p: {seq: [{id: q, type: u1}, {id: f0, type: u1}], instances: {i0: {value: _parent._io.pos % 6}, i2: {pos: i0 % 6, type: u1}, j: {pos: 1, type: u1, valid: {expr: i0 < 9}}}}} => 02 01 03 01 02 02 00 02 04 04 01 02 04 => {"g0":{"q":2,"f0":1,"i2":2,"j":1}}
        seq: [{id: g0, type: p, size: 6}, {id: g1, type: u1, if: g0.j > 1}], types: {p: {seq: [{id: q, type: u1}, {id: f0, type: u1}], instances: {i2: {pos: _parent._io.pos % 6, type: u1}, j: {pos: 1, type: u1, valid: {expr: i2 < 9}}}}} => 02 01 03 01 02 02 00 02 04 04 01 02 04 => {"g0":{"q":2,"f0":1,"i2":2,"j":1}}
        seq: [{id: g, type: p, size: 6}, {id: b, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: n > 2 and w > 1}], instances: {w: {pos: _root._io.pos % 3, type: u1}}}} => 02 01 03 02 00 04 00 => {"g":{"n":2,"w":1},"b":0}
        => 03 01 03 02 00 04 00 => {"g":{"n":3,"z":1,"w":3},"b":0}
        seq: [{id: g, type: p, size: 6}, {id: b, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: n > 2 and w > 1}], instances: {w: {pos: k % 5, type: u1}, k: {pos: _root._io.pos % 3, type: u1}}}} => 02 01 03 02 00 04 00 => {"g":{"n":2,"w":1,"k":1},"b":0}
        => 03 01 03 02 00 04 00 => {"g":{"n":3,"z":1,"w":2,"k":3},"b":0}
        seq: [{id: g, type: p, size: 6}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: n > 2 and w > 1}], instances: {w: {pos: 2, type: u1, if: _root._io.pos == 6}}}} => 02 01 03 02 00 04 00 => {"g":{"n":2,"w":3}}
        => 03 01 03 02 00 04 00 => {"g":{"n":3,"z":1,"w":3}}
        seq: [{id: g, type: p, size: 6}, {id: b, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: w.size > 1}], instances: {w: {pos: 2, size: _root._io.pos % 5}}}} => 02 01 03 02 00 04 00 => {"g":{"n":2,"w":"03"},"b":0}
        seq: [{id: g, type: p, size: 6}, {id: b, type: u1, if: g.w.size > 0}], types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1}], instances: {w: {pos: 2, size: _root._io.pos % 5}}}} => 02 01 03 02 00 04 00 => {"g":{"n":2,"z":1,"w":"03"},"b":0}
        "#,
    );
}

#[test]
fn what_is_not_known_when_a_structure_ends_is_refused() {
    let types = |place: &str| {
        format!(
            "types: {{p: {{seq: [{{id: q, type: u1}}], instances: {{i: {{pos: {place}, type: u1}}}}}}}}"
        )
    };
    let elsewhere = "instance/that depends on where the stream is, asked for from another structure once it moved";
    for (seq, place, at) in [
        // Whether the field asks is only known once the structure is read.
        (
            "{id: a, type: p}, {id: b, type: u1, if: a.q == 1 and a.i == 6}, {id: c, type: u1}",
            "_io.pos",
            "t::p/i",
        ),
        // What asks comes later, and not at last.
        (
            "{id: a, type: p}, {id: b, type: u1}, {id: c, type: u1, if: a.i == 7}",
            "_io.pos",
            "t/c",
        ),
        // Which element is the last one is not known.
        (
            "{id: a, type: p, size: 1, repeat: expr, repeat-expr: 2}, {id: c, type: u1, if: 'a[0].i == 5'}",
            "_root._io.pos - 2",
            "t/c",
        ),
        (
            "{id: a, type: p, size: 1}, {id: b, type: u1}, {id: c, type: u1, if: a.i == 5}",
            "_root._io.pos - 2",
            "t/c",
        ),
    ] {
        let source = format!("{{meta: {{id: t}}, seq: [{seq}], {}}}", types(place));
        let told = read(&source, &bytes("05 06 07 08 09"));
        assert!(
            told.contains(&format!("{at}: {elsewhere}")),
            "{seq}: {told}"
        );
        assert_eq!(told.matches(elsewhere).count(), 1, "{seq}: {told}");
    }
}

#[test]
fn a_place_that_divides_by_zero_leaves_out_what_is_read_there_alone() {
    // The place is worked out where the instance is: a file is read all the
    // same, as it is where the value does not say where a stream stands.
    reads(
        r#"
        seq: [{id: q, type: u1}, {id: t, type: u1}], instances: {i: {value: _io.pos / q}, k: {pos: i, type: u1}, l: {pos: 0, type: u1}} => 00 02 03 04 => {"q":0,"t":2,"l":0}
        => 01 02 03 04 => {"q":1,"t":2,"i":2,"k":3,"l":1}
        seq: [{id: q, type: u1}, {id: t, type: u1}], instances: {i: {value: 4 % q}, k: {pos: 1, size: i}, l: {pos: 0, type: u1}} => 00 02 03 04 => {"q":0,"t":2,"l":0}
        => 03 02 03 04 => {"q":3,"t":2,"i":1,"k":"02","l":3}
        seq: [{id: q, type: u1}, {id: t, type: u1}], instances: {i: {value: 6 / q}, j: {value: i + 1}, k: {pos: j, type: u1}, l: {pos: 0, type: u1}} => 00 02 03 04 => {"q":0,"t":2,"l":0}
        => 03 02 03 04 => {"q":3,"t":2,"i":2,"j":3,"k":4,"l":3}
        seq: [{id: g, type: p}, {id: t, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {value: _io.pos / q}, k: {pos: i, type: u1}, l: {pos: 0, type: u1}}}} => 00 02 03 04 => {"g":{"q":0,"l":0},"t":2}
        => 01 02 03 04 => {"g":{"q":1,"k":3,"l":1},"t":2}
        "#,
    );
}

#[test]
fn what_a_structure_gives_back_of_a_stream_above_is_so_while_that_stands() {
    // Nothing is read of the stream after the structure that gives it back,
    // or a field asks for it by then.
    reads(
        r#"
        seq: [{id: f0, type: p0}, {id: f1, type: p1, size: 4}], types: {p0: {seq: [{id: z, type: u1}], instances: {x: {pos: _parent.f1.h, type: u1}}}, p1: {instances: {h: {value: _parent.q}}}}, instances: {s: {value: _io.pos}, q: {value: s}} => 04 01 01 01 02 01 00 07 02 02 02 02 02 05 02 01 02 02 02 04 => {"f0":{"z":4,"x":1},"f1":{"h":5},"s":5,"q":5}
        seq: [{id: f1, type: p1, size: 4}, {id: f0, type: u1, if: f1.h == 4}, {id: f2, type: u1}], types: {p1: {instances: {h: {value: _parent.q}}}}, instances: {s: {value: _io.pos}, q: {value: s}} => 04 01 01 01 02 01 00 07 02 02 02 02 02 05 02 01 02 02 02 04 => {"f1":{"h":4},"f0":2,"f2":1,"s":4,"q":4}
        seq: [{id: m, type: m, size: 6}], types: {m: {seq: [{id: g, type: p, size: 4}], instances: {x: {pos: g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => 04 01 01 01 02 01 00 07 02 02 02 02 02 05 02 01 02 02 02 04 => {"m":{"g":{"h":6},"x":0}}
        "#,
    );
}

#[test]
fn what_moves_another_stream_or_later_changes_nothing() {
    // `w` is left out here, for Kaitai alone reads it: it has its turn after
    // `y`, or it names another stream than the one that `y` asks about.
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: x, type: q}, {id: m, type: p, size: 2}], types: {q: {instances: {y: {pos: _io.pos, type: u1}}}, p: {seq: [{id: b, type: u1}], instances: {w: {io: _root._io, type: u1}}}} => 01 02 03 04 05 => {"a":1,"x":{"y":4},"m":{"b":2}}
        seq: [{id: a, type: u1}], instances: {y: {pos: _io.pos, type: u1}, m: {pos: 1, size: 2, type: p}}, types: {p: {seq: [{id: b, type: u1}], instances: {w: {io: _root._io, type: u1}}}} => 01 02 03 04 05 => {"a":1,"y":2,"m":{"b":2}}
        seq: [{id: a, type: u1}, {id: x, type: q, size: 2}, {id: m, type: p, size: 2}], instances: {y: {pos: _io.pos, type: u1}}, types: {q: {seq: [{id: a, type: u1}]}, p: {seq: [{id: b, type: u1}], instances: {w: {io: _root.x._io, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"a":1,"x":{"a":2},"m":{"b":4},"y":6}
        seq: [{id: a, type: u1}, {id: x, type: q, size: 2}, {id: m, type: p, size: 2}], instances: {y: {pos: x._io.pos, type: u1}}, types: {q: {seq: [{id: a, type: u1}]}, p: {seq: [{id: b, type: u1}], instances: {w: {io: _root._io, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"a":1,"x":{"a":2},"m":{"b":4},"y":2}
        seq: [{id: a, type: u1}], instances: {y: {pos: _io.pos, type: u1}, k: {value: m.w}, m: {pos: 1, size: 2, type: p}}, types: {p: {seq: [{id: b, type: u1}], instances: {w: {io: _root._io, type: u1}}}} => 01 02 03 04 05 => {"a":1,"y":2,"m":{"b":2}}
        "#,
    );
    // It takes no byte, or goes back to where it was.
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: m, type: p, size: 2}], instances: {y: {pos: _io.pos, type: u1}}, types: {p: {seq: [{id: b, type: u1}], instances: {w: {io: _root._io, size: 0}}}} => 01 02 03 04 05 => {"a":1,"m":{"b":2,"w":""},"y":4}
        seq: [{id: a, type: u1}, {id: m, type: p, size: 2}], instances: {y: {pos: _io.pos, type: u1}}, types: {p: {seq: [{id: b, type: u1}], instances: {w: {io: _root._io, pos: 1, type: u1}}}} => 01 02 03 04 05 => {"a":1,"m":{"b":2,"w":2},"y":4}
        "#,
    );
}

#[test]
fn a_field_that_may_ask_does_wherever_what_uses_it_is_read() {
    // The `if` of the instance says all that the one of the field does before
    // it asks, or it does not: `v` is then what it is once everything is read,
    // as where that `if` does not say the same at both places.
    // It is left out where nothing that is read says it.
    reads(
        r#"
        seq: [{id: x, type: p}, {id: y, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: a, type: u1, if: n == 1 and v > 0}, {id: m, type: u1}], instances: {v: {value: _io.pos}, k: {pos: v, type: u1, if: n == 1}}}} => 01 05 02 02 02 04 02 00 => {"x":{"n":1,"a":5,"m":2,"v":1,"k":5},"y":{"n":2,"m":2},"b":4}
        seq: [{id: x, type: p}, {id: y, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: a, type: u1, if: n == 1 and v > 0}, {id: m, type: u1}], instances: {v: {value: _io.pos}, k: {pos: 2, size: v, if: n == 1 and m == 2}}}} => 01 05 02 02 02 04 02 00 => {"x":{"n":1,"a":5,"m":2,"v":1,"k":"02"},"y":{"n":2,"m":2},"b":4}
        seq: [{id: x, type: p}, {id: y, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: a, type: u1, if: n == 1 and v > 0}, {id: m, type: u1}], instances: {v: {value: _io.pos}, k: {pos: v, type: u1, if: n == 2}}}} => 01 05 02 02 02 04 02 00 => {"x":{"n":1,"a":5,"m":2,"v":1},"y":{"n":2,"m":2,"k":2},"b":4}
        seq: [{id: x, type: p}, {id: y, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: a, type: u1, if: n == 1 and v > 0}, {id: m, type: u1}], instances: {v: {value: _io.pos}, k: {pos: 2, size: v}}}} => 01 05 02 02 02 04 02 00 => {"x":{"n":1,"a":5,"m":2,"v":1,"k":"02"},"y":{"n":2,"m":2,"k":"020202040200"},"b":4}
        seq: [{id: x, type: p}, {id: y, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: a, type: u1, if: n == 1 and n > 2 and v > 0}, {id: m, type: u1}], instances: {v: {value: _io.pos}, k: {pos: 2, size: v, if: n == 1}}}} => 01 05 02 02 02 04 02 00 => {"x":{"n":1,"m":5,"k":"0202020402"},"y":{"n":2,"m":2},"b":2}
        seq: [{id: x, type: p}, {id: y, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: a, type: u1, if: n > 0 and v > 0 and n == 1}, {id: m, type: u1}], instances: {v: {value: _io.pos}, k: {pos: v, type: u1, if: n > 0 and m > 1}}}} => 01 05 02 02 02 04 02 00 => {"x":{"n":1,"a":5,"m":2,"v":1,"k":5},"y":{"n":2,"m":2,"v":4,"k":2},"b":4}
        seq: [{id: x, type: p}, {id: y, type: p}, {id: b, type: u1}], types: {p: {seq: [{id: n, type: u1}, {id: a, type: u1, if: _io.pos > 3 and v > 0}, {id: m, type: u1}], instances: {v: {value: _io.pos}, k: {pos: v, type: u1, if: _io.pos > 3}}}} => 01 05 02 02 02 04 02 00 => {"x":{"n":1,"m":5,"k":4},"y":{"n":2,"m":2,"k":4},"b":2}
        "#,
    );
}
