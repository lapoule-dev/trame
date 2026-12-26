//! Structures that were not read: nothing can be asked of one, and there is no
//! match where a file has something be asked of it. The data is what Kaitai's
//! reader in Python gives, and no match is where it stops.

use trame_testing::engines::read;
use trame_testing::tables::{bytes, table};

/// The parts that the descriptions of the tables share. `f` is only there
/// where `a` is 9.
const PARTS: [(&str, &str); 4] = [
    ("$f", "$a, {id: f, type: s, if: a == 9}"),
    ("$a", "{id: a, type: u1}"),
    ("$e", "{id: e, type: u1}"),
    (
        "$s",
        "s: {seq: [{id: q, type: u1}, {id: h, type: h}, {id: l, type: u1, repeat: expr, repeat-expr: 1}],
             instances: {c: {value: q + 1}, v: {value: 3}}},
         h: {seq: [{id: r, type: u1}]}",
    ),
];

/// Holds what every engine reads: `description => a => data`, or no match.
#[track_caller]
fn held(lines: &str) {
    table(lines, |cells| {
        let [part, a] = cells else {
            panic!("a description and a byte: {cells:?}");
        };
        let mut source = format!("{{meta: {{id: t}}, {part}}}");
        for (name, part) in PARTS {
            source = source.replace(name, part);
        }
        read(&source, &bytes(&format!("{a} 03 02 05 04 06 07 08")))
    });
}

#[test]
fn nothing_is_asked_of_a_structure_that_was_not_read() {
    // Neither what it would be, nor its stream, nor what holds it.
    held(
        r#"
        seq: [$f, {id: b, type: u1, if: f.q == 0}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4}
        seq: [$f, {id: b, type: u1, if: f.h.r == 0}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4}
        seq: [$f, {id: b, type: u1, if: f.c == 1}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4}
        seq: [$f, {id: b, type: u1, if: f.v == 3}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6}
        seq: [$f, {id: b, type: u1, if: f._io.size == 8}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6}
        seq: [$f, {id: b, type: u1, if: f._io.eof}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4}
        seq: [$f, {id: b, type: u1, if: f._parent.a == 1}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4}
        "#,
    );
}

#[test]
fn what_is_not_reached_asks_nothing() {
    held(
        r#"
        seq: [$f, {id: b, type: u1, if: a == 9 and f.q == 3}, $e], types: {$s} => 01 => {"a":1,"e":3}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6}
        seq: [$f, {id: b, type: u1, if: a == 1 or f.q == 3}, $e], types: {$s} => 01 => {"a":1,"b":3,"e":2}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6}
        seq: [$f, {id: b, type: u1, if: a == 9 and f.h.r == 2}, $e], types: {$s} => 01 => {"a":1,"e":3}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6}
        seq: [$f, {id: b, size: "a == 9 ? f.q : 1"}, $e], types: {$s} => 01 => {"a":1,"b":"03","e":2}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":"040607","e":8}
        seq: [$f, {id: b, size: f.q, if: a == 9}, $e], types: {$s} => 01 => {"a":1,"e":3}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":"040607","e":8}
        "#,
    );
}

/// What a field is read under may ask it of itself, or of one that asks it
/// back: that is followed once.
#[test]
fn conditions_that_ask_one_another_in_a_circle_end() {
    held(
        r#"
        seq: [$a, {id: f, type: s, if: a == 9 or f.q == 1}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4}
        seq: [$a, {id: f, type: s, if: a == 9 or g.q == 1}, {id: g, type: s, if: a == 9 or f.q == 1}, {id: b, type: u1, if: g.q == 4 and f.q == 3}], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"g":{"q":4,"h":{"r":6},"l":[7],"c":5,"v":3},"b":8}
        seq: [$a, {id: f, type: s, if: k}, {id: b, type: u1, if: k and f.q == 3}, $e], instances: {k: {value: a == 9 or f.l.size == 1}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"k":true}
        "#,
    );
}

