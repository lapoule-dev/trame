//! What is refused of instances with no position that a field may ask for,
//! and what those that can be read cost. What is read rightly is held against
//! Kaitai in the tests of the engines.

use trame_testing::lowering::{lowered, refuses};

const PERHAPS: &str = "instance/with no position, asked for by a field that may not ask";

const ELSEWHERE: &str = "instance/with no position, asked for where its stream may be elsewhere";

#[test]
fn only_the_fields_of_the_structure_may_ask_for_it() {
    let w = "w: {type: u1}";
    let z = "{id: z, type: u1, if: n == 1 and w == 2}";
    let q = "types: {q: {instances: {v: {value: _parent.w}}}}";
    let order = "{switch-on: '_parent.n == 1 ? w : 0', cases: {2: be, _: le}}";
    refuses(
        "{meta: {id: t, bit-endian: be}, seq: [{id: n, type: $}",
        &format!(
            "
        u1}}, {z}], instances: {{{w}}} => lowered
        # In an instance, which goes elsewhere and is put back.
        u1}}, {{id: z, type: u1, if: n == 1 and i == 1}}], instances: {{i: {{pos: 'n == 1 ? w : 0', type: u1}}, {w}}} => t/w: {ELSEWHERE}
        u1}}, {{id: z, type: u1, if: n == 1 and i.size == 1}}], instances: {{i: {{pos: 0, size: w}}, {w}}} => t/w: {ELSEWHERE}
        # In another structure, whose turn it is before.
        u1}}, {{id: q, type: q}}, {{id: z, type: u1, if: n == 1 and q.v == 2}}], instances: {{{w}}}, {q} => t/w: {PERHAPS}
        u1}}, {{id: q, type: q}}, {z}], instances: {{{w}}}, {q} => t/w: {PERHAPS}
        # The byte order is chosen before any field.
        u1}}, {{id: q, type: q}}], types: {{q: {{meta: {{endian: {order}}}, seq: [{{id: a, type: u2}}], instances: {{{w}}}}}}} => t::q/w: {PERHAPS}
        # Once the field has begun, and beside part of a byte.
        u1, valid: {{expr: n == 1 and w == 2}}}}], instances: {{{w}}} => t/w: {PERHAPS}
        b4}}, {z}], instances: {{{w}}} => t/w: {PERHAPS}
        u1}}, {z}], instances: {{w: {{type: b4}}}} => t/w: {PERHAPS}
        b4}}, {{id: p, type: p}}], types: {{p: {{seq: [{{id: z, type: b4, if: _parent.n == 1 and w == 2}}], instances: {{{w}}}}}}} => t::p/w: {PERHAPS}
        # Something else is read of the stream after the structure.
        u1}}, {{id: p, type: p}}, {{id: k, type: u1}}], types: {{p: {{seq: [{{id: z, type: u1, if: _parent.n == 1 and w == 2}}], instances: {{{w}}}}}}} => t::p/w: {PERHAPS}
        "
        ),
    );
}

#[test]
fn only_what_waits_for_the_run_costs_more() {
    let kept = |fields: &str| {
        let rest = "instances: {w: {type: u1}}";
        let source = format!("{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, {fields}], {rest}}}");
        let rules = &lowered(&source).plan.rules;
        rules
            .iter()
            .map(|rule| rule.slots - rule.params)
            .sum::<usize>()
    };
    // A field that asks for it whatever the file says is told by the plan.
    assert_eq!(kept("{id: z, type: u1, if: w == 2}"), 1);
    let perhaps = "{id: z, type: u1, if: n == 1 and w == 2}";
    assert_eq!(kept(perhaps), 6);
    // What says where the stream stands keeps it where that field asks.
    let beside = |said: &str| format!("{perhaps}, {{id: y, type: u1, if: {said}}}");
    assert_eq!(kept(&beside("_io.pos == 3")), kept(&beside("n == 3")));
}
