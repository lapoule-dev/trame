//! Which descriptions have files that are read element by element, and why
//! the others do not.

use trame_core::model::Library;
use trame_core::model::elements::elements;
use trame_testing::lowering::{libraries, library};
use trame_testing::tables::table;

/// Each line is a description without its `meta`, as the inside of one map,
/// and the field whose elements are read or why there is none.
#[test]
fn a_description_says_whether_its_elements_stand_alone() {
    table(
        "
        seq: [{id: a, type: u1, repeat: eos}] => a
        seq: [{id: n, type: u1}, {id: a, size: n, repeat: eos}] => a
        seq: [{id: a, type: u1}] => its first type does not end with a field that is repeated to the end or until a condition holds
        seq: [{id: a, type: u1, repeat: expr, repeat-expr: 3}] => its first type does not end with a field that is repeated to the end or until a condition holds
        seq: [{id: a, type: u1, repeat: until, repeat-until: _ == 0}] => a until
        seq: [{id: a, type: u1, repeat: until, repeat-until: _io.eof}] => a
        seq: [{id: a, type: u1, repeat: until, repeat-until: _ == 0 or _io.eof}] => a or the end
        seq: [{id: a, type: u1, repeat: until, repeat-until: _io.eof or _ == 0 or _ == 3}] => a or the end
        seq: [{id: a, type: u1, repeat: until, repeat-until: _ == 0 and not _io.eof}] => t.a: it depends on where it stands in the stream
        seq: [{id: a, type: u1, repeat: until, repeat-until: _io.pos == 4 or _io.eof}] => t.a: it depends on where it stands in the stream
        seq: [{id: a, type: u1, repeat: until, repeat-until: _index == 4}] => t.a: it depends on the other elements
        seq: [{id: a, type: u1, repeat: until, repeat-until: a.size == 4}] => t.a: it depends on the other elements
        seq: [{id: n, type: u1}, {id: a, type: u1, repeat: until, repeat-until: _ == n}] => a until
        seq: [{id: n, type: u1}, {id: a, type: u1, repeat: until, repeat-until: _ == n, valid: {expr: _ > a.size}}] => t.a: it depends on the other elements
        seq: [{id: a, type: u1, repeat: until, repeat-until: _ == 0}, {id: b, size: 0}] => its first type does not end with a field that is repeated to the end or until a condition holds
        seq: [{id: a, type: u1, repeat: eos}, {id: b, size: 0}] => its first type does not end with a field that is repeated to the end or until a condition holds
        seq: [{type: u1, repeat: eos}] => its first type does not end with a field that is repeated to the end or until a condition holds
        seq: [{id: a, size-eos: true, repeat: eos}] => t.a: it depends on where the stream ends
        seq: [{id: a, type: strz, repeat: eos}] => a
        seq: [{id: a, type: strz, eos-error: false, repeat: eos}] => t.a: it depends on where the stream ends
        seq: [{id: a, type: str, size: 4, terminator: 0, eos-error: false, repeat: eos}] => a
        seq: [{id: a, size: _io.size / 2, repeat: eos}] => t.a: it depends on where it stands in the stream
        seq: [{id: a, size: _index + 1, repeat: eos}] => t.a: it depends on the other elements
        seq: [{id: n, size: _io.size / 2}, {id: a, type: u1, repeat: eos}] => t.n: it depends on where it stands in the stream
        seq: [{id: a, type: t, repeat: eos}], types: {t: {seq: [{id: b, size-eos: true}]}} => t::t.b: it depends on where the stream ends
        seq: [{id: a, type: t, size: 4, repeat: eos}], types: {t: {seq: [{id: b, size-eos: true}]}} => a
        seq: [{id: a, type: t, repeat: eos}], types: {t: {seq: [{id: b, type: u1, repeat: eos}]}} => t::t.b: it depends on where the stream ends
        seq: [{id: a, type: t, repeat: eos}], types: {t: {seq: [{id: b, type: u1, repeat: until, repeat-until: _io.eof}]}} => t::t.b: it depends on where it stands in the stream
        seq: [{id: a, type: t, repeat: eos}], types: {t: {seq: [{id: b, type: u1, repeat: until, repeat-until: _ == 0}]}} => a
        seq: [{id: a, type: t, size: 4, repeat: eos}], types: {t: {seq: [{id: b, size: _io.size - 1}]}} => a
        seq: [{id: a, type: t, size: 4, repeat: eos}], types: {t: {seq: [{id: b, size: _root._io.size - 1}]}} => t::t.b: it depends on where it stands in the stream
        seq: [{id: a, type: t, size: 4, repeat: eos}], types: {t: {seq: [{id: b, size: '_root.a[0].b.size'}]}} => t::t.b: it depends on the other elements
        seq: [{id: a, type: t, size: 4, repeat: eos}], types: {t: {seq: [{id: b, size: _parent.a.size}]}} => t::t.b: it depends on the other elements
        seq: [{id: a, type: t, repeat: eos}], types: {t: {seq: [{id: a, type: u1}, {id: b, size: a}]}} => a
        seq: [{id: a, type: t, repeat: eos}], types: {t: {seq: [{id: b, type: u1}], instances: {c: {pos: 0, type: u1}}}} => t::t.c: it depends on where it stands in the stream
        seq: [{id: a, type: t, size: 4, repeat: eos}], types: {t: {seq: [{id: b, type: u1}], instances: {c: {pos: 0, type: u1}}}} => a
        seq: [{id: a, type: t, size: 4, repeat: eos}], types: {t: {instances: {c: {io: _root._io, pos: 0, type: u1}}}} => t::t.c: it depends on where it stands in the stream
        seq: [{id: a, type: t, repeat: eos}], instances: {n: {value: a.size}}, types: {t: {seq: [{id: b, type: u1}]}} => a
        seq: [{id: a, type: t, repeat: eos}], instances: {n: {value: a.size}, m: {value: n + 1}}, types: {t: {seq: [{id: b, size: _root.m}]}} => t::t.b: it depends on the other elements
        seq: [{id: h, type: u1}, {id: a, type: t, repeat: eos}], instances: {n: {value: h + 1}}, types: {t: {seq: [{id: b, size: _root.n}]}} => a
        seq: [{id: a, type: u1, repeat: eos}], instances: {n: {pos: 0, type: u1}} => t.n: it depends on where it stands in the stream
        seq: [{id: a, type: b4, repeat: eos}] => t.a: it may end within a byte, where the next one starts
        seq: [{id: a, type: t, repeat: eos}], types: {t: {seq: [{id: b, type: b4}, {id: c, type: b4}]}} => a
        seq: [{id: a, type: t, repeat: eos}], types: {t: {seq: [{id: b, type: b4}, {id: c, type: b3}]}} => t.a: it may end within a byte, where the next one starts
        seq: [{id: a, type: t, repeat: eos}], types: {t: {seq: [{id: b, type: b3}, {id: c, type: u}]}, u: {seq: [{id: d, type: b5}]}} => t.a: it may end within a byte, where the next one starts
        seq: [{id: a, type: t, repeat: eos}], types: {t: {seq: [{id: b, type: b3}, {id: c, type: u1, if: b == 1}]}} => t.a: it may end within a byte, where the next one starts
        seq: [{id: a, type: t, repeat: eos}], types: {t: {seq: [{id: b, type: b3}, {id: c, type: u1}]}} => a
        seq: [{id: h, type: b3}, {id: a, type: u1, repeat: eos}] => t.a: it may end within a byte, where the next one starts
        seq: [{id: h, type: u1}, {id: a, type: {switch-on: h, cases: {1: t, 2: u2}}, repeat: eos}], types: {t: {seq: [{id: b, type: u1}, {id: c, type: t, if: b == 1}]}} => a
        seq: [{id: a, type: t(_index), repeat: eos}], types: {t: {params: [{id: n, type: u1}], seq: [{id: b, size: n}]}} => t.a: it depends on the other elements
        seq: [{id: a, type: t(_io), repeat: eos}], types: {t: {params: [{id: s, type: io}], seq: [{id: b, type: u1}]}} => t.a: it depends on where it stands in the stream
        ",
        |cells| {
            let [part] = cells else {
                panic!("so many cells: {cells:?}");
            };
            told(&library(&format!(
                "{{meta: {{id: t, endian: be, encoding: ASCII}}, {part}}}"
            )))
        },
    );
}

