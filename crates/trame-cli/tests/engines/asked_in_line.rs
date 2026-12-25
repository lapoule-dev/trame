//! Instances with no position that a field of the sequence may ask for: the
//! run reads each where the first field that does stands, and that goes on
//! after it. The values are those of Kaitai's reader in Python.

use trame_testing::engines::reads;

#[test]
fn a_field_goes_on_after_what_it_asks_for() {
    // Once it is read it stays so, and what nothing asked for comes after.
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: z, type: u1, if: 'n == 2 ? w == 3 : u == 4'}, {id: y, type: u1}], instances: {u: {type: u1}, w: {type: u1}} => 02 03 04 05 06 07 08 => {"n":2,"z":4,"y":5,"u":6,"w":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: 'n == 3 ? w == 3 : u == 3'}, {id: y, type: u1}], instances: {u: {type: u1}, w: {type: u1}} => 02 03 04 05 06 07 08 => {"n":2,"z":4,"y":5,"u":3,"w":6}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: 'n == 2 and w == 1 or u == 4'}, {id: y, type: u1}], instances: {u: {type: u1}, w: {type: u1}} => 02 03 04 05 06 07 08 => {"n":2,"z":5,"y":6,"u":4,"w":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: '(n == 2 ? w : 0) + u == 7'}, {id: y, type: u1}], instances: {u: {type: u1}, w: {type: u1}} => 02 03 04 05 06 07 08 => {"n":2,"z":5,"y":6,"u":4,"w":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 1 and w == 3}, {id: y, type: u1, if: w == 3}, {id: q, type: u1, if: w == 3}], instances: {w: {type: u1}} => 02 03 03 05 06 07 08 => {"n":2,"y":3,"q":5,"w":3}
        seq: [{id: n, type: u1}, {id: z, size: w, if: n == 1}, {id: y, type: u1}], instances: {w: {type: u1}} => 01 02 04 05 06 07 08 => {"n":1,"z":"0405","y":6,"w":2}
        => 02 02 04 05 06 07 08 => {"n":2,"y":2,"w":4}
        seq: [{id: n, type: u1}, {id: z, type: u1, repeat: expr, repeat-expr: w, if: n == 1}, {id: y, type: u1}], instances: {w: {type: u1}} => 01 02 04 05 06 07 08 => {"n":1,"z":[4,5],"y":6,"w":2}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 1 and v == 4}], instances: {v: {value: w + 1}, w: {type: u1}} => 01 03 04 05 06 07 08 => {"n":1,"z":4,"v":4,"w":3}
        => 02 03 04 05 06 07 08 => {"n":2,"v":4,"w":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n < 3 and w == 3}, {id: y, type: u1, if: n == 1 and w == 3}], instances: {w: {type: u1, if: n == 1}, u: {type: u1}} => 01 03 04 05 06 07 08 => {"n":1,"z":4,"y":5,"w":3,"u":6}
        => 02 03 04 05 06 07 08 => {"n":2,"u":3}
        "#,
    );
}

#[test]
fn where_the_stream_stands_is_said_in_the_order_it_is_worked_out() {
    // Said before it is asked for, and after.
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: z, type: u1, if: w + _io.pos == 5}], instances: {w: {type: u1}} => 02 03 04 05 06 07 08 => {"n":2,"z":4,"w":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: _io.pos + w == 4}], instances: {w: {type: u1}} => 02 03 04 05 06 07 08 => {"n":2,"z":4,"w":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: w + _io.pos + w == 8}, {id: y, type: u1, if: _io.pos == 3}], instances: {w: {type: u1}} => 02 03 04 05 06 07 08 => {"n":2,"z":4,"y":5,"w":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: '_io.pos * 10 + w + _io.pos == 15'}], instances: {w: {type: u1}} => 02 03 04 05 06 07 08 => {"n":2,"z":4,"w":3}
        seq: [{id: n, type: u1, if: _io.eof or w == 1}], instances: {w: {type: u1}} => 01 02 03 => {"n":2,"w":1}
        seq: [{id: n, type: u1, if: _io.eof == (w == 9)}], instances: {w: {type: u1}} => 01 => no match
        seq: [{id: n, type: u1, if: w == 1 and _io.eof}, {id: m, type: u1}], instances: {w: {type: u1}} => 01 03 => {"m":3,"w":1}
        "#,
    );
}

