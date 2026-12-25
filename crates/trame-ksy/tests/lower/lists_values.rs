//! Floats, lists of numbers, choices and computed cases, lowered: what a
//! description says with them, read by the reference engine. What each
//! gives was worked out by hand from the bytes. A float of four bytes is
//! written as they are: `0000c03f` is 1.5.

use trame_testing::lowering::{
    each, found, lowered, read, reads, refused, refuses, shows, whether,
};

/// Such a number of floats, and a field under a condition.
const FLOATS: &str = "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: a, type: f4, repeat: expr, repeat-expr: n}, {id: same, size: 0, if: '$'}]
";

#[test]
fn an_array_of_floats_has_a_least_and_a_greatest() {
    whether(
        FLOATS,
        "04 0000c03f 000010c0 00000041 00004040",
        "
        a.max == 8 => true
        a.max > 8 => false
        a.min == -2.25 => true
        a.max - a.min == 10.25 => true
        a.max.to_i == 8 and a.min.to_i == -2 => true
        a.first == 1.5 and a.last == 3 => true
        a[n - 2] == a.max => true
        ",
    );
    // What is not a number has no place among others, wherever it is, and
    // stops nothing where it is not asked for. The two of one element are
    // that element, whatever it is, and an array of none has neither.
    whether(
        FLOATS,
        "03 0000c07f 0000803f 00000040 | 03 0000803f 0000c07f 00000040 | 03 0000803f 00000040 0000c07f | 01 0000c07f | 01 00000040 | 00",
        "
        a.max > 0 => - - - false true -
        a.min > 0 => - - - false true -
        a.max == a.max => - - - false true -
        n == 2 and a.max > 0 => false false false false false false
        ",
    );
    // Infinities have their place, and the two zeros one.
    whether(
        FLOATS,
        "03 0000807f 0000803f 000080ff | 02 00000080 00000000",
        "
        a.max > 1.0e300 and a.min < -1.0e300 => true false
        a.max == 0 and a.min == 0 => false true
        ",
    );
    // The greatest so far, asked while the array is read, and by a structure
    // that reads it for another: 1, 3.5 and 4.
    let until = "
meta: {id: t, endian: le}
seq: [{id: s, type: part}, {id: same, size: 0, if: '$'}]
types: {part: {seq: [{id: a, type: f8, repeat: until, repeat-until: 'a.max >= 4'}]}}
";
    whether(
        until,
        "00*6 f03f 00*6 0c40 00*6 1040",
        "s.a.size == 3 and s.a.max == 4 => true\ns.a.min + s.a.max == 5 => true\ns.a.max == 3.5 => false",
    );
}

#[test]
fn a_list_of_floats_written_out_is_asked_as_any_list() {
    let source = "
meta: {id: t, endian: le}
seq: [{id: n, type: s1}, {id: f, type: f4}, {id: same, size: 0, if: '$'}]
instances: {l: {value: '[f, 0.5, n]'}}
";
    whether(
        source,
        "03 0000c03f",
        "
        [1.5, 2.5].max == 2.5 => true
        [1.5, 2.5].first == 1.5 => true
        [1.5, 2.5][1] == 2.5 => true
        [1.5, 2.5][n - 2] == 2.5 => true
        [1.5, 2.5][n] == 2.5 => -
        [1.5, 2.5][2] == 2.5 => -
        [1.5, 2.5][-1] == 2.5 => -
        [f, 2.5].size == 2 => true
        # An integer beside a float is a float.
        [f, 0.5, n].max / 2 == 1.5 => true
        [f, 0.5, n].last / 2 == 1.5 => true
        [3, f][n - 3] / 2 == 1.5 => true
        [3, f].first / 2 == 1.5 => true
        [3, f].min / 2 == 0.75 => true
        [2, 1.5].max / 4 == 0.5 => true
        [f, 0.5, n].max.to_i == 3 => true
        # By a name.
        l.max == 3 and l.min == 0.5 => true
        l[n - 3] == f and l.last == n => true
        ",
    );
    // The first float is no number, and then 1.5 with 6, 1, 3 and 0. The
    // list is built before it is asked.
    whether(
        source,
        "01 0000c07f | 06 0000c03f | 01 0000c03f | 03 0000c03f | 00 0000c03f",
        "
        [f, 0.5].max == 1.5 => - true true true true
        [0.5, f].min == 0.5 => - true true true true
        [f].max == f => false true true true true
        [0.5, f][0] == 0.5 => true true true true true
        n == 6 and [0.5, f].min == 0.5 => false true false false false
        [f, 6 / n].first == f => false true true true -
        [f, 6 / n].size == 2 => true true true true -
        [f, 6 / n][n - n] == f => false true true true -
        [f, [1, 2, 3][n]].size == 2 => true - true - true
        [f, [1, 2, 3][n]].first == f => false - true - true
        ",
    );
    // Where an integer is wanted, one of floats is refused as any float.
    refuses(
        &FLOATS.replace("size: 0, if: '$'", "size: '$'"),
        "
        a.max => t/same: expr/a float where an integer is wanted
        [1.5, n].max => t/same: expr/a float where an integer is wanted
        [1.5, n][0] => t/same: expr/a float where an integer is wanted
        [1.5, n].first => t/same: expr/a float where an integer is wanted
        ",
    );
}

/// Holds what a field `z` that is chosen by its type is for each input: a
/// `u1` is 1, a `u2` 513, a `u4` 67305985, and `none` is one that is not
/// read.
#[track_caller]
fn chooses(source: &str, inputs: &str, lines: &str) {
    let inputs: Vec<String> = inputs
        .split('|')
        .map(|head| format!("{head} 01020304"))
        .collect();
    each(source, &inputs.join("|"), lines, |lowered, input| {
        let data = found(lowered, input);
        let z = data
            .split_once("\"z\":")
            .map(|(_, rest)| rest.split([',', '}']).next().unwrap());
        z.unwrap_or(if data == "no match" { "-" } else { "none" })
            .to_string()
    });
}

