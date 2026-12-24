//! What `valid` says of what is not an integer: a structure, bytes and
//! strings in an order, a float. The plans are run on bytes by the
//! reference engine.

use trame_core::plan;
use trame_testing::drawn::{Choices, drawn};
use trame_testing::lowering::{lowered, reads, refuses};
use trame_testing::tag;

/// A description with these keys, a number and a counted string as types.
const STRUCTURES: &str = "{meta: {id: t}, $, types: {num: {seq: [{id: value, type: u1}]}, text: {seq: [{id: len, type: u1}, {id: body, size: len, type: str, encoding: ASCII}]}}}\n";

#[test]
fn what_holds_of_a_structure_is_said_by_an_expression() {
    reads(
        STRUCTURES,
        r#"
        # The number of one, the string of the other.
        seq: [{id: count, type: num, valid: {expr: _.value >= 1 and _.value <= 3}}, {id: magic, type: text, valid: {expr: _.body == "abc" or _.body == "x"}}]
          => 02 03 'abc' => {"count":{"value":2},"magic":{"len":3,"body":"abc"}}
        => 03 01 'x' => {"count":{"value":3},"magic":{"len":1,"body":"x"}}
        => 00 03 'abc' => no match
        => 04 03 'abc' => no match
        => 02 03 'abd' => no match
        => 02 02 'ab' => no match
        # It may name the field it is on, which is read by then, and what is
        # worked out from it.
        seq: [{id: raw, type: num, valid: {expr: kind != 0}}, {id: again, type: num, valid: {expr: again.value == raw.value}}],
            instances: {kind: {value: 'raw.value == 5 ? 1 : raw.value == 6 ? 2 : 0'}} => 0505 => {"raw":{"value":5},"again":{"value":5}}
        => 0606 => {"raw":{"value":6},"again":{"value":6}}
        => 0707 => no match
        => 0506 => no match
        # Every one of a repetition is held to it: each is above the one before.
        seq: [{id: items, type: num, repeat: eos, valid: {expr: '_index == 0 or _.value > items[_index - 1].value'}}]
          => 010205 => {"items":[{"value":1},{"value":2},{"value":5}]}
        => 010202 => no match
        => 0302 => no match
        # And only where one is read.
        seq: [{id: kind, type: u1}, {id: body, type: {switch-on: kind, cases: {1: num, 2: text}}, if: kind != 0,
            valid: {expr: 'kind == 1 ? _.as<num>.value == 7 : _.as<text>.len == 2'}}, {id: last, type: u1}] => 010709 => {"kind":1,"body":{"value":7},"last":9}
        => 02 02 'ab' 09 => {"kind":2,"body":{"len":2,"body":"ab"},"last":9}
        => 010809 => no match
        => 02 01 'a' 09 => no match
        => 0008 => {"kind":0,"last":8}
        # An instance whose structure does not hold is left out.
        seq: [{id: n, type: u1}], instances: {first: {pos: 0, type: num, valid: {expr: _.value == 1}}} => 01 => {"n":1,"first":{"value":1}}
        => 02 => {"n":2}; first (t/first): the bytes at its position do not match
        "#,
    );
    // It is not compared as a whole, nor with what is not read yet.
    refuses(
        STRUCTURES,
        "
        seq: [{id: a, type: num, valid: {expr: b.value == 1}}, {id: b, type: num}] => t/a: expr/field that is not read yet
        seq: [{id: a, type: num, valid: 1}] => t/a: valid/on a structure
        seq: [{id: a, type: num, valid: {eq: 1}}] => t/a: valid/on a structure
        seq: [{id: a, type: num, valid: {min: 1}}] => t/a: valid/on a structure
        seq: [{id: a, type: num, valid: {max: 1}}] => t/a: valid/on a structure
        seq: [{id: a, type: num, valid: {any-of: [1, 2]}}] => t/a: valid/on a structure
        seq: [{id: a, type: num, valid: {in-enum: true}}] => t/a: valid/on a structure
        ",
    );
}

