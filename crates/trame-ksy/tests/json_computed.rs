//! The computed instances of a description in the data of a file: what each
//! sort of value is written as, where, when one is not there, and how far
//! working them out goes.

use std::sync::Arc;

use trame_core::computed::Known;
use trame_core::json::{Unwritten, Written, json, with_computed};
use trame_core::lower::{Given, lower, lower_given};
use trame_core::model::Library;
use trame_core::plan::run;
use trame_ksy::import::import;

/// The data of a file read with a description whose first type is `t`,
/// little-endian, its strings in ASCII, and what the lowering alone gives.
fn both(description: &str, input: &[u8]) -> (Result<Written, Unwritten>, String) {
    let source = format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n{description}");
    let library = Library::alone(import(&source).unwrap_or_else(|error| panic!("{error:?}")));
    let lowered = lower(&library).unwrap_or_else(|refused| panic!("{refused:?}"));
    let parsed = run(&lowered.plan, input).unwrap().expect("no match");
    let known = Arc::new(Known::of(&library, &lowered).expect("something computed"));
    (
        with_computed((&library, &known), &lowered, &parsed, input),
        json(&lowered, &parsed, input).unwrap(),
    )
}

fn written(description: &str, input: &[u8]) -> Written {
    both(description, input).0.expect("too much")
}

/// The data, when everything that is computed is in it.
fn all(description: &str, input: &[u8]) -> String {
    let written = written(description, input);
    assert_eq!(written.uncomputed, [], "{}", written.json);
    written.json
}

/// What is told of the instances that are not in the data.
fn told(description: &str, input: &[u8]) -> Vec<String> {
    let written = written(description, input);
    written.uncomputed.iter().map(ToString::to_string).collect()
}

/// The members `x0`, `x1`... that these values are computed as, over the
/// fields of `sorts`.
fn values(values: &[&str]) -> Vec<String> {
    let instance =
        |(index, value): (usize, &&str)| format!("  x{index}:\n    value: {}\n", quoted(value));
    let instances: String = values.iter().enumerate().map(instance).collect();
    let data = all(&format!("{SORTS}instances:\n{instances}"), &sorted());
    let (_, computed) = data.split_once(",\"x0\":").expect("no first value");
    let mut left = computed.strip_suffix('}').unwrap();
    let mut found = Vec::new();
    for next in 1..values.len() {
        let (value, rest) = left.split_once(&format!(",\"x{next}\":")).unwrap();
        found.push(value.to_string());
        left = rest;
    }
    found.push(left.to_string());
    found
}

/// Text as a scalar of YAML in single quotes.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// A field of every sort, and a file for them.
const SORTS: &str = "
seq:
  - {id: n, type: u1}
  - {id: big, type: u8}
  - {id: less, type: s2}
  - {id: single, type: f4}
  - {id: double, type: f8}
  - {id: flag, type: b1}
  - {id: bits, type: b7}
  - {id: text, type: strz}
  - {id: raw, size: 4, pad-right: 0}
  - {id: kind, type: u1, enum: kind}
  - {id: other, type: u1, enum: kind}
  - {id: list, type: u1, repeat: expr, repeat-expr: 3}
  - {id: singles, type: f4, repeat: expr, repeat-expr: 2}
  - {id: kinds, type: u1, enum: kind, repeat: expr, repeat-expr: 2}
  - {id: pairs, type: pair, repeat: expr, repeat-expr: 2}
types:
  pair:
    seq:
      - {id: a, type: u1}
      - {id: in, type: inner}
  inner:
    seq:
      - {id: b, type: u1}
enums:
  kind: {1: one, 2: two}
";

fn sorted() -> Vec<u8> {
    let parts: [&[u8]; 14] = [
        &[3],
        &u64::MAX.to_le_bytes(),
        &(-2i16).to_le_bytes(),
        &0.1f32.to_le_bytes(),
        &0.1f64.to_le_bytes(),
        // A bit that is set, and 5.
        &[0x85],
        b"a\"b\0",
        // Two bytes, and the padding after them.
        &[0xca, 0xfe, 0, 0],
        // The second kind has no name.
        &[1, 9],
        &[7, 8, 9],
        &1.5f32.to_le_bytes(),
        &0.2f32.to_le_bytes(),
        &[2, 1],
        &[10, 11, 12, 13],
    ];
    parts.concat()
}

