//! Which instances with no position are read in a structure that asks for
//! them of the one around: those that are first asked for there, whatever
//! the file says, and that it can read as the one around would.

use trame_testing::lowering::{library, made, unread};
use trame_testing::tables::table;

const ELSEWHERE: &str =
    "/w: instance/with no position, asked for where its stream may be elsewhere";
const UNSURE: &str = "/w: instance/with no position, asked for by a field that may not ask";

/// `read`, `elsewhere` for the refusal of an instance whose stream may be,
/// `unsure` for one that may not be asked for, or what else is refused. Each cell stands for a `$` of the description.
#[track_caller]
fn read_or_not(source: &str, lines: &str) {
    table(lines, |cells| {
        let part = |source: String, part: &&str| source.replacen('$', part, 1);
        let source = cells.iter().fold(source.to_string(), part);
        let left = made(&library(&source)).map_or_else(|refused| refused, |one| unread(&one));
        match &left[..] {
            [] => "read".into(),
            [one, ..] if one.ends_with(ELSEWHERE) => "elsewhere".into(),
            [one, ..] if one.ends_with(UNSURE) => "unsure".into(),
            _ => left.join("; "),
        }
    });
}

#[test]
fn it_is_read_as_the_one_around_would() {
    let source = "
meta: {id: t, bit-endian: be, ks-opaque-types: true}
seq: [{id: m, type: u1}, {id: z, type: u1, if: y.a > 2}]
types:
  p:
    seq: [$, {id: a, type: u1}]
    types: {near: {seq: [{id: q, type: u2le}]}}
  g: {seq: [{id: q, type: u1}]}
  near: {seq: [{id: q, type: u1}]}
  given: {params: [{id: n, type: u1}], seq: [{id: q, type: u1}]}
  hands: {seq: [{id: q, type: u1}, {id: r, size: 1, process: f(1)}]}
instances: {w: $, y: {pos: 4, type: p}}
";
    read_or_not(
        source,
        "
        {id: v, type: u1, if: _parent.w > 2} => {type: u1} => read
        {id: v, type: u1, if: _root.w > 2} => {type: u1} => read
        {id: v, type: u1, if: '_parent.w[0] > 2'} => {type: u1, repeat: expr, repeat-expr: 2} => elsewhere
        {id: m, type: u1}, {id: v, type: u1, if: _parent.w > 2} => {type: {switch-on: m, cases: {_: u1}}} => elsewhere
        {id: v, type: u1, if: _parent.w > 2} => {io: _root._io, type: u1} => elsewhere
        {id: v, type: u1, if: _parent.w.length > 2} => {size: 2, process: xor(1)} => elsewhere
        # What it must be, or its `if`, is said where it is read.
        {id: v, type: u1, if: _parent.w > 2} => {type: u1, valid: 5} => elsewhere
        {id: v, type: u1, if: _parent.w > 2} => {type: u1, if: m > 1} => elsewhere
        {id: v, type: u1, if: _parent.w.length > 2} => {size: m} => read
        {id: v, type: u1, if: _parent.w.length > 2} => {size: _io.size - 9} => elsewhere
        # Its type is another one there, or calls a function.
        {id: v, type: u1, if: _parent.w.q > 2} => {type: g} => read
        {id: v, type: u1, if: _parent.w.q > 2} => {type: near} => elsewhere
        {id: v, type: u1, if: _parent.w.q > 2} => {type: given(m)} => read
        {id: v, type: u1, if: _parent.w.q > 2} => {type: hands} => elsewhere
        # It may not be asked for, or something was read by then.
        {id: v, type: u1, if: _parent.m > 2 and _parent.w > 2} => {type: u1} => elsewhere
        {id: v, type: u1, if: _parent.w > 2 and _parent.m > 2} => {type: u1} => read
        {id: v, type: u1}, {id: x, type: u1, if: _parent.w > 2} => {type: u1} => read
        {id: v, type: u1, valid: {expr: _ > _parent.w}} => {type: u1} => elsewhere
        # A part of a byte.
        {id: b, type: b4}, {id: v, type: u1, if: _parent.w > 2} => {type: u1} => elsewhere
        {id: v, type: u1, if: _parent.w > 2} => {type: b4} => elsewhere
        ",
    );
}

