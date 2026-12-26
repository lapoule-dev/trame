//! Where a stream stands, asked from a place that an instance went to: the
//! data in the table is what the reader that Kaitai's compiler writes gives
//! for the same bytes. Kaitai gives other values, `i` of `79` and not of
//! `797877`, where trame leaves the instance unread by name.

use trame_testing::agreement::{hex, json};
use trame_testing::engines::parsers;
use trame_testing::tables::table;

const SOURCE: &str = "
meta: {id: t}
seq: [{id: m, type: p, size: 4}, {id: m2, type: q}, {id: es, type: q, size: 2, repeat: expr, repeat-expr: 2}]
instances: {$, k: {value: m._io.pos}}
types:
  p: {seq: [{id: a, type: u1}, {id: l, type: r}, {id: g, type: u1}], instances: {far: {pos: 0, type: q}}}
  q: {seq: [{id: h, type: u1}]}
  r: {seq: [{id: h, type: u1}]}
  s: {seq: [{id: x, size: _root.m.l._io.pos}]}
  late: {seq: [{id: h, type: u1}], instances: {j: {pos: _root.m._io.pos, type: u1}}}
  by: {params: [{id: f, type: struct}], seq: [{id: x, size: f._io.pos}]}
  long: {params: [{id: f, type: u1}], seq: [{id: x, size: f}]}
  asks: {seq: [{id: x, size: _root.k}]}
  low: {seq: [{id: h, type: u1}], instances: {j: {pos: 0, size: _root.m._io.pos}}}
  here: {seq: [{id: h, type: u1}], instances: {j: {pos: 0, size: _root.k}}}
  own: {params: [{id: f, type: struct}], seq: [{id: h, type: u1}], instances: {j: {pos: 0, size: f._io.pos}}}
";

const HEAD: &str =
    r#"{"m":{"a":122,"l":{"h":121},"g":120,"far":{"h":122}},"m2":{"h":5},"es":[{"h":97},{"h":99}]"#;

/// The data of the instance and of the value, which says where the stream of
/// `m` stands once everything is read.
fn found(instances: &str) -> String {
    let parsers = parsers(&SOURCE.replacen('$', instances, 1));
    let data = json(&parsers, &hex("7a7978770561626364656667")).unwrap();
    let rest = data.strip_prefix(HEAD).unwrap();
    let rest = rest.strip_suffix('}').unwrap();
    rest.trim_start_matches(',').into()
}

#[test]
fn a_stream_is_asked_where_it_stands_before_an_instance_goes_to_it() {
    table(
        r#"
        # Its position and its condition are worked out before.
        i: {io: m._io, pos: m._io.pos, size: 1} => "i":"77","k":3
        i: {io: m._io, pos: 1, size: 2, if: m._io.pos == 3} => "i":"7978","k":3
        i: {io: m._io, pos: 1, size: 2, if: m.l._io.eof} => "k":3
        # Another stream stands where it did.
        i: {io: m._io, pos: 1, size: 'es[0]._io.pos'} => "i":"79","k":3
        i: {io: 'es[0]._io', pos: 0, size: 'es[1]._io.pos'} => "i":"61","k":3
        i: {io: es.first._io, pos: 0, size: 'es[1]._io.pos'} => "i":"61","k":3
        i: {io: 'm.a == 122 ? m._io : es[0]._io', pos: 1, size: 'es[1]._io.pos'} => "i":"79","k":3
        i: {io: 'm.a == 122 ? m2._io : es[0]._io', pos: 1, type: low} => "i":{"h":121,"j":"7a7978"},"k":3
        i: {pos: 1, size: m._io.pos} => "i":"797877","k":3
        i: {pos: 1, size: k} => "i":"797877","k":3
        w: {pos: k, type: u1} => "w":119,"k":3
        i: {pos: 1, type: s} => "i":{"x":"797877"},"k":3
        # Asked once everything is read, by an instance of what is read there.
        i: {io: m._io, pos: 1, type: late} => "i":{"h":121,"j":119},"k":3
        "#,
        |cells| found(cells[0]),
    );
}

