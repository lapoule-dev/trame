//! Numbers of eight bytes without a sign lowered: what is asked of `2^63` and
//! more, written as a plan and read by the reference engine. What an
//! expression of them is worth is drawn in `numbers`.

use trame_core::lower::lower;
use trame_testing::lowering::{data_of, held, library, lowered, reads, refuses, shown, whether};

/// Holds whether `same` is read of `2^64 - 1`, or `-1`, and of `2^63`, or
/// `-2^63`, then of 17, 7 and 0: `-` is no match.
#[track_caller]
fn of_five(source: &str, lines: &str) {
    whether(
        source,
        "ff*8 | u8:9223372036854775808 | u8:17 | u8:7 | u8:0",
        lines,
    );
}

/// Holds how many bytes the field `x` takes.
#[track_caller]
fn counts(source: &str, lines: &str) {
    held(source, lines, shown);
}

#[test]
fn a_number_of_eight_bytes_is_what_its_type_says_written_and_compared() {
    let source =
        "meta: {id: t, endian: le}\nseq: [{id: a, type: TYPE}, {id: same, size: 0, if: '$'}]\n";
    for ty in ["u8", "b64le"] {
        of_five(
            &source.replace("TYPE", ty),
            r#"
            a == 0xffff_ffff_ffff_ffff => true false false false false
            a > 9223372036854775807 => true true false false false
            a / 2 == 9223372036854775807 => true false false false false
            a.to_s == "18446744073709551615" => true false false false false
            a == "ffffffffffffffff".to_i(16) => true false false false false
            a < "9223372036854775809".to_i => false true true true true
            a.to_i > 5 => true true true true false
            f"n={a}." == "n=9223372036854775808." => false true false false false
            f"{a + a}" == "18446744073709551616" => false true false false false
            (0 - a).to_s == "-9223372036854775808" => false true false false false
            a * 1.0 > 1.8e19 => true false false false false
            # A sum past 2^64 is compared as what it is, and no match where it
            # is divided, or made a float.
            a + 1 == 18446744073709551616 => true false false false false
            (a + 1) / 3 == 6 => - false true false false
            (a + 1) % 7 == 4 => - false true false false
            (a + 1) * 1.0 == 18.0 => - false true false false
            (a - 20) * 1.0 == -3.0 => false false true false false
            # A product that 128 bits do not hold either: no match, and not the
            # number that is left of it, which would be below zero.
            a * a > 5 => - true true true false
            a * a & 0xff == 1 => true false false false false
            a * -a < 5 => - true true true true
            # A narrower type does not hold it, as for any other number.
            a.as<u4> == 17 => - - true false false
            a.as<s1> == 17 => - - true false false
            # Only where Kaitai looks for it.
            a < 100 ? a.as<s1> == 7 : a > 100 => true true false true false
            a == 0 or 100 / a == 5 => false false true false true
            # And there even when the sign of the other number is enough.
            -2 < 100 / a => true true true true -
            100 % a != -2 => true true true true -
            a / a > -5 => true true true true -
            "#,
        );
    }
    // The same 64 bits, read with a sign.
    of_five(
        &source.replace("TYPE", "s8"),
        r#"
        a.to_s == "-1" => true false false false false
        a < 18446744073709551615 => true true true true true
        a == 18446744073709551615 => false false false false false
        a.as<u8> == 18446744073709551615 => true false false false false
        a.as<u8> / 2 == 9223372036854775807 => true false false false false
        a / 2 == -1 => true false false false false
        a % 10 == 9 => true false false false false
        a * 1.0 == -1.0 => true false false false false
        "#,
    );
    // A key and a turn are of the low bits, whatever is above them.
    reads(
        "meta: {id: t, endian: le}\nseq: [{id: a, type: u8}, {id: x, size: 2, process: xor(a & 0xff)}, {id: y, size: 2, process: rol(a % 8)}]\n",
        r#"u8:9223372036854775841 'abcd' => {"a":9223372036854775841,"x":"4043","y":"c6c8"}"#,
    );
}