#[test]
fn nothing_asks_for_it_before() {
    read_or_not(
        "
meta: {id: t}
seq: [{id: m, type: u1}, $]
types:
  p: {seq: [{id: v, type: u1, if: _parent.w > 2}, {id: a, type: u1}]}
  more: {seq: [{id: q, type: u1}]}
instances: {$}
",
        "
        {id: z, type: u1, if: y.a > 2} => w: {type: u1}, y: {pos: 4, type: p} => read
        {id: z, type: u1, if: w > 2 and y.a > 2} => w: {type: u1}, y: {pos: 4, type: p} => elsewhere
        # What asks for the structure may not, and then the one around does.
        {id: z, type: u1, if: m > 2 and y.a > 2} => w: {type: u1}, y: {pos: 4, type: p} => elsewhere
        {id: z, type: u1, if: m > 2 and y.a > 2}, {id: x, type: u1, if: w > 1} => w: {type: u1}, y: {pos: 4, type: p} => elsewhere
        {id: z, type: u1} => d: {value: w + 1}, y: {pos: 4, type: p}, w: {type: u1} => elsewhere
        {id: z, type: u1} => x: {pos: w & 3, type: u1}, y: {pos: 4, type: p}, w: {type: u1} => elsewhere
        {id: z, type: u1} => y: {pos: 4, type: p}, d: {value: w + 1}, w: {type: u1} => read
        # What places the structure asks before it is read.
        {id: z, type: u1, if: y.a > 2} => w: {type: u1}, y: {pos: w & 3, type: p} => elsewhere
        # It may not be read, or is in another stream.
        {id: z, type: u1, if: y.a > 2} => w: {type: u1}, y: {pos: 4, type: p, if: m > 0} => elsewhere
        {id: z, type: u1, if: 'y[0].a > 2'} => w: {type: u1}, y: {pos: 4, type: p, repeat: expr, repeat-expr: 2} => elsewhere
        {id: z, type: u1, if: y.a > 2} => w: {type: u1}, y: {pos: 4, type: p, size: 5} => elsewhere
        {id: z, type: u1, if: y.a > 2} => w: {type: u1}, y: {pos: 4, io: _root._io, type: p} => elsewhere
        {id: z, type: u1, if: y.a > 2} => w: {type: u1}, y: {type: p} => elsewhere
        {id: z, type: u1, if: y.as<p>.a > 2} => w: {type: u1}, y: {pos: 4, type: {switch-on: m, cases: {1: p}}} => elsewhere
        # What is read later does not count.
        {id: z, type: u1, if: w > 2}, {id: x, type: p} => w: {type: u1} => read
        # Several read one, or something else asks.
        {id: z, type: u1, if: y.a > 2}, {id: x, type: p} => w: {type: u1}, y: {pos: 4, type: p} => elsewhere
        {id: z, type: u1, if: y.a > 2}, {id: x, type: more} => w: {type: u1}, y: {pos: 4, type: p} => read
        ",
    );
    read_or_not(
        "
meta: {id: t}
seq: [{id: m, type: u1}, {id: z, type: u1, if: y.a > 2}, {id: x, type: more}]
types:
  p: {seq: [{id: v, type: u1, if: _parent.w > 2}, {id: a, type: u1}]}
  more: {seq: [{id: q, type: u1}, {id: r, type: u1}, {id: s, type: u1}, {id: t, type: u1, if: $}]}
instances: {w: {type: u1}, y: {pos: 4, type: p}}
",
        "
        _root.m == 1 => read
        _root.w == 1 => elsewhere
        ",
    );
}

/// `_root` names what has it only where that is the first type, which
/// nothing reads.
#[test]
fn the_names_are_of_the_one_that_has_it() {
    read_or_not(
        "
meta: {id: t}
seq: [{id: w, type: u1}, {id: o, type: u1}, {id: s, type: hold}]
types:
  hold: {seq: [{id: m, type: u1}, {id: z, type: u1, if: y.a > 2}], instances: {w: {type: u1}, y: {pos: 4, type: p}}}
  p: {seq: [{id: u, type: u1, if: $ > 2}, {id: v, type: u1, if: _parent.w > 2}, {id: a, type: u1}]}
",
        "
        _root.o => read
        _root.w => elsewhere
        ",
    );
}