#[test]
fn a_choice_made_on_a_float_compares_floats() {
    // On 1.5, 2, -0.5, the two zeros, which are one number, then 2.5, what
    // is no number and one that is infinite, and the float beside 0.1.
    chooses(
        "
meta: {id: t, endian: le}
seq: [{id: f, type: f4}, {id: z, type: {switch-on: f, cases: {$}}}]
",
        "0000c03f | 00000040 | 000000bf | 00000000 | 00000080 | 00002040 | 0000c07f | 0000807f | cdcccc3d",
        "
        1.5: u1, 2: u2, -0.5: u4, 0: s1 => 1 513 67305985 1 1 none none none none
        -0.0: u2, 0.1: u4 => none none none 513 513 none none none none
        _: u1, 1.5: u2 => 513 1 1 1 1 1 1 1 1
        ",
    );
    // A case that is a float makes the choice one of floats.
    chooses(
        "{meta: {id: t, endian: le}, seq: [{id: n, type: u1}, {id: z, type: {switch-on: n, cases: {$}}}]}",
        "02 | 01",
        "
        1.5: u1, 2.0: u2 => 513 none
        1.5: u1, n / 1.0: u2 => 513 513
        n - 0.5: u1, n: u2 => 513 513
        ",
    );
}

#[test]
fn a_case_may_be_worked_out() {
    // The one that is the same first, the default last wherever it is
    // written, and with none nothing. Kaitai compares with a case only once
    // those before it were not the one: what cannot be worked out is no
    // match, where it is.
    let source = "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: a, type: u1}, {id: b, type: u1}, {id: z, type: {switch-on: ON, cases: {$}}}]
instances: {one: {value: a + 1}, two: {value: b * 2}}
";
    chooses(
        &source.replace("ON", "n"),
        "05 05 06 | 05 06 05 | 05 06 07 | 05 05 05 | 05 04 00 | 08 04 04 | 03 04 02 | 05 05 00 | 08 05 02",
        "
        a: u1, b: u2, _: u4 => 1 513 67305985 1 67305985 67305985 67305985 1 67305985
        _: u4, b: u2 => 67305985 513 67305985 513 67305985 67305985 67305985 67305985 67305985
        a: u1, b: u2 => 1 513 none 1 none none none 1 none
        one: u1, two: u2, 3: u4 => none none none none 1 513 67305985 none none
        a: u1, 10 / b: u2, 3: u4 => 1 none none 1 - none 67305985 1 none
        3: u4, 10 / b: u2 => none none none none - none 67305985 - none
        a: u1, '[7, 8][b]': u2, _: u4 => 1 - - 1 67305985 - - 1 -
        ",
    );
    chooses(
        &source.replace("ON", "n - 1"),
        "04 02 01",
        "a + b: u1, a: u2 => 1",
    );
    chooses(
        &source.replace("ON", "n < 7"),
        "05 01 01 | 05 01 02 | 09 01 02 | 09 01 01",
        "a == b: u1, n == 5: u2 => 1 513 1 513",
    );
    // An enum, or a number without a sign: the same 64 bits, and not the
    // same number.
    chooses(
        "
meta: {id: t, endian: le}
seq: [{id: k, type: u1, enum: kind}, {id: l, type: u1, enum: kind}, {id: z, type: {switch-on: k, cases: {$}}}]
enums: {kind: {1: one, 2: two}}
",
        "0101 | 0201 | 0202 | 0301",
        "l: u1, 'kind::two': u2, _: u4 => 1 513 1 67305985",
    );
    chooses(
        "{meta: {id: t, endian: le}, seq: [{id: w, type: u8}, {id: v, type: s8}, {id: z, type: {switch-on: w, cases: {$}}}]}",
        "ff*16 | 07 00*7 07 00*7",
        "
        v: u1, _: u2 => 513 1
        w - 0: u1, _: u2 => 1 1
        v: u1, 0xffffffffffffffff: u2, _: u4 => 513 1
        ",
    );
}

#[test]
fn what_a_computed_case_chooses_may_be_an_order_elements_or_bits() {
    // The order of the bytes: `n`, `f`, and two bytes.
    each(
        "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: f, type: f4}, {id: s, type: sub}]
types: {sub: {meta: {endian: {switch-on: $}}, seq: [{id: v, type: u2}]}}
",
        "03 00004040 0102 | 02 00004040 0102 | 00 0000c03f 0102 | 00 00000040 0102",
        "
        _root.n, cases: {'_root.f.to_i': le, _: be} => 513 258 258 258
        _root.f, cases: {1.5: le, _: be} => 258 258 513 258
        ",
        |lowered, input| {
            found(lowered, input)
                .split("\"v\":")
                .last()
                .unwrap()
                .trim_end_matches('}')
                .to_string()
        },
    );
    // Each element of a repeated field chooses, and what each compares with
    // may change from one to the next.
    reads(
        "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: z, type: {switch-on: n, cases: {'_index': u2, 'n + 1': u4, _: u1}}, repeat: expr, repeat-expr: 3}]
",
        r#"01 09 0102 08 => {"n":1,"z":[9,513,8]}"#,
    );
    // A choice with bit fields is made once for all the elements.
    let bits = "
meta: {id: t, endian: le, bit-endian: be}
seq: [{id: n, type: u1}, {id: f, type: f4}, {id: z, type: {switch-on: $, cases: {'n * 2': b4, 1.5: b12, _: u1}}, repeat: expr, repeat-expr: 2}]
";
    each(
        bits,
        "01 00000040 123456 | 01 0000c03f 123456 | 01 0000803f 123456 | 00 0000803f 123456",
        "f => 1,2 291,1110 18,52 18,52\nn => 18,52 18,52 18,52 1,2",
        |lowered, input| {
            found(lowered, input)
                .split_once("\"z\":[")
                .unwrap()
                .1
                .trim_end_matches("]}")
                .to_string()
        },
    );
}

