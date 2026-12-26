//! What a choice of types is as a value, where its types are of one sort:
//! one structure, floats, or strings. What a value is once it is cast to a
//! float, to bits, to a condition, or to what says less of it. What a
//! parameter of any type is in each use of its type. The plans are run on
//! bytes by the reference engine. A float of four bytes is written as they
//! are: `0000c03f` is 1.5.

use trame_core::lower::{MAX_COPIES, MAX_PASSES};
use trame_core::model::What;
use trame_core::{plan, typing};
use trame_testing::lowering::{
    found, libraries, library, lowered, made, read, reads, refused, refuses, same, whether,
};
use trame_testing::tables::table;

/// A byte that chooses, these fields, and one under a condition.
fn asking(seq: &str) -> String {
    described(&format!("{seq}, {{id: same, size: 0, if: '$'}}"), "")
}

/// The same with no condition, and with these types beside those that are
/// chosen.
fn described(seq: &str, types: &str) -> String {
    format!(
        "
meta: {{id: t, endian: le, encoding: UTF-8, bit-endian: be}}
seq: [{{id: n, type: u1}}, {seq}]
types:
  one: {{seq: [{{id: a, type: u1}}], instances: {{b: {{value: a + 1}}}}}}
  two: {{seq: [{{id: a, type: u1}}, {{id: c, type: u1}}]}}
  by: {{params: [{{id: k, type: u1}}], seq: [{{id: a, type: u1}}], instances: {{b: {{value: a * k}}}}}}
  taker: {{params: [{{id: p, type: any}}], seq: [{{id: v, type: u1}}]}}
{types}"
    )
}

// One structure.

#[test]
fn a_choice_of_one_structure_has_the_members_of_that_structure() {
    // One that reads nothing has members that are not read: they are 0
    // where they are named, as those of a field that is not read, but for
    // one that a cast looks for.
    whether(
        &asking("{id: x, type: {switch-on: n, cases: {1: one, 2: one}}}"),
        "01 07 | 02 07 | 03",
        "
        x.a == 7 => true true false
        x.b == 8 => true true false
        x.a + x.b == 0 => false false true
        x.as<one>.b == 8 => true true -
        ",
    );
    // It is handed what each case says, and may have bytes of its own, whose
    // stream it has.
    whether(
        &asking("{id: x, size: 3, type: {switch-on: n, cases: {1: by(2), _: by(3)}}}"),
        "01 070000 | 09 070000",
        "x.b == x.k * 7 => true true\nx.k == 3 => false true\nx._io.size == 3 => true true",
    );
    // It is asked from other types, and handed to them, and may be an
    // instance.
    let types = "
  outer: {seq: [{id: x, type: {switch-on: _root.n, cases: {1: one, 2: one}}}, {id: y, type: asks}, {id: z, type: takes(x)}]}
  asks: {seq: [{id: q, size: 0, if: _parent.x.a == 7}]}
  takes: {params: [{id: p, type: one}], seq: [{id: q, size: 0, if: p.a == 7}]}
instances:
  w: {pos: 1, type: {switch-on: n, cases: {1: one, 2: one}}}
  v: {io: s._io, pos: 1, type: u1}
";
    reads(
        &described(
            "{id: o, type: outer}, {id: s, size: 2, type: {switch-on: n, cases: {2: one}}}, {id: q, size: 0, if: o.x.a == 7 and w.b == 8}",
            types,
        ),
        r#"
        02 07 0305 => {"n":2,"o":{"x":{"a":7},"y":{"q":""},"z":{"q":""}},"s":{"a":3},"q":"","w":{"a":7},"v":5}
        02 08 0305 => {"n":2,"o":{"x":{"a":8},"y":{},"z":{}},"s":{"a":3},"w":{"a":8},"v":5}
        "#,
    );
    // One of several structures, or of a structure and something else, has
    // no members of its own.
    let field = "t/same: expr/field of a choice of types";
    refuses(
        &asking(
            "{id: x, type: {switch-on: n, cases: {1: one, 2: two}}}, {id: y, type: {switch-on: n, cases: {1: one, 2: u1}}}",
        ),
        &format!(
            "x.a == 1 => {field}\nx.b == 1 => {field}\nx.nope == 1 => {field}\ny.a == 1 => {field}"
        ),
    );
}

