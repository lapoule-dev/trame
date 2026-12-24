//! What a choice of types is as a value, what a cast gives, and what a
//! parameter of any type is, by every engine: the compiled one gives the data
//! that the reference engine gives, and that data was worked out by hand from
//! the bytes.
//!
//! The files of Kaitai's test suite are read from its submodule when it is
//! there, with descriptions written for this file.

use std::fs;
use std::path::Path;

use trame_cli::{Arg, Engine, Functions, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library::alone(import(source).unwrap_or_else(|error| panic!("{error}")));
    Engine::ALL.map(|engine| {
        Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}\n{source}"))
    })
}

/// The data of these bytes, which every engine gives, or `no match`.
#[track_caller]
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> String {
    let [first, others @ ..] = parsers.each_ref().map(|parser| {
        let data = parser.data(input).unwrap_or_else(|error| panic!("{error}"));
        data.map_or("no match".into(), |data| data.json)
    });
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first
}

/// Holds each input to the data it gives. The engines agree on what is cut
/// short too.
#[track_caller]
fn gives(source: &str, cases: &[(&[u8], &str)]) {
    let parsers = parsers(source);
    for (input, data) in cases {
        assert_eq!(agreed(&parsers, input), *data, "{input:?}");
        for end in 0..input.len() {
            agreed(&parsers, &input[..end]);
        }
    }
}

/// A file of Kaitai's own suite, when its submodule is there.
fn of_the_suite(file: &str) -> Option<Vec<u8>> {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    if !suite.join("src").is_dir() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return None;
    }
    Some(fs::read(suite.join("src").join(file)).unwrap())
}

#[test]
fn a_choice_of_one_structure_gives_its_members() {
    let source = "
meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: x, type: {switch-on: n, cases: {1: p(2), 2: p(3)}}}
  - {id: y, size: x.v % 4}
  - {id: l, type: {switch-on: _index, cases: {0: p(1), _: p(2)}}, repeat: until, repeat-until: _.a == 0}
  - {id: z, type: u1, if: 'l.size > n and l[n - 1].v == 14 and l.last.v == 0'}
types:
  p:
    params: [{id: k, type: u1}]
    seq: [{id: a, type: u1}]
    instances: {v: {value: a * k}}
";
    gives(
        source,
        &[
            (
                b"\x01\x05..\x0e\0\x09",
                r#"{"n":1,"x":{"a":5,"v":10},"y":"2e2e","l":[{"a":14,"v":14},{"a":0,"v":0}],"z":9}"#,
            ),
            (
                b"\x02\x03.\x01\x07\0\x09",
                r#"{"n":2,"x":{"a":3,"v":9},"y":"2e","l":[{"a":1,"v":1},{"a":7,"v":14},{"a":0,"v":0}],"z":9}"#,
            ),
            // Nothing is read, and what is not read is 0.
            (b"\x03\0", r#"{"n":3,"y":"","l":[{"a":0,"v":0}]}"#),
        ],
    );
}

#[test]
fn a_choice_of_floats_and_integers_gives_a_float() {
    let source = "
meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: x, type: {switch-on: n, cases: {1: f4, 2: f8, 3: s1, 4: u8}}, valid: {min: -1.5}}
  - {id: half, size: 0, if: x / 2 < 1}
  - {id: big, size: 0, if: x > 1e19}
  - {id: l, type: {switch-on: _index % 2, cases: {0: u1, 1: f4}}, repeat: until, repeat-until: _ > x}
  - {id: most, size: 0, if: 'l.size > 1 and l.max == l.last and l[n % 2] >= 1'}
