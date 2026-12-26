//! `_io` and `_parent` of a structure that is of one of several types: the
//! data in the tables is what the reader that Kaitai's compiler writes gives
//! for the same bytes. Where the structure was read as none of the types,
//! Kaitai's reader fails, and a value that asks for them is not in the data.

use trame_testing::engines::{agreed, parsers};
use trame_testing::tables::{bytes, table};

const SOURCE: &str = "
meta: {id: t, encoding: ASCII}
seq: [{id: n, type: u1}, {id: s, type: str, size: 2}, $]
instances: {$}
types:
  a: {seq: [{id: v, type: u1}]}
  b: {seq: [{id: w, type: u1}, {id: u, type: u1}]}
  c: {seq: [{id: q, type: u1}, {id: r, size: 0}]}
  g: {seq: [{id: o, type: u1}, {id: h, type: {switch-on: o, cases: {1: a, 2: b, _: c}}}]}
  up: {seq: [{id: o, type: u1}, {id: h, type: {switch-on: o, cases: {1: a, 2: b, _: c}}, parent: _root}]}
  by: {params: [{id: p, type: struct}], seq: [{id: e, type: u1}, {id: g, type: u1, if: p._io.pos < 6}]}
  io: {params: [{id: p, type: io}], seq: [{id: g, size: p.pos & 3}]}
";

/// Asks for `f` from another structure, where there is one.
const FAR: &str = "{seq: [{id: e, type: u1}, {id: g, type: u1, if: _root.f._io.pos < 6}, {id: l, type: u1, if: _root.f._io.size > 9}]}";

/// The same, by an instance: `f` may be read after it.
const NEAR: &str = "{seq: [{id: e, type: u1}], instances: {l: {pos: 0, size: _root.f._io.pos}}}";

