//! Expressions that Kaitai Struct has and that say more than a number from
//! a field, read by every engine: the compiled engine gives the data the
//! reference engine gives, and that data was worked out by hand from the
//! bytes.

use trame_cli::{Engine, Parser, Value};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The data of these bytes, which every engine gives. Nothing when they do
/// not match, and why when the description cannot be read or written as a
/// plan.
fn read(source: &str, input: &[u8]) -> Result<Option<String>, String> {
    let library = Library::alone(import(source).map_err(|error| error.to_string())?);
    let mut data = Vec::new();
    for engine in Engine::ALL {
        let parser = Parser::new(&library, engine).map_err(|error| error.to_string())?;
        let found = parser.data(input).map_err(|error| error.to_string())?;
        data.push(found.map(|found| found.json));
    }
    let [first, others @ ..] = &data[..] else {
        panic!("no engine");
    };
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(other, first, "{engine:?} on {input:?} of {source}");
    }
    Ok(first.clone())
}

/// The data of these bytes, or `None` when they do not match.
#[track_caller]
fn agreed(source: &str, input: &[u8]) -> Option<String> {
    read(source, input).unwrap_or_else(|error| panic!("{error}\n{source}"))
}

/// Holds each input to the data it gives.
#[track_caller]
fn gives(source: &str, cases: &[(&[u8], Option<&str>)]) {
    for (input, data) in cases {
        assert_eq!(agreed(source, input).as_deref(), *data, "{input:?}");
    }
}

