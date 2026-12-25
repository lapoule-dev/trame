//! What is named before it is read, where a file need not reach it: Kaitai
//! stops at a file that does, and so there is no match.
//!
//! The data is what the compiler of Kaitai and its Python runtime give for
//! the same descriptions and bytes, but for the parameters, which the data
//! does not have.

use trame_testing::engines::reads;

#[test]
fn what_is_not_read_yet_is_no_match_where_it_is_reached() {
    reads(
        r#"
        seq: [{id: x, type: p}, {id: y, type: u1, if: 'x.a > 100 or m == 2'}, {id: m, type: u1}], types: {p: {seq: [{id: a, type: u1}]}}
            => 7a 02 03 => {"x":{"a":122},"y":2,"m":3}
        => 07 02 03 => no match
        seq: [{id: x, type: p}, {id: y, type: u1, if: x.v == 122}, {id: m, type: u1}, {id: z, type: u1, if: x.w == 120}], types: {p: {seq: [{id: a, type: u1}], instances: {v: {value: 'a > 100 ? a : _root.m'}, w: {value: _root.m}}}}
            => 7a 79 78 77 => {"x":{"a":122,"v":122,"w":120},"y":121,"m":120,"z":119}
        => 07 79 78 77 => no match
        seq: [{id: x, type: p}, {id: y, type: u1, if: x.v == 2}, {id: l, type: u1, repeat: expr, repeat-expr: 2}, {id: s, type: str, size: 1, encoding: ASCII}], types: {p: {seq: [{id: a, type: u1}], instances: {v: {value: 'a < 9 ? 2 : a < 19 ? _root.l[0] : a < 29 ? _root.l.size : _root.s.to_i'}}}}
            => 07 02 03 04 35 => {"x":{"a":7,"v":2},"y":2,"l":[3,4],"s":"5"}
        => 0a 02 03 04 35 => no match
        => 14 02 03 04 35 => no match
        => 1e 02 03 04 35 => no match
        seq: [{id: a, type: u1}, {id: y, type: u1, repeat: until, repeat-until: 'y.size == a or l[0] == 3'}, {id: l, type: u1, repeat: expr, repeat-expr: 2}]
            => 01 02 03 04 05 => {"a":1,"y":[2],"l":[3,4]}
        => 02 02 03 04 05 => no match
        seq: [{id: a, type: u1}, {id: y, size: 'a == 1 ? 1 : j'}, {id: m, type: u1}], instances: {j: {value: 'a == 2 ? 2 : m'}}
            => 01 02 03 => {"a":1,"y":"02","m":3,"j":3}
        => 02 02 03 04 => {"a":2,"y":"0203","m":4,"j":2}
        => 03 02 03 04 => no match
        seq: [{id: a, type: u1}, {id: y, type: 'q(a == 1 ? 1 : m)'}, {id: m, type: u1}], types: {q: {params: [{id: g, type: u1}], seq: [{id: b, type: u1, if: g == 1}]}}
            => 01 02 03 => {"a":1,"y":{"b":2},"m":3}
        => 02 02 03 => no match
        seq: [{id: a, type: u1}, {id: z, type: u1, if: 'a == 3 and x.v == 5'}, {id: x, type: p}, {id: m, type: u1}], types: {p: {seq: [{id: b, type: u1}], instances: {v: {value: '_root.a > 9 ? _root.m : 5'}}}}
            => 01 02 03 => {"a":1,"x":{"b":2,"v":5},"m":3}
        => 03 02 03 04 => no match
        seq: [{id: a, type: u1}, {id: z, type: u1, if: 'a == 3 and j == 5'}, {id: x, type: p}, {id: m, type: u1}, {id: t, type: u1, if: j == 5}], instances: {j: {value: x.v}}, types: {p: {seq: [{id: b, type: u1}], instances: {v: {value: '_root.a > 9 ? _root.m : 5'}}}}
            => 01 02 03 04 => {"a":1,"x":{"b":2,"v":5},"m":3,"t":4,"j":5}
        => 03 02 03 04 => no match
        "#,
    );
}
