//! Instances that say where a stream stands, and that another would ask for
//! from its own bytes, where the stream is elsewhere: which of them is asked
//! for first says where they are. The values are those of Kaitai's reader in
//! Python.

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
fn a_computed_one_is_asked_for_in_its_turn() {
    // Before the bytes of what is written after it ask for it, and not before
    // those of what is written first.
    reads(
        r#"
        seq: [{id: q, type: u1}, {id: f, type: u1}], instances: {i: {value: _io.pos}, j: {pos: 0, size: i}, k: {pos: i, type: u1}} => 00 02 04 01 03 => {"q":0,"f":2,"j":"0002","k":4}
        seq: [{id: q, type: u1}, {id: f, type: u1}], instances: {j: {pos: 0, size: i}, k: {pos: i, type: u1}, i: {value: _io.pos}} => 00 02 04 01 03 => {"q":0,"f":2,"j":"","k":0}
        seq: [{id: q, type: u1}, {id: f, type: u1}], instances: {i: {value: _io.pos}, j: {pos: 0, type: u1, valid: {expr: q > 0 or i < 9}}, k: {pos: i, type: u1}} => 00 02 04 01 03 => {"q":0,"f":2,"j":0,"k":4}
        # Wherever everything ends, through another, and where the one that is read has none.
        seq: [{id: g, type: p}, {id: f, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {value: _io.pos}, j: {pos: 0, size: i}, k: {pos: i, type: u1}}}} => 00 02 04 01 03 => {"g":{"q":0,"j":"0002","k":4},"f":2}
        seq: [{id: g, type: p}, {id: f, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {value: _io.pos}, v: {value: i + 1}, j: {pos: 0, size: v}, k: {pos: i, type: u1}}}} => 01 02 04 01 03 => {"g":{"q":1,"j":"010204","k":4},"f":2}
        seq: [{id: g, type: p}, {id: f, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {value: _io.pos}, h: {pos: j.size, type: u1}, j: {pos: 0, size: i}, k: {pos: i, type: u1}}}} => 01 02 04 01 03 => {"g":{"q":1,"h":4,"j":"0102","k":4},"f":2}
        seq: [{id: g, type: p}, {id: f, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {value: _io.pos}, j: {pos: 0, size: i, if: q == 1}, k: {pos: i, type: u1}}}} => 00 02 04 01 03 => {"g":{"q":0,"k":4},"f":2}
        => 01 02 04 01 03 => {"g":{"q":1,"j":"0102","k":4},"f":2}
        seq: [{id: g, type: p}, {id: f, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {value: _io.pos}, j: {pos: 99, size: i}, k: {pos: i, type: u1}}}} => 01 02 04 01 03 => {"g":{"q":1,"k":4},"f":2}
        # What is read there asks for it.
        seq: [{id: q, type: u1}, {id: f, type: u1}], instances: {i: {value: _io.pos}, j: {pos: 3, type: a}, k: {pos: i, type: u1}}, types: {a: {seq: [{id: e, type: u1}, {id: f, size: _root.i}]}} => 00 02 04 01 03 01 04 => {"q":0,"f":2,"j":{"e":1,"f":"0301"},"k":4}
        "#,
    );
}

