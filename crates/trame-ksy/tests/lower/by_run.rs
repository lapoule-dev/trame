//! What is written for an instance that is read where the run first asks for
//! it, and what is refused of one.

use trame_core::plan::Op;
use trame_testing::lowering::{described, lowered, refused, unreads};
use trame_testing::tag;
use trame_testing::threads::in_time;

/// How many times a plan writes what reads the instance `w`, with this
/// sequence.
fn times(seq: &str) -> usize {
    times_of("pos: _io.pos, type: u1", seq)
}

/// The same of one with these keys.
fn times_of(w: &str, seq: &str) -> usize {
    let source = format!("seq: [{seq}]\ninstances: {{w: {{{w}}}}}");
    let plan = lowered(&described(&source)).plan;
    let mut times = 0;
    for rule in &plan.rules {
        rule.body.each(&mut |op| {
            // One that covers nothing says that it was left out.
            if let Op::Field { field, body } = op {
                let read = **body != Op::Seq(Vec::new());
                let of_w = plan.fields[*field as usize] == "t/w";
                times += usize::from(read && of_w);
            }
        });
    }
    times
}

#[test]
fn it_is_written_once_for_each_that_may_ask_first() {
    let n = "{id: n, type: u1}";
    let perhaps = "{type: u1, if: n == 0 or w == 1}";
    for (seq, wanted) in [
        // What the description says is written as it was.
        (format!("{n}, {{type: u1, if: w == 1}}, {perhaps}"), 1),
        (n.to_string(), 1),
        // Any other once more for the end, unless something asks for it in
        // any case before that.
        (format!("{n}, {perhaps}"), 2),
        (format!("{n}, {perhaps}, {perhaps}"), 3),
        (format!("{n}, {perhaps}, {{type: u1, if: w == 1}}"), 2),
        (
            format!("{n}, {perhaps}, {{type: u1, if: w == 1}}, {perhaps}"),
            2,
        ),
        // What a way asked for is read for all that follows on it.
        (format!("{n}, {{type: u1, if: n == 0 or w == 1 + w}}"), 2),
        (
            format!("{n}, {{size: w, if: n == 0, repeat: expr, repeat-expr: w}}"),
            2,
        ),
    ] {
        assert_eq!(times(&seq), wanted, "{seq}");
    }
}

#[test]
fn it_is_refused_where_the_run_cannot_tell() {
    let begun = "instance/that depends on where the stream is, asked for by a field that is begun";
    let before = "instance/that depends on where the stream is, asked for before by a field that may not ask";
    for (rest, at, construct) in [
        // Among the elements of a repetition, but for the first of all.
        (
            "seq: [{id: n, type: u1}, {id: x, type: u1, repeat: until, repeat-until: _ == 3 or _ == w}]
instances: {w: {pos: _io.pos, type: u1}}",
            "t/x",
            begun,
        ),
        (
            "seq: [{id: n, type: u1}, {id: x, size: 'n == 1 ? w : 2', repeat: expr, repeat-expr: 2}]
instances: {w: {pos: _io.pos, type: u1}}",
            "t/x",
            begun,
        ),
        // Handed to a structure that may not ask for it.
        (
            "seq: [{id: n, type: u1}, {id: x, type: p}, {id: y, type: u1}]
instances: {w: {pos: _io.pos, type: u1}}
types: {p: {seq: [{id: a, size: '_root.n == 1 ? _parent.w : 2'}]}}",
            "t/x",
            before,
        ),
        // An element that is read again, whose bytes would ask for it.
        (
            "seq: [{id: n, type: u1}, {id: b, type: q, size: 'n == 3 ? w : _index + 1', repeat: expr, repeat-expr: 2}, {id: c, type: u1, if: 'b[1].v == 2'}]
instances: {w: {pos: _io.pos, type: u1}}
types: {q: {seq: [{id: v, type: u1}]}}",
            "t/c",
            before,
        ),
        // Read in a stream whose place is looked for each time.
        (
            "seq: [{id: l, type: b, size: 3, repeat: expr, repeat-expr: 2}, {id: n, type: u1}, {id: z, type: u1, if: n == 0 or w == 3}, {id: y, type: u1, if: n == 1 or w == 2}]
instances: {w: {io: 'l[1]._io', pos: _io.pos - 7, type: u1}}
types: {b: {}}",
            "t/w",
            before,
        ),
        // Not the same bytes at last, for another reason than its place.
        (
            "seq: [{id: n, type: u1}, {id: p, type: q}, {id: y, type: u1}]
types: {q: {seq: [{id: a, type: u1}, {id: z, size: 1, if: a == 1 and w == 2}], instances: {k: {value: _io.pos}, w: {pos: 1, type: u1, if: k == 2}}}}",
            "t::q/w",
            before,
        ),
    ] {
        let all = refused(&described(rest));
        assert!(all.contains(&format!("{at}: {construct}")), "{rest}: {all:?}");
    }
}

#[test]
fn nor_is_what_asks_for_it_once_all_is_read_and_it_is_elsewhere() {
    // By then the stream is where that is read: in its place alone it is not.
    unreads(
        &described(
            "seq: [{id: x, type: p}, {id: c, type: u1, if: x.w == 3}]
types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 0 or w == 3}], instances: {u: {$}, w: {pos: _io.pos, type: u1}}}}",
        ),
        "
        pos: 1, size: w => t::p/u <- t::p/u: instance/that depends on where the stream is, asked for before by a field that may not ask
        pos: 1, type: u1, valid: {expr: n == 5 or w == 1} => t::p/u <- t::p/u: instance/that depends on where the stream is, asked for before by a field that may not ask
        pos: w, type: u1, if: n == 5 or w == 1 => all read
        ",
    );
}