#[tag(drawn)]
#[test]
fn the_order_of_bytes_is_that_of_their_first_byte_that_differs() {
    // Values of a few bytes against bounds of a few, the least and the
    // greatest byte there is among them, one bound alone or both.
    drawn(300, 40, |c| {
        let one = |c: &mut Choices, most: usize| -> Vec<u8> {
            let count = 1 + c.below(most);
            (0..count).map(|_| c.pick(&[80, 0, 1, 254, 255])).collect()
        };
        let (low, high) = (one(c, 3), one(c, 3));
        let sides = c.pick(&[(true, false), (false, true), (true, true)]);
        let mut valid = Vec::new();
        if sides.0 {
            valid.push(format!("min: '{low:?}'"));
        }
        if sides.1 {
            valid.push(format!("max: '{high:?}'"));
        }
        let valid = valid.join(", ");
        let plan = lowered(&format!("{{meta: {{id: t}}, seq: [{{id: len, type: u1}}, {{id: foo, size: len, valid: {{{valid}}}}}]}}")).plan;
        for _ in 0..12 {
            // Often what the bound starts with.
            let mut value = c.pick(&[&low, &high]).clone();
            value.truncate(c.below(4));
            let more = one(c, 2);
            value.extend(more.iter().skip(c.below(3)));
            let within = (!sides.0 || value >= low) && (!sides.1 || value <= high);
            let input = [&[value.len() as u8], &value[..]].concat();
            assert_eq!(
                plan::run(&plan, &input).unwrap().is_some(),
                within,
                "{valid}: {value:?}"
            );
        }
    });
}