#[test]
fn a_field_outside_asks_before_those_that_have_their_turn() {
    // For the computed one, or for the one that is read: from its bytes then.
    reads(
        r#"
        seq: [{id: g, type: p}, {id: f, type: u1, if: g.v > 1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {value: _io.pos}, v: {value: i + 1}, j: {pos: 0, size: v}, k: {pos: i, type: u1}}}} => 01 02 04 01 03 => {"g":{"q":1,"j":"0102","k":2},"f":2}
        seq: [{id: g, type: p}, {id: f, type: u1, if: g.j.size > 1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {value: _io.pos}, j: {pos: 2, size: i}, k: {pos: i, type: u1}}}} => 01 02 04 01 03 => {"g":{"q":1,"j":"0401","k":4},"f":2}
        seq: [{id: g, type: p}, {id: f, type: u1, if: g.i + g.j > 1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, j: {pos: 2, type: u1, valid: {expr: i < 9}}}}} => 01 04 02 01 03 => {"g":{"q":1,"i":4,"j":2},"f":4}
        seq: [{id: g, type: p}, {id: f, type: u1, if: g.v > 1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, j: {pos: 2, type: u1, valid: {expr: i < 9}}, v: {value: i + j}}}} => 01 04 02 01 03 => {"g":{"q":1,"i":4,"j":2,"v":6},"f":4}
        seq: [{id: g, type: p}, {id: f, type: u1, if: g.i > 1 and g.j.e > 1}], types: {a: {seq: [{id: e, type: u1}, {id: f, type: u1, if: _parent.i > 1}]}, p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, j: {pos: 2, type: a}}}} => 01 04 02 01 03 => {"g":{"q":1,"i":4,"j":{"e":2,"f":1}},"f":4}
        # What is read in the other asks for nothing that depends on it.
        seq: [{id: g, type: p}, {id: f, type: u1, if: g.j.e > 1}], types: {a: {seq: [{id: e, type: u1}, {id: f, type: u1, if: _parent.q > 1}]}, p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, j: {pos: 2, type: a}}}} => 01 04 02 01 03 => {"g":{"q":1,"i":2,"j":{"e":2}},"f":4}
        # Whichever is named first in a value asks first, and a condition before a place. A name may be that of another structure.
        seq: [{id: g, type: p}, {id: f, type: u1, if: g.v > 1}, {id: t, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, j: {pos: 3, type: u1, valid: {expr: i < 9}}, v: {pos: j, type: u1, if: i > 0}}}} => 01 04 03 02 06 05 07 08 09 => {"g":{"q":1,"i":4,"j":2,"v":3},"f":4,"t":3}
        seq: [{id: g, type: p}, {id: f, type: u1, if: g.v}, {id: t, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, j: {pos: 3, type: u1, valid: {expr: i < 9}}, v: {value: i > 0 and j > 0}}}} => 01 04 03 02 06 05 07 08 09 => {"g":{"q":1,"i":4,"j":2,"v":true},"f":4,"t":3}
        seq: [{id: h, type: b}, {id: g, type: p}, {id: f, type: u1, if: g.v > 1}, {id: t, type: u1}], types: {b: {seq: [{id: e, type: u1}], instances: {j: {pos: 0, type: u1}}}, p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, j: {pos: 3, type: u1, valid: {expr: i < 9}}, v: {value: _root.h.j + i}}}} => 01 04 03 02 06 05 07 08 09 => {"h":{"e":1,"j":1},"g":{"q":4,"i":3,"j":2,"v":4},"f":3,"t":2}
        seq: [{id: g, type: p}, {id: t, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {v: {value: i + 1}, w: {value: k + 1}, i: {pos: _io.pos, type: u1}, k: {pos: 3, type: u1, valid: {expr: i < 9}}}}} => 01 04 03 02 06 05 07 08 09 => {"g":{"q":1,"v":4,"w":3,"i":3,"k":2},"t":4}
        "#,
    );
}

#[test]
fn a_structure_that_is_named_from_above_is_the_one_that_names_it() {
    // By the names that lead to it from the first structure, or from the one
    // that holds it.
    reads(
        r#"
        seq: [{id: g, type: p}, {id: f, type: u1, if: g.v > 1}], types: {p: {seq: [{id: q, type: u1}], instances: {v: {value: _root.g.i}, i: {pos: _io.pos, type: u1}}}} => 01 04 02 01 03 => {"g":{"q":1,"v":4,"i":4},"f":4}
        seq: [{id: g, type: p}, {id: f, type: u1, if: g.v > 1}], types: {p: {seq: [{id: q, type: u1}], instances: {v: {value: _parent.g.w}, w: {value: i + 0}, i: {pos: _io.pos, type: u1}}}} => 01 04 02 01 03 => {"g":{"q":1,"v":4,"w":4,"i":4},"f":4}
        seq: [{id: g, type: p}, {id: f, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {v: {value: _root.g.i}, i: {pos: _io.pos, type: u1}}}} => 01 04 02 01 03 => {"g":{"q":1,"v":2,"i":2},"f":4}
        # From the place of an instance, and what depends on nothing from its bytes.
        seq: [{id: g, type: p}, {id: f, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {j: {pos: 1, type: a}, i: {pos: _io.pos, type: u1}}}, a: {seq: [{id: r, type: u1}], instances: {k: {pos: 2, type: b}}}, b: {seq: [{id: e, type: u1}], instances: {l: {pos: _root.g.i, type: u1}}}} => 01 04 02 01 03 => {"g":{"q":1,"j":{"r":4,"k":{"e":2,"l":2}},"i":2},"f":4}
        seq: [{id: g, type: p}, {id: f, type: u1}], types: {p: {seq: [{id: q, type: u1}], instances: {j: {pos: 1, type: a}, k: {pos: 1, type: u1, valid: {expr: _root.g.q < 9}}}}, a: {seq: [{id: r, type: u1}, {id: s, type: u1, if: _root.g.q < 9}]}} => 01 04 02 01 03 => {"g":{"q":1,"j":{"r":4,"s":2},"k":4},"f":4}
        "#,
    );
}