/// Others are refused whatever is read this way beside them.
#[test]
fn one_beside_another_is_refused() {
    read_or_not(
        "
meta: {id: t}
seq: [{id: o, type: other, size: 7}, {id: m, type: u1}, $]
types:
  other: {seq: [{id: z, type: u1, if: f.b > 2}], instances: {e: {type: u1}, f: {pos: 3, type: there}}}
  there: {seq: [{id: v, type: u1, if: _parent.e > 2}, {id: b, type: u1}]}
  p: {seq: [{id: v, type: u1, if: _parent.w > 2}, {id: a, type: u1}]}
instances: {$}
",
        "
        {id: z, type: u1, if: y.a > 2} => w: {type: u1}, y: {pos: 10, type: p} => read
        {id: z, type: u1, if: w > 2} => y: {pos: 10, type: p}, w: {type: u1} => read
        {id: z, type: u1, if: m > 2 and w > 2} => y: {pos: 10, type: p}, w: {type: u1} => unsure
        {id: x, type: u1, if: m > 2 and w > 2}, {id: z, type: u1, if: y.a > 2} => y: {pos: 10, type: p}, w: {type: u1} => unsure
        {id: z, type: u1} => d: {value: w + 1}, y: {pos: 10, type: p}, w: {type: u1} => elsewhere
        ",
    );
}

/// What reads the structure that asks is what is around it.
#[test]
fn the_one_around_is_not_another() {
    read_or_not(
        "
meta: {id: t}
seq: [{id: m, type: u1}, {id: x, type: x}, {id: z, type: u1, if: y.a > 2}]
types:
  x: {seq: [{id: m, type: u1}]}
  p: {seq: [{id: v, type: u1, if: _root.w.length > 2}, {id: a, type: u1}]}
instances: {w: {size: m}, y: {pos: 4, type: p, $}}
",
        "
        doc: none => read
        parent: x => elsewhere
        ",
    );
}

/// What leaves its order of the bytes unsaid is read there in the same one.
#[test]
fn the_order_of_the_bytes_is_the_same() {
    read_or_not(
        "
meta: {id: t, endian: le}
seq: [{id: m, type: u1}, {id: s, type: hold}]
types:
  hold:
    meta: {$}
    seq: [{id: z, type: u1, if: y.a > 2}]
    instances: {w: {type: $}, y: {pos: 4, type: p}}
  p:
    meta: {$}
    seq: [{id: v, type: u1, if: $ > 2}, {id: a, type: u1}]
  g: {seq: [{id: q, type: u2}]}
",
        "
        id: h => u2 => id: p => _parent.w => read
        id: h => u2 => endian: be => _parent.w => elsewhere
        endian: be => u2 => id: p => _parent.w => elsewhere
        endian: be => u2le => id: p => _parent.w => read
        endian: be => g => id: p => _parent.w.q => read
        endian: {switch-on: _root.m, cases: {1: le, _: be}} => u2 => id: p => _parent.w => elsewhere
        endian: {switch-on: _root.m, cases: {1: le, _: be}} => u2 => endian: {switch-on: _root.m, cases: {1: be, _: le}} => _parent.w => elsewhere
        # Nor is what a string is written in.
        encoding: ASCII => str, size: 2 => encoding: ASCII => _parent.w.length => read
        encoding: ASCII => str, size: 2 => encoding: UTF-16LE => _parent.w.length => elsewhere
        ",
    );
    read_or_not(
        "
meta: {id: t}
seq: [{id: m, type: u1}, {id: s, type: hold}]
types:
  hold:
    meta: {endian: {switch-on: _root.m, cases: {1: le, _: be}}}
    seq: [{id: z, type: u1, if: y.a > 2}]
    types:
      p: {meta: {$}, seq: [{id: v, type: u1, if: _parent.w.q > 2}, {id: a, type: u1}]}
      g: {meta: {$}, seq: [{id: q, type: u2}]}
    instances: {w: {type: g}, y: {pos: 4, type: p}}
",
        "
        endian: be => endian: le => read
        endian: be => endian: {switch-on: _root.m, cases: {1: le, _: be}} => read
        endian: be => id: g => elsewhere
        ",
    );
}
