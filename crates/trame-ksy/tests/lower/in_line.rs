//! What is refused of instances with no position that a field may ask for,
//! and what those that can be read cost. What is read rightly is held against
//! Kaitai in the tests of the engines.

use trame_core::plan::{Num, Op};
use trame_testing::lowering::{lowered, refuses};

const PERHAPS: &str = "instance/with no position, asked for by a field that may not ask";

const ELSEWHERE: &str = "instance/with no position, asked for where its stream may be elsewhere";

const BITS: &str = "instance/with no position, before or after part of a byte";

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
        # The bits at the end are left to another when it was read before.
        u1}}, {z}, {{id: c, type: b3}}], instances: {{{w}, x: {{type: b5}}}} => t/w: {BITS}
        u1}}, {z}, {{id: c, type: b8}}], instances: {{{w}, x: {{type: b5}}}} => lowered
        u1}}, {z}, {{id: c, type: b3}}], instances: {{{w}, x: {{type: u1}}}} => lowered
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

#[test]
fn a_condition_is_worked_out_only_where_what_it_asks_for_moves_the_stream() {
    // It says whether a value is there, and that is used as it is. The
    // instance that has the name of an array is one of another structure.
    // The number is recorded after the fields, and that asks whether it is
    // there: the plan is looked at up to the field.
    let plan = |cond: &str, holds: &str| {
        let l = "{id: l, type: u1, repeat: expr, repeat-expr: 2}";
        let seq = format!("{l}, {{id: n, type: q}}, {{id: m, type: p, size: 2}}");
        let types = format!("p: {{instances: {{l: {{type: u1}}}}}}, q: {{seq: [{l}]}}");
        let source = format!(
            "{{meta: {{id: t}}, seq: [{seq}, {{id: z, type: u1, if: '{holds} and v == 1'}}],
              instances: {{v: {{value: 1{cond}}}}}, types: {{{types}}}}}"
        );
        let Op::Seq(all) = lowered(&source).plan.rules.remove(0).body else {
            panic!("a rule of several fields");
        };
        // Where the array starts is kept for what is recorded.
        let kept = |op: &Op| {
            matches!(
                op,
                Op::Let {
                    value: Num::Pos,
                    ..
                }
            )
        };
        let asked = all.iter().position(|op| matches!(op, Op::Switch { .. }));
        let upto = all
            .into_iter()
            .take(asked.expect("a field under a condition") + 1);
        upto.filter(|op| !kept(op)).collect::<Vec<_>>()
    };
    for cond in ["l[1] == 2", "n.l[1] == 2"] {
        let same = plan(&format!(", if: '{cond}'"), cond);
        assert_eq!(same, plan("", cond));
        assert_ne!(same, plan(&format!(", if: '{cond}'"), "n.l[0] == 2"));
    }
    assert_ne!(plan(", if: 'm.l == 2'", "m.l == 2"), plan("", "m.l == 2"));
}
