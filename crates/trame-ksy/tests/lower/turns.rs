//! What is refused of instances with no position that nothing asks for where
//! the sequence is read, and of those that say where the stream stands beside
//! them. What is read rightly is held against Kaitai in the tests of the
//! engines.

use trame_testing::lowering::{lowered, spans, unreads};

const SEVERAL: &str = "instance/with no position, one of several and asked for by an expression";

const MOVED: &str = "expr/where a stream stands after an instance with no position";

#[test]
fn what_the_file_says_is_read_first_is_not_known() {
    let several = |names: &[&str]| {
        let one = |name: &&str| format!("t/{name} <- t/{name}: {SEVERAL}");
        names.iter().map(one).collect::<Vec<_>>().join(", ")
    };
    let (both, three) = (several(&["u", "w"]), several(&["u", "w", "x"]));
    let moved = |ty: &str| format!("{ty}/y <- {ty}/y: {MOVED}");
    let (here, there) = (moved("t"), moved("t::p"));
    let two = "u: {type: u1}, w: {type: u1}";
    let y = "y: {pos: _io.pos, type: u1}";
    let q = "types: {q: {instances: {v: {value: _parent.w}}}}";
    let p = "p: {seq: [{id: q, type: u1}], instances: {i: {pos: _io.pos, type: u1}}}";
    let far = "types: {s: {seq: [{id: q, type: u1}]}}";
    unreads(
        "{meta: {id: t}, seq: [{id: z, type: u1}$}",
        &format!(
            "
        ], instances: {{v: {{value: w}}, {two}}} => all read
        ], instances: {{v: {{value: 'z == 3 ? w : 0'}}, {two}}} => {both}
        ], instances: {{v: {{value: 'z == 3 or w == 0'}}, {two}}} => {both}
        ], instances: {{v: {{value: _root.w}}, {two}}} => {both}
        ], instances: {{b: {{pos: 0, type: u1, repeat: eos, valid: w}}, {two}}} => t/b <- t/w: {SEVERAL}, {both}
        ], instances: {{w: {{type: u1, if: u == 2}}, u: {{type: u1}}}} => {both}
        ], instances: {{a: {{pos: 0, type: u1, if: z == 3 and w == 2}}, {y}, w: {{type: u1}}}} => {here}
        ], instances: {{a: {{pos: 0, type: u1, if: z == 3 and w == 2}}, w: {{type: u1}}, {y}}} => all read
        ], instances: {{v: {{value: w, if: z == 3}}, {two}}} => {both}
        ], instances: {{b: {{pos: w % 2, type: u1, if: z == 3}}, {two}}} => t/b <- t/w: {SEVERAL}, {both}
        ], instances: {{a: {{pos: 0, type: u1, if: z == 3 and y == 2}}, w: {{type: u1}}, {y}}} => t/a <- t/y: {MOVED}, {here}
        , {{id: s, type: s, size: 3}}], instances: {{b: {{io: s._io, pos: 0, size: w, repeat: expr, repeat-expr: z}}, {two}}}, {far} => t/b <- t/w: {SEVERAL}, {both}
        , {{id: s, type: s, size: 3}}], instances: {{b: {{io: s._io, pos: 0, type: u1, valid: w}}, {two}}}, {far} => t/b <- t/w: {SEVERAL}, {both}
        # So is where it stands for what is read in one that may ask.
        ], instances: {{k: {{pos: 0, type: p, if: _io.pos == 1 and w == 2}}, w: {{type: u1}}}}, types: {{{p}}} => t::p/i <- t/k: {MOVED}
        # What the stream is put back from may have been read before.
        ], instances: {{a: {{pos: 'z == 3 ? w : 0', type: u1}}, {two}}} => t/a <- t/w: {SEVERAL}, {both}
        ], instances: {{a: {{pos: 'z == 3 ? w : 0', type: u1}}, w: {{type: u1}}, {y}}} => {here}
        # `u` is to start where `w` ended, and `x` was read since.
        ], instances: {{v: {{value: w}}, a: {{pos: x, type: u1}}, {two}, x: {{type: u1}}}} => t/a <- t/x: {SEVERAL}, {three}
        ], instances: {{a: {{pos: _io.pos * w, type: u1}}, w: {{type: u1}}}} => all read
        ], instances: {{x: {{type: u1}}, y: {{pos: _io.pos * w, type: u1}}, w: {{type: u1}}}} => {here}
        # What is read in it computes one before its own instances are.
        , {{id: q, type: q}}], instances: {{{two}}}, {q} => {both}
        ], instances: {{q: {{pos: 0, type: q}}, {two}}}, {q} => {both}
        ], instances: {{{two}, q: {{pos: 0, type: q}}}}, {q} => all read
        # So may it ask for what says where the stream stands.
        , {{id: q, type: q}}], instances: {{{y}, w: {{type: u1}}}}, types: {{q: {{instances: {{v: {{value: _parent.y}}}}}}}} => all read
        , {{id: q, type: q}}], instances: {{w: {{type: u1}}, {y}}}, types: {{q: {{instances: {{v: {{value: _parent.y}}}}}}}} => {here}
        ], instances: {{w: {{type: u1}}, q: {{pos: 0, type: q}}, {y}}}, types: {{q: {{instances: {{v: {{value: _parent.y}}}}}}}} => {here}
        # Each of those inside it is read in bytes of its own.
        , {{id: k, type: t, size: 4, if: z == 9}}], instances: {{w: {{type: u1}}, a: {{pos: w % 2, type: u1}}}} => all read
        # `v` was kept from before the last one was read.
        ], instances: {{w: {{type: u1}}, v: {{value: _io.pos}}, u: {{size: v}}, y: {{pos: v, type: u1}}}} => {here}
        ], instances: {{w: {{type: u1}}, v: {{value: _io.pos}}, x: {{type: u1}}, u: {{size: v}}}} => t/u <- t/u: {MOVED}
        # A field after it asks first.
        , {{id: x, type: p, size: 4}}, {{id: b, type: u1, if: x.w == 2}}], types: {{p: {{seq: [{{id: z, type: u1}}], instances: {{{y}, w: {{type: u1}}}}}}}} => {there}
        , {{id: x, type: p, size: 4}}, {{id: b, type: u1, if: x.z == 2}}], types: {{p: {{seq: [{{id: z, type: u1}}], instances: {{{y}, w: {{type: u1}}}}}}}} => all read
        "
        ),
    );
}