#[test]
fn a_name_after_a_double_colon_is_looked_for_from_the_top() {
    // `t` in the first type, and another in `u`, where the expressions are.
    let source = "
meta: {id: top}
seq: [{id: a, type: u}]
types:
  t: {seq: [{id: x, type: u2be}], enums: {e: {1: one}}}
  u:
    seq:
      - {id: k, type: u1}
      - {id: y, type: u1, if: 'k == ::t::e::one.to_i'}
      - {id: z, type: u1, if: 'k == t::e::one.to_i'}
      - {id: s, size: 'sizeof<::t> - sizeof<t>'}
    types:
      t: {seq: [{id: x, type: u1}], enums: {e: {2: one}}}
    instances:
      far: {value: '::t::e::one.to_i'}
      near: {value: 't::e::one.to_i'}
      own: {value: '::top::t::e::one.to_i'}
      size: {value: 'sizeof<::top::t>'}
";
    let rest = r#""far":1,"near":2,"own":1,"size":2"#;
    let of = |fields: &str| format!(r#"{{"a":{{{fields},{rest}}}}}"#);
    let (one, two) = (of(r#""k":1,"y":7,"s":"08""#), of(r#""k":2,"z":7,"s":"08""#));
    gives(
        source,
        &[(&[1, 7, 8], Some(&one)), (&[2, 7, 8], Some(&two))],
    );

    // A structure is seen as the type named from the top.
    let source = "
meta: {id: top}
seq: [{id: a, type: u}]
types:
  t: {seq: [{id: x, type: u1}]}
  u:
    seq:
      - {id: k, type: u1}
      - {id: c, type: {switch-on: k, cases: {1: v, 2: w}}}
      - {id: y, type: u1, if: 'c.as<::u::v>.x == 5'}
    types:
      v: {seq: [{id: x, type: u1}]}
      w: {seq: [{id: x, type: u2be}]}
    instances:
      seen: {value: 'c.as<::u::v>.x'}
";
    gives(
        source,
        &[
            (
                &[1, 5, 9],
                Some(r#"{"a":{"k":1,"c":{"x":5},"y":9,"seen":5}}"#),
            ),
            (&[1, 6], Some(r#"{"a":{"k":1,"c":{"x":6},"seen":6}}"#)),
            (&[2, 0, 5], None),
        ],
    );
    // What is not found from the top is not looked for around.
    let lost = source.replace("::u::v", "::v");
    assert!(read(&lost, &[1, 5, 9]).is_err());
}

#[test]
fn a_field_may_have_the_name_of_an_operator() {
    let source = "
meta: {id: t}
seq:
  - {id: not, type: u1}
  - {id: or, type: u1}
  - {id: and, type: u1}
  - {id: x, type: u1, if: 'not == 1 and or == 2 or and == 3'}
instances:
  sum: {value: 'not * 100 + or * 10 + (and)'}
  same: {value: '(not) == _root.not and or == _root.or'}
";
    gives(
        source,
        &[
            (
                &[1, 2, 9, 7],
                Some(r#"{"not":1,"or":2,"and":9,"x":7,"sum":129,"same":true}"#),
            ),
            (
                &[1, 3, 9],
                Some(r#"{"not":1,"or":3,"and":9,"sum":139,"same":true}"#),
            ),
        ],
    );
}

#[test]
fn a_cast_may_end_against_an_operator() {
    let source = "
meta: {id: t, endian: be}
seq:
  - {id: a, type: u2}
  - {id: x, type: u1, if: 'a.as<u1>>=5'}
instances:
  more: {value: 'a.as<u4>>5'}
  half: {value: 'a.as<u4>>>1'}
";
    gives(
        source,
        &[
            (&[0, 5, 7], Some(r#"{"a":5,"x":7,"more":false,"half":2}"#)),
            (&[0, 4], Some(r#"{"a":4,"more":false,"half":2}"#)),
        ],
    );
}

/// A file with what is asked of the streams of its structures.
fn asks(instances: &str) -> String {
    format!(
        "
meta: {{id: t, endian: le}}
seq:
  - {{id: a, type: part, size: 4}}
  - {{id: b, type: part, size: 3}}
  - {{id: c, type: part, terminator: 0}}
  - {{id: d, type: part}}
instances:
{instances}
types:
  part: {{seq: [{{id: n, type: u1}}, {{id: s, size: n}}]}}
"
    )
}

#[test]
fn the_stream_of_a_structure_that_was_read_stands_where_its_sequence_ended() {
    // `a` leaves two bytes of its own, `b` and `c` none: the terminator is
    // in no stream but that of the file.
    let input = [1, 9, 8, 7, 2, 9, 8, 1, 6, 0, 1, 5, 4];
    let (a, b) = (r#"{"n":1,"s":"09"}"#, r#"{"n":2,"s":"0908"}"#);
    let (c, d) = (r#"{"n":1,"s":"06"}"#, r#"{"n":1,"s":"05"}"#);
    let source = asks(
        "  p: {value: 'a._io.pos * 100 + b._io.pos * 10 + c._io.pos'}
  e: {value: '(a._io.eof ? 100 : 0) + (b._io.eof ? 10 : 0) + (c._io.eof ? 1 : 0)'}
  l: {value: a._io.size - a._io.pos}
  whole: {value: d._io.pos}",
    );
    let expected =
        format!(r#"{{"a":{a},"b":{b},"c":{c},"d":{d},"p":232,"e":11,"l":2,"whole":12}}"#);
    gives(&source, &[(&input, Some(&expected))]);
}

#[test]
fn a_plan_and_the_data_say_the_same_of_the_stream_of_another_structure() {
    let source = "
meta: {id: t}
seq:
  - {id: a, type: part, size: 4}
  - {id: x, type: u1, if: a._io.pos == 2}
  - {id: y, type: u1, if: a._io.eof}
instances:
  at: {value: a._io.pos}
  over: {value: a._io.eof}
types:
  part: {seq: [{id: n, type: u1}, {id: s, size: n}]}
";
    gives(
        source,
        &[
            (
                &[1, 0, 0, 0, 7],
                Some(r#"{"a":{"n":1,"s":"00"},"x":7,"at":2,"over":false}"#),
            ),
            (
                &[3, 0, 0, 0, 7],
                Some(r#"{"a":{"n":3,"s":"000000"},"y":7,"at":4,"over":true}"#),
            ),
            (
                &[0, 0, 0, 0, 7],
                Some(r#"{"a":{"n":0,"s":""},"at":1,"over":false}"#),
            ),
        ],
    );
}

/// The data and the computed instances it is without, as every engine says.
#[track_caller]
fn told(source: &str, input: &[u8]) -> (String, Vec<String>) {
    let library = Library::alone(import(source).unwrap());
    let mut data = Engine::ALL.iter().map(|&engine| {
        let parser = Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}"));
        let found = parser.data(input).unwrap().expect("a match");
        let without = found.uncomputed.iter().map(ToString::to_string);
        (found.json, without.collect::<Vec<_>>())
    });
    let first = data.next().expect("an engine");
    assert!(data.all(|other| other == first), "{source}");
    first
}

const WHEN: &str = "that depends on when it is asked";

#[test]
fn where_the_stream_of_what_holds_a_structure_stands_is_known_once_all_is_read() {
    // Nothing asks for `up` while the file is read: the file stands where
    // its own sequence ended.
    let source = |more: &str| {
        format!(
            "
meta: {{id: t}}
seq:
  - {{id: a, type: part, size: 2}}
  - {{id: z, type: u1}}{more}
types:
  part:
    seq: [{{id: n, type: u1}}]
    instances:
      up: {{value: _parent._io.pos * 10 + _root._io.pos}}
      own: {{value: _io.pos}}
"
        )
    };
    let all = (
        r#"{"a":{"n":1,"up":33,"own":1},"z":7}"#.to_string(),
        Vec::new(),
    );
    assert_eq!(told(&source(""), &[1, 0, 7, 6]), all);
    // A field asks for it before the last one is read: it is not known.
    let asked = source("\n  - {id: y, type: u1, if: 'z == 8 and a.up == 22'}");
    let input = [1, 0, 7, 6];
    let library = Library::alone(import(&asked).unwrap());
    match Parser::new(&library, Engine::Reference) {
        Ok(parser) => {
            let found = parser.data(&input).unwrap().expect("a match");
            assert!(!found.json.contains("up"), "{}", found.json);
            let why = found.uncomputed.iter().map(ToString::to_string);
            assert!(
                why.clone().any(|why| why.contains(WHEN)),
                "{:?}",
                found.uncomputed
            );
        }
        Err(error) => assert!(error.to_string().contains("t/y"), "{error}"),
    }
}

#[test]
fn the_end_of_a_sequence_is_that_of_the_last_thing_that_was_read() {
    // What comes after `last` reads nothing: structures with nothing in
    // them, an array of them, one of no element, a field that is not there.
    let source = |last: &str| {
        // No structure may stand after bits that are left, even empty.
        let empties = match last.contains("b12") {
            true => "",
            false => {
                "- {id: e, type: empty}\n      - {id: es, type: empty, repeat: expr, repeat-expr: 2}"
            }
        };
        format!(
            "
meta: {{id: t, encoding: ASCII}}
seq:
  - {{id: a, type: part, size: 3}}
instances:
  pos: {{value: a._io.pos}}
  eof: {{value: a._io.eof}}
types:
  part:
    seq:
      - {{id: n, type: u1}}
      - {last}
      {empties}
      - {{id: zero, type: u1, repeat: expr, repeat-expr: n - n}}
      - {{id: not_there, type: u1, if: n == 100}}
  empty: {{}}
  one: {{seq: [{{id: x, type: u1}}, {{id: y, type: u1, if: x == 5}}]}}
  held: {{seq: [{{id: one, type: one, repeat: eos}}]}}
"
        )
    };
    let ends = |last: &str, input: &[u8]| {
        let data = agreed(&source(last), input).expect("a match");
        data.split_once(r#""pos":"#).expect("a place").1.to_string()
    };
    for (last, input, expected) in [
        ("{id: l, type: u1}", [1, 2, 3], r#"2,"eof":false}"#),
        ("{id: l, type: u2be}", [1, 2, 3], r#"3,"eof":true}"#),
        // Bits of the last byte are left: the stream is not at its end.
        ("{id: l, type: b12}", [1, 2, 3], r#"3,"eof":false}"#),
        ("{id: l, type: b16}", [1, 2, 3], r#"3,"eof":true}"#),
        // Bytes that are not there still leave a byte whole.
        ("{id: l, type: one}", [1, 2, 3], r#"2,"eof":false}"#),
        ("{id: l, type: one}", [1, 5, 3], r#"3,"eof":true}"#),
        (
            "{id: l, type: one, repeat: expr, repeat-expr: 2}",
            [1, 2, 3],
            r#"3,"eof":true}"#,
        ),
        ("{id: l, type: held}", [1, 5, 3], r#"3,"eof":true}"#),
        // A terminator is passed, and not where it is left in place.
        ("{id: l, type: strz}", [1, 65, 0], r#"3,"eof":true}"#),
        ("{id: l, type: strz}", [1, 0, 0], r#"2,"eof":false}"#),
        (
            "{id: l, terminator: 0, consume: false}",
            [1, 65, 0],
            r#"2,"eof":false}"#,
        ),
        ("{id: l, type: one, size: 2}", [1, 2, 3], r#"3,"eof":true}"#),
        (
            "{id: l, size: 1, process: xor(1)}",
            [1, 2, 3],
            r#"2,"eof":false}"#,
        ),
        (
            "{id: l, type: u1, if: n == 7}",
            [1, 2, 3],
            r#"1,"eof":false}"#,
        ),
    ] {
        assert_eq!(ends(last, &input), expected, "{last} on {input:?}");
    }
}

#[test]
fn an_element_of_an_array_has_the_stream_it_was_read_in() {
    let source = "
meta: {id: t}
seq:
  - {id: a, type: part, size: 3, repeat: eos}
instances:
  first: {value: 'a[0]._io.pos'}
  last: {value: a.last._io.pos}
  over: {value: 'a[1]._io.eof and not a[0]._io.eof'}
types:
  part: {seq: [{id: n, type: u1}, {id: s, size: n}]}
";
    let expected = concat!(
        r#"{"a":[{"n":0,"s":""},{"n":2,"s":"0506"}],"#,
        r#""first":1,"last":3,"over":true}"#
    );
    gives(source, &[(&[0, 3, 4, 2, 5, 6], Some(expected))]);
}

#[test]
fn a_stream_that_was_decoded_stands_where_its_sequence_ended_in_what_was_decoded() {
    let source = "
meta: {id: t}
seq:
  - {id: a, type: part, size: 3, process: xor(1)}
  - {id: x, type: u1}
instances:
  pos: {value: a._io.pos}
  eof: {value: a._io.eof}
types:
  part: {seq: [{id: n, type: u1}, {id: s, size: n}]}
";
    gives(
        source,
        &[
            (
                &[0, 8, 0, 7],
                Some(r#"{"a":{"n":1,"s":"09"},"x":7,"pos":2,"eof":false}"#),
            ),
            (
                &[3, 8, 0, 7],
                Some(r#"{"a":{"n":2,"s":"0901"},"x":7,"pos":3,"eof":true}"#),
            ),
        ],
    );
}

#[test]
fn a_structure_read_in_the_stream_of_another_leaves_it_where_it_stood() {
    // `b` is read in the stream of `a`, at a position: the stream is put
    // back where the sequence of `a` left it.
    let source = "
meta: {id: t}
seq:
  - {id: a, type: part, size: 4}
instances:
  b: {io: a._io, pos: 2, type: part}
  pos: {value: a._io.pos * 10 + b._io.pos}
types:
  part: {seq: [{id: n, type: u1}, {id: s, size: n}]}
";
    let data = concat!(
        r#"{"a":{"n":1,"s":"09"},"#,
        r#""b":{"n":1,"s":"05"},"pos":22}"#
    );
    gives(source, &[(&[1, 9, 1, 5], Some(data))]);
}

#[test]
fn a_case_may_name_the_value_switched_on() {
    let source = "
meta: {id: t}
seq:
  - {id: n, type: u1}
  - id: z
    type:
      switch-on: n + 1
      cases: {3: pa(_on), 4: 'pa(_on * 10)', _: 'pa(_on > 9 ? 0 : 1)'}
types:
  pa:
    params: [{id: p, type: u1}]
    seq: [{id: x, type: u1, if: p == 3 or p == 0}]
    instances: {v: {value: p}}
";
    gives(
        source,
        &[
            (&[2, 7], Some(r#"{"n":2,"z":{"x":7,"v":3}}"#)),
            (&[3, 7], Some(r#"{"n":3,"z":{"v":40}}"#)),
            (&[9, 7], Some(r#"{"n":9,"z":{"x":7,"v":0}}"#)),
            (&[8, 7], Some(r#"{"n":8,"z":{"v":1}}"#)),
        ],
    );
}

#[test]
fn a_size_counts_every_field_there_or_not() {
    // `cond` is 3 bytes whatever is there. The bits are 4, then 8 from the
    // next byte on, then 1: the third byte is begun.
    let source = "
meta: {id: t}
seq:
  - {id: a, type: cond}
  - {id: b, type: bits, size: 1 + 2}
  - {id: w, type: u1, if: a._sizeof == 3}
instances:
  s: {value: a._sizeof * 1000 + sizeof<bits> * 100 + bitsizeof<bits>}
types:
  cond:
    seq:
      - {id: n, type: u1, if: _sizeof == 4}
      - {id: x, type: u1, if: _root.a.of > 0}
      - {id: k, type: u1, if: k_size == 1}
    instances:
      of: {value: _parent._sizeof - 7}
      k_size: {value: k._sizeof}
  bits:
    seq: [{id: h, type: b4}, {id: m, size: 1}, {id: l, type: b1}]
";
    // `_parent._sizeof` is 3 + 3 + 1, so `of` is 0 and `x` is not there.
    let data = concat!(
        r#"{"a":{"k":1,"of":0,"k_size":1},"#,
        r#""b":{"h":15,"m":"02","l":true},"w":9,"s":3317}"#
    );
    gives(
        source,
        &[(&[1, 0xf0, 2, 0x80, 9], Some(data)), (&[1, 0xf0], None)],
    );
}

#[test]
fn an_element_after_fields_that_may_not_be_there_is_where_it_was_read() {
    // `_sizeof` counts `c`, and an element need not have it.
    let source = "
meta: {id: t}
seq:
  - {id: a, type: el, repeat: expr, repeat-expr: 3}
  - {id: w, type: u1, if: 'a[1].k == 7'}
types:
  el: {seq: [{id: n, type: u1}, {id: c, type: u1, if: n == 1}, {id: k, type: u1}]}
";
    let read = |last: &str| {
        let elements = r#"{"n":1,"c":5,"k":6},{"n":0,"k":7},{"n":1,"c":8,"k":9}"#;
        Some(format!(r#"{{"a":[{elements}]{last}}}"#))
    };
    let input = [1, 5, 6, 0, 7, 1, 8, 9, 42];
    assert_eq!(agreed(source, &input), read(r#","w":42"#));
    // The second element ends with another number.
    let input = [1, 5, 6, 0, 8, 1, 8, 9, 42];
    let other = read("").map(|data| data.replace(r#""k":7"#, r#""k":8"#));
    assert_eq!(agreed(source, &input), other);
}

#[test]
fn a_size_through_types_that_double_is_worked_out_once_for_each() {
    // Each type reads the next one twice: 2 to the 40 bytes, of 40 types.
    let next = |at: usize| match at {
        39 => "u1".to_string(),
        at => format!("c{}", at + 1),
    };
    let types = (0..40).map(|at| {
        let of = next(at);
        format!("  c{at}: {{seq: [{{id: x, type: {of}}}, {{id: y, type: {of}}}]}}\n")
    });
    let source = format!(
        "
meta: {{id: t}}
seq: [{{id: n, type: u1}}, {{id: w, type: u1, if: sizeof<c0> >> 38 == n}}]
instances: {{s: {{value: sizeof<c0>}}}}
types:
{}",
        types.collect::<String>()
    );
    let (done, found) = std::sync::mpsc::channel();
    std::thread::spawn(move || done.send(read(&source, &[4, 5])));
    let found = found.recv_timeout(std::time::Duration::from_secs(60));
    let data = r#"{"n":4,"w":5,"s":1099511627776}"#.to_string();
    assert_eq!(found, Ok(Ok(Some(data))));
}

/// Casts of fields of every sort, of a member and of a parameter: `u` is
/// read when those of `inner` hold, and `w` when `COND` does.
const CAST: &str = "
meta: {id: t, endian: le, encoding: ASCII}
seq:
  - {id: s, type: str, size: 3}
  - {id: b, size: 2}
  - {id: a, type: u1, repeat: expr, repeat-expr: 2}
  - {id: f, type: f4}
  - {id: c, type: 'inner(f.as<f8> + 1)'}
  - {id: ps, type: pair, repeat: expr, repeat-expr: 2}
  - {id: w, type: u1, if: COND}
types:
  pair: {seq: [{id: x, type: u1}]}
  inner:
    params: [{id: p, type: f8}]
    seq:
      - {id: t, type: str, size: 1}
      - {id: u, type: u1, if: _parent.s.as<str>.length == t.as<str>.length + 2 and p.as<f8> > 2}
";
const CASTS: &[u8] = b"abc\x01\x02\x03\x04\0\0\xc0\x3fz\x05\x06\x07\x08";

#[test]
fn a_cast_to_what_a_value_is_changes_nothing() {
    let data = |last: &str| {
        let start = r#"{"s":"abc","b":"0102","a":[3,4],"f":1.5,"c":{"t":"z","u":5},"#;
        Some(format!(r#"{start}"ps":[{{"x":6}},{{"x":7}}]{last}}}"#))
    };
    for (cond, holds) in [
        ("s.as<str>.length == 3", true),
        ("s.as<str> == 'abc'", true),
        ("s.as<str>.as<str> == 'abd'", false),
        ("b.as<bytes>.length == 2", true),
        ("b.as<bytes>[1] == 2", true),
        ("a.as<u1[]>.size == 2", true),
        ("a.as<u1[]>[1] == 4", true),
        ("a.as<u1[]>.max == 3", false),
        ("f.as<f8> == 1.5", true),
        ("f.as<f4> > 1.5", false),
        ("1.5.as<f8> == f", true),
        ("'abc'.as<str> == s", true),
        ("c.t.as<str> == 'z'", true),
        ("_root.s.as<str> == 'abc'", true),
        ("ps.as<pair[]>[1].x == 7", true),
        ("[1, 2].as<bytes> == b", true),
        ("[1, 2].as<bytes>.as<bytes>.length == 3", false),
    ] {
        let source = CAST.replace("COND", &format!("{cond:?}"));
        let last = if holds { r#","w":8"# } else { "" };
        assert_eq!(agreed(&source, CASTS), data(last), "{cond}");
    }
    // A cast to something else is not one of these: it says so.
    for (cond, construct) in [
        ("a.as<s1[]>.size == 2", "expr/cast to an array"),
        ("a.as<u2[]>.size == 2", "expr/cast to an array"),
        ("ps.as<inner[]>.size == 2", "expr/cast to an array"),
        ("a.as<bytes>.length == 2", "expr/cast to bytes"),
        ("b.as<str>.length == 2", "expr/cast to a string"),
        ("s.as<bytes>.length == 3", "expr/cast to bytes"),
        ("nope.as<str>.length == 3", "expr/cast to a string"),
    ] {
        let source = CAST.replace("COND", &format!("{cond:?}"));
        let why = read(&source, CASTS).expect_err(cond);
        assert!(why.contains(construct), "{cond}: {why}");
    }
}

#[test]
fn a_cast_is_of_the_first_type_as_it_is_read_there() {
    // The outermost `t` has a constant for `q`, and those inside it a
    // parameter of eight bytes.
    let source = "
meta: {id: t}
params: [{id: q, type: f8}]
seq:
  - {id: n, type: u1, if: q.as<f8> > 1}
  - {id: next, type: t(q - 1), if: q.as<f8> > 1}
  - {id: end, type: u1, if: n == 5}
";
    let library = Library::alone(import(source).unwrap());
    for engine in Engine::ALL {
        let given = [("q".to_string(), Value::Float(2.5))];
        let parser = Parser::with_params(&library, &given, engine);
        let parser = parser.unwrap_or_else(|error| panic!("{error}"));
        let data = parser.data(&[5, 6, 7]).unwrap().unwrap().json;
        let expected = r#"{"n":5,"next":{"n":6,"next":{}},"end":7}"#;
        assert_eq!(data, expected, "{engine:?}");
    }
}

#[test]
fn an_element_of_a_list_of_constants_is_a_constant() {
    let source = "
meta: {id: t}
seq: [{id: n, type: u1}, {id: w, type: u1, if: COND}]
instances: {v: {value: COND}}
";
    for (cond, holds) in [
        ("[[1, 2], [3]][0][1] == n", true),
        ("[[1, 2], [3]][1][0] == n", false),
        ("[[1, 2], [3]][0].size == n", true),
        ("[[[1], [2]], [[3]]][0][1][0] == n", true),
        ("['a', 'b'][1] == 'b'", true),
        ("[1.5, 2.5][1] > n", true),
        ("[true, false][1]", false),
    ] {
        let source = source.replace("COND", &format!("{cond:?}"));
        let data = match holds {
            true => r#"{"n":2,"w":3,"v":true}"#,
            false => r#"{"n":2,"v":false}"#,
        };
        assert_eq!(agreed(&source, &[2, 3]).as_deref(), Some(data), "{cond}");
    }
}
