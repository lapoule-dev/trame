//! What is refused of instances that say where a stream stands, and that
//! another asks for from its own bytes before anything else does: a plan
//! would read them where everything ends. What is read rightly is held
//! against Kaitai in the tests of the engines.

use trame_testing::lowering::{described, refuses, unreads};

/// A structure `g` that is read before one byte more, and what it has.
fn held(rest: &str) -> String {
    described(&format!(
        "seq: [{{id: g, type: p}}, {{id: f, type: u1$}}]\ntypes: {{{rest}}}"
    ))
}

#[test]
fn one_that_a_field_outside_has_read_asks_before_the_end() {
    let of = |instances: &str| {
        held(&format!(
            "p: {{seq: [{{id: q, type: u1}}], instances: {{i: {{pos: _io.pos, type: u1}}, {instances}}}}}, a: {{seq: [{{id: e, type: u1}}, {{id: s, type: u1, if: _parent.i > 1}}]}}, b: {{seq: [{{id: e, type: u1}}], instances: {{k: {{pos: 3, type: u1, valid: {{expr: _parent.i < 9}}}}}}}}"
        ))
    };
    let elsewhere = "t::p/i: instance/that depends on where the stream is, asked for from another structure once it moved";
    for (instances, asked) in [
        ("j: {pos: 2, type: u1, valid: {expr: i < 9}}", "g.j > 1"),
        // Whichever is named first in a value asks first, and a condition
        // before a place.
        (
            "j: {pos: 2, type: u1, valid: {expr: i < 9}}, v: {value: j + i}",
            "g.v > 1",
        ),
        (
            "j: {pos: 2, type: u1, valid: {expr: i < 9}}, v: {pos: i, type: u1, if: j > 1}",
            "g.v > 1",
        ),
        // By what is read there, and by what that reads in its turn.
        ("j: {pos: 2, type: a}", "g.j.e > 1"),
        ("j: {pos: 2, type: a}, v: {value: j.e}", "g.v > 1"),
        // The same place would be found after all, but not for sure.
        (
            "j: {pos: 2, type: a}, v: {value: 'q > 1 ? i : 0'}",
            "g.v + g.j.e > 1",
        ),
    ] {
        refuses(&of(instances), &format!(", if: {asked} => {elsewhere}"));
    }
    // Through the structure that holds it, or what that gives back.
    for (field, asked) in [
        ("g", "o.g.j.e"),
        ("g", "o.w"),
        ("g, size: 3", "o.w"),
        ("g", "o.x"),
    ] {
        let held = of("j: {pos: 2, type: a}")
            .replace("[{id: g, type: p}", "[{id: o, type: o}")
            .replace("types: {", "types: {o: {seq: [{id: g, type: p}], instances: {n: {pos: 0, type: u1}, w: {value: g.j.e + 0}, x: {pos: w, type: u1}}}, ")
            .replace("id: g, type: p", &format!("id: {field}, type: p"));
        refuses(&held, &format!(", if: {asked} > 1 => {elsewhere}"));
    }
    // Two places ask for it in turn: neither is known to be the first.
    let inner = of("j: {pos: 2, type: b}");
    let whole = elsewhere.replace("/i", "");
    refuses(&inner, &format!(", if: g.j.k > 1 => {whole}; {elsewhere}"));
    // One that is read apart has its own stream, where its bytes are too.
    let apart = of("j: {pos: 2, type: a}").replace("type: p}", "type: p, size: 4}");
    refuses(&apart, &format!(", if: g.j.e > 1 => {elsewhere}"));
}