#[test]
fn nor_is_one_that_names_where_a_stream_above_stands() {
    // What reads it is the same wherever it is asked for: at last that stream
    // is further on.
    let construct = "instance/that depends on where the stream is, asked for before by a field that may not ask";
    for instances in [
        "w: {pos: 2, type: u1, if: _root._io.pos == 7}",
        "w: {pos: 2, type: u1, valid: {expr: _root._io.pos == 7}}",
        "w: {pos: 2, type: u1, if: _root._io.pos == 6 and v > 0}, v: {pos: _io.pos, type: u1}",
        "w: {pos: 2, type: u1, if: v > 0}, v: {pos: _root._io.pos % 5, type: u1}",
        "w: {pos: k % 6, type: u1}, k: {value: _root._io.pos}",
    ] {
        let all = refused(&described(&format!(
            "seq: [{{id: g, type: p, size: 6}}, {{id: b, type: u1}}]
types: {{p: {{seq: [{{id: n, type: u1}}, {{id: z, type: u1, if: n > 2 and w > 1}}], instances: {{{instances}}}}}}}"
        )));
        assert_eq!(all, [format!("t::p/w: {construct}")], "{instances}");
    }
    // So is one that says so from its bytes, in what is read in those of another.
    let instances = "w: {pos: 2, type: u1, valid: {expr: _root._io.pos == 7}}";
    let inside = |size: &str| {
        refused(&described(&format!(
            "seq: [{{id: g, type: q{size}}}, {{id: b, type: u1}}]
types: {{q: {{seq: [{{id: a, type: p}}]}}, p: {{seq: [{{id: n, type: u1}}, {{id: z, type: u1, if: n > 2 and w > 1}}], instances: {{{instances}}}}}}}"
        )))
    };
    assert_eq!(inside(", size: 6"), [format!("t::p/w: {construct}")]);
    // In the same stream, that is where the plan is: it is written once.
    assert_eq!(inside(""), ["lowered"]);
    let seq = "{id: n, type: u1}, {type: u1, if: n == 0 or w == 1}";
    let keys = "pos: 2, type: u1, valid: {expr: _root._io.pos == 3}";
    assert_eq!(times_of(keys, seq), 1);
}

#[test]
fn nor_is_one_whose_bytes_ask_for_what_a_field_outside_did() {
    // `w` asks for `k` from its own bytes, once everything is read, unless
    // something asked for `k` by then: it is where the stream stood for that.
    let of = |after: &str, seq: &str, w: &str| {
        refused(&described(&format!(
            "seq: [{{id: g, type: p, size: 6}}, {{id: b, type: u1{after}}}]
types: {{p: {{seq: [{{id: n, type: u1}}, {seq}], instances: {{w: {{pos: 0, type: u1, {w}}}, k: {{pos: _io.pos, type: u1}}, c: {{value: _io.pos}}}}}}}}"
        )))
    };
    let (z, bytes) = (
        "{id: z, type: u1, if: n > 2 and w > 0}",
        "valid: {expr: k < 9}",
    );
    let construct = "instance/that depends on where the stream is, asked for from another structure once it moved";
    let lowered = vec![String::from("lowered")];
    for (after, seq, w, wanted) in [
        // Nothing outside does.
        ("", z, bytes, &lowered),
        (", if: g.n > 0", z, bytes, &lowered),
        (
            ", if: g.k > 0",
            z,
            bytes,
            &vec![format!("t::p/w: {construct}")],
        ),
        // It may, or not.
        (
            ", if: g.n == 3 and g.k > 0",
            z,
            bytes,
            &vec![format!("t::p/w: {construct}")],
        ),
        (
            ", if: g.k > 0",
            z,
            "valid: {expr: n > 4 or k < 9}",
            &vec![format!("t::p/w: {construct}")],
        ),
        // What the sequence asks for in any case is known by then, and so is
        // what the place of `w` asks for.
        (
            ", if: g.k > 0",
            "{id: z, type: u1, if: k > 0 and w > 0}",
            bytes,
            &lowered,
        ),
        (
            ", if: g.k > 0",
            "{id: z, type: u1, if: n > 2 and w > 0}, {id: y, type: u1, if: k > 0}",
            bytes,
            &lowered,
        ),
        (", if: g.k > 0", z, "if: k < 9", &lowered),
        // A computed one is worked out in its turn.
        (", if: g.c > 0", z, "valid: {expr: c < 9}", &lowered),
    ] {
        assert_eq!(&of(after, seq, w), wanted, "{after} {seq} {w}");
    }
}

#[tag(slow)]
#[test]
fn what_each_of_two_ways_asks_for_is_bounded() {
    // Each is asked for by two ways of the next, and written for both.
    let last = 40;
    let mut chain = String::from("i0: {pos: _io.pos, type: u1}");
    for at in 1..=last {
        let of = at - 1;
        chain += &format!(", i{at}: {{pos: 'n == 1 ? i{of} : i{of} + 1', type: u1}}");
    }
    let source = format!(
        "seq: [{{id: n, type: u1}}, {{id: z, type: u1, if: n == 0 or i{last} == 3}}]\ninstances: {{{chain}}}"
    );
    let refused = in_time(move || refused(&described(&source)).join(", "));
    assert!(refused.contains("steps in one try"), "{refused}");
}
