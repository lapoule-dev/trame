//! Instances whose position is past the end of their stream: what reads
//! nothing is there, and whatever reads a byte is not. So it is in the
//! languages of Kaitai that go past the end of a stream, as Python,
//! JavaScript and Ruby do; Java does over a file, and not over bytes in
//! memory. What each file holds is what the compiler of Kaitai gives for it
//! in Python, and both engines find it.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

const ENGINES: [Engine; 2] = [Engine::Reference, Engine::Compiled];

/// Reads nothing, or what there is.
const NOTHING: &str = "meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: p, type: s1}
instances:
  none: {pos: p, size: 0}
  many: {pos: p, type: u1, repeat: expr, repeat-expr: n}
  all: {pos: p, type: u1, repeat: eos}
  rest: {pos: p, size-eos: true}
  name: {pos: p, size: 0, type: str, encoding: ASCII}
  within: {pos: p, size: 0, type: empty}
  open: {pos: p, type: empty}
  below: {pos: p, size-eos: true, type: place}
  term: {pos: p, type: strz, encoding: ASCII, eos-error: false}
  until: {pos: p, type: u1, repeat: until, repeat-until: true}
types:
  empty: {seq: []}
  place: {instances: {at: {value: _io.pos}, over: {value: _io.eof}, size: {value: _io.size}}}
";

/// The same in a stream of its own, of three bytes, between others; and one
/// that the sequence asks for.
const INSIDE: &str = "meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: a, size: 3, type: part, process: xor(1)}
  - {id: b, size: 3, type: part, process: xor(1)}
  - {id: c, size: b.rest.size + 1}
types:
  part:
    seq: [{id: x, type: u1}]
    instances:
      rest: {pos: x, size-eos: true}
      in_all: {io: _root._io, pos: _root.n, size: 0}
";

/// What a file given in hexadecimal holds, or nothing when it is no match,
/// and what was left out of it.
fn read(source: &str, engine: Engine, hex: &str) -> (Option<String>, Vec<String>) {
    let library = Library::alone(import(source).unwrap());
    let parser = Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}"));
    let digits = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
    let input: Vec<u8> = (0..hex.len()).step_by(2).map(digits).collect();
    let Some(data) = parser.data(&input).unwrap() else {
        return (None, Vec::new());
    };
    let left = data.left_out.iter();
    (Some(data.json), left.map(|one| one.to_string()).collect())
}

#[test]
fn nothing_is_read_past_the_end() {
    let nothing = concat!(
        r#""none":"","many":[],"all":[],"rest":"","name":"","within":{},"open":{},"#,
        r#""below":{"at":0,"over":true,"size":0},"term":""}"#
    );
    let cases = [
        // At the end, past it, and further than the last address of a
        // stream of any size.
        (NOTHING, "0002", Some(format!(r#"{{"n":0,"p":2,{nothing}"#))),
        (NOTHING, "0003", Some(format!(r#"{{"n":0,"p":3,{nothing}"#))),
        (
            NOTHING,
            "007f",
            Some(format!(r#"{{"n":0,"p":127,{nothing}"#)),
        ),
        // Before the start there is no place.
        (NOTHING, "00ff", Some(r#"{"n":0,"p":-1}"#.into())),
        (NOTHING, "0080", Some(r#"{"n":0,"p":-128}"#.into())),
        (
            INSIDE,
            "ff000203050607aabb",
            Some(
                concat!(
                    r#"{"n":255,"a":{"x":1,"rest":"0302","in_all":""},"#,
                    r#""b":{"x":4,"rest":"","in_all":""},"c":"aa"}"#
                )
                .into(),
            ),
        ),
        (
            INSIDE,
            "09ff0203030607aabbcc",
            Some(
                concat!(
                    r#"{"n":9,"a":{"x":254,"rest":"","in_all":""},"#,
                    r#""b":{"x":2,"rest":"06","in_all":""},"c":"aabb"}"#
                )
                .into(),
            ),
        ),
    ];
    for (source, hex, wanted) in cases {
        for engine in ENGINES {
            let (found, _) = read(source, engine, hex);
            assert_eq!(found, wanted, "{engine:?} {hex}\n{source}");
        }
    }
}

#[test]
fn what_reads_a_byte_past_the_end_is_told_as_it_was_asked_for() {
    for engine in ENGINES {
        for (hex, names) in [("0109", &["many", "until"][..]), ("0009", &["until"])] {
            let (_, left) = read(NOTHING, engine, hex);
            let told = |name| format!("{name} (t/{name}): its position is not in its stream");
            let wanted: Vec<String> = names.iter().map(told).collect();
            assert_eq!(left, wanted, "{engine:?} {hex}");
        }
    }
}
