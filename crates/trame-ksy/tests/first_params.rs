//! The parameters of the first type of a description, given a value from
//! outside: what each takes, what is told of one that does not fit, and the
//! plans written for the values, run on bytes by the reference engine.

use std::fs;
use std::path::Path;
use std::process::Command;

use trame_core::expr::Expr;
use trame_core::lower::{Given, NEEDS_VALUES, Value, lower_given};
use trame_core::model::{Instance, InstanceBody, Library};
use trame_ksy::load::load_from;
use trame_testing::directory::Directory;
use trame_testing::files::{gallery, kaitai};
use trame_testing::lowering::{data_of, library, made};
use trame_testing::tables::{bytes, table};

/// Values as a command takes them: `n: 2, word: abc`.
fn values(given: &str) -> Vec<(String, Value)> {
    let one = |one: &str| {
        one.split_once(": ")
            .map(|(name, value)| (name.to_string(), Value::from(value)))
    };
    given.split(", ").filter_map(one).collect()
}

/// These values given to a library, or what is told of those that do not fit.
fn given<'l>(library: &'l Library, values: &[(String, Value)]) -> Result<Given<'l>, String> {
    Given::of(library, values).map_err(|unfit| {
        unfit
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// What a library read with these values finds in these bytes.
fn of(library: &Library, values: &[(String, Value)], input: &[u8]) -> String {
    let given = given(library, values).unwrap_or_else(|told| panic!("{told}"));
    let lowered = lower_given(&given).unwrap_or_else(|refused| panic!("{refused:?}"));
    assert_eq!(lowered.unread, [""; 0]);
    data_of(&lowered, input)
}

/// Holds what is read with a library: `values => bytes => data`.
#[track_caller]
fn reads(library: &Library, lines: &str) {
    table(lines, |cells| {
        of(library, &values(cells[0]), &bytes(cells[1]))
    });
}

/// What is told of values: `fit` when they all do.
fn told(library: &Library, values: &[(String, Value)]) -> String {
    given(library, values).err().unwrap_or("fit".into())
}

/// A value as it is told: `"text"`, `true`, `-2`, `2.0`, or `x:01ff` for
/// bytes, which are told by how many they are.
fn value(shown: &str) -> Value {
    if let Some(text) = shown.strip_prefix('"') {
        return text.strip_suffix('"').unwrap().into();
    }
    if let Some(digits) = shown.strip_prefix("x:") {
        return Value::Bytes(bytes(digits));
    }
    match (shown.parse(), shown.parse(), shown.parse()) {
        (Ok(number), _, _) => Value::Int(number),
        (_, Ok(value), _) => Value::Bool(value),
        (_, _, Ok(float)) => Value::Float(float),
        _ => panic!("{shown}"),
    }
}

/// What is told of one value, given to a parameter declared so.
fn one(declared: &str, value: Value) -> String {
    let source = format!(
        "meta: {{id: t}}\nparams: [{{id: p, {declared}}}]\nseq: [{{id: a, type: u1}}]\nenums: {{kind: {{1: one, 2: two, 300: far}}}}\n"
    );
    told(&library(&source), &[("p".into(), value)])
}

#[test]
fn a_value_stands_wherever_a_constant_can() {
    // And others read other bytes, or refuse them: `checked` is not 1, then
    // the last `x` is not.
    let source = "
meta: {id: t}
params: [{id: n, type: u1}, {id: more, type: bool}, {id: which, type: u2}]
seq:
  - {id: sized, size: n + 1}
  - {id: counted, type: u1, repeat: expr, repeat-expr: n}
  - {id: until, type: u1, repeat: until, repeat-until: _ == n}
  - {id: only, type: u1, if: more}
  - {id: checked, type: u1, valid: n}
  - {id: least, type: u1, valid: {min: n, max: n * 2}}
  - {id: listed, type: u1, valid: {any-of: [0, n]}}
  - {id: masked, size: 1, process: xor(n)}
  - {id: chosen, type: {switch-on: which, cases: {1: u1, 500: u2le}}}
  - {id: other, type: {switch-on: n, cases: {n: inner}}}
types:
  inner:
    seq: [{id: root, size: _root.n}, {id: parent, size: _parent.n}, {id: deeper, type: deep}]
    types: {deep: {seq: [{id: x, type: u1, valid: _root.n}]}}
instances: {at: {pos: n, type: u1}}
";
    reads(
        &library(source),
        r#"
        n: 2, more: true, which: 500 => 'abc' 0708 0502 09 02 04 00 40 0102 'ABCD' 02
          => {"sized":"616263","counted":[7,8],"until":[5,2],"only":9,"checked":2,"least":4,"listed":0,"masked":"42","chosen":513,"other":{"root":"4142","parent":"4344","deeper":{"x":2}},"at":99}
        n: 1, more: false, which: 1 => 'ab' 07 01 01 02 00 40 06 'AC' 01
          => {"sized":"6162","counted":[7],"until":[1],"checked":1,"least":2,"listed":0,"masked":"41","chosen":6,"other":{"root":"41","parent":"43","deeper":{"x":1}},"at":98}
        => 'ab' 07 01 03 02 00 40 06 'AC' 01 => no match
        => 'ab' 07 01 01 02 00 40 06 'AC' 02 => no match
        "#,
    );
}

#[test]
fn a_string_and_bytes_are_compared_with_what_is_read() {
    let source = "
meta: {id: t, encoding: ASCII}
params: [{id: word, type: str}, {id: magic, type: bytes}, {id: untyped}]
seq:
  - {id: a, size: 2, valid: magic}
  - {id: b, type: str, size: 3, valid: word}
  - {id: c, size: 1}
  - {id: same, type: u1, if: c == untyped}
  - {id: d, type: str, size: 3}
  - {id: like, type: u1, if: d == word}
  - {id: e, type: {switch-on: d, cases: {word: u1, _: u2le}}}
  - {id: f, size: 2, process: xor(magic)}
instances: {ahead: {value: d == word}}
";
    reads(
        &library(source),
        r#"
        word: abc, magic: CAfe, untyped: 09
          => cafe 'abc' 09 01 'abc' 02 03 caff => {"a":"cafe","b":"abc","c":"09","same":1,"d":"abc","like":2,"e":3,"f":"0001"}
        => cafe 'abc' 08 'abd' 0203 caff => {"a":"cafe","b":"abc","c":"08","d":"abd","e":770,"f":"0001"}
        => cafe 'abd' 08 'abd' 0203 caff => no match
        => caff 'abc' 08 'abd' 0203 caff => no match
        "#,
    );
}

#[test]
fn an_enum_is_given_by_name_or_by_number_named_or_not() {
    // The first value of a name is the one that the name says, and a number
    // without a name is a value all the same.
    let source = "
meta: {id: t}
params: [{id: kind, type: u2, enum: kind}]
seq:
  - {id: one, type: u1, if: kind == kind::one}
  - {id: by_number, type: u1, if: kind.to_i == 9}
  - {id: chosen, type: {switch-on: kind, cases: {'kind::two': u1, _: inner}}}
types:
  inner:
    seq: [{id: nine, type: u1, if: _root.kind.to_i == 9}, {id: x, type: u1, if: '_root.kind != t::kind::one'}]
    enums: {kind: {7: one}}
enums: {kind: {1: one, 2: two, 3: two}}
";
    let library = library(source);
    reads(
        &library,
        r#"
        kind: one => 05 => {"one":5,"chosen":{}}
        kind: 1 => 05 => {"one":5,"chosen":{}}
        kind: 0x2 => 05 => {"chosen":5}
        kind: two => 05 => {"chosen":5}
        kind: 3 => 05 => {"chosen":{"x":5}}
        kind: 9 => 050607 => {"by_number":5,"chosen":{"nine":6,"x":7}}
        "#,
    );
    // What is lowered has the value as a computed instance, and without
    // parameters is the library itself.
    let given = given(&library, &values("kind: two")).unwrap();
    let [first] = &given.library().roots[..] else {
        panic!("one description")
    };
    let body = InstanceBody::Value {
        value: Expr::Int(2),
        enum_name: Some(vec!["kind".into()]),
        cond: None,
        evidence: None,
    };
    assert_eq!(
        (&first.params[..], &first.instances[..]),
        (
            &[][..],
            &[Instance {
                id: "kind".into(),
                body
            }][..]
        )
    );
    let plain = Library::alone(first.clone());
    assert!(std::ptr::eq(
        Given::of(&plain, &[]).unwrap().library(),
        &plain
    ));
}

#[test]
fn a_number_is_held_by_the_type_that_is_declared() {
    // The bounds that are told are those that are kept.
    table(
        "
        u1 => 0 to 255 (u1)
        s1 => -128 to 127 (s1)
        u2le => 0 to 65535 (u2le)
        s2 => -32768 to 32767 (s2)
        u4be => 0 to 4294967295 (u4be)
        s4 => -2147483648 to 2147483647 (s4)
        u8 => 0 to 18446744073709551615 (u8)
        s8 => -9223372036854775808 to 9223372036854775807 (s8)
        b3 => 0 to 7 (b3)
        b64 => 0 to 18446744073709551615 (b64)
        ",
        |cells| {
            let of = |value: Value| one(&format!("type: {}", cells[0]), value);
            let told = of("x".into());
            let bounds = told
                .strip_prefix("p: \"x\" does not do, it takes a number from ")
                .unwrap();
            let (least, most) = bounds.split_once(" to ").unwrap();
            let [least, most]: [i128; 2] =
                [least, most.split(' ').next().unwrap()].map(|bound| bound.parse().unwrap());
            for (number, fits) in [
                (least, true),
                (most, true),
                (least - 1, false),
                (most + 1, false),
            ] {
                let told = |shown: String| match fits {
                    true => "fit".into(),
                    false => format!("p: {shown} is out of range, it takes a number from {bounds}"),
                };
                assert_eq!(of(Value::Int(number)), told(number.to_string()), "{bounds}");
                assert_eq!(
                    of(number.to_string().as_str().into()),
                    told(format!("\"{number}\"")),
                    "{bounds}"
                );
            }
            bounds.into()
        },
    );
}

#[test]
fn a_value_is_the_one_that_is_read() {
    // What a parameter holds is what a field of its type reads. The nearest
    // float of four bytes is not the one of eight, and a name of an enum is
    // the value it names.
    table(
        r#"
        type: u1 => "0x1f" => type: u1 => 1f => true
        type: u1 => "0b11" => type: u1 => 03 => true
        type: u1 => "0x1f" => type: u1 => 1e => false
        type: s2 => "-2" => type: s2 => fffe => true
        type: s2 => -2 => type: s2 => fffe => true
        type: f4 => "0.1" => type: f4 => f4be:0.1 => true
        type: f4 => 0.1 => type: f4 => f4be:0.1 => true
        type: f8 => "0.1" => type: f8 => f8be:0.1 => true
        type: f8 => "-3" => type: f8 => f8be:-3 => true
        type: f8 => 4 => type: f8 => f8be:4 => true
        type: f8 => "1e3" => type: f8 => f8be:1000 => true
        type: bytes => x:00ff => size: 2 => 00ff => true
        type: bytes => "00fF" => size: 2 => 00ff => true
        type: bytes => "00ff" => size: 2 => 00fe => false
        type: u2, enum: kind => "far" => type: u2, enum: kind => 012c => true
        type: u2, enum: kind => "300" => type: u2, enum: kind => 012c => true
        "#,
        |cells| {
            let source = format!(
                "meta: {{id: t, endian: be}}\nparams: [{{id: p, {}}}]\nseq: [{{id: a, {}, valid: p}}]\nenums: {{kind: {{1: one, 300: far}}}}\n",
                cells[0], cells[2]
            );
            (of(
                &library(&source),
                &[("p".into(), value(cells[1]))],
                &bytes(cells[3]),
            ) != "no match")
                .to_string()
        },
    );
}

#[test]
fn a_value_of_another_sort_is_told_with_what_is_taken() {
    // What is told of all these values, `$` being how each is shown. One bit
    // is true or false, an enum names integers, and one that is not there has
    // no name. 1e39 is more than a float of four bytes holds.
    table(
        r#"
        type: u1 => "ten" "" "1.5" "1+1" "true" 2.0 true => p: $ does not do, it takes a number from 0 to 255 (u1)
        type: bool => "yes" "1" "True" "" 1 => p: $ does not do, it takes true or false (bool)
        type: b1 => "1" => p: $ does not do, it takes true or false (b1)
        type: b1 => "true" => fit
        type: b2, enum: kind => "one" => fit
        type: bytes => "abc" "0g" "0x00" "é" 0 => p: $ does not do, it takes bytes in hexadecimal (bytes)
        type: bytes => "" "00" x:00 => fit
        doc: x => "abc" "0g" "0x00" "é" 0 => p: $ does not do, it takes bytes in hexadecimal (bytes)
        doc: x => "" "00" x:00 => fit
        type: str => 1 => p: $ does not do, it takes a string (str)
        type: str => "" => fit
        type: f4 => "abc" "true" => p: $ does not do, it takes a number (f4)
        type: f4 => "1e39" => p: $ is out of range, it takes a number (f4)
        type: f8 => inf NaN => p: $ is out of range, it takes a number (f8)
        type: f8 => "1e39" => fit
        type: u1, enum: kind => "three" => p: $ is not a name of the enum, it takes a name of kind or a number from 0 to 255 (u1)
        # A name whose value the type does not hold.
        type: u1, enum: kind => "far" "300" => p: $ is out of range, it takes a name of kind or a number from 0 to 255 (u1)
        type: u1, enum: kind => true => p: $ does not do, it takes a name of kind or a number from 0 to 255 (u1)
        type: u1, enum: nowhere => "one" => p: $ is not a name of the enum, it takes a name of nowhere or a number from 0 to 255 (u1)
        "#,
        |cells| {
            let mut all: Vec<String> = cells[1]
                .split(' ')
                .map(|shown| one(cells[0], value(shown)).replacen(shown, "$", 1))
                .collect();
            all.dedup();
            all.join("; ")
        },
    );
    let number = "it takes a number from 0 to 255 (u1)";
    for (value, shown) in [
        (Value::Bytes(vec![1]), "1 byte"),
        (Value::Bytes(vec![1, 2]), "2 bytes"),
        (" 1 + 1".into(), "\" 1 + 1\""),
    ] {
        assert_eq!(
            one("type: u1", value),
            format!("p: {shown} does not do, {number}")
        );
    }
    assert!(one("type: bytes", " 00".into()).starts_with("p: \" 00\" does not do"));
    // No deeper than an expression may be: an error, and no crash.
    let deep = format!("{}1{}", "(".repeat(200_000), ")".repeat(200_000));
    assert!(one("type: u1", deep.as_str().into()).ends_with(number));
    let deep = "-".repeat(200_000) + "1";
    assert!(one("type: f8", deep.as_str().into()).ends_with("it takes a number (f8)"));
}

#[test]
fn what_does_not_fit_is_told_all_at_once_the_missing_ones_first() {
    let source = "
meta: {id: t}
params: [
  {id: a, type: u1}, {id: b, type: str}, {id: c, type: inner}, {id: d, type: io}, {id: e, type: 'u2[]'}, {id: f, type: any},
  {id: g, type: struct}, {id: h, type: 'inner[][]'}, {id: i, type: f8}, {id: same, type: u1}, {id: also, type: u1},
  {id: fine, type: u1}, {id: two, type: u1}, {id: two, type: u2}]
seq: [{id: same, type: u1}]
types: {inner: {seq: [{id: x, type: u1}]}}
instances: {also: {value: 1}}
";
    let expected = "\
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
nope: the type has no such parameter";
    assert_eq!(
        told(
            &library(source),
            &values("nope: 1, fine: 1, i: 1, i: 1, nope: 2, c: 1")
        ),
        expected
    );
    // A type without parameters takes no value.
    let plain = library("meta: {id: t}\nseq: [{id: a, type: u1}]\n");
    assert_eq!(
        ["", "a: 1"].map(|given| told(&plain, &values(given))),
        ["fit", "a: the type has no such parameter"]
    );
    // Without values, the first type is refused by the name it was.
    let takes = library("meta: {id: t}\nparams: [{id: n, type: u1}]\nseq: [{id: a, size: n}]\n");
    assert_eq!(made(&takes).unwrap_err(), [format!("t: {NEEDS_VALUES}")]);
}

#[test]
fn a_first_type_that_reads_itself_is_handed_its_parameters_there() {
    // A field of it, one of a type inside it, and an instance: each hands it
    // its parameters. What was given from outside stays with the outermost
    // one, which `_root` is everywhere.
    let again = "
meta: {id: t}
params: [{id: n, type: u1}, {id: tail, type: bool}]
seq:
  - {id: body, size: n}
  - {id: root, size: _root.n}
  - {id: inner, type: inner, if: tail}
  - {id: next, type: 't(n - 1, false)', if: n > 1}
types: {inner: {seq: [{id: up, size: _parent.n}, {id: n, type: u1}, {id: t, type: 't(1, n == 9)'}]}}
instances: {far: {pos: 0, type: 't(1, false)', if: tail}}
";
    reads(
        &library(again),
        r#"
        n: 3, tail: true => 'abcABCxyz' 00 'k123deDEFgGHI'
          => {"body":"616263","root":"414243","inner":{"up":"78797a","n":0,"t":{"body":"6b","root":"313233"}},"next":{"body":"6465","root":"444546","next":{"body":"67","root":"474849"}},"far":{"body":"61","root":"626341"}}
        n: 2, tail: false => 'abABcCD' => {"body":"6162","root":"4142","next":{"body":"63","root":"4344"}}
        "#,
    );
    // Whole descriptions, each with one parameter.
    let rows = r#"
        # The value of the outermost is a constant, which a case has to be.
        seq: [{id: k, type: u1}, {id: x, type: {switch-on: k, cases: {_root.n: u1, _: u2le}}}, {id: next, type: t(1), if: n == 3}]
          => 3 => 03 05 03 06 => {"k":3,"x":5,"next":{"k":3,"x":6}}
        => 3 => 01 0500 01 0600 => {"k":1,"x":5,"next":{"k":1,"x":6}}
        # An element asked of `_root`, seen as the type or not, and an
        # instance: the outermost and the one inside read it.
        seq: [{id: s, type: u1, repeat: expr, repeat-expr: n}, {id: next, type: t(1), if: n == 2}, {id: b, size: '_root.s[n % 2]'}], instances: {first: {pos: 0, type: u1}}
          => 2 => 01 03 05 'abcd' => {"s":[1,3],"next":{"s":[5],"b":"616263","first":1},"b":"64","first":1}
        seq: [{id: s, type: u1, repeat: expr, repeat-expr: n}, {id: next, type: t(1), if: n == 2}, {id: b, size: '_root.as<t>.s[n % 2]'}], instances: {first: {pos: 0, type: u1}}
          => 2 => 01 03 05 'abcd' => {"s":[1,3],"next":{"s":[5],"b":"616263","first":1},"b":"64","first":1}
        # A parameter of a type inside hides the one of outside.
        seq: [{id: a, type: inner(n + 1)}], types: {inner: {params: [{id: n, type: u1}], seq: [{id: own, size: n}, {id: above, size: _parent.n}, {id: top, size: _root.n}]}}
          => 1 => 'abcd' => {"a":{"own":"6162","above":"63","top":"64"}}
        "#;
    let whole = |rest: &str| {
        library(&format!(
            "{{meta: {{id: t}}, params: [{{id: n, type: u1}}], {rest}}}\n"
        ))
    };
    table(rows, |cells| {
        of(
            &whole(cells[0]),
            &values(&format!("n: {}", cells[1])),
            &bytes(cells[2]),
        )
    });
    // Or neither reads it.
    let neither = whole(
        "seq: [{id: next, type: t(1), if: n == 2}, {id: b, size: 1}], instances: {nowhere: {type: u1}}",
    );
    assert_eq!(
        lower_given(&given(&neither, &values("n: 2")).unwrap())
            .unwrap()
            .unread,
        ["t/nowhere"]
    );
}

#[test]
fn an_import_that_reads_the_first_type_gives_it_its_parameters() {
    // The first description is read by two others: `_root` is the structure
    // that was read first, whatever description it is in, which is `c` for
    // the `a` that `c` reads. One that reads itself is not the first.
    let dir = Directory::of(
        "\
== a.ksy
meta: {id: a, imports: [b, c]}
params: [{id: n, type: u1}]
seq: [{id: body, size: n}, {id: root, size: _root.n}, {id: b, type: b, if: n > 1}, {id: c, type: c, if: n > 1}]
== b.ksy
meta: {id: b, imports: [a]}
seq: [{id: k, type: u1}, {id: a, type: a(k), if: k == 1}]
== c.ksy
meta: {id: c, imports: [a]}
instances: {n: {value: 1}}
seq: [{id: a, type: a(_root.n)}]
== other.ksy
meta: {id: other, imports: [self]}
params: [{id: n, type: u1}]
seq: [{id: body, size: n}, {id: b, type: self}]
== self.ksy
meta: {id: self}
seq: [{id: more, type: u1}, {id: next, type: self, if: more == 1}]
",
    );
    let load = |name: &str| load_from(&dir.join(name), &[&dir]).unwrap();
    let library = load("a.ksy");
    assert_eq!(library.imports[1..], [[0], [0]]);
    reads(
        &library,
        r#"n: 3 => 'abcABC' 01 'xyzw' => {"body":"616263","root":"414243","b":{"k":1,"a":{"body":"78","root":"79"}},"c":{"a":{"body":"7a","root":"77"}}}"#,
    );
    reads(
        &load("other.ksy"),
        r#"n: 2 => 'ab' 01 00 => {"body":"6162","b":{"more":1,"next":{"more":0}}}"#,
    );
}

#[test]
fn a_value_is_the_order_of_the_bytes_too() {
    // It is a case too, which only a constant is.
    for endian in [
        "{switch-on: order, cases: {1: le, 2: be}}",
        "{switch-on: 2, cases: {1: le, order: be}}",
    ] {
        let library = library(&format!(
            "meta: {{id: t, endian: {endian}}}\nparams: [{{id: order, type: u1}}]\nseq: [{{id: a, type: u2}}]\n"
        ));
        reads(&library, "order: 2 => 0102 => {\"a\":258}");
        if endian.contains("on: order") {
            reads(&library, "order: 1 => 0102 => {\"a\":513}");
        }
    }
}

#[test]
fn what_is_asked_of_root_is_a_constant_wherever_it_is_asked() {
    // Asked of `_root`, a computed instance is no constant that a string
    // is compared with: each of these needs the value itself.
    let source = "
meta: {id: t, encoding: ASCII, endian: {switch-on: '_root.word == \"abc\" ? 1 : 2', cases: {1: le, 2: be}}}
params: [{id: word, type: str}]
seq:
  - {id: s, type: str, size: 3}
  - {id: two, type: u2}
  - {id: sized, size: '_root.word == s ? 2 : 1'}
  - {id: only, type: u1, if: _root.word == s}
  - {id: counted, type: u1, repeat: expr, repeat-expr: '_root.word == s ? 2 : 1'}
  - {id: until, type: u1, repeat: until, repeat-until: '_ == (_root.word == s ? 2 : 1)'}
  - {id: chosen, type: {switch-on: '_root.word == s ? 1 : 2', cases: {1: u1, 2: part(1)}}}
  - {id: in_case, type: {switch-on: two, cases: {1: part(5), _: 'part(_root.word == s ? 2 : 1)'}}}
  - {id: handed, type: 'part(_root.word == s ? 2 : 1)'}
  - {id: masked, size: 1, process: 'xor(_root.word == s ? 1 : 2)'}
  - {id: ranged, type: u1, valid: {min: '_root.word == s ? 2 : 1'}}
  - {id: listed, type: str, size: 3, valid: {any-of: ['\"xyz\"', word]}}
  - {id: same, type: u1, if: is_same}
  - {id: maybe, size: three, if: _root.word == s}
  - {id: inner, type: inner}
instances:
  is_same: {value: _root.word == s}
  three: {value: 1539 / two, if: _root.word == s}
  far: {pos: '_root.word == s ? 1 : 0', size: '_root.word == s ? 2 : 1'}
types:
  part: {params: [{id: n, type: u1}], seq: [{id: x, size: n}]}
  inner:
    meta: {endian: {switch-on: '_root.word == _parent.s ? 1 : 2', cases: {1: be, 2: le}}}
    seq: [{id: two, type: u2}, {id: deep, type: deep}]
    types: {deep: {seq: [{id: name, type: str, size: 3}, {id: same, type: u1, if: _root.word == name}]}}
";
    reads(
        &library(source),
        r#"
        word: abc => 'abc' 0102 'AB' 05 0102 0902 07 'CD' 'EF' 40 02 'abc' 09 'GHI' 0102 'abc' 04
          => {"s":"abc","two":513,"sized":"4142","only":5,"counted":[1,2],"until":[9,2],"chosen":7,"in_case":{"x":"4344"},"handed":{"x":"4546"},"masked":"41","ranged":2,"listed":"abc","same":9,"maybe":"474849","inner":{"two":258,"deep":{"name":"abc","same":4}},"far":"6263"}
        word: abd => 'abc' 0102 'A' 01 0901 'D' 'C' 'E' 40 01 'xyz' 0102 'abd' 04
          => {"s":"abc","two":258,"sized":"41","counted":[1],"until":[9,1],"chosen":{"x":"44"},"in_case":{"x":"43"},"handed":{"x":"45"},"masked":"42","ranged":1,"listed":"xyz","inner":{"two":513,"deep":{"name":"abd","same":4}},"far":"61"}
        "#,
    );
}

#[test]
fn the_descriptions_of_kaitai_are_lowered_with_their_values() {
    let Some(suite) = kaitai() else { return };
    // The values and the data that the suite says for this description.
    let formats = suite.join("formats");
    let load = |name: &str| load_from(&formats.join(name), &[&formats]).unwrap();
    let library = load("params_def.ksy");
    let input = fs::read(suite.join("src/term_strz.bin")).unwrap();
    for (given, data) in [
        (
            "len: 5, has_trailer: true",
            r#"{"buf":"foo|b","trailer":97}"#,
        ),
        ("len: 3, has_trailer: false", r#"{"buf":"foo"}"#),
    ] {
        assert_eq!(of(&library, &values(given), &input), data);
    }
    // Enums of descriptions that are imported.
    let said = told(
        &load("params_def_enum_imported.ksy"),
        &values("pet_1_param: cat, pet_2_param: dog"),
    );
    let takes = "it takes a name of enum_deep::container1::container2::animal or a number from 0 to 4294967295 (u4)";
    assert_eq!(
        said,
        format!("pet_2_param: \"dog\" is not a name of the enum, {takes}")
    );

    let Some(gallery) = gallery() else { return };
    let load = |name: &str| load_from(&gallery.join(name), &[&gallery]).unwrap();
    // The example of the documentation of `bcd`: 31337, in two forms.
    reads(
        &load("common/bcd.ksy"),
        r#"
        num_digits: 8, bits_per_digit: 8, is_le: false => 00000003 01030307 => {"digits":[0,0,0,3,1,3,3,7]}
        num_digits: 8, bits_per_digit: 4, is_le: true => 73313000 => {"digits":[7,3,3,1,3,0,0,0]}
        "#,
    );
    // A datagram of UDP (17), and options (0) that a datagram follows: the
    // first type, read again by a type inside it, is handed 17.
    reads(
        &load("network/protocol_body.ksy"),
        r#"
        protocol_num: 17 => 0035 0036 000b 1234 'xyz' => {"body":{"src_port":53,"dst_port":54,"length":11,"checksum":4660,"body":"78797a"}}
        protocol_num: 0 => 11 04 'abc' 0035 0036 000b 1234 'xyz'
          => {"body":{"next_header_type":17,"hdr_ext_len":4,"body":"616263","next_header":{"body":{"src_port":53,"dst_port":54,"length":11,"checksum":4660,"body":"78797a"}}}}
        "#,
    );
    // One takes a structure.
    let said = told(
        &load("macos/resource_compression/dcmp_2.ksy"),
        &values("len_decompressed: 4"),
    );
    assert_eq!(
        said,
        "header_parameters_with_io: a structure (bytes_with_io) cannot be given from outside"
    );
}

#[test]
fn a_report_tells_apart_what_needs_values() {
    let dir = Directory::of(
        "\
== a.ksy
meta: {id: plain}
seq: [{id: a, type: u1}]
== b.ksy
meta: {id: takes}
params: [{id: n, type: u1}]
seq: [{id: a, size: n}]
== c.ksy
meta: {id: plain}
seq: [{id: a, size: 1, process: 'mine([])'}]
== d.ksy
meta: {id: takes}
params: [{id: n, type: u1}]
seq: [{id: a, size: 1, process: 'mine([])'}]
",
    );
    let report = |dir: &Path| {
        let output = Command::new(env!("CARGO_BIN_EXE_ksy-lower"))
            .arg(dir)
            .arg("somewhere")
            .output()
            .unwrap();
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
    assert_eq!(report(&dir), expected);
    // Nothing is said of them when there are none.
    for name in ["b.ksy", "d.ksy"] {
        fs::remove_file(dir.join(name)).unwrap();
    }
    assert!(!report(&dir).contains("values"));
}