#[test]
fn the_first_element_asks_for_it() {
    // Before the first element, where there is one.
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: a, size: w, repeat: expr, repeat-expr: n}], instances: {w: {type: u1}} => 03 02 01 02 03 04 05 06 07 08 09 => {"n":3,"a":["0102","0304","0506"],"w":2}
        => 00 01 01 01 01 => {"n":0,"a":[],"w":1}
        seq: [{id: n, type: u1}, {id: a, type: p(w), repeat: expr, repeat-expr: n}], instances: {w: {type: u1}}, types: {p: {params: [{id: h, type: u4}], seq: [{id: b, size: h}]}} => 02 02 01 02 03 04 05 06 07 08 09 => {"n":2,"a":[{"b":"0102"},{"b":"0304"}],"w":2}
        seq: [{id: n, type: u1}, {id: a, size: w, repeat: expr, repeat-expr: n, if: n != 1 or w == 1}, {id: b, type: u1}], instances: {w: {type: u1}, u: {type: u1}} => 02 02 01 02 03 04 05 06 07 08 09 => {"n":2,"a":["0102","0304"],"b":5,"w":2,"u":6}
        seq: [{id: n, type: u1}, {id: a, size: w, repeat: eos}], instances: {w: {type: u1}} => 02 02 01 02 03 => no match
        seq: [{id: n, type: u1}, {id: a, size: w, repeat: until, repeat-until: _index == 1}], instances: {w: {type: u1}} => 02 02 01 02 03 04 05 => {"n":2,"a":["0102","0304"],"w":2}
        "#,
    );
}

#[test]
fn what_is_left_starts_where_the_sequence_or_the_last_one_ended() {
    // Some of them were read by then, and others not.
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 1 and w == 2}], instances: {y: {pos: _io.pos, type: u1}, w: {type: u1}, u: {type: u1}, x: {pos: _io.pos, type: u1}} => 01 02 04 05 06 07 08 => {"n":1,"z":4,"y":5,"w":2,"u":5,"x":6}
        => 02 02 04 05 06 07 08 => {"n":2,"y":2,"w":2,"u":4,"x":5}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: w == 1 or x == 1}], instances: {y: {pos: _io.pos, type: u1}, w: {type: u1}, x: {type: u1}, a: {pos: _io.pos, type: u1}} => 00 01 03 05 06 07 08 => {"n":0,"z":3,"y":5,"w":1,"x":5,"a":6}
        => 00 02 01 05 06 07 08 => {"n":0,"z":5,"y":6,"w":2,"x":1,"a":6}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: w == 1 or x == 1}], instances: {y: {pos: x + _io.pos, type: u1}, w: {type: u1}, x: {type: u1}, a: {pos: _io.pos, type: u1}} => 00 01 03 01 05 06 07 08 => {"n":0,"z":3,"y":6,"w":1,"x":1,"a":1}
        => 00 02 01 05 06 07 08 => {"n":0,"z":5,"y":7,"w":2,"x":1,"a":6}
        "#,
    );
}

#[test]
fn what_starts_after_one_that_was_read_starts_where_that_would() {
    // One that was read by then left the stream where it would have started.
    reads(
        r#"
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 1 and u == 2}, {id: q, type: u1, if: w == 3}], instances: {u: {type: u1}, w: {type: u1}, y: {pos: _io.pos, type: u1}} => 00 03 01 02 03 04 => {"n":0,"q":1,"u":2,"w":3,"y":3}
        => 01 02 03 03 02 03 04 => {"n":1,"z":3,"q":2,"u":2,"w":3,"y":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 1 and u == 2}, {id: q, type: u1, if: w == 3}], instances: {u: {type: u1}, w: {type: u1}, x: {type: u1, if: _io.pos == 4}} => 00 03 01 02 03 04 => {"n":0,"q":1,"u":2,"w":3,"x":3}
        seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 1 and v == 4}, {id: q, type: u1, if: v == 4}], instances: {y: {pos: _io.pos, type: u1}, v: {value: w + 1}, w: {type: u1}} => 01 03 01 02 03 04 => {"n":1,"z":1,"q":2,"y":3,"v":4,"w":3}
        => 00 03 01 02 03 04 => {"n":0,"q":1,"y":2,"v":4,"w":3}
        "#,
    );
}