#[test]
fn a_number_of_a_choice_is_read_as_if_its_field_had_no_size() {
    // It is read from the stream of the field, whatever the field says of
    // its bytes: Kaitai looks at neither. A structure and what no case names
    // have the size.
    reads(
        "
meta: {id: t, endian: le, bit-endian: be}
seq: [{id: n, type: u1}, {id: z, $, type: {switch-on: n, cases: {1: u1, 2: s2, 3: b4, 4: u4, 5: pair}}}, {id: after, type: u1}]
types: {pair: {seq: [{id: a, type: u1}]}}
",
        r#"
        size: 3 => 01 07 08 => {"n":1,"z":7,"after":8}
        => 02 ffff 08 => {"n":2,"z":-1,"after":8}
        => 03 7f 08 => {"n":3,"z":7,"after":8}
        => 05 070101 08 => {"n":5,"z":{"a":7},"after":8}
        => 06 070101 08 => {"n":6,"z":"070101","after":8}
        # More bytes than the size says, or a size that is no number.
        size: 1 => 04 01000000 08 => {"n":4,"z":1,"after":8}
        size: 9 => 04 01000000 08 => {"n":4,"z":1,"after":8}
        size-eos: true => 04 01000000 08 => {"n":4,"z":1,"after":8}
        size: 6 / (n - 4) => 04 01000000 08 => {"n":4,"z":1,"after":8}
        size: 6 / (n - 5) => 05 07 08 => no match
        # Neither decoded, nor ended by a byte.
        size: 1, process: xor(0xff) => 01 07 08 => {"n":1,"z":7,"after":8}
        => 05 07 08 => {"n":5,"z":{"a":248},"after":8}
        terminator: 8 => 01 07 08 => {"n":1,"z":7,"after":8}
        "#,
    );
    // Where such an array has its elements, and where the stream stands
    // after one, is found as they are read.
    reads(
        "
meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: z, size: 2, type: {switch-on: _index, cases: {0: u1, 1: pair}}, repeat: expr, repeat-expr: n}
  - {id: at, size: 0, if: '_io.pos == 6 and z[1].as<pair>.a == 7'}
  - {id: after, type: u1}
types: {pair: {seq: [{id: a, type: u1}]}}
",
        r#"03 01 0702 0304 05 => {"n":3,"z":[1,{"a":7},"0304"],"at":"","after":5}"#,
    );
    // Bits are repeated the same way.
    reads(
        "
meta: {id: t, bit-endian: be}
seq: [{id: n, type: u1}, {id: z, size: 1, type: {switch-on: n, cases: {1: b4, 2: pair}}, repeat: $}]
types: {pair: {seq: [{id: a, type: b4}, {id: b, type: b4}]}}
",
        r#"
        expr, repeat-expr: 3 => 01 1234 => {"n":1,"z":[1,2,3]}
        => 02 123456 => {"n":2,"z":[{"a":1,"b":2},{"a":3,"b":4},{"a":5,"b":6}]}
        => 09 123456 => {"n":9,"z":["12","34","56"]}
        eos => 01 1234 => {"n":1,"z":[1,2,3,4]}
        => 09 1234 => {"n":9,"z":["12","34"]}
        "#,
    );
    // It has no size of its own: a number may be of another.
    reads(
        "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: z, size: 2, type: {switch-on: n, cases: {$}}}, {id: there, size: 0, if: z._sizeof == 2}]
types: {pair: {seq: [{id: a, type: u1}]}}
",
        r#"
        1: pair => 01 0708 => {"n":1,"z":{"a":7},"there":""}
        1: pair, 2: u1 => 01 0708 => refused: t/there: expr/_sizeof of what has no fixed size
        "#,
    );
    // An instance with no position is read where the stream stands, and the
    // stream moves by the number. The size of the choice is not asked for by
    // a number.
    reads(
        "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}$]
instances: {x: {size: 0, type: {switch-on: n, cases: {1: u1, 2: u2}}}, y: {type: u1}}
",
        r#"
        => 01 0708 => {"n":1,"x":7,"y":8}
        => 02 070809 => {"n":2,"x":2055,"y":9}
        => 03 0708 => {"n":3,"x":"","y":7}
        , {id: z, size: y, type: {switch-on: n, cases: {1: u1}}}
            => => refused: t/y: instance/with no position, asked for by a field that may not ask
        "#,
    );
}

