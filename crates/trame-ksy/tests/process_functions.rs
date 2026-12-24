//! Functions of `process` that a description names and does not define:
//! how a field that calls one is lowered, what the function is handed, and
//! what a plan cannot hand, refused by name. The plans are run by the
//! reference engine.

use trame_core::model::Process;
use trame_core::plan::build::{decode, field, num, skip, sub};
use trame_core::plan::{
    self, Arg, Decoder, Error, Functions, Given, MAX_ARGS, Num, Op, Reason, Undecoded,
};
use trame_testing::lowering::{
    computes, described, library, lowered, made, numbered, refused, worked_out,
};
use trame_testing::tables::{bytes, table};

/// An argument, as the text that a function was handed it.
fn told(arg: &Arg) -> String {
    match arg {
        Arg::Int(value) => format!("{value}"),
        Arg::Float(value) => format!("{value:?}"),
        Arg::Bool(value) => format!("{value}"),
        Arg::Str(value) => format!("'{value}'"),
        Arg::Bytes(value) => format!("{value:02x?}"),
        Arg::List(items) => format!("[{}]", items.iter().map(told).collect::<Vec<_>>().join(" ")),
        Arg::Stream { bytes, pos } => format!("{bytes:02x?} at {pos}"),
        Arg::Tree(tree) => tree.to_json(),
    }
}

