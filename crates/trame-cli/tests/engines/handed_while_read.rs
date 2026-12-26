//! What a function is handed of a structure that computes something from what
//! is still being read. The data in the tables is what the reader that
//! Kaitai's compiler writes gives. Where it is not, what it is without is
//! told, or what is not known yet.

use trame_cli::Parser;
use trame_testing::tables::{bytes, table};

use super::handed_trees::{functions, parsers};

/// `z` is read whole before `k`, and computes `x` from the rest: `now` hands
/// it while the sequences are read, and `later` once they are.
const HANDING: &str = "
meta: {id: t, encoding: ASCII}
seq: [{id: m, type: u1}, {id: z, type: c}, $K, {id: q, type: u1}]
instances: {i: {pos: 0, type: u1, if: m > 3}}
types:
  words: {seq: [{id: s, type: str, size-eos: true}]}
  c: {seq: [{id: c, type: u1}], instances: {x: {value: '$X'}}}
  in: {seq: [{id: g, type: u1}]}
  now: {seq: [{id: b, type: u1}, {id: w, size: 0, process: said(_root.z), type: words}, {id: e, type: u1}]}
  later:
    seq: [{id: b, type: u1}, {id: a, type: in, if: b > 1}, {id: e, type: u1}]
    instances: {r: {pos: 0, type: u1}, w: {pos: 0, size: 0, process: said(_root.z), type: words}, y: {pos: 0, type: u1}}
  mid:
    seq: [{id: b, type: u1}, {id: u, type: u1, if: j.g > 0}, {id: e, type: u1}]
    instances: {j: {pos: 0, type: asked}}
  asked: {seq: [{id: g, type: u1}], instances: {w: {pos: 0, size: 0, process: said(_root.z), type: words}}}
  both: {seq: [{id: b, type: u1}, {id: j, type: later, size-eos: true}]}
  pads:
    seq: [{id: b, type: u1}, {id: j, type: later, size-eos: true, pad-right: 7}]
    instances: {p: {value: _io.pos}}
";

/// What a parser gives of a file, and all that it tells of it.
fn given(parser: &Parser, input: &[u8]) -> String {
    let data = match parser.data(input) {
        Ok(Some(data)) => data,
        Ok(None) => return "no match".into(),
        Err(error) => return error.to_string(),
    };
    let left = data.left_out.iter().map(|one| format!(" / {one}"));
    let not = data.uncomputed.iter().map(|one| format!(" / {one}"));
    let told: String = left.chain(not).collect();
    data.json.replace("\\\"", "'") + &told
}

/// Holds what every engine gives: `x => k => bytes => data`, or why there is
/// none.
#[track_caller]
fn hands(source: &str, lines: &str) {
    table(lines, |cells| match cells {
        [computes, field, input] => {
            let source = source.replace("$X", computes).replace("$K", field);
            let [first, others @ ..] =
                parsers(&source, &functions()).map(|parser| given(&parser, &bytes(input)));
            for other in others {
                assert_eq!(other, first, "{source}");
            }
            first
        }
        _ => panic!("so many cells: {cells:?}"),
    });
}