#[test]
fn two_lists_are_compared_item_by_item() {
    // By the first that differ, and by their sizes when the shorter has none
    // that does. `n` is 2, `m` -2.
    let source = "
meta: {id: t, endian: le, encoding: ASCII}
seq: [{id: n, type: u1}, {id: m, type: s2}, {id: s, type: str, size: 2}, {id: x, type: f4}, {id: w, type: u8}, {id: same, size: 0, if: '$'}]
instances: {mine: {value: '[n, 300]'}, again: {value: mine}, fixed: {value: '[2, 3]'}}
";
    // The last two numbers are 1.5 and 2^53 + 1.
    whether(
        source,
        "02 feff 'ab' 0000c03f 01000000 00002000",
        r#"
        [n, 3] == [2, 3] => true
        [n, 3] == [3, 3] => false
        [n, 3] != [2, 4] => true
        [n, 3] == fixed => true
        fixed == [3, n] => false
        # Larger numbers, and numbers below zero.
        [m, n] < [n, m] => true
        [n, m] < [m, n] => false
        mine == again => true
        mine < [2, 301] => true
        # The first items that differ say, whatever comes after.
        [n, 9] < [3, 1] => true
        [n, 9] >= [3, 1] => false
        [n, 9] < [2, 10] => true
        [n, 9] > [2, 9] => false
        [n, 9] <= [2, 9] => true
        [n, 9] >= [2, 9] => true
        # Of two that are the same as far as the shorter goes, it is the first.
        [n] == [2, 3] => false
        [n] != [2, 3] => true
        [n] < [2, 3] => true
        [n] <= [2, 3] => true
        [n] > [2, 3] => false
        [n, 3] > [2] => true
        [n+1] > [2, 3] => true
        [] == [n] => false
        [] < [n] => true
        # Every item is worked out, those that the other list has nothing beside included.
        [n, 1 / (n - 2)] == [3, 1] => -
        [n, 1 / (n - 2)] == [2] => -
        [2] < [n, 1 / (n - 2)] => -
        [n, 1 / (n - 1)] == [2, 1] => true
        # Floats as floats. What is the same as nothing is before nothing either.
        [n, x] == [2.0, 1.5] => true
        [n, x] == [2, 1] => false
        [n, x] < [2, 2] => true
        [x, n] > [1, n] => true
        [n, 3] < [2, 3.5] => true
        [n, x % 0] == [2, x % 0] => false
        [n, x % 0] != [2, x % 0] => true
        [n, x % 0] <= [2, x % 0] => false
        [n, x % 0] >= [2, x % 0] => false
        [n, x % 0] < [3, x % 0] => true
        # Beside a float an integer is the nearest float, whichever item it is.
        [w, 1] == [9007199254740992, 1] => false
        [w, 1.0] == [9007199254740992, 1] => true
        [w, 1] == [9007199254740992, 1.0] => true
        [w, 1] > [9007199254740992, 1] => true
        [w, 1.0] > [9007199254740992, 1] => false
        # Strings, and lists, as they are alone.
        [s] == ["ab"] => true
        [s, "x"] == ["ab", "x"] => true
        [[n, 1], [2, n]] == [[2, 1], [2, 2]] => true
        [[n, 1], [2, n]] < [[2, 1], [2, 3]] => true
        [n] == [s] => refused: t/same: expr/a string compared with no constant
        "#,
    );
    // Numbers of eight bytes without a sign are those they are.
    whether(
        source,
        "02 feff 'ab' 0000c03f ff*8",
        "
        [n, w] == [2, 0xffffffffffffffff] => true
        [n, w] > [2, 1] => true
        [n, w] < [2, 1] => false
        [w] == [n - 3] => false
        ",
    );
}

#[test]
fn the_place_of_a_byte_is_looked_for_in_bytes() {
    let source = "
meta: {id: t, endian: le, encoding: ASCII}
seq:
  - {id: n, type: u1}
  - {id: b, size: 5}
  - {id: none, size: 0}
  - {id: q, type: held}
  - {id: marked, contents: [7, 8]}
  - {id: gone, size: 1, if: n == 9}
  - {id: some, size: 2, repeat: expr, repeat-expr: 2}
  - {id: s, type: str, size: 1}
  - {id: decoded, size: 3, process: xor(1)}
  - {id: r, size: 3, type: rest, process: xor(2)}
  - {id: same, size: 0, if: '$'}
types: {held: {seq: [{id: b, size: 2}, {id: k, type: u1}]}, rest: {seq: [{id: a, type: u1}, {id: b, size-eos: true}]}}
instances: {named: {value: b}, apart: {pos: 1, size: 3}}
";
    whether(
        source,
        "02 0502ff0200 0406 06 0708 0102 0304 'a' 050607 08090e",
        "
        b.index_of(5) == 0 => true
        # The first of two.
        b.index_of(2) == 1 => true
        b.index_of(255) == 2 => true
        b.index_of(0) == 4 => true
        b.index_of(77) == -1 => true
        # What no byte holds is nowhere.
        b.index_of(-1) == -1 => true
        b.index_of(258) == -1 => true
        none.index_of(5) == -1 => true
        # A number that is read, and one that is worked out.
        b.index_of(n) == 1 => true
        b.index_of(n * 2 + 1) == 0 => true
        b.index_of(b[3]) + b.index_of(b.last) == 5 => true
        named.index_of(0) == 4 => true
        apart.index_of(255) == 2 => true
        # In the bytes of another structure.
        q.b.index_of(6) == 1 => true
        q.b.index_of(q.k) == 1 => true
        q.b.index_of(5) == -1 => true
        marked.index_of(8) == 1 => true
        some.last.index_of(4) == 1 => true
        # As they are once decoded, and in a stream of their own.
        decoded.index_of(7) == 1 => true
        decoded.index_of(5) == -1 => true
        r.b.index_of(12) == 1 => true
        # Bytes that were not read are asked nothing, only where they are.
        n == 9 and gone.index_of(1) == 0 => false
        gone.index_of(1) == -1 => -
        # Bytes that a list is.
        [7, 9, 9].index_of(9) == 1 => true
        [7, n, 2].index_of(2) == 1 => true
        [7, n, 2].index_of(n - 2) == -1 => true
        [7, n].index_of(1 / (n - 2)) == -1 => -
        [b[0], q.b[1], some.last.first].index_of(6) == 1 => true
        [n < 9 ? b[0] : n, 6].index_of(5) == 0 => true
        [].as<bytes>.index_of(1) == -1 => true
        [].as<bytes>.length == 0 => true
        [7, n].length == 2 => true
        # Nothing else is asked for a place.
        s.index_of(1) == 0 => refused: t/same: expr/method: index_of
        some.index_of(1) == 0 => refused: t/same: expr/method: index_of
        [300, n].index_of(1) == 0 => refused: t/same: expr/method: index_of
        [n + 1, 2].index_of(1) == 0 => refused: t/same: expr/method: index_of
        [].index_of(1) == 0 => refused: t/same: expr/method: index_of
        [n, 2].as<u1[]>.index_of(1) == 0 => refused: t/same: expr/method: index_of
        [[n], [1]].index_of(1) == 0 => refused: t/same: expr/method: index_of
        [n < 9 ? b[0] : 300, 2].index_of(1) == 0 => refused: t/same: expr/method: index_of
        b.index_of(1, 2) == 0 => refused: t/same: expr/method: index_of
        ",
    );
}