#[test]
fn a_choice_of_several_structures_has_a_stream_and_a_holder() {
    whether(
        &asking(
            "{id: x, type: {switch-on: n, cases: {1: one, 2: two}}}, {id: y, size: 2, type: {switch-on: n, cases: {1: one, _: two}}}",
        ),
        "01 07 0503",
        "
        x._io.pos == 4 and y._io.pos == 1 => true
        y._io.size == 2 and x._parent.as<t>.n == 1 => true
        ",
    );
    // Bytes that no type is for have neither, and neither has what is a
    // structure or something else. It is refused before it is read, and an
    // element is asked for by its type alone.
    let field = "t/same: expr/field of a choice of types";
    refuses(
        &asking(
            "{id: x, size: 2, type: {switch-on: n, cases: {1: one, 2: two}}}, {id: y, type: {switch-on: n, cases: {1: one, 2: u1}}}, {id: z, type: {switch-on: n, cases: {1: one, 2: two}}, repeat: expr, repeat-expr: 2}",
        ),
        &format!(
            "x._io.pos == 1 => {field}\ny._io.pos == 1 => {field}\nz[0]._io.pos == 1 => {field}"
        ),
    );
    refuses(
        &described(
            "{id: same, size: 0, if: x._io.pos == 1}, {id: x, type: {switch-on: n, cases: {1: one, 2: two}}}$",
            "",
        ),
        "=> t/same: expr/field that is not read yet",
    );
}

#[test]
fn an_element_that_is_a_choice_of_one_structure_has_its_members() {
    let many = "{id: x, type: {switch-on: _index, cases: {0: one, _: one}}, REPEAT}";
    whether(
        &asking(&many.replace("REPEAT", "repeat: expr, repeat-expr: 3")),
        "01 070503",
        "
        x[0].a == 7 and x[1].b == 6 => true
        x[n].a == 5 and x[n + 1].b == 4 => true
        x.first.a == 7 and x.last.a == 3 => true
        x[1].as<one>.a == 5 => true
        x.last.a == 5 => false
        ",
    );
    // The one that was just read, and the one before it.
    whether(
        &asking(&many.replace("REPEAT", "repeat: until, repeat-until: _.a == 5")),
        "01 070503",
        "x.size == 2 => true",
    );
    let grows = many.replace(
        "REPEAT",
        "size: '_index == 0 ? 1 : x[_index - 1].a', repeat: expr, repeat-expr: 2",
    );
    reads(
        &described(&grows, ""),
        r#"01 020503 => {"n":1,"x":[{"a":2},{"a":5}]}"#,
    );
}

#[test]
fn an_element_that_reads_no_type_is_not_the_one_before() {
    // Of these, the bytes of the third are read, and as no type. Each takes
    // one byte, or one more than the one before it, where those before it
    // are read again to find it.
    for (size, structures, strings) in [
        ("1", "02 07 05 05 000000", "02 'b' 'c' 'c' 000000"),
        ("_index + 1", "02 07 0500 050000", "02 'b' 'c,' 'c,,'"),
    ] {
        let many = |cases: &str| {
            format!(
                "{{id: x, type: {{switch-on: _index, cases: {{{cases}}}}}, size: {size}, repeat: expr, repeat-expr: 3}}"
            )
        };
        whether(
            &asking(&many("0: one, 1: one")),
            structures,
            "
            x[1].a == 5 and x[n - 1].a == 5 => true
            x[2].a == 0 and x[n].a == 0 => true
            x.last.a == 5 => false
            ",
        );
        whether(
            &asking(&many("0: str, 1: str").replace("size:", "terminator: 0x2c, size:")),
            strings,
            r#"
            x[1] == "c" and x[n - 1] == "c" => true
            x[2] == "c" or x[n] == "c" or x.last == "c" => false
            "#,
        );
    }
    // A number takes its own bytes, whatever the choice counts.
    let many = "{id: x, type: {switch-on: _index, cases: {0: u1, 1: u2}}, size: 4, repeat: expr, repeat-expr: 3}";
    whether(
        &asking(many),
        "02 07 0500 05000000",
        "x[1] == 5 and x[n - 1] == 5 => true\nx[2] == 0 and x[n] == 0 and x.last == 0 => true",
    );
}

#[test]
fn a_choice_is_as_long_as_its_types_are() {
    let wrong = |source: &str| typing::faults(&library(source)).len();
    let no_size = "t/same: expr/_sizeof of what has no fixed size";
    for (field, size) in [
        // One structure, and one that is handed something.
        ("type: {switch-on: n, cases: {1: two, _: two}}", 2),
        ("type: {switch-on: n, cases: {1: by(1), 2: by(2)}}", 1),
        // Numbers of one type.
        ("type: {switch-on: n, cases: {1: u4, 2: u4}}", 4),
        ("type: {switch-on: n, cases: {1: b9, 2: b9}}", 2),
        // In bytes that are counted. A number does not take them all.
        ("size: 3, type: {switch-on: n, cases: {1: two, 2: two}}", 3),
        ("size: 3, type: {switch-on: n, cases: {1: str, 2: strz}}", 3),
        ("size: 3, type: {switch-on: n, cases: {1: u2, 2: u2}}", 2),
        // All of them.
        (
            "type: {switch-on: n, cases: {1: two, 2: two}}, repeat: expr, repeat-expr: 3",
            6,
        ),
        // Two types that are not as long, and strings of which nothing says it.
        ("type: {switch-on: n, cases: {1: one, 2: two}}", 0),
        ("type: {switch-on: n, cases: {1: strz, 2: strz}}", 0),
    ] {
        let source =
            asking(&format!("{{id: x, {field}}}")).replace('$', &format!("x._sizeof == {size}"));
        if size == 0 {
            assert_eq!(
                (refused(&source), wrong(&source)),
                (vec![no_size.into()], 1),
                "{field}"
            );
        } else {
            assert_eq!(
                (same(&lowered(&source), &[1; 16]), wrong(&source)),
                ("true".into(), 0),
                "{field}"
            );
        }
    }
}

