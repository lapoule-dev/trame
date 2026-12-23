//! What `valid` says of what is not an integer: a structure, bytes and
//! strings in an order, a float. The plans are run on bytes by the
//! reference engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

fn refused(source: &str) -> Vec<String> {
    match lower(&library(source)) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// What a description finds in these bytes: the data, then each instance
/// left out; `no match` when they are not what it says.
fn read(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new());
    let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
        return "no match".into();
    };
    let mut out = json(&lowered, &parsed, input).unwrap();
    for left in lowered.left_out(&parsed) {
        out.push_str(&format!("; {left}"));
    }
    out
}

/// A description whose first type is `t`, with a number and a counted
/// string as types.
fn described(rest: &str) -> String {
    format!(
        "meta:\n  id: t\n{rest}
types:
  num:
    seq:
      - id: value
        type: u1
  text:
    seq:
      - id: len
        type: u1
      - id: body
        size: len
        type: str
        encoding: ASCII
"
    )
}

#[test]
fn what_holds_of_a_structure_is_said_by_an_expression() {
    let source = described(
        "
seq:
  - id: count
    type: num
    valid:
      expr: _.value >= 1 and _.value <= 3
  - id: magic
    type: text
    valid:
      expr: _.body == 'abc' or _.body == 'x'
",
    );
    assert_eq!(
        read(&source, b"\x02\x03abc"),
        r#"{"count":{"value":2},"magic":{"len":3,"body":"abc"}}"#
    );
    assert_eq!(
        read(&source, b"\x03\x01x"),
        r#"{"count":{"value":3},"magic":{"len":1,"body":"x"}}"#
    );
    // A number of the structure out of what the expression allows.
    assert_eq!(read(&source, b"\x00\x03abc"), "no match");
    assert_eq!(read(&source, b"\x04\x03abc"), "no match");
    // A string of the structure that is neither constant.
    assert_eq!(read(&source, b"\x02\x03abd"), "no match");
    assert_eq!(read(&source, b"\x02\x02ab"), "no match");
}

#[test]
fn an_expression_names_the_structure_it_is_said_of_by_its_field() {
    // The computed value is worked out from the field the expression is
    // on, which is read by then.
    let source = described(
        "
seq:
  - id: raw
    type: num
    valid:
      expr: kind != 0
  - id: again
    type: num
    valid:
      expr: again.value == raw.value
instances:
  kind:
    value: 'raw.value == 5 ? 1 : raw.value == 6 ? 2 : 0'
",
    );
    assert_eq!(
        read(&source, &[5, 5]),
        r#"{"raw":{"value":5},"again":{"value":5}}"#
    );
    assert_eq!(
        read(&source, &[6, 6]),
        r#"{"raw":{"value":6},"again":{"value":6}}"#
    );
    assert_eq!(read(&source, &[7, 7]), "no match");
    assert_eq!(read(&source, &[5, 6]), "no match");
    // A field after it is still not read.
    let early = source.replace("again.value == raw.value", "last.value == 1")
        + "  last:\n    seq:\n      - id: value\n        type: u1\n";
    let early = early.replace("instances:\n", "  - id: last\n    type: last\ninstances:\n");
    assert_eq!(
        refused(&early),
        ["t/again: expr/field that is not read yet"]
    );
}

#[test]
fn every_structure_of_a_repetition_is_held_to_the_expression() {
    // Each number is above the one before it.
    let source = described(
        "
seq:
  - id: items
    type: num
    repeat: eos
    valid:
      expr: _index == 0 or _.value > items[_index - 1].value
",
    );
    assert_eq!(
        read(&source, &[1, 2, 5]),
        r#"{"items":[{"value":1},{"value":2},{"value":5}]}"#
    );
    assert_eq!(read(&source, &[1, 2, 2]), "no match");
    assert_eq!(read(&source, &[3, 2]), "no match");
}

