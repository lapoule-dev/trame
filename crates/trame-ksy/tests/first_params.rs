//! The parameters of the first type of a description, given a value from
//! outside: what each takes, what is told of one that does not fit, and the
//! plans written for the values, run on bytes by the reference engine.
//!
//! The descriptions of Kaitai's gallery and of its test suite are read
//! from their submodules when they are there.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_core::expr::Expr;
use trame_core::json::json;
use trame_core::lower::{Given, NEEDS_VALUES, Unfit, Unsupported, Value, lower, lower_given};
use trame_core::model::{Instance, InstanceBody, Library};
use trame_core::plan;
use trame_ksy::import::import;
use trame_ksy::load::load_from;

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    }
}

fn values(given: &[(&str, &str)]) -> Vec<(String, Value)> {
    let one = |&(name, value): &(&str, &str)| (name.to_string(), Value::from(value));
    given.iter().map(one).collect()
}

/// What a library read with these values finds in these bytes: the data,
/// `no match`, or the constructs in the way.
fn of(library: &Library, given: &[(&str, &str)], input: &[u8]) -> String {
    let given = match Given::of(library, &values(given)) {
        Ok(given) => given,
        Err(unfit) => panic!("unfit: {}", told(&unfit)),
    };
    let lowered = match lower_given(&given) {
        Ok(lowered) => lowered,
        Err(refused) => {
            let refused: Vec<String> = refused.iter().map(Unsupported::to_string).collect();
            return format!("refused: {}", refused.join(", "));
        }
    };
    assert_eq!(lowered.unread, Vec::<String>::new());
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(&lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// The same for a description written here.
fn read(source: &str, given: &[(&str, &str)], input: &[u8]) -> String {
    of(&library(source), given, input)
}

fn told(unfit: &[Unfit]) -> String {
    let lines: Vec<String> = unfit.iter().map(Unfit::to_string).collect();
    lines.join("\n")
}

/// What is told of these values: nothing when they all fit.
fn unfit(library: &Library, given: &[(String, Value)]) -> String {
    match Given::of(library, given) {
        Ok(_) => "fit".into(),
        Err(unfit) => told(&unfit),
    }
}

/// What is told of one value, given to a parameter `p` declared so.
fn one(declared: &str, value: impl Into<Value>) -> String {
    let source = format!(
        "meta:\n  id: t\nparams:\n  - id: p\n{declared}seq:\n  - id: a\n    type: u1\n\
         enums:\n  kind:\n    1: one\n    2: two\n    300: far\n"
    );
    unfit(&library(&source), &[("p".into(), value.into())])
}

/// What a parameter declared so holds of a value, as the first field of a
/// structure that it is compared with (`as` is how the field is read).
fn holds(declared: &str, value: impl Into<Value>, field: &str, input: &[u8]) -> bool {
    let source = format!(
        "meta:\n  id: t\n  endian: be\nparams:\n  - id: p\n{declared}seq:\n  - id: a\n{field}    \
         valid: p\nenums:\n  kind:\n    1: one\n    2: two\n    300: far\n"
    );
    let library = library(&source);
    let given = [("p".to_string(), value.into())];
    let given = Given::of(&library, &given).unwrap_or_else(|unfit| panic!("{}", told(&unfit)));
    let lowered = lower_given(&given).unwrap_or_else(|refused| panic!("{refused:?}"));
    plan::run(&lowered.plan, input).unwrap().is_some()
}

/// A description that uses numbers wherever a constant can stand.
const EVERYWHERE: &str = "
meta:
  id: t
params:
  - id: n
    type: u1
  - id: more
    type: bool
  - id: which
    type: u2
seq:
  - id: sized
    size: n + 1
  - id: counted
    type: u1
    repeat: expr
    repeat-expr: n
  - id: until
    type: u1
    repeat: until
    repeat-until: _ == n
  - id: only
    type: u1
    if: more
  - id: checked
    type: u1
    valid: n
  - id: at_least
    type: u1
    valid:
      min: n
      max: n * 2
  - id: listed
    type: u1
    valid:
      any-of: [0, n]
  - id: masked
    size: 1
    process: xor(n)
  - id: chosen
    type:
      switch-on: which
      cases:
        1: u1
        500: u2le
  - id: other
    type:
      switch-on: n
      cases:
        n: inner
types:
  inner:
    seq:
      - id: of_root
        size: _root.n
      - id: of_parent
        size: _parent.n
      - id: deeper
        type: deep
    types:
      deep:
        seq:
          - id: x
            type: u1
            valid: _root.n
instances:
  at:
    pos: n
    type: u1
";

#[test]
fn a_value_stands_wherever_a_constant_can() {
    let given = [("n", "2"), ("more", "true"), ("which", "500")];
    let input = b"abc\x07\x08\x05\x02\x09\x02\x04\x00\x40\x01\x02ABCD\x02";
    assert_eq!(
        read(EVERYWHERE, &given, input),
        "{\"sized\":\"616263\",\"counted\":[7,8],\"until\":[5,2],\"only\":9,\"checked\":2,\
         \"at_least\":4,\"listed\":0,\"masked\":\"42\",\"chosen\":513,\"other\":{\
         \"of_root\":\"4142\",\"of_parent\":\"4344\",\"deeper\":{\"x\":2}},\"at\":99}"
    );
    // Other values read other bytes.
    let given = [("n", "1"), ("more", "false"), ("which", "1")];
    let input = b"ab\x07\x01\x01\x02\x00\x40\x06AC\x01";
    assert_eq!(
        read(EVERYWHERE, &given, input),
        "{\"sized\":\"6162\",\"counted\":[7],\"until\":[1],\"checked\":1,\"at_least\":2,\
         \"listed\":0,\"masked\":\"41\",\"chosen\":6,\"other\":{\"of_root\":\"41\",\
         \"of_parent\":\"43\",\"deeper\":{\"x\":1}},\"at\":98}"
    );
    // And refuse them: `checked` is not 1, then `x` is not.
    for (at, byte) in [(4, 3), (11, 2)] {
        let mut input = input.to_vec();
        input[at] = byte;
        assert_eq!(read(EVERYWHERE, &given, &input), "no match", "{at}");
    }
}

#[test]
fn a_string_and_bytes_are_compared_with_what_is_read() {
    let source = "
meta:
  id: t
  encoding: ASCII
params:
  - id: word
    type: str
  - id: magic
    type: bytes
  - id: untyped
seq:
  - id: a
    size: 2
    valid: magic
  - id: b
    type: str
    size: 3
    valid: word
  - id: c
    size: 1
  - id: same
    type: u1
    if: c == untyped
  - id: d
    type: str
    size: 3
  - id: like
    type: u1
    if: d == word
  - id: e
    type:
      switch-on: d
      cases:
        word: u1
        _: u2le
  - id: f
    size: 2
    process: xor(magic)
instances:
  ahead:
    value: d == word
";
    let given = [("word", "abc"), ("magic", "CAfe"), ("untyped", "09")];
    assert_eq!(
        read(source, &given, b"\xca\xfeabc\x09\x01abc\x02\x03\xca\xff"),
        "{\"a\":\"cafe\",\"b\":\"abc\",\"c\":\"09\",\"same\":1,\"d\":\"abc\",\"like\":2,\"e\":3,\
         \"f\":\"0001\"}"
    );
    assert_eq!(
        read(source, &given, b"\xca\xfeabc\x08abd\x02\x03\xca\xff"),
        "{\"a\":\"cafe\",\"b\":\"abc\",\"c\":\"08\",\"d\":\"abd\",\"e\":770,\"f\":\"0001\"}"
    );
    assert_eq!(
        read(source, &given, b"\xca\xfeabd\x08abd\x02\x03\xca\xff"),
        "no match"
    );
    assert_eq!(
        read(source, &given, b"\xca\xffabc\x08abd\x02\x03\xca\xff"),
        "no match"
    );
}

/// An enum given to the first type, and asked for in every way.
const KIND: &str = "
meta:
  id: t
params:
  - id: kind
    type: u2
    enum: kind
seq:
  - id: one
    type: u1
    if: kind == kind::one
  - id: by_number
    type: u1
    if: kind.to_i == 9
  - id: chosen
    type:
      switch-on: kind
      cases:
        kind::two: u1
        _: inner
types:
  inner:
    seq:
      - id: nine
        type: u1
        if: _root.kind.to_i == 9
      - id: x
        type: u1
        if: _root.kind != t::kind::one
    enums:
      kind:
        7: one
enums:
  kind:
    1: one
    2: two
    3: two
";

#[test]
fn an_enum_is_given_by_name_or_by_number_named_or_not() {
    for (value, input, expected) in [
        ("one", &b"\x05"[..], r#"{"one":5,"chosen":{}}"#),
        ("1", b"\x05", r#"{"one":5,"chosen":{}}"#),
        ("0x2", b"\x05", r#"{"chosen":5}"#),
        // The first value of a name is the one that the name says.
        ("two", b"\x05", r#"{"chosen":5}"#),
        ("3", b"\x05", r#"{"chosen":{"x":5}}"#),
        // A number without a name is a value all the same.
        (
            "9",
            b"\x05\x06\x07",
            r#"{"by_number":5,"chosen":{"nine":6,"x":7}}"#,
        ),
    ] {
        assert_eq!(read(KIND, &[("kind", value)], input), expected, "{value}");
    }
}

#[test]
fn a_number_is_held_by_the_type_that_is_declared() {
    let fit = |declared: &str, least: i128, most: i128, shown: &str| {
        let declared = format!("    type: {declared}\n");
        for value in [least, most] {
            assert_eq!(
                one(&declared, Value::Int(value)),
                "fit",
                "{declared}{value}"
            );
            assert_eq!(one(&declared, value.to_string().as_str()), "fit");
        }
        for value in [least - 1, most + 1] {
            let takes = format!("it takes a number from {least} to {most} ({shown})");
            let expected = format!("p: {value} is out of range, {takes}");
            assert_eq!(one(&declared, Value::Int(value)), expected);
            let expected = format!("p: \"{value}\" is out of range, {takes}");
            assert_eq!(one(&declared, value.to_string().as_str()), expected);
        }
    };
    fit("u1", 0, 255, "u1");
    fit("s1", -128, 127, "s1");
    fit("u2le", 0, 65535, "u2le");
    fit("s2", -32768, 32767, "s2");
    fit("u4be", 0, 0xffff_ffff, "u4be");
    fit("s4", -0x8000_0000, 0x7fff_ffff, "s4");
    fit("u8", 0, u64::MAX.into(), "u8");
    fit("s8", i64::MIN.into(), i64::MAX.into(), "s8");
    fit("b3", 0, 7, "b3");
    fit("b64", 0, u64::MAX.into(), "b64");
}

#[test]
fn a_value_is_the_one_that_is_read() {
    let byte = "    type: u1\n";
    assert!(holds(byte, "0x1f", byte, &[31]));
    assert!(holds(byte, "0b11", byte, &[3]));
    assert!(!holds(byte, "0x1f", byte, &[30]));
    let signed = "    type: s2\n";
    assert!(holds(signed, "-2", signed, &[0xff, 0xfe]));
    assert!(holds(signed, Value::Int(-2), signed, &[0xff, 0xfe]));
    let single = "    type: f4\n";
    let bytes = 0.1f32.to_be_bytes();
    // The nearest float of four bytes, not the one of eight.
    assert!(holds(single, "0.1", single, &bytes));
    assert!(holds(single, Value::Float(0.1), single, &bytes));
    let double = "    type: f8\n";
    assert!(holds(double, "0.1", double, &0.1f64.to_be_bytes()));
    assert!(holds(double, "-3", double, &(-3f64).to_be_bytes()));
    assert!(holds(double, Value::Int(4), double, &4f64.to_be_bytes()));
    assert!(holds(double, "1e3", double, &1000f64.to_be_bytes()));
    let bytes = "    type: bytes\n";
    let two = "    size: 2\n";
    assert!(holds(bytes, Value::Bytes(vec![0, 255]), two, &[0, 255]));
    assert!(holds(bytes, "00fF", two, &[0, 255]));
    assert!(!holds(bytes, "00ff", two, &[0, 254]));
    // A name of an enum is the value it names.
    let kind = "    type: u2\n    enum: kind\n";
    assert!(holds(kind, "far", kind, &[1, 44]));
    assert!(holds(kind, "300", kind, &[1, 44]));
}

#[test]
fn a_value_of_another_sort_is_told_with_what_is_taken() {
    let number = "it takes a number from 0 to 255 (u1)";
    for (value, shown) in [
        (Value::from("ten"), "\"ten\""),
        ("".into(), "\"\""),
        ("1.5".into(), "\"1.5\""),
        ("1 + 1".into(), "\"1 + 1\""),
        ("true".into(), "\"true\""),
        (Value::Float(2.0), "2.0"),
        (Value::Bool(true), "true"),
        (Value::Bytes(vec![1]), "1 byte"),
        (Value::Bytes(vec![1, 2]), "2 bytes"),
    ] {
        let expected = format!("p: {shown} does not do, {number}");
        assert_eq!(one("    type: u1\n", value), expected);
    }
    // No deeper than an expression may be: an error, and no crash.
    let deep = format!("{}1{}", "(".repeat(200_000), ")".repeat(200_000));
    assert!(one("    type: u1\n", deep.as_str()).ends_with(number));
    let deep = "-".repeat(200_000) + "1";
    assert!(one("    type: f8\n", deep.as_str()).ends_with("it takes a number (f8)"));

    for value in ["yes", "1", "True", ""] {
        let expected = format!("p: {value:?} does not do, it takes true or false (bool)");
        assert_eq!(one("    type: bool\n", value), expected);
    }
    assert_eq!(
        one("    type: bool\n", Value::Int(1)),
        "p: 1 does not do, it takes true or false (bool)"
    );
    // One bit is true or false, unless an enum names its values.
    assert_eq!(one("    type: b1\n", "true"), "fit");
    assert_eq!(
        one("    type: b1\n", "1"),
        "p: \"1\" does not do, it takes true or false (b1)"
    );
    assert_eq!(one("    type: b1\n    enum: kind\n", "one"), "fit");

    for value in ["abc", "0g", "0x00", "é", " 00"] {
        let expected = format!("p: {value:?} does not do, it takes bytes in hexadecimal (bytes)");
        assert_eq!(one("    type: bytes\n", value), expected);
        assert_eq!(one("", value), expected);
    }
    assert_eq!(one("    type: bytes\n", ""), "fit");
    assert_eq!(one("", "00"), "fit");
    assert_eq!(
        one("", Value::Int(0)),
        "p: 0 does not do, it takes bytes in hexadecimal (bytes)"
    );
    assert_eq!(
        one("    type: str\n", Value::Int(1)),
        "p: 1 does not do, it takes a string (str)"
    );
    assert_eq!(one("    type: str\n", ""), "fit");

    for (value, shown) in [("abc", "\"abc\""), ("true", "\"true\"")] {
        let expected = format!("p: {shown} does not do, it takes a number (f4)");
        assert_eq!(one("    type: f4\n", value), expected);
    }
    // 1e39 is more than a float of four bytes holds.
    for (declared, value) in [
        ("f4", Value::from("1e39")),
        ("f8", Value::Float(f64::INFINITY)),
        ("f8", Value::Float(f64::NAN)),
    ] {
        let expected = format!("p: {value} is out of range, it takes a number ({declared})");
        assert_eq!(one(&format!("    type: {declared}\n"), value), expected);
    }
    assert_eq!(one("    type: f8\n", "1e39"), "fit");

    let kind = "    type: u1\n    enum: kind\n";
    let takes = "it takes a name of kind or a number from 0 to 255 (u1)";
    assert_eq!(
        one(kind, "three"),
        format!("p: \"three\" is not a name of the enum, {takes}")
    );
    // A name whose value the type does not hold.
    for value in ["far", "300"] {
        let expected = format!("p: \"{value}\" is out of range, {takes}");
        assert_eq!(one(kind, value), expected);
    }
    assert_eq!(
        one(kind, Value::Bool(true)),
        format!("p: true does not do, {takes}")
    );
    // An enum that is not there has no name, and a number is lowered no
    // further than a field of that enum is.
    let nowhere = "    type: u1\n    enum: nowhere\n";
    assert!(one(nowhere, "one").starts_with("p: \"one\" is not a name of the enum"));
}

#[test]
fn what_does_not_fit_is_told_all_at_once_the_missing_ones_first() {
    let source = "
meta:
  id: t
params:
  - id: a
    type: u1
  - id: b
    type: str
  - id: c
    type: inner
  - id: d
    type: io
  - id: e
    type: u2[]
  - id: f
    type: any
  - id: g
    type: struct
  - id: h
    type: inner[][]
  - id: i
    type: f8
  - id: same
    type: u1
  - id: also
    type: u1
  - id: fine
    type: u1
  - id: two
    type: u1
  - id: two
    type: u2
seq:
  - id: same
    type: u1
types:
  inner:
    seq:
      - id: x
        type: u1
instances:
  also:
    value: 1
";
    let library = library(source);
    let given = values(&[
        ("nope", "1"),
        ("fine", "1"),
        ("i", "1"),
        ("i", "1"),
        ("nope", "2"),
        ("c", "1"),
    ]);
    assert_eq!(
        unfit(&library, &given),
        "\
a: no value is given, it takes a number from 0 to 255 (u1)
b: no value is given, it takes a string (str)
c: a structure (inner) cannot be given from outside
d: a stream (io) cannot be given from outside
e: an array (u2[]) cannot be given from outside
f: a value of any type (any) cannot be given from outside
g: a structure (struct) cannot be given from outside
h: an array (inner[][]) cannot be given from outside
i: it is given twice
same: something else of the type has the same name
also: something else of the type has the same name
two: something else of the type has the same name
two: something else of the type has the same name
nope: the type has no such parameter"
    );
    // A type without parameters takes no value.
    let plain = Library {
        roots: vec![import("meta:\n  id: t\nseq:\n  - id: a\n    type: u1\n").unwrap()],
        imports: vec![Vec::new()],
    };
    assert_eq!(unfit(&plain, &[]), "fit");
    assert_eq!(
        unfit(&plain, &values(&[("a", "1")])),
        "a: the type has no such parameter"
    );
}

#[test]
fn without_values_the_first_type_is_refused_by_the_name_it_was() {
    let lowered = |given: &[(&str, &str)]| {
        let library = library(EVERYWHERE);
        let given = Given::of(&library, &values(given)).map(|given| lower_given(&given).is_ok());
        (lower(&library), given.map_err(|unfit| unfit.len()))
    };
    let given = [("n", "2"), ("more", "true"), ("which", "500")];
    let (without, with) = lowered(&given);
    let of_type = Unsupported {
        at: "t".into(),
        construct: NEEDS_VALUES.into(),
    };
    // What needs a constant is refused with it: the parameter is none yet.
    let case = Unsupported {
        at: "t/other".into(),
        construct: "switch/case that is not a constant".into(),
    };
    assert_eq!(without.unwrap_err(), [of_type, case]);
    assert_eq!(with, Ok(true));
    assert_eq!(lowered(&[]).1, Err(3));
}

#[test]
fn the_library_that_is_lowered_has_the_values_as_computed_instances() {
    let library = library(KIND);
    let given = Given::of(&library, &values(&[("kind", "two")])).unwrap();
    let [first] = &given.library().roots[..] else {
        panic!("one description");
    };
    assert_eq!(first.params, []);
    let instance = Instance {
        id: "kind".into(),
        body: InstanceBody::Value {
            value: Expr::Int(2),
            enum_name: Some(vec!["kind".into()]),
            cond: None,
            evidence: None,
        },
    };
    assert_eq!(first.instances, [instance]);
    // Without parameters it is the library itself.
    let plain = Library {
        roots: given.library().roots.clone(),
        imports: vec![Vec::new()],
    };
    let same = Given::of(&plain, &[]).unwrap();
    assert!(std::ptr::eq(same.library(), &plain));
}

/// A first type that reads itself: a field of it, one of a type inside it,
/// and an instance. Each hands it its parameters; what was given from
/// outside stays with the outermost one, which `_root` is everywhere.
const AGAIN: &str = "
meta:
  id: t
params:
  - id: n
    type: u1
  - id: tail
    type: bool
seq:
  - id: body
    size: n
  - id: of_root
    size: _root.n
  - id: inner
    type: inner
    if: tail
  - id: next
    type: t(n - 1, false)
    if: n > 1
types:
  inner:
    seq:
      - id: up
        size: _parent.n
      - id: n
        type: u1
      - id: t
        type: t(1, n == 9)
instances:
  far:
    pos: 0
    type: t(1, false)
    if: tail
";

#[test]
fn a_first_type_that_reads_itself_is_handed_its_parameters_there() {
    // The outermost: 3 bytes, 3 of `_root`, the type inside it with 3
    // bytes and `n`, then a `t` of 1 and its 3 of `_root`. Then the next
    // `t` of 2, and its next of 1.
    let input = b"abcABCxyz\x00k123deDEFgGHI";
    let far = r#""far":{"body":"61","of_root":"626341"}"#;
    assert_eq!(
        read(AGAIN, &[("n", "3"), ("tail", "true")], input),
        [
            r#"{"body":"616263","of_root":"414243","#,
            r#""inner":{"up":"78797a","n":0,"t":{"body":"6b","of_root":"313233"}},"#,
            r#""next":{"body":"6465","of_root":"444546","#,
            r#""next":{"body":"67","of_root":"474849"}},"#,
            far,
            "}"
        ]
        .concat()
    );
    // Read again, it has its own `n` and not the one of outside.
    assert_eq!(
        read(AGAIN, &[("n", "2"), ("tail", "false")], b"abABcCD"),
        r#"{"body":"6162","of_root":"4142","next":{"body":"63","of_root":"4344"}}"#
    );
}

#[test]
fn a_first_type_read_again_knows_the_values_of_the_outermost_as_constants() {
    // Only a constant is a case.
    let source = "
meta:
  id: t
params:
  - id: n
    type: u1
seq:
  - id: k
    type: u1
  - id: chosen
    type:
      switch-on: k
      cases:
        _root.n: u1
        _: u2le
  - id: next
    type: t(1)
    if: n == 3
";
    assert_eq!(
        read(source, &[("n", "3")], b"\x03\x05\x03\x06"),
        r#"{"k":3,"chosen":5,"next":{"k":3,"chosen":6}}"#
    );
    assert_eq!(
        read(source, &[("n", "3")], b"\x01\x05\x00\x01\x06\x00"),
        r#"{"k":1,"chosen":5,"next":{"k":1,"chosen":6}}"#
    );
}

#[test]
fn a_first_type_read_again_is_the_same_type_as_the_outermost() {
    // An element that is asked of `_root`, seen as the type or not, and an
    // instance: the outermost and the one inside read it, or neither.
    let source = |size: &str, more: &str| {
        format!(
            "
meta:
  id: t
params:
  - id: n
    type: u1
seq:
  - id: sizes
    type: u1
    repeat: expr
    repeat-expr: n
  - id: next
    type: t(1)
    if: n == 2
  - id: body
    size: {size}
instances:
  first:
    pos: 0
    type: u1
{more}"
        )
    };
    let input = [1, 3, 5, b'a', b'b', b'c', b'd'];
    for size in ["_root.sizes[n % 2]", "_root.as<t>.sizes[n % 2]"] {
        assert_eq!(
            read(&source(size, ""), &[("n", "2")], &input),
            concat!(
                r#"{"sizes":[1,3],"next":{"sizes":[5],"body":"616263","first":1},"#,
                r#""body":"64","first":1}"#
            ),
            "{size}"
        );
    }
    let library = library(&source("1", "  nowhere:\n    type: u1\n"));
    let given = Given::of(&library, &values(&[("n", "2")])).unwrap();
    assert_eq!(lower_given(&given).unwrap().unread, ["t/nowhere"]);
}

/// A directory of its own for a test, removed at the end.
struct Files(PathBuf);

impl Files {
    fn new(test: &str, files: &[(&str, &str)]) -> Files {
        let name = format!("trame-first-params-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for (name, text) in files {
            fs::write(dir.join(name), text).unwrap();
        }
        Files(dir)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn an_import_that_reads_the_first_type_gives_it_its_parameters() {
    let first = "
meta:
  id: a
  imports: [b, c]
params:
  - id: n
    type: u1
seq:
  - id: body
    size: n
  - id: of_root
    size: _root.n
  - id: b
    type: b
    if: n > 1
  - id: c
    type: c
    if: n > 1
";
    let second = "
meta:
  id: b
  imports: [a]
seq:
  - id: k
    type: u1
  - id: a
    type: a(k)
    if: k == 1
";
    // `_root` is the structure that was read first, whatever description
    // it is in: here the one that reads `a`.
    let third = "
meta:
  id: c
  imports: [a]
instances:
  n:
    value: 1
seq:
  - id: a
    type: a(_root.n)
";
    let dir = Files::new(
        "cycle",
        &[("a.ksy", first), ("b.ksy", second), ("c.ksy", third)],
    );
    let library = load_from(&dir.0.join("a.ksy"), &[&dir.0]).unwrap();
    // The first description is read by two others.
    assert_eq!(library.imports[1..], [vec![0], vec![0]]);
    let expected = [
        r#"{"body":"616263","of_root":"414243","#,
        r#""b":{"k":1,"a":{"body":"78","of_root":"79"}},"#,
        r#""c":{"a":{"body":"7a","of_root":"77"}}}"#,
    ];
    assert_eq!(
        of(&library, &[("n", "3")], b"abcABC\x01xyzw"),
        expected.concat()
    );
}

#[test]
fn a_description_that_reads_itself_is_not_taken_for_the_first() {
    let first = "
meta:
  id: a
  imports: [b]
params:
  - id: n
    type: u1
seq:
  - id: body
    size: n
  - id: b
    type: b
";
    let second = "
meta:
  id: b
seq:
  - id: more
    type: u1
  - id: next
    type: b
    if: more == 1
";
    let dir = Files::new("other", &[("a.ksy", first), ("b.ksy", second)]);
    let library = load_from(&dir.0.join("a.ksy"), &[&dir.0]).unwrap();
    assert_eq!(
        of(&library, &[("n", "2")], b"ab\x01\x00"),
        r#"{"body":"6162","b":{"more":1,"next":{"more":0}}}"#
    );
}

#[test]
fn a_parameter_of_a_type_inside_hides_the_one_of_outside() {
    let source = "
meta:
  id: t
params:
  - id: n
    type: u1
seq:
  - id: a
    type: inner(n + 1)
types:
  inner:
    params:
      - id: n
        type: u1
    seq:
      - id: own
        size: n
      - id: above
        size: _parent.n
      - id: top
        size: _root.n
";
    assert_eq!(
        read(source, &[("n", "1")], b"abcd"),
        r#"{"a":{"own":"6162","above":"63","top":"64"}}"#
    );
}

#[test]
fn a_value_is_the_order_of_the_bytes_too() {
    let source = "
meta:
  id: t
  endian:
    switch-on: order
    cases:
      1: le
      2: be
params:
  - id: order
    type: u1
seq:
  - id: a
    type: u2
";
    assert_eq!(read(source, &[("order", "1")], &[1, 2]), r#"{"a":513}"#);
    assert_eq!(read(source, &[("order", "2")], &[1, 2]), r#"{"a":258}"#);
    // It is a case too, which only a constant is.
    let source = &source.replace("switch-on: order", "switch-on: 2");
    let source = &source.replace("      2: be", "      order: be");
    assert_eq!(read(source, &[("order", "2")], &[1, 2]), r#"{"a":258}"#);
}

#[test]
fn what_is_asked_of_root_is_a_constant_wherever_it_is_asked() {
    // Asked of `_root`, a computed instance is no constant that a string
    // is compared with: each of these needs the value itself.
    let source = "
meta:
  id: t
  encoding: ASCII
  endian:
    switch-on: '_root.word == \"abc\" ? 1 : 2'
    cases:
      1: le
      2: be
params:
  - id: word
    type: str
seq:
  - id: s
    type: str
    size: 3
  - id: two
    type: u2
  - id: sized
    size: '_root.word == s ? 2 : 1'
  - id: only
    type: u1
    if: _root.word == s
  - id: counted
    type: u1
    repeat: expr
    repeat-expr: '_root.word == s ? 2 : 1'
  - id: until
    type: u1
    repeat: until
    repeat-until: '_ == (_root.word == s ? 2 : 1)'
  - id: chosen
    type:
      switch-on: '_root.word == s ? 1 : 2'
      cases:
        1: u1
        2: part(1)
  - id: in_case
    type:
      switch-on: two
      cases:
        1: part(5)
        _: 'part(_root.word == s ? 2 : 1)'
  - id: handed
    type: 'part(_root.word == s ? 2 : 1)'
  - id: masked
    size: 1
    process: 'xor(_root.word == s ? 1 : 2)'
  - id: ranged
    type: u1
    valid:
      min: '_root.word == s ? 2 : 1'
  - id: listed
    type: str
    size: 3
    valid:
      any-of: ['\"xyz\"', word]
  - id: same
    type: u1
    if: is_same
  - id: maybe
    size: three
    if: _root.word == s
  - id: inner
    type: inner
instances:
  is_same:
    value: _root.word == s
  three:
    value: 1539 / two
    if: _root.word == s
  far:
    pos: '_root.word == s ? 1 : 0'
    size: '_root.word == s ? 2 : 1'
types:
  part:
    params:
      - id: n
        type: u1
    seq:
      - id: x
        size: n
  inner:
    meta:
      endian:
        switch-on: '_root.word == _parent.s ? 1 : 2'
        cases:
          1: be
          2: le
    seq:
      - id: two
        type: u2
      - id: deep
        type: deep
    types:
      deep:
        seq:
          - id: name
            type: str
            size: 3
          - id: same
            type: u1
            if: _root.word == name
";
    let input = b"abc\x01\x02AB\x05\x01\x02\x09\x02\x07CDEF\x40\x02abc\x09GHI\x01\x02abc\x04";
    let expected = [
        r#"{"s":"abc","two":513,"sized":"4142","only":5,"counted":[1,2],"until":[9,2],"#,
        r#""chosen":7,"in_case":{"x":"4344"},"handed":{"x":"4546"},"masked":"41","ranged":2,"#,
        r#""listed":"abc","same":9,"maybe":"474849","#,
        r#""inner":{"two":258,"deep":{"name":"abc","same":4}},"far":"6263"}"#,
    ];
    assert_eq!(read(source, &[("word", "abc")], input), expected.concat());
    let input = b"abc\x01\x02A\x01\x09\x01DCE\x40\x01xyz\x01\x02abd\x04";
    let expected = [
        r#"{"s":"abc","two":258,"sized":"41","counted":[1],"until":[9,1],"#,
        r#""chosen":{"x":"44"},"in_case":{"x":"43"},"handed":{"x":"45"},"masked":"42","#,
        r#""ranged":1,"listed":"xyz","inner":{"two":513,"#,
        r#""deep":{"name":"abd","same":4}},"far":"61"}"#,
    ];
    assert_eq!(read(source, &[("word", "abd")], input), expected.concat());
}

/// Descriptions of Kaitai, when its submodule is there.
fn kaitai(part: &str) -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai");
    let dir = dir.join(part);
    if fs::read_dir(&dir).is_ok_and(|mut files| files.next().is_some()) {
        return Some(dir);
    }
    eprintln!("skipped: kaitai/{part} is not there (git submodule update --init kaitai/{part})");
    None
}

#[test]
fn a_description_of_the_suite_reads_its_file_with_its_values() {
    let Some(suite) = kaitai("tests") else { return };
    let formats = suite.join("formats");
    let library = load_from(&formats.join("params_def.ksy"), &[&formats]).unwrap();
    // The values and the data that the suite says for this description.
    let input = fs::read(suite.join("src/term_strz.bin")).unwrap();
    assert_eq!(
        of(&library, &[("len", "5"), ("has_trailer", "true")], &input),
        r#"{"buf":"foo|b","trailer":97}"#
    );
    assert_eq!(
        of(&library, &[("len", "3"), ("has_trailer", "false")], &input),
        r#"{"buf":"foo"}"#
    );
    // Enums of descriptions that are imported.
    let imported = formats.join("params_def_enum_imported.ksy");
    let library = load_from(&imported, &[&formats]).unwrap();
    let given = values(&[("pet_1_param", "cat"), ("pet_2_param", "dog")]);
    let told = unfit(&library, &given);
    assert_eq!(
        told,
        "pet_2_param: \"dog\" is not a name of the enum, it takes a name of \
         enum_deep::container1::container2::animal or a number from 0 to 4294967295 (u4)"
    );
}

#[test]
fn the_descriptions_of_the_gallery_are_lowered_with_their_values() {
    let Some(gallery) = kaitai("formats") else {
        return;
    };
    let load = |name: &str| load_from(&gallery.join(name), &[&gallery]).unwrap();
    // The example of the documentation of `bcd`: 31337, in two forms.
    let bcd = load("common/bcd.ksy");
    let given = |bits, little| {
        [
            ("num_digits", "8"),
            ("bits_per_digit", bits),
            ("is_le", little),
        ]
    };
    let digits = |digits: &str| format!("{{\"digits\":[{digits}]}}");
    assert_eq!(
        of(&bcd, &given("8", "false"), &[0, 0, 0, 3, 1, 3, 3, 7]),
        digits("0,0,0,3,1,3,3,7")
    );
    assert_eq!(
        of(&bcd, &given("4", "true"), &[0x73, 0x31, 0x30, 0]),
        digits("7,3,3,1,3,0,0,0")
    );
    // A datagram of UDP (17), and options (0) that a datagram follows: the
    // first type, read again by a type inside it, is handed 17.
    let body = load("network/protocol_body.ksy");
    let datagram = b"\x00\x35\x00\x36\x00\x0b\x12\x34xyz";
    let read =
        r#"{"body":{"src_port":53,"dst_port":54,"length":11,"checksum":4660,"body":"78797a"}}"#;
    assert_eq!(of(&body, &[("protocol_num", "17")], datagram), read);
    let input = [&b"\x11\x04abc"[..], datagram].concat();
    assert_eq!(
        of(&body, &[("protocol_num", "0")], &input),
        format!(
            "{{\"body\":{{\"next_header_type\":17,\"hdr_ext_len\":4,\"body\":\"616263\",\
             \"next_header\":{read}}}}}"
        )
    );
    // One takes a structure.
    let dcmp = load("macos/resource_compression/dcmp_2.ksy");
    assert_eq!(
        unfit(&dcmp, &values(&[("len_decompressed", "4")])),
        "header_parameters_with_io: a structure (bytes_with_io) cannot be given from outside"
    );
}

#[test]
fn a_report_tells_apart_what_needs_values() {
    let plain = "meta:\n  id: plain\nseq:\n  - id: a\n    type: u1\n";
    let takes = "meta:\n  id: takes\nparams:\n  - id: n\n    type: u1\nseq:\n  - id: a\n";
    let sized = format!("{takes}    size: n\n");
    let own = "    size: 1\n    process: mine([])\n";
    let refused = format!("{}{own}", plain.replace("    type: u1\n", ""));
    let both = format!("{takes}{own}");
    let files = [
        ("a.ksy", plain),
        ("b.ksy", &sized),
        ("c.ksy", &refused),
        ("d.ksy", &both),
    ];
    let dir = Files::new("report", &files);
    let report = |dir: &Path| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ksy-lower"));
        let output = command.arg(dir).arg("somewhere").output().unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    };
    let expected = "\
# Descriptions lowered to plans

- Source: somewhere
- Descriptions read: 4
- Lowered: 1 (25.0 %)
- Lowered with nothing left unread: 1 (25.0 %)
- Refused: 1
- Needing values for the parameters of their first type: 2
- Not read: 0

## What stands in the way

\"Alone\" counts the descriptions that nothing else stops.

| Construct | Descriptions | Places | Alone |
|---|---:|---:|---:|
| `process/argument that is an empty list` | 1 | 1 | 1 |

## Descriptions

| Description | Rules | Fields | Instances unread | In the way |
|---|---:|---:|---:|---|
| `a.ksy` | 1 | 1 | 0 | |
| `b.ksy` | | | | needs values for its parameters |
| `c.ksy` | | | | `process/argument that is an empty list` |
| `d.ksy` | | | | needs values for its parameters, `process/argument that is an empty list` |
";
    assert_eq!(report(&dir.0), expected);
    // Nothing is said of them when there are none.
    fs::remove_file(dir.0.join("b.ksy")).unwrap();
    fs::remove_file(dir.0.join("d.ksy")).unwrap();
    assert!(!report(&dir.0).contains("values"));
}