// Floats.

#[test]
fn a_choice_of_floats_and_of_integers_is_a_float() {
    // 1.5 in four bytes and in eight, a number of eight bytes with no sign,
    // one below zero, a byte, and nothing, which is 0 as a number is.
    whether(
        &asking("{id: x, type: {switch-on: n, cases: {1: f4, 2: f8, 3: u8, 4: s2, 5: u1}}}"),
        "01 0000c03f | 02 00*6 f83f | 03 ff*8 | 04 feff | 05 07 | 06",
        "
        x == 1.5 and x * 2 == 3 and (x * 2).to_i == 3 => true true false false false false
        x / 4 == -0.5 => false false false true false false
        x / 2 == 3.5 => false false false false true false
        x > 1.8e19 => false false true false false false
        x == 0 => false false false false false true
        ",
    );
    // Bits beside a float are a float, but for one bit alone, which is a
    // condition.
    let bits = asking("{id: x, type: {switch-on: n, cases: {1: TYPE, 2: f4}}}");
    whether(
        &bits.replace("TYPE", "b3"),
        "01 40 | 01 20",
        "x > 1.5 => true false",
    );
    refuses(
        &bits.replace("TYPE", "b1"),
        "x > 1.5 => t/same: expr/a structure as a value",
    );
    // An element is one too.
    let many = "{id: x, type: {switch-on: _index, cases: {0: u1, 1: f4, _: s1}}, REPEAT}";
    whether(
        &asking(&many.replace("REPEAT", "repeat: expr, repeat-expr: 3")),
        "01 02 0000c03f ff",
        "
        x[0] == 2.0 and x[1] == 1.5 => true
        x[n] == 1.5 and x[n - 1] == 2.0 and x[n + 1] == -1.0 => true
        x.last == -1.0 and x.max == 2.0 and x.min == -1.0 => true
        x[n] == 2.0 => false
        ",
    );
    whether(
        &asking(&many.replace("REPEAT", "repeat: until, repeat-until: _ < 1.75")),
        "01 02 0000c03f ff",
        "x.size == 2 => true",
    );
}

#[test]
fn what_a_choice_of_floats_or_of_strings_must_be_is_checked() {
    // One that reads nothing is none of what it must be.
    whether(
        &described(
            "{id: same, type: {switch-on: n, cases: {1: f4, 2: f8, 3: u1}}, valid: $}",
            "",
        ),
        "01 0000c03f | 02 00*6 f83f | 03 01 | 04",
        "
        1.5 => true true - -
        1 => - - true -
        {min: 1.25} => true true - -
        {max: 1.25} => - - true -
        {any-of: [1.5, 2]} => true true - -
        {expr: _ * 2 == 3} => true true - -
        ",
    );
    // Nor is it the one before it, which only its own check looked at.
    let two = "{id: x, type: {switch-on: n, cases: {1: f4, 2: f4}}, valid: {expr: _ == 1.5}}, \
               {id: y, type: {switch-on: n, cases: {1: f4}}, valid: {expr: _ == 1.5}}";
    reads(
        &described(two, ""),
        "01 0000c03f 0000c03f => {\"n\":1,\"x\":1.5,\"y\":1.5}\n02 0000c03f => no match",
    );
    // A zero ends the string of the first input.
    whether(
        &described(
            "{id: s, type: str, size: 2}, {id: same, size: 3, type: {switch-on: n, cases: {1: str, 2: strz}}, valid: $}",
            "",
        ),
        "02 'abab' 00 | 01 'abab' 00 | 03 'abab' 00",
        r#"
        '"ab"' => true - -
        '"ab\0"' => - true -
        s => true - -
        {any-of: ['"ac"', '"ab"']} => true - -
        {any-of: ['"ac"', s]} => true - -
        {min: '"ab\0"'} => - true -
        {max: '"ab"'} => true - -
        {min: s} => true true -
        {max: s} => true - -
        {expr: '_.length == 2 and _ == "ab"'} => true - -
        "#,
    );
}