/// `said` gives what it was handed as text, then `|` and the bytes; `twice`
/// gives the bytes two times; `odd` fails for an even count of them.
fn functions() -> Functions {
    Functions::new()
        .with("said", |args| {
            let args = args.iter().map(told).collect::<Vec<_>>().join(" ");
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

/// Holds what is read: `$ of a description => bytes => data`. `TWICE` is the
/// function that gives them so, and `SAID(...)` what shows its arguments.
#[track_caller]
fn finds(lines: &str) {
    let source = "{meta: {id: t, endian: le, encoding: ASCII}, $}\n";
    computes(
        source,
        &functions(),
        &lines.replace("TWICE", "nested.deeply.twice"),
    );
}

/// A description whose field `x`, of one byte, hands these to `said`, after
/// the fields of `before`, with other keys.
fn handing(before: &str, args: &str, rest: &str) -> String {
    described(&format!(
        "seq: [{before}{{id: x, size: 1, type: words, process: 'said({args})'}}]
{rest}
types:
  words: {{seq: [{{id: said, type: str, size-eos: true}}]}}
  flags:
    seq: [{{id: 'on', type: b1}}, {{id: named, type: b1, enum: yes_no}}, {{id: two, type: b2}}, {{id: rest, type: b4}}, {{id: n, type: u1}}]
    instances: {{same: {{value: 'on'}}, big: {{value: n > 1}}, half: {{value: n / 2.0}}}}
enums: {{yes_no: {{0: 'no', 1: 'yes'}}}}
"
    ))
}

/// Holds what the function is handed: `arguments => as it tells them`.
#[track_caller]
fn hands(before: &str, rest: &str, input: &str, lines: &str) {
    table(lines, |cells| {
        let data = worked_out(
            &handing(before, cells[0], rest),
            &functions(),
            &bytes(input),
        );
        let (_, said) = data.split_once(r#""x":{"said":""#).expect(&data);
        said.split_once('|').unwrap().0.into()
    });
}

const FLAGS: &str = "{id: f, type: flags}, ";

#[test]
fn a_field_is_what_the_function_gives() {
    finds(
        r#"
        # More bytes than were read, for bytes and for a type.
        seq: [{id: a, size: 2, process: TWICE}, {id: b, size: 1, process: TWICE, type: pair}, {id: c, type: u1}], types: {pair: {seq: [{id: one, type: u1}, {id: two, type: u1}]}}
          => 01020304 => {"a":"01020102","b":{"one":3,"two":3},"c":4}
        # Up to a terminator, in counted bytes cut by one, in what is left,
        # and as the elements of an array.
        seq: [{id: a, terminator: 0, process: TWICE}, {id: b, size: 3, terminator: 0, process: TWICE}, {id: c, size: 1, repeat: expr, repeat-expr: 2, process: TWICE}, {id: d, size-eos: true, process: TWICE}]
          => 010200 030004 05 06 07 => {"a":"01020102","b":"0303","c":["0505","0606"],"d":"0707"}
        # One that says that it failed is no match, and an instance is then
        # left out.
        seq: [{id: a, size-eos: true, process: odd(1)}] => 010203 => {"a":"010203"}
        => 0102 => no match
        seq: [{id: len, type: u1}], instances: {far: {pos: 1, size: len, process: odd}} => 0107 => {"len":1,"far":"07"}
        => 020708 => {"len":2}
        # A parameter says that it is a condition, as an array of them does.
        seq: [{id: one, type: 'flags(true, true, yes_no::yes, 1)'}], enums: {yes_no: {1: 'yes'}},
            types: {flags: {params: [{id: given, type: bool}, {id: bit, type: b1}, {id: named, type: u1, enum: yes_no}, {id: many, type: u1}], seq: [{id: x, size: 1, process: 'said(given, bit, named, many)', type: words}]}, words: {seq: [{id: said, type: str, size-eos: true}]}}
          => 61 => {"one":{"x":{"said":"true true 1 1|a"}}}
        # A structure above, and the first one.
        seq: [{id: 'on', type: b1}, {id: inner, type: inner}], types: {words: {seq: [{id: said, type: str, size-eos: true}]}, inner: {seq: [{id: x, size: 1, process: 'said(_parent.on, _root.on, not _root.on)', type: words}]}}
          => 8062 => {"on":true,"inner":{"x":{"said":"true true false|b"}}}
        seq: [{id: b, type: b1, repeat: expr, repeat-expr: 8}, {id: all, type: all(b)}], types: {words: {seq: [{id: said, type: str, size-eos: true}]}, all: {params: [{id: all, type: 'bool[]'}], seq: [{id: x, size: 1, process: 'said(all[0], all[1], all)', type: words}]}}
          => 8061 => {"b":[true,false,false,false,false,false,false,false],"all":{"x":{"said":"true false [true false false false false false false false]|a"}}}
        # Each element is told where it is.
        seq: [{id: x, size: 2, repeat: expr, repeat-expr: 3, process: 'said(_index, _io.pos + 13 * _index, _index == 1 ? [0x20, 0x30] : [0x40])', type: words}], types: {words: {seq: [{id: said, type: str, size-eos: true}]}}
          => 'abcdef' => {"x":[{"said":"0 2 [40]|ab"},{"said":"1 17 [20, 30]|cd"},{"said":"2 32 [40]|ef"}]}
        "#,
    );
}

#[test]
fn a_description_is_a_plan_that_names_the_function() {
    let plan = lowered(&described(
        "seq: [{id: a, size: 5, process: 'a.b(7, true, [1, 2], \"x\")'}]\n",
    ))
    .plan;
    let (list, text) = (
        Given::Bytes {
            on: num(0),
            of: vec![vec![1, 2]],
        },
        Given::Str {
            on: num(0),
            of: vec!["x".into()],
        },
    );
    let args = vec![Given::Int(num(7)), Given::Bool(num(1)), list, text];
    let decoded = decode(
        Decoder::Function {
            name: "a.b".into(),
            args,
        },
        field(0, skip(Num::Left)),
    );
    assert_eq!(plan.rules[0].body, Op::Seq(vec![sub(num(5), decoded)]));
    // Without it, the run says which one is missing.
    let missing = plan::run(&plan, &[1, 2, 3, 4, 5]).unwrap_err();
    assert!(
        matches!(&missing, Error::Function(plan::Broken::NotGiven(name)) if name == "a.b"),
        "{missing:?}"
    );
    // One that failed says why.
    let plan = lowered(&described(
        "seq: [{id: a, size-eos: true, process: odd(1)}]\n",
    ))
    .plan;
    let (found, stopped) = plan::run_explained_with(&plan, &[1, 2], &functions());
    assert_eq!(found, Ok(None));
    let expected = Undecoded::Function {
        name: "odd".into(),
        why: "2 bytes".into(),
    };
    assert_eq!(stopped.unwrap().tries[0].why, Reason::Undecoded(expected));
    // Where a plan calls functions, by name and field.
    let lowered = lowered(&described(
        "seq: [{id: len, type: u1}]\ninstances: {far: {pos: 1, size: len, process: odd}}\n",
    ));
    let called: Vec<_> = lowered
        .plan
        .functions()
        .iter()
        .map(|one| {
            (
                one.function,
                &lowered.fields[one.field.unwrap() as usize].name[..],
            )
        })
        .collect();
    assert_eq!(called, [("odd", "far")]);
}

#[test]
fn numbers_and_conditions_are_told_apart() {
    hands(
        FLAGS,
        "",
        "f0 c8 09",
        r#"
        7 => 7
        -7 => -7
        f.n => 200
        f.n - 201 => -1
        f.two => 3
        f.n & 1 => 0
        true.to_i => 1
        f.n > 1 ? 5 : 6 => 5
        yes_no::yes => 1
        f.named => 1
        f.named.to_i => 1
        0x7fff_ffff_ffff_ffff => 9223372036854775807
        # Conditions.
        true => true
        false => false
        f.on => true
        not f.on => false
        f.same => true
        f.big => true
        f.n == 200 => true
        f.n != 200 => false
        f.n < 200 => false
        f.n <= 200 => true
        f.n > 200 => false
        f.n >= 200 => true
        f.on and f.n == 1 => false
        f.on or f.n == 1 => true
        f.n > 1 ? f.on : false => true
        [f.on, false][1] => false
        [false, f.on].last => true
        _io.eof => true
        f._io.eof => true
        f.named == yes_no::no => false
        # Floats.
        1.5 => 1.5
        f.half => 100.0
        f.n * 0.5 => 100.0
        -0.0 => -0.0
        f.on ? 1 : 2.5 => 1.0
        1.5 > 1 => true
        # Many at once, in order.
        1, f.on, 0.5, "a b", [3], 2 => 1 true 0.5 'a b' [03] 2
        "#,
    );
    // An array of bits, read, read at a place, or made.
    hands(
        "{id: bits, type: b1, repeat: expr, repeat-expr: 8}, ",
        "instances: {made: {value: '[bits[0], bits[1]]'}, far: {pos: 0, type: b1}, all: {pos: 0, type: b1, repeat: expr, repeat-expr: 2}}",
        "80 09",
        "
        bits[0] => true
        bits.last => false
        bits[1].to_i => 0
        made[1] => false
        made.first => true
        far => true
        all[1] => false
        ",
    );
    // What is read ahead is read before the function is made: an instance
    // read at a place, and one of a structure.
    let instances = "instances: {far: {pos: 2, type: u1}, up: {value: 'far > 1'}}";
    hands(
        "{id: a, type: u1}, ",
        instances,
        "07 78 09",
        "far, up, a => 9 true 7",
    );
}

#[test]
fn a_condition_is_looked_for_as_far_as_the_lowering_goes() {
    // One that is far down is found, and past that it is refused.
    let chain = |long: usize| {
        let chain = numbered(0..long, "", "i#: {value: i#+}, ");
        format!("instances: {{{chain}i{long}: {{value: 'true'}}}}")
    };
    hands("", &chain(40), "09", "i0 => true");
    assert_eq!(
        refused(&handing("", "i0", &chain(100))),
        ["t/x: expr/nested more than 64 deep"]
    );
    // One that is worked out from itself is told to be nothing, and the
    // search ends.
    let itself = "instances: {a: {value: b}, b: {value: a}}";
    assert_eq!(
        refused(&handing("", "a", itself)),
        ["t/x: instance/defined by itself"]
    );
}

#[test]
fn constants_are_handed_as_they_are_and_chosen_by_a_condition() {
    hands(
        FLAGS,
        "instances: {word: {value: '\"weft\"'}, run: {value: '[10, 11]'}}",
        "f0 02 09",
        r#"
        [0x20, 0x30] => [20, 30]
        "warp" => 'warp'
        "" => ''
        f.on ? [1] : [2, 3] => [01]
        not f.on ? [1] : [2, 3] => [02, 03]
        f.on ? "a" : "bc" => 'a'
        f.n == 1 ? "a" : f.n == 2 ? "b" : "c" => 'b'
        f.n == 1 ? "a" : f.n == 3 ? "b" : "c" => 'c'
        f.n == 1 ? "a" : f.n == 2 ? "a" : "c" => 'a'
        word => 'weft'
        run => [0a, 0b]
        f.on ? run : [1] => [0a, 0b]
        # A list that is in range is bytes whatever its length.
        [0, 255] => [00, ff]
        "#,
    );
    // The same constant is in the plan once.
    let plan = lowered(&handing(FLAGS, "f.on ? [1] : f.n == 1 ? [2] : [1]", "")).plan;
    let written = format!("{:?}", plan.rules[0].body);
    assert!(written.contains("of: [[1], [2]]"), "{written}");
}

#[test]
fn the_position_is_that_after_the_bytes_of_the_field() {
    // As for a key: the bytes are read when the function is made. It is past
    // the terminator when it is consumed, before it when it is not.
    finds(
        r#"
        seq: [{id: a, type: u1}, {id: x, size: 3, process: 'said(_io.pos, _io.pos % 2 == 0, _io.pos == 4 ? [1] : [2], a)', type: words}], types: {words: {seq: [{id: said, type: str, size-eos: true}]}}
          => 07 'bcde' => {"a":7,"x":{"said":"4 true [01] 7|bcd"}}
        seq: [{id: a, type: u1}, {id: x, terminator: 100, process: 'said(_io.pos, _io.pos % 2 == 0, _io.pos == 4 ? [1] : [2], a)', type: words}], types: {words: {seq: [{id: said, type: str, size-eos: true}]}}
          => 07 'bcde' => {"a":7,"x":{"said":"4 true [01] 7|bc"}}
        seq: [{id: a, type: u1}, {id: x, terminator: 100, consume: false, process: 'said(_io.pos, _io.pos % 2 == 0, _io.pos == 4 ? [1] : [2], a)', type: words}], types: {words: {seq: [{id: said, type: str, size-eos: true}]}}
          => 07 'bcde' => {"a":7,"x":{"said":"3 false [02] 7|bc"}}
        "#,
    );
    // Worked out once, in one look ahead, and nothing is looked at when no
    // argument needs it.
    let ahead = |args: &str| {
        format!("{:?}", lowered(&handing("", args, "")).plan.rules)
            .matches("Ahead")
            .count()
    };
    assert_eq!(["_io.pos, _io.pos + 1", "1, 2"].map(ahead), [1, 0]);
}

#[test]
fn what_a_plan_cannot_hand_is_refused_by_name() {
    let before = "{id: f, type: flags}, {id: raw, size: 2}, {id: word, type: str, size: 2}, {id: many, type: u1, repeat: expr, repeat-expr: 2},
        {id: runs, size: 1, repeat: expr, repeat-expr: 2}, {id: magic, contents: [1, 2]}, {id: fs, type: flags, repeat: expr, repeat-expr: 2}, ";
    let computed = "instances: {chosen: {value: 'f.on ? \"a\" : \"b\"'}}";
    let of = |args: &str| refused(&handing(before, args, computed)).join("; ");
    table(
        r#"
        [f, 1] => t/x: process/argument that is of several sorts
        [f, fs] => t/x: process/argument that is of several sorts
        [1, true] => t/x: process/argument that is of several sorts
        [many, 1] => t/x: process/argument that is of several sorts
        [f.on, "a"] => t/x: process/argument that is of several sorts
        f.on ? many : 1 => t/x: process/argument that is of several sorts
        [] => t/x: process/argument that is an empty list
        f.on ? [1] : "a" => t/x: process/argument that is bytes or a string
        # One that is read, and one that is chosen elsewhere.
        f.on ? [1] : word => t/x: process/argument that is bytes or a string
        f.on ? chosen : raw => t/x: process/argument that is bytes or a string
        missing => t/x: expr/name not found
        # Each of those in the way is told.
        [], 1, [f, 1] => t/x: process/argument that is an empty list; t/x: process/argument that is of several sorts
        "#,
        |cells| of(cells[0]),
    );
    let many = [MAX_ARGS, MAX_ARGS + 1].map(|count| of(&vec!["1"; count].join(", ")));
    assert_eq!(
        many,
        ["lowered", "t/x: process/more arguments than a plan hands"]
    );
    // A model may hold one with no name, which no description writes.
    let mut nameless = library(&handing("", "1", ""));
    nameless.roots[0].seq[0].process = Some(Process::Custom {
        name: String::new(),
        args: Vec::new(),
    });
    assert_eq!(
        made(&nameless).unwrap_err(),
        ["t/x: process/function with no name"]
    );
    // What cannot be decoded at all, by a function as by anything else.
    assert_eq!(
        refused(&described("seq: [{id: x, contents: [], process: odd}]\n")),
        ["t/x: process/on contents"]
    );
}