/// A field is there once it is read whole for what is read with it, and all
/// of them for an instance that nothing asks for.
#[test]
fn what_a_structure_computes_from_the_rest_is_what_kaitai_has_then() {
    hands(
        HANDING,
        r#"
        _root.k.b => {id: k, type: now} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":3},"k":{"b":3,"w":{"s":"{'c':2}"},"e":4},"q":5,"i":5}
        => {id: k, type: later} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":3},"k":{"b":3,"a":{"g":4},"e":5,"r":5,"w":{"s":"{'c':2,'x':3}"},"y":5},"q":6,"i":5}
        _root.k.e == 5 => {id: k, type: now} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":false},"k":{"b":3,"w":{"s":"{'c':2}"},"e":4},"q":5,"i":5}
        => {id: k, type: later} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":true},"k":{"b":3,"a":{"g":4},"e":5,"r":5,"w":{"s":"{'c':2,'x':true}"},"y":5},"q":6,"i":5}
        _root.q => {id: k, type: now} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":5},"k":{"b":3,"w":{"s":"{'c':2}"},"e":4},"q":5,"i":5}
        => {id: k, type: later} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":6},"k":{"b":3,"a":{"g":4},"e":5,"r":5,"y":5},"q":6,"i":5} / k/w (t::later/w): a function, or what reads its type, gave up
        _root.m + 1 => {id: k, type: now} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":6},"k":{"b":3,"w":{"s":"{'c':2,'x':6}"},"e":4},"q":5,"i":5}
        => {id: k, type: later} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":6},"k":{"b":3,"a":{"g":4},"e":5,"r":5,"w":{"s":"{'c':2,'x':6}"},"y":5},"q":6,"i":5}
        _root.k.a.g => {id: k, type: later} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":4},"k":{"b":3,"a":{"g":4},"e":5,"r":5,"w":{"s":"{'c':2,'x':4}"},"y":5},"q":6,"i":5}
        => {id: k, type: later} => 0502010506070809 =>
            {"m":5,"z":{"c":2},"k":{"b":1,"e":5,"r":5,"w":{"s":"{'c':2}"},"y":5},"q":6,"i":5} / z/x (t::c/x): it cannot be worked out: `g` of what was not read
        # The `if` that did not hold says something else by then.
        _root.u.g => {id: u, type: in, if: _io.pos == 9}, {id: k, type: now} => 050203040506070809 =>
            {"m":5,"z":{"c":2},"k":{"b":3,"w":{"s":"{'c':2}"},"e":4},"q":5,"i":5} / z/x (t::c/x): it cannot be worked out: `g` of what was not read
        # An instance is there when it is read, or when its `if` does not hold.
        _root.k.r => {id: k, type: later} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":5},"k":{"b":3,"a":{"g":4},"e":5,"r":5,"w":{"s":"{'c':2,'x':5}"},"y":5},"q":6,"i":5}
        _root.k.y => {id: k, type: later} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":5},"k":{"b":3,"a":{"g":4},"e":5,"r":5,"y":5},"q":6,"i":5} / k/w (t::later/w): a function, or what reads its type, gave up
        _root.i => {id: k, type: later} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":5},"k":{"b":3,"a":{"g":4},"e":5,"r":5,"y":5},"q":6,"i":5} / k/w (t::later/w): a function, or what reads its type, gave up
        => {id: k, type: now} => 050203040506070809 =>
            `said` is handed a structure that is not whole: z/x (t::c/x): it is not known yet: `i`, which is not read yet
        => {id: k, type: now} => 0302010506070809 =>
            {"m":3,"z":{"c":2},"k":{"b":1,"w":{"s":"{'c':2}"},"e":5},"q":6}
        "#,
    );
}