// Strings.

const TEXT: &str = "{id: x, size: 3, type: {switch-on: n, cases: {1: str, 2: strz}}}";

#[test]
fn a_choice_of_strings_is_a_string() {
    // A zero ends one of them, and not the other. In the last nothing is
    // read, or bytes that are none of what the types read.
    whether(
        &asking(&format!("{{id: s, type: str, size: 2}}, {TEXT}")),
        "02 'acab' 00 | 01 'acab' 00 | 02 'ac12' 00 | 03 'acab' 00",
        r#"
        x == "ab" => true false false false
        x == "ab\0" => false true false false
        x == "" => false false false false
        x != "ab" => false true true true
        x == s or x > s => false false false false
        x.length == 2 => true false true false
        x.length == 0 => false false false true
        x.substring(1, 2) == "b" => true true false false
        x.reverse == "ba" => true false false false
        x + s == "abac" => true false false false
        x.as<str> == "ab" => true false false false
        [x, "aa"].min == "aa" => true true false -
        [x, "aa"].max == "ab" => true false false -
        x.to_i == 12 and x.to_i(16) == 18 => - - true false
        "#,
    );
    let on = format!("{TEXT}, {{id: z, type: {{switch-on: x, cases: {{'\"ab\"': u2, _: u1}}}}}}");
    reads(
        &described(&on, ""),
        r#"02 'ab' 00 0102 => {"n":2,"x":"ab","z":513}"#,
    );
    whether(
        &asking("{id: x, type: {switch-on: n, cases: {1: strz, 2: strz}}}"),
        "02 'abc' 00 | 03 'abc' 00",
        "x == \"abc\" => true false\nx == \"\" => false false",
    );
    // It is read in the encoding of its type.
    let types = "
  wide:
    meta: {encoding: UTF-16LE}
    seq: [{id: x, size: 6, type: {switch-on: _root.n, cases: {1: str, 2: strz}}}, {id: q, size: 0, if: 'x == \"ab\" and x.length == 2'}]
";
    reads(
        &described("{id: w, type: wide}", types),
        r#"
        02 6100 6200 0000 => {"n":2,"w":{"x":"ab","q":""}}
        01 6100 6200 0000 => {"n":1,"w":{"x":"ab\u0000"}}
        "#,
    );
    // Strings beside a number have no sort in common, nor do those in two
    // encodings, which only a model says.
    let refusal = ["t/same: expr/a structure compared with a string"];
    let compared = |types: &str| {
        let field =
            format!("{{id: x, size: 2, type: {{switch-on: n, cases: {{1: str, 2: {types}}}}}}}");
        library(&asking(&field).replace('$', "x == \"ab\""))
    };
    assert_eq!(made(&compared("u1")).unwrap_err(), refusal);
    let mut two = compared("strz");
    let What::Switch(choice) = &mut two.roots[0].seq[1].what else {
        panic!("a choice of types");
    };
    let What::Str { encoding, .. } = &mut choice.cases[1].1 else {
        panic!("a string");
    };
    *encoding = Some("UTF-16LE".into());
    assert_eq!(made(&two).unwrap_err(), refusal);
}

#[test]
fn an_element_that_is_a_choice_of_strings_is_a_string() {
    let many =
        "{id: x, size: 2, type: {switch-on: _index, cases: {0: str, 1: strz, 3: str}}, REPEAT}";
    let input = "01 'bcb' 00 'zzab'";
    whether(
        &asking(&many.replace("REPEAT", "repeat: expr, repeat-expr: 4")),
        input,
        r#"
        x[0] == "bc" and x[1] == "b" and x[n] == "b" => true
        x[n] < x[n - 1] => true
        x[3] == "ab" and x.last == "ab" => true
        x.min == "ab" and x.max == "bc" => true
        x[0] + x[1] == "bcb" => true
        x[0].substring(1, 2) == "c" => true
        # The bytes that no case reads are no string.
        x[2] == "zz" or x[2] == "b" => false
        "#,
    );
    let until = |end: &str| {
        asking(&many.replace("REPEAT", &format!("repeat: until, repeat-until: '{end}'")))
    };
    whether(&until("_.length == 1"), input, "x.size == 2 => true");
    whether(&until("_ == \"ab\""), input, "x.size == 4 => true");
    // As long as the one before it is, and one more.
    let grows = many.replace(
        "size: 2",
        "size: '_index == 0 ? 1 : x[_index - 1].length + 1'",
    );
    reads(
        &described(&grows.replace("REPEAT", "repeat: expr, repeat-expr: 2"), ""),
        r#"01 'abc' => {"n":1,"x":["a","bc"]}"#,
    );
}

// Casts.

