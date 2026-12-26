//! Where the stream of a structure stands that is named by the field that
//! reads it, as `_root.p._io.pos`, from what is not that structure. The data
//! is what Kaitai's reader in Python gives.

use trame_testing::engines::read;
use trame_testing::tables::{bytes, table};

/// The parts that the descriptions of the tables share.
const PARTS: [(&str, &str); 6] = [
    ("$p", "{id: p, type: p}"),
    ("$held", "p: {seq: [{id: y, type: u1}, {id: o, type: o}]}"),
    ("$n", "{id: n, type: u1}"),
    ("$r", "{id: r, type: u1}"),
    ("$f", "{id: f, type: f}"),
    ("$q", "f: {seq: [{id: q, type: u1}]}"),
];

/// Holds what every engine reads: `fields => types => data`. The fields are
/// between two of a byte.
#[track_caller]
fn held(lines: &str) {
    table(lines, |cells| {
        let [fields, types] = cells else {
            panic!("fields and types: {cells:?}");
        };
        let mut source = format!(
            "{{meta: {{id: t}}, seq: [{{id: a, type: u1}}, {fields}, {{id: e, type: u1}}], types: {{{types}}}}}"
        );
        for (name, part) in PARTS {
            source = source.replace(name, part);
        }
        read(&source, &bytes("01 02 03 04 05 06 07 08 09 0a 0b 0c"))
    });
}

#[test]
fn that_of_a_structure_moves_with_what_is_read_in_it() {
    // `o` is in `p`: once it is read, their stream stands where `o` ended,
    // and not where it began. One with bytes of its own is passed over.
    held(
        r#"
        {id: p, type: p, size: 6} => $held, o: {seq: [$n], instances: {v: {pos: _root.p._io.pos, type: u1}}} => {"a":1,"p":{"y":2,"o":{"n":3,"v":4}},"e":8}
        {id: p, type: p, size: 6} => $held, o: {seq: [$n], instances: {v: {pos: 1, type: u1, if: _root.p._io.pos == 2}}} => {"a":1,"p":{"y":2,"o":{"n":3,"v":3}},"e":8}
        {id: p, type: p, size: 6} => $held, o: {seq: [$n], instances: {v: {pos: 1, type: u1, if: '_root.p._io.eof.to_i == 0'}}} => {"a":1,"p":{"y":2,"o":{"n":3,"v":3}},"e":8}
        {id: p, type: p, size: 6} => p: {seq: [{id: y, type: u1}, {id: m, type: m}]}, o: {seq: [$n], instances: {v: {pos: _root.p._io.pos, type: u1}}}, m: {seq: [{id: b, type: u1}, {id: o, type: o}]} => {"a":1,"p":{"y":2,"m":{"b":3,"o":{"n":4,"v":5}}},"e":8}
        {id: p, type: p, size: 6} => p: {seq: [{id: y, type: u1}, {id: o, type: o, size: 2}]}, o: {seq: [$n], instances: {v: {pos: _root.p._io.pos - 2, type: u1}}} => {"a":1,"p":{"y":2,"o":{"n":3,"v":4}},"e":8}
        {id: p, type: p, size: 6} => $held, o: {seq: [$n, {id: k, type: o, if: n == 3}], instances: {v: {pos: _root.p._io.pos, type: u1}}} => {"a":1,"p":{"y":2,"o":{"n":3,"k":{"n":4,"v":5},"v":5}},"e":8}
        {id: p, type: p, size: 6} => p: {seq: [{id: y, type: u1}], instances: {w: {io: _root._io, pos: 0, type: o}}}, o: {seq: [$n], instances: {v: {pos: _root.p._io.pos, type: u1}}} => {"a":1,"p":{"y":2,"w":{"n":1,"v":2}},"e":8}
        $p => $held, o: {seq: [$n], instances: {v: {pos: _root.p._io.pos, type: u1}}} => {"a":1,"p":{"y":2,"o":{"n":3,"v":5}},"e":4}
        {id: p, type: p, size: 6} => p: {seq: [{id: y, type: u1}, {id: h, type: h}, {id: o, type: o}]}, o: {seq: [$n], instances: {v: {pos: _root.p.h.pos, type: u1}}}, h: {seq: [{id: pos, type: u1}]} => {"a":1,"p":{"y":2,"h":{"pos":3},"o":{"n":4,"v":5}},"e":8}
        $p, {id: x, type: x, size: 5} => $held, o: {seq: [$n]}, x: {seq: [{id: k, type: k}]}, k: {seq: [$n], instances: {v: {pos: _root.x._io.pos + 1, type: u1}}} => {"a":1,"p":{"y":2,"o":{"n":3}},"x":{"k":{"n":4,"v":6}},"e":9}
        "#,
    );
}