#[test]
fn so_does_what_is_named_through_the_structures_above() {
    // The structure that has it is named by the one that reads it: it is as
    // if nothing had asked for it, unless something did.
    let types = "a: {seq: [{id: e, type: u1}, {id: s, type: u1, if: _root.g.i > 1}]}, b: {seq: [{id: e, type: a}]}, c: {seq: [{id: e, type: u1}], instances: {k: {pos: 3, type: u1, valid: {expr: _root.g.i < 9}}}}, d: {seq: [{id: e, type: c}]}, h: {params: [{id: x, type: u1}], seq: [{id: e, size: x}]}";
    let of = "instance/that depends on where the stream is, asked for";
    let first = format!("{of} before by one that is not read");
    let elsewhere = format!("{of} from another structure once it moved");
    let begun = format!("{of} by a field that is begun");
    unreads(
        &described(&format!(
            "seq: [{{id: g, type: p}}, {{id: f, type: u1}}]\ntypes: {{p: {{seq: [{{id: q, type: u1}}], instances: {{j: {{pos: 1, $}}, i: {{pos: _io.pos, type: u1}}}}}}, {types}}}"
        )),
        &format!(
            "
        type: u1, valid: {{expr: _root.g.i < 9}} => t::p/i <- t::p/i: {first}, t::p/j <- t::p/j: {begun}
        type: a => t::p/i <- t::p/i: {first}, t::p/j <- t::p/j: {elsewhere}
        type: b => t::p/i <- t::p/i: {first}, t::p/j <- t::p/j: {elsewhere}
        type: c => t::c/k <- t::p/j: {elsewhere}, t::p/i <- t::p/i: {first}
        type: d => t::c/k <- t::p/j: {elsewhere}, t::p/i <- t::p/i: {first}
        type: h(_root.g.i) => t::p/i <- t::p/i: {first}, t::p/j <- t::p/j: {begun}
        # What says the same anywhere is read.
        type: u1, valid: {{expr: _root.g.q < 9}} => all read
            "
        ),
    );
}

#[test]
fn a_computed_one_is_not_asked_for_in_its_turn_for_sure() {
    // A field outside may have the other read before: from its bytes then. So
    // it may be from those of a third.
    let of = |instances: &str| {
        held(&format!(
            "p: {{seq: [{{id: q, type: u1}}], instances: {{{instances}}}}}"
        ))
    };
    let elsewhere = "instance/that depends on where the stream is, asked for from another structure once it moved";
    let (i, j) = ("i: {value: _io.pos}", "j: {pos: 1, size: i}");
    for (instances, asked, which) in [
        (format!("{i}, {j}"), "g.q > 1 and g.j.size", "j"),
        (format!("{i}, {j}, k: {{pos: 0, size: i}}"), "g.k.size", "k"),
        (format!("{j}, k: {{pos: 0, size: i}}, {i}"), "g.k.size", "k"),
        (
            format!("{i}, j: {{pos: i, type: u1}}, k: {{pos: 0, size: 'q == 1 ? i : 2'}}"),
            "g.k.size",
            "k",
        ),
    ] {
        refuses(
            &of(&instances),
            &format!(", if: {asked} > 1 => t::p/{which}: {elsewhere}"),
        );
    }
    // It may ask for the computed one itself, and the other is left out.
    for size in ["", ", size: 6"] {
        unreads(
            &of(&format!("{j}, {i}")).replace("g, type: p", &format!("g, type: p{size}")),
            &format!(
                "
                , if: g.i > 1 => all read
                , if: g.q > 1 and g.i > 1 => t::p/j <- t::p/j: {elsewhere}
                "
            ),
        );
    }
}

#[test]
fn nor_is_one_that_may_have_no_value() {
    // Kaitai works it out again where it is asked for next, and reads the rest.
    let source = described(
        "seq: [{id: q, type: u1}, {id: n, type: u1, if: q > 0}, {id: m, type: u1, repeat: expr, repeat-expr: q}, {id: s, type: s}, {id: f, type: u1}]
types: {s: {seq: [{id: e, type: u1}]}}
instances: {i: {$}, j: {pos: 0, size: 2, valid: {expr: q == 0 or i > 0}}}",
    );
    let elsewhere = "t/j <- t/j: instance/that depends on where the stream is, asked for from another structure once it moved";
    unreads(
        &source,
        &format!(
            "
            value: _io.pos => all read
            value: _io.pos + f => all read
            value: '(_io.pos + f) * 2 / 3 % 4 << 1 >> 2' => all read
            value: 'not _io.eof and f == 1 ? -1 : _io.size' => all read
            value: '_io.pos.to_s.length' => all read
            value: _io.pos / f => {elsewhere}
            value: _io.pos % f => {elsewhere}
            value: _io.pos << f => {elsewhere}
            value: _io.pos >> f => {elsewhere}
            value: _io.pos / 0 => {elsewhere}
            value: _io.pos + n => {elsewhere}
            value: '_io.pos + m[0]' => {elsewhere}
            value: _io.pos + m.first => {elsewhere}
            value: _io.pos + s.e => {elsewhere}
            value: _io.pos, if: q > 0 => {elsewhere}
            "
        ),
    );
}

