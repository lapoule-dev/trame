//! Functions of `process` that a description names and does not define:
//! how a field that calls one is lowered, what the function is handed, and
//! what a plan cannot hand, refused by name. The plans are run by the
//! reference engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, Unsupported, lower};
use trame_core::model::{Library, Process};
use trame_core::plan::build::{decode, field, num, skip, sub};
use trame_core::plan::{
    self, Arg, Decoder, Error, Functions, Given, MAX_ARGS, Num, Op, Reason, Undecoded,
};
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap_or_else(|error| panic!("{error}\n{source}"))],
        imports: vec![Vec::new()],
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}\n{source}"))
}

fn refused(source: &str) -> Vec<String> {
    match lower(&library(source)) {
        Ok(lowered) if lowered.unread.is_empty() => vec!["lowered".into()],
        Ok(lowered) => lowered.why_unread[0]
            .iter()
            .map(Unsupported::to_string)
            .collect(),
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// A description whose first type is `t`, little-endian.
fn described(rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n{rest}")
}

/// An argument, as the text that a function was handed it.
fn told(arg: &Arg) -> String {
    match arg {
        Arg::Int(value) => format!("{value}"),
        Arg::Float(value) => format!("{value:?}"),
        Arg::Bool(value) => format!("{value}"),
        Arg::Str(value) => format!("'{value}'"),
        Arg::Bytes(value) => format!("{value:02x?}"),
    }
}

/// `said` gives what it was handed as text, then `|` and the bytes; `twice`
/// gives the bytes two times; `odd` fails for an even count of them.
fn functions() -> Functions {
    Functions::new()
        .with("said", |args| {
            let args: Vec<String> = args.iter().map(told).collect();
            let args = args.join(" ");
            Ok(Box::new(move |bytes: &[u8]| {
                Ok([args.as_bytes(), b"|", bytes].concat())
            }))
        })
        .with("nested.deeply.twice", |args| match args {
            [] => Ok(Box::new(|bytes: &[u8]| Ok([bytes, bytes].concat()))),
            _ => Err("it takes nothing".into()),
        })
        .with("odd", |_| {
            Ok(Box::new(|bytes: &[u8]| match bytes.len() % 2 {
                1 => Ok(bytes.to_vec()),
                _ => Err(format!("{} bytes", bytes.len())),
            }))
        })
}

/// The data a description finds in these bytes, once nothing is left
/// unread.
fn data(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new(), "{source}");
    let most = plan::most_steps(input.len());
    let (found, _, _) = plan::run_with(&lowered.plan, input, most, &functions());
    match found.unwrap() {
        Some(parsed) => json(&lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// What `said` is handed for these arguments, in the field `x` of one byte
/// that follows what `before` describes, `rest` coming after.
fn handed(before: &str, args: &str, rest: &str, input: &[u8]) -> String {
    let source = with_arguments(before, args, rest);
    let data = data(&source, input);
    let (_, said) = data
        .split_once(r#""x":{"said":""#)
        .unwrap_or_else(|| panic!("{data}\n{source}"));
    said.split_once('|').unwrap().0.into()
}

fn with_arguments(before: &str, args: &str, rest: &str) -> String {
    described(&format!(
        "seq:\n{before}  - id: x\n    size: 1\n    process: 'said({args})'\n    type: words\n{rest}\
         types:\n  words:\n    seq:\n      - {{id: said, type: str, size-eos: true}}\n{TYPES}"
    ))
}

/// The other types that the arguments name.
const TYPES: &str = "
  flags:
    seq:
      - {id: on, type: b1}
      - {id: named, type: b1, enum: yes_no}
      - {id: two, type: b2}
      - {id: rest, type: b4}
      - {id: n, type: u1}
    instances:
      same: {value: 'on'}
      big: {value: 'n > 1'}
      half: {value: 'n / 2.0'}
  one_flag:
    params:
      - {id: given, type: bool}
      - {id: bit, type: b1}
      - {id: named, type: b1, enum: yes_no}
      - {id: many, type: u1}
    seq:
      - {id: x, size: 1, process: 'said(given, bit, named, many)', type: words}
  all_flags:
    params: [{id: all, type: 'bool[]'}]
    seq:
      - {id: x, size: 1, process: 'said(all[0], all[1])', type: words}
enums:
  yes_no: {0: 'no', 1: 'yes'}
";

const FLAGS: &str = "  - {id: f, type: flags}\n";

#[test]
fn a_field_is_what_the_function_gives() {
    // More bytes than were read, for bytes and for a type.
    let source = described(
        "
seq:
  - {id: a, size: 2, process: nested.deeply.twice}
  - {id: b, size: 1, process: nested.deeply.twice(), type: pair}
  - {id: c, type: u1}
types:
  pair:
    seq:
      - {id: one, type: u1}
      - {id: two, type: u1}
",
    );
    let expected = r#"{"a":"01020102","b":{"one":3,"two":3},"c":4}"#;
    assert_eq!(data(&source, &[1, 2, 3, 4]), expected);
    // Up to a terminator, in counted bytes cut by one, in what is left, and
    // as the elements of an array.
    let source = described(
        "
seq:
  - {id: a, terminator: 0, process: nested.deeply.twice}
  - {id: b, size: 3, terminator: 0, process: nested.deeply.twice}
  - {id: c, size: 1, repeat: expr, repeat-expr: 2, process: nested.deeply.twice}
  - {id: d, size-eos: true, process: nested.deeply.twice}
",
    );
    let input = [1, 2, 0, 3, 0, 4, 5, 6, 7];
    let expected = r#"{"a":"01020102","b":"0303","c":["0505","0606"],"d":"0707"}"#;
    assert_eq!(data(&source, &input), expected);
}

#[test]
fn a_function_that_says_that_it_failed_is_no_match_with_its_reason() {
    let source = described("seq:\n  - {id: a, size-eos: true, process: odd(1)}\n");
    assert_eq!(data(&source, &[1, 2, 3]), r#"{"a":"010203"}"#);
    assert_eq!(data(&source, &[1, 2]), "no match");
    let lowered = lowered(&source);
    let (found, stopped) = plan::run_explained_with(&lowered.plan, &[1, 2], &functions());
    assert_eq!(found, Ok(None));
    let expected = Reason::Undecoded(Undecoded::Function {
        name: "odd".into(),
        why: "2 bytes".into(),
    });
    assert_eq!(stopped.unwrap().tries[0].why, expected);
}

#[test]
fn a_description_is_a_plan_that_names_the_function() {
    let source = described("seq:\n  - {id: a, size: 5, process: 'a.b(7, true, [1, 2], \"x\")'}\n");
    let lowered = lowered(&source);
    let args = vec![
        Given::Int(num(7)),
        Given::Bool(num(1)),
        Given::Bytes {
            on: num(0),
            of: vec![vec![1, 2]],
        },
        Given::Str {
            on: num(0),
            of: vec!["x".into()],
        },
    ];
    let name = "a.b".to_string();
    let function = Decoder::Function { name, args };
    let decoded = decode(function, field(0, skip(Num::Left)));
    assert_eq!(
        lowered.plan.rules[0].body,
        Op::Seq(vec![sub(num(5), decoded)])
    );
    // Without it, the run says which one is missing.
    let missing = plan::run(&lowered.plan, &[1, 2, 3, 4, 5]).unwrap_err();
    let named = matches!(&missing, Error::Function(plan::Broken::NotGiven(name)) if name == "a.b");
    assert!(named, "{missing:?}");
}

#[test]
fn numbers_and_conditions_are_told_apart() {
    let input = &[0b1111_0000, 200, 9];
    for (arg, expected) in [
        // Integers.
        ("7", "7"),
        ("-7", "-7"),
        ("f.n", "200"),
        ("f.n - 201", "-1"),
        ("f.two", "3"),
        ("f.n & 1", "0"),
        ("true.to_i", "1"),
        ("f.n > 1 ? 5 : 6", "5"),
        ("yes_no::yes", "1"),
        ("f.named", "1"),
        ("f.named.to_i", "1"),
        ("0x7fff_ffff_ffff_ffff", "9223372036854775807"),
        // Conditions.
        ("true", "true"),
        ("false", "false"),
        ("f.on", "true"),
        ("not f.on", "false"),
        ("f.same", "true"),
        ("f.big", "true"),
        ("f.n == 200", "true"),
        ("f.n != 200", "false"),
        ("f.n < 200", "false"),
        ("f.n <= 200", "true"),
        ("f.n > 200", "false"),
        ("f.n >= 200", "true"),
        ("f.on and f.n == 1", "false"),
        ("f.on or f.n == 1", "true"),
        ("f.n > 1 ? f.on : false", "true"),
        ("[f.on, false][1]", "false"),
        ("[false, f.on].last", "true"),
        ("_io.eof", "true"),
        ("f._io.eof", "true"),
        ("f.named == yes_no::no", "false"),
        // Floats.
        ("1.5", "1.5"),
        ("f.half", "100.0"),
        ("f.n * 0.5", "100.0"),
        ("-0.0", "-0.0"),
        ("f.on ? 1 : 2.5", "1.0"),
        ("1.5 > 1", "true"),
    ] {
        assert_eq!(handed(FLAGS, arg, "", input), expected, "{arg}");
    }
    // Many at once, in order.
    let all = handed(FLAGS, "1, f.on, 0.5, \"a b\", [3], 2", "", input);
    assert_eq!(all, "1 true 0.5 'a b' [03] 2");
}

#[test]
fn a_condition_is_one_through_what_holds_or_hands_it() {
    // An array of bits, read, read at a place, or made.
    let bits = "  - {id: bits, type: b1, repeat: expr, repeat-expr: 8}\n";
    let more = "instances:\n  made: {value: '[bits[0], bits[1]]'}\n  far: {pos: 0, type: b1}\n  \
                all: {pos: 0, type: b1, repeat: expr, repeat-expr: 2}\n";
    for (arg, expected) in [
        ("bits[0]", "true"),
        ("bits.last", "false"),
        ("bits[1].to_i", "0"),
        ("made[1]", "false"),
        ("made.first", "true"),
        ("far", "true"),
        ("all[1]", "false"),
    ] {
        assert_eq!(
            handed(bits, arg, more, &[0b1000_0000, 9]),
            expected,
            "{arg}"
        );
    }
    // A parameter says that it is one.
    let one = "  - {id: one, type: 'one_flag(true, true, yes_no::yes, 1)'}\n";
    let source = with_arguments(one, "1", "");
    let expected = r#"{"one":{"x":{"said":"true true 1 1|a"}},"x":{"said":"1|b"}}"#;
    assert_eq!(data(&source, b"ab"), expected);
    // So does one that is an array of them, whose elements are.
    let all = "  - {id: b, type: b1, repeat: expr, repeat-expr: 8}\n  \
               - {id: all, type: 'all_flags(b)'}\n";
    let found = data(&with_arguments(all, "1", ""), &[0b1000_0000, b'a', b'b']);
    assert!(
        found.contains(r#""all":{"x":{"said":"true false|a"}}"#),
        "{found}"
    );
    let whole = with_arguments(all, "1", "").replace("said(all[0], all[1])", "said(all)");
    let found = refused(&whole);
    assert_eq!(
        found,
        ["t::all_flags/x: expr/parameter that is not an integer"]
    );
    // A structure above, and the first one.
    let source = described(
        "
seq:
  - {id: on, type: b1}
  - {id: inner, type: inner}
types:
  inner:
    seq:
      - {id: x, size: 1, process: 'said(_parent.on, _root.on, not _root.on)', type: words}
  words:
    seq:
      - {id: said, type: str, size-eos: true}
",
    );
    let expected = r#"{"on":true,"inner":{"x":{"said":"true true false|b"}}}"#;
    assert_eq!(data(&source, &[0x80, b'b']), expected);
    // One that is worked out from itself is told to be nothing, and the
    // search ends.
    let itself = "instances:\n  a: {value: b}\n  b: {value: a}\n";
    let found = refused(&with_arguments("", "a", itself));
    assert_eq!(found, ["t/x: instance/defined by itself"]);
    // One that is far down is found as far as the lowering goes, and past
    // that it is refused.
    let chain = |long: usize| {
        let one = |at: usize| format!("  i{at}: {{value: i{}}}\n", at + 1);
        let chain: String = (0..long).map(one).collect();
        format!("instances:\n{chain}  i{long}: {{value: 'true'}}\n")
    };
    assert_eq!(handed("", "i0", &chain(40), &[9]), "true");
    let found = refused(&with_arguments("", "i0", &chain(5000)));
    assert_eq!(found, ["t/x: expr/nested more than 64 deep"]);
}

#[test]
fn constants_are_handed_as_they_are_and_chosen_by_a_condition() {
    let input = &[0b1111_0000, 2, 9];
    for (arg, expected) in [
        ("[0x20, 0x30]", "[20, 30]"),
        ("\"warp\"", "'warp'"),
        ("\"\"", "''"),
        ("f.on ? [1] : [2, 3]", "[01]"),
        ("not f.on ? [1] : [2, 3]", "[02, 03]"),
        ("f.on ? \"a\" : \"bc\"", "'a'"),
        ("f.n == 1 ? \"a\" : f.n == 2 ? \"b\" : \"c\"", "'b'"),
        ("f.n == 1 ? \"a\" : f.n == 3 ? \"b\" : \"c\"", "'c'"),
        ("f.n == 1 ? \"a\" : f.n == 2 ? \"a\" : \"c\"", "'a'"),
        ("word", "'weft'"),
        ("run", "[0a, 0b]"),
        ("f.on ? run : [1]", "[0a, 0b]"),
        // A list that is more than bytes is refused, and one in range is
        // bytes whatever its length.
        ("[0, 255]", "[00, ff]"),
    ] {
        let named = "instances:\n  word: {value: '\"weft\"'}\n  run: {value: '[10, 11]'}\n";
        assert_eq!(handed(FLAGS, arg, named, input), expected, "{arg}");
    }
    // The same constant is in the plan once.
    let source = with_arguments(FLAGS, "f.on ? [1] : f.n == 1 ? [2] : [1]", "");
    let plan = lowered(&source).plan;
    let written = format!("{:?}", plan.rules[0].body);
    assert!(written.contains("of: [[1], [2]]"), "{written}");
}

#[test]
fn the_position_is_that_after_the_bytes_of_the_field() {
    // As for a key: the bytes are read when the function is made.
    let source = |keys: &str| {
        with_arguments(
            "  - {id: a, type: u1}\n",
            "_io.pos, _io.pos % 2 == 0, _io.pos == 4 ? [1] : [2], a",
            "",
        )
        .replace("    size: 1\n", keys)
    };
    let said = |found: String| {
        let (_, said) = found.split_once(r#""said":""#).unwrap();
        said.split_once('"').unwrap().0.to_string()
    };
    let counted = data(&source("    size: 3\n"), b"\x07bcde");
    assert_eq!(said(counted), "4 true [01] 7|bcd");
    // Past the terminator when it is consumed, before it when it is not.
    let ended = data(&source("    terminator: 0x64\n"), b"\x07bcde");
    assert_eq!(said(ended), "4 true [01] 7|bc");
    let kept = data(
        &source("    terminator: 0x64\n    consume: false\n"),
        b"\x07bcde",
    );
    assert_eq!(said(kept), "3 false [02] 7|bc");
    // Each element has its own.
    let source = described(
        "
seq:
  - id: x
    size: 2
    repeat: expr
    repeat-expr: 3
    process: 'said(_index, _io.pos + 13 * _index, _index == 1 ? [0x20, 0x30] : [0x40])'
    type: words
types:
  words:
    seq:
      - {id: said, type: str, size-eos: true}
",
    );
    let expected =
        r#"{"x":[{"said":"0 2 [40]|ab"},{"said":"1 17 [20, 30]|cd"},{"said":"2 32 [40]|ef"}]}"#;
    assert_eq!(data(&source, b"abcdef"), expected);
    // Worked out once, in one look ahead, and nothing is looked at when
    // no argument needs it.
    let ahead = |args: &str| {
        let plan = lowered(&with_arguments("", args, "")).plan;
        format!("{:?}", plan.rules).matches("Ahead").count()
    };
    assert_eq!(ahead("_io.pos, _io.pos + 1"), 1);
    assert_eq!(ahead("1, 2"), 0);
}

#[test]
fn what_an_argument_reads_ahead_is_read_before_the_function_is_made() {
    // An instance read at a place, and one of a structure.
    let far = "  - {id: a, type: u1}\n";
    let instances = "instances:\n  far: {pos: 2, type: u1}\n  up: {value: 'far > 1'}\n";
    let found = handed(far, "far, up, a", instances, &[7, b'x', 9]);
    assert_eq!(found, "9 true 7");
}

#[test]
fn what_a_plan_cannot_hand_is_refused_by_name() {
    let before = "  - {id: f, type: flags}\n  - {id: raw, size: 2}\n  \
                  - {id: word, type: str, size: 2}\n  \
                  - {id: many, type: u1, repeat: expr, repeat-expr: 2}\n  \
                  - {id: runs, size: 1, repeat: expr, repeat-expr: 2}\n  \
                  - {id: magic, contents: [1, 2]}\n  \
                  - {id: fs, type: flags, repeat: expr, repeat-expr: 2}\n";
    for (arg, construct) in [
        ("raw", "process/argument that is bytes of the file"),
        (
            "f.on ? [1] : raw",
            "process/argument that is bytes of the file",
        ),
        (
            "f.on ? f.on ? word : \"a\" : \"b\"",
            "process/argument that is a string of the file",
        ),
        ("word", "process/argument that is a string of the file"),
        ("runs.last", "process/argument that is bytes of the file"),
        ("f", "process/argument that is a structure"),
        ("fs[0]", "process/argument that is a structure"),
        ("fs", "process/argument that is an array"),
        ("many", "process/argument that is an array"),
        (
            "[1, 256]",
            "process/argument that is a list of other than bytes",
        ),
        (
            "[f.n]",
            "process/argument that is a list of other than bytes",
        ),
        (
            "[true]",
            "process/argument that is a list of other than bytes",
        ),
        (
            "[\"a\"]",
            "process/argument that is a list of other than bytes",
        ),
        ("[]", "process/argument that is an empty list"),
        (
            "f.on ? [1] : \"a\"",
            "process/argument that is bytes or a string",
        ),
        // One that is chosen elsewhere than in the argument.
        ("chosen", "expr/string"),
        ("missing", "expr/name not found"),
    ] {
        let computed = "instances:\n  chosen: {value: 'f.on ? \"a\" : \"b\"'}\n";
        let found = refused(&with_arguments(before, arg, computed));
        assert_eq!(found, [format!("t/x: {construct}")], "{arg}");
    }
    // Each of those in the way is told.
    let found = refused(&with_arguments(before, "raw, 1, f", ""));
    let expected = [
        "t/x: process/argument that is a structure",
        "t/x: process/argument that is bytes of the file",
    ];
    assert_eq!(found, expected);
    // More of them than a function takes.
    let many = vec!["1"; MAX_ARGS + 1].join(", ");
    let found = refused(&with_arguments("", &many, ""));
    assert_eq!(found, ["t/x: process/more arguments than a plan hands"]);
    let most = vec!["1"; MAX_ARGS].join(", ");
    assert_eq!(refused(&with_arguments("", &most, "")), ["lowered"]);
    // A model may hold one with no name, which no description writes.
    let mut nameless = library(&with_arguments("", "1", ""));
    nameless.roots[0].seq[0].process = Some(Process::Custom {
        name: String::new(),
        args: Vec::new(),
    });
    let found = lower(&nameless).unwrap_err();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].to_string(), "t/x: process/function with no name");
    // What cannot be decoded at all, by a function as by anything else.
    for (keys, construct) in [
        ("type: str, size: 1", "process/on a string"),
        ("type: u1", "process/on a number"),
        ("contents: [1]", "process/on contents"),
        ("size: 1, valid: '[1]'", "process/bytes with valid"),
    ] {
        let source = format!("seq:\n  - {{id: x, {keys}, process: odd}}\n");
        let found = refused(&described(&source));
        assert_eq!(found, [format!("t/x: {construct}")], "{keys}");
    }
}

#[test]
fn an_instance_is_decoded_and_one_that_fails_is_left_out() {
    let source = described(
        "
seq:
  - {id: len, type: u1}
instances:
  far: {pos: 1, size: len, process: odd}
",
    );
    assert_eq!(data(&source, &[1, 7]), r#"{"len":1,"far":"07"}"#);
    assert_eq!(data(&source, &[2, 7, 8]), r#"{"len":2}"#);
    // Where a plan calls functions, by name, field and rule.
    let lowered = lowered(&source);
    let called = lowered.plan.functions();
    assert_eq!(called.len(), 1);
    assert_eq!(called[0].function, "odd");
    let field = called[0].field.unwrap() as usize;
    assert_eq!(lowered.fields[field].name, "far");
}