#[test]
fn a_number_is_seen_as_another_wherever_it_comes_from() {
    // What a cast gives is drawn in `numbers`: here, of the elements of a
    // list, of what is written, and of a field of one of two types.
    whether(
        &asking(
            "{id: x, type: f4}, {id: y, type: f8}, {id: a, type: {switch-on: n, cases: {3: s8, _: u8}}}",
        ),
        "03 f4:1.5 00*8 ff*8 | 04 f4:1.5 00*8 ff*8",
        "
        (0.1 + y).as<f4> > 0.1 and (0.1 + y).as<f4>.as<f8> != 0.1 => true true
        [0.1 + y, 1].as<f4[]>.first > 0.1 and [0.1 + y, 1].as<f4[]>[n - n] > 0.1 => true true
        x.as<u1> == 1 and (x * 2).as<u1> == 3 and (-x).as<s1> == -1 => true true
        a.as<f4> == -1.0 => true false
        a.as<f4> == 18446744073709551616.0 => false true
        16777217.as<f4> == 16777216 => true true
        [n, 1].as<f4[]>[n - n] / 2 == 1.5 => true false
        [n, 1].as<f4[]>.first / 2 == 1.5 => true false
        [n, 1].as<f8[]>.max / 2 == 1.5 => true false
        ",
    );
}

#[test]
fn a_number_seen_as_a_condition_or_as_bits_is_what_it_is() {
    // Neither is zero, one is no number, and all are, but for the last that
    // 64 bits do not hold: that is not zero.
    let fields = "{id: f, type: f8}, {id: u, type: u8}, {id: s, type: s1}, {id: x, type: b1}, {id: k, type: b7}";
    whether(
        &asking(fields),
        "03 00*6 e03f 00*7 80 ff 82 | 03 00*6 f87f 01 00*7 02 ff | 03 00*7 80 00*8 00 00 | 03 00*8 ff*8 01 00",
        "
        f.as<bool> => true true false false
        u.as<bool> => true true false true
        s.as<bool> => true true false true
        x.as<bool> and x.as<b1> => true true false false
        k.as<b1le> and k.as<b1le> == true => true true false false
        [s, 0].as<bool[]>.first == true => true true false true
        (u + n - 3).as<bool> => true true false true
        [s, 0].as<bool[]>[n - 3] => true true false true
        not (s.as<bool> == false) => true true false true
        (u + s).as<bool> => true true false true
        (u + 1).as<bool> => true true true true
        # What eight bytes hold, whatever the number of bits.
        (n + 6).as<b3> == 9 => true true true true
        (n + 6).as<b12le> + 1 == 10 => true true true true
        (n - 4).as<b3> == 18446744073709551615 => true true true true
        [n + 6, 1].as<b3[]>.max == 9 => true true true true
        ",
    );
    // It is a condition for what chooses on it, and is counted as one.
    reads(
        &described(
            "{id: c, type: {switch-on: n.as<bool>, cases: {true: u1, false: u2}}}, \
             {id: l, size: 1, repeat: until, repeat-until: _index.as<bool>}, {id: r, size: n.as<bool>.to_i + 1}",
            "",
        ),
        r#"
        02 07 'abcd' => {"n":2,"c":7,"l":["61","62"],"r":"6364"}
        00 0701 'abcd' => {"n":0,"c":263,"l":["61","62"],"r":"63"}
        "#,
    );
}

