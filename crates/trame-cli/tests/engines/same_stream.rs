//! Instances with no position whose `io` names the stream of a structure
//! above, which is the one of their own type: they are read as if they named
//! none. The values are those of Kaitai's reader in Python.

use trame_testing::engines::reads;

#[test]
fn the_stream_of_the_first_type_may_be_its_own() {
    // The stream of the first type, whatever is around in it.
    reads(
        r#"
        seq: [{id: x, type: p}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {io: _root._io, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"a":1,"w":2}}
        seq: [{id: a, type: u1}, {id: x, type: p}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {io: _root._io, type: u1}, v: {type: u1}}}} => 01 02 03 04 05 06 07 08 => {"a":1,"x":{"a":2,"w":3,"v":4}}
        seq: [{id: x, type: p}], instances: {w: {type: u1}}, types: {p: {instances: {v: {io: _root._io, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"x":{"v":1},"w":2}
        seq: [{id: a, type: u1}, {id: g, type: h}], types: {h: {seq: [{id: x, type: p}]}, p: {seq: [{id: a, type: u1}], instances: {w: {io: _root._io, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"a":1,"g":{"x":{"a":2,"w":3}}}
        seq: [{id: a, type: u1}, {id: x, type: p}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {io: _root._io, type: r}, i: {pos: 0, io: _root._io, type: u1}}}, r: {seq: [{id: a, type: u1}, {id: b, size: _io.pos}]}} => 01 02 03 04 05 06 07 08 => {"a":1,"x":{"a":2,"w":{"a":3,"b":"040506"},"i":1}}
        seq: [{id: a, type: u1}, {id: x, type: p}], types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: w == 3}, {id: c, type: u1}], instances: {w: {io: _root._io, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"a":1,"x":{"a":2,"b":4,"c":5,"w":3}}
        seq: [{id: a, type: u1}, {id: x, type: p, repeat: eos}], types: {p: {seq: [{id: a, type: u1}, {id: b, size: w}], instances: {w: {io: _root._io, type: u1}}}} => 01 02 01 03 05 03 01 02 09 => {"a":1,"x":[{"a":2,"b":"03","w":1},{"a":5,"b":"010209","w":3}]}
        "#,
    );
}

#[test]
fn that_of_what_holds_it_too() {
    // The stream of the structure that holds it, itself in one of its own.
    reads(
        r#"
        seq: [{id: a, type: u1}, {id: x, type: p}], types: {p: {seq: [{id: a, type: u1}], instances: {w: {io: _parent._io, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"a":1,"x":{"a":2,"w":3}}
        seq: [{id: a, type: u1}, {id: x, type: p}], types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: w == 3}, {id: c, type: u1}], instances: {w: {io: _parent._io, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"a":1,"x":{"a":2,"b":4,"c":5,"w":3}}
        seq: [{id: a, type: u1}, {id: g, type: h, size: 4}, {id: c, type: u1}], types: {h: {seq: [{id: x, type: p}]}, p: {seq: [{id: a, type: u1}], instances: {w: {io: _parent._io, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"a":1,"g":{"x":{"a":2,"w":3}},"c":6}
        "#,
    );
}

#[test]
fn one_that_an_instance_reads_may_be_too() {
    // An instance that names its own stream, and the first type read in
    // itself: its own `_root` is the first of all.
    reads(
        r#"
        seq: [{id: a, type: u1}], instances: {x: {pos: 1, io: _io, type: p}}, types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1, if: w == 3}], instances: {w: {io: _root._io, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"a":1,"x":{"a":2,"b":4,"w":3}}
        seq: [{id: a, type: u1}, {id: x, type: t, if: a == 1}, {id: b, type: p}], types: {p: {seq: [{id: c, type: u1, if: w == 3}], instances: {w: {io: _root._io, type: u1}}}} => 01 02 03 04 05 06 07 08 => {"a":1,"x":{"a":2,"b":{"c":4,"w":3}},"b":{"w":5}}
        "#,
    );
}
