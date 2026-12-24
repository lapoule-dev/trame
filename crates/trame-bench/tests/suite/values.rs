//! What the judge makes of a value that the data holds, of one that the
//! description computes, and of one that nobody can say.

use trame_bench::suite::{Engines, Verdict};

use crate::{Suite, all_hold, form, found, judged, over};

/// One field of each kind.
const KINDS: &str = "
  endian: le
  encoding: UTF-8
seq:
  - {id: byte, type: u1}
  - {id: less, type: s2}
  - {id: big, type: u8}
  - {id: flag, type: b1}
  - {id: rest, type: b7}
  - {id: single, type: f4}
  - {id: double, type: f8}
  - {id: text, type: str, size: 3}
  - {id: raw, size: 2}
  - {id: none, size: 0}
  - {id: kind, type: u1, enum: kind}
  - {id: odd, type: u1, enum: kind}
  - {id: pairs, type: pair, repeat: expr, repeat-expr: 2}
  - {id: names, type: str, size: 1, repeat: expr, repeat-expr: 2}
  - {id: away, type: u1, if: byte == 0}
types:
  pair:
    seq:
      - {id: len, type: u1}
      - {id: body, size: len}
enums:
  kind:
    1: one
    2: two
";

fn kinds() -> Vec<u8> {
    let mut bytes = vec![16, 0xfe, 0xff];
    bytes.extend([0xff; 8]);
    bytes.push(0b1000_0011);
    bytes.extend(0.3f32.to_le_bytes());
    bytes.extend(0.3f64.to_le_bytes());
    bytes.extend("é!".as_bytes());
    bytes.extend([0, 255]);
    bytes.extend([2, 9]);
    bytes.extend([1, 7, 2, 8, 9]);
    bytes.extend(b"ab");
    bytes
}

#[test]
fn a_value_of_each_kind_in_the_data_is_compared_with_the_one_expected() {
    let holds = [
        ("byte", "0x10"),
        ("less", "-2"),
        ("big", "0xffff_ffff_ffff_ffff"),
        ("flag", "true"),
        ("rest", "0b11"),
        ("single", "0.3"),
        ("double", "0.3"),
        ("text", "\"é!\""),
        ("text.length", "2"),
        ("raw", "[0, 0xff]"),
        ("raw", "[0, 0xff].as<bytes>"),
        ("none", "[].as<bytes>"),
        ("none.size", "0"),
        ("kind", "t::kind::two"),
        ("odd", "9"),
        ("pairs.size", "2"),
        ("pairs[1].len", "1 + 1"),
        ("pairs[1].body", "[8, 9]"),
        ("names", "[\"a\", \"b\"]"),
        ("away", "null"),
        ("null", "null"),
    ];
    let holds = judged(KINDS, &kinds(), &holds);
    all_hold(&holds, &Engines::NotAsked);
}

#[test]
fn a_value_that_is_not_the_one_expected_is_told() {
    let cases = [
        ("byte", "17", "16"),
        ("flag", "1", "true"),
        ("single", "0.31", "0.30000001192092896"),
        // Eight bytes keep more digits than four.
        ("double", "0.30000000001", "0.3"),
        ("text", "\"e\"", "\"é!\""),
        ("text", "[1]", "\"é!\""),
        ("raw", "[0]", "bytes [0x00, 0xff]"),
        ("kind", "t::kind::one", "t::kind::two"),
        ("kind", "2", "t::kind::two"),
        ("odd", "8", "9, which t::kind does not name"),
        (
            "pairs",
            "[]",
            "[a structure of type t::pair, a structure of type t::pair]",
        ),
        ("names", "[\"a\", \"c\"]", "[\"a\", \"b\"]"),
        ("names", "[\"a\"]", "[\"a\", \"b\"]"),
        ("away", "0", "null"),
        ("byte", "null", "16"),
        ("pairs[0]", "null", "a structure of type t::pair"),
        (
            "pairs[2].len",
            "1",
            "an error: index 2 out of range for length 2",
        ),
        (
            "away.len",
            "1",
            "an error: invalid `len` of what was not read",
        ),
    ];
    let said: Vec<(&str, &str)> = cases.iter().map(|case| (case.0, case.1)).collect();
    let judged = judged(KINDS, &kinds(), &said);
    for (one, (.., told)) in judged.iter().zip(cases) {
        assert_eq!(found(one), told, "{one:?}");
        assert_eq!(one.engines, Engines::NotAsked, "{one:?}");
    }
}