#[test]
fn each_part_of_a_field_asks() {
    held(
        r#"
        seq: [$f, {id: b, size: f.q}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":"040607","e":8}
        seq: [$f, {id: b, type: {switch-on: f.q, cases: {0: u1, 3: u2be}}}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":1030,"e":7}
        seq: [$f, {id: b, type: u1, repeat: expr, repeat-expr: f.q}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":[4,6,7],"e":8}
        seq: [$f, {id: b, type: u1, repeat: until, repeat-until: f.q != 9}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":[4],"e":6}
        seq: [$f, {id: b, type: u1, valid: {expr: _ > f.v - 9}}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6}
        seq: [$f, {id: b, size: 1, process: xor(f.q)}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":"07","e":6}
        "#,
    );
}

#[test]
fn an_instance_that_asks_one_is_left_out() {
    // What cannot be worked out is told, and not in the data.
    held(
        r#"
        seq: [$f, {id: b, type: u1}, $e], instances: {i: {pos: f.q, type: u1}}, types: {$s} => 01 => {"a":1,"b":3,"e":2}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"i":5}
        seq: [$f, {id: b, type: u1}, $e], instances: {i: {pos: 1, type: u1, if: f.q == 0}}, types: {$s} => 01 => {"a":1,"b":3,"e":2}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6}
        seq: [$f, {id: b, type: u1}, $e], instances: {i: {value: f.q}}, types: {$s} => 01 => {"a":1,"b":3,"e":2}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"i":3}
        seq: [$f, {id: b, type: u1}, $e], instances: {i: {io: f._io, pos: 1, size: 0}}, types: {$s} => 01 => {"a":1,"b":3,"e":2}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"i":""}
        seq: [$f, {id: b, type: u1}, $e], instances: {i: {io: f._io, size: 0}}, types: {$s} => 01 => {"a":1,"b":3,"e":2}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"i":""}
        seq: [$f, {id: b, type: u1}, $e], instances: {i: {io: f._io, size: 0, if: a == 9}}, types: {$s} => 01 => {"a":1,"b":3,"e":2}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"i":""}
        seq: [$f, {id: b, type: u1}, $e], instances: {i: {io: g, pos: 1, size: 0}, g: {value: f._io}}, types: {$s} => 01 => {"a":1,"b":3,"e":2}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"i":""}
        "#,
    );
}

#[test]
fn what_stands_for_it_is_not_there_either() {
    // Another name, a list, what a type is handed, and what holds that type.
    held(
        r#"
        seq: [$f, {id: b, type: u1, if: g.q == 0}, $e], instances: {g: {value: f}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4,"g":{"path":"f"}}
        seq: [$f, {id: b, type: u1, if: g.r == 0}, $e], instances: {g: {value: f.h}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4,"g":{"path":"f/h"}}
        seq: [$f, {id: b, type: u1, if: "l[1].q == 0"}, $e], instances: {l: {value: "[f, f]"}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4,"l":[{"path":"f"},{"path":"f"}]}
        seq: [$f, {id: b, type: u1, if: l.last.q == 0}, $e], instances: {l: {value: "[f, f]"}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4,"l":[{"path":"f"},{"path":"f"}]}
        seq: [$f, {id: b, type: u(f)}, $e], types: {$s, u: {params: [{id: y, type: s}], seq: [{id: n, type: u1, if: y.q == 0}]}} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{},"e":4}
        seq: [$f, {id: b, type: u(f.h)}, $e], types: {$s, u: {params: [{id: y, type: h}], seq: [{id: n, type: u1, if: y.r == 0}]}} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{},"e":4}
        seq: [$f, {id: b, type: o}, $e], types: {$s, o: {seq: [{id: n, type: u1, if: _parent.f.q == 0}]}} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{},"e":4}
        "#,
    );
}

