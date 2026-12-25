//! What is written for an instance that says where a stream stands, and that
//! nothing asks for where the sequences are read.

use trame_core::plan::Op;
use trame_testing::lowering::{described, lowered, read, refused, unreads};
use trame_testing::threads::in_time;

/// How many values the rule of `p` is handed, and whether a type reads itself
/// ahead.
fn handed(rest: &str) -> (usize, bool) {
    let plan = lowered(&described(rest)).plan;
    let named = |name: &str| plan.rules.iter().find(|rule| rule.name == name);
    let of_p = named("t::p").expect("a rule of `p`").params;
    let mut rules = plan.rules.iter().enumerate();
    let ahead = rules.any(|(at, rule)| {
        let itself = |op: &Op| matches!(op, Op::Call { rule, .. } if *rule == at);
        rule.body.holds(&itself)
    });
    (of_p, ahead)
}

/// A type with such an instance, and one that holds it where `seq` reads it.
fn types(seq: &str) -> String {
    let held = match seq.contains("type: r") {
        true => ", r: {seq: [{id: x, type: p}]}",
        false => "",
    };
    let p = "p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}";
    format!("\ntypes: {{{p}{held}}}\n")
}

#[test]
fn nothing_is_handed_where_the_plan_stands_there() {
    for seq in [
        // A stream of its own, one that ends with it, and one that ends with
        // what holds it.
        "{id: a, type: p, size: 3}, {id: b, type: u1}",
        "{id: b, type: u1}, {id: a, type: p}",
        "{id: b, type: u1}, {id: a, type: r}",
        // Asked for right after, whatever the file says.
        "{id: a, type: p}, {id: b, type: u1, if: a.i == 6}, {id: c, type: u1}",
        "{id: a, type: r}, {id: b, type: u1, if: a.x.i == 6}, {id: c, type: u1}",
    ] {
        let found = handed(&format!("seq: [{seq}]{}", types(seq)));
        assert_eq!(found, (1, false), "{seq}");
    }
    // Nor for the stream of the structure above, which goes no further than
    // the bytes of this one: where that stands past them is what it is handed
    // in any case, with where each of the two starts.
    let above = "seq: [{id: b, type: u1}, {id: a, type: p, size: 1}]
types: {p: {seq: [{id: q, type: u1}], instances: {i: {io: _root._io, pos: _root._io.pos - 2, type: u1}}}}";
    assert_eq!(handed(above), (3, false));
}

#[test]
fn the_first_type_reads_itself_ahead_for_what_it_does_not_know_yet() {
    for seq in [
        "{id: a, type: p}, {id: b, type: u1}",
        "{id: a, type: r}, {id: b, type: u1}",
        "{id: a, type: p, repeat: expr, repeat-expr: 2}",
    ] {
        let (params, ahead) = handed(&format!("seq: [{seq}]{}", types(seq)));
        assert!(params > 1 && ahead, "{seq}: {params}");
    }
    // It knows it once its sequence is read.
    let instance = "seq: [{id: b, type: u1}]\ninstances: {a: {pos: 1, type: p}}";
    let (params, ahead) = handed(&format!("{instance}{}", types(instance)));
    assert!(params > 1 && !ahead, "{params}");
}