#[test]
fn a_number_is_no_longer_than_what_is_left_nor_a_place_before_the_start() {
    // A size, a count and a place of 2^63 and more are past the end.
    let source = "meta: {id: t, endian: le}\nseq: [{id: a, type: u8}, {id: x, $}]\ntypes: {skipped: {params: [{id: n, type: u8}], seq: [{id: y, size: n}]}}\n";
    for keys in [
        "size: a",
        "size: a - 1 + 1",
        "type: u1, repeat: expr, repeat-expr: a",
        "type: skipped(a)",
    ] {
        let lowered = lowered(&source.replace('$', keys));
        let matches = |value: u64| {
            data_of(&lowered, &[&value.to_le_bytes()[..], b"abcdefgh"].concat()) != "no match"
        };
        assert!(matches(8), "{keys}");
        for value in [
            9,
            u64::MAX / 2,
            1 << 63,
            (1 << 63) + 2,
            u64::MAX - 1,
            u64::MAX,
        ] {
            assert!(!matches(value), "{keys} {value}");
        }
    }
    let outside = "; x (t/x): its position is not in its stream";
    let lines = r#"
        u8:9 'abcdefgh' => {"a":9,"x":98}
        u8:17 'abcdefgh' => {"a":17}OUTSIDE
        u8:9223372036854775807 'abcdefgh' => {"a":9223372036854775807}OUTSIDE
        u8:9223372036854775817 'abcdefgh' => {"a":9223372036854775817}OUTSIDE
        u8:18446744073709551615 'abcdefgh' => {"a":18446744073709551615}OUTSIDE
        "#;
    reads(
        "meta: {id: t, endian: le}\nseq: [{id: a, type: u8}]\ninstances: {x: {pos: a, type: u1}}\n",
        &lines.replace("OUTSIDE", outside),
    );
}