#[test]
fn text_that_is_not_text_in_its_encoding_is_bytes_and_in_another_is_not_judged() {
    let description = "
seq:
  - {id: a, type: str, size: 1, encoding: ascii}
  - {id: b, type: str, size: 1, encoding: KOI8-U}
  - {id: c, type: str, size: 1, encoding: UTF-16LE}
";
    let said = [("a", "\"x\""), ("b", "\"x\""), ("c", "\"x\"")];
    let judged = judged(description, &[0xff, b'x', b'x'], &said);
    assert_eq!(found(&judged[0]), "bytes [0xff]");
    assert_eq!(
        form(&judged[1]),
        "text in KOI8-U, which trame gives as bytes"
    );
    assert_eq!(found(&judged[2]), "bytes [0x78]");
}

#[test]
fn a_computed_value_is_worked_out_and_confirmed_by_the_engines() {
    let description = "
seq:
  - {id: n, type: u1}
  - {id: items, type: 'item(n + 1, _index, true)', repeat: expr, repeat-expr: 2}
types:
  item:
    params:
      - {id: base, type: u1}
      - {id: place, type: u1}
      - {id: 'on', type: b1}
    seq:
      - {id: x, type: u1}
    instances:
      sum: {value: x + base * place}
      up: {value: '_parent.n + _root.n + x'}
enums:
  kind: {5: five}
instances:
  twice: {value: n * 2}
  below: {value: (0 - n) / 2}
  named: {value: n, enum: kind}
  gone: {value: n, if: n == 0}
  same: {value: 'items[1]'}
";
    let said = [
        ("twice", "10"),
        ("below", "-3"),
        ("named", "t::kind::five"),
        ("items[1].sum", "9"),
        ("items[1].place", "1"),
        ("items[1].up", "13"),
    ];
    let one = judged(description, &[5, 2, 3], &said);
    all_hold(&one, &Engines::Hold);
    let said = [
        ("gone", "null"),
        ("items[1]._parent.n", "5"),
        ("n + 1", "6"),
    ];
    all_hold(&judged(description, &[5, 2, 3], &said), &Engines::NotAsked);
    let said = [
        ("items[1].sum", "10"),
        ("same.x", "3"),
        ("items[1].on", "true"),
    ];
    let judged = judged(description, &[5, 2, 3], &said);
    assert_eq!(found(&judged[0]), "9");
    assert_eq!(judged[0].engines, Engines::Deny);
    // A computed value stays one when it is looked at again.
    assert_ne!(judged[1].engines, Engines::NotAsked);
    assert_ne!(judged[2].engines, Engines::NotAsked);
    assert_eq!(judged[2].verdict, Verdict::Holds);
}

#[test]
fn a_choice_of_types_is_followed_to_the_case_that_was_read() {
    let description = "
seq:
  - {id: items, type: item, repeat: eos}
types:
  item:
    seq:
      - {id: tag, type: u1}
      - id: body
        size: 2
        type:
          switch-on: which
          cases:
            1: one
            2: two
    instances:
      which: {value: tag}
  one:
    seq:
      - {id: a, type: u1}
  two:
    seq:
      - {id: b, type: s1}
";
    let said = [
        ("items[0].body.as<t::one>.a", "7"),
        ("items[1].body.as<t::two>.b", "-1"),
        ("items[2].body.as<bytes>", "[5, 6]"),
    ];
    let bytes = [1, 7, 0, 2, 255, 0, 3, 5, 6];
    all_hold(&judged(description, &bytes, &said), &Engines::NotAsked);
    let said = [
        ("items[0].body.as<t::two>.b", "7"),
        ("items[2].body.as<t::one>.a", "5"),
        ("items[0].body.as<bytes>", "[7, 0]"),
        ("items[0].body.as<t::three>.c", "7"),
    ];
    let judged = judged(description, &bytes, &said);
    let wrong = "an error: invalid a structure of type t::one as t::two";
    assert_eq!(found(&judged[0]), wrong);
    assert_eq!(
        found(&judged[1]),
        "an error: invalid bytes [0x05, 0x06] as t::one"
    );
    assert_eq!(found(&judged[2]), "an error: invalid object as bytes");
    assert_eq!(form(&judged[3]), "cast to t::three");
}

#[test]
fn a_choice_that_is_not_followed_says_its_value_then_the_key_of_a_case() {
    // The choice is on a field that was not read, and the key of its case
    // is a number: the two are compared as `==` compares them, the value
    // first. No engine says that something was not read, so what the
    // evaluator could not do is what is told.
    let description = "
seq:
  - {id: n, type: u1}
  - {id: kind, type: u1, if: n == 0}
  - id: body
    type:
      switch-on: kind
      cases:
        1: u1
        _: s1
";
    let judged = judged(description, &[5, 7], &[("body", "null")]);
    let told = "evaluator: `==` does not apply to object and int";
    assert_eq!(form(&judged[0]), told, "{judged:?}");
    assert_eq!(judged[0].engines, Engines::NotAsked, "{judged:?}");
}