#[test]
fn what_no_plan_says_is_left_unread() {
    let p = "p: {seq: [{id: q, type: u1}], instances: {i: {pos: PLACE, type: u1}}}";
    let here = p.replace("PLACE", "_io.pos");
    let handed = "expr/place in a stream that is still read, asked from another structure";
    let moved = "expr/where a stream stands after an instance with no position";
    unreads(
        "{meta: {id: t}, $}",
        &format!(
            "
        seq: [{{id: a, type: n, size: 9}}, {{id: b, type: u1}}], types: {{n: {{seq: [{{id: m, type: n, size-eos: true, if: _io.pos > 0}}, {{id: a, type: p}}, {{id: z, type: u1}}]}}, {here}}} => all read
        seq: [{{id: a, type: 'p(_io)'}}, {{id: b, type: u1}}], types: {{p: {{params: [{{id: s, type: io}}], seq: [{{id: q, type: u1}}], instances: {{i: {{pos: s.pos, type: u1}}}}}}}} => all read
        seq: [{{id: a, type: 'p(_io)'}}, {{id: c, type: 'p(_io)', size: 1}}], types: {{p: {{params: [{{id: s, type: io}}], seq: [{{id: q, type: u1}}], instances: {{i: {{pos: s.pos, type: u1}}}}}}}} => t::p/i <- t::p/i: {handed}
        # Read before it: an instance that leaves the stream where it ends.
        seq: [{{id: b, type: u1}}], instances: {{w: {{type: u1}}, k: {{pos: 0, type: p}}}}, types: {{{here}}} => t::p/i <- t/k: {moved}
        seq: [{{id: b, type: u1}}], instances: {{k: {{pos: 0, type: p}}, w: {{type: u1}}}}, types: {{{here}}} => all read
        # The same of the stream that an instance names.
        seq: [{{id: x, type: far, size: 3}}, {{id: b, type: u1}}], instances: {{k: {{io: x._io, pos: 1, type: p}}}}, types: {{far: {{seq: [{{id: q, type: u1}}], instances: {{w: {{type: u1}}}}}}, {here}}} => t::p/i <- t/k: {moved}
        seq: [{{id: x, type: far, size: 3}}, {{id: b, type: u1}}], instances: {{k: {{io: x._io, pos: 1, type: p}}}}, types: {{far: {{seq: [{{id: q, type: u1}}]}}, {here}}} => all read
        "
        ),
    );
}

#[test]
fn where_a_stream_above_stands_is_not_known_where_a_field_may_not_ask() {
    unreads(
        &described(
            "seq: [{id: g, type: p, size: 6}, {id: b, type: u1}]
types: {p: {seq: [{id: n, type: u1}, {id: z, type: u1, if: n > 2 and i > 2}], instances: {$}}}",
        ),
        "
        i: {value: _parent._io.pos}, l: {pos: i % 6, type: u1} => t::p/l <- t::p/l: instance/that depends on where the stream is, asked for before by a field that may not ask
        i: {value: j + 1}, j: {value: _parent._io.pos}, l: {pos: j % 6, type: u1} => t::p/l <- t::p/l: instance/that depends on where the stream is, asked for before by a field that may not ask
        i: {value: n}, l: {pos: _parent._io.pos % 6, type: u1} => all read
        i: {value: n}, l: {io: _root._io, pos: 1, size: _parent._io.pos} => t::p/l <- t::p/l: instance/that depends on where the stream is, asked for from another structure once it moved
        ",
    );
}

