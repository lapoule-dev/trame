//! Expressions that Kaitai Struct has and that say more than a number from
//! a field, read by every engine: the compiled engine gives the data the
//! reference engine gives, and that data was worked out by hand from the
//! bytes.

use std::collections::BTreeSet;

use trame_cli::{Engine, Parser, Value};
use trame_core::lower::lower;
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_testing::tag;
use trame_testing::threads::in_time;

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
        // Numbers that are found at once.
        (
            "{id: l, type: u1, repeat: expr, repeat-expr: 2}",
            [1, 2, 3],
            r#"3,"eof":true}"#,
        ),
        (
            "{id: l, type: u2be, repeat: expr, repeat-expr: 0}",
            [1, 2, 3],
            r#"1,"eof":false}"#,
        ),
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
    // `cond` is 3 bytes whatever is there. The bits are 4, 8 and 1: the
    // second byte is begun, though reading them takes three.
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
        r#""b":{"h":15,"m":"02","l":true},"w":9,"s":3213}"#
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

/// An element that is read again is found by the bytes that those before it
/// take, when each takes as many.
#[test]
fn an_element_is_found_after_elements_of_any_length() {
    let of = |rec: &str, item: &str| {
        format!(
            "
meta: {{id: t, bit-endian: be}}
seq:
  - {{id: all, type: rec, repeat: expr, repeat-expr: 3}}
  - {{id: z, type: u1, if: '{item}'}}
types:
  one: {{params: [{{id: k, type: u1}}], seq: [{{id: x, type: u1}}]}}
  rec: {rec}
"
        )
    };
    let read = |rec: &str, item: &str, input: &[u8]| {
        let data = agreed(&of(rec, item), input).unwrap();
        data.contains(r#""z":77"#)
    };
    // A field that is not always there.
    let rec = "{seq: [{id: a, type: u1}, {id: f, type: u1, if: a == 1}]}";
    let input = [1, 9, 2, 1, 8, 77];
    assert!(read(rec, "all[2].a == 1", &input));
    assert!(read(rec, "all[2].f == 8", &input));
    // One that takes nothing, and ends the byte that is begun where it is:
    // two bytes in the first element, and three in the others.
    let rec = "{seq: [{id: a, type: b4}, {id: f, size: 0, if: a == 1}, \
               {id: b, type: b4}, {id: c, type: u1}]}";
    let input = [0x23, 5, 0x10, 0x40, 6, 0x10, 0x50, 7, 77];
    assert!(read(rec, "all[2].b == 5", &input));
    assert!(read(rec, "all[2].c == 7", &input));
    // An instance with no position, between two fields.
    let rec = "{seq: [{id: a, type: u1}, {id: f, type: one(w)}], \
               instances: {w: {type: u1}}}";
    let input = [1, 2, 3, 4, 5, 6, 7, 8, 9, 77];
    assert!(read(rec, "all[2].a == 7", &input));
    assert!(read(rec, "all[2].f.x == 9", &input));
    assert!(read(rec, "sizeof<rec> == 2", &input));
}

#[test]
fn a_size_is_worked_out_through_so_many_types_and_no_more() {
    // `c0` is sixty types, and `both` reads it through `count` more once
    // it was found alone: sixty four are the most.
    let of = |count: usize| {
        let mut source = String::from(
            "
meta: {id: t}
seq: [{id: w, type: u1, if: sizeof<both> == 2}]
types:
  both: {seq: [{id: a, type: c0}, {id: b, type: d0}]}
",
        );
        for one in 0..60 {
            let next = match one {
                59 => "u1".to_string(),
                one => format!("c{}", one + 1),
            };
            source += &format!("  c{one}: {{seq: [{{id: x, type: {next}}}]}}\n");
        }
        for one in 0..count {
            let next = match one + 1 == count {
                true => "c0".to_string(),
                false => format!("d{}", one + 1),
            };
            source += &format!("  d{one}: {{seq: [{{id: x, type: {next}}}]}}\n");
        }
        read(&source, &[7])
    };
    assert_eq!(of(3), Ok(Some(r#"{"w":7}"#.to_string())));
    let refused = of(4).unwrap_err();
    assert!(
        refused.contains("sizeof of what has no fixed size"),
        "{refused}"
    );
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
    let found = in_time(move || read(&source, &[4, 5]));
    let data = r#"{"n":4,"w":5,"s":1099511627776}"#.to_string();
    assert_eq!(found, Ok(Some(data)));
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
        ("a.as<s1[]>.size == 2", true),
        ("a.as<u2[]>[1] == 4", true),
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
        ("[].as<bytes>.length == 0", true),
    ] {
        let source = CAST.replace("COND", &format!("{cond:?}"));
        let last = if holds { r#","w":8"# } else { "" };
        assert_eq!(agreed(&source, CASTS), data(last), "{cond}");
    }
    // A cast to something else is not one of these: it says so.
    for (cond, construct) in [
        ("a.as<s1[]>.max == 2", "expr/cast to an array"),
        ("a.as<u2[]>.min == 2", "expr/cast to an array"),
        (
            "ps.as<inner[]>[0].u == 2",
            "expr/cast to a type that is never read there",
        ),
        ("a.as<bytes>.length == 2", "expr/cast to bytes"),
        ("b.as<str>.length == 2", "expr/cast to a string"),
        ("s.as<bytes>.length == 3", "expr/cast to bytes"),
        ("c.u.as<u1[]>.size == 1", "expr/cast to an array"),
    ] {
        let source = CAST.replace("COND", &format!("{cond:?}"));
        let why = read(&source, CASTS).expect_err(cond);
        assert!(why.contains(construct), "{cond}: {why}");
    }
}

/// What a plan is, or why there is none, is the same with a cast of a
/// parameter that changes nothing as with none.
#[test]
fn a_cast_of_a_parameter_is_taken_out_when_it_changes_nothing() {
    let of = |cond: &str| {
        let source = format!(
            "
meta: {{id: t, endian: le}}
seq: [{{id: a, type: 'part(\"ab\", [1, 2], [3, 4], 1.5, 2)'}}]
types:
  part:
    params:
      - {{id: s, type: str}}
      - {{id: l, type: 'u1[]'}}
      - {{id: raw}}
      - {{id: d, type: f8}}
      - {{id: n, type: u1, enum: e}}
    seq: [{{id: w, type: u1, if: {cond:?}}}]
enums: {{e: {{2: two}}}}
"
        );
        match lower(&Library::alone(import(&source).unwrap())) {
            Ok(lowered) => format!("{:?}", lowered.plan),
            Err(refused) => format!("{refused:?}"),
        }
    };
    for (cast, plain, same) in [
        ("s.as<str> == 'ab'", "s == 'ab'", true),
        ("s.as<bytes> == 'ab'", "s == 'ab'", false),
        ("l.as<u1[]>.size == 2", "l.size == 2", true),
        ("l.as<u2[]>.size == 2", "l.size == 2", true),
        ("l.as<u2[]>.max == 2", "l.max == 2", false),
        ("raw.as<bytes>.length == 2", "raw.length == 2", true),
        ("raw.as<str>.length == 2", "raw.length == 2", false),
        ("raw.as<bytes[]>.length == 2", "raw.length == 2", false),
        ("d.as<f8> > 1", "d > 1", true),
        ("d.as<f4> > 1", "d > 1", false),
        ("n.as<bytes> == e::two", "n == e::two", false),
    ] {
        assert_eq!(of(cast) == of(plain), same, "{cast}");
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
    // A list whose items are not of one sort has a fault, and no parser is
    // made of it.
    for cond in ["[[2], ['a']][0][0] == n", "[[2], 3][0][0] == n"] {
        let source = source.replace("COND", &format!("{cond:?}"));
        let why = read(&source, &[2, 3]).unwrap_err();
        assert!(why.contains("a value is of one kind"), "{cond}: {why}");
    }
}

#[test]
fn an_instance_with_no_position_is_read_after_the_sequence() {
    let source = "
meta: {id: t, endian: be}
seq:
  - {id: n, type: u1}
  - {id: part, type: part, size: 4}
instances:
  far: {pos: 0, size: 1}
  w: {type: u2}
types:
  part:
    seq: [{id: a, type: u1}]
    instances:
      w: {type: u1, if: a == 7}
      v: {value: w + a}
";
    let input = [9, 7, 5, 6, 8, 1, 2, 3];
    let data = r#"{"n":9,"part":{"a":7,"w":5,"v":12},"far":"09","w":258}"#;
    assert_eq!(agreed(source, &input).as_deref(), Some(data));
    // What is read of `part` ends elsewhere, and the sequence of the first
    // type does not.
    let input = [9, 6, 5, 6, 8, 1, 2, 3];
    let found = agreed(source, &input).unwrap();
    assert!(found.contains(r#""part":{"a":6"#), "{found}");
    assert!(found.ends_with(r#""w":258}"#), "{found}");
    // The file does without it where it cannot be read.
    let input = [9, 7, 5, 6, 8, 1];
    let data = r#"{"n":9,"part":{"a":7,"w":5,"v":12},"far":"09"}"#;
    assert_eq!(agreed(source, &input).as_deref(), Some(data));
}

#[test]
fn an_instance_with_no_position_may_say_where_another_is() {
    // `w` is read after `n`, before the stream goes to where it says.
    let source = "
meta: {id: t}
seq: [{id: n, type: u1}]
instances:
  far: {pos: w, type: u1, if: w > 1}
  w: {type: u1}
";
    gives(
        source,
        &[
            (&[9, 3, 0, 7], Some(r#"{"n":9,"far":7,"w":3}"#)),
            (&[9, 1, 0, 7], Some(r#"{"n":9,"w":1}"#)),
        ],
    );
    // Its size is asked for once the stream is there.
    let there = source.replace("{pos: w, type: u1, if: w > 1}", "{pos: 2, size: w}");
    let left = read(&there, &[9, 1, 0, 7]).unwrap();
    assert_eq!(left.as_deref(), Some(r#"{"n":9}"#));
    // A type around it asks for it once it is read.
    let source = "
meta: {id: t}
seq:
  - {id: a, type: part, size: 3}
  - {id: s, size: a.w}
types:
  part: {seq: [{id: n, type: u1}], instances: {w: {type: u1}}}
";
    let data = r#"{"a":{"n":1,"w":2},"s":"0506"}"#;
    assert_eq!(agreed(source, &[1, 2, 3, 5, 6]).as_deref(), Some(data));
}

#[test]
fn instances_with_no_position_follow_one_another() {
    let source = "
meta: {id: t}
seq: [{id: n, type: u1}]
instances:
  one: {size: 2}
  far: {pos: 0, size: 3}
  two: {type: u1, if: n > 3}
  three: {type: rec, repeat: expr, repeat-expr: 2}
  sum: {value: 'two + three[1].x'}
types:
  rec: {seq: [{id: x, type: u1}]}
";
    let input = [4, 1, 2, 3, 5, 6, 7];
    let data = concat!(
        r#"{"n":4,"one":"0102","far":"040102","two":3,"#,
        r#""three":[{"x":5},{"x":6}],"sum":9}"#
    );
    assert_eq!(agreed(source, &input).as_deref(), Some(data));
    // One that is not there takes nothing.
    let input = [3, 1, 2, 5, 6, 7];
    let found = agreed(source, &input).unwrap();
    let start = r#"{"n":3,"one":"0102","far":"030102","three":[{"x":5},{"x":6}]"#;
    assert!(found.starts_with(start), "{found}");
    // Neither does the first of them.
    let first = source.replace("size: 2}", "size: 2, if: n > 3}");
    let start = r#"{"n":3,"far":"030102","three":[{"x":1},{"x":2}]"#;
    let found = agreed(&first, &input).unwrap();
    assert!(found.starts_with(start), "{found}");
    // Where the first cannot be read, nothing says where the others are:
    // the third would fit where the first starts.
    let source = source.replace("size: 2}", "size: 4}");
    let data = r#"{"n":3,"far":"030102"}"#;
    assert_eq!(agreed(&source, &[3, 1, 2, 3]).as_deref(), Some(data));
    // Of the first it is said that its bytes are not there, and of the
    // others that nothing says where they are.
    let library = Library::alone(import(&source).unwrap());
    for engine in Engine::ALL {
        let parser = Parser::new(&library, engine).unwrap();
        let left = parser.data(&[3, 1, 2, 3]).unwrap().unwrap().left_out;
        let left: Vec<String> = left.iter().map(|one| one.to_string()).collect();
        let [one, three] = &left[..] else {
            panic!("{engine:?}: {left:?}");
        };
        assert!(
            one.contains("the bytes at its position do not match"),
            "{one}"
        );
        assert!(
            three.contains("its position cannot be worked out"),
            "{three}"
        );
    }
}

#[test]
fn a_field_that_asks_for_an_instance_with_no_position_starts_after_it() {
    let source = "
meta: {id: t}
seq:
  - {id: n, type: u1}
  - KEYS
  - {id: z, type: u1}
instances:
  w: {type: u1}
  v: {value: w + 1}
types:
  part:
    params: [{id: k, type: u1}]
    seq: [{id: x, type: u1, if: k == 2}]
";
    let read = |keys: &str, input: &[u8]| agreed(&source.replace("KEYS", keys), input);
    for (keys, field) in [
        ("{id: f, type: u1, if: w == 2}", r#""f":3"#),
        ("{id: f, type: u1, if: w == 2 and n == 9}", r#""f":3"#),
        (
            "{id: f, type: u1, if: 'v == 3 ? true : n == 1'}",
            r#""f":3"#,
        ),
        (
            "{id: f, type: u1, repeat: expr, repeat-expr: w - 1}",
            r#""f":[3]"#,
        ),
        ("{id: f, size: w - 1}", r#""f":"03""#),
        ("{id: f, type: {switch-on: w, cases: {2: u1}}}", r#""f":3"#),
        ("{id: f, type: part(w)}", r#""f":{"x":3}"#),
        // A field before it says what it needs, and the next has it.
        ("{id: f, type: u1, if: w == 2, valid: w + 1}", r#""f":3"#),
    ] {
        let data = format!(r#"{{"n":9,{field},"z":4,"w":2,"v":3}}"#);
        assert_eq!(read(keys, &[9, 2, 3, 4]), Some(data), "{keys}");
    }
    // It is read whether the field that asks is there or not.
    let keys = "{id: f, type: u1, if: w == 3}";
    let data = r#"{"n":9,"z":3,"w":2,"v":3}"#;
    assert_eq!(read(keys, &[9, 2, 3]).as_deref(), Some(data));
    // It must be there: the file does not match without it.
    assert_eq!(read(keys, &[9]), None);
}

/// Why an instance with no position is not read, where it is not known
/// where Kaitai would read it.
#[test]
fn an_instance_with_no_position_is_refused_where_its_place_is_not_known() {
    let of = |body: &str| {
        let source = format!("\nmeta: {{id: t, bit-endian: be}}\n{body}");
        let library = Library::alone(import(&source).unwrap());
        let refused = match lower(&library) {
            Ok(lowered) => lowered.why_unread.concat(),
            Err(refused) => refused,
        };
        let refused: BTreeSet<String> = refused.iter().map(|one| one.to_string()).collect();
        refused.into_iter().collect::<Vec<_>>().join("; ")
    };
    let said = |rest: &str| format!("instance/with no position{rest}");
    let shared = said(", in a stream that is not that of its structure");
    let beside = said(", beside another in what is read of its stream");
    let in_a_byte = said(", before or after part of a byte");
    let elsewhere = said(", asked for where its stream may be elsewhere");
    let perhaps = said(", asked for by a field that may not ask");
    let whose = said(", beside an expression that asks where a stream is");
    let moved = "expr/where a stream stands after an instance with no position";
    let several = said(", one of several and asked for by an expression");
    for (body, expected) in [
        // It is known: nothing is refused.
        (
            "seq: [{id: n, type: u1}]\ninstances: {w: {type: u1}}",
            String::new(),
        ),
        // The structure is the last read of the stream of the first type,
        // or something follows it there.
        (
            "seq: [{id: a, type: s}]\ntypes: {s: {instances: {w: {type: u1}}}}",
            String::new(),
        ),
        (
            "seq: [{id: a, type: s}, {id: n, type: u1}]\n\
             types: {s: {instances: {w: {type: u1}}}}",
            format!("t::s/w: {shared}"),
        ),
        (
            "seq: [{id: a, type: s, repeat: expr, repeat-expr: 1}]\n\
             types: {s: {instances: {w: {type: u1}}}}",
            format!("t::s/w: {shared}"),
        ),
        // The instances of what a type holds are read before its own, which
        // start where the last of them ends.
        (
            "seq: [{id: a, type: s}]\ninstances: {w: {type: u1}}\n\
             types: {s: {instances: {x: {type: u1}}}}",
            String::new(),
        ),
        // The file says whether there is one.
        (
            "seq: [{id: n, type: u1}, {id: a, type: s, if: n == 1}]\n\
             instances: {w: {type: u1}}\ntypes: {s: {instances: {x: {type: u1}}}}",
            format!("t/w: {beside}"),
        ),
        // The file says where one of them is read.
        (
            "seq: [{id: n, type: u1}, {id: z, type: u1, if: n == 1 and w == 2}, \
             {id: a, type: s}]\ninstances: {w: {type: u1}}\n\
             types: {s: {instances: {x: {type: u1}}}}",
            format!("t/w: {perhaps}"),
        ),
        (
            "seq: [{id: a, type: {switch-on: 1, cases: {1: r}}}, {id: b, type: s}]\n\
             types: {s: {instances: {w: {type: u1}}}, r: {instances: {x: {type: u1}}}}",
            format!("t::r/x: {shared}; t::s/w: {beside}"),
        ),
        (
            "instances: {w: {type: u1}, a: {pos: 0, type: s}}\n\
             types: {s: {instances: {w: {type: u1}}}}",
            format!("t/w: {beside}; t::s/w: {shared}"),
        ),
        // What starts with bits after part of a byte.
        (
            "seq: [{id: n, type: b3}]\ninstances: {w: {type: b5}}",
            format!("t/w: {in_a_byte}"),
        ),
        (
            "seq: [{id: n, type: b3}]\ninstances: {w: {type: u1, if: n == 1}, x: {type: b3}}",
            format!("t/w: {in_a_byte}; t/x: {in_a_byte}"),
        ),
        (
            "seq: [{id: n, type: u1}]\ninstances: {w: {type: b3}, x: {type: b5}}",
            format!("t/w: {in_a_byte}; t/x: {in_a_byte}"),
        ),
        (
            "seq: [{id: n, type: b4}, {id: a, type: s}]\n\
             types: {s: {seq: [{id: k, type: b4}], instances: {w: {type: u1, if: k == 1}}}}",
            format!("t::s/w: {in_a_byte}"),
        ),
        (
            "seq: [{id: n, type: u1}]\ninstances: {x: {pos: 0, size: w}, w: {type: u1}}",
            format!("t/w: {elsewhere}"),
        ),
        (
            "seq: [{id: a, type: s}]\ninstances: {w: {type: u1}}\n\
             types: {s: {instances: {x: {pos: _parent.w, type: u1}}}}",
            format!("t/w: {elsewhere}"),
        ),
        // `x` asks for it while the stream is where `x` is, when it is read.
        (
            "seq: [{id: n, type: u1}]\n\
             instances: {x: {pos: 0, type: s, if: n > 1}, w: {type: u1}}\n\
             types: {s: {seq: [{id: k, type: u1, if: _parent.w == 5}]}}",
            format!("t/w: {elsewhere}"),
        ),
        (
            "seq: [{id: a, type: s, size: 2}]\ninstances: {w: {type: u1}}\n\
             types: {s: {instances: {x: {io: _parent._io, type: u1}}}}",
            format!("t/w: {elsewhere}; t::s/x: {}", said("")),
        ),
        // The run says whether a field asks for it, where the structure has
        // its stream for itself by the end.
        (
            "seq: [{id: n, type: u1}, {id: f, type: u1, if: n == 1 and w == 1}]\n\
             instances: {w: {type: u1}}",
            String::new(),
        ),
        (
            "seq: [{id: n, type: u1}, {id: f, type: u1, if: 'n == 1 ? w == 1 : false'}]\n\
             instances: {w: {type: u1}}",
            String::new(),
        ),
        (
            "seq: [{id: n, type: u1}, {id: f, size: w, if: n == 1}]\n\
             instances: {w: {type: u1}}",
            String::new(),
        ),
        (
            "seq: [{id: a, type: s}, {id: b, type: u1}]\n\
             types: {s: {seq: [{id: n, type: u1}, {id: f, type: u1, if: n == 1 and w == 1}], \
             instances: {w: {type: u1}}}}",
            format!("t::s/w: {perhaps}"),
        ),
        (
            "seq: [{id: n, type: u1, valid: w}]\ninstances: {w: {type: u1}}",
            format!("t/w: {perhaps}"),
        ),
        (
            "seq: [{id: n, type: u1, if: _io.pos == 0 and w == 1}]\n\
             instances: {w: {type: u1}}",
            String::new(),
        ),
        (
            "seq: [{id: n, type: u1, if: w == _io.pos}]\ninstances: {w: {type: u1}}",
            String::new(),
        ),
        (
            "seq: [{id: n, type: u1, if: w == y}]\n\
             instances: {w: {type: u1}, y: {value: _io.pos}}",
            format!("t/w: {whose}"),
        ),
        (
            "seq: [{id: n, type: u1, if: w == 1}]\ninstances: {w: {type: b3}}",
            format!("t/w: {in_a_byte}"),
        ),
        (
            "seq: [{id: n, type: b3}, {id: m, type: b5, if: w == 1}]\n\
             instances: {w: {type: u1}}",
            String::new(),
        ),
        (
            "seq: [{id: n, type: b3}, {id: m, type: b5, if: w == 1}]\n\
             instances: {w: {type: b8}}",
            format!("t/w: {in_a_byte}"),
        ),
        (
            "seq: [{id: n, type: u1, if: w == x}]\n\
             instances: {w: {type: b3}, x: {type: b3}}",
            format!("t/w: {in_a_byte}; t/x: {in_a_byte}"),
        ),
        // `x` is where `w` ended, but where `y` may have asked for `w`.
        (
            "seq: [{id: n, type: u1}]\n\
             instances: {w: {type: u1}, x: {pos: _io.pos, type: u1}}",
            String::new(),
        ),
        (
            "seq: [{id: n, type: u1}]\n\
             instances: {y: {pos: 0, type: u1, if: n == 2 and w == 2}, \
             x: {pos: _io.pos, type: u1}, w: {type: u1}}",
            format!("t/x: {moved}"),
        ),
        (
            "seq: [{id: a, type: s}]\ninstances: {x: {type: u1, pos: 0, if: _io.eof}}\n\
             types: {s: {instances: {w: {type: u1}}}}",
            format!("t/x: {moved}"),
        ),
        (
            "seq: [{id: a, type: s, size: 2}]\ninstances: {w: {type: u1}}\n\
             types: {s: {instances: {x: {pos: _parent._io.pos, type: u1}}}}",
            format!("t/w: {whose}"),
        ),
        // `y` asks for the second first, or may.
        (
            "seq: [{id: n, type: u1}]\n\
             instances: {y: {pos: x, type: u1}, w: {type: u1}, x: {type: u1}}",
            String::new(),
        ),
        (
            "seq: [{id: n, type: u1}]\n\
             instances: {y: {value: 'n == 2 ? x : 0'}, w: {type: u1}, x: {type: u1}}",
            format!("t/w: {several}; t/x: {several}"),
        ),
        // One is asked for, and the other perhaps.
        (
            "seq: [{id: n, type: u1, if: w == 1 or x == 1}]\n\
             instances: {w: {type: u1}, x: {type: u1}}",
            String::new(),
        ),
        (
            "seq: [{id: n, type: u1, if: w == 1 or x == 1}]\n\
             instances: {w: {type: u1}, x: {type: b3}}",
            format!("t/x: {perhaps}"),
        ),
    ] {
        assert_eq!(of(body), expected, "{body}");
    }
}

#[test]
fn where_a_stream_stands_is_not_told_beside_an_instance_that_moves_it() {
    let source = "
meta: {id: t}
seq: [{id: n, type: u1}, {id: a, type: part, size: 3}]
instances:
  w: {type: u1}
  pos: {value: _io.pos}
types:
  part: {seq: [{id: x, type: u1}], instances: {pos: {value: _io.pos}}}
";
    let data = agreed(source, &[1, 2, 3, 4, 5]).unwrap();
    let start = r#"{"n":1,"a":{"x":2,"pos":1},"w":5"#;
    assert!(
        data.starts_with(start) && !data.contains(r#""pos":4"#),
        "{data}"
    );
    // Neither is it from outside.
    let source = "
meta: {id: t}
seq: [{id: a, type: part, size: 3}]
instances: {pos: {value: a._io.pos}, eof: {value: a._io.eof}, size: {value: a._io.size}}
types: {part: {seq: [{id: x, type: u1}], instances: {w: {type: u1}}}}
";
    let data = agreed(source, &[1, 2, 3]).unwrap();
    assert_eq!(data, r#"{"a":{"x":1,"w":2},"size":3}"#);
}

#[test]
fn an_element_has_its_index_once_its_stream_was_looked_at() {
    // `x` asks where the stream of `a` stands before anything of `a` is
    // worked out: its last element is looked at first.
    let source = "
meta: {id: t}
seq: [{id: x, type: look}, {id: a, type: part, size: 3}]
types:
  look: {instances: {pos: {value: _root.a._io.pos}}}
  part: {seq: [{id: l, type: one(_index), repeat: eos}]}
  one:
    params: [{id: k, type: u1}]
    seq: [{id: y, type: u1}]
    instances: {v: {value: k}}
";
    let data = concat!(
        r#"{"x":{"pos":3},"a":{"l":[{"y":7,"v":0},{"y":8,"v":1},"#,
        r#"{"y":9,"v":2}]}}"#
    );
    assert_eq!(agreed(source, &[7, 8, 9]).as_deref(), Some(data));
}

#[test]
fn an_instance_with_no_position_may_say_the_order_of_bytes() {
    // The order is chosen first: `w` is the first byte, and `a` starts
    // after it.
    let source = "
meta: {id: t}
seq: [{id: i, type: r}, {id: z, type: u1}]
types:
  r:
    meta: {endian: {switch-on: w, cases: {1: le, 2: be}}}
    seq: [{id: a, type: u2, if: w == 1}]
    instances: {w: {type: u1}, x: {pos: 0, type: u2}}
";
    gives(
        source,
        &[
            (
                &[1, 1, 3, 6],
                Some(r#"{"i":{"a":769,"w":1,"x":257},"z":6}"#),
            ),
            (&[2, 1, 3, 6], Some(r#"{"i":{"w":2,"x":513},"z":1}"#)),
        ],
    );
    // Nothing else asks for it, or a field further.
    let alone = source.replace(", if: w == 1", "");
    let data = r#"{"i":{"a":259,"w":2,"x":513},"z":6}"#;
    assert_eq!(agreed(&alone, &[2, 1, 3, 6]).as_deref(), Some(data));
    let further = source.replace("[{id: a", "[{id: b, type: u1}, {id: a");
    let data = r#"{"i":{"b":1,"a":1539,"w":1,"x":257},"z":7}"#;
    assert_eq!(agreed(&further, &[1, 1, 3, 6, 7]).as_deref(), Some(data));
    // It may not ask: where the instance is read depends on the file.
    let perhaps = alone.replace("switch-on: w,", "switch-on: '_io.size == 4 ? w : 1',");
    let why = read(&perhaps, &[2, 1, 3, 6]).unwrap_err();
    assert!(
        why.contains("asked for by a field that may not ask"),
        "{why}"
    );
}

#[test]
fn an_instance_with_no_position_may_be_anything_that_is_read() {
    let source = "
meta: {id: t, endian: be, bit-endian: be, encoding: ASCII}
seq: [{id: n, type: u1}]
instances: {w: KEYS, x: {type: u1}}
types: {s: {seq: [{id: a, type: u1}]}}
enums: {e: {1: one}}
";
    let read = |keys: &str| agreed(&source.replace("KEYS", keys), &[2, 1, 4, 0, 5, 6]);
    for (keys, rest) in [
        (
            "{type: u1, enum: e}",
            r#""w":{"name":"one","value":1},"x":4"#,
        ),
        (
            "{type: {switch-on: n, cases: {1: u1, 2: u2}}}",
            r#""w":260,"x":0"#,
        ),
        // No case: nothing is read, and the next starts there.
        ("{type: {switch-on: n, cases: {1: u1}}}", r#""x":1"#),
        ("{size: 2, process: xor(1)}", r#""w":"0005","x":0"#),
        ("{terminator: 4}", r#""w":"01","x":0"#),
        ("{type: strz}", r#""w":"\u0001\u0004","x":5"#),
        ("{type: s, size: 3}", r#""w":{"a":1},"x":5"#),
        ("{type: s, repeat: until, repeat-until: _.a == 0}", {
            r#""w":[{"a":1},{"a":4},{"a":0}],"x":5"#
        }),
        ("{size-eos: true}", r#""w":"0104000506""#),
    ] {
        let data = format!(r#"{{"n":2,{rest}}}"#);
        assert_eq!(read(keys), Some(data), "{keys}");
    }
    // The last may end inside a byte.
    let bits = source.replace("w: KEYS, x: {type: u1}", "w: {type: b12}");
    let data = r#"{"n":2,"w":16}"#;
    assert_eq!(agreed(&bits, &[2, 1, 4]).as_deref(), Some(data));
}

#[test]
fn an_instance_read_between_two_fields_moves_what_follows() {
    let source = "
meta: {id: t}
seq:
  - {id: all, type: rec, repeat: expr, repeat-expr: 2}
  - {id: z, size: 'SIZE'}
types:
  rec:
    seq: [{id: a, type: u1}, {id: f, type: u1, if: w == 1}, {id: g, size: w}]
    instances: {w: {type: u1}}
";
    // The first takes four bytes, and the second two: neither is what
    // the sequence says.
    let input = [5, 1, 9, 8, 3, 0, 1, 1, 1, 1, 1];
    let all = r#""all":[{"a":5,"f":9,"g":"08","w":1},{"a":3,"g":"","w":0}]"#;
    for (size, z) in [
        ("all[1].a", "010101"),
        ("all[0].w", "01"),
        ("_io.pos - 4", "0101"),
    ] {
        let data = format!(r#"{{{all},"z":"{z}"}}"#);
        let found = agreed(&source.replace("SIZE", size), &input);
        assert_eq!(found, Some(data), "{size}");
    }
}

/// Types that each read the next, and each with such an instance: what is
/// looked at for all of them is counted, and has a bound.
#[tag(slow)]
#[test]
fn many_types_with_an_instance_that_has_no_position_end_on_the_bound() {
    let types = |count: usize| {
        let mut source =
            String::from("meta: {id: t}\nseq: [{id: a, type: p_0, size: 3}]\ntypes:\n");
        for one in 0..count {
            let next = (one + 1) % count;
            source += &format!(
                "  p_{one}:\n    seq:\n      - {{id: n, type: u1}}\n      \
                 - {{id: c, type: p_{next}, size: 1, if: n == 99}}\n    \
                 instances: {{w: {{type: u1}}}}\n"
            );
        }
        lower(&Library::alone(import(&source).unwrap())).unwrap()
    };
    assert_eq!(types(50).unread, Vec::<String>::new());
    let many = types(1500);
    assert!(!many.unread.is_empty());
    for why in many.why_unread.concat() {
        assert!(why.construct.contains("steps"), "{why}");
    }
}