#[test]
fn an_array_that_is_still_read_has_the_elements_that_kaitai_has() {
    hands(
        HANDING,
        r#"
        _root.k.size => {id: k, type: now, repeat: expr, repeat-expr: 2} => 0502010302040105060708 =>
            {"m":5,"z":{"c":2,"x":2},"k":[{"b":1,"w":{"s":"{'c':2,'x':0}"},"e":3},{"b":2,"w":{"s":"{'c':2,'x':1}"},"e":4}],"q":1,"i":5}
        => {id: k, type: later, repeat: expr, repeat-expr: 2} => 0502010302040105060708 =>
            {"m":5,"z":{"c":2,"x":2},"k":[{"b":1,"e":3,"r":5,"y":5},{"b":2,"a":{"g":4},"e":1,"r":5,"y":5}],"q":5,"i":5} / k/0/w (t::later/w): a function, or what reads its type, gave up / k/1/w (t::later/w): a function, or what reads its type, gave up
        _root.k[0].b => {id: k, type: now, repeat: expr, repeat-expr: 2} => 0502010302040105060708 =>
            {"m":5,"z":{"c":2,"x":1},"k":[{"b":1,"w":{"s":"{'c':2}"},"e":3},{"b":2,"w":{"s":"{'c':2,'x':1}"},"e":4}],"q":1,"i":5}
        => {id: k, type: later, repeat: expr, repeat-expr: 2} => 0502010302040105060708 =>
            {"m":5,"z":{"c":2,"x":1},"k":[{"b":1,"e":3,"r":5,"w":{"s":"{'c':2,'x':1}"},"y":5},{"b":2,"a":{"g":4},"e":1,"r":5,"w":{"s":"{'c':2,'x':1}"},"y":5}],"q":5,"i":5}
        _root.k[1].b => {id: k, type: now, repeat: expr, repeat-expr: 2} => 0502010302040105060708 =>
            {"m":5,"z":{"c":2,"x":2},"k":[{"b":1,"w":{"s":"{'c':2}"},"e":3},{"b":2,"w":{"s":"{'c':2}"},"e":4}],"q":1,"i":5}
        => {id: k, type: later, repeat: expr, repeat-expr: 2} => 0502010302040105060708 =>
            {"m":5,"z":{"c":2,"x":2},"k":[{"b":1,"e":3,"r":5,"y":5},{"b":2,"a":{"g":4},"e":1,"r":5,"w":{"s":"{'c':2,'x':2}"},"y":5}],"q":5,"i":5} / k/0/w (t::later/w): a function, or what reads its type, gave up
        _root.k[2].b => {id: k, type: now, repeat: expr, repeat-expr: 2} => 0502010302040105060708 =>
            {"m":5,"z":{"c":2},"k":[{"b":1,"w":{"s":"{'c':2}"},"e":3},{"b":2,"w":{"s":"{'c':2}"},"e":4}],"q":1,"i":5} / z/x (t::c/x): it cannot be worked out: index 2 out of range for length 2
        => {id: k, type: later, repeat: expr, repeat-expr: 2} => 0502010302040105060708 =>
            {"m":5,"z":{"c":2},"k":[{"b":1,"e":3,"r":5,"y":5},{"b":2,"a":{"g":4},"e":1,"r":5,"y":5}],"q":5,"i":5} / k/0/w (t::later/w): a function, or what reads its type, gave up / k/1/w (t::later/w): a function, or what reads its type, gave up / z/x (t::c/x): it cannot be worked out: index 2 out of range for length 2
        _root.k.last.e => {id: k, type: now, repeat: expr, repeat-expr: 2} => 0502010302040105060708 =>
            {"m":5,"z":{"c":2,"x":4},"k":[{"b":1,"w":{"s":"{'c':2}"},"e":3},{"b":2,"w":{"s":"{'c':2,'x':3}"},"e":4}],"q":1,"i":5}
        => {id: k, type: later, repeat: expr, repeat-expr: 2} => 0502010302040105060708 =>
            {"m":5,"z":{"c":2,"x":1},"k":[{"b":1,"e":3,"r":5,"y":5},{"b":2,"a":{"g":4},"e":1,"r":5,"y":5}],"q":5,"i":5} / k/0/w (t::later/w): a function, or what reads its type, gave up / k/1/w (t::later/w): a function, or what reads its type, gave up
        "#,
    );
}