/// What is seen as another number, and what it is then: itself, or an
/// error that says what it is not.
#[test]
fn a_number_seen_as_another_keeps_its_value_or_is_an_error() {
    let description = "
seq:
  - {id: n, type: u1, enum: kind}
  - {id: list, type: u1, repeat: expr, repeat-expr: 1}
enums:
  kind: {200: big}
";
    let said = [
        ("200.as<u1>", "200"),
        ("255.as<u1>", "255"),
        ("127.as<s1>", "127"),
        ("(-128).as<s1>", "-128"),
        ("n.as<u1>", "200"),
        ("true.as<u1>", "1"),
        ("0.1.as<f4> == 0.1", "false"),
        ("0.1.as<f8>", "0.1"),
        ("3.as<f8>", "3.0"),
        ("\"a\".as<str>", "\"a\""),
        ("list.as<u1[]>", "[1]"),
        // A float is cut toward zero.
        ("1.5.as<u1>", "1"),
        ("2.0.as<s4>", "2"),
        ("0.5.as<u8>", "0"),
        ("(-1.5).as<s1>", "-1"),
        ("65535.as<u2>", "65535"),
        ("(-32768).as<s2>", "-32768"),
        ("32767.as<s2>", "32767"),
        ("0xffff_ffff.as<u4>", "0xffff_ffff"),
        ("(-0x8000_0000).as<s4>", "-0x8000_0000"),
        ("0x7fff_ffff.as<s4>", "0x7fff_ffff"),
        ("0xffff_ffff_ffff_ffff.as<u8>", "0xffff_ffff_ffff_ffff"),
        ("(-0x8000_0000_0000_0000).as<s8>", "-0x8000_0000_0000_0000"),
        ("0x7fff_ffff_ffff_ffff.as<s8>", "0x7fff_ffff_ffff_ffff"),
        // Eight bytes are the 64 low bits, read one way or the other.
        ("(-1).as<u8>", "0xffff_ffff_ffff_ffff"),
        ("(-0x8000_0000_0000_0000).as<u8>", "0x8000_0000_0000_0000"),
        ("0xffff_ffff_ffff_ffff.as<s8>", "-1"),
        ("0x8000_0000_0000_0000.as<s8>", "-0x8000_0000_0000_0000"),
        ("0x1_0000_0000_0000_0005.as<u8>", "5"),
        ("(-0x8000_0000_0000_0001).as<s8>", "0x7fff_ffff_ffff_ffff"),
    ];
    let bytes = [200, 1];
    all_hold(&judged(description, &bytes, &said), &Engines::NotAsked);
    for (cast, told) in [
        ("256.as<u1>", "256 as u1"),
        ("(-1).as<u4>", "-1 as u4"),
        ("128.as<s1>", "128 as s1"),
        ("(-129).as<s1>", "-129 as s1"),
        ("\"a\".as<u1>", "\"a\" as u1"),
        ("[256].as<bytes>", "list as bytes"),
        ("1.as<u1[]>", "1 as u1[]"),
        ("65536.as<u2>", "65536 as u2"),
        ("32768.as<s2>", "32768 as s2"),
        ("(-32769).as<s2>", "-32769 as s2"),
        ("0x1_0000_0000.as<u4>", "4294967296 as u4"),
        ("0x8000_0000.as<s4>", "2147483648 as s4"),
    ] {
        let judged = judged(description, &bytes, &[(cast, "0")]);
        assert_eq!(found(&judged[0]), format!("an error: invalid {told}"));
    }
}

#[test]
fn what_cannot_be_evaluated_is_said_and_does_not_fail() {
    let description = "
seq:
  - {id: n, type: u1}
instances:
  itself: {value: itself}
  zipped: {pos: 0, size: 1, process: 'mine([])'}
";
    let said = [
        ("n +", "1"),
        ("n", "1 +"),
        ("n", "t::kind::one"),
        ("zipped", "[1]"),
        ("itself", "1"),
        ("missing", "1"),
        ("n.to_x", "1"),
        ("n + \"a\"", "1"),
        ("_io", "1"),
    ];
    let judged = judged(description, &[1], &said);
    let forms: Vec<&str> = judged.iter().map(form).collect();
    assert!(
        forms[0].starts_with("expression that is not parsed: "),
        "{}",
        forms[0]
    );
    assert!(
        forms[1].starts_with("expression that is not parsed: "),
        "{}",
        forms[1]
    );
    let expected = [
        "enum that is not found: t::kind",
        "instance that the parser leaves unread",
        "evaluator: expression too deep",
        "name that the description does not say: missing",
        "evaluator: no `to_x` on int",
        "evaluator: `+` does not apply to int and str",
        "stream (`_io`)",
    ];
    assert_eq!(forms[2..], expected);
    assert!(
        judged[2..]
            .iter()
            .all(|one| matches!(one.engines, Engines::Refuse(_)))
    );
}