#[test]
fn what_a_field_must_be_is_compared_as_what_it_reads() {
    let source =
        "meta: {id: t, endian: le}\nseq: [{id: a, type: TYPE, valid: $}, {id: same, size: 0}]\n";
    // Said as it is written, and no other number of the same 64 bits.
    for ty in ["u8", "b64le"] {
        of_five(
            &source.replace("TYPE", ty),
            "
            18446744073709551615 => true - - - -
            9223372036854775808 => - true - - -
            -1 => - - - - -
            {min: 7} => true true true true -
            {min: -5} => true true true true true
            {max: 7} => - - - true true
            {max: -5} => - - - - -
            {max: 9223372036854775808} => - true true true true
            {min: 9223372036854775808} => true true - - -
            {any-of: [17, 9223372036854775808, -1]} => - true true - -
            {expr: _ > 7} => true true true - -
            ",
        );
    }
    // With a sign, what is 2^63 and more is above everything.
    of_five(
        &source.replace("TYPE", "s8"),
        "
        18446744073709551615 => - - - - -
        -1 => true - - - -
        {max: 9223372036854775808} => true true true true true
        {min: 9223372036854775808} => - - - - -
        {any-of: [18446744073709551615, 7]} => - - - true -
        ",
    );
    // By a number that is read.
    whether(
        "meta: {id: t, endian: le}\nseq: [{id: a, $: a}}, {id: same, size: 0}]\n",
        "u8:9223372036854775808 u8:5 | u8:5 u8:9223372036854775808 | u8:9223372036854775808*2 | u8:7*2",
        "
        type: u8}, {id: b, type: u8, valid: {max => true - true true
        type: u8}, {id: b, type: u8, valid: {min => - true true true
        type: u8}, {id: b, type: s8, valid: {max => true true true true
        type: u8}, {id: b, type: s8, valid: {min => - - - true
        type: s8}, {id: b, type: u8, valid: {min => true true true true
        type: s8}, {id: b, type: u8, valid: {eq => - - - true
        type: s8}, {id: b, type: s8, valid: {max => - true true true
        ",
    );
}

#[test]
fn a_number_with_a_name_is_one_that_the_field_reads() {
    let enums =
        "enums: {e: {-1: minus, 5: five, 9223372036854775808: top, 18446744073709551615: all}}";
    reads(
        &format!(
            "meta: {{id: t, endian: le}}\nseq: [{{id: a, type: $, enum: e, valid: {{in-enum: true}}}}]\n{enums}\n"
        ),
        r#"
        u8 => ff*8 => {"a":{"name":"all","value":18446744073709551615}}
        => u8:9223372036854775808 => {"a":{"name":"top","value":9223372036854775808}}
        => u8:5 => {"a":{"name":"five","value":5}}
        => u8:9223372036854775809 => no match
        b64le => ff*8 => {"a":{"name":"all","value":18446744073709551615}}
        s8 => ff*8 => {"a":{"name":"minus","value":-1}}
        => u8:5 => {"a":{"name":"five","value":5}}
        => u8:9223372036854775808 => no match
        "#,
    );
    // Both in one description, each with the names of what it reads, and
    // compared with a name, as with its number.
    let both = format!(
        "meta: {{id: t, endian: le}}\nseq: [{{id: a, type: u8, enum: e}}, {{id: b, type: s8, enum: e}}, {{id: same, size: 0, if: $}}]\n{enums}\n"
    );
    reads(
        &both,
        r#"1 == 2 => ff*16 => {"a":{"name":"all","value":18446744073709551615},"b":{"name":"minus","value":-1}}"#,
    );
    whether(
        &both,
        "ff*16",
        "a == e::all => true\na == e::minus => false\nb == e::all => false\nb == e::minus => true",
    );
}

#[test]
fn a_choice_is_made_between_the_numbers_that_are_written() {
    let source = "meta: {id: t, endian: le}\nseq: [{id: a, type: TYPE}, {id: x, type: {switch-on: $, cases: {-1: s1, 5: u2, 9223372036854775808: u4, 18446744073709551615: u8, _: b24}}}]\n";
    // With a sign, the same 64 bits are -1, and those of 2^63 are none of
    // these.
    for (ty, sizes) in [("u8", ["2", "4", "8", "3"]), ("s8", ["2", "3", "1", "3"])] {
        for on in ["a", "a + 0", "a - 1 + 1", "'(true ? a : a - 1)'"] {
            let lowered = lowered(&source.replace("TYPE", ty).replace('$', on));
            let found =
                [5, 1 << 63, u64::MAX, 6].map(|value| shown(&lowered, &value.to_le_bytes()));
            assert_eq!(found, sizes, "{ty} {on}");
        }
    }
    // The first of two cases that are the same is the one.
    counts(
        "meta: {id: t, endian: le}\nseq: [{id: a, type: u8}, {id: x, type: {switch-on: a, cases: {-1: u4, 'e::all': u1, 18446744073709551615: u2}}}]\nenums: {e: {18446744073709551615: all}}\n",
        "ff*8 => 1",
    );
}

#[test]
fn a_type_chosen_by_a_value_may_have_a_sign_or_none() {
    // Which was read is known where the number is compared. A choice that no
    // case is of reads nothing, which is 0.
    let choice = "meta: {id: t, endian: le}\nseq: [{id: k, type: u1}, {id: a, type: {switch-on: k, cases: {1: u8, 2: s8, 3: u1}}$}, {id: same, size: 0IF}]\ninstances: {half: {value: a / 2}, more: {value: a}}\n";
    let inputs = "01 ff*8 | 02 ff*8 | 03 ff | 09";
    whether(
        &choice.replace("$", "").replace("IF", ", if: '$'"),
        inputs,
        r#"
        a > 5 => true false true false
        a == -1 => false true false false
        a == 18446744073709551615 => true false false false
        more > 5 => true false true false
        more == 255 => false false true false
        half == 9223372036854775807 => true false false false
        half == -1 => false true false false
        a.to_s == "18446744073709551615" => true false false false
        a.to_s == "-1" => false true false false
        a == 0 => false false false true
        "#,
    );
    // What such a field must be.
    whether(
        &choice.replace("IF", ""),
        "01 ff*8 | 02 ff*8",
        "
        , valid: 18446744073709551615 => true -
        , valid: -1 => - true
        , valid: {min: 5} => true -
        , valid: {max: 5} => - true
        ",
    );
    // By the numbers that have a name. No description gives an enum to a
    // choice, and a structure can.
    let named = choice
        .replace("$", ", valid: {in-enum: true}")
        .replace("IF", "")
        + "enums: {e: {-1: minus, 5: five, 9223372036854775808: top}}\n";
    let mut named = library(&named);
    named.roots[0].seq[1].enum_name = Some(vec!["e".into()]);
    let named = lower(&named).unwrap();
    let kinds = |value: u64| {
        [1, 2].map(|kind| {
            data_of(&named, &[&[kind][..], &value.to_le_bytes()].concat()) != "no match"
        })
    };
    assert_eq!(
        [5, u64::MAX, 1 << 63, 6].map(kinds),
        [[true, true], [false, true], [true, false], [false, false]]
    );
    // Which kind each element of an array was is kept where it matters, and
    // ends a repetition: 2^64 - 1 is more than 5, and -1 is not.
    let array = "meta: {id: t, endian: le}\nseq: [{id: k, type: u1}, {id: a, type: {switch-on: k, cases: {1: u8, 2: s8}}, $\n";
    whether(
        array,
        "01 ff*16 | 02 ff*16",
        "
        repeat: expr, repeat-expr: 2}, {id: same, size: 0, if: a.max > 5}] => true false
        repeat: expr, repeat-expr: 2}, {id: same, size: 0, if: 'a[1] > 5'}] => true false
        repeat: expr, repeat-expr: 2}, {id: same, size: 0, if: a.last > 5}] => true false
        repeat: expr, repeat-expr: 2}, {id: same, size: 0, if: 'a[1] & 3 == 3'}] => true true
        ",
    );
    reads(
        array,
        r#"
        repeat: until, repeat-until: _ > 5 or _ == -2}] => 01 u8:3 ff*8 => {"k":1,"a":[3,18446744073709551615]}
        => 02 u8:3 ff*8 s8:-2 => {"k":2,"a":[3,-1,-2]}
        "#,
    );
}