#[test]
fn so_is_one_of_a_choice_an_instance_or_an_element() {
    held(
        r#"
        seq: [$a, {id: f, type: {switch-on: a, cases: {9: s}}}, {id: b, type: u1, if: f.q == 0}, $e], types: {$s, z: {seq: [{id: q, type: u1}]}} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4}
        seq: [$a, {id: f, type: {switch-on: a, cases: {9: s, 8: z}}}, {id: b, type: u1, if: f.as<s>.q == 0}, $e], types: {$s, z: {seq: [{id: q, type: u1}]}} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4}
        seq: [$a, {id: f, type: {switch-on: a, cases: {9: s, 8: z}}, if: a > 1}, {id: b, type: u1, if: f._io.size == 8}, $e], types: {$s, z: {seq: [{id: q, type: u1}]}} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6}
        seq: [$a, {id: f, type: {switch-on: a, cases: {9: s, 8: z}}}, {id: b, type: u1, if: f._io.pos == 4}, $e], types: {$s, z: {seq: [{id: q, type: u1}]}} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6}
        seq: [$a, {id: f, size: 3, type: {switch-on: a, cases: {9: s, _: z}}, if: a > 1}, {id: b, type: u1, if: f._io.size == 3}, $e], types: {$s, z: {seq: [{id: q, type: u1}]}} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6}
        seq: [$a, {id: f, type: {switch-on: a, cases: {9: s}}, if: a < 10}, {id: b, type: u1, if: g._parent.a > 1}, $e], instances: {g: {value: f, if: a < 10}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"g":{"path":"f"}}
        # The same condition says something else later.
        seq: [$a, {id: f, type: s, if: _io.pos == 2}, {id: b, type: u1}, {id: c, type: u1, if: _io.pos == 2 and (a == 9 or f.q != 3)}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"b":3,"c":2,"e":5}
        seq: [$a, {id: f, type: s, if: _io.pos == 2}, {id: b, type: u1}, {id: c, type: u1, if: a == 9 or g.q != 3}, $e], instances: {g: {value: f, if: _io.pos == 2}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"b":3,"c":2,"e":5}
        seq: [$f, {id: b, type: u1, if: j.q == 0}, $e], instances: {j: {pos: 3, type: s, if: a == 9}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4,"j":{"q":5,"h":{"r":4},"l":[6],"c":6,"v":3}}
        seq: [$f, {id: b, type: u1, if: j._io.size == 8}, $e], instances: {j: {pos: 3, type: s, if: a == 9}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"j":{"q":5,"h":{"r":4},"l":[6],"c":6,"v":3}}
        seq: [$f, {id: b, type: u1, if: a == 9 and j.h.r == 4}, $e], instances: {j: {pos: 3, type: s, if: a == 9}}, types: {$s} => 01 => {"a":1,"e":3}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"j":{"q":5,"h":{"r":4},"l":[6],"c":6,"v":3}}
        seq: [$a, {id: l, type: k, repeat: expr, repeat-expr: 2}, {id: b, type: u1, if: "l[0].f.r == 2"}], types: {k: {seq: [{id: q, type: u1}, {id: f, type: h, if: q == 3}]}, h: {seq: [{id: r, type: u1}]}} => 01 => {"a":1,"l":[{"q":3,"f":{"r":2}},{"q":5}],"b":4}
        => 09 => {"a":9,"l":[{"q":3,"f":{"r":2}},{"q":5}],"b":4}
        seq: [$a, {id: l, type: k, repeat: expr, repeat-expr: 2}, {id: b, type: u1, if: "l[1].f.r == 0"}], types: {k: {seq: [{id: q, type: u1}, {id: f, type: h, if: q == 3}]}, h: {seq: [{id: r, type: u1}]}} => 01 => no match
        => 09 => no match
        seq: [$a, {id: l, type: k, repeat: expr, repeat-expr: 2}, {id: b, type: u1, if: "l.last.f.r == 0"}], types: {k: {seq: [{id: q, type: u1}, {id: f, type: h, if: q == 3}]}, h: {seq: [{id: r, type: u1}]}} => 01 => no match
        => 09 => no match
        "#,
    );
}

#[test]
fn one_that_is_only_handed_is_no_fault() {
    // Kaitai's reader in Python stops at the name of `f`, and its others hand
    // nothing: only what is asked of it is a fault.
    held(
        r#"
        seq: [$f, {id: b, type: u(f)}, $e], types: {$s, u: {params: [{id: y, type: s}], seq: [{id: n, type: u1, if: _root.a == 9 and y.q == 3}]}} => 01 => {"a":1,"b":{},"e":3}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{"n":4},"e":6}
        seq: [$f, {id: b, type: u(f)}, $e], types: {$s, u: {params: [{id: y, type: s}], seq: [{id: n, type: u1}]}} => 01 => {"a":1,"b":{"n":3},"e":2}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{"n":4},"e":6}
        seq: [$f, {id: b, type: u(f._io)}, $e], types: {$s, u: {params: [{id: y, type: io}], seq: [{id: n, type: u1, if: _root.a == 9 and y.size == 8}]}} => 01 => {"a":1,"b":{},"e":3}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{"n":4},"e":6}
        seq: [$f, {id: b, type: u(f.l)}, $e], types: {$s, u: {params: [{id: y, type: "u1[]"}], seq: [{id: n, type: u1, if: _root.a == 9 and y.size == 1}]}} => 01 => {"a":1,"b":{},"e":3}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{"n":4},"e":6}
        "#,
    );
}