#[test]
fn the_condition_of_what_is_computed_asks_first() {
    // What the condition of a computed instance asks for is read, or keeps
    // where the stream was, from where the value is first asked for.
    reads(
        r#"
        seq: [{id: z, type: u1}, {id: d, type: u1, if: v == 0}, {id: a, type: u1}], instances: {w: {type: l}, v: {value: '1 + 1', if: w.s != 3}}, types: {l: {seq: [{id: s, type: u1}]}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"w":{"s":5},"v":2}
        seq: [{id: z, size: 1}, {id: a, type: u1, if: v == z}, {id: b, type: u1}], instances: {w: {type: u1}, v: {value: z, if: w > 0}} => 01 05 02 02 02 04 02 00 => {"z":"01","a":2,"b":2,"w":5,"v":"01"}
        seq: [{id: z, type: u1, repeat: expr, repeat-expr: 2}, {id: a, type: u1, if: 'v[0] == 1'}, {id: b, type: u1}], instances: {w: {type: u1}, v: {value: z, if: w > 0}} => 01 05 02 02 02 04 02 00 => {"z":[1,5],"a":2,"b":2,"w":2,"v":[1,5]}
        seq: [{id: z, type: str, size: 1, encoding: ASCII}, {id: a, type: u1, if: "v.length == 1"}, {id: b, type: u1}], instances: {w: {type: u1}, v: {value: z, if: w > 0}} => 41 05 02 02 02 04 02 00 => {"z":"A","a":2,"b":2,"w":5,"v":"A"}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: 'k == 2'}, {id: b, type: u1}], instances: {w: {type: u1}, k: {value: 'v ? 2 : 3'}, v: {value: 'z == 1', if: w > 0}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":2,"b":2,"w":5,"k":2,"v":true}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: v == 1}, {id: b, type: u1, if: q == 1}, {id: c, type: u1}], instances: {q: {value: _io.pos}, v: {value: 1, if: q > 0}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":5,"b":2,"c":2,"q":1,"v":1}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: v == 1}, {id: b, type: u1, if: q == 5}, {id: c, type: u1}], instances: {q: {pos: _io.pos, type: u1}, v: {value: 1, if: q > 0}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":5,"b":2,"c":2,"q":5,"v":1}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: v == 1}, {id: b, type: u1}, {id: c, type: u1}], instances: {q: {value: _io.pos}, y: {pos: q, type: u1}, v: {value: 1, if: q > 0}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":5,"b":2,"c":2,"q":1,"y":5,"v":1}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: v == 1}, {id: b, type: u1}, {id: c, type: u1}], instances: {y: {pos: _io.pos, type: u1}, v: {value: 1, if: y.to_s == '5'}} => 01 05 02 02 02 04 02 00 => {"z":1,"a":5,"b":2,"c":2,"y":5,"v":1}
        seq: [{id: z, type: u1}, {id: n, type: p}, {id: a, type: u1, if: v == 1}, {id: b, type: u1}], instances: {v: {value: 1, if: n.y > 0}}, types: {p: {instances: {y: {pos: _io.pos, type: u1}}}} => 01 05 02 02 02 04 02 00 => {"z":1,"n":{"y":5},"a":5,"b":2,"v":1}
        "#,
    );
}

#[test]
fn bits_are_read_beside_one_that_the_run_reads() {
    // Whether it was read before the bits that end the sequence or after.
    reads(
        r#"
        seq: [{id: z, type: u1}, {id: a, type: u1, if: z == 1 and u == 5}, {id: c, type: b3}], instances: {u: {type: u1}, x: {type: u1}} => 01 05 02 44 05 01 02 00 04 00 02 01 00 02 02 04 02 => {"z":1,"a":2,"c":2,"u":5,"x":5}
        => 02 05 02 44 05 01 02 00 04 00 02 01 00 02 02 04 02 => {"z":2,"c":0,"u":2,"x":68}
        seq: [{id: z, type: u1}, {id: a, type: u1, if: z == 1 and u == 5}, {id: c, type: b8}], instances: {u: {type: u1}, x: {type: b5}} => 01 05 02 44 05 01 02 00 04 00 02 01 00 02 02 04 02 => {"z":1,"a":2,"c":68,"u":5,"x":0}
        => 02 05 02 44 05 01 02 00 04 00 02 01 00 02 02 04 02 => {"z":2,"c":5,"u":2,"x":8}
        "#,
    );
}
