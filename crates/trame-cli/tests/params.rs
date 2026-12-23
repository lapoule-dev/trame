//! Values given to the parameters of the first type of a description, by
//! whoever makes a parser of it, with every engine.

use trame_cli::{Engine, Error, Misfit, Parser, Unfit, Value};
use trame_core::model::Library;
use trame_ksy::import::import;

/// A description that takes a value of every sort.
const SORTS: &str = "
meta:
  id: t
  endian: be
  encoding: UTF-8
params:
  - id: len
    type: u1
  - id: more
    type: bool
  - id: kind
    type: u1
    enum: kind
  - id: word
    type: str
  - id: magic
    type: bytes
  - id: ratio
    type: f4
seq:
  - id: magic_read
    size: 2
    valid: magic
  - id: body
    size: len
  - id: only
    type: u1
    if: more
  - id: by_kind
    type:
      switch-on: kind
      cases:
        kind::short: u1
        kind::long: u2
  - id: named
    type: str
    size: 3
  - id: is_word
    type: u1
    if: named == word
  - id: float
    type: f4
    valid: ratio
  - id: next
    type: part
types:
  part:
    seq:
      - id: x
        size: _root.len
enums:
  kind:
    1: short
    2: long
";

const INPUT: &[u8] = b"\xca\xfeabc\x07\x01\x02a=b\x08\x3d\xcc\xcc\xcdxyz";

const DATA: &str = concat!(
    r#"{"magic_read":"cafe","body":"616263","only":7,"by_kind":258,"named":"a=b","is_word":8,"#,
    r#""float":0.1,"next":{"x":"78797a"}}"#
);

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    }
}

fn named(name: &str, value: impl Into<Value>) -> (String, Value) {
    (name.to_string(), value.into())
}

/// The data that every engine finds in these bytes with these values:
/// nothing when they do not match.
fn agreed(library: &Library, params: &[(String, Value)], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = Engine::ALL.map(|engine| {
        let parser = Parser::with_params(library, params, engine);
        let parser = parser.unwrap_or_else(|error| panic!("{error}"));
        parser.parse(input).unwrap().map(|(_, data)| data)
    });
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first
}

#[test]
fn every_engine_reads_with_the_values_that_are_given() {
    let library = library(SORTS);
    let typed = [
        named("ratio", Value::Float(0.1)),
        named("magic", Value::Bytes(vec![0xca, 0xfe])),
        named("word", Value::Text("a=b".into())),
        named("kind", Value::Int(2)),
        named("more", Value::Bool(true)),
        named("len", Value::Int(3)),
    ];
    assert_eq!(agreed(&library, &typed, INPUT).as_deref(), Some(DATA));
    let text = [
        named("len", "3"),
        named("more", "true"),
        named("kind", "long"),
        named("word", "a=b"),
        named("magic", "cafe"),
        named("ratio", "0.1"),
    ];
    assert_eq!(agreed(&library, &text, INPUT).as_deref(), Some(DATA));
    // Each value matters: with another, other data or no match.
    for (at, other) in ["2", "false", "short", "abc", "caff", "0.2"]
        .iter()
        .enumerate()
    {
        let mut params = text.clone();
        params[at].1 = Value::from(*other);
        assert_ne!(
            agreed(&library, &params, INPUT).as_deref(),
            Some(DATA),
            "{at}"
        );
    }
}

#[test]
fn a_parser_without_its_values_is_an_error_that_names_them() {
    let library = library(SORTS);
    for engine in Engine::ALL {
        for made in [
            Parser::new(&library, engine),
            Parser::with_params(&library, &[], engine),
        ] {
            let Err(error) = made else {
                panic!("a parser without values");
            };
            assert_eq!(
                error.to_string(),
                "\
the parameters of t:
  len: no value is given, it takes a number from 0 to 255 (u1)
  more: no value is given, it takes true or false (bool)
  kind: no value is given, it takes a name of kind or a number from 0 to 255 (u1)
  word: no value is given, it takes a string (str)
  magic: no value is given, it takes bytes in hexadecimal (bytes)
  ratio: no value is given, it takes a number (f4)"
            );
        }
    }
    // The library says it in types too.
    let plain = self::library("meta:\n  id: t\nseq:\n  - id: a\n    type: u1\n");
    assert!(Parser::new(&plain, Engine::Compiled).is_ok());
    let made = Parser::with_params(&plain, &[named("a", "1")], Engine::Compiled);
    let Err(Error::Params { ty, unfit }) = made else {
        panic!("a parser with a value for nothing");
    };
    assert_eq!(ty, "t");
    let unknown = Unfit {
        param: "a".into(),
        why: Misfit::Unknown,
    };
    assert_eq!(unfit, [unknown]);
}

#[test]
fn a_first_type_read_again_is_the_same_for_every_engine() {
    let library = library(
        "
meta:
  id: t
params:
  - id: n
    type: u1
seq:
  - id: body
    size: n
  - id: next
    type: t(n - 1)
    if: n > 1
  - id: end
    size: _root.n
",
    );
    let read = |n: &str, input: &[u8]| agreed(&library, &[named("n", n)], input);
    assert_eq!(
        read("2", b"abcABCD").as_deref(),
        Some(r#"{"body":"6162","next":{"body":"63","end":"4142"},"end":"4344"}"#)
    );
    assert_eq!(read("2", b"abcABC"), None);
    assert_eq!(
        read("1", b"aA").as_deref(),
        Some(r#"{"body":"61","end":"41"}"#)
    );
}