#[test]
fn a_cast_to_what_says_less_changes_nothing() {
    let types = "
  sub: {seq: [{id: q, type: u1}, {id: r, type: u1, if: _io.size > 2}]}
  of: {params: [{id: s, type: struct}, {id: i, type: io}], seq: [{id: v, size: s._io.size - i.pos}]}
instances:
  w: {io: s._io.as<io>, pos: 1, type: u1}
  v: {io: 's.as<struct>._io', pos: 2, type: u1}
";
    let seq = "{id: s, type: sub, size: 3}, {id: x, size: 2, type: {switch-on: n, cases: {1: one, _: one}}}, \
               {id: l, type: sub, size: 1, repeat: expr, repeat-expr: 2}, \
               {id: h, type: 'of(s.as<struct>, x.as<struct>._io.as<io>)'}, {id: same, size: 0, if: '$'}";
    let input = "01 0506'.' 07'.' 08 09 '..'";
    whether(
        &described(seq, types),
        input,
        "
        s.as<struct>._io.size == 3 and s._io.as<io>.size == 3 => true
        s._io.as<io>.as<any>.as<io>.pos == 2 => true
        s.as<any>.as<sub>.q == 5 and s.as<struct>.as<sub>.q == 5 => true
        x.as<struct>._io.size == 2 and x.as<any>.as<one>.a == 7 => true
        l.as<struct[]>.size == 2 and l.as<struct[]>[1]._io.size == 1 => true
        [s, l[0]].as<struct[]>[0]._io.size == 3 => true
        n.as<any>.as<u1> == 1 and _io.as<io>.size == 10 => true
        ",
    );
    // Handed so, and an instance is read in a stream that is seen as one.
    reads(
        &described(seq, types),
        &format!(
            r#"false => {input}
            => {{"n":1,"s":{{"q":5,"r":6}},"x":{{"a":7}},"l":[{{"q":8}},{{"q":9}}],"h":{{"v":"2e2e"}},"w":6,"v":46}}"#
        ),
    );
    // An element of an array seen as another is the element seen so. Of all
    // the elements together a cast is refused, unless it is to what they are.
    whether(
        &asking("{id: l, type: u1, repeat: expr, repeat-expr: 3}, {id: o, type: one, size: 2, repeat: expr, repeat-expr: 2}"),
        "01 050007 0809 0a0b",
        "
        l.as<u2[]>[0] == 5 and l.as<f4[]>[0] / 2 == 2.5 => true
        l.as<bool[]>[n - 1] and l.as<bool[]>.first == true => true
        l.as<s8[]>.last == 7 and l.as<u2[]>.size == 3 => true
        o.as<struct[]>[1]._io.size == 2 and o.as<one[]>[n].a == 10 and o.as<one[]>.last.a == 10 => true
        l.as<bool[]>[1] or l.as<u2[]>[1] == 5 => false
        l.as<u1[]>.max == 7 => true
        l.as<u2[]>.max == 7 => refused: t/same: expr/cast to an array
        ",
    );
}

// Parameters of any type.

#[test]
fn a_parameter_of_any_type_is_what_it_is_handed() {
    // A field of each sort, and a type that is handed one of them.
    let source = "
meta: {id: t, endian: le, encoding: UTF-8, bit-endian: be}
seq:
  - {id: n, type: u1}
  - {id: f, type: f4}
  - {id: s, type: str, size: 2}
  - {id: l, type: u1, repeat: expr, repeat-expr: 2}
  - {id: bit, type: b1}
  - {id: bits, type: b7}
  - {id: o, type: one, size: 3}
  - {id: ls, type: one, size: 1, repeat: expr, repeat-expr: 2}
  - {id: x, size: 2, type: {switch-on: n, cases: {3: one, _: u2}}}
  - {id: u, type: u8}
  - {id: q, type: 'taker(ARG)'}
types:
  one: {seq: [{id: a, type: u1}], instances: {b: {value: a + 1}}}
  taker: {params: [{id: p, type: any}], seq: [{id: same, size: 0, if: '$'}]}
";
    table(
        r#"
        n => p.as<u1> == 3 and p.as<f4> / 2 == 1.5 and p.as<bool> => true
        n => p.as<u1> == 4 => false
        n + 1 => p.as<u2> == 4 => true
        n - 3 => p.as<bool> => false
        u => p.as<u8> > 1 => true
        -1 => p.as<s1> == -1 => true
        f => p.as<f4> == 1.5 => true
        f => p.as<f4> == 1 => false
        n + 0.5 => p.as<f8> == 3.5 => true
        s => p.as<str> == "ab" and p.as<str>.length == 2 => true
        s => p.as<str> == "ac" => false
        s + "c" => p.as<str> == "abc" => true
        "c" => p.as<str> < "d" => true
        [1, 2] => p.as<bytes>.length == 2 => true
        bit => p.as<bool> => true
        n == 3 => p.as<bool> => true
        n != 3 => p.as<bool> => false
        bits => p.as<b7> == 2 => true
        l => p.as<u1[]>[1] == 6 and p.as<u1[]>.size == 2 and p.as<u1[]>.last == 6 => true
        l => p.as<u1[]>[0] == 6 => false
        l[n - 2] => p.as<u1> == 6 => true
        [n, 4] => p.as<u1[]>.first == 3 => true
        o => p.as<one>.a == 7 and p.as<one>.b == 8 and p.as<struct>._io.size == 3 => true
        o => p.as<any>.as<one>.a == 7 => true
        o => p.as<one>.a == 8 => false
        o._io => p.as<io>.size == 3 => true
        o._io => p.as<io>.size == 4 => false
        ls => p.as<one[]>[1].a == 11 and p.as<one[]>.first.b == 11 => true
        ls[1] => p.as<one>.a == 11 => true
        _root => p.as<t>.n == 3 => true
        # One type of a choice between a structure and a number.
        x => p.as<one>.a == 12 => true
        "#,
        |cells| {
            let plan = lowered(&source.replace("ARG", cells[0]).replace('$', cells[1]));
            same(&plan, b"\x03\x00\x00\xc0?ab\x05\x06\x82\x07\x08\x09\x0a\x0b\x0c\x0d\xff\xff\xff\xff\xff\xff\xff\xff")
        },
    );
}