";
    gives(
        source,
        &[
            (
                b"\x01\x00\x00\xc0\x3f\x01\x00\x00\xc0\x3f\x02",
                r#"{"n":1,"x":1.5,"half":"","l":[1,1.5,2],"most":""}"#,
            ),
            (
                b"\x02\x00\x00\x00\x00\x00\x00\xf8\x3f\x01\x00\x00\x80\x3f\x02",
                r#"{"n":2,"x":1.5,"half":"","l":[1,1,2],"most":""}"#,
            ),
            (b"\x03\xff\x00", r#"{"n":3,"x":-1,"half":"","l":[0]}"#),
            (b"\x03\xfe\x00", "no match"),
            (
                b"\x04\xff\xff\xff\xff\xff\xff\xff\xff\x00\x00\x00\x80\x7f",
                r#"{"n":4,"x":18446744073709551615,"big":"","l":[0,"Infinity"]}"#,
            ),
            // Nothing is read: it is not the least that it must be.
            (b"\x05\x01", "no match"),
        ],
    );
}

#[test]
fn a_choice_of_strings_gives_a_string() {
    let source = r#"
meta: {id: t, encoding: UTF-8}
seq:
  - {id: n, type: u1}
  - {id: x, size: 3, type: {switch-on: n, cases: {1: str, 2: strz}}}
  - {id: len, size: x.length}
  - {id: ab, size: 0, if: 'x == "ab"'}
  - {id: more, size: 0, if: x > "ab"}
  - {id: l, terminator: 0x2c, type: {switch-on: _index, cases: {0: str, _: strz}}, repeat: until, repeat-until: _ == x or _ == "."}
  - {id: q, type: 'th(l[n - 1] + x)', if: x.length != 0}
types:
  th: {params: [{id: p, type: str}], seq: [{id: v, size: p.length - 3}]}
"#;
    gives(
        source,
        &[
            (
                b"\x02ab\0__c,ab,zyxw",
                r#"{"n":2,"x":"ab","len":"5f5f","ab":"","l":["c","ab"],"q":{"v":"7a"}}"#,
            ),
            (
                b"\x01abc___d,abc,zyxw",
                r#"{"n":1,"x":"abc","len":"5f5f5f","more":"","l":["d","abc"],"q":{"v":"7a"}}"#,
            ),
            // The bytes that no case takes are no string.
            (b"\x03ab\0.,", r#"{"n":3,"x":"616200","len":"","l":["."]}"#),
        ],
    );
}

#[test]
fn what_a_choice_of_strings_must_be_is_checked() {
    let source = r#"
meta: {id: t, encoding: UTF-8}
seq:
  - {id: s, size: 2, type: str}
  - {id: x, size: 2, type: {switch-on: _index, cases: {0: str, 1: strz}}, valid: VALID, repeat: eos}
"#;
    let of = |valid: &str| source.replace("VALID", valid);
    let (same, apart) = (r#"{"s":"ab","x":["ab"]}"#, "no match");
    let two = r#"{"s":"ab","x":["ab","a"]}"#;
    for (valid, one, both) in [
        ("s", same, apart),
        (r#"'"ab"'"#, same, apart),
        ("{max: s}", same, two),
        ("{min: s}", same, apart),
        (r#"{any-of: ['"a"', s]}"#, same, two),
        ("{expr: _ <= s}", same, two),
    ] {
        // The third element has no type: it is none that it must be.
        let (first, second, third) = (b"abab", b"ababa\0", b"ababa\0ab");
        gives(&of(valid), &[(first, one), (second, both), (third, apart)]);
    }
}

#[test]
fn a_function_is_handed_what_a_choice_is() {
    let source = "
meta: {id: t, encoding: UTF-8, bit-endian: be}
seq:
  - {id: n, type: u1}
  - {id: bit, type: {switch-on: n, cases: {1: b1, 2: b1}}}
  - {id: bits, type: {switch-on: n, cases: {1: b7, 2: b7}}}
  - {id: float, type: {switch-on: n, cases: {1: u1, 2: f4be}}}
  - {id: text, size: 2, type: {switch-on: n, cases: {1: str, 2: strz}}}
  - {id: z, size: 1, process: 'said(bit, bits, float, text)'}
";
    let functions = Functions::new().with("said", |args: &[Arg]| {
        let said = format!("{args:?}").replace('"', "'").into_bytes();
        Ok(Box::new(move |_: &[u8]| Ok(said.clone())))
    });
    let library = Library::alone(import(source).unwrap());
    let input = [&b"\x02\x85"[..], &1.5_f32.to_be_bytes(), b"a\0."].concat();
    for engine in Engine::ALL {
        let parser = Parser::new_with(&library, &[], engine, &functions).unwrap();
        let data = parser.data(&input).unwrap().expect("a match").json;
        let said = b"[Bool(true), Int(5), Float(1.5), Str('a')]";
        let said: String = said.iter().map(|byte| format!("{byte:02x}")).collect();
        assert!(data.ends_with(&format!(r#""z":"{said}"}}"#)), "{data}");
    }
}

#[test]
fn a_choice_of_one_length_is_as_long_as_its_types() {
    let source = "
meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: x, type: {switch-on: n, cases: {1: p, 2: p}}}
  - {id: y, type: {switch-on: n, cases: {1: u2, 2: u2}}}
  - {id: z, size: x._sizeof + y._sizeof - n}
types: {p: {seq: [{id: a, type: u1}]}}
instances: {of: {value: x._sizeof}}
";
    gives(
        source,
        &[
            (
                b"\x02\x07\x01\x00.",
                r#"{"n":2,"x":{"a":7},"y":1,"z":"2e","of":1}"#,
            ),
            (b"\x03", r#"{"n":3,"z":"","of":1}"#),
        ],
    );
}

#[test]
fn the_floats_of_a_file_are_read_by_a_choice() {
    let Some(input) = of_the_suite("floating_points.bin") else {
        return;
    };
    let source = "
meta: {id: t, endian: le}
seq:
  - id: x
    type: {switch-on: _index, cases: {0: f4, 1: f8, 2: f4be, 3: f8be, 4: f4}}
    repeat: until
    repeat-until: _ > 1 and _ < 1.5
  - {id: same, size: 0, if: 'x[0] == x[2] and x[1] == x[3] and x.min == 0.25'}
instances:
  sum: {value: 'x[0] + x[1]'}
";
    // 0.5 and 0.25, in the two orders, then 1.2345 in four bytes.
    assert_eq!(
        agreed(&parsers(source), &input),
        r#"{"x":[0.5,0.25,0.5,0.25,1.2345],"same":"","sum":0.75}"#
    );
}

#[test]
fn the_strings_of_a_file_are_read_by_a_choice() {
    let Some(input) = of_the_suite("term_strz.bin") else {
        return;
    };
    let source = r#"
meta: {id: t, encoding: UTF-8}
seq:
  - id: x
    type: {switch-on: _index, cases: {0: str, 1: strz, 2: str}}
    terminator: 0x7c
    eos-error: false
    repeat: until
    repeat-until: _.substring(0, 3) == "baz"
  - {id: order, size: 0, if: 'x.min == "bar" and x.max == "foo" and x[0] > x[2]'}
"#;
    assert_eq!(
        agreed(&parsers(source), &input),
        r#"{"x":["foo","bar","baz@"],"order":""}"#
    );
}

// Casts: the data is worked out from the description as it is written, and
// what decides how a file is read is worked out by the plan.

#[test]
fn a_float_is_seen_as_other_numbers() {
    let source = "
meta: {id: t, endian: le, encoding: UTF-8}
seq:
  - {id: f, type: f8}
  - {id: s, size: 0, if: 'one == f.as<s1> and long == f.as<u8> and near == f.as<f4>'}
  - {id: c, size: 0, if: f.as<bool>}
instances:
  one: {value: f.as<s1>}
  long: {value: f.as<u8>}
  half: {value: f.as<s8>}
  near: {value: f.as<f4>}
  bits: {value: '(f * 2).as<b3>'}
  is: {value: f.as<bool>}
  list: {value: '[f, f + 1].as<s2[]>'}
";
    let input = [0.0f64, -3.7, 0.1, 127.99].map(f64::to_le_bytes);
    gives(
        source,
        &[
            (
                &input[0],
                r#"{"f":0,"s":"","one":0,"long":0,"half":0,"near":0,"bits":0,"is":false,"list":[0,1]}"#,
            ),
            (
                &input[1],
                concat!(
                    r#"{"f":-3.7,"s":"","c":"","one":-3,"long":18446744073709551613,"half":-3,"#,
                    r#""near":-3.700000047683716,"bits":18446744073709551609,"is":true,"#,
                    r#""list":[-3,-2]}"#,
                ),
            ),
            (
                &input[2],
                concat!(
                    r#"{"f":0.1,"s":"","c":"","one":0,"long":0,"half":0,"#,
                    r#""near":0.10000000149011612,"bits":0,"is":true,"list":[0,1]}"#,
                ),
            ),
            (
                &input[3],
                concat!(
                    r#"{"f":127.99,"s":"","c":"","one":127,"long":127,"half":127,"#,
                    r#""near":127.98999786376953,"bits":255,"is":true,"list":[127,128]}"#,
                ),
            ),
        ],
    );
    // What a type does not hold is no match where the plan asks for it, and
    // is not in the data where only the data does.
    let parsers = parsers(&source.replace("one == f.as<s1> and long == f.as<u8> and ", ""));
    for (value, rest) in [
        (
            128.0f64,
            r#""long":128,"half":128,"near":128,"bits":256,"is":true,"list":[128,129]}"#,
        ),
        (
            1e19,
            r#""long":10000000000000000000,"near":9999999980506448000,"is":true}"#,
        ),
        (1e39, r#""near":"Infinity","is":true}"#),
        (f64::INFINITY, r#""near":"Infinity","is":true}"#),
    ] {
        let data = agreed(&parsers, &value.to_le_bytes());
        assert!(data.ends_with(&format!(r#","c":"",{rest}"#)), "{data}");
    }
}

#[test]
fn an_integer_is_seen_as_other_numbers() {
    let source = "
meta: {id: t, endian: le, bit-endian: le}
seq:
  - {id: n, type: s1}
  - {id: x, type: b1}
  - {id: k, type: b7}
  - {id: s, size: 0, if: 'half == n.as<f4> / 2 and far == (9007199791611904 + n / 4).as<f4> and bits == n.as<b3> and is == n.as<bool>'}
  - {id: c, type: {switch-on: k.as<b1>, cases: {true: u1, false: u2}}}
instances:
  half: {value: n.as<f4> / 2}
  far: {value: (9007199791611904 + n / 4).as<f4>}
  bits: {value: n.as<b3>}
  is: {value: n.as<bool>}
  same: {value: x.as<bool>}
  one: {value: 'x.as<b1> ? 1 : 0'}
  list: {value: '[n, 1].as<f4[]>'}
  truths: {value: '[n, 1].as<bool[]>'}
";
    gives(
        source,
        &[
            (
                b"\x05\x81\x07",
                concat!(
                    r#"{"n":5,"x":true,"k":64,"s":"","c":7,"half":2.5,"far":9007200328482816,"bits":5,"is":true,"#,
                    r#""same":true,"one":1,"list":[5,1],"truths":[true,true]}"#,
                ),
            ),
            (
                b"\0\0\x07\x01",
                concat!(
                    r#"{"n":0,"x":false,"k":0,"s":"","c":263,"half":0,"far":9007199254740992,"bits":0,"is":false,"#,
                    r#""same":false,"one":0,"list":[0,1],"truths":[false,true]}"#,
                ),
            ),
            (
                b"\xff\x02\x07",
                concat!(
                    r#"{"n":-1,"x":false,"k":1,"s":"","c":7,"half":-0.5,"far":9007199254740992,"#,
                    r#""bits":18446744073709551615,"is":true,"same":false,"one":0,"#,
                    r#""list":[-1,1],"truths":[true,true]}"#,
                ),
            ),
        ],
    );
}

#[test]
fn a_function_is_handed_what_a_cast_gives() {
    let source = "
meta: {id: t, bit-endian: be, endian: le}
seq:
  - {id: n, type: u1}
  - {id: f, type: f4}
  - {id: z, size: 1, process: 'said(n.as<bool>, n.as<f4>, f.as<u1>, n.as<b3>, [n, 0].as<bool[]>)'}
  - {id: y, size: 1, process: 'said((n == 2 ? [n] : [0]).as<bool[]>[0], (n == 2 ? [n] : [0]).as<f4[]>.first)'}
";
    let functions = Functions::new().with("said", |args: &[Arg]| {
        let said = format!("{args:?}").into_bytes();
        Ok(Box::new(move |_: &[u8]| Ok(said.clone())))
    });
    let library = Library::alone(import(source).unwrap());
    let input = [&b"\x02"[..], &1.5_f32.to_le_bytes(), b".."].concat();
    let hex = |said: &str| said.bytes().map(|byte| format!("{byte:02x}")).collect();
    let z: String =
        hex("[Bool(true), Float(2.0), Int(1), Int(2), List([Bool(true), Bool(false)])]");
    let y: String = hex("[Bool(true), Float(2.0)]");
    for engine in Engine::ALL {
        let parser = Parser::new_with(&library, &[], engine, &functions).unwrap();
        let data = parser.data(&input).unwrap().expect("a match").json;
        let all = format!(r#"{{"n":2,"f":1.5,"z":"{z}","y":"{y}"}}"#);
        assert_eq!(data, all);
    }
}

#[test]
fn the_numbers_of_a_file_are_seen_as_floats() {
    let Some(input) = of_the_suite("integers_double_overflow.bin") else {
        return;
    };
    // 2^53 - 1 and 2^53 + 1, below zero and above: the first is a float of
    // eight bytes, and none is one of four.
    let source = "
meta: {id: t, endian: be}
seq:
  - {id: a, type: s8}
  - {id: b, type: s8le}
  - {id: c, type: u8}
  - {id: d, type: u8le}
  - {id: e, type: s8, repeat: expr, repeat-expr: 2}
  - {id: g, type: u8}
  - {id: eight, size: 0, if: 'c.as<f8> == 9007199254740991 and g.as<f8> == 9007199254740992'}
  - {id: four, size: 0, if: 'c.as<f4> == g.as<f4> and b.as<f4> == -d.as<f4>'}
instances:
  low: {value: '[a.as<f8>, a.as<f4>, e[0].as<f8>]'}
  back: {value: '[a.as<f8>.as<s8>, e[0].as<f8>.as<s8>]'}
";
    let data = agreed(&parsers(source), &input);
    let rest = concat!(
        r#","eight":"","four":"","low":[-9007199254740991,-9007199254740992,-9007199254740992],"#,
        r#""back":[-9007199254740991,-9007199254740992]}"#,
    );
    assert!(data.ends_with(rest), "{data}");
}

#[test]
fn an_instance_is_read_in_a_stream_that_is_seen_as_one() {
    let source = "
meta: {id: t}
seq:
  - {id: a, type: p, size: 3}
  - {id: l, type: p, size: 2, repeat: eos}
types:
  p: {seq: [{id: q, type: u1}]}
instances:
  w: {io: a._io.as<io>, pos: 1, type: u1}
  v: {io: 'l[a.q].as<struct>._io', pos: 0, size-eos: true}
  s: {value: 'a.as<struct>._io.size + l[1].as<any>.as<p>.q'}
";
    gives(
        source,
        &[(
            b"\x01\x02\x03\x04\x05\x06\x07",
            r#"{"a":{"q":1},"l":[{"q":4},{"q":6}],"w":2,"v":"0607","s":9}"#,
        )],
    );
}

// Parameters of any type.

#[test]
fn a_type_is_handed_values_of_every_sort() {
    let source = "
meta: {id: t, endian: le, encoding: UTF-8}
seq:
  - {id: n, type: u1}
  - {id: s, type: p, size: 3}
  - {id: a, type: 'shown(n, 1)'}
  - {id: b, type: 'shown(s, 2)'}
  - {id: c, type: 'shown(\"k\" + n.to_s, 3)'}
  - {id: d, type: 'shown(n / 2.0, 4)'}
  - {id: e, type: 'shown(n == 3, 5)', repeat: expr, repeat-expr: 2}
types:
  p: {seq: [{id: q, type: u1}]}
  shown:
    params: [{id: of, type: any}, {id: k, type: u1}]
    seq: [{id: v, type: u1}, {id: next, type: 'last(of)'}]
    instances:
      kept: {value: of}
      sum: {value: v + k}
      far: {pos: 0, type: u1}
  last: {params: [{id: of, type: any}], seq: [{id: v, type: u1}]}
";
    let rest = |sum: u8, kept: &str| format!(r#""kept":{kept},"sum":{sum},"far":3}}"#);
    let one = |v: u8, sum: u8, kept: &str| {
        format!(r#"{{"v":{v},"next":{{"v":{}}},{}"#, v + 1, rest(sum, kept))
    };
    let data = [
        r#"{"n":3,"s":{"q":7},"a":"#,
        &one(10, 11, "3"),
        r#","b":"#,
        &one(12, 14, r#"{"path":"s"}"#),
        r#","c":"#,
        &one(14, 17, r#""k3""#),
        r#","d":"#,
        &one(16, 20, "1.5"),
        r#","e":["#,
        &one(18, 23, "true"),
        ",",
        &one(20, 25, "true"),
        "]}",
    ];
    gives(
        source,
        &[(
            b"\x03\x07\x08\x09\x0a\x0b\x0c\x0d\x0e\x0f\x10\x11\x12\x13\x14\x15",
            &data.concat(),
        )],
    );
}

#[test]
fn what_is_done_with_a_value_of_any_type_is_what_is_done_with_it() {
    let source = "
meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: s, type: p, size: 2}
  - {id: a, type: sized(n)}
  - {id: b, type: seen(s)}
types:
  p: {seq: [{id: q, type: u1}]}
  sized:
    params: [{id: of, type: any}]
    seq: [{id: v, size: of.as<u1>}]
    instances: {twice: {value: of.as<u1> * 2}, half: {value: of.as<f4> / 2}}
  seen:
    params: [{id: of, type: any}]
    seq: [{id: v, size: of.as<p>.q}]
    instances:
      inner: {io: of.as<struct>._io, pos: 1, type: u1}
      q: {value: of.as<p>.q}
";
    gives(
        source,
        &[
            (
                b"\x01\x02\x09abc",
                concat!(
                    r#"{"n":1,"s":{"q":2},"a":{"v":"61","twice":2,"half":0.5},"#,
                    r#""b":{"v":"6263","inner":9,"q":2}}"#,
                ),
            ),
            (b"\x04\x02\x09abc", "no match"),
        ],
    );
}

#[test]
fn the_chunks_of_a_file_are_handed_as_values_of_any_type() {
    let Some(input) = of_the_suite("switch_tlv.bin") else {
        return;
    };
    // A code, a size and that many bytes: two names, then entries, then
    // times, then a chunk of no bytes that ends the file.
    let source = "
meta: {id: t, endian: le, encoding: UTF-8}
seq:
  - {id: chunks, type: chunk, repeat: until, repeat-until: _.size == 0}
  - {id: names, type: 'told(chunks[0].body)'}
  - {id: size, type: 'told(chunks[1].size)'}
types:
  chunk:
    seq:
      - {id: code, type: u1}
      - {id: size, type: u4}
      - {id: body, size: size, type: {switch-on: code, cases: {0x11: meta, _: raw}}}
  meta: {seq: [{id: title, type: strz}, {id: author, type: strz}]}
  raw: {seq: [{id: rest, size-eos: true}]}
  told:
    params: [{id: of, type: any}]
    instances: {given: {value: of}}
";
    let data = agreed(&parsers(source), &input);
    let start = concat!(
        r#"{"chunks":[{"code":17,"size":9,"body":{"title":"Stuff","author":"Me"}},"#,
        r#"{"code":34,"size":12,"body":{"rest":"414141414242424243434343"}},"#,
    );
    assert!(data.starts_with(start), "{data}");
    let end = r#","names":{"given":{"path":"chunks/0/body"}},"size":{"given":12}}"#;
    assert!(data.ends_with(end), "{data}");
}