#[test]
fn an_element_an_extreme_and_a_last_one_are_numbers_without_a_sign() {
    whether(
        "meta: {id: t, endian: le}\nseq: [{id: a, type: u8, repeat: expr, repeat-expr: 3}, {id: n, type: u1}, {id: same, size: 0, if: '$'}]\n",
        "u8:5 ff*8 u8:9223372036854775808 01 | u8:5 u8:9 u8:3 03",
        "
        a.min == 5 => true false
        a.max == 18446744073709551615 => true false
        a.last == 9223372036854775808 => true false
        a.first < a.last => true false
        a[1] / 2 == 9223372036854775807 => true false
        a[n] == 18446744073709551615 => true -
        a[0] - a[n] < 0 => true -
        # Of numbers written one by one, with a sign or not.
        [5, 18446744073709551615].max == 18446744073709551615 => true true
        [a[0], a[1], -3].max == a[1] => true true
        [a[0], a[1], -3].min == -3 => true true
        [a[1], a[2]].min == a[2] => true true
        [a[0] - a[1], a[0]].min < 0 => true true
        [a[0] - a[1], a[0]].max == 5 => true true
        [a[0], a[1]][n] > 5 => true -
        [a[0], a[0] - a[1]][n] < 0 => true -
        ",
    );
    let until = "meta: {id: t, endian: le}\nseq: [{id: a, type: u8, repeat: until, repeat-until: $}, {id: x, size: 0}]\n";
    let ends = |cond: &str| {
        let spans = data_of(
            &lowered(&until.replace('$', cond)),
            &[5, 9, (1 << 63) + 3, 2, u64::MAX]
                .map(u64::to_le_bytes)
                .concat(),
        );
        spans.matches(',').count()
    };
    let conds = [
        "_ > 100",
        "_ < 5",
        "_ == 0xffff_ffff_ffff_ffff",
        "_ == -1",
        "_ / 2 > 100",
        "_ > 100 and _index > 2",
    ];
    assert_eq!(conds.map(ends), [3, 4, 5, 0, 3, 5]);
}

#[test]
fn a_parameter_holds_what_its_type_holds() {
    let source = "meta: {id: t, endian: le}\nseq: [{id: a, type: FIELD}, {id: x, type: part(a)}]\ntypes: {part: {params: [{id: p$}], seq: [{id: same, size: 0, if: p > 5}]}}\n";
    // A negative number is none of those without a sign. A number with a
    // sign, or of a type that is not said, does not hold 2^63 and more.
    of_five(
        &source.replace("FIELD", "u8"),
        ", type: u8 => true true true true false\n, type: b64 => true true true true false\n, type: s8 => - - true true false\n, doc: none => - - true true false",
    );
    of_five(
        &source.replace("FIELD", "s8"),
        ", type: u8 => - - true true false\n, type: b64 => - - true true false\n, type: s8 => false false true true false\n, doc: none => false false true true false",
    );
    // Written as a constant.
    let constant = "meta: {id: t}\nseq: [{id: x, type: part($)}]\ntypes: {part: {params: [{id: p, type: TYPE}], seq: [{id: same, size: 0, if: p > 5}]}}\n";
    whether(
        &constant.replace("TYPE", "u8"),
        "",
        "18446744073709551615 => true\n-1 => -",
    );
    whether(
        &constant.replace("TYPE", "s8"),
        "",
        "18446744073709551615 => -\n-1 => false",
    );
}

