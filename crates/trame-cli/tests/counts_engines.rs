//! A repetition that is asked for fewer elements than none: it has none, as
//! in every language of Kaitai. What each file holds is what the compiler of
//! Kaitai gives for it in Python, and both engines find it.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

const ENGINES: [Engine; 2] = [Engine::Reference, Engine::Compiled];

/// A count that is read with a sign, one worked out from it, and the count of
/// what is read at a place.
const SIGNED: &str = "meta: {id: t, endian: le}
seq:
  - {id: n, type: s1}
  - {id: all, type: u1, repeat: expr, repeat-expr: n}
  - {id: less, type: pair, repeat: expr, repeat-expr: n - 3}
  - {id: after, size: all.size + less.size}
  - {id: rest, size-eos: true}
types:
  pair: {seq: [{id: a, type: u1}, {id: b, type: u1}]}
instances:
  far: {pos: 1, type: u1, repeat: expr, repeat-expr: n - 2}
  size: {value: all.size + far.size}
";

/// A number without a sign: `2^63` and more is more than there are bytes, and
/// what is less than zero is less than zero.
const UNSIGNED: &str = "meta: {id: t, endian: le}
seq:
  - {id: n, type: u8}
  - {id: all, type: u1, repeat: expr, repeat-expr: n - 5}
  - {id: rest, size-eos: true}
";

/// Elements that end inside a byte.
const BITS: &str = "meta: {id: t}
seq:
  - {id: n, type: s1}
  - {id: x, type: b3, repeat: expr, repeat-expr: n}
  - {id: y, type: b5}
  - {id: rest, size-eos: true}
";

/// What a file given in hexadecimal holds, or nothing when it is no match.
fn read(source: &str, engine: Engine, hex: &str) -> Option<String> {
    let library = Library::alone(import(source).unwrap());
    let parser = Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}"));
    let digits = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
    let input: Vec<u8> = (0..hex.len()).step_by(2).map(digits).collect();
    parser.parse(&input).unwrap().map(|(_, data)| data)
}

#[test]
fn fewer_elements_than_none_are_none() {
    let cases = [
        (
            SIGNED,
            "ff0102",
            Some(r#"{"n":-1,"all":[],"less":[],"after":"","rest":"0102","far":[],"size":0}"#),
        ),
        (
            SIGNED,
            "80",
            Some(r#"{"n":-128,"all":[],"less":[],"after":"","rest":"","far":[],"size":0}"#),
        ),
        (
            SIGNED,
            "01020304",
            Some(r#"{"n":1,"all":[2],"less":[],"after":"03","rest":"04","far":[],"size":1}"#),
        ),
        (
            SIGNED,
            "040102030405060708090a0b0c",
            Some(concat!(
                r#"{"n":4,"all":[1,2,3,4],"less":[{"a":5,"b":6}],"after":"0708090a0b","#,
                r#""rest":"0c","far":[1,2],"size":6}"#
            )),
        ),
        (
            UNSIGNED,
            "0300000000000000aabb",
            Some(r#"{"n":3,"all":[],"rest":"aabb"}"#),
        ),
        (
            UNSIGNED,
            "0600000000000000aabb",
            Some(r#"{"n":6,"all":[170],"rest":"bb"}"#),
        ),
        (UNSIGNED, "0600000000000080aabb", None),
        (
            BITS,
            "ffaabb",
            Some(r#"{"n":-1,"x":[],"y":21,"rest":"bb"}"#),
        ),
        (
            BITS,
            "01aabb",
            Some(r#"{"n":1,"x":[5],"y":10,"rest":"bb"}"#),
        ),
    ];
    for (source, hex, wanted) in cases {
        for engine in ENGINES {
            let found = read(source, engine, hex);
            assert_eq!(found.as_deref(), wanted, "{engine:?} {hex}\n{source}");
        }
    }
}
