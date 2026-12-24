//! An instance that another one asks for, where that other cannot be read:
//! it is there all the same, for it stands by itself. What each file holds
//! is what the compiler of Kaitai gives for it in Python, and both engines
//! find it.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

const ENGINES: [Engine; 2] = [Engine::Reference, Engine::Compiled];

/// `words` is asked for by what is read in `block` and in `sized`, which are
/// read first and may not be there. It has a place of its own.
const WORDS: &str = "meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: m, type: u1}
instances:
  block: {pos: 1, type: nodes, terminator: 0}
  sized: {pos: 1, type: nodes, size: n}
  words: {pos: 2, size: m, type: strings}
types:
  nodes:
    seq: [{id: at, type: u1}, {id: two, type: u1}]
    instances:
      name: {io: _root.words._io, pos: at, type: u1}
  strings: {seq: [{id: w, type: u1, repeat: eos}]}
";

/// What a file given in hexadecimal holds, and the name of each instance
/// that was left out of it.
fn read(engine: Engine, hex: &str) -> (String, Vec<String>) {
    let library = Library::alone(import(WORDS).unwrap());
    let parser = Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}"));
    let digits = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
    let input: Vec<u8> = (0..hex.len()).step_by(2).map(digits).collect();
    let data = parser.data(&input).unwrap().expect("a match");
    let name = |told: String| told.split(' ').next().unwrap().to_string();
    let mut left: Vec<String> = (data.left_out.iter())
        .map(|one| name(one.to_string()))
        .collect();
    left.sort();
    (data.json, left)
}

#[test]
fn an_instance_is_there_whatever_becomes_of_what_asks_for_it() {
    let cases = [
        // Both that ask are there.
        (
            "030101000708",
            concat!(
                r#"{"n":3,"m":1,"block":{"at":1,"two":1},"#,
                r#""sized":{"at":1,"two":1},"words":{"w":[1]}}"#
            ),
            &["block/name", "sized/name"][..],
        ),
        // One of them, or the other, or none.
        (
            "020101020708",
            r#"{"n":2,"m":1,"sized":{"at":1,"two":1},"words":{"w":[1]}}"#,
            &["block", "sized/name"],
        ),
        (
            "090101020008",
            r#"{"n":9,"m":1,"block":{"at":1,"two":1},"words":{"w":[1]}}"#,
            &["block/name", "sized"],
        ),
        (
            "09000102",
            r#"{"n":9,"m":0,"words":{"w":[]}}"#,
            &["block", "sized"],
        ),
        // It is left out by itself, and not with them.
        ("09090102", r#"{"n":9,"m":9}"#, &["block", "sized", "words"]),
    ];
    for (hex, wanted, without) in cases {
        for engine in ENGINES {
            let (found, left) = read(engine, hex);
            assert_eq!(found, wanted, "{engine:?} {hex}");
            assert_eq!(left, without, "{engine:?} {hex}");
        }
    }
}
