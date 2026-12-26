//! Which structures a function may be handed before they are read: those
//! that what hands them can read again, and none that would then be another,
//! or not yet be all that it is.

use trame_testing::lowering::unreads;

const LATER: &str = "expr/a structure that is read later or read again, handed";

/// What is read, and what is not and why, with `LATER` for the refusal of
/// such a structure.
#[track_caller]
fn read_or_not(source: &str, lines: &str) {
    let later = format!("t::kid/x <- t/k: {LATER}");
    unreads(source, &lines.replace("LATER", &later));
}

const FIELDS: &str = "
meta: {id: t, bit-endian: be, ks-opaque-types: true}
seq: [{id: k, type: kid}, {id: y, type: u1}, $]
types:
  kid: {seq: [{id: b, type: u1}], instances: {x: {pos: 0, size: 1, process: f(_root.z)}}}
  sub: {seq: [{id: q, type: u1}]}
  bits: {seq: [{id: q, type: b4}]}
  given: {params: [{id: n}], seq: [{id: q, type: u1}]}
  hands: {seq: [{id: q, size: 1, process: f(1)}]}
  hands_in: {seq: [{id: q, type: hands}]}
  hands_at: {seq: [{id: q, type: u1}], instances: {far: {pos: 0, size: 1, process: f(1)}}}
  unknown: {seq: [{id: q, type: nowhere}]}
  decoded: {seq: [{id: q, size: 1, process: xor(1)}]}
enums: {e: {1: one}}
";

#[test]
fn a_structure_that_is_read_the_same_again_is_handed() {
    read_or_not(
        FIELDS,
        "
        {id: z, type: sub} => all read
        {id: z, type: sub, size: y, if: y > 1} => all read
        {id: z, type: sub, size-eos: true} => all read
        {id: z, type: given(k.b + y)} => all read
        {id: z, type: 'given([y, k.b][0])'} => all read
        # Several at once, or bytes that were decoded.
        {id: z, type: sub, repeat: eos} => LATER; t/k: expr/a value of what hands a structure to a function, read ahead or again
        {id: z, type: sub, size: 1, process: xor(1)} => LATER
        # One that must be something, which is said where it is read.
        {id: z, type: sub, valid: {expr: _.q > 1}} => LATER
        # A structure that something else holds.
        {id: z, type: sub, parent: k} => LATER
        # Whose type the file says.
        {id: z, type: {switch-on: y, cases: {1: sub, 2: bits}}} => LATER
        # Said of the stream, or by names that are looked up from there.
        {id: z, type: given(_io.pos)} => LATER
        {id: z, type: sub, if: _io.pos > 0} => LATER
        {id: z, type: sub, size: _io.size - 2} => LATER
        {id: z, type: given(k.as<kid>.b)} => LATER
        {id: z, type: 'given(e::one.to_i)'} => LATER
        {id: z, type: given(sizeof<sub>)} => LATER
        # After a part of a byte.
        {id: i, type: b4}, {id: z, type: sub} => LATER
        {id: i, type: b4}, {id: z, type: bits} => LATER
        # A function would be called once more.
        {id: z, type: hands} => LATER
        {id: z, type: hands_in} => LATER
        {id: z, type: hands_at} => LATER
        {id: z, type: unknown} => LATER
        {id: z, type: decoded} => all read
        ",
    );
}

/// Where it starts is a place among bytes, and not inside of one.
#[test]
fn it_starts_at_a_whole_byte() {
    read_or_not(
        "
meta: {id: t, bit-endian: be}
seq: [{id: i, type: $}]
types:
  kid: {instances: {x: {pos: 0, size: 1, process: f(_parent.z)}}}
  bits: {seq: [{id: q, type: b4}]}
",
        "
        b4}, {id: k, type: kid}, {id: z, type: bits => LATER
        b8}, {id: k, type: kid}, {id: z, type: bits => all read
        ",
    );
    let within = format!("t::kid/x <- t::nest/k: {LATER}");
    unreads(
        "
meta: {id: t, bit-endian: be}
seq: [{id: i, type: $}]
types:
  nest: {seq: [{id: o, type: u1, if: _io.size > 9}, {id: k, type: kid}, {id: z, type: part, if: _parent.i > 0}]}
  kid: {instances: {x: {pos: 0, size: 1, process: f(_parent.z)}}}
  part: {seq: [{id: q, $}]}
"
        .replacen("{id: i, type: $}", "{id: i, type: FIRST}", 1)
        .replace("FIRST", "u1}, {id: n, type: nest")
        .as_str(),
        &"
        type: u1 => all read
        type: b4 => WITHIN
        "
        .replace("WITHIN", &within),
    );
}