#[test]
fn a_structure_that_is_handed_has_the_sign_of_the_type_it_is() {
    // The parameter says one type, and is handed a structure of another
    // whose field of that name has a sign: -1 is not more than 5, and is no
    // number of eight bytes without a sign: no match, and not 2^64 - 1.
    let handed = "
meta: {id: t, endian: le}
seq: [{id: a, type: one}, {id: b, type: two}, {id: x, type: part(HANDED)}]
types:
  one: {seq: [{id: v, type: u8}], instances: {less: {value: v - 9223372036854775808}}}
  two: {seq: [{id: v, type: s8}]}
  part: {params: [{id: h, type: one}], seq: [{id: same, size: 0, if: '$'}]}
";
    whether(
        &handed.replace("HANDED", "a"),
        "ff*8 00*8 | u8:5 00*8",
        "h.v / 2 == 9223372036854775807 => true false\nh.less == 9223372036854775807 => true false\nh.less < 0 => false true",
    );
    whether(
        &handed.replace("HANDED", "b"),
        "00*8 u8:7 | 00*8 ff*8",
        "h.v > 5 => true -",
    );
}

#[test]
fn what_is_above_or_handed_may_have_a_sign_in_one_structure_and_none_in_another() {
    // `n` is another number in each structure that holds a part.
    whether(
        "
meta: {id: t, endian: le}
seq: [{id: k, type: u1}, {id: x, type: {switch-on: k, cases: {1: one, 2: two}}}]
types:
  one: {seq: [{id: n, type: u8}, {id: y, type: part}]}
  two: {seq: [{id: n, type: s8}, {id: y, type: part}]}
  part: {seq: [{id: same, size: 0, if: '$'}]}
",
        "01 ff*8 | 02 ff*8 | 01 u8:25 | 02 u8:25",
        "
        _parent.n > 5 => true false true true
        _parent.n == -1 => false true false false
        _parent.n == 18446744073709551615 => true false false false
        _parent.n / 2 > 5 => true false true true
        _parent.n % 10 == 5 => true false true true
        _parent.n - 1 < 0 => false true false false
        ",
    );
    // The element at a place that is read is read again by the first type,
    // which has neither the enum nor the fields of the holder: `k` says here
    // whether `a` has a sign, and `z` there is another choice. The last two
    // are the same number either way: 2^62.
    whether(
        "
meta: {id: t, endian: le}
seq: [{id: k, type: u1}, {id: z, type: {switch-on: k, cases: {1: s8, 2: u8}}}, {id: x, type: holder(k)}, {id: n, type: u1}, {id: same, size: 0, if: 'x.parts[n].past'}]
types:
  holder:
    params: [{id: k, type: u1}]
    seq: [{id: a, type: {switch-on: k, cases: {1: u8, 2: s8}}}, {id: parts, type: 'part($)', repeat: expr, repeat-expr: 2}]
    instances: {less: {value: a - 9}}
    enums: {e: {18446744073709551615: all}}
  part: {params: [{id: p, type: u8}], seq: [{id: v, type: u1}], instances: {past: {value: p > v}}}
",
        "01 ff*16 070901 | 02 ff*16 070901 | 01 ff*8 u8:4611686018427387904 070901 | 02 ff*8 u8:4611686018427387904 070901",
        "
        e::all => true true true true
        e::all > 9 ? 50 : 0 => true true true true
        a > 9 ? 50 : 0 => true false true true
        a => true - true true
        a / 2 > 9 ? 50 : 0 => true false true true
        a - 9 => true - true true
        less > 0 ? 50 : 0 => true false true true
        less => true - true true
        less + 1 => true - true true
        ",
    );
}