#[test]
fn a_type_is_written_for_each_list_of_sorts_that_it_is_handed() {
    // `loose` is not read, and hands nothing: a type that is not read has no
    // rule for a sort of its own.
    let types = "
  loose: {params: [{id: p, type: any}], seq: [{id: v, type: taker(p)}]}
  outer: {params: [{id: p, type: any}], seq: [{id: i, type: inner(p)}]}
  inner: {params: [{id: p, type: any}], seq: [{id: v, type: taker(p)}, {id: w, type: taker(n)}], instances: {n: {value: 1}}}
  again:
    params: [{id: p, type: any}, {id: k, type: u1}]
    seq: [{id: v, size: 0, if: p.as<one>.a == 2}, {id: inside, type: held}, {id: next, type: 'again(p, k - 1)', if: k > 0}]
    types: {held: {seq: [{id: v, type: u1, if: _parent.p.as<one>.a == 2}]}}
";
    // The rules of the plan but the first, and the data of nine bytes or
    // less.
    table(
        r#"
        # Handed one sort everywhere, it is one type.
        {id: x, type: taker(n)}, {id: y, type: taker(n + 1)}, {id: z, type: 'taker(x.v)', repeat: expr, repeat-expr: 2}
            => taker; {"n":1,"x":{"v":2},"y":{"v":3},"z":[{"v":4},{"v":5}]}
        # The first case of a choice comes before the others.
        {id: x, type: {switch-on: n, cases: {1: taker(n), _: 'taker("a")'}}} => taker taker<str>; {"n":1,"x":{"v":2}}
        {id: x, type: taker(n)}, {id: z, size: x.as<taker>.v} => taker; {"n":1,"x":{"v":2},"z":"0304"}
        # Structures of two types are of one sort.
        {id: a, type: one}, {id: b, type: two}, {id: x, type: taker(a)}, {id: y, type: taker(b)},
          {id: z, type: 'taker("a")'}, {id: w, type: taker(n)}, {id: v, type: 'taker("b" + "c")'} => one taker taker<s8le> taker<str> two;
            {"n":1,"a":{"a":2},"b":{"a":3,"c":4},"x":{"v":5},"y":{"v":6},"z":{"v":7},"w":{"v":8},"v":{"v":9}}
        # What hands on what it is handed hands what that is.
        {id: a, type: one}, {id: x, type: outer(n)}, {id: y, type: outer(a)}
          => inner inner<struct> one outer outer<struct> taker taker<struct>;
            {"n":1,"a":{"a":2},"x":{"i":{"v":{"v":3},"w":{"v":4}}},"y":{"i":{"v":{"v":5},"w":{"v":6}}}}
        # Itself, and through the types that are read inside it.
        {id: a, type: one}, {id: x, type: 'again(a, n)'} => again again::held one;
            {"n":1,"a":{"a":2},"x":{"v":"","inside":{"v":3},"next":{"v":"","inside":{"v":4}}}}
        "#,
        |cells| {
            let source = described(cells[0], types);
            let rules = &lowered(&source).plan.rules[1..];
            let mut names: Vec<String> = rules
                .iter()
                .map(|rule| rule.name.replace("t::", ""))
                .collect();
            names.sort();
            format!(
                "{}; {}",
                names.join(" "),
                read(&source, &[1, 2, 3, 4, 5, 6, 7, 8, 9])
            )
        },
    );
}

#[test]
fn a_type_is_written_for_no_more_lists_than_a_bound() {
    // As many as there are ways to hand three values, each of five sorts.
    // One of them is that of the type itself.
    let ways = |count: usize| {
        let sorts = ["n", "0.5", "\"a\"", "n == 1", "_io"];
        let field = |way: usize| {
            let [a, b, c] = [way % 5, way / 5 % 5, way / 25].map(|sort| sorts[sort]);
            format!("{{id: x{way}, type: 'takes({a}, {b}, {c})'}}")
        };
        let any = "{id: a, type: any}, {id: b, type: any}, {id: c, type: any}";
        let types = format!("  takes: {{params: [{any}], seq: [{{id: v, type: u1}}]}}\n");
        described(
            &(0..count).map(field).collect::<Vec<_>>().join(", "),
            &types,
        )
    };
    let input: Vec<u8> = (0..MAX_COPIES as u8 + 2).collect();
    let found = plan::run(&lowered(&ways(MAX_COPIES + 1)).plan, &input).unwrap();
    assert_eq!(found.expect("a match").end, input.len());
    let past = "type/more than 64 copies of types that are handed values of any type";
    assert_eq!(refused(&ways(MAX_COPIES + 2)), [format!("t/x65: {past}")]);
    // A type that hands itself more each time ends there too.
    let types = "  grows: {params: [{id: p, type: any}], seq: [{id: v, type: u1}, {id: next, type: 'grows([p])', if: v > 0}]}\n";
    let refusal = refused(&described("{id: x, type: grows(n)}", types));
    assert!(
        refusal.len() == 1 && refusal[0].ends_with(past),
        "{refusal:?}"
    );
    // A value is handed on through no more types than another bound: the
    // type past it is the first that does not know what it is handed.
    let chain = |count: usize| {
        let handing = |place| {
            format!(
                "  c{place}: {{params: [{{id: p, type: any}}], seq: [{{id: v, type: c{}(p)}}]}}\n",
                place + 1
            )
        };
        let types: String = (1..count).map(handing).collect();
        let last = format!(
            "  c{count}: {{params: [{{id: p, type: any}}], seq: [{{id: v, type: u1, if: p.as<u1> == 1}}]}}\n"
        );
        described("{id: x, type: c1(n)}", &(types + &last))
    };
    let past = format!(
        "t::c{}/v: expr/parameter that is not an integer",
        MAX_PASSES + 1
    );
    assert_eq!(refused(&chain(MAX_PASSES + 1)).last(), Some(&past));
}

