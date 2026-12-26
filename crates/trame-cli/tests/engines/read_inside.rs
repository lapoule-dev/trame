//! Instances with no position that are asked for in a structure that the one
//! that has them reads: they are read where that one asks. The data in the
//! tables is what the reader that Kaitai's compiler writes gives for the
//! same bytes.

use trame_testing::engines::{agreed, parsers};
use trame_testing::tables::table;

/// Holds the data of two inputs, for a description where each of the other cells
/// stands for a `$`.
#[track_caller]
fn read(source: &str, lines: &str) {
    table(lines, |cells| {
        let part = |source: String, part: &&str| source.replacen('$', part, 1);
        let parsers = parsers(&cells.iter().fold(source.to_string(), part));
        let inputs: [&[u8]; 2] = [
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
            &[3, 0, 1, 0, 2, 0, 1, 3, 2, 1, 0, 3],
        ];
        let data = |input| agreed(&parsers, input).unwrap_or_else(|| "no match".into());
        inputs.map(data).join(" | ")
    });
}

/// What asks for it, and how it is read.
#[test]
fn what_a_structure_asks_of_the_one_around_is_read_there() {
    read(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: m, type: u1}, {id: z, type: u1, if: y.a > 2}]
types:
  p: {seq: [$, {id: a, type: u1}]}
  g: {seq: [{id: q, type: u1}, {id: r, size: q & 1}], instances: {c: {value: q + 1}}}
  given: {params: [{id: n, type: u1}], seq: [{id: q, size: n & 3}]}
instances: {w: $, y: {pos: 4, type: p}}
",
        r#"
        {id: v, type: u1, if: _parent.w > 2} => {type: u1}
            => {"m":1,"z":2,"w":5,"y":{"v":6,"a":7}} | {"m":3,"w":2,"y":{"a":0}}
        {id: v, type: u1, if: _root.w > 2} => {type: u1}
            => {"m":1,"z":2,"w":5,"y":{"v":6,"a":7}} | {"m":3,"w":2,"y":{"a":0}}
        {id: e, type: u1}, {id: v, type: u1, if: _parent.w > 2} => {type: u1}
            => {"m":1,"z":2,"w":6,"y":{"e":5,"v":7,"a":8}} | {"m":3,"w":0,"y":{"e":2,"a":1}}
        {id: v, size: _parent.w & 3} => {type: u1}
            => {"m":1,"z":2,"w":5,"y":{"v":"06","a":7}} | {"m":3,"z":0,"w":2,"y":{"v":"0001","a":3}}
        {id: v, type: given(_parent.w)} => {type: u1}
            => {"m":1,"z":2,"w":5,"y":{"v":{"q":"06"},"a":7}} | {"m":3,"z":0,"w":2,"y":{"v":{"q":"0001"},"a":3}}
        {id: v, type: u1, repeat: expr, repeat-expr: _parent.w & 3} => {type: u1}
            => {"m":1,"z":2,"w":5,"y":{"v":[6],"a":7}} | {"m":3,"z":0,"w":2,"y":{"v":[0,1],"a":3}}
        {id: v, type: u1, if: _parent.w > 2 and _parent.w < 9} => {type: u1}
            => {"m":1,"z":2,"w":5,"y":{"v":6,"a":7}} | {"m":3,"w":2,"y":{"a":0}}
        {id: v, type: u1, if: _parent.w.q > 2} => {type: g}
            => {"m":1,"z":2,"w":{"q":5,"r":"06","c":6},"y":{"v":7,"a":8}} | {"m":3,"w":{"q":2,"r":"","c":3},"y":{"a":0}}
        {id: v, type: u1, if: _parent.w.q > 2} => {type: g, size: m & 1 + 2}
            => no match | {"m":3,"z":0,"w":{"q":2,"r":"","c":3},"y":{"a":3}}
        {id: v, type: u1, if: _parent.w.length > 2} => {size: m}
            => {"m":1,"z":2,"w":"05","y":{"a":6}} | {"m":3,"w":"020001","y":{"v":3,"a":2}}
        {id: v, type: u1, if: _parent.w.length > 2} => {type: str, terminator: 0}
            => no match | {"m":3,"w":"\u0002","y":{"a":1}}
        {id: v, type: u1, if: _parent.w.q.length > 2} => {type: given(m)}
            => {"m":1,"z":2,"w":{"q":"05"},"y":{"a":6}} | {"m":3,"w":{"q":"020001"},"y":{"v":3,"a":2}}
        "#,
    );
}