#[test]
fn one_written_after_is_asked_for_by_a_field_outside_or_from_these_bytes() {
    // Where the field may ask for the computed one, that is in its turn all the
    // same if it is written before. Where it may ask for the other, the computed
    // one is always asked for from its bytes if it is written after.
    reads(
        r#"
        seq: [{id: g, type: p, size: 6}, {id: f, type: u1, if: g.i > 2}], types: {p: {seq: [{id: q, type: u2be}], instances: {j: {pos: _io.pos, type: u1, valid: {expr: i < 9}}, i: {value: _io.pos}}}} => 01 04 03 02 06 05 07 08 09 => {"g":{"q":260,"j":3}}
        seq: [{id: g, type: p, size: 6}, {id: f, type: u1, if: g.i > 1}], types: {p: {seq: [{id: q, type: u2be}], instances: {j: {pos: 3, size: i}, i: {value: _io.pos}}}} => 01 04 03 02 06 05 07 08 09 => {"g":{"q":260,"j":"0206"},"f":7}
        seq: [{id: g, type: p, size: 6}, {id: f, type: u1, if: g.i > 1 and g.j.size > 1}], types: {p: {seq: [{id: q, type: u2be}], instances: {j: {pos: 3, size: i}, i: {value: _io.pos}}}} => 01 04 03 02 06 05 07 08 09 => {"g":{"q":260,"j":"0206"},"f":7}
        seq: [{id: g, type: p, size: 6}, {id: f, type: u1, if: g.j.size > 1 and g.i > 1}], types: {p: {seq: [{id: q, type: u2be}], instances: {j: {pos: 1, size: i}, i: {value: _io.pos}}}} => 01 04 03 02 06 05 07 08 09 => {"g":{"q":260,"j":"04"}}
        seq: [{id: g, type: p, size: 6}, {id: f, type: u1, if: g.q > 1 and g.i > 1}], types: {p: {seq: [{id: q, type: u2be}], instances: {i: {value: _io.pos}, j: {pos: 1, size: i}}}} => 00 01 03 02 06 05 07 08 09 => {"g":{"q":1,"j":"0103"}}
        => 01 04 03 02 06 05 07 08 09 => {"g":{"q":260,"j":"0403"},"f":7}
        seq: [{id: g, type: p, size: 6}, {id: f, type: u1, if: g.q > 1 and g.j.size > 1}], types: {p: {seq: [{id: q, type: u2be}], instances: {j: {pos: 1, size: i}, i: {value: _io.pos}}}} => 00 01 03 02 06 05 07 08 09 => {"g":{"q":1,"j":"01"}}
        => 01 04 03 02 06 05 07 08 09 => {"g":{"q":260,"j":"04"}}
        "#,
    );
}

#[test]
fn what_is_asked_for_once_everything_is_read_is_in_its_turn() {
    // The instances of a structure were asked for by then. A number that may not
    // be used is the same all the same.
    reads(
        r#"
        seq: [{id: o, type: o}, {id: t, type: u1}], instances: {x: {pos: o.w, type: u1}}, types: {o: {seq: [{id: g, type: p}], instances: {w: {value: g.j.e + 0}}}, a: {seq: [{id: e, type: u1}, {id: s, type: u1, if: _parent.i > 0}]}, p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, j: {pos: 3, type: a}}}} => 01 04 03 02 06 05 07 08 09 => {"o":{"g":{"q":1,"i":3,"j":{"e":2,"s":6}},"w":2},"t":4,"x":3}
        seq: [{id: o, type: o}, {id: t, type: u1}], types: {o: {seq: [{id: r, type: u1}], instances: {y: {pos: 1, type: p}, x: {pos: y.w, type: u1}}}, a: {seq: [{id: e, type: u1}, {id: s, type: u1, if: _parent.i > 0}]}, p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, w: {value: j.e + 0}, j: {pos: 3, type: a}}}} => 01 04 03 02 06 05 07 08 09 => {"o":{"r":1,"y":{"q":4,"i":3,"w":2,"j":{"e":2,"s":6}},"x":3},"t":4}
        seq: [{id: q, type: u1}, {id: t, type: u1}], instances: {i: {value: _io.pos}, a: {pos: 'q > 1 ? j : 2', type: u1}, j: {pos: 3, type: u1, valid: {expr: i < 9}}, l: {pos: i, type: u1}} => 01 04 03 02 06 05 07 08 09 => {"q":1,"t":4,"a":3,"j":2,"l":3}
        => 02 04 03 02 06 05 07 08 09 => {"q":2,"t":4,"a":3,"j":2,"l":3}
        seq: [{id: q, type: u1}, {id: t, type: u1}], instances: {k: {value: _io.pos}, i: {value: 10 / q}, j: {pos: 1, type: u1, valid: {expr: q == 0 or i < 99}}} => 00 04 03 02 06 05 07 08 09 => {"q":0,"t":4,"k":2,"j":4}
        => 01 04 03 02 06 05 07 08 09 => {"q":1,"t":4,"k":2,"i":10,"j":4}
        seq: [{id: q, type: u1}, {id: t, type: u1}], instances: {k: {value: '(_io.pos * 5).to_s'}, j: {pos: 4, size: k.length}, l: {pos: k.length, type: u1}} => 01 04 03 02 06 05 07 08 09 => {"q":1,"t":4,"j":"0605","l":3}
        seq: [{id: q, type: u1}, {id: t, type: u1}], instances: {i: {pos: _io.pos, type: u1}, g: {pos: 2, type: p}}, types: {p: {seq: [{id: e, type: u1}, {id: s, type: u1, if: _root.q > 0}], instances: {k: {pos: 3, type: u1}}}} => 01 04 03 02 06 05 07 08 09 => {"q":1,"t":4,"i":3,"g":{"e":3,"s":2,"k":2}}
        "#,
    );
}