#[test]
fn bytes_and_strings_are_held_between_a_least_and_a_greatest_value() {
    reads(
        "{meta: {id: t}, seq: [{id: $}\n",
        r#"
        # What the suite of Kaitai asks: bytes that start with the least are
        # above it, and a greater byte is above whatever the length.
        len, type: u1}, {id: foo, size: len, valid: {min: '[80]', max: '[80, 49]'}}] => 02 'P1' => {"len":2,"foo":"5031"}
        => 01 'P' => {"len":1,"foo":"50"}
        => 03 'P0' ff => {"len":3,"foo":"5030ff"}
        => 02 'PA' => no match
        => 00 => no match
        => 01 'O' => no match
        => 03 'P1' 00 => no match
        => 01 'Q' => no match
        # The same of a string.
        foo, size: 2, type: str, encoding: ASCII, valid: {min: '"P"', max: '"P1"'}}] => 'P1' => {"foo":"P1"}
        => 'P0' => {"foo":"P0"}
        => 'PA' => no match
        => 'O9' => no match
        => 'Q0' => no match
        => 'P2' => no match
        foo, type: strz, encoding: UTF-8, valid: {min: '"P"', max: '"P1"'}}] => 'P' 00 => {"foo":"P"}
        => 'P1' 00 => {"foo":"P1"}
        => 'P10' 00 => no match
        => 00 => no match
        => 'P' c3a900 => no match
        # A character that is not ASCII is above any that is.
        foo, type: strz, encoding: UTF-8, valid: {min: '"P"'}}] => 'P' c3a900 => {"foo":"Pé"}
        => c3a900 => {"foo":"é"}
        # Nothing is below the empty string, and it alone is not above it.
        foo, type: strz, encoding: UTF-8, valid: {max: '""'}}] => 00 => {"foo":""}
        => 0100 => no match
        foo, type: strz, encoding: UTF-8, valid: {min: '""'}}] => 00 => {"foo":""}
        => 0100 => {"foo":"\u0001"}
        foo, type: strz, encoding: UTF-8, valid: {min: '"P"', max: '""'}}] => 00 => no match
        # After bits that leave a byte unfinished, in every round of a
        # repetition, and only where the field is read.
        flag, type: b4}, {id: one, size: 1, valid: {min: '[0x61]'}}, {id: pairs, size: 2, repeat: expr, repeat-expr: 2, valid: {max: '[0x62, 0x62]'}},
            {id: last, size: 1, if: flag == 1, valid: {max: '[0x30]'}}] => 10 'aaabb0' => {"flag":1,"one":"61","pairs":["6161","6262"],"last":"30"}
        => 20 'zaabb' => {"flag":2,"one":"7a","pairs":["6161","6262"]}
        => 10 '`aabb0' => no match
        => 10 'aaabc0' => no match
        => 10 'abcbb0' => no match
        => 10 'aaabb1' => no match
        # An instance whose bytes are out of order is left out.
        n, type: u1}], instances: {first: {pos: 0, size: 1, valid: {max: '[1]'}}} => 01 => {"n":1,"first":"01"}
        => 02 => {"n":2}; first (t/first): the bytes at its position do not match
        "#,
    );
    // The value is without its terminator and its padding.
    reads(
        "{meta: {id: t}, seq: [{id: foo, $, valid: {min: '[98]', max: '[99]'}}, {id: last, type: u1}]}\n",
        r#"
        terminator: 0 => 'b' 0007 => {"foo":"62","last":7}
        => 'bz' 0007 => {"foo":"627a","last":7}
        # What follows the terminator is not compared.
        => 'c' 0063 => {"foo":"63","last":99}
        => 'a' 0007 => no match
        => 'ca' 0007 => no match
        => 0007 => no match
        => 'd' 0007 => no match
        # A terminator that is part of the value puts it above.
        terminator: 0, include: true => 'b' 0007 => {"foo":"6200","last":7}
        => 'c' 0007 => no match
        # A size, with padding that is taken off: `c` and nothing more.
        size: 3, pad-right: 0x20 => 'c  ' 07 => {"foo":"63","last":7}
        => 'b z' 07 => {"foo":"62207a","last":7}
        => 'c !' 07 => no match
        => '   ' 07 => no match
        # A size, a terminator and padding: the terminator is looked for first.
        size: 3, terminator: 0, pad-right: 0x20 => 'c' 00 'z' 07 => {"foo":"63","last":7}
        => 'c  ' 07 => {"foo":"63","last":7}
        => 'cz' 0007 => no match
        "#,
    );
    // A bound that is not of the same sort, or not of a known encoding.
    refuses(
        "{meta: {id: t}, seq: [{id: number, type: u1}, {id: foo, size: 2, valid: $}]}\n",
        r#"
        {min: number} => t/foo: valid/on bytes with other than a constant
        {max: '"a"'} => t/foo: valid/on bytes with other than a constant
        {min: '[97]'}, type: str, encoding: ASCII => t/foo: valid/on a string with other than a constant
        {min: '"a"'}, type: str, encoding: KOI8-U => t/foo: encoding/KOI8-U
        {min: '"a"'}, type: str => t/foo: encoding/none for a string that is compared
        "#,
    );
    // The longest bound that is written out, and a longer one, which the
    // value is compared with once it is read.
    for len in [64, 65] {
        let source = format!(
            "{{meta: {{id: t}}, seq: [{{id: foo, size: {len}, valid: {{max: '{:?}'}}}}]}}\n",
            vec![7; len]
        );
        let (most, last) = ("07".repeat(len), "07".repeat(len - 1));
        reads(
            &source,
            &format!("{most} => {{\"foo\":\"{most}\"}}\n{last}08 => no match"),
        );
    }
}

/// Floats of four bytes around every place where the order could break: both
/// zeros, the least and the greatest of each sign, neighbours of the bounds,
/// both infinities and what is not a number.
fn singles() -> Vec<f32> {
    let mut all = vec![
        0.0,
        f32::MIN_POSITIVE,
        f32::MAX,
        f32::INFINITY,
        f32::from_bits(1),
        f32::from_bits(0x007f_ffff),
    ];
    for near in [0.1_f32, 0.25, 0.375, 1.0, 3.0, 16_777_216.0] {
        all.extend([near.next_down(), near, near.next_up()]);
    }
    all.extend([0x7fc0_0000, 0x7f80_0001, 0x7fff_ffff].map(f32::from_bits));
    let negative: Vec<f32> = all.iter().map(|value| -value).collect();
    all.extend(negative);
    all
}

