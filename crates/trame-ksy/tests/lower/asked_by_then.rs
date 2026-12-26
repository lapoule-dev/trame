//! What is refused of an instance whose bytes ask for one that depends on
//! where the stream stands, when what had its turn before, or was read
//! before, may have asked for that one. What is read rightly is held against
//! Kaitai in the tests of the engines.

use trame_testing::lowering::unreads;

const PERHAPS: &str =
    "instance/that depends on where the stream is, asked for before by one that may not ask";

const ELSEWHERE: &str = "instance/that depends on where the stream is, asked for from another \
                         structure once it moved";

#[test]
fn what_may_have_been_asked_for_by_then_is_refused() {
    let no = format!("t/i <- t/i: {PERHAPS}");
    let inside = format!("t::p/i <- t::p/i: {PERHAPS}");
    let k = "k: {value: _io.pos}";
    let i = "i: {pos: 1, size: k}";
    let x = "{id: x, type: s}";
    let p = "p: {seq: [{id: d, type: u1}], instances: {i: {pos: 1, size: k}, k: {value: _io.pos}}}";
    let s = |one: &str| format!("s: {{seq: [{{id: c, type: u1}}], instances: {{v: {{{one}}}}}}}");
    let [of, root, named, sized, own, other, far, both, after, deep] = [
        "value: _parent.k",
        "value: _root.k + 1",
        "value: _parent.k2",
        "value: _parent.k3",
        "value: c",
        "value: _parent.y.k",
        "pos: 0, size: _parent.k",
        "pos: 0, size: _parent.k}, w: {value: _parent.k",
        "value: _parent.z.k",
        "value: _root.m.z.k",
    ]
    .map(s);
    unreads(
        "{meta: {id: t}, seq: [{id: a, type: u1}$}",
        &format!(
            "
        # It asks for `k` only where `k2` is there, and has no value elsewhere.
        ], instances: {{k3: {{value: k2 + k}}, {i}, {k}, k2: {{value: k + 1, if: a == 3}}}} => {no}
        ], instances: {{k3: {{value: k + k2}}, {i}, {k}, k2: {{value: k + 1, if: a == 3}}}} => all read
        ], instances: {{k3: {{value: k2 + k}}, k4: {{value: k}}, {i}, {k}, k2: {{value: k + 1, if: a == 3}}}} => all read
        # The instances of what the sequence reads have their turn first.
        , {x}], instances: {{{i}, {k}}}, types: {{{of}}} => {no}
        , {x}], instances: {{{i}, {k}}}, types: {{{root}}} => {no}
        , {x}], instances: {{{i}, {k}, k2: {{value: k}}}}, types: {{{named}}} => {no}
        , {x}], instances: {{{i}, {k}, k2: {{value: k}}}}, types: {{{own}}} => all read
        ], instances: {{x: {{pos: 0, type: s}}, {i}, {k}}}, types: {{{of}}} => {no}
        ], instances: {{{i}, x: {{pos: 0, type: s}}, {k}}}, types: {{{of}}} => all read
        # The sequence asked for it before.
        , {x}, {{id: b, type: u1, if: k > 1}}], instances: {{{i}, {k}}}, types: {{{of}}} => all read
        , {x}, {{id: b, type: u1, if: a == 2 and k > 1}}], instances: {{{i}, {k}}}, types: {{{of}}} => {no}
        # Another `k` is not this one.
        , {x}, {{id: y, type: u}}], instances: {{{i}, {k}}}, types: {{{other}, u: {{seq: [{{id: k, type: u1}}]}}}} => all read
        # One that is read asks for it from its own bytes.
        , {x}], instances: {{k2: {{value: k}}, {i}, {k}}}, types: {{{far}}} => {no}, t::s/v <- t/x: {ELSEWHERE}
        , {x}], instances: {{k2: {{value: k}}, {i}, {k}}}, types: {{{both}}} => {no}, t::s/v <- t/x: {ELSEWHERE}
        , {x}], instances: {{k2: {{value: k}}, {i}, {k}, k3: {{value: j.size}}, j: {{pos: 3, size: k}}}}, types: {{{sized}}} => {no}
        # One that is handed may be this one.
        , {{id: x, type: s(_root)}}], instances: {{{i}, {k}}}, types: {{s: {{params: [{{id: h, type: t}}], instances: {{v: {{value: h.k}}}}}}}} => {no}
        # So does what is read beside the structure, before it or after it.
        , {x}, {{id: z, type: p}}], types: {{{after}, {p}}} => {inside}
        , {{id: z, type: p}}, {x}], types: {{{after}, {p}}} => all read
        , {{id: m, type: u}}], types: {{u: {{seq: [{x}, {{id: z, type: p}}]}}, {after}, {p}}} => {inside}
        , {x}, {{id: m, type: u}}], types: {{u: {{seq: [{{id: z, type: p}}]}}, {deep}, {p}}} => {inside}
        "
        ),
    );
}
