//! What is refused of instances with no position that are asked for where
//! bits of a byte are left. What is read rightly is held against Kaitai in
//! the tests of the engines.

use trame_testing::lowering::{library, made, places, refuses};

const BITS: &str = "instance/with no position, before or after part of a byte";

const PERHAPS: &str = "instance/with no position, asked for by a field that may not ask";

#[test]
fn bits_that_may_be_gone_on_from_are_not_passed() {
    let z = |cond: &str| format!("{{id: x, type: b3}}, {{id: z, type: b5, if: {cond}}}");
    let (w, v) = ("w: {type: u1}", "v: {type: b4}");
    let within = "seq: [{id: a, type: b2}, {id: p, type: p}], types: {p: {seq: [";
    let k = "{id: k, type: b3, valid: {expr: w > 0}}";
    refuses(
        "{meta: {id: t, bit-endian: be}, $}",
        &format!(
            "
        seq: [{one}], instances: {{{w}}} => lowered
        # It is not asked for whatever the file says, or once the field began.
        seq: [{perhaps}], instances: {{{w}}} => t/w: {PERHAPS}
        seq: [{{id: x, type: b3}}, {k}], instances: {{{w}}} => t/w: {PERHAPS}
        # It goes on from these bits itself, or some of its own are left.
        seq: [{one}], instances: {{w: {{type: b4}}}} => t/w: {BITS}
        seq: [{one}], instances: {{w: {{type: b8}}}} => t/w: {BITS}
        seq: [{inside}], instances: {{w: {{type: q}}}}, types: {{q: {{seq: [{{id: a, type: b3}}]}}}} => t/w: {BITS}
        seq: [{inside}], instances: {{w: {{type: q}}}}, types: {{q: {{seq: [{{id: a, type: u1}}, {{id: b, type: b3}}]}}}} => t/w: {BITS}
        # Whatever the field reads.
        seq: [{{id: x, type: b3}}, {{id: z, size: w}}], instances: {{{w}}} => lowered
        seq: [{{id: x, type: b3}}, {{id: z, size: w}}], instances: {{w: {{type: b8}}}} => t/w: {BITS}
        # One at a place of its own puts the stream back.
        seq: [{at}], instances: {{{w}, k: {{pos: 0, type: u1}}}} => lowered
        # The one that is asked for first says so for the others.
        seq: [{two}], instances: {{{w}, v: {{type: u1}}}} => lowered
        seq: [{two}], instances: {{{w}, {v}}} => t/v: {BITS}
        seq: [{back}], instances: {{{w}, {v}}} => t/v: {BITS}; t/w: {BITS}
        # What a structure starts in is left by what holds it.
        {within}{{id: x, type: b3}}, {{id: z, type: b5, if: w > 0}}], instances: {{{w}}}}}}} => lowered
        {within}{{id: z, type: b5, if: w > 0}}], instances: {{{w}}}}}}} => t::p/w: {BITS}
        # So is what chooses the order of the bytes, which comes first.
        {within}{one}], meta: {{endian: {{switch-on: 'w > 0 ? 1 : 0', cases: {{1: be, _: le}}}}}}, instances: {{{w}}}}}}} => t::p/w: {BITS}
        ",
            one = z("w == 1"),
            inside = z("w.a == 1"),
            perhaps = z("x == 3 and w == 1"),
            at = z("k == 1"),
            two = z("w + v == 1"),
            back = z("v + w == 1"),
        ),
    );
}

#[test]
fn bits_are_gone_on_from_when_it_was_read_before() {
    // What chooses the order of the bytes asks for it first: `z` is read
    // after `x`, in the same byte.
    let order = "meta: {endian: {switch-on: 'w > 0 ? 1 : 0', cases: {1: be, _: le}}}";
    let seq = "seq: [{id: x, type: b3}, {id: z, type: b5, if: w > 0}]";
    places(
        &format!(
            "{{meta: {{id: t, bit-endian: be}}, seq: [{{id: p, type: p, size: 4}}],
              types: {{p: {{{order}, {seq}, instances: {{w: {{type: u1}}}}}}}}}}"
        ),
        "
        01 e5 00 00 => 4: t/p 0..4, t::p/w 0..1, t::p/x 1..2, t::p/z 1..2
        ",
    );
}

#[test]
fn who_asks_first_is_looked_for_through_so_many_steps() {
    // `n` fields that ask for one instance each, which `n` computed ones
    // name one through the other.
    let read = |n: usize| {
        let each = |one: &dyn Fn(usize) -> String| (0..n).map(one).collect::<Vec<_>>().join(", ");
        let fields =
            each(&|i| format!("{{id: x{i}, type: b3}}, {{id: z{i}, type: b5, if: w{i} > 0}}"));
        let taking = each(&|i| format!("w{i}: {{type: u1}}"));
        let first = each(&|i| format!("w{i}"));
        let computed = each(&|i| match i {
            0 => format!("c0: {{value: '[{first}]'}}"),
            _ => format!("c{i}: {{value: 'c{}'}}", i - 1),
        });
        let meta = "meta: {id: t, bit-endian: be}";
        let source = format!("{{{meta}, seq: [{fields}], instances: {{{taking}, {computed}}}}}");
        made(&library(&source)).err().unwrap_or_default()
    };
    assert_eq!(read(30), [""; 0]);
    let refused = read(300);
    let bits = refused.iter().filter(|one| one.contains(BITS));
    assert!((1..300).contains(&bits.count()), "{refused:?}");
}