/// A structure, arrays of numbers, of structures and of floats, and bytes:
/// enough to choose between two of each.
const SIDES: &str = "
meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: a, type: u1, repeat: expr, repeat-expr: 3}
  - {id: w, type: s2, repeat: expr, repeat-expr: 2}
  - {id: p, type: pt}
  - {id: q, type: pt}
  - {id: ps, type: pt, repeat: expr, repeat-expr: 2}
  - {id: b, size: 2}
  - {id: f, type: f4, repeat: expr, repeat-expr: 2}
  - {id: wide, type: u8, repeat: expr, repeat-expr: 1}
  - {id: low, type: s8, repeat: expr, repeat-expr: 1}
  - {id: same, size: 0, if: '$'}
types:
  pt: {seq: [{id: x, type: u1}, {id: l, type: u1, repeat: expr, repeat-expr: 2}, {id: g, type: f4}]}
instances:
  one: {value: 'n == 2 ? a : w'}
  again: {value: one}
  held: {value: 'n == 2 ? p : q'}
  under: {value: 'n == 2 ? a : w', if: 'a[0] == 5'}
  list: {value: 'n == 2 ? [n, 7] : [n]'}
  around: {value: 'n == 2 ? around : a'}
";

#[test]
fn a_choice_between_two_things_is_asked_as_the_one_it_takes() {
    // With 2 and with 3: [5, 6, 7] or [300, -3], the structures 10 and 20,
    // and those of 30 and 40.
    let rest = "050607 2c01 fdff 0a0b0c 0000003f 141516 0000c03f 1e1f20 00002040 28292a 00006040 0809 0000803e 000080c0 ff*16";
    whether(
        SIDES,
        &format!("02 {rest} | 03 {rest}"),
        "
        # Arrays, at a place that is written, read or neither.
        (n == 2 ? a : w)[1] == (n == 2 ? 6 : -3) => true true
        (n == 2 ? a : w)[n - n] == (n == 2 ? 5 : 300) => true true
        (n == 2 ? a : w).last == (n == 2 ? 7 : -3) => true true
        (n == 2 ? a : w).size == (n == 2 ? 3 : 2) => true true
        (n == 2 ? a : w).max == (n == 2 ? 7 : 300) => true true
        (n == 2 ? a : w).min == (n == 2 ? 5 : -3) => true true
        (n == 2 ? f : f)[1] == -4.0 => true true
        (n == 2 ? f : f)[n % 2] * 4 == (n == 2 ? 1 : -16) => true true
        # The place that one side has may be none of the other.
        (n == 2 ? a : w)[2] == 7 => true -
        # The element of either is the number it is in its own array.
        (n == 3 ? wide : a)[0] == 0xffffffffffffffff => false true
        (n == 2 ? a : low)[0] < 0 => false true
        (n == 2 ? low : wide)[0] > 7 => false true
        (n == 3 ? low : wide)[0] < 0 => false true
        (n == 3 ? low : wide).last < 0 => false true
        # Structures, and arrays of them.
        (n == 2 ? p : q).x == (n == 2 ? 10 : 20) => true true
        (n == 2 ? p : q).g == (n == 2 ? 0.5 : 1.5) => true true
        (n == 2 ? p : q).l[1] == (n == 2 ? 12 : 22) => true true
        (n == 2 ? p : ps[1]).x == (n == 2 ? 10 : 40) => true true
        (n == 2 ? ps : ps)[1].x == 40 => true true
        (n == 2 ? ps : ps)[n % 2].l[0] == (n == 2 ? 31 : 41) => true true
        (n == 2 ? ps : ps).last.g == 3.5 => true true
        (n == 2 ? p : q).as<pt>.l[1] == (n == 2 ? 12 : 22) => true true
        # Bytes, a stream, and lists that are written.
        (n == 2 ? b : [n, 1])[1] == (n == 2 ? 9 : 1) => true true
        (n == 2 ? b : [n, 1]).index_of(9) == (n == 2 ? 1 : -1) => true true
        (n == 2 ? p : q)._io.size == _io.size => true true
        (n == 2 ? [n, 8] : [9, 7, n]).last == (n == 2 ? 8 : n) => true true
        # A choice in a choice.
        (n == 2 ? a : n == 3 ? w : a)[1] == (n == 2 ? 6 : -3) => true true
        (n == 2 ? (n < 9 ? p : q) : q).x == (n == 2 ? 10 : 20) => true true
        # A computed instance that is one.
        one[1] == (n == 2 ? 6 : -3) => true true
        again[1] == one[1] and again.size == one.size => true true
        held.l[1] == (n == 2 ? 12 : 22) => true true
        under[1] == one[1] => true true
        # Between two lists, it is compared as the one it takes.
        (n == 2 ? [n, 7] : [n]) == [2, 7] => true false
        [3] == (n == 2 ? [n, 7] : [n]) => false true
        (n == 2 ? [n, 7] : [n]) < [3] => true false
        list != (n == 2 ? [n] : [n]) => true false
        (n == 2 ? [n, 7] : n == 3 ? [n] : [1]) == [3] => false true
        ",
    );
    // What a choice is not asked, neither side is.
    refuses(
        SIDES,
        "
        (n == 2 ? a : w) == a => t/same: expr/an array as a value
        (n == 2 ? a : n)[0] == 1 => t/same: expr/element of an array
        (n == 2 ? p : q).none == 1 => t::pt: expr/name not found
        around[1] == 1 => t/same: instance/defined by itself
        ",
    );
    // The place in a choice is written for each side, so a choice in the
    // place of a choice is written twice as often as the one around it: the
    // work is bounded, and what is past it is refused.
    let nested = |deep: usize| {
        (0..deep).fold("0".to_string(), |at, _| format!("(n == 2 ? a : w)[{at}]")) + " == 1"
    };
    let places = SIDES
        .replace("type: s2, ", "type: u1, ")
        .replace("repeat-expr: 3", "repeat-expr: 2");
    let rest = "00*60";
    whether(
        &places,
        &format!("02 0100 0909 {rest} | 03 0909 0001 {rest}"),
        &format!("{} => true false", nested(3)),
    );
    let why = refused(&places.replace('$', &nested(30))).join("; ");
    assert!(
        why.contains("expr/more than 32 elements read again for one"),
        "{why}"
    );
    // An instance is read in the stream of the side that is taken.
    reads(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: p, size: 3, type: held}, {id: q, size: 2, type: held}, {id: long, size: 0, if: '(n == 2 ? p : q)._io.size == 3'}]