#[test]
fn what_nothing_goes_on_from_is_read_as_it_was() {
    let of = |instances: &str| {
        let source = format!("{{meta: {{id: t}}, seq: [{{id: z, type: u1}}], {instances}}}");
        lowered(&source)
    };
    let kept = |instances: &str| {
        let rules = &of(&format!("instances: {{{instances}}}")).plan.rules;
        rules
            .iter()
            .map(|rule| rule.slots - rule.params)
            .sum::<usize>()
    };
    assert_eq!(kept("w: {type: u1}, a: {pos: 0, type: u1}"), 0);
    assert_eq!(kept("w: {type: u1}, a: {pos: 1, size: 1}"), 0);
    assert_eq!(kept("w: {type: u1}, a: {pos: 1, size: _io.pos}"), 0);
    // `v`, and that it is known.
    let far = "w: {type: u1}, a: {pos: 1, size: v}, v: {value: _io.pos}";
    assert_eq!(kept(far), 2);
    assert_eq!(kept("w: {type: u1}, a: {pos: _io.pos, size: 1}"), 1);
    // One that is computed asks for `w` first, which nothing after it tells.
    let read = of("instances: {v: {value: w}, a: {pos: 0, type: u1}, w: {type: u1}}");
    assert_eq!(
        spans(&read.plan, &[1, 2, 3]),
        "1: t/z 0..1, t/a 0..1, t/w 1..2"
    );
}

#[test]
fn what_goes_on_from_one_that_no_plan_reads_is_not_read_either() {
    let of = "{meta: {id: t}, seq: [{id: z, type: u1}], instances: {w: {type: s}, y: {pos: _io.pos, type: u1}}, types: {s: {seq: [{id: a, type: u1, if: b == 1}, {id: b, type: u1}]}}}$";
    let refused = "expr/field that is not read yet";
    unreads(
        of,
        &format!("=> t/w <- t::s/a: {refused}, t/y <- t::s/a: {refused}"),
    );
}

/// Computed instances that each name the next, as `named` writes it, the
/// last of which names one with no position, and another of these.
fn chain(length: usize, named: impl Fn(String) -> String) -> String {
    let one = |at: usize| match at + 1 == length {
        true => format!("v{at}: {{value: w}}"),
        false => format!("v{at}: {{value: '{}'}}", named(format!("v{}", at + 1))),
    };
    let all: Vec<String> = (0..length).map(one).collect();
    format!(
        "], instances: {{{}, u: {{type: u1}}, w: {{type: u1}}}}",
        all.join(", ")
    )
}

#[test]
fn who_asks_first_is_looked_for_through_so_many() {
    let refused = format!("t/u <- t/u: {SEVERAL}, t/w <- t/w: {SEVERAL}");
    let (near, far) = (chain(30, |next| next), chain(65, |next| next));
    let twice = chain(30, |next| format!("z == 1 ? {next} : {next} + 1"));
    unreads(
        "{meta: {id: t}, seq: [{id: z, type: u1}$}",
        &format!(
            "
        {near} => all read
        {far} => {refused}
        # Each may be asked for twice by the one before, and is before `u`.
        {twice} => all read
        "
        ),
    );
    // Neither is where the stream stands for the others, whatever was known
    // of them before.
    let y = "y: {pos: _io.pos, type: u1}";
    let first = "{a: {pos: 0, type: u1, if: z == 3 and y == 2}, v0:";
    let far = far
        .replace("{v0:", first)
        .replace("}}", &format!("}}, {y}}}"));
    unreads(
        "{meta: {id: t}, seq: [{id: z, type: u1}$}",
        &format!("{far} => t/a <- t/y: {MOVED}, {refused}, t/y <- t/y: {MOVED}"),
    );
}

#[test]
fn bits_that_are_left_go_to_what_is_read_next() {
    const BITS: &str = "instance/with no position, before or after part of a byte";
    let left = |names: &[&str]| {
        let one = |name: &&str| format!("t/{name} <- t/{name}: {BITS}");
        names.iter().map(one).collect::<Vec<_>>().join(", ")
    };
    unreads(
        "{meta: {id: t, bit-endian: be}, seq: [{id: z, type: u1}, {id: c, type: b$, u: {type: u1}, x: {type: b5}}}",
        &format!(
            "
        3}}], instances: {{v: {{value: x}} => {ux}
        3}}], instances: {{v: {{value: u}} => all read
        3}}], instances: {{w: {{type: u1}} => all read
        8}}], instances: {{v: {{value: x}} => all read
        8}}], instances: {{v: {{value: x}}, y: {{type: u1}} => all read
        8}}], instances: {{v: {{value: x}}, y: {{type: b8}} => {uxy}
        ",
            ux = left(&["u", "x"]),
            uxy = left(&["u", "x", "y"]),
        ),
    );
}