#[test]
fn the_order_of_floats_is_that_of_the_numbers_they_are() {
    // Bounds that a float of four bytes is, and that none is: 0.1, and
    // numbers past the greatest of them.
    for text in [
        "0.25",
        "-0.25",
        "0.1",
        "-0.1",
        "0.0",
        "-0.0",
        "0",
        "1",
        "-3",
        "16777217",
        "1.0e+39",
        "-1.0e+39",
        "1.0e-46",
        "3.4028234663852886e+38",
    ] {
        let bound: f64 = text.parse().unwrap();
        for ty in ["f4", "f8"] {
            let plans = [format!("min: {text}"), format!("max: {text}"), format!("eq: {text}"), format!("any-of: [7.5, {text}]")]
                .map(|valid| lowered(&format!("{{meta: {{id: t, endian: be}}, seq: [{{id: foo, type: {ty}, valid: {{{valid}}}}}]}}")).plan);
            let holds = |input: &[u8]| {
                plans
                    .each_ref()
                    .map(|plan| plan::run(plan, input).unwrap().is_some())
            };
            // Of eight bytes, every bound is a float, and has neighbours.
            let wide = match ty {
                "f4" => vec![],
                _ => vec![
                    bound,
                    bound.next_down(),
                    bound.next_up(),
                    f64::MAX,
                    f64::MIN,
                    f64::from_bits(1),
                ],
            };
            for value in singles().into_iter().map(f64::from).chain(wide) {
                let found = match ty {
                    "f4" => holds(&(value as f32).to_be_bytes()),
                    _ => holds(&value.to_be_bytes()),
                };
                assert_eq!(
                    found,
                    [
                        value >= bound,
                        value <= bound,
                        value == bound,
                        value == bound
                    ],
                    "{ty} {value:e} and {text}"
                );
            }
        }
    }
}

#[test]
fn a_float_is_compared_wherever_it_is_read() {
    reads(
        "{meta: {id: t, endian: le}, seq: [{id: $}\n",
        r#"
        # What the suite of Kaitai asks: 0.5 is above 0.375. The same in the
        # other order of bytes.
        foo, type: f4, valid: {min: 0.25, max: 0.375}}] => f4:0.25 => {"foo":0.25}
        => f4:0.375 => {"foo":0.375}
        => f4:0.5 => no match
        => f4:0.24999999 => no match
        => f4be:0.25 => no match
        foo, type: f8be, valid: {min: 0.25, max: 0.375}}] => f8be:0.3125 => {"foo":0.3125}
        => f8be:0.37500000000000006 => no match
        => f8:0.3125 => no match
        foo, type: f8, valid: {any-of: [7.5, 1]}}] => f8:7.5 => {"foo":7.5}
        # Every round of a repetition, a field that is read or not, and other
        # fields kept all the while. The second round is out, then the last.
        count, type: u1}, {id: values, type: f4, repeat: expr, repeat-expr: count, valid: {min: 1}}, {id: last, type: f8, if: count == 2, valid: 0.5}, {id: after, type: u1, valid: count}]
          => 02 f4:1 f4:2.5 f8:0.5 02 => {"count":2,"values":[1,2.5],"last":0.5,"after":2}
        => 01 f4:4 01 => {"count":1,"values":[4],"after":1}
        => 02 f4:1 f4:0.5 f8:0.5 02 => no match
        => 02 f4:1 f4:2.5 f8:-0.5 02 => no match
        # An instance whose float is not what it must be is left out.
        n, type: u4}], instances: {first: {pos: 0, type: f4, valid: {max: 1.0}}} => f4:1 => {"n":1065353216,"first":1}
        => f4:2 => {"n":1073741824}; first (t/first): the bytes at its position do not match
        # An integer that is a float, and one that is taken for the nearest.
        foo, type: f8, valid: -9007199254740992}] => f8:-9007199254740992 => {"foo":-9007199254740992}
        => f8:-9007199254740990 => no match
        foo, type: f8, valid: 9007199254740993}] => f8:9007199254740992 => {"foo":9007199254740992}
        => f8:9007199254740994 => no match
        # An expression that does not name the float holds or not.
        n, type: u1}, {id: foo, type: f4, valid: {expr: n == 1}}] => 01 f4:0 => {"n":1,"foo":0}
        => 02 f4:0 => no match
        "#,
    );
    refuses(
        "{meta: {id: t, endian: be}, seq: [{id: foo, type: f8, valid: {$}}, {id: other, type: u1}]}\n",
        "min: other => t/foo: expr/field that is not read yet\nin-enum: true => t/foo: valid/in-enum on a float",
    );
}