/// The fields after the first two, for `f` read in the stream of the first
/// type and for `f` in three bytes of its own.
fn holds(rows: &str) {
    table(rows, |cells| {
        let seq = cells[0]
            .replace(
                "OWN",
                "{id: f, size: 3, type: {switch-on: n, cases: {1: a, 2: b, _: c}}}",
            )
            .replace("SAME", "{id: f, type: {switch-on: n, cases: {1: a, 2: b}}}");
        let (seq, instances) = seq.split_once(" | ").unwrap_or((&seq, ""));
        let mut source = SOURCE.replacen('$', seq, 1).replacen('$', instances, 1);
        for (name, ty) in [("far", FAR), ("near", NEAR)] {
            if seq.contains(&format!("type: {name}")) {
                source += &format!("  {name}: {ty}\n");
            }
        }
        let input = bytes(&format!("{} 6162 0203040506070809", cells[1]));
        let Some(data) = agreed(&parsers(&source), &input) else {
            return "no match".into();
        };
        let (_, rest) = data.split_once(r#""s":"ab""#).unwrap();
        let rest = rest.strip_suffix('}').unwrap();
        rest.trim_start_matches(',').to_string()
    });
}

#[test]
fn the_stream_of_a_structure_is_known_whatever_its_type_is() {
    holds(
        r#"
        SAME, {id: x, type: u1, if: f._io.pos == 4} => 01 => "f":{"v":2},"x":3
        => 02 => "f":{"w":2,"u":3}
        => 03 => no match
        SAME, {id: x, type: u1, if: f._io.size == 11 and not f._io.eof} => 01 => "f":{"v":2},"x":3
        OWN, {id: x, type: u1, if: f._io.pos == 1} => 01 => "f":{"v":2},"x":5
        => 02 => "f":{"w":2,"u":3}
        => 03 => "f":{"q":2,"r":""},"x":5
        OWN, {id: x, size: f._io.size - 1} => 02 => "f":{"w":2,"u":3},"x":"0506"
        OWN, {id: x, type: u1, valid: {expr: f._io.pos < 2}} => 02 => no match
        OWN, {id: x, type: {switch-on: f._io.pos, cases: {1: a, 2: b}}} => 02 => "f":{"w":2,"u":3},"x":{"w":5,"u":6}
        # One that a condition leaves out has none.
        {id: f, type: {switch-on: n, cases: {1: a, _: b}}, if: n < 3}, {id: x, size: f._io.pos & 1} => 02 => "f":{"w":2,"u":3},"x":"04"
        => 03 => no match
        # Asked by an instance, and of one.
        SAME | k: {value: f._io.size + f._io.pos} => 01 => "f":{"v":2},"k":15
        => 02 => "f":{"w":2,"u":3},"k":16
        => 03 =>
        OWN | k: {value: f._io.eof} => 01 => "f":{"v":2},"k":false
        SAME | k: {io: f._io, pos: 1, type: u1} => 01 => "f":{"v":2},"k":97
        => 03 =>
        OWN | k: {io: f._io, pos: 1, type: a} => 01 => "f":{"v":2},"k":{"v":3}
        {id: x, type: u1, if: i._io.pos == 3} | i: {pos: 2, type: {switch-on: n, cases: {1: a, 2: b}}} => 01 => "x":2,"i":{"v":98}
        => 03 => no match
        {id: x, type: u1, if: i._io.eof} | i: {pos: 2, size: 2, type: {switch-on: n, cases: {1: a, 2: b, _: c}}} => 01 => "i":{"v":98}
        => 02 => "x":2,"i":{"w":98,"u":2}
        # In the stream of another structure, which is asked by the type.
        {id: z, size: 4, type: g}, {id: x, type: u1, if: i._io.size == 4} | i: {io: z._io, pos: 1, type: {switch-on: n, cases: {1: a, 2: b}}} => 01 => "z":{"o":2,"h":{"w":3,"u":4}},"x":6,"i":{"v":3}
        => 02 => "z":{"o":2,"h":{"w":3,"u":4}},"x":6,"i":{"w":3,"u":4}
        => 03 => no match
        # From a structure that is read after it, by its name or handed it.
        SAME, {id: x, type: far} => 01 => "f":{"v":2},"x":{"e":3,"g":4,"l":5}
        => 02 => "f":{"w":2,"u":3},"x":{"e":4,"l":5}
        => 03 => no match
        OWN, {id: x, type: far} => 02 => "f":{"w":2,"u":3},"x":{"e":5,"g":6}
        SAME, {id: x, type: by(f)} => 01 => "f":{"v":2},"x":{"e":3,"g":4}
        => 02 => "f":{"w":2,"u":3},"x":{"e":4}
        => 03 => no match
        OWN, {id: x, type: by(f)} => 02 => "f":{"w":2,"u":3},"x":{"e":5,"g":6}
        SAME, {id: x, type: io(f._io)} => 02 => "f":{"w":2,"u":3},"x":{"g":"04"}
        OWN, {id: x, type: io(f._io)} => 02 => "f":{"w":2,"u":3},"x":{"g":"0506"}
        {id: x, type: near}, OWN => 01 => "x":{"e":2,"l":"01"},"f":{"v":3}
        => 02 => "x":{"e":2,"l":"0261"},"f":{"w":3,"u":4}
        # Of the element that was just read.
        {id: f, type: {switch-on: n, cases: {1: a, 2: b}}, repeat: until, repeat-until: _._io.pos > 5} => 02 => "f":[{"w":2,"u":3},{"w":4,"u":5}]
        {id: f, size: 3, type: {switch-on: n, cases: {1: a, 2: b, _: c}}, repeat: until, repeat-until: _._io.pos == 2 or _index == 1} => 01 => "f":[{"v":2},{"v":5}]
        => 02 => "f":[{"w":2,"u":3}]
        "#,
    );
}

#[test]
fn what_holds_a_structure_is_known_whatever_its_type_is() {
    holds(
        r#"
        SAME, {id: x, type: u1, if: f._parent._io.pos == 4} => 01 => "f":{"v":2},"x":3
        => 02 => "f":{"w":2,"u":3}
        => 03 => no match
        OWN, {id: x, type: u1, if: f._parent._io.pos == 6} => 03 => "f":{"q":2,"r":""},"x":5
        SAME, {id: x, type: u1, if: f._parent.as<t>.s == "ab"} => 02 => "f":{"w":2,"u":3},"x":4
        => 03 => no match
        OWN, {id: x, size: f._parent.as<t>.s.length} => 01 => "f":{"v":2},"x":"0506"
        SAME | k: {value: f._parent.as<t>.s} => 01 => "f":{"v":2},"k":"ab"
        => 03 =>
        {id: f, size: 2, type: {switch-on: n, cases: {1: a, _: b}}, repeat: until, repeat-until: _._parent._io.pos > 6} => 01 => "f":[{"v":2},{"v":4}]
        # The structure that has the field, or the one that `parent` says.
        {id: z, type: g}, {id: x, type: u1, if: z.h._parent.as<g>.o == n} => 02 => "z":{"o":2,"h":{"w":3,"u":4}},"x":5
        => 01 => "z":{"o":2,"h":{"w":3,"u":4}}
        {id: z, type: g}, {id: x, type: u1, if: z.h._parent._parent.as<t>.n == 1} => 01 => "z":{"o":2,"h":{"w":3,"u":4}},"x":5
        {id: z, type: up}, {id: x, type: u1, if: z.h._parent.as<t>.n == 1} => 01 => "z":{"o":2,"h":{"w":3,"u":4}},"x":5
        => 02 => "z":{"o":2,"h":{"w":3,"u":4}}
        "#,
    );
}