types: {held: {seq: [{id: x, type: u1}]}}
instances: {there: {io: '(n == 2 ? p : q)._io', pos: 1, type: u1}}
",
        r#"
        02 0102030405 => {"n":2,"p":{"x":1},"q":{"x":4},"long":"","there":2}
        03 0102030405 => {"n":3,"p":{"x":1},"q":{"x":4},"there":5}
        "#,
    );
}

#[test]
fn a_key_may_be_made_of_bytes_that_are_read() {
    // The bytes that are decoded are zeros: what is found is the key, used
    // again from its start. With 2, 3 and 9: one more byte is read for 9.
    let source = "
meta: {id: t, endian: le, encoding: ASCII}
seq:
  - {id: n, type: u1}
  - {id: salt, size: 2}
  - {id: ended, terminator: 0}
  - {id: p, type: held}
  - {id: gone, size: 1, if: n == 9}
  - {id: name, type: str, size: 1}
  - {id: fixed, contents: [6, 7]}
  - {id: z, size: 4, process: 'xor($)'}
types: {held: {seq: [{id: k, size: 3}]}}
instances: {list: {value: '[n, 3]'}, either: {value: 'n == 2 ? salt : [n]'}}
";
    let long = |pairs: usize| vec!["n, 1"; pairs].join(", ");
    let (most, more) = (long(32), long(33));
    let lines = format!(
        "
        [n, 3] => 02030203 03030303 09030903
        [3, n, 4] => 03020403 03030403 03090403
        [n] => 02020202 03030303 09090909
        [salt[1], p.k.last, ended[n % 3], fixed[1]] => 20225107 20223107 20223107
        [n, 300 & 255].as<bytes> => 022c022c 032c032c 092c092c
        list => 02030203 03030303 09030903
        [{most}] => 02010201 03010301 09010901
        [_io.pos, 1] => 11011101 11011101 12011201
        # Numbers that may be none of a byte: one that is none is no key.
        [n + 1, n * 100] => 03c803c8 - -
        [2 - n, 1] => 00010001 - -
        # Nor is there one where an item is not there.
        [1, salt[n - 1]] => 01200120 - -
        # One of two, or of three.
        n == 2 ? salt : [1, 2] => 10201020 01020102 01020102
        n == 3 ? [n, 1] : salt => 10201020 03010301 10201020
        n == 2 ? [7].as<bytes> : [n] => 07070707 03030303 09090909
        either => 10201020 03030303 09090909
        # Bytes that are not as they stand, of another structure, and those that the description says.
        n == 2 ? ended : p.k => 31415131 02122202 02122202
        n == 2 ? [n, 1] : n == 3 ? salt : [9] => 02010201 10201020 09090909
        n == 2 ? (n < 1 ? [9] : [n, 1]) : salt => 02010201 10201020 10201020
        # Where the stream is once the bytes are read.
        _io.pos == 17 ? salt : [n] => 10201020 10201020 09090909
        _io.pos == 13 ? salt : [n] => 02020202 03030303 09090909
        # What the side that is not taken would need is not looked for.
        n == 3 ? salt : [salt[n - 1]] => 20202020 10201020 -
        n == 2 ? [salt[n - 1]] : n == 3 ? salt : [salt[n - 1]] => 20202020 10201020 -
        # Bytes that were not read are no key, nor are none.
        n > 2 ? gone : salt => 10201020 - 77777777
        # What no plan makes is refused.
        [300, n] => refused: t/z: process/key that is a list of other than bytes
        [n, -1] => refused: t/z: process/key that is a list of other than bytes
        [n, name] => refused: t/z: process/key that is a list of other than bytes
        [n, salt] => refused: t/z: process/key that is a list of other than bytes
        [[n], [1]] => refused: t/z: process/key that is a list of other than bytes
        n == 2 ? [300, n] : salt => refused: t/z: process/key that is a list of other than bytes
        n == 2 ? salt : name => refused: t/z: process/key that is a string
        n == 2 ? salt : [].as<bytes> => refused: t/z: process/key of no byte
        n == 2 ? salt : 5 => refused: t/z: process/key that is bytes or something else
        [{more}] => refused: t/z: process/key of more bytes than a plan makes
        "
    );
    let after = "1020 314151 00 021222";
    let inputs = format!(
        "02 {after} 'a' 0607 00*4 | 03 {after} 'a' 0607 00*4 | 09 {after} 77 'a' 0607 00*4"
    );
    each(source, &inputs, &lines, |lowered, input| {
        let data = found(lowered, input);
        data.split_once("\"z\":\"")
            .map_or("-".into(), |(_, z)| z[..8].to_string())
    });
    // A type is read in what such a key gives, each element of a field that
    // is repeated has the key made again, and so does an instance.
    reads(
        "
meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: z, size: 3, process: 'xor([n, 1])', type: two}
  - {id: s, size: 1, process: 'xor([n + 0 == 2 ? n : s.last[0]])', repeat: expr, repeat-expr: 2}
types: {two: {seq: [{id: a, type: u1}, {id: b, type: u2}]}}
instances: {x: {pos: 1, size: 2, process: 'xor([n, z.a])'}}
",
        r#"02 070102 0809 => {"n":2,"z":{"a":5,"b":0},"s":["0a","0b"],"x":"0504"}"#,
    );
}