#[test]
fn so_is_its_stream_or_a_list_of_it() {
    held(
        r#"
        seq: [$f, {id: b, type: u1, if: f.l.size == 0}, $e], types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4}
        seq: [$f, {id: b, type: u1, if: "f.l[a % 2] == 0"}, $e], types: {$s} => 01 => no match
        => 09 => no match
        seq: [$f, {id: b, type: u1, if: g.size == 8}, $e], instances: {g: {value: f._io}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6}
        seq: [$f, {id: b, type: u1, if: g.size == 0}, $e], instances: {g: {value: f.l}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4,"g":[5]}
        seq: [$f, {id: b, type: u1, if: "g[0] == 0"}, $e], instances: {g: {value: f.l}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"e":4,"g":[5]}
        seq: [$f, {id: b, type: u1, if: g.size == 2}, $e], instances: {g: {value: "[f.q, 300]"}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"g":[3,300]}
        seq: [$f, {id: b, type: u1, if: "g[0].size == 1"}, $e], instances: {g: {value: "[f.l, f.l]"}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"g":[[5],[5]]}
        # Whichever element is asked for: there is no list.
        seq: [$f, {id: b, type: u1, if: "g[1].size == 2"}, $e], instances: {g: {value: "[f.l, k]"}, k: {pos: 1, type: u1, repeat: expr, repeat-expr: 2}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"g":[[5],[3,2]],"k":[3,2]}
        seq: [$f, {id: b, type: 'tl(a == 9 ? g[a - 9] : k)', if: a == 9}, $e], instances: {g: {value: '[f.l, h]'}, h: {value: f.l, if: a > 1}, k: {pos: 1, type: u1, repeat: expr, repeat-expr: 2}}, types: {$s, tl: {params: [{id: y, type: 'u1[]'}], seq: [{id: n, type: u1, if: 'y[0] == 5'}]}} => 01 => {"a":1,"e":3,"k":[3,2]}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{"n":4},"e":6,"g":[[5],[5]],"h":[5],"k":[3,2]}
        seq: [$f, {id: b, type: u1, if: h.size == 1}, $e], instances: {g: {value: f.l}, h: {value: g}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"g":[5],"h":[5]}
        seq: [$f, {id: b, type: u1, if: "h[1].size == 1"}, $e], instances: {g: {value: f.l}, h: {value: "[g, g]"}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"g":[5],"h":[[5],[5]]}
        seq: [$f, {id: b, type: u1, if: "h[1].size == 2"}, $e], instances: {g: {value: k, if: a == 9}, h: {value: "[g, k]"}, k: {pos: 1, type: u1, repeat: expr, repeat-expr: 2}}, types: {$s} => 01 => {"a":1,"b":3,"e":2,"h":[null,[3,2]],"k":[3,2]}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"g":[3,2],"h":[[3,2],[3,2]],"k":[3,2]}
        seq: [$f, {id: b, type: u1, if: "h[1].size == 1"}, $e], instances: {g: {value: f.l, if: a == 9}, h: {value: "[g, f.l]"}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":4,"e":6,"g":[5],"h":[[5],[5]]}
        seq: [$f, {id: b, type: u(f._io)}, $e], types: {$s, u: {params: [{id: y, type: io}], seq: [{id: n, type: u1, if: y.size == 8}]}} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{"n":4},"e":6}
        seq: [$f, {id: b, type: u(f.l)}, $e], types: {$s, u: {params: [{id: y, type: "u1[]"}], seq: [{id: n, type: u1, if: y.size == 1}]}} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{"n":4},"e":6}
        seq: [$f, {id: b, type: u1, repeat: expr, repeat-expr: 1}, {id: d, type: u1, if: g.size == 1}, $e], instances: {g: {value: "a == 1 ? f.l : b"}}, types: {$s} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":[4],"d":6,"e":7,"g":[4]}
        seq: [$f, {id: b, type: u1, repeat: expr, repeat-expr: 1}, {id: d, type: u1, if: g.size == 1}, $e], instances: {g: {value: "a == 9 ? f.l : b"}}, types: {$s} => 01 => {"a":1,"b":[3],"d":2,"e":5,"g":[3]}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":[4],"d":6,"e":7,"g":[5]}
        seq: [$f, {id: b, type: "u(g[a % 2 - 1])"}, $e], instances: {g: {value: "[f.l, f.l]"}}, types: {$s, u: {params: [{id: y, type: "u1[]"}], seq: [{id: n, type: u1, if: y.size == 1}]}} => 01 => no match
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{"n":4},"e":6,"g":[[5],[5]]}
        seq: [$f, {id: b, type: u(f.l), if: a == 9}, $e], types: {$s, u: {params: [{id: y, type: "u1[]"}], seq: [{id: n, type: u1, if: y.size == 1}]}} => 01 => {"a":1,"e":3}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{"n":4},"e":6}
        seq: [$f, {id: b, type: u(f._io)}, $e], types: {$s, u: {params: [{id: y, type: io}], instances: {i: {io: y, pos: 1, type: u1}}}} => 01 => {"a":1,"b":{},"e":3}
        => 09 => {"a":9,"f":{"q":3,"h":{"r":2},"l":[5],"c":4,"v":3},"b":{"i":3},"e":4}
        "#,
    );
}