/// What is around the structure is not read yet when it is handed: what it
/// computes from there would be missing.
#[test]
fn a_structure_computes_from_what_it_holds_alone() {
    read_or_not(
        "
meta: {id: t}
seq: [{id: k, type: kid}, {id: y, type: u1}, {id: z, type: sub(y), size: y}]
types:
  kid: {seq: [{id: b, type: u1}], instances: {x: {pos: 0, size: 1, process: f(_root.z)}}}
  sub: {params: [{id: n, type: u1}], seq: [{id: q, type: u1}, {id: i, type: inner}], instances: {c: {value: 1}, $}}
  inner: {seq: [{id: v, type: u1}, {id: w, type: least}], instances: {c: {value: 1}}}
  least: {seq: [{id: v, type: u1}], instances: {c: {value: 1}}}
",
        "
        d: {value: q + i.v} => all read
        d: {value: _io.size + i._io.size} => all read
        d: {value: c + i.c, if: q > 1} => all read
        d: {value: i.size}, size: {value: 3} => all read
        d: {value: _parent.y} => LATER
        d: {value: _root.y} => LATER
        d: {value: n + 1} => LATER
        d: {value: 1, if: n > 1} => LATER
        d: {value: '[q, n][0]'} => LATER
        d: {value: _io.pos} => LATER
        d: {value: _parent._io.size} => LATER
        d: {value: i._parent.q} => LATER
        ",
    );
    read_or_not(
        "
meta: {id: t}
seq: [{id: k, type: kid}, {id: y, type: u1}, {id: z, type: sub}]
types:
  kid: {seq: [{id: b, type: u1}], instances: {x: {pos: 0, size: 1, process: f(_root.z)}}}
  sub: {seq: [{id: q, type: u1}, {id: i, type: inner(q)}]}
  inner: {params: [{id: n, type: u1}], seq: [{id: v, type: u1}, {id: w, type: least}]}
  least: {seq: [{id: v, type: u1}], instances: {d: {value: $}}}
",
        "
        _parent.v => all read
        _parent._parent.q => all read
        # The size of a stream that is still read is not known.
        _io.size => LATER
        _parent._io.size => LATER
        _parent._parent._parent.y => LATER
        _parent.n => LATER
        _root.z.q => LATER
        ",
    );
}

#[test]
fn it_is_read_by_what_hands_it() {
    // One that is held by what it is would be read in itself without end.
    let one = format!("t::kid/x <- t/k: {LATER}");
    let held = format!("{one}; t/z: {LATER}");
    unreads(
        "
meta: {id: t}
seq: [{id: k, type: kid}, {id: z, type: $}]
types:
  kid: {seq: [{id: b, type: u1}], instances: {x: {pos: 0, size: 1, process: f(_root.z)}}}
  sub: {seq: [{id: b, type: u1}]}
  holds: {seq: [{id: k, type: kid}]}
  holds_in: {seq: [{id: k, type: holds}]}
",
        &"
        sub => all read
        holds => HELD
        holds_in => ONE
        "
        .replace("HELD", &held)
        .replace("ONE", &one),
    );
    // Its type is named there as where it is read, and so is what holds it.
    read_or_not(
        "
meta: {id: t}
seq: [{id: k, type: kid}, {id: z, type: sub}, {id: n, type: near}]
types:
  kid:
    seq: [{id: b, type: u1}]
    types: {near: {seq: [{id: q, type: u1}]}}
    instances: {x: {pos: 0, size: 1, process: f($)}}
  sub: {seq: [{id: b, type: u1}]}
  near: {seq: [{id: z, type: sub}]}
",
        "
        _root.z => all read
        _root.n => LATER
        _root.n.z => LATER
        ",
    );
}