#[test]
fn a_stream_is_not_asked_where_it_stands_from_a_place_in_it() {
    table(
        r#"
        # By a key of the instance.
        i: {io: m._io, pos: 1, size: m._io.pos} => "k":3
        i: {io: m.l._io, pos: 1, size: m.far._io.pos} => "k":3
        i: {io: m._io, pos: 1, type: u1, repeat: expr, repeat-expr: m._io.pos} => "k":3
        i: {io: m._io, pos: 1, type: u1, repeat: until, repeat-until: m._io.pos == 3} => "k":3
        i: {io: m._io, pos: 1, type: u1, valid: {expr: m._io.pos == 2}} => "k":3
        # By what it hands, and by what is read there.
        i: {io: m._io, pos: 1, type: long(m._io.pos)} => "k":3
        i: {io: m._io, pos: 1, type: s} => "k":3
        i: {io: m._io, pos: 1, type: by(m)} => "k":3
        i: {io: m._io, pos: 1, type: low} => "i":{"h":121},"k":3
        i: {io: m._io, pos: 1, type: own(m)} => "i":{"h":121},"k":3
        # By another name of the structure.
        i: {io: mm._io, pos: 1, size: m.as<p>._io.pos}, mm: {value: m} => "mm":{"path":"m"},"k":3
        i: {io: m._io, pos: 1, size: mm._io.pos}, mm: {value: m} => "mm":{"path":"m"},"k":3
        # Of an element that is the same one, or may be.
        i: {io: 'es[0]._io', pos: 0, size: 'es[0]._io.pos'} => "k":3
        i: {io: es.last._io, pos: 0, size: 'es[1]._io.pos'} => "k":3
        i: {io: 'es[m2.h & 1]._io', pos: 0, size: 'es[1]._io.pos'} => "k":3
        # From an instance that is read in the stream of another.
        n: {io: m._io, pos: 1, type: q}, i: {io: n._io, pos: 0, size: m._io.pos} => "n":{"h":121},"k":3
        # In a stream that is one or the other.
        i: {io: 'm.a == 122 ? m._io : es[0]._io', pos: 1, size: m._io.pos} => "k":3
        i: {io: 'm.a == 122 ? m._io : es[0]._io', pos: 1, size: 'es[0]._io.pos'} => "k":3
        i: {io: 'm.a == 122 ? m._io : es[0]._io', pos: 1, type: low} => "i":{"h":121},"k":3
        # Its own stream, by the name of a structure that is read in it.
        i: {io: m2._io, pos: 1, size: _io.pos} => "k":3
        i: {io: m2._io, pos: 1, size: m2._io.pos} => "k":3
        # A value that is asked for there first is what it was there.
        i: {io: m._io, pos: 1, size: k}, w: {pos: k, type: u1} =>
        i: {io: m._io, pos: 1, type: asks}, w: {pos: k, type: u1} =>
        i: {io: m._io, pos: 1, type: asks}, w: {pos: 1, type: asks} =>
        i: {io: m._io, pos: 1, type: long(k)} =>
        i: {io: m._io, pos: 1, type: here} => "i":{"h":121}
        "#,
        |cells| found(cells[0]),
    );
}

/// The same of the stream of a field, from an instance of what it reads.
#[test]
fn a_value_is_what_an_instance_of_the_structure_first_asked_for() {
    let source = "
meta: {id: t}
seq: [{id: m, type: p, size: 3}, {id: e, type: u1}]
instances: {k: {value: m._io.pos}}
types: {p: {seq: [{id: a, type: u1}, {id: b, type: u1}], instances: {$}}}
";
    table(
        r#"
        j: {value: _root.k} => {"m":{"a":122,"b":121,"j":2},"e":119,"k":2}
        j: {pos: _root.k, size: 1} => {"m":{"a":122,"b":121,"j":"78"},"e":119,"k":2}
        # Kaitai gives 0: it is asked for at the start of `m`.
        j: {pos: 0, size: _root.k} => {"m":{"a":122,"b":121},"e":119}
        j: {pos: 0, size: _root.k}, l: {pos: _root.k, size: 1} => {"m":{"a":122,"b":121},"e":119}
        "#,
        |cells| {
            let parsers = parsers(&source.replacen('$', cells[0], 1));
            json(&parsers, &hex("7a79787761")).unwrap()
        },
    );
}