/// What reads the structure that asks, and who asks after it.
#[test]
fn it_is_read_there_when_nothing_has_asked_before() {
    read(
        "
meta: {id: t, bit-endian: be}
seq: [{id: m, type: u1}, $]
types:
  p: {seq: [{id: v, type: u1, if: _parent.w > 2}, {id: a, type: u1}]}
instances: {$}
",
        r#"
        {id: z, type: u1, if: y.a > 2} => y: {pos: 4, type: p}, w: {type: u1}
            => {"m":1,"z":2,"y":{"v":6,"a":7},"w":5} | {"m":3,"y":{"a":0},"w":2}
        {id: z, type: u1, if: y.a > 2}, {id: x, type: u1, if: w > 2} => w: {type: u1}, y: {pos: 4, type: p}
            => {"m":1,"z":2,"x":3,"w":5,"y":{"v":6,"a":7}} | {"m":3,"w":2,"y":{"a":0}}
        {id: y, type: p}, {id: z, type: u1, if: w > 2} => w: {type: u1}
            => {"m":1,"y":{"a":3},"w":2} | {"m":3,"y":{"a":1},"w":0}
        {id: b, type: b4}, {id: y, type: p}, {id: z, type: u1, if: w > 2} => w: {type: u1}
            => {"m":1,"b":0,"y":{"v":4,"a":5},"z":6,"w":3} | {"m":3,"b":0,"y":{"a":0},"w":1}
        {id: z, type: u1} => y: {pos: 4, type: p}, w: {type: u1}
            => {"m":1,"z":2,"y":{"v":6,"a":7},"w":5} | {"m":3,"z":0,"y":{"a":0},"w":2}
        {id: z, type: u1} => y: {pos: 4, type: p}, d: {value: w + 1}, x: {pos: w & 3, type: u1}, w: {type: u1}
            => {"m":1,"z":2,"y":{"v":6,"a":7},"d":6,"x":2,"w":5} | {"m":3,"z":0,"y":{"a":0},"d":3,"x":1,"w":2}
        {id: z, type: u1, if: y.a > 2} => d: {value: w + 1}, x: {pos: w & 3, type: u1}, w: {type: u1}, y: {pos: 4, type: p}
            => {"m":1,"z":2,"d":6,"x":2,"w":5,"y":{"v":6,"a":7}} | {"m":3,"d":3,"x":1,"w":2,"y":{"a":0}}
        # The structure asks for it before what it reads does.
        {id: z, type: u1, if: w > 2} => w: {type: u1}, y: {pos: 4, type: p}
            => {"m":1,"w":2,"y":{"a":5}} | {"m":3,"w":0,"y":{"a":2}}
        {id: z, type: u1, if: w > 2} => w: {type: u1}, y: {pos: 4, type: p}, d: {value: y.a}
            => {"m":1,"w":2,"y":{"a":5},"d":5} | {"m":3,"w":0,"y":{"a":2},"d":2}
        {id: z, type: u1, if: w > 2} => w: {type: u1}, y: {pos: 4, type: p}, x: {pos: y.a & 3, type: u1}
            => {"m":1,"w":2,"y":{"a":5},"x":2} | {"m":3,"w":0,"y":{"a":2},"x":1}
        {id: x, type: u1, if: w > 2}, {id: z, type: u1, if: y.a > 2} => w: {type: u1}, y: {pos: 4, type: p}
            => {"m":1,"z":3,"w":2,"y":{"a":5}} | {"m":3,"w":0,"y":{"a":2}}
        {id: z, type: u1} => w: {type: u1}, y: {pos: 4, type: p}
            => {"m":1,"z":2,"w":3,"y":{"v":5,"a":6}} | {"m":3,"z":0,"w":1,"y":{"a":2}}
        "#,
    );
}

/// The structure that asked first may ask again.
#[test]
fn what_is_computed_there_has_it() {
    read(
        "
meta: {id: t}
seq: [{id: m, type: u1}, {id: z, type: u1, if: y.a > 2}]
types:
  p: {seq: [{id: v, type: u1, if: _parent.w > 2}, {id: a, type: u1}], instances: {$}}
instances: {w: {type: u1}, y: {pos: 4, type: p}}
",
        r#"
        i: {value: _parent.w + 1}
            => {"m":1,"z":2,"w":5,"y":{"v":6,"a":7,"i":6}} | {"m":3,"w":2,"y":{"a":0,"i":3}}
        j: {pos: _parent.w & 3, type: u1}
            => {"m":1,"z":2,"w":5,"y":{"v":6,"a":7,"j":2}} | {"m":3,"w":2,"y":{"a":0,"j":1}}
        "#,
    );
}

/// The structure that is read there is in the one around, not in the one
/// that asks.
#[test]
fn its_parent_is_the_one_around() {
    read(
        "
meta: {id: t}
seq: [{id: m, type: u1}, {id: z, type: u1, if: y.a > 2}]
types:
  p: {seq: [{id: v, type: u1, if: _parent.w.q.length > 2}, {id: a, type: u1}]}
  up: {seq: [{id: q, size: $}]}
instances: {w: {type: up}, y: {pos: 4, type: p}}
",
        r#"
        _parent.m
            => {"m":1,"z":2,"w":{"q":"05"},"y":{"a":6}} | {"m":3,"w":{"q":"020001"},"y":{"v":3,"a":2}}
        "#,
    );
}