#[test]
fn an_expression_reads_only_what_it_reaches() {
    // `flag` leaves `far` or `parts` alone, or reaches it; `at` says where
    // they are, in the file or far after it. A file where what is not
    // reached cannot be read matches. Where it is reached it must be there.
    let source = "
meta: {id: t, endian: le}
seq: [{id: flag, type: u1}, {id: at, type: u1}, FIELD]
instances:
  parts: {pos: at, type: pair, repeat: expr, repeat-expr: 2}
  numbers: {pos: at, type: u1, repeat: expr, repeat-expr: 2}
  far: {pos: at, type: u1}
  half: {value: far * 2}
  under: {value: far * 2, if: flag == 1}
  other: {pos: far * 5, type: u1}
  there: {pos: far, type: u1, if: flag == 1}
types:
  pair: {seq: [{id: a, type: u1}, {id: b, type: u1}]}
  sized: {params: [{id: n, type: u1}], seq: [{id: got, size: n}]}
";
    let inputs = "00 05 | 00 5a | 01 05 | 01 5a | 02 05 | 02 5a"
        .replace(" |", " 070809 01020104 |")
        + " 070809 01020104";
    each(
        &source.replace("FIELD", "$"),
        &inputs,
        "
        {id: x, type: u1, if: 'flag == 1 and parts[1].a == 1'} => yes yes yes - yes yes
        {id: x, type: u1, if: 'flag != 1 or parts[1].a == 1'} => yes yes yes - yes yes
        {id: x, type: u1, if: flag == 1 and parts.size == 2} => yes yes yes - yes yes
        {id: x, type: u1, if: 'flag == 1 and parts[flag].b == 1'} => yes yes yes - yes yes
        {id: x, type: u1, if: flag == 1 and far == 1} => yes yes yes - yes yes
        {id: x, type: u1, if: 'flag != 1 ? true : far == 1'} => yes yes yes - yes yes
        {id: x, type: u1, if: 'flag == 1 ? far == 1 : false'} => yes yes yes - yes yes
        {id: x, type: u1, if: '(flag == 1 ? far * 0.5 : 0.5) == 0.5'} => yes yes yes - yes yes
        {id: x, size: 'flag != 1 ? 1 : far'} => yes yes yes - yes yes
        # What a field asks for once its condition holds.
        {id: x, size: far, if: flag == 1} => yes yes yes - yes yes
        {id: x, size: 1, repeat: expr, repeat-expr: far, if: flag == 1} => yes yes yes - yes yes
        {id: x, type: sized(far), if: flag == 1} => yes yes yes - yes yes
        # What the elements ask for, where there is one.
        {id: x, size: far, repeat: expr, repeat-expr: flag} => yes yes yes - yes -
        # What a case asks for, in what it reads and in what it is.
        {id: x, type: {switch-on: flag, cases: {1: sized(far), 2: u1, _: sized(1)}}} => yes yes yes - yes yes
        {id: x, size: far, type: {switch-on: flag, cases: {1: pair, 2: u1}}} => yes - - - yes yes
        {id: x, size: far, type: {switch-on: flag, cases: {2: u1}}} => yes - yes - yes yes
        {id: x, type: {switch-on: flag, cases: {at * 0 + 2: u1, far: pair, _: u1}}} => yes - yes - yes yes
        {id: x, type: u1, valid: {any-of: [flag + 7, far + 6]}} => yes yes yes - yes -
        # A computed instance under its own condition, one that asks for others, and one that needs another by its place or its condition.
        {id: x, type: u1, if: under == 0} => yes yes yes - yes yes
        {id: x, type: u1, if: flag == 1 and half == 2} => yes yes yes - yes yes
        {id: x, type: u1, if: flag == 1 and other == 1} => yes yes yes - yes yes
        {id: x, type: u1, if: there == 0} => yes yes yes - yes yes
        # What is asked for first where it may not be reached must be there once it is, and the other way round.
        {id: x, type: u1, if: flag == 1 and far == 1}, {id: y, size: far} => yes - yes - yes -
        {id: y, size: far}, {id: x, type: u1, if: flag == 1 and far == 1} => yes - yes - yes -
        {id: x, type: u1, if: flag == 1 and numbers.size == 1}, {id: y, size: numbers.size} => yes - yes - yes -
        {id: x, type: u1, if: flag == 1 and numbers.max == 1}, {id: y, size: numbers.max} => yes - yes - yes -
        {id: x, type: u1, if: 'flag == 1 and numbers[0] == 1'}, {id: y, size: 'numbers[0]'} => yes - yes - yes -
        ",
        |lowered, input| if found(lowered, input) == "no match" { "-" } else { "yes" }.to_string(),
    );
    // Only what may not be reached costs a number that says it is there.
    let slots = |count: &str| {
        let field = format!("{{id: x, size: far, repeat: expr, repeat-expr: {count}}}");
        let rules = lowered(&source.replace("FIELD", &field)).plan.rules;
        rules.iter().map(|rule| rule.slots).max().unwrap()
    };
    assert_eq!(slots("0"), slots("2") + 1);
}