#[test]
fn an_instance_that_depends_on_where_the_stream_is_divides_a_number_without_a_sign() {
    // The stream is at 9 when the condition is asked. The first number is
    // 2^64 - 6, and the others are small: before the start of the stream, the
    // difference is negative.
    let source = "{meta: {id: t, endian: le}, seq: [{id: a, type: u8}, {id: b, type: u1}, {id: same, size: 0, if: '$}\n";
    whether(
        source,
        "u8:18446744073709551610 03 | u8:100 03 | u8:3 03",
        "
        n == 4611686018427387900'}], instances: {n: {value: (a - _io.pos) / 4}} => true false false
        n == -2'}], instances: {n: {value: (a - _io.pos) / 4}} => false false true
        n == 6148914691236517200'}], instances: {n: {value: (a - _io.pos) / b}} => true false false
        n == 3'}], instances: {n: {value: (a - _io.pos) % 7}} => false false false
        n == 2305843009213693950'}], instances: {n: {value: (a - _io.pos) >> 3}} => true false false
        n == 6148914691236517203'}], instances: {n: {value: a / (_io.pos - 6)}} => true false false
        n == 11'}], instances: {n: {value: a / _io.pos}} => false true false
        n == 4611686018427387909'}], instances: {n: {value: '(a > 9 ? (a - _io.pos) / 4 : b) + _io.pos'}} => true false false
        n == 12'}], instances: {n: {value: '(b > 9 ? (a - _io.pos) / 4 : b) + _io.pos'}} => true true true
        # What is no match unless a number holds it is so where it is reached.
        n & 7 == 4'}], instances: {n: {value: a * a / 3 - _io.pos}} => - true false
        n & 7 == 4'}], instances: {n: {value: '(a > 5 ? a * a / 3 : 0) - _io.pos'}} => - true false
        ",
    );
    // So is one that is handed, and that the structure asks for. Of one that
    // is asked for its high bits, nothing says that it is used.
    let handed = "meta: {id: t, endian: le}\nseq: [{id: a, type: u8}, {id: p, type: part}]\ninstances: {n: {value: a * a / 3 - _io.pos}, m: {value: a * a - _io.pos}}\ntypes: {part: {seq: [{id: x, size: $}]}}\n";
    counts(handed, "_parent.n => u8:6 => 4\n=> ff*8 => no match");
    refuses(
        handed,
        "_parent.m & 7 => lowered\n'_parent.m > 5 ? 1 : 2' => t/p: expr/number with a sign or without, that depends on where the stream is",
    );
}

#[test]
fn whether_a_number_is_there_is_not_forgotten_by_one_worked_out_after_it() {
    // `by` may be zero, so whether `cut` is there is said beside it when it
    // is handed. What `far` is worked out through does not take the place of
    // that. The divisor is zero in the last two.
    whether(
        "meta: {id: t, endian: le}\nseq: [{id: a, type: u8}, {id: b, type: u8}, {id: c, type: s8}, {id: x, type: part}]\ninstances: {far: {value: b - a + c / 9223372036854775809}, cut: {value: b / (255 & far)}}\ntypes: {part: {seq: [{id: same, size: 0, if: $}]}}\n",
        "u8:4611686018427387902 u8:3 00*8 | u8:2 u8:9 00*8 | u8:9*2 00*8 | u8:8 u8:9 ff*8",
        "_parent.cut == 0 => true false - -",
    );
}

#[test]
fn a_description_without_such_a_number_is_written_as_it_was() {
    let operations = |source: &str| {
        let plan = format!("{:?}", lowered(source).plan);
        let new = [
            "ULt",
            "ULe",
            "UDiv",
            "URem",
            "UShr",
            "UMulHigh",
            "FromUnsigned",
        ];
        new.into_iter().filter(|op| plan.contains(op)).count()
    };
    let source = "meta: {id: t, endian: le}\nseq: [{id: a, type: $}, {id: b, type: $, valid: {min: a}}, {id: c, size: '(a > b and a / (b + 1) % 3 >> 1 < 9) ? 1 : (a * 1.5 > 3 ? 2 : 3)'}, {id: d, type: {switch-on: a - b, cases: {1: u1, -1: s1}}}]\n";
    for ty in ["u1", "u4", "s4", "b32"] {
        assert_eq!(operations(&source.replace('$', ty)), 0, "{ty}");
    }
    assert!(operations(&source.replace('$', "u8")) > 4);
    // Nor is one that has such a field, where nothing looks at it as a whole.
    let sized = "meta: {id: t, endian: le}\nseq: [{id: a, type: u8}, {id: b, type: u4}, {id: c, size: a + b}, {id: d, size: '(a == 5 and b > 3 and a & 1 == 1) ? 1 : 2'}]\n";
    assert_eq!(operations(sized), 0);
}

/// Whatever numbers it is worked out from: Kaitai leaves what they wrap at to
/// the language it writes, and Python has all of it.
#[test]
fn what_is_worked_out_is_exact_past_64_bits() {
    whether(
        "meta: {id: t, endian: le}\nseq: [{id: a, type: u4}, {id: b, type: u4}, {id: c, type: s8}, {id: same, size: 0, if: '$'}]\n",
        "ff*16",
        r#"
        a * b > 1 => true
        a.as<u8> * b > 1 => true
        a * b == 18446744065119617025 => true
        a * b * a > a * b => true
        (a * b).to_s == "18446744065119617025" => true
        (a * b) % 10 == 5 => true
        (a << 32) > 0 => true
        c + 9223372036854775807 + 2 > 0 => true
        c - 9223372036854775807 - 1 < 0 => true
        -(c - 9223372036854775807) > 0 => true
        "#,
    );
}
