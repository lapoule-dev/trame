//! Expressions that Kaitai Struct has and that say more than a number from
//! a field, read by every engine: the compiled engine gives the data the
//! reference engine gives, and that data was worked out by hand from the
//! bytes.

use trame_cli::{Engine, Parser};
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