#[test]
fn what_the_evaluator_cannot_say_is_judged_by_the_engines_when_they_can() {
    let description = "
seq:
  - {id: n, type: u1}
instances:
  size: {value: _io.size}
";
    let judged = judged(description, &[1, 2], &[("size", "2"), ("size", "3")]);
    assert_eq!(
        (&judged[0].verdict, &judged[0].engines),
        (&Verdict::Holds, &Engines::Hold)
    );
    assert_eq!(
        (found(&judged[1]), &judged[1].engines),
        ("another value", &Engines::Deny)
    );
}

#[test]
fn an_error_may_be_what_working_a_value_out_gives() {
    let suite = Suite::new();
    let description = "
seq:
  - {id: s, type: str, size: 1, encoding: ASCII}
instances:
  number: {value: s.to_i}
  far: {value: _io.size}
";
    let said = "asserts:
  - {actual: number, exception: NotANumber}
  - {actual: s, exception: NotANumber}
  - {actual: far, exception: NotANumber}
";
    let row = suite.add("t", description, b"x", said).row();
    let expected = "the error NotANumber";
    assert!(
        row.asserts.iter().all(|one| one.expected == expected),
        "{row:?}"
    );
    assert_eq!(row.asserts[0].verdict, Verdict::Holds);
    assert_eq!(found(&row.asserts[1]), "\"x\"");
    assert_eq!(form(&row.asserts[2]), "stream (`_io`)");
}

#[test]
fn a_value_on_which_the_evaluator_and_the_engines_differ_is_a_failure() {
    // A plan works numbers out in 64 bits: the product of two of four
    // bytes above 2^63 is below zero there, and the evaluator keeps it as
    // it is written.
    let description = "
seq:
  - {id: big, type: u4le}
  - {id: other, type: u4le}
instances:
  above: {value: big * other > 1}
  low: {value: big & 255}
";
    let said = [("above", "true"), ("above", "false"), ("low", "255")];
    let judged = judged(description, &[0xff; 8], &said);
    let told = "the value expected by the evaluator, another by the engines";
    assert_eq!(
        (found(&judged[0]), &judged[0].engines),
        (told, &Engines::Deny)
    );
    // What the evaluator finds is what is told, whatever the engines say.
    assert_eq!(
        (found(&judged[1]), &judged[1].engines),
        ("true", &Engines::Hold)
    );
    all_hold(&judged[2..], &Engines::Hold);
}

#[test]
fn a_bit_that_is_not_set_is_false_in_the_data() {
    let description = "
seq:
  - {id: 'off', type: b1}
  - {id: 'on', type: b1}
  - {id: rest, type: b6}
";
    let said = [("off", "false"), ("on", "true"), ("off", "true")];
    let judged = judged(description, &[0b0100_0000], &said);
    all_hold(&judged[..2], &Engines::NotAsked);
    // The data holds it: what is found is told, and no engine is asked.
    assert_eq!(found(&judged[2]), "false");
    assert_eq!(judged[2].engines, Engines::NotAsked);
}

#[test]
fn a_list_is_the_one_expected_when_each_of_its_elements_is() {
    // What holds of one value holds of each in a list: a float that four
    // bytes hold is compared as four bytes, and a value that its enum does
    // not name is its number.
    let description = "
  endian: le
seq:
  - {id: singles, type: f4, repeat: expr, repeat-expr: 2}
  - {id: odds, type: u1, enum: kind, repeat: expr, repeat-expr: 2}
enums:
  kind: {1: one}
";
    let mut bytes = Vec::new();
    bytes.extend(0.3f32.to_le_bytes());
    bytes.extend(0.5f32.to_le_bytes());
    bytes.extend([8, 9]);
    let said = [("singles", "[0.3, 0.5]"), ("odds", "[8, 9]")];
    all_hold(&judged(description, &bytes, &said), &Engines::NotAsked);
    let singles = "[0.30000001192092896, 0.5]";
    let odds = "[8, which t::kind does not name, 9, which t::kind does not name]";
    let cases = [
        ("singles", "[0.3, 0.6]", singles),
        ("singles", "[0.3]", singles),
        ("odds", "[8, 7]", odds),
        ("odds", "[8, 9, 9]", odds),
    ];
    let said: Vec<(&str, &str)> = cases.iter().map(|case| (case.0, case.1)).collect();
    let judged = judged(description, &bytes, &said);
    for (one, (.., told)) in judged.iter().zip(cases) {
        assert_eq!(found(one), told, "{one:?}");
    }
}