/// Whatever says how many bytes it has.
#[test]
fn the_size_of_a_stream_that_is_still_read_is_known() {
    hands(
        HANDING,
        r#"
        _root.k._io.size => {id: k, type: later, size: 4} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":4},"k":{"b":3,"a":{"g":4},"e":5,"r":3,"w":{"s":"{'c':2,'x':4}"},"y":3},"q":6,"i":5}
        => {id: k, type: later, size: m} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":5},"k":{"b":3,"a":{"g":4},"e":5,"r":3,"w":{"s":"{'c':2,'x':5}"},"y":3},"q":7,"i":5}
        => {id: k, type: later, size: 6, pad-right: 7} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":5},"k":{"b":3,"a":{"g":4},"e":5,"r":3,"w":{"s":"{'c':2,'x':5}"},"y":3},"q":7,"i":5}
        => {id: k, type: later, size: 6, terminator: 6} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":4},"k":{"b":3,"a":{"g":4},"e":5,"r":3,"w":{"s":"{'c':2,'x':4}"},"y":3},"q":7,"i":5}
        => {id: k, type: later, terminator: 6} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":4},"k":{"b":3,"a":{"g":4},"e":5,"r":3,"w":{"s":"{'c':2,'x':4}"},"y":3},"q":7,"i":5}
        => {id: k, type: later, terminator: 6, include: true} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":5},"k":{"b":3,"a":{"g":4},"e":5,"r":3,"w":{"s":"{'c':2,'x':5}"},"y":3},"q":7,"i":5}
        => {id: k, type: later, size: 5, process: xor(1)} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":5},"k":{"b":2,"a":{"g":5},"e":4,"r":2,"w":{"s":"{'c':2,'x':5}"},"y":2},"q":7,"i":5}
        => {id: k, type: later, size: 10, -layers: [hex]} => 0502 '0304050607' 07 =>
            {"m":5,"z":{"c":2,"x":5},"k":{"b":3,"a":{"g":4},"e":5,"r":3,"w":{"s":"{'c':2,'x':5}"},"y":3},"q":7,"i":5}
        => {id: k, type: now, size: 4} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":4},"k":{"b":3,"w":{"s":"{'c':2}"},"e":4},"q":6,"i":5}
        => {id: k, type: now} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":10},"k":{"b":3,"w":{"s":"{'c':2}"},"e":4},"q":5,"i":5}
        => {id: k, type: later} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":10},"k":{"b":3,"a":{"g":4},"e":5,"r":5,"w":{"s":"{'c':2,'x':10}"},"y":5},"q":7,"i":5}
        _root.k[0]._io.size => {id: k, type: now, size: 3, repeat: expr, repeat-expr: 2} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":3},"k":[{"b":3,"w":{"s":"{'c':2}"},"e":4},{"b":7,"w":{"s":"{'c':2,'x':3}"},"e":6}],"q":7,"i":5}
        _root.k.j._io.size => {id: k, type: both, size: 5} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":4},"k":{"b":3,"j":{"b":4,"a":{"g":5},"e":7,"r":4,"w":{"s":"{'c':2,'x':4}"},"y":4}},"q":7,"i":5}
        => {id: k, type: both, size: 7, pad-right: 7} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":4},"k":{"b":3,"j":{"b":4,"a":{"g":5},"e":7,"r":4,"w":{"s":"{'c':2,'x':4}"},"y":4}},"q":8,"i":5}
        => {id: k, type: both, terminator: 7} => 05020304050706070708 =>
            no match
        => {id: k, type: both, process: xor(1), size: 5} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":4},"k":{"b":2,"j":{"b":5,"a":{"g":4},"e":6,"r":5,"w":{"s":"{'c':2,'x':4}"},"y":5}},"q":7,"i":5}
        => {id: k, type: pads, size: 7} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":4},"k":{"b":3,"j":{"b":4,"a":{"g":5},"e":7,"r":4,"w":{"s":"{'c':2,'x':4}"},"y":4},"p":7},"q":8,"i":5}
        "#,
    );
}

#[test]
fn where_a_stream_stands_is_known_once_its_sequence_is_read() {
    hands(
        HANDING,
        r#"
        _root.k._io.pos => {id: k, type: now, size: 4} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":2},"k":{"b":3,"w":{"s":"{'c':2}"},"e":4},"q":7,"i":5}
        => {id: k, type: later, size: 4} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":3},"k":{"b":3,"a":{"g":4},"e":5,"r":3,"w":{"s":"{'c':2,'x':3}"},"y":3},"q":7,"i":5}
        _root.k._io.eof => {id: k, type: now, size: 4} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":false},"k":{"b":3,"w":{"s":"{'c':2}"},"e":4},"q":7,"i":5}
        => {id: k, type: later, size: 4} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":false},"k":{"b":3,"a":{"g":4},"e":5,"r":3,"w":{"s":"{'c':2,'x':false}"},"y":3},"q":7,"i":5}
        _root._io.pos => {id: k, type: now, size: 4} => 050203040506070809 =>
            {"m":5,"z":{"c":2},"k":{"b":3,"w":{"s":"{'c':2}"},"e":4},"q":7,"i":5} / z/x (t::c/x): not known how to work it out: `_io.pos` that depends on when it is asked
        => {id: k, type: later, size: 4} => 050203040506070809 =>
            {"m":5,"z":{"c":2},"k":{"b":3,"a":{"g":4},"e":5,"r":3,"w":{"s":"{'c':2}"},"y":3},"q":7,"i":5} / z/x (t::c/x): not known how to work it out: `_io.pos` that depends on when it is asked
        _root.k._io.pos => {id: k, type: later} => 050203040506070809 =>
            {"m":5,"z":{"c":2},"k":{"b":3,"a":{"g":4},"e":5,"r":5,"w":{"s":"{'c':2}"},"y":5},"q":6,"i":5} / z/x (t::c/x): not known how to work it out: `_io.pos` that depends on when it is asked
        "#,
    );
    // `j` is over by then, and the structure that it is read in is not.
    hands(
        HANDING,
        r#"
        _root.k._io.pos => {id: k, type: both, size: 6} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":6},"k":{"b":3,"j":{"b":4,"a":{"g":5},"e":7,"r":4,"y":4}},"q":7,"i":5} / k/j/w (t::later/w): a function, or what reads its type, gave up
        _root.k.p => {id: k, type: pads, size: 7} => 05020304050706070708 =>
            {"m":5,"z":{"c":2,"x":7},"k":{"b":3,"j":{"b":4,"a":{"g":5},"e":7,"r":4,"y":4},"p":7},"q":8,"i":5} / k/j/w (t::later/w): a function, or what reads its type, gave up
        "#,
    );
}