#[test]
fn a_structure_is_held_to_the_expression_only_where_it_is_read() {
    let source = described(
        "
seq:
  - id: kind
    type: u1
  - id: body
    type:
      switch-on: kind
      cases:
        1: num
        2: text
    if: kind != 0
    valid:
      expr: 'kind == 1 ? _.as<num>.value == 7 : _.as<text>.len == 2'
  - id: last
    type: u1
",
    );
    assert_eq!(
        read(&source, &[1, 7, 9]),
        r#"{"kind":1,"body":{"value":7},"last":9}"#
    );
    assert_eq!(
        read(&source, b"\x02\x02ab\x09"),
        r#"{"kind":2,"body":{"len":2,"body":"ab"},"last":9}"#
    );
    assert_eq!(read(&source, &[1, 8, 9]), "no match");
    assert_eq!(read(&source, b"\x02\x01a\x09"), "no match");
    // Nothing is read, and nothing is asked.
    assert_eq!(read(&source, &[0, 8]), r#"{"kind":0,"last":8}"#);
}

#[test]
fn an_instance_whose_structure_does_not_hold_is_left_out() {
    let source = described(
        "
seq:
  - id: n
    type: u1
instances:
  first:
    pos: 0
    type: num
    valid:
      expr: _.value == 1
",
    );
    assert_eq!(read(&source, &[1]), r#"{"n":1,"first":{"value":1}}"#);
    assert_eq!(
        read(&source, &[2]),
        r#"{"n":2}; first (t/first): the bytes at its position do not match"#
    );
}

#[test]
fn a_structure_is_not_compared_as_a_whole() {
    for valid in [
        "    valid: 1",
        "    valid:\n      eq: 1",
        "    valid:\n      min: 1",
        "    valid:\n      max: 1",
        "    valid:\n      any-of: [1, 2]",
        "    valid:\n      in-enum: true",
        // With an expression that could be said.
        "    valid:\n      min: 1\n      expr: _.value == 1",
    ] {
        let source = described(&format!("seq:\n  - id: one\n    type: num\n{valid}\n"));
        assert_eq!(refused(&source), ["t/one: valid/on a structure"], "{valid}");
    }
}

/// Whether a description matches these bytes whole.
fn matches(lowered: &Lowered, input: &[u8]) -> bool {
    plan::run(&lowered.plan, input)
        .unwrap()
        .map(|parsed| parsed.end)
        == Some(input.len())
}

/// Bytes as a description writes them.
fn written(bytes: &[u8]) -> String {
    let bytes: Vec<String> = bytes.iter().map(u8::to_string).collect();
    format!("[{}]", bytes.join(", "))
}

/// Every string of bytes over these, up to a length, the short ones first.
fn words(letters: &[u8], longest: usize) -> Vec<Vec<u8>> {
    let mut all = vec![Vec::new()];
    let mut from = 0;
    for _ in 0..longest {
        let until = all.len();
        for at in from..until {
            for letter in letters {
                all.push([&all[at][..], &[*letter]].concat());
            }
        }
        from = until;
    }
    all
}

#[test]
fn bytes_are_held_between_a_least_and_a_greatest_value() {
    // What the suite of Kaitai asks: bytes that start with the least are
    // above it, and a greater byte is above whatever the length.
    let source = "
meta:
  id: t
seq:
  - id: len
    type: u1
  - id: foo
    size: len
    valid:
      min: '[80]'
      max: '[80, 49]'
";
    assert_eq!(read(source, b"\x02P1"), r#"{"len":2,"foo":"5031"}"#);
    assert_eq!(read(source, b"\x01P"), r#"{"len":1,"foo":"50"}"#);
    assert_eq!(read(source, b"\x03P0\xff"), r#"{"len":3,"foo":"5030ff"}"#);
    for out in [&b"\x02PA"[..], b"\x00", b"\x01O", b"\x03P1\x00", b"\x01Q"] {
        assert_eq!(read(source, out), "no match", "{out:?}");
    }
}

#[test]
fn the_order_of_bytes_is_that_of_their_first_byte_that_differs() {
    // Every value of up to three bytes over a few, against bounds that
    // have the least and the greatest byte there is, each alone and both.
    let letters = [0, 1, 80, 254, 255];
    let bounds: [&[u8]; 8] = [
        &[0],
        &[255],
        &[80],
        &[80, 0],
        &[80, 255],
        &[1, 80, 254],
        &[255, 255, 255],
        &[0, 0],
    ];
    let field = |valid: &str| {
        let seq = "seq:\n  - id: len\n    type: u1\n  - id: foo\n    size: len\n";
        format!("meta:\n  id: t\n{seq}    valid:\n{valid}")
    };
    let with = |value: &[u8]| [&[value.len() as u8][..], value].concat();
    let values = words(&letters, 3);
    for bound in bounds {
        let least = lowered(&field(&format!("      min: '{}'\n", written(bound))));
        let most = lowered(&field(&format!("      max: '{}'\n", written(bound))));
        for value in &values {
            let input = with(value);
            assert_eq!(
                matches(&least, &input),
                &value[..] >= bound,
                "{value:?} >= {bound:?}"
            );
            assert_eq!(
                matches(&most, &input),
                &value[..] <= bound,
                "{value:?} <= {bound:?}"
            );
        }
    }
    for (low, high) in [
        (bounds[2], bounds[4]),
        (bounds[5], bounds[1]),
        (bounds[1], bounds[0]),
    ] {
        let valid = format!(
            "      min: '{}'\n      max: '{}'\n",
            written(low),
            written(high)
        );
        let both = lowered(&field(&valid));
        for value in &values {
            let within = &value[..] >= low && &value[..] <= high;
            assert_eq!(
                matches(&both, &with(value)),
                within,
                "{low:?} {value:?} {high:?}"
            );
        }
    }
}

#[test]
fn what_is_ordered_is_the_value_without_its_terminator_and_its_padding() {
    let field = |extent: &str| {
        format!(
            "meta:\n  id: t\nseq:\n  - id: foo\n{extent}
    valid:
      min: '[98]'
      max: '[99]'
  - id: last
    type: u1
"
        )
    };
    // Up to a terminator, which is not part of the value.
    let source = field("    terminator: 0");
    assert_eq!(read(&source, b"b\x00\x07"), r#"{"foo":"62","last":7}"#);
    assert_eq!(read(&source, b"bz\x00\x07"), r#"{"foo":"627a","last":7}"#);
    assert_eq!(read(&source, b"c\x00\x07"), r#"{"foo":"63","last":7}"#);
    // What follows the terminator is not compared.
    assert_eq!(read(&source, b"c\x00\x63"), r#"{"foo":"63","last":99}"#);
    for out in [&b"a\x00\x07"[..], b"ca\x00\x07", b"\x00\x07", b"d\x00\x07"] {
        assert_eq!(read(&source, out), "no match", "{out:?}");
    }
    // A terminator that is part of the value puts it above.
    let source = field("    terminator: 0\n    include: true");
    assert_eq!(read(&source, b"b\x00\x07"), r#"{"foo":"6200","last":7}"#);
    assert_eq!(read(&source, b"c\x00\x07"), "no match");
    // A size, with padding that is taken off: `c` and nothing more.
    let source = field("    size: 3\n    pad-right: 0x20");
    assert_eq!(read(&source, b"c  \x07"), r#"{"foo":"63","last":7}"#);
    assert_eq!(read(&source, b"b z\x07"), r#"{"foo":"62207a","last":7}"#);
    assert_eq!(read(&source, b"c !\x07"), "no match");
    assert_eq!(read(&source, b"   \x07"), "no match");
    // A size, a terminator and padding: the terminator is looked for
    // first.
    let source = field("    size: 3\n    terminator: 0\n    pad-right: 0x20");
    assert_eq!(read(&source, b"c\x00z\x07"), r#"{"foo":"63","last":7}"#);
    assert_eq!(read(&source, b"c  \x07"), r#"{"foo":"63","last":7}"#);
    assert_eq!(read(&source, b"cz\x00\x07"), "no match");
}

#[test]
fn a_string_is_ordered_against_ascii() {
    let field = |about: &str| {
        format!(
            "meta:\n  id: t\nseq:\n  - id: foo\n{about}
    valid:
      min: '\"P\"'
      max: '\"P1\"'
"
        )
    };
    // What the suite of Kaitai asks, of a string this time.
    let source = field("    size: 2\n    type: str\n    encoding: ASCII");
    assert_eq!(read(&source, b"P1"), r#"{"foo":"P1"}"#);
    assert_eq!(read(&source, b"P0"), r#"{"foo":"P0"}"#);
    for out in [b"PA", b"O9", b"Q0", b"P2"] {
        assert_eq!(read(&source, out), "no match", "{out:?}");
    }
    // A string that a zero ends.
    let source = field("    type: strz\n    encoding: UTF-8");
    assert_eq!(read(&source, b"P\x00"), r#"{"foo":"P"}"#);
    assert_eq!(read(&source, b"P1\x00"), r#"{"foo":"P1"}"#);
    assert_eq!(read(&source, b"P10\x00"), "no match");
    assert_eq!(read(&source, b"\x00"), "no match");
    // A character that is not ASCII is above any that is.
    assert_eq!(read(&source, "P\u{e9}\0".as_bytes()), "no match");
    let above = field("    type: strz\n    encoding: UTF-8").replace("      max: '\"P1\"'\n", "");
    assert_eq!(
        read(&above, "P\u{e9}\0".as_bytes()),
        "{\"foo\":\"P\u{e9}\"}"
    );
    assert_eq!(read(&above, "\u{e9}\0".as_bytes()), "{\"foo\":\"\u{e9}\"}");
    // Nothing is below the empty string, and it alone is not above it.
    let empty = field("    type: strz\n    encoding: UTF-8").replace("\"P1\"", "\"\"");
    assert_eq!(read(&empty, b"\x00"), "no match");
    let empty = empty.replace("      min: '\"P\"'\n", "");
    assert_eq!(read(&empty, b"\x00"), r#"{"foo":""}"#);
    assert_eq!(read(&empty, b"\x01\x00"), "no match");
    let least = empty.replace("max", "min");
    assert_eq!(read(&least, b"\x00"), r#"{"foo":""}"#);
    assert_eq!(read(&least, b"\x01\x00"), r#"{"foo":"\u0001"}"#);
}

#[test]
fn an_order_that_cannot_be_said_is_refused_by_name() {
    let field = |about: &str, valid: &str| {
        let more = "  - id: other\n    size: 1\n";
        format!("meta:\n  id: t\nseq:\n{more}  - id: foo\n{about}\n    valid:\n{valid}\n")
    };
    let text = "    size: 2\n    type: str\n    encoding: ";
    let long = written(&[7; 65]);
    let cases: Vec<(String, String, &str)> = vec![
        // A bound that is not a constant, or not one of the same sort.
        (
            "    size: 2".into(),
            "      min: other".into(),
            "valid/on bytes with other than a constant",
        ),
        (
            "    size: 2".into(),
            "      max: '\"a\"'".into(),
            "valid/on bytes with other than a constant",
        ),
        (
            format!("{text}ASCII"),
            "      min: '[97]'".into(),
            "valid/on a string with other than a constant",
        ),
        // A string against what is not ASCII, or in an encoding that does
        // not write ASCII as itself.
        (
            format!("{text}UTF-8"),
            "      max: '\"\u{e9}\"'".into(),
            "valid/min or max on a string that is not ASCII",
        ),
        (
            format!("{text}UTF-16LE"),
            "      min: '\"a\"'".into(),
            "valid/min or max on a string that is not ASCII",
        ),
        (
            format!("{text}ASCII"),
            "      min: '\"\u{e9}\"'".into(),
            "encoding/cannot write a constant",
        ),
        (
            format!("{text}KOI8-R"),
            "      min: '\"a\"'".into(),
            "encoding/KOI8-R",
        ),
        (
            "    size: 2\n    type: str".into(),
            "      min: '\"a\"'".into(),
            "encoding/none for a string that is compared",
        ),
        // A bound longer than a plan writes out.
        (
            "    size: 70".into(),
            format!("      min: '{long}'"),
            "valid/min or max of more than 64 bytes",
        ),
    ];
    for (about, valid, expected) in cases {
        let refusals = refused(&field(&about, &valid));
        assert_eq!(refusals, [format!("t/foo: {expected}")], "{valid}");
    }
    // The longest bound that is written out.
    let longest = written(&[7; 64]);
    let source = field("    size: 64", &format!("      max: '{longest}'"));
    let input = [&[0][..], &[7; 64]].concat();
    assert!(matches(&lowered(&source), &input));
    let above = [&[0][..], &[7; 63], &[8]].concat();
    assert!(!matches(&lowered(&source), &above));
}

#[test]
fn bytes_are_ordered_wherever_they_are_read() {
    // After bits that leave a byte unfinished, in every round of a
    // repetition, and only where the field is read.
    let source = "
meta:
  id: t
seq:
  - id: flag
    type: b4
  - id: one
    size: 1
    valid:
      min: '[0x61]'
  - id: pairs
    size: 2
    repeat: expr
    repeat-expr: 2
    valid:
      max: '[0x62, 0x62]'
  - id: last
    size: 1
    if: flag == 1
    valid:
      max: '[0x30]'
";
    assert_eq!(
        read(source, b"\x10aaabb0"),
        r#"{"flag":1,"one":"61","pairs":["6161","6262"],"last":"30"}"#
    );
    assert_eq!(
        read(source, b"\x20zaabb"),
        r#"{"flag":2,"one":"7a","pairs":["6161","6262"]}"#
    );
    for out in [
        &b"\x10`aabb0"[..],
        b"\x10aaabc0",
        b"\x10abcbb0",
        b"\x10aaabb1",
    ] {
        assert_eq!(read(source, out), "no match", "{out:?}");
    }
    // An instance whose bytes are out of order is left out.
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u1
instances:
  first:
    pos: 0
    size: 1
    valid:
      max: '[1]'
";
    assert_eq!(read(source, &[1]), r#"{"n":1,"first":"01"}"#);
    assert_eq!(
        read(source, &[2]),
        r#"{"n":2}; first (t/first): the bytes at its position do not match"#
    );
}

/// A description of one float, `foo`, with what `valid` says of it.
fn float(ty: &str, valid: &str) -> String {
    format!("meta:\n  id: t\n  endian: be\nseq:\n  - id: foo\n    type: {ty}\n    valid:\n{valid}")
}

/// Floats of four bytes around every place where the order could break:
/// both zeros, the least and the greatest of each sign, neighbours of the
/// bounds, both infinities and what is not a number.
fn singles() -> Vec<f32> {
    let mut all = vec![0.0, -0.0, f32::MIN_POSITIVE, f32::MAX, f32::INFINITY];
    all.extend([f32::from_bits(1), f32::from_bits(0x007f_ffff)]);
    for near in [0.1_f32, 0.25, 0.375, 0.5, 1.0, 2.0, 3.0, 16_777_216.0] {
        let bits = near.to_bits();
        all.extend([bits - 1, bits, bits + 1].map(f32::from_bits));
    }
    let negative: Vec<f32> = all.iter().map(|value| -value).collect();
    all.extend(negative);
    all.extend(
        [
            0x7fc0_0000,
            0xffc0_0000,
            0x7f80_0001,
            0xff80_0001,
            0xffff_ffff,
        ]
        .map(f32::from_bits),
    );
    all
}

#[test]
fn a_float_is_held_between_a_least_and_a_greatest_value() {
    // What the suite of Kaitai asks: 0.5 is above 0.375.
    let source = "
meta:
  id: t
seq:
  - id: foo
    type: f4le
    valid:
      min: 0.25
      max: 0.375
";
    assert_eq!(read(source, &0.25_f32.to_le_bytes()), r#"{"foo":0.25}"#);
    assert_eq!(read(source, &0.3125_f32.to_le_bytes()), r#"{"foo":0.3125}"#);
    assert_eq!(read(source, &0.375_f32.to_le_bytes()), r#"{"foo":0.375}"#);
    for out in [0.5_f32, 0.24999999, 0.37500003, -0.3125, 0.0, f32::NAN] {
        assert_eq!(read(source, &out.to_le_bytes()), "no match", "{out}");
    }
    // The same of eight bytes, in the order of bytes of the description.
    let source = float("f8", "      min: 0.25\n      max: 0.375\n");
    assert_eq!(
        read(&source, &0.3125_f64.to_be_bytes()),
        r#"{"foo":0.3125}"#
    );
    assert_eq!(read(&source, &0.375_f64.to_be_bytes()), r#"{"foo":0.375}"#);
    for out in [0.5_f64, 0.24999999999999997, 0.37500000000000006, -0.3125] {
        assert_eq!(read(&source, &out.to_be_bytes()), "no match", "{out}");
    }
    assert_eq!(read(&source, &0.3125_f64.to_le_bytes()), "no match");
}

#[test]
fn the_order_of_floats_is_that_of_the_numbers_they_are() {
    // Bounds that a float of four bytes is, and that none is: 0.1, and
    // numbers past the greatest of them.
    let bounds = [
        ("0.25", 0.25),
        ("-0.25", -0.25),
        ("0.1", 0.1),
        ("-0.1", -0.1),
        ("0.0", 0.0),
        ("-0.0", -0.0),
        ("0", 0.0),
        ("1", 1.0),
        ("-3", -3.0),
        ("16777217", 16_777_217.0),
        ("1.0e+39", 1.0e39),
        ("-1.0e+39", -1.0e39),
        ("1.0e-46", 1.0e-46),
        ("3.4028234663852886e+38", 3.4028234663852886e38),
    ];
    for (text, bound) in bounds {
        let least = lowered(&float("f4", &format!("      min: {text}\n")));
        let most = lowered(&float("f4", &format!("      max: {text}\n")));
        let same = lowered(&float("f4", &format!("      eq: {text}\n")));
        let among = lowered(&float("f4", &format!("      any-of: [7.5, {text}]\n")));
        for value in singles() {
            let (input, wide) = (value.to_be_bytes(), f64::from(value));
            assert_eq!(
                matches(&least, &input),
                wide >= bound,
                "{value:e} >= {text}"
            );
            assert_eq!(matches(&most, &input), wide <= bound, "{value:e} <= {text}");
            assert_eq!(matches(&same, &input), wide == bound, "{value:e} == {text}");
            assert_eq!(
                matches(&among, &input),
                wide == bound,
                "{value:e} among {text}"
            );
        }
        assert!(matches(&among, &7.5_f32.to_be_bytes()));
        // And of eight bytes, where every bound is a float.
        let least = lowered(&float("f8", &format!("      min: {text}\n")));
        let most = lowered(&float("f8", &format!("      max: {text}\n")));
        let same = lowered(&float("f8", &format!("      eq: {text}\n")));
        let wides = singles().into_iter().map(f64::from);
        let nearby = [bound.to_bits().wrapping_sub(1), bound.to_bits() + 1].map(f64::from_bits);
        let more = [
            bound,
            f64::MAX,
            f64::MIN,
            f64::from_bits(1),
            -f64::from_bits(1),
        ];
        for value in wides.chain(nearby).chain(more) {
            let input = value.to_be_bytes();
            assert_eq!(
                matches(&least, &input),
                value >= bound,
                "{value:e} >= {text}"
            );
            assert_eq!(
                matches(&most, &input),
                value <= bound,
                "{value:e} <= {text}"
            );
            assert_eq!(
                matches(&same, &input),
                value == bound,
                "{value:e} == {text}"
            );
        }
    }
}

#[test]
fn what_is_not_a_number_is_in_no_range_and_infinity_is_in_its_own() {
    let least = float("f4", "      min: -1.0e+39\n");
    let most = float("f8", "      max: 1.0e+308\n");
    for bits in [0x7fc0_0000_u32, 0xffc0_0000, 0x7f80_0001, 0xffff_ffff] {
        assert_eq!(read(&least, &bits.to_be_bytes()), "no match", "{bits:x}");
        let bits = f64::from(f32::from_bits(bits)).to_bits() | 1;
        assert_eq!(read(&most, &bits.to_be_bytes()), "no match", "{bits:x}");
    }
    let read = |source: &str, input: &[u8]| read(source, input) != "no match";
    assert!(read(&least, &f32::INFINITY.to_be_bytes()));
    assert!(read(&least, &f32::MIN.to_be_bytes()));
    assert!(!read(&least, &f32::NEG_INFINITY.to_be_bytes()));
    assert!(read(&most, &f64::NEG_INFINITY.to_be_bytes()));
    assert!(read(&most, &1.0e308_f64.to_be_bytes()));
    assert!(!read(&most, &f64::MAX.to_be_bytes()));
    assert!(!read(&most, &f64::INFINITY.to_be_bytes()));
}

#[test]
fn a_float_is_compared_wherever_it_is_read() {
    // Every round of a repetition, a field that is read or not, and
    // other fields kept all the while.
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: count
    type: u1
  - id: values
    type: f4
    repeat: expr
    repeat-expr: count
    valid:
      min: 1
  - id: last
    type: f8
    if: count == 2
    valid: 0.5
  - id: after
    type: u1
    valid: count
";
    let floats = |values: &[f32]| values.iter().flat_map(|one| one.to_le_bytes()).collect();
    let mut input: Vec<u8> = floats(&[1.0, 2.5]);
    input.insert(0, 2);
    input.extend(0.5_f64.to_le_bytes());
    input.push(2);
    assert_eq!(
        read(source, &input),
        r#"{"count":2,"values":[1,2.5],"last":0.5,"after":2}"#
    );
    let mut one: Vec<u8> = floats(&[4.0]);
    one.insert(0, 1);
    one.push(1);
    assert_eq!(read(source, &one), r#"{"count":1,"values":[4],"after":1}"#);
    // The second round is out, then the last float.
    let mut second: Vec<u8> = floats(&[1.0, 0.5]);
    second.insert(0, 2);
    second.extend(0.5_f64.to_le_bytes());
    second.push(2);
    assert_eq!(read(source, &second), "no match");
    let at = input.len() - 2;
    input[at] ^= 0x80;
    assert_eq!(read(source, &input), "no match");
    // An instance whose float is not what it must be is left out.
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u4be
instances:
  first:
    pos: 0
    type: f4be
    valid:
      max: 1.0
";
    assert_eq!(
        read(source, &1.0_f32.to_be_bytes()),
        r#"{"n":1065353216,"first":1}"#
    );
    assert_eq!(
        read(source, &2.0_f32.to_be_bytes()),
        r#"{"n":1073741824}; first (t/first): the bytes at its position do not match"#
    );
}

#[test]
fn what_cannot_be_said_of_a_float_is_refused_by_name() {
    let cases = [
        (
            "      min: other\n",
            "valid/on a float with other than a number written out",
        ),
        (
            "      any-of: [0.5, true]\n",
            "valid/on a float with other than a number written out",
        ),
        (
            "      eq: 9007199254740993\n",
            "valid/on a float with an integer of more than 53 bits",
        ),
        (
            "      max: -9007199254740993\n",
            "valid/on a float with an integer of more than 53 bits",
        ),
        ("      in-enum: true\n", "valid/in-enum on a float"),
        ("      expr: _ > 0.5\n", "expr/a float as a value"),
    ];
    for (valid, expected) in cases {
        let source = float("f8", valid) + "  - id: other\n    type: u1\n";
        let refusals = refused(&source);
        assert!(
            refusals.contains(&format!("t/foo: {expected}")),
            "{valid}: {refusals:?}"
        );
    }
    // The widest integer that is taken.
    let source = float("f8", "      eq: -9007199254740992\n");
    assert!(matches(
        &lowered(&source),
        &(-9007199254740992.0_f64).to_be_bytes()
    ));
    assert!(!matches(
        &lowered(&source),
        &(-9007199254740990.0_f64).to_be_bytes()
    ));
    // An expression that does not name the float holds or not.
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: foo
    type: f4be
    valid:
      expr: n == 1
";
    assert_eq!(read(source, &[1, 0, 0, 0, 0]), r#"{"n":1,"foo":0}"#);
    assert_eq!(read(source, &[2, 0, 0, 0, 0]), "no match");
}