#[test]
fn an_array_that_is_left_out_is_not_there_for_who_reaches_it() {
    // An array that was left out has no element for whoever may ask for
    // one, wherever that is, and reading one is no reason for a file not to
    // match. The bytes at 3 are 2, 1, 2 and 9: three elements of a byte, or
    // one that says how long it is.
    let source = "
meta: {id: t, endian: le}
seq: [{id: flag, type: u1}, {id: at, type: u1}, {id: x, type: part}]
instances: {parts: {pos: at, REPEAT}}
types:
  one: {seq: [{id: a, type: u1}]}
  long: {seq: [{id: a, type: u1}, {id: rest, size: a}]}
  part: {seq: [{id: same, type: u1, if: '_parent.flag == 1 and _parent.parts$ == 2'}, {id: end, size: 0}]}
";
    let asks = |repeat: &str, [there, left]: [u8; 2], asked: &str| {
        let inputs = [(0, there), (0, left), (1, there), (1, left)]
            .map(|(flag, at)| format!("0{flag} {at:02x} 05 02010209"));
        whether(
            &source.replace("REPEAT", repeat),
            &inputs.join("|"),
            &format!("{asked} => false false true -"),
        );
    };
    asks("type: one, repeat: expr, repeat-expr: 3", [4, 5], "[1].a");
    asks("type: one, repeat: expr, repeat-expr: 3", [3, 6], ".last.a");
    asks("type: u1, repeat: expr, repeat-expr: 3", [3, 5], "[2]");
    asks("type: u1, repeat: expr, repeat-expr: 3", [3, 90], ".max");
    asks(
        "type: one, repeat: expr, repeat-expr: at - 2",
        [3, 90],
        "[0].a",
    );
    asks("type: long, repeat: expr, repeat-expr: 1", [3, 6], "[0].a");
    asks(
        "type: one, repeat: until, repeat-until: _.a == 1",
        [3, 7],
        "[0].a",
    );
}

/// Fields that ask an instance `q` for where the stream is, the first under
/// a condition: how many bytes `x` takes says what it was.
const REACHED: &str = "
meta: {id: t, endian: le}
seq: [{id: flag, type: u1}, {id: wide, type: u8}, {id: first, type: u1, FIRST}, {id: w, size: 2}, {id: x, $}, {id: z, size: LAST}]
instances: {q: {value: 'VALUE'}, under: {value: q + 1}, far: {pos: _io.pos, type: u1}, by: {pos: far, type: u1}, sized: {pos: 9, size: _io.size - _io.pos, type: held}}
types: {held: {seq: [{id: k, type: u1}]}}
";

#[test]
fn an_instance_is_worked_out_where_it_is_first_reached() {
    // An instance that depends on where the stream is has the value it has
    // where something first asks for it, and not where something might
    // have. Where `first` asks it is 9 there: two bytes of `x` where `q` is
    // that, and one where it is not. A byte further, it is 10.
    let source = |first: &str, value: &str, last: &str| {
        REACHED
            .replace("FIRST", first)
            .replace("VALUE", value)
            .replace("LAST", last)
    };
    let of = |flag: u8, wide: &str| format!("0{flag} {wide} 03040506070809");
    let zeros = format!("{} | {}", of(0, "00*8"), of(1, "00*8"));
    for (first, asked) in [
        ("if: 'flag == 1 and q == 9'", "1 2"),
        ("if: 'flag == 1 and under == 10'", "1 2"),
        ("if: 'flag == 0 or q == 9'", "1 2"),
        ("if: '(flag == 1 ? q : 9) == 9'", "1 2"),
        ("valid: {expr: 'flag == 1 ? q > 0 : true'}", "1 3"),
        ("valid: {any-of: [3, q]}", "1 1"),
    ] {
        let source = source(first, "_io.pos", "q & 1");
        shows(
            &source,
            &zeros,
            &format!("size: 'q == 9 ? 2 : q > 10 ? 1 : 3' => {asked}"),
        );
    }
    // Both parts of a number without a sign are of the same place.
    shows(
        &source("if: 'flag == 1 and q > 3'", "wide - _io.pos", "q & 1"),
        &[
            of(1, "ff*8"),
            of(0, "ff*8"),
            of(1, "0d 00*7"),
            of(1, "0a 00*7"),
            of(0, "0a 00*7"),
        ]
        .join("|"),
        "
        size: 'q == 0xfffffffffffffff6 ? 2 : 1' => 2 1 1 1 1
        size: 'q > 0 ? 2 : 1' => 2 2 2 2 1
        ",
    );
    // It divides, and looks for what it needs, only where it is reached.
    shows(
        &source("if: 'flag == 1 and q > 0'", "_io.pos / wide", "0"),
        &zeros,
        "size: 1 => 1 -",
    );
    // One that is read is read in any case: where, for another field, is not
    // known. It is `by` that asks for `far`, where `x` first names it.
    let unsettled = "instance/that depends on where the stream is, asked for before by a field that may not ask";
    for (asked, at) in [("far", "by"), ("by", "x")] {
        let source = |first: &str| source(&format!("if: '{first}'"), "wide", "0");
        refuses(
            &source(&format!("flag == 1 and {asked} == 3")),
            &format!(
                "size: far => t/x: {unsettled}\nsize: by => t/{at}: {unsettled}\nsize: 1 => lowered"
            ),
        );
        // One that the first field asks for in any case is known.
        refuses(
            &source(&format!("{asked} == 3")),
            "size: far => lowered\nsize: by => lowered",
        );
    }
    // So is one whose own size alone asks where the stream is, as that is
    // where it is itself.
    let still = source("if: 'flag == 1 and sized.k == 3'", "wide", "0");
    shows(&still, &zeros, "size: sized.k => 3 3");
}

#[test]
fn a_size_asks_for_an_instance_before_what_is_handed() {
    // The size of a field is worked out before what its type is handed,
    // which is past its bytes: an instance that both ask for is what it was
    // for the size, whether something else may have asked for it or not.
    let source = "
meta: {id: t}
seq: [{id: flag, type: u1}, {id: x, size: 1, if: 'flag == 1 and q == 1'}, {id: y, size: q + 1, type: held(q)}, {id: z, size: q}]
instances: {q: {value: _io.pos}}
types: {held: {params: [{id: p, type: u1}], seq: [{id: a, size: p}]}}
";
    assert_eq!(
        read(source, &[0, 2, 3, 4, 5, 6]),
        r#"{"flag":0,"y":{"a":"02"},"z":"04"}"#
    );
    assert_eq!(
        read(source, &[1, 2, 3, 4, 5, 6]),
        r#"{"flag":1,"x":"02","y":{"a":"03"},"z":"05"}"#
    );
}
