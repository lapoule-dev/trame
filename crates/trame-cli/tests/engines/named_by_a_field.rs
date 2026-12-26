//! Where the stream of a structure stands that is named by the field that
//! reads it, as `_root.p._io.pos`, from what is not that structure. The data
//! is what Kaitai's reader in Python gives.

use trame_testing::engines::read;
use trame_testing::tables::{bytes, table};

/// The parts that the descriptions of the tables share.
const PARTS: [(&str, &str); 3] = [
    ("$p", "{id: p, type: p}"),
    ("$held", "p: {seq: [{id: y, type: u1}, {id: o, type: o}]}"),
    ("$n", "{id: n, type: u1}"),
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