fn told(library: &Library) -> String {
    match elements(library) {
        Ok(found) => match (found.last, found.is_to_end) {
            (None, true) => found.field,
            (Some(_), true) => format!("{} or the end", found.field),
            (Some(_), false) => format!("{} until", found.field),
            (None, false) => panic!("{}: it never ends", found.field),
        },
        Err(why) => why.to_string(),
    }
}

/// The types of a description that another imports look at the stream of its
/// first type: one of an element when that is read in a window each time.
#[test]
fn the_first_type_of_another_description_may_have_its_own_stream() {
    let other = "{meta: {id: o}, seq: [{id: b, type: u, size: 1}], types: {u: {seq: [{id: c, type: u1}], \
                 instances: {p: {io: _root._io, pos: 0, type: u1}}}}}";
    table(
        "
        seq: [{id: a, type: o, size: 2, repeat: eos}] => a
        seq: [{id: a, type: o, repeat: eos}] => o::u.p: it depends on where it stands in the stream
        seq: [{id: h, type: o}, {id: a, type: o, size: 2, repeat: eos}] => o::u.p: it depends on where it stands in the stream
        seq: [{id: h, type: o, size: 2}, {id: a, type: t, repeat: eos}], types: {t: {seq: [{id: d, type: o}]}} => o::u.p: it depends on where it stands in the stream
        ",
        |cells| {
            let first = format!("{{meta: {{id: t, imports: [o]}}, {}}}", cells[0]);
            told(&libraries(&[&first, other], &[&[1], &[]]))
        },
    );
}