#[test]
fn what_a_computed_one_asks_for_is_not_where_everything_ends() {
    // It asks for `i` from the bytes of `k`, and no plan does. By names that
    // lead to the structure from above, a plan reads it apart.
    let of = |instances: &str| {
        described(&format!(
            "seq: [{{id: g, type: p}}, {{id: h, type: p}}, {{id: f, type: u1}}]\ntypes: {{p: {{seq: [{{id: q, type: u1}}], instances: {{{instances}, i: {{pos: _io.pos, type: u1}}, k: {{pos: 3, type: u1, valid: {{expr: i < 9}}}}}}}}}}"
        ))
    };
    let before = "asked for before by one that is not read";
    let depends = "instance/that depends on where the stream is";
    let both =
        format!("t::p/i <- t::p/i: {depends}, {before}, t::p/k <- t::p/i: {depends}, {before}");
    unreads(
        &of("$"),
        &format!(
            "
            v: {{value: i + 1}}, w: {{value: k + 1}} => all read
            v: {{value: k + 1}} => {both}
            v: {{value: 'q > 1 ? i : k'}} => {both}
            # Of the second of two structures, it is another that is asked first.
            v: {{value: _root.g.i + 1}}, w: {{value: k + 1}} => {both}
            v: {{pos: _root.g.q, type: u1}} => all read
            # The first name that may ask for it is not the last.
            v: {{value: '(q > 1 ? i : 0) + i'}}, w: {{value: k + 1}} => all read
            v: {{value: '(q > 1 ? i : 0) + k'}} => {both}
            "
        ),
    );
    let above = described(
        "seq: [{id: g, type: p, size: 6}, {id: f, type: u1, if: g.q > 1 and g.i > 2}]
types: {p: {seq: [{id: q, type: u1}], instances: {a: {pos: _root.g.b % 6, type: u1}, b: {pos: 1, type: u1, valid: {expr: q > 0 or i < 9}}$, i: {pos: _io.pos, type: u1}}}}",
    );
    refuses(
        &above,
        &format!(
            "
            , c: {{pos: i % 6, type: u1, valid: {{expr: a < 9}}}} => t::p/i: {depends}, {before}
            , c: {{pos: q % 6, type: u1}} => t::p/i: {depends}, {before}
            "
        ),
    );
}

#[test]
fn one_left_out_elsewhere_may_ask_through_others_of_the_structure() {
    // `x` has its turn before `y`, and asks for `i` from the bytes of `j`: that
    // is where `i` is read. Without it, `i` is told to be left out.
    let source = described(
        "seq: [{id: r, type: u1}, {id: t, type: u1}]
instances: {$}
types: {a: {seq: [{id: e, type: u1}, {id: s, type: u1, if: _parent.i > 0}]}, p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, w: {value: j.e + 0}, j: {pos: 3, type: a}}}}",
    );
    let depends = "instance/that depends on where the stream is";
    let moved = "asked for from another structure once it moved";
    let left = format!("{depends}, asked for before by one that is not read");
    let through = format!(
        "t/x <- t::p/i: {depends}, {moved}, t::p/i <- t::p/i: {left}, t::p/j <- t::p/j: {depends}, {moved}"
    );
    unreads(
        &source,
        &format!(
            "
            y: {{pos: 1, type: p}}, x: {{pos: y.j.e, type: u1}} => all read
            x: {{pos: y.j.e, type: u1}}, y: {{pos: 1, type: p}} => {through}
            x: {{pos: y.w, type: u1}}, y: {{pos: 1, type: p}} => {through}
            # For its place, it asks for `i` where the stream stands anyway.
            x: {{pos: y.i, type: u1, if: x == 1}}, y: {{pos: 1, type: p}} => t/x <- t/x: instance/defined by itself; t/x: {depends}, {moved}
            "
        ),
    );
}