#[test]
fn a_field_that_is_named_is_written_as_the_field_is() {
    let names = [
        "n", "big", "less", "single", "double", "flag", "bits", "text", "raw", "kind", "other",
        "list", "singles", "kinds",
    ];
    let found = values(&names);
    let fields = both(&format!("{SORTS}instances: {{x: {{value: 1}}}}"), &sorted()).1;
    for (name, value) in names.iter().zip(&found) {
        assert!(
            fields.contains(&format!("\"{name}\":{value},")),
            "{name}: {value}"
        );
    }
    let expected = [
        "3",
        "18446744073709551615",
        "-2",
        "0.1",
        "0.1",
        "true",
        "5",
        r#""a\"b""#,
        r#""cafe""#,
        r#"{"name":"one","value":1}"#,
        "9",
        "[7,8,9]",
        "[1.5,0.2]",
        r#"[{"name":"two","value":2},{"name":"one","value":1}]"#,
    ];
    assert_eq!(found, expected);
}

#[test]
fn a_value_that_is_worked_out_is_written_as_a_field_of_its_sort_would_be() {
    let cases = [
        // Integers are exact, and divided towards the lower one.
        ("n * -2", "-6"),
        ("big + 1", "18446744073709551616"),
        ("less / 3", "-1"),
        ("less % 5", "3"),
        ("n.as<u2>", "3"),
        // Floats are of eight bytes, with the digits that say them again.
        ("single * 1", "0.10000000149011612"),
        ("double + 0.2", "0.30000000000000004"),
        ("double / 0", "\"Infinity\""),
        ("-double / 0", "\"-Infinity\""),
        ("(double - double) / 0", "\"NaN\""),
        ("n * 1.0", "3"),
        // Booleans.
        ("n > 2 and not flag", "false"),
        ("text == \"a\\\"b\"", "true"),
        ("raw == [0xca, 0xfe]", "true"),
        // Strings.
        ("text + \"\\n\\u00e9\" + n.to_s", "\"a\\\"b\\né3\""),
        ("raw.to_s(\"ISO-8859-1\")", "\"Êþ\""),
        ("text.reverse.substring(0, 2)", "\"b\\\"\""),
        // Bytes: a list of numbers that is written out, each a byte.
        ("[1, 2, 0xff]", "\"0102ff\""),
        ("list.as<bytes>", "\"070809\""),
        // Arrays: any other list.
        ("[1, 2, 256]", "[1,2,256]"),
        ("[n, 2]", "[3,2]"),
        ("[1.5, 2.0]", "[1.5,2]"),
        ("[text, \"c\"]", r#"["a\"b","c"]"#),
        ("[[1, 2], list]", r#"["0102",[7,8,9]]"#),
        // Enums: a name when the value has one.
        ("kind::two", r#"{"name":"two","value":2}"#),
        ("n > 5 ? kind : kinds[0]", r#"{"name":"two","value":2}"#),
        (
            "[kind, kind::two]",
            r#"[{"name":"one","value":1},{"name":"two","value":2}]"#,
        ),
        ("kind.to_i + 1", "2"),
        // Structures: the way to them.
        ("pairs[1]", r#"{"path":"pairs/1"}"#),
        ("pairs[1].in", r#"{"path":"pairs/1/in"}"#),
        ("pairs", r#"[{"path":"pairs/0"},{"path":"pairs/1"}]"#),
        ("_root", r#"{"path":""}"#),
        ("pairs.last.as<pair>.in.b", "13"),
        ("pairs.last.in.as<inner>", r#"{"path":"pairs/1/in"}"#),
        // What is asked of arrays and of bytes.
        ("list.size * 100 + list.max * 10 + list.first", "397"),
        ("raw.length", "2"),
        ("raw[1]", "254"),
        ("singles.last", "0.2"),
        ("list[n - 1]", "9"),
        // The same of arrays that are worked out.
        ("[n, 256, 7].size + [n, 256].last", "259"),
        ("[[256, 1], [n]][0][1]", "1"),
        // Sizes that are known before anything is read.
        ("sizeof<pair> * 10 + pairs[0].in.b - 11 + raw._sizeof", "24"),
        ("bitsizeof<b7>", "7"),
    ];
    let found = values(&cases.map(|(value, _)| value));
    for ((value, expected), found) in cases.iter().zip(&found) {
        assert_eq!(found, expected, "{value}");
    }
}

#[test]
fn a_number_is_given_the_name_that_its_instance_says() {
    let description = "
seq:
  - {id: a, type: u1, repeat: eos}
instances:
  named: {value: 'a[0]', enum: kind}
  not: {value: 'a[1]', enum: kind}
  far: {value: 'a[0]', enum: 'deep::kind'}
types:
  deep:
    enums:
      kind: {1: other}
enums:
  kind: {1: one}
";
    let expected = concat!(
        r#"{"a":[1,2],"named":{"name":"one","value":1},"not":2,"#,
        r#""far":{"name":"other","value":1}}"#
    );
    assert_eq!(all(description, &[1, 2]), expected);
}

#[test]
fn instances_are_in_the_order_they_are_declared_wherever_they_come_from() {
    let description = "
seq:
  - {id: a, type: u1}
  - {id: b, type: part}
instances:
  first: {value: last_read + a}
  far: {pos: 2, type: u1}
  second: {value: '[far, 300]'}
  last_read: {pos: 1, type: part}
  third: {value: a}
types:
  part:
    seq:
      - {id: c, type: u1}
    instances:
      twice: {value: c * 2}
      again: {pos: 0, type: u1}
      thrice: {value: c * 3}
";
    let description = description.replace("last_read + a", "last_read.c + a");
    let expected = concat!(
        r#"{"a":1,"b":{"c":5,"twice":10,"again":1,"thrice":15},"first":6,"far":7,"#,
        r#""second":[7,300],"last_read":{"c":5,"twice":10,"again":1,"thrice":15},"third":1}"#
    );
    assert_eq!(all(&description, &[1, 5, 7]), expected);
}

#[test]
fn what_an_engine_finds_is_written_as_it_was() {
    let instances = "instances: {x: {value: n}, y: {value: pairs}}";
    let (written, fields) = both(&format!("{SORTS}{instances}"), &sorted());
    let computed = r#","x":3,"y":[{"path":"pairs/0"},{"path":"pairs/1"}]}"#;
    let expected = fields.strip_suffix('}').unwrap().to_string() + computed;
    assert_eq!(written.unwrap().json, expected);
}

#[test]
fn an_instance_that_is_not_there_is_not_there() {
    let description = "
seq:
  - {id: a, type: u1}
  - {id: b, type: u1, if: a == 1}
instances:
  held: {value: a, if: a == 1}
  not_read: {value: b}
  is_there: {value: a, if: held == 1}
  uses: {value: b + 1}
";
    let data = r#"{"a":1,"b":2,"held":1,"not_read":2,"is_there":1,"uses":3}"#;
    assert_eq!(all(description, &[1, 2]), data);
    // What needs a value that is not there cannot be worked out, and is
    // told. What is only not there is not.
    let without = written(description, &[3]);
    assert_eq!(without.json, r#"{"a":3}"#);
    let lines: Vec<String> = without.uncomputed.iter().map(ToString::to_string).collect();
    let why = "it cannot be worked out: value of what was not read";
    assert_eq!(
        lines,
        [
            format!("is_there (t/is_there): {why}"),
            format!("uses (t/uses): {why}")
        ]
    );
}

#[test]
fn what_a_file_does_not_let_work_out_is_told_one_by_one() {
    let description = "
seq:
  - {id: count, type: u1}
  - {id: all, type: one, repeat: expr, repeat-expr: count}
instances:
  far: {pos: 200, type: u1}
  near: {value: far}
types:
  one:
    seq:
      - {id: a, type: u1}
    instances:
      ratio: {value: 12 / a}
      nth: {value: '_parent.all[a]'}
      number: {value: '\"x\".to_i + a', if: a == 3}
      seen: {value: '_parent.as<one>', if: a == 3}
";
    let found = written(description, &[3, 0, 2, 3]);
    let expected = concat!(
        r#"{"count":3,"all":[{"a":0,"nth":{"path":"all/0"}},"#,
        r#"{"a":2,"ratio":6,"nth":{"path":"all/2"}},{"a":3,"ratio":4}]}"#
    );
    assert_eq!(found.json, expected);
    let lines: Vec<String> = found.uncomputed.iter().map(ToString::to_string).collect();
    let expected = [
        "all/0/ratio (t::one/ratio): it cannot be worked out: division by zero",
        "all/2/nth (t::one/nth): it cannot be worked out: index 3 out of range for length 3",
        "all/2/number (t::one/number): it cannot be worked out: integer \"x\" in base 10",
        "all/2/seen (t::one/seen): it cannot be worked out: a structure of type t as one",
        "near (t/near): it cannot be worked out: `far`, which was left out",
    ];
    assert_eq!(lines, expected);
}

#[test]
fn what_is_not_known_how_to_work_out_is_told_once_by_name() {
    let description = "
seq:
  - {id: all, type: one, repeat: eos}
instances:
  stream: {value: _io}
types:
  one:
    seq:
      - {id: a, type: u1}
      - {id: s, size: a}
    instances:
      size: {value: s._sizeof}
      at: {value: _io.pos}
      sum: {value: a + \"x\"}
      good: {value: a}
";
    let found = written(description, &[0, 0, 0]);
    let one = r#"{"a":0,"s":"","good":0}"#;
    assert_eq!(found.json, format!(r#"{{"all":[{one},{one},{one}]}}"#));
    let lines: Vec<String> = found.uncomputed.iter().map(ToString::to_string).collect();
    let why = "not known how to work it out:";
    let expected = [
        format!("all/0/size (t::one/size): {why} size of a type, and so are 2 others"),
        format!(
            "all/0/at (t::one/at): {why} `_io.pos` that depends on when it is asked, \
             and so are 2 others"
        ),
        format!(
            "all/0/sum (t::one/sum): {why} `+` does not apply to int and str, and so are 2 others"
        ),
        format!("stream (t/stream): {why} a stream as a value"),
    ];
    assert_eq!(lines, expected);
}

#[test]
fn a_structure_knows_what_holds_it_and_what_it_was_handed() {
    let description = "
seq:
  - {id: n, type: u1}
  - {id: a, type: 'part(n + 1, _root)'}
  - {id: list, type: 'part(_index * 10, a)', repeat: expr, repeat-expr: 2}
  - {id: alone, type: 'part(0, _root)', parent: false}
types:
  part:
    params:
      - {id: given, type: u2}
      - {id: other, type: struct}
    seq:
      - {id: c, type: u1}
    instances:
      sum: {value: given + c}
      up: {value: _parent}
      top: {value: _root.n}
      sent: {value: other}
";
    let part = |c: u8, sum: u8, up: &str, sent: &str| {
        format!(r#"{{"c":{c},"sum":{sum}{up},"top":4,"sent":{{"path":"{sent}"}}}}"#)
    };
    let up = r#","up":{"path":""}"#;
    let expected = format!(
        r#"{{"n":4,"a":{},"list":[{},{}],"alone":{}}}"#,
        part(1, 6, up, ""),
        part(2, 2, up, "a"),
        part(3, 13, up, "a"),
        part(9, 9, "", "")
    );
    assert_eq!(all(description, &[4, 1, 2, 3, 9]), expected);
    // One in another in a list.
    let description = "
seq:
  - {id: outers, type: outer, repeat: eos}
types:
  outer:
    seq:
      - {id: inner, type: inner}
    instances:
      a: {value: 5}
  inner:
    seq:
      - {id: c, type: u1}
    instances:
      up: {value: _parent}
      sum: {value: _parent.a + c}
      above: {value: _parent._parent}
";
    let inner = |at, c| {
        format!(
            r#"{{"inner":{{"c":{c},"up":{{"path":"outers/{at}"}},"sum":{},"above":{{"path":""}}}},"a":5}}"#,
            5 + c
        )
    };
    let expected = format!(r#"{{"outers":[{},{}]}}"#, inner(0, 1), inner(1, 2));
    assert_eq!(all(description, &[1, 2]), expected);
}

#[test]
fn a_structure_that_holds_no_field_is_of_the_type_its_choice_took() {
    let description = "
seq:
  - {id: tags, type: u1, repeat: expr, repeat-expr: 3}
  - id: bodies
    type:
      switch-on: tags[_index]
      cases:
        1: 'one(5)'
        2: 'two(6)'
        _: none
    size: 1
    repeat: expr
    repeat-expr: 3
types:
  one:
    params: [{id: p, type: u1}]
    instances:
      x: {value: p + 1}
  two:
    params: [{id: p, type: u1}]
    instances:
      y: {value: p + 2}
  none: {}
";
    let expected = r#"{"tags":[2,1,3],"bodies":[{"y":8},{"x":6},{}]}"#;
    assert_eq!(all(description, &[2, 1, 3, 0, 0, 0]), expected);
}

#[test]
fn a_stream_says_its_size_and_where_it_stands() {
    // `here` is asked for by the size of the third field, `late` by nothing.
    let description = "
seq:
  - {id: a, type: strz}
  - {id: b, type: b4}
  - {id: c, size: here - 3}
  - {id: d, type: part, size: 4}
  - {id: e, type: part}
instances:
  here: {value: _io.pos}
  late: {value: _io.pos}
  size: {value: _io.size}
  over: {value: _io.eof}
types:
  part:
    seq:
      - {id: f, type: u1}
      - {id: g, type: u1, if: not _io.eof and more}
    instances:
      more: {value: _io.pos < 3}
      size: {value: _io.size}
      above: {value: _parent._io.size}
      after: {value: _io.pos}
";
    let input = [b'a', b'b', 0, 0x10, 0xcc, 7, 8, 9, 9, 6, 5];
    let found = written(description, &input);
    let expected = concat!(
        r#"{"a":"ab","b":1,"c":"cc","#,
        r#""d":{"f":7,"g":8,"more":true,"size":4,"above":11,"after":2},"#,
        r#""e":{"f":6,"more":false,"size":11,"above":11},"#,
        r#""here":4,"late":10,"size":11,"over":false}"#
    );
    assert_eq!(found.json, expected);
    let lines: Vec<String> = found.uncomputed.iter().map(ToString::to_string).collect();
    let expected = "e/after (t::part/after): not known how to work it out: \
                    `_io.pos` that depends on when it is asked";
    assert_eq!(lines, [expected]);
}

#[test]
fn where_a_stream_stands_is_not_told_when_something_else_may_have_asked() {
    // In each, `x` may be asked for first at another place than the one a
    // field of the sequence shows.
    let field = "  - {id: a, type: u1}\n";
    let seen = [
        // By what is checked of a field once it is read, which names it.
        format!("{field}  - {{id: b, type: u1, valid: {{expr: _ < x}}}}\n"),
        // By one of several values, which may not be looked at.
        format!("{field}  - {{id: b, type: u1, valid: {{any-of: [1, x]}}}}\n"),
        // By what ends a repetition.
        format!("{field}  - {{id: b, type: u1, repeat: until, repeat-until: _ < x}}\n"),
        // By a case of a choice.
        format!("{field}  - {{id: b, type: {{switch-on: a, cases: {{x: u1, _: s1}}}}}}\n"),
        // By an instance that is read.
        format!("{field}  - {{id: b, size: far}}\n  - {{id: c, type: u1}}\n"),
    ];
    // The same, when a field that comes after shows another place.
    let after = seen.each_ref();
    let after = after.map(|seq| format!("{seq}  - {{id: e, size: x - x}}\n"));
    let cases = seen.into_iter().chain(after);
    let rest = "instances:
  x: {value: _io.pos}
  far: {pos: x, type: u1}
";
    let why = "x (t/x): not known how to work it out: \
               `_io.pos` that depends on when it is asked";
    for seq in cases {
        let description = format!("seq:\n{seq}{rest}");
        let lines = told(&description, &[0, 1, 2, 3]);
        assert!(lines.contains(&why.to_string()), "{seq}: {lines:?}");
    }
}

#[test]
fn a_stream_is_not_at_its_end_while_bits_are_left() {
    let of = |bits: u8| {
        let seq = format!("seq: [{{id: a, type: b{bits}}}]\n");
        let description = format!("{seq}instances:\n  over: {{value: _io.eof}}\n");
        all(&description, &[0x5f])
    };
    assert_eq!(of(4), r#"{"a":5,"over":false}"#);
    assert_eq!(of(8), r#"{"a":95,"over":true}"#);
}

#[test]
fn a_stream_is_at_rest_until_an_instance_has_moved_it() {
    // What says where an instance is asks before the stream moves there:
    // `x` is where the sequence ended, whoever asks first.
    let head = "seq:\n  - {id: a, type: u2be}\ninstances:\n  x: {value: _io.pos}\n";
    let description = format!("{head}  far: {{pos: x + 1, type: u1, if: x > 0}}\n");
    let data = all(&description, &[1, 2, 3, 4]);
    assert_eq!(data, r#"{"a":258,"x":2,"far":4}"#);
    // Its size, and what the structure that is there says, ask later.
    let why = "x (t/x): not known how to work it out: \
               `_io.pos` that depends on when it is asked";
    let inside = "types:
  inside:
    seq:
      - {id: d, size: up}
    instances:
      up: {value: _parent.x}
";
    for far in [
        "{pos: 1, size: x}",
        "{pos: 1, type: u1, repeat: expr, repeat-expr: x}",
        "{pos: 1, type: inside}",
    ] {
        let lines = told(&format!("{head}  far: {far}\n{inside}"), &[1, 2, 3, 4]);
        assert!(lines.contains(&why.to_string()), "{far}: {lines:?}");
    }
}

#[test]
fn what_takes_more_steps_than_a_file_is_given_is_an_error() {
    // Each is twice the one before.
    let doubled = |times: usize| {
        let mut description = "seq: [{id: a, type: u1}]\ninstances:\n".to_string();
        description += "  x0: {value: '\"0123456789abcdef\"'}\n";
        for next in 1..=times {
            let last = next - 1;
            description += &format!("  x{next}: {{value: x{last} + x{last}}}\n");
        }
        description
    };
    let few = all(&doubled(8), &[1]);
    assert!(few.ends_with(&"0123456789abcdef\"}".to_string()));
    assert!(few.contains(&"0123456789abcdef".repeat(256)));
    for times in [20, 64, 200] {
        let Err(Unwritten::TooMuch(error)) = both(&doubled(times), &[1]).0 else {
            panic!("{times}: something was written");
        };
        let expected = format!(
            "what is computed from it takes more than {} steps",
            error.steps
        );
        assert_eq!(error.to_string(), expected);
    }
    // And with nothing long, but what is written: each holds twice the list
    // before it.
    let mut lists = "seq: [{id: a, type: u1}]\ninstances:\n  x0: {value: '[a, a]'}\n".to_string();
    for next in 1..=64 {
        let last = next - 1;
        lists += &format!("  x{next}: {{value: '[x{last}, x{last}]'}}\n");
    }
    assert!(matches!(both(&lists, &[1]).0, Err(Unwritten::TooMuch(_))));
    // Bytes of the file that are written again and again.
    let same = |times: usize| {
        let mut description = "seq: [{id: a, size-eos: true}]\ninstances:\n".to_string();
        for next in 1..=times {
            description += &format!("  x{next}: {{value: a}}\n");
        }
        both(&description, &vec![7; 40_000]).0
    };
    assert!(same(100).unwrap().json.len() > 100 * 80_000);
    assert!(matches!(same(200), Err(Unwritten::TooMuch(_))));
}

#[test]
fn a_value_is_worked_out_once() {
    // Asked for twice by the next, in two ways: without keeping them, the
    // last is 2^200 additions.
    let mut description = "seq: [{id: a, type: u1}]\ninstances:\n  x0: {value: a}\n".to_string();
    for next in 1..=200 {
        let last = next - 1;
        description += &format!("  x{next}: {{value: (x{last} + x{last}) % 1000}}\n");
    }
    let data = all(&description, &[1]);
    let mut expected = 1;
    for _ in 0..200 {
        expected = expected * 2 % 1000;
    }
    assert!(data.ends_with(&format!(",\"x200\":{expected}}}")), "{data}");
}

#[test]
fn a_table_that_every_structure_looks_into_is_not_copied_for_each() {
    // Copying it would be eighty million steps, past what this file is
    // given.
    let numbers: Vec<String> = (0..2000).map(|n| (n * 7).to_string()).collect();
    let description = format!(
        "
seq:
  - {{id: all, type: one, repeat: eos}}
instances:
  table: {{value: '[{}]'}}
types:
  one:
    seq:
      - {{id: v, type: u1}}
    instances:
      found: {{value: '_root.table[v] + _root.table.size'}}
",
        numbers.join(", ")
    );
    let data = all(&description, &vec![9; 40_000]);
    assert!(data.starts_with(r#"{"all":[{"v":9,"found":2063},"#));
}

#[test]
fn a_value_at_the_end_of_a_chain_as_long_as_the_file_is_worked_out() {
    // Each element asks for the one after it: the first needs them all.
    let description = "
seq:
  - {id: all, type: one(_index), repeat: eos}
instances:
  sum: {value: 'all[0].sum'}
types:
  one:
    params: [{id: i, type: u4}]
    seq:
      - {id: v, type: u1}
    instances:
      sum: {value: 'i + 1 < _root.all.size ? v + _root.all[i + 1].sum : v'}
";
    let input = vec![3; 20_000];
    let data = all(description, &input);
    assert!(data.starts_with(r#"{"all":[{"v":3,"sum":60000},{"v":3,"sum":59997},"#));
    assert!(data.ends_with(r#"{"v":3,"sum":3}],"sum":60000}"#));
}

#[test]
fn lists_in_lists_are_written_as_deep_as_an_expression_nests() {
    // Each list holds the one before it: written, they would nest as deep
    // as the description is long. The second chain takes the list back out
    // of the one that holds it.
    let mut description = "seq: [{id: a, type: u1}]\ninstances:\n".to_string();
    description += "  x1: {value: '[a, 256]'}\n  y1: {value: '[x1]'}\n";
    let last = 5000;
    for next in 2..=last {
        let before = next - 1;
        description += &format!("  x{next}: {{value: '[x{before}]'}}\n");
        description += &format!("  y{next}: {{value: '[[y{before}[0]]]'}}\n");
    }
    description += &format!("  same: {{value: 'x{last} == x{last}'}}\n");
    description += "  equal: {value: 'x3 == [[[a, 256]]] and x3 != [[[a, 257]]]'}\n";
    let found = written(&description, &[7]);
    let deepest = format!("\"x64\":{}7,256{}", "[".repeat(64), "]".repeat(64));
    assert!(found.json.contains(&deepest));
    assert!(!found.json.contains("\"x65\":"));
    assert!(found.json.ends_with(r#","equal":true}"#));
    let why = "lists nested more than 64 deep";
    let lines: Vec<String> = found.uncomputed.iter().map(ToString::to_string).collect();
    for name in ["x65", "x5000", "y5000", "same"] {
        let line = format!("{name} (t/{name}): not known how to work it out: {why}");
        assert!(lines.contains(&line), "{name}");
    }
}

#[test]
fn what_is_told_of_a_value_is_not_as_long_as_the_value() {
    let description = "
seq: [{id: a, type: str, size-eos: true}]
instances:
  number: {value: a.to_i}
  cast: {value: a.as<u1>}
";
    let lines = told(description, &[b'x'; 5000]);
    assert_eq!(lines.len(), 2);
    for line in lines {
        assert!(line.contains("xxxxxxxxxx"), "{line}");
        assert!(line.len() < 200, "{line}");
    }
}

#[test]
fn a_value_computed_from_itself_is_an_error_and_not_a_hang() {
    let description = "
seq:
  - {id: a, type: u1}
instances:
  itself: {value: itself}
  one: {value: two + 1}
  two: {value: three}
  three: {value: one, if: one > 0}
  good: {value: a}
";
    let found = written(description, &[1]);
    assert_eq!(found.json, r#"{"a":1,"good":1}"#);
    let lines: Vec<String> = found.uncomputed.iter().map(ToString::to_string).collect();
    let line = |name: &str| format!("{name} (t/{name}): it is computed from itself");
    assert_eq!(lines, ["itself", "one", "two", "three"].map(line));
}

#[test]
fn an_expression_as_deep_as_one_is_read_is_worked_out() {
    // One inside another, each as deep as the parser of expressions reads,
    // on the stack of the thread of a test.
    let deep = |inside: &str| format!("{}{inside}{}", "(1 + ".repeat(30), ")".repeat(30));
    let mut description = "seq: [{id: a, type: u1}]\ninstances:\n  x0: {value: a}\n".to_string();
    for next in 1..=100 {
        let last = deep(&format!("x{}", next - 1));
        description += &format!("  x{next}: {{value: '{last}'}}\n");
    }
    // The last is asked for first.
    let description = description.replace("instances:\n", "instances:\n  y: {value: x100}\n");
    let data = all(&description, &[1]);
    assert!(
        data.starts_with(r#"{"a":1,"y":3001,"x0":1,"x1":31,"#),
        "{data}"
    );
}

/// The data of a file read with a description whose first type is given
/// these values for its parameters.
fn given(description: &str, values: &[(&str, &str)], input: &[u8]) -> Written {
    let source = format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n{description}");
    let library = Library::alone(import(&source).unwrap_or_else(|error| panic!("{error:?}")));
    let one = |(name, value): &(&str, &str)| (name.to_string(), (*value).into());
    let values: Vec<_> = values.iter().map(one).collect();
    let given = Given::of(&library, &values).unwrap_or_else(|unfit| panic!("{unfit:?}"));
    let lowered = lower_given(&given).unwrap_or_else(|refused| panic!("{refused:?}"));
    let parsed = run(&lowered.plan, input).unwrap().expect("no match");
    let known = Known::of(&library, &lowered).expect("something computed");
    let known = Arc::new(known.given(given.values().to_vec()));
    with_computed((&library, &known), &lowered, &parsed, input).expect("too much")
}

#[test]
fn a_value_is_computed_from_what_the_first_type_was_given() {
    let written = given(
        "
params:
  - {id: n, type: u2}
  - {id: kind, type: u1, enum: kinds}
  - {id: word, type: str}
  - {id: raw, type: bytes}
  - {id: loose}
  - {id: ratio, type: f8}
  - {id: flag, type: b1}
seq:
  - {id: part, type: part}
instances:
  double: {value: n * 2}
  is_dog: {value: 'kind == kinds::dog'}
  same_kind: {value: kind}
  back: {value: word.reverse}
  same_raw: {value: raw}
  first: {value: 'raw[0]'}
  same_loose: {value: loose}
  half: {value: ratio / 2}
  neither: {value: not flag}
types:
  part:
    seq:
      - {id: a, type: u1}
    instances:
      by_root: {value: _root.n + a}
      by_parent: {value: _parent.word.length}
enums:
  kinds: {1: cat, 2: dog}
",
        &[
            ("n", "300"),
            ("kind", "dog"),
            ("word", "abc"),
            ("raw", "0aff"),
            ("loose", "01"),
            ("ratio", "2.5"),
            ("flag", "true"),
        ],
        &[7],
    );
    assert_eq!(written.uncomputed, []);
    // What is given is no field of the file, and is not in its data.
    let part = r#""part":{"a":7,"by_root":307,"by_parent":3}"#;
    let own = r#""double":600,"is_dog":true,"same_kind":{"name":"dog","value":2},"back":"cba""#;
    let rest = r#""same_raw":"0aff","first":10,"same_loose":"01","half":1.25,"neither":false"#;
    assert_eq!(written.json, format!("{{{part},{own},{rest}}}"));
}

#[test]
fn the_first_type_read_again_computes_from_what_its_field_gives() {
    let written = given(
        "
params:
  - {id: n, type: u1}
seq:
  - {id: a, type: u1}
  - {id: sub, type: t(n - 1), if: n > 0}
instances:
  double: {value: n * 2}
  of_root: {value: _root.n}
",
        &[("n", "2")],
        &[7, 8, 9],
    );
    assert_eq!(written.uncomputed, []);
    let last = r#"{"a":9,"double":0,"of_root":2}"#;
    let middle = format!(r#"{{"a":8,"sub":{last},"double":2,"of_root":2}}"#);
    let first = format!(r#"{{"a":7,"sub":{middle},"double":4,"of_root":2}}"#);
    assert_eq!(written.json, first);
}