#[test]
fn the_place_of_another_stream_that_an_instance_moves_by_then_is_refused() {
    // `far` has an instance with no position, which nothing asks for while
    // its sequence is read: it moves the stream before those written after
    // it ask where that stands.
    let far = "far: {seq: [{id: q, type: u1}], instances: {w: {type: u1}}}";
    let (moved, beside) = (
        "expr/where a stream stands after an instance with no position",
        "t::far/w <- t::far/w: instance/with no position, beside an expression that asks where a stream is",
    );
    let r = |place: &str| {
        format!(
            "r: {{params: [{{id: s, type: io}}], instances: {{i: {{pos: {place}, type: u1}}}}}}"
        )
    };
    let x = "{id: x, type: far, size: 3}";
    let (param, above) = (r("s.pos"), r("_root.x._io.pos"));
    unreads(
        "{meta: {id: t}, $}",
        &format!(
            "
        seq: [{x}, {{id: b, type: u1}}], types: {{{far}}}, instances: {{i: {{pos: x._io.pos, type: u1}}}} => t/i <- t/i: {moved}, {beside}
        seq: [{x}, {{id: b, type: u1}}], types: {{{far}}}, instances: {{i: {{pos: 0, type: u1, if: x._io.eof}}}} => t/i <- t/i: {moved}, {beside}
        seq: [{x}, {{id: a, type: r(x._io)}}, {{id: b, type: u1}}], types: {{{far}, {param}}} => {beside}, t::r/i <- t::r/i: {moved}
        seq: [{x}, {{id: a, type: r(_io)}}, {{id: b, type: u1}}], types: {{{far}, {above}}} => {beside}, t::r/i <- t::r/i: {moved}
        # In what is read of the stream too.
        seq: [{{id: x, type: g, size: 3}}, {{id: b, type: u1}}], types: {{g: {{seq: [{{id: h, type: far}}]}}, {far}}}, instances: {{i: {{pos: x._io.pos, type: u1}}}} => t/i <- t/i: {moved}, {beside}
        # Where the sequences are read it has not moved it yet; nor does it
        # move the stream of a structure above.
        seq: [{x}, {{id: b, type: u1, if: x._io.pos == 1}}], types: {{{far}}} => {beside}
        seq: [{x}, {{id: c, type: k}}], types: {{{far}, k: {{instances: {{i: {{pos: _root._io.pos - 3, type: u1}}}}}}}} => {beside}
        # One that the sequence asks for has moved it by then, whoever asks.
        seq: [{x}, {{id: b, type: u1}}], types: {{far: {{seq: [{{id: q, type: u1, if: w == 5}}], instances: {{w: {{type: u1}}}}}}}}, instances: {{i: {{pos: x._io.pos, type: u1}}}} => all read
        "
        ),
    );
}

/// A structure with an instance that is where its stream stands, which `w`
/// gives, inside `deep` others that give the same.
fn inside(deep: usize) -> String {
    let p =
        "p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, w: {value: i}}}";
    let around = |at: usize| {
        let held = match at + 1 < deep {
            true => format!("r{}", at + 1),
            false => "p".into(),
        };
        format!("r{at}: {{seq: [{{id: c, type: {held}}}], instances: {{w: {{value: c.w}}}}}}")
    };
    let types: Vec<String> = (0..deep).map(around).collect();
    let seq = "{id: a, type: r0}, {id: b, type: u1, if: a.w == 6}, {id: c, type: u1}";
    let types = types.join(", ");
    described(&format!("seq: [{seq}]\ntypes: {{{p}, {types}}}\n"))
}

