//! An instance that another one asks for, where that other cannot be read:
//! it is there all the same, for it stands by itself. What each file holds
//! is what the compiler of Kaitai gives for it in Python, and every engine
//! finds it.

use trame_testing::agreement::{found, hex};
use trame_testing::engines::parsers;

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
    let parsers = parsers(WORDS);
    for (digits, wanted, without) in cases {
        let data = found(&parsers, &hex(digits)).expect("a match");
        assert_eq!(data.json, wanted, "{digits}");
        let left = data.left_out.iter().map(|one| one.to_string());
        let mut left: Vec<String> = left
            .map(|one| one.split(' ').next().unwrap().to_string())
            .collect();
        left.sort();
        assert_eq!(left, without, "{digits}");
    }
}