#[test]
fn that_of_a_field_with_no_bytes_of_its_own_is_that_of_its_holder() {
    // It is asked of `f` once that is read, and no match where it was not.
    held(
        r#"
        $f, $p => $held, o: {seq: [{id: n, type: u1, if: _root.f._io.pos == 3}, $r]}, $q => {"a":1,"f":{"q":2},"p":{"y":3,"o":{"n":4,"r":5}},"e":6}
        $f, $p => $held, o: {seq: [{id: n, type: u1, if: _root.f._io.pos != 3}, $r]}, $q => {"a":1,"f":{"q":2},"p":{"y":3,"o":{"r":4}},"e":5}
        $f, {id: p, type: p, size: 4} => $held, o: {seq: [{id: n, type: u1, if: _root.f._io.pos == 2}, $r]}, $q => {"a":1,"f":{"q":2},"p":{"y":3,"o":{"r":4}},"e":7}
        $f, $p => $held, o: {seq: [{id: n, size: _root.f._io.pos - 1}, $r]}, $q => {"a":1,"f":{"q":2},"p":{"y":3,"o":{"n":"0405","r":6}},"e":7}
        $f, $p => $held, o: {seq: [{id: n, type: u1, repeat: until, repeat-until: _root.f._io.pos > 4}, $r]}, $q => {"a":1,"f":{"q":2},"p":{"y":3,"o":{"n":[4,5],"r":6}},"e":7}
        $f, $p => $held, o: {seq: [{id: n, type: u1, repeat: expr, repeat-expr: _root.f._io.pos - 1}, $r]}, $q => {"a":1,"f":{"q":2},"p":{"y":3,"o":{"n":[4,5],"r":6}},"e":7}
        $f, $p => $held, o: {seq: [{id: n, type: {switch-on: _root.f._io.pos, cases: {3: u2le, 4: u1}}}, $r]}, $q => {"a":1,"f":{"q":2},"p":{"y":3,"o":{"n":1284,"r":6}},"e":7}
        $f, $p => $held, o: {seq: [{id: n, type: u1, valid: {expr: _ >= _root.f._io.pos}}, $r]}, $q => {"a":1,"f":{"q":2},"p":{"y":3,"o":{"n":4,"r":5}},"e":6}
        $f, $p => $held, o: {seq: [{id: n, type: 'k(_root.f._io.pos)'}, $r]}, $q, k: {params: [{id: x, type: u1}], seq: [{id: t, size: x - 1}]} => {"a":1,"f":{"q":2},"p":{"y":3,"o":{"n":{"t":"0405"},"r":6}},"e":7}
        $f, $p => $held, o: {seq: [{id: n, type: u1, if: not _root.f._io.eof}, $r]}, $q => {"a":1,"f":{"q":2},"p":{"y":3,"o":{"n":4,"r":5}},"e":6}
        $f, $p => $held, o: {seq: [{id: n, type: u1, if: _parent._parent.f._io.pos == 3}, $r]}, $q => {"a":1,"f":{"q":2},"p":{"y":3,"o":{"n":4,"r":5}},"e":6}
        $p => p: {seq: [{id: y, type: f}, {id: o, type: o}]}, o: {seq: [{id: n, type: u1, if: _parent.y._io.pos == 3}, $r]}, $q => {"a":1,"p":{"y":{"q":2},"o":{"r":3}},"e":4}
        $f, $p => $held, o: {seq: [{id: n, type: u1, if: _root.f.h._io.pos == 4}, $r]}, f: {seq: [{id: q, type: u1}, {id: h, type: h}]}, h: {seq: [{id: z, type: u1}]} => {"a":1,"f":{"q":2,"h":{"z":3}},"p":{"y":4,"o":{"n":5,"r":6}},"e":7}
        {id: f, type: f, size: 3}, $p => $held, o: {seq: [{id: n, type: u1, if: _root.f.h._io.pos == 2}, $r]}, f: {seq: [{id: q, type: u1}, {id: h, type: h}]}, h: {seq: [{id: z, type: u1}]} => {"a":1,"f":{"q":2,"h":{"z":3}},"p":{"y":5,"o":{"n":6,"r":7}},"e":8}
        {id: f, type: f, if: a == 1}, $p => $held, o: {seq: [{id: n, type: u1, if: _root.f._io.pos == 3}, $r]}, $q => {"a":1,"f":{"q":2},"p":{"y":3,"o":{"n":4,"r":5}},"e":6}
        {id: f, type: f, if: a == 2}, $p => $held, o: {seq: [{id: n, type: u1, if: _root.f._io.pos == 3}, $r]}, $q => no match
        {id: f, type: f, if: a == 2}, $p => $held, o: {seq: [{id: n, type: u1, if: _root.a == 1 or _root.f._io.pos == 3}, $r]}, $q => {"a":1,"p":{"y":2,"o":{"n":3,"r":4}},"e":5}
        "#,
    );
}