#[test]
fn null_is_a_name_as_another_in_the_expressions_of_a_description() {
    // Only a specification says `null` of what was not read. A description
    // may give the name to a field, and then names that field.
    let description = "
seq:
  - {id: 'null', type: u1}
instances:
  same: {value: 'null'}
";
    let judged = judged(description, &[5], &[("same", "5")]);
    assert_eq!(judged[0].verdict, Verdict::Holds, "{judged:?}");
}

#[test]
fn a_size_that_no_engine_gives_is_told_as_the_size_of_a_type() {
    // The evaluator has no size of a type, and a type that reads its
    // length has none for the engines: the assert is left, and what is
    // told is what it asks, by a bare name as by a member.
    let description = "
seq:
  - {id: items, type: item, repeat: eos}
types:
  item:
    seq:
      - {id: len, type: u1}
      - {id: body, size: len}
";
    let said = [
        ("_sizeof", "5"),
        ("items[0]._sizeof", "2"),
        ("_root._sizeof", "5"),
    ];
    for one in judged(description, &[1, 7, 2, 8, 9], &said) {
        assert_eq!(form(&one), "size of a type", "{one:?}");
        assert!(matches!(one.engines, Engines::Refuse(_)), "{one:?}");
    }
}

#[test]
fn data_that_is_not_what_the_description_says_is_no_value() {
    let description = "
seq:
  - {id: n, type: u1, enum: k}
  - {id: b, size: 1}
  - {id: f, type: f4}
enums:
  k: {1: one, 2: two}
";
    let of = |json: &str, asked: &str| over(description, json, asked);
    assert_eq!(of(r#"{"n":{"name":"one","value":1}}"#, "n"), "t::k::one");
    let wrong = "invalid name in the data: Some(\"two\") for 1";
    assert_eq!(of(r#"{"n":{"name":"two","value":1}}"#, "n"), wrong);
    assert_eq!(
        of(r#"{"n":1}"#, "n"),
        "invalid name in the data: None for 1"
    );
    let not = "unsupported data that is not what the description says";
    assert_eq!(of(r#"{"n":"x"}"#, "n"), not);
    assert_eq!(of(r#"{"b":"abc"}"#, "b"), not);
    assert_eq!(of(r#"{"b":"zz"}"#, "b"), not);
    assert_eq!(of(r#"{"b":"0aF0"}"#, "b"), "bytes [0x0a, 0xf0]");
    assert_eq!(of(r#"{"f":[]}"#, "f"), not);
    assert_eq!(of(r#"{"f":"-Infinity"}"#, "f"), "-inf");
}

#[test]
fn what_no_plan_can_say_yet_is_worked_out_all_the_same() {
    let description = "
seq:
  - {id: n, type: u1}
  - {id: a, type: 'part([1, 2], 1, 3)'}
  - {id: b, type: 'part([1], 0, 4)', parent: a}
  - {id: c, type: 'part([1], 0, 4)', parent: false}
  - id: many
    repeat: eos
    type:
      switch-on: _index
      cases:
        0: u2
        _: s1
types:
  part:
    params:
      - {id: list, type: bytes}
      - {id: 'on', type: b1}
      - {id: kind, type: u1, enum: k}
    seq:
      - {id: x, type: u1}
enums:
  k: {3: three}
";
    // More elements than one value may be worked out through.
    let many = format!("[7{}]", ",1".repeat(40));
    let description = description.replace("seq:\n  - {id: n", "  endian: le\nseq:\n  - {id: n");
    let json = format!(r#"{{"n":9,"a":{{"x":1}},"b":{{"x":2}},"c":{{"x":3}},"many":{many}}}"#);
    let of = |asked: &str| over(&description, &json, asked);
    assert_eq!(of("a._parent.n"), "9");
    assert_eq!(of("b._parent.x"), "1");
    assert_eq!(of("c._parent"), "null");
    assert_eq!(of("a.list"), "bytes [0x01, 0x02]");
    assert_eq!(of("a.on"), "true");
    assert_eq!(of("b.on"), "false");
    assert_eq!(of("a.kind"), "t::k::three");
    assert_eq!(of("b.kind"), "4, which t::k does not name");
    assert_eq!(of("many.last"), "1");
}