#[test]
fn who_asks_is_looked_for_through_so_many_structures() {
    let read = read(&inside(32), b"\x05\x06\x07\x08");
    assert!(read.ends_with(r#""b":6,"c":7}"#), "{read}");
    let elsewhere = "instance/that depends on where the stream is, asked for from another structure once it moved";
    assert_eq!(refused(&inside(33)), [format!("t::p/i: {elsewhere}")]);
}

#[test]
fn what_so_many_ways_lead_to_is_stopped_by_the_bound_on_the_work() {
    // Each type ends with one of eight that do the same, and asks for all
    // of them: there are eight times as many ways at each level.
    const WIDE: usize = 8;
    let level = |at: usize| {
        let next: Vec<String> = (0..WIDE).map(|one| format!("t{}_{one}", at + 1)).collect();
        let cases = next.iter().enumerate();
        let cases: Vec<String> = cases.map(|(key, ty)| format!("{key}: {ty}")).collect();
        let asked: Vec<String> = next.iter().map(|ty| format!("c.as<{ty}>.w")).collect();
        let choice = format!("{{switch-on: k, cases: {{{}}}}}", cases.join(", "));
        let seq = format!("[{{id: k, type: u1}}, {{id: c, type: {choice}}}]");
        let asks = format!("{{w: {{value: '{}'}}}}", asked.join(" + "));
        let of = |one| format!("t{at}_{one}: {{seq: {seq}, instances: {asks}}}, ");
        (0..WIDE).map(of).collect::<String>()
    };
    let ways = |levels: usize| {
        let ends =
            "{seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}, w: {value: i}}}";
        let read = |one| {
            format!("{{id: a{one}, type: t0_{one}}}, {{id: b{one}, type: u1, if: a{one}.w == 6}}")
        };
        let seq: Vec<String> = (0..WIDE).map(read).collect();
        let types: String = (0..levels).map(level).collect();
        let last = (0..WIDE).map(|one| format!("t{levels}_{one}: {ends}"));
        let last: Vec<String> = last.collect();
        described(&format!(
            "seq: [{}]\ntypes: {{{types}{}}}\n",
            seq.join(", "),
            last.join(", ")
        ))
    };
    assert_eq!(refused(&ways(1)), ["lowered"]);
    let deep = ways(15);
    let refused = in_time(move || refused(&deep).join(", "));
    assert!(refused.contains("steps in one try"), "{refused}");
}

#[test]
fn where_a_stream_above_stood_is_not_where_it_does_once_all_is_read() {
    // A structure gives back where a stream above stands, and what asks for
    // it does so once everything is read.
    unreads(
        "{meta: {id: t}, $}",
        "
        # The stream of `t` goes on once `f1` or `m` is read.
        seq: [{id: f0, type: p0}, {id: f1, type: p1, size: 4}, {id: f2, type: u1}], types: {p0: {seq: [{id: z, type: u1}], instances: {x: {pos: _parent.f1.h, type: u1}}}, p1: {instances: {h: {value: _parent.q}}}}, instances: {s: {value: _io.pos}, q: {value: s}} => t::p0/x <- t: instance/that depends on where the stream is, asked for from another structure once it moved
        seq: [{id: f1, type: p1, size: 4}, {id: f0, type: u1}, {id: f2, type: u1}], types: {p1: {instances: {h: {value: _parent.q}}}}, instances: {s: {value: _io.pos}, q: {value: s}, k: {pos: f1.h, type: u1}} => t/k <- t/k: instance/that depends on where the stream is, asked for from another structure once it moved
        seq: [{id: m, type: m, size: 6}, {id: b, type: u1}], types: {m: {seq: [{id: g, type: p, size: 4}], instances: {x: {pos: g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => t::m/x <- t::m/x: instance/that depends on where the stream is, asked for from another structure once it moved
        seq: [{id: m, type: m, size: 6}, {id: b, type: u1}], types: {m: {seq: [{id: g, type: p, size: 2, repeat: eos}], instances: {x: {pos: 'g[0].h', type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => t::m/x <- t::m/x: instance/that depends on where the stream is, asked for from another structure once it moved
        seq: [{id: m, type: m, size: 6}, {id: b, type: u1}], types: {m: {seq: [{id: g, type: p, size: 4}], instances: {q: {value: _parent._io.pos}, x: {pos: g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _parent.q}}}} => t::m/x <- t::m/x: instance/that depends on where the stream is, asked for from another structure once it moved
        seq: [{id: m, type: m, size: 6}, {id: f2, type: u1}], instances: {s: {value: _io.pos}}, types: {m: {seq: [{id: f0, type: p0}, {id: f1, type: p1, size: 4}], instances: {q: {value: _parent.s}}}, p0: {seq: [{id: z, type: u1}], instances: {x: {pos: _parent.f1.h % 9, type: u1, io: _root._io}}}, p1: {seq: [{id: z, type: u1}], instances: {h: {value: _parent.q}}}} => t::p0/x <- t::m/f0: instance/that depends on where the stream is, asked for from another structure once it moved
        # It does not where these are the last of it.
        seq: [{id: f0, type: p0}, {id: f1, type: p1, size: 4}], types: {p0: {seq: [{id: z, type: u1}], instances: {x: {pos: _parent.f1.h, type: u1}}}, p1: {instances: {h: {value: _parent.q}}}}, instances: {s: {value: _io.pos}, q: {value: s}} => all read
        seq: [{id: m, type: m, size: 6}], types: {m: {seq: [{id: g, type: p, size: 4}], instances: {x: {pos: g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => all read
        seq: [{id: m, type: m, size: 6}], types: {m: {seq: [{id: n, type: n}, {id: g, type: p, size: 2}]}, n: {seq: [{id: k, type: k}]}, k: {seq: [{id: z, type: u1}], instances: {x: {pos: _parent._parent.g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => all read
        # What the sequence asks for in any case was asked for by then: not
        # what a field may ask for.
        seq: [{id: m, type: m, size: 6}, {id: b, type: u1}], types: {m: {seq: [{id: g, type: p, size: 4}, {id: k, type: u1, if: g.h == 6}], instances: {x: {pos: g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => all read
        seq: [{id: m, type: m, size: 6}, {id: b, type: u1}], types: {m: {seq: [{id: z, type: u1}, {id: g, type: p, size: 4}, {id: k, type: u1, if: z == 4 and g.h == 6}], instances: {x: {pos: g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => t::m/x <- t::m/x: instance/that depends on where the stream is, asked for from another structure once it moved
        seq: [{id: m, type: m, size: 6}, {id: b, type: u1, if: m.x == 0}], types: {m: {seq: [{id: g, type: p, size: 4}], instances: {x: {pos: g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => all read
        seq: [{id: m, type: m, size: 6}, {id: b, type: u1}], types: {m: {seq: [{id: z, type: u1}, {id: g, type: p, size: 4}, {id: k, type: u1, if: c == 6}], instances: {c: {value: g.h}, x: {pos: c, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => all read
        seq: [{id: m, type: m, size: 7}, {id: b, type: u1, if: m.k.x == 7}], types: {m: {seq: [{id: g, type: p, size: 2}, {id: k, type: k}]}, k: {seq: [{id: z, type: u1}], instances: {x: {pos: _parent.g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => all read
        seq: [{id: m, type: m, size: 7}, {id: b, type: u1, if: m.n.k.x == 7}], types: {m: {seq: [{id: g, type: p, size: 2}, {id: n, type: n}]}, n: {seq: [{id: k, type: k}]}, k: {seq: [{id: z, type: u1}], instances: {x: {pos: _parent._parent.g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => all read
        # Asked by what is read beside it, by the time it is.
        seq: [{id: m, type: m, size: 6}, {id: b, type: u1}], types: {m: {seq: [{id: g, type: p, size: 2}, {id: k, type: k}]}, k: {seq: [{id: z, type: u1}, {id: a, type: u1, if: _parent.g.h == 6}]}, p: {instances: {h: {value: _root._io.pos}}}} => all read
        seq: [{id: m, type: m, size: 6}, {id: b, type: u1}], types: {m: {seq: [{id: g, type: p, size: 2}, {id: k, type: k}]}, k: {seq: [{id: z, type: u1}], instances: {x: {pos: _parent.g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => t::k/x <- t::m/k: instance/that depends on where the stream is, asked for from another structure once it moved
        seq: [{id: m, type: m, size: 6}, {id: b, type: u1}], types: {m: {seq: [{id: k, type: k}], instances: {q: {value: _parent._io.pos}}}, k: {seq: [{id: z, type: u1}], instances: {x: {pos: _parent.q, type: u1, io: _root._io}}}} => t::k/x <- t::m/k: instance/that depends on where the stream is, asked for from another structure once it moved
        seq: [{id: m, type: m, size: 6}, {id: b, type: u1}], types: {m: {seq: [{id: k, type: k}, {id: g, type: p, size: 2}]}, k: {seq: [{id: z, type: u1}], instances: {x: {pos: _parent.g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => t::k/x <- t::m/k: instance/that depends on where the stream is, asked for from another structure once it moved
        seq: [{id: m, type: m, size: 6}, {id: b, type: u1}], types: {m: {seq: [{id: n, type: n}, {id: g, type: p, size: 2}]}, n: {seq: [{id: k, type: k}]}, k: {seq: [{id: z, type: u1}], instances: {x: {pos: _parent._parent.g.h, type: u1, io: _root._io}}}, p: {instances: {h: {value: _root._io.pos}}}} => t::k/x <- t::m/n: instance/that depends on where the stream is, asked for from another structure once it moved
        ",
    );
}

#[test]
fn the_structures_above_that_say_it_are_gone_through_once() {
    // Each says so by two others of the one around it.
    let around = |at: usize| {
        let (inner, says) = (at + 1, "{value: _parent.a + _parent.b}");
        format!(
            "r{at}: {{seq: [{{id: x, type: r{inner}, size: 1}}], instances: {{a: {says}, b: {says}}}}}"
        )
    };
    let mut types: Vec<String> = (0..40).map(around).collect();
    types.push("r40: {seq: [{id: q, type: u1}], instances: {h: {value: _parent.a}}}".into());
    types.push("m: {seq: [{id: x, type: r0, size: 1}], instances: {a: {value: _parent._io.pos}, b: {value: a}}}".into());
    let source = format!(
        "seq: [{{id: m, type: m, size: 1}}, {{id: z, type: u1, if: m.x{}.h > 0}}]\ntypes: {{{}}}",
        ".x".repeat(40),
        types.join(", ")
    );
    let refused = in_time(move || refused(&described(&source)));
    assert_eq!(refused, ["lowered"]);
}

#[test]
fn nothing_is_handed_for_what_a_field_asks_for_wherever_the_instance_is() {
    let written = |field: &str, instance: &str| {
        let rest = format!(
            "seq: [{{id: a, type: p}}, {{id: b, type: u1}}]
types:
  p:
    seq: [{{id: n, type: u1}}, {{id: q, type: u1, if: {field}}}, {{id: m, type: u1}}]
    instances:
      v: {{value: _io.pos}}
      w: {{value: _io.pos}}
      k: {{{instance}}}
"
        );
        let fields = lowered(&described(&rest)).plan.fields;
        let ways = fields.iter().filter(|field| *field == "t::p/k").count();
        (handed(&rest), ways)
    };
    let at_v = |field: &str, instance: &str| {
        let (found, _) = written(field, &format!("pos: v, type: u1, if: {instance}"));
        found
    };
    for (field, instance) in [
        ("n == 1 and v > 0", "n == 1"),
        ("n == 1 and v > 0", "n == 1 and m == 2"),
        ("n == 1 and v > 0", "m == 2 and n == 1"),
        ("n == 1 and (v > 0 or n == 3)", "n == 1"),
        ("n > 0 and v > 0 and n == 1", "n > 0"),
    ] {
        assert_eq!(at_v(field, instance), (1, false), "{field}: {instance}");
    }
    // Nor is `v` worked out before the plan goes to the place of `k`: that
    // would be one more way for `k` to be left out.
    let sized = written("n == 1 and v > 0", "pos: 0, size: v, if: n == 1");
    assert_eq!(sized, ((1, false), 3));
    for (field, instance) in [
        ("n == 1 and v > 0", "n == 2"),
        ("n == 1 and n > 2 and v > 0", "n == 1"),
        ("n == 1 and (n > 2 or v > 0)", "n == 1"),
        ("n == 1 or v > 0", "n == 1"),
        // Not the same wherever it is asked.
        ("_io.pos < 9 and v > 0", "_io.pos < 9"),
        ("w < 9 and v > 0", "w < 9"),
    ] {
        let (params, ahead) = at_v(field, instance);
        assert!(params > 1 && ahead, "{field}: {instance}");
    }
    for instance in ["pos: v, type: u1", "pos: 0, size: v, if: n == 2"] {
        let ((params, ahead), _) = written("n == 1 and v > 0", instance);
        assert!(params > 1 && ahead, "{instance}");
    }
}