/// Whether the sequences are read then depends on what asked for it.
#[test]
fn an_instance_that_something_asks_for_is_handed_what_is_there_in_any_case() {
    hands(
        HANDING,
        r#"
        _root.m => {id: k, type: later}, {id: u, type: u1, if: k.w.s.length == 13} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":5},"k":{"b":3,"a":{"g":4},"e":5,"r":5,"w":{"s":"{'c':2,'x':5}"},"y":5},"u":6,"q":7,"i":5}
        _root.k.b => {id: k, type: later}, {id: u, type: u1, if: k.w.s.length == 13} => 050203040506070809 =>
            `said` is handed a structure that is not whole: z/x (t::c/x): it is not known yet: `k`, which is being read
        "#,
    );
    // The last field of the first structure is begun, and asks for `w`.
    let asked = "
meta: {id: t, encoding: ASCII}
seq: [{id: m, type: u1}, {id: z, type: c, size: 1}, $K]
instances: {w: {pos: 0, size: 0, process: said(z), type: words}}
types:
  words: {seq: [{id: s, type: str, size-eos: true}]}
  c: {seq: [{id: c, type: u1}], instances: {x: {value: '$X'}}}
  ask: {seq: [{id: v, type: u1, if: _root.w.s.length > 2}, {id: r, type: u1}]}
";
    hands(
        asked,
        r#"
        _root._io.pos => {id: u, type: ask} => 0502030405 =>
            `said` is handed a structure that is not whole: z/x (t::c/x): it is not known yet: where a stream that is still read stands
        _root.m => {id: u, type: ask} => 0502030405 =>
            {"m":5,"z":{"c":2,"x":5},"u":{"v":3,"r":4},"w":{"s":"{'c':2,'x':5}"}}
        "#,
    );
}

/// Nothing asks for `w`: Kaitai has read the sequence that `j` is asked by.
#[test]
fn what_a_sequence_has_yet_to_read_is_told_to_be_unknown() {
    hands(
        HANDING,
        r#"
        _root.k.b => {id: k, type: mid, size: 4} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":3},"k":{"b":3,"u":4,"e":5,"j":{"g":3,"w":{"s":"{'c':2,'x':3}"}}},"q":7,"i":5}
        _root.k.u => {id: k, type: mid, size: 4} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":4},"k":{"b":3,"u":4,"e":5,"j":{"g":3}},"q":7,"i":5} / k/j/w (t::asked/w): a function, or what reads its type, gave up
        _root.k.e => {id: k, type: mid, size: 4} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":5},"k":{"b":3,"u":4,"e":5,"j":{"g":3}},"q":7,"i":5} / k/j/w (t::asked/w): a function, or what reads its type, gave up
        _root.k._io.pos => {id: k, type: mid, size: 4} => 050203040506070809 =>
            {"m":5,"z":{"c":2,"x":3},"k":{"b":3,"u":4,"e":5,"j":{"g":3}},"q":7,"i":5} / k/j/w (t::asked/w): a function, or what reads its type, gave up
        "#,
    );
}