#[test]
fn a_copy_is_the_type_that_is_handed_and_seen() {
    // The structure around, the one that is handed, and an array of them.
    let types = "
  holds: {params: [{id: p, type: any}], seq: [{id: v, type: u1}, {id: b, type: body}]}
  body: {seq: [{id: c, type: u1, if: _parent.v == 3}]}
  told: {params: [{id: of, type: holds}], seq: [{id: v, type: u1, if: of.v == 5}]}
  all: {params: [{id: of, type: 'taker[]'}], seq: [{id: v, size: 'of[1].v'}]}
";
    reads(
        &described(
            "{id: a, type: one}, {id: x, type: holds(n)}, {id: y, type: holds(a)}, {id: z, type: told(x)}, {id: w, type: told(y)}",
            types,
        ),
        r#"01 02 0304 05 06 => {"n":1,"a":{"a":2},"x":{"v":3,"b":{"c":4}},"y":{"v":5,"b":{}},"z":{},"w":{"v":6}}"#,
    );
    reads(
        &described(
            "{id: x, type: 'taker(\"a\")'}, {id: y, type: taker(n), repeat: expr, repeat-expr: 2}, {id: z, type: 'all(y.as<taker[]>)'}",
            types,
        ),
        r#"01 02 0301 'a' => {"n":1,"x":{"v":2},"y":[{"v":3},{"v":1}],"z":{"v":"61"}}"#,
    );
    // A cast is to the one that is read.
    whether(
        &asking(
            "{id: a, type: one}, {id: x, type: taker(n)}, {id: y, type: taker(a), repeat: expr, repeat-expr: 2}",
        ),
        "01 02 03 0405",
        "
        x.as<taker>.v == 3 and y[1].as<taker>.v == 5 and y.as<taker[]>[0].v == 4 => true
        y[0].as<struct>.as<taker>.p.as<one>.a == 2 and x.p.as<u1> == 1 => true
        ",
    );
    // Which one is read is said by the file here. Handed one sort in both,
    // it is one type.
    reads(
        &described(
            "{id: a, type: one}, {id: x, type: {switch-on: n, cases: {1: taker($), 2: taker(a), 3: one}}}, {id: z, size: x.as<taker>.v}",
            "",
        ),
        r#"
        n => 02 02 01 '.' => refused: t/z: expr/cast to a type that is handed values of several sorts
        a => 02 02 01 '.' => {"n":2,"a":{"a":2},"x":{"v":1},"z":"2e"}
        => 03 02 01 => no match
        "#,
    );
}

#[test]
fn a_description_that_is_imported_is_handed_values_of_any_type() {
    let first = "
meta: {id: t, imports: [other]}
seq: [{id: n, type: u1}, {id: x, type: other(n)}, {id: y, type: other(x)}, {id: z, size: 0, if: x.as<other>.v == 2 and y.as<other>.v == 3}]
types: {nested: {seq: [{id: v, type: u1}]}}
";
    let other = "
meta: {id: other}
params: [{id: p, type: any}]
seq: [{id: v, type: u1}, {id: w, type: nested}, {id: k, type: 'other::nested'}]
types: {nested: {seq: [{id: v, size: 1}]}}
";
    let both = made(&libraries(&[first, other], &[&[1], &[]])).unwrap();
    assert_eq!(
        found(&both, b"\x01\x02ab\x03cd"),
        r#"{"n":1,"x":{"v":2,"w":{"v":"61"},"k":{"v":"62"}},"y":{"v":3,"w":{"v":"63"},"k":{"v":"64"}},"z":""}"#
    );
}
