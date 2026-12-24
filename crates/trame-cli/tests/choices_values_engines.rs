//! What a choice of types is as a value, by every engine: the compiled one
//! gives the data that the reference engine gives, and that data was worked
//! out by hand from the bytes.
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
