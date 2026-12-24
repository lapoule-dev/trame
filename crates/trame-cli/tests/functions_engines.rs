//! What a description hands to a function that it does not define, and the
//! number that a string writes in a radix that is worked out: read by every
//! engine, each giving what the reference engine gives.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library {
        roots: vec![import(source).unwrap_or_else(|error| panic!("{error}\n{source}"))],
        imports: vec![Vec::new()],
    };
    Engine::ALL.map(|engine| {
        Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}\n{source}"))
    })
}

/// Whether these bytes match, which every engine says, with the same data.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.parse(input).unwrap());
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first.map(|(_, data)| data)
}

/// What reads `x` as a number in the radix `r` and compares it with `n`:
/// one parser for each way of writing the string and the radix.
fn in_radix(string: &str, radix: &str) -> [Parser; 3] {
    parsers(&format!(
        "
meta: {{id: t, endian: le, encoding: UTF-8}}
seq:
  - {{id: r, type: s1}}
  - {{id: n, type: s8}}
  - {{id: x, type: strz}}
  - {{id: below, type: below}}
instances:
  twice: {{value: x + ''}}
  more: {{value: r + 1}}
types:
  below:
    seq: [{{id: same, size: 0, if: '{string}.to_i({radix}) == _parent.n'}}]
"
    ))
}

/// The bytes of a number, and the radix that it is written in.
fn written(radix: i8, number: i64, text: &str) -> Vec<u8> {
    [
        &[radix as u8][..],
        &number.to_le_bytes(),
        text.as_bytes(),
        &[0],
    ]
    .concat()
}

/// A radix that is read says the number that the standard library says of
/// the same digits; any other radix than those it has is no match, and so is
/// a digit that it lacks.
#[test]
fn a_string_is_a_number_in_a_radix_that_is_read() {
    let texts = [
        "0",
        "1",
        "10",
        "-101",
        "+7",
        "12",
        "77",
        "9",
        "89a",
        "ff",
        "-Ff",
        "zZ",
        "G",
        "z",
        "",
        "-",
        "+-1",
        " 1",
        "1 ",
        "1_0",
        "0x1",
        "é",
        "/",
        ":",
        "@",
        "[",
        "`",
        "{",
        "999999999999",
        "-zz9",
    ];
    for (string, radix) in [
        ("_parent.x", "_parent.r"),
        ("_parent.twice", "_parent.r"),
        ("_parent.x", "_parent.more - 1"),
        ("(_parent.x + _parent.x.substring(0, 0))", "_parent.r"),
        (
            "_parent.x.reverse.reverse",
            "(_parent.r > 0 ? _parent.r : 0)",
        ),
    ] {
        let parsers = in_radix(string, radix);
        for radix in [-128, -10, -1, 0, 1, 2, 3, 8, 9, 10, 11, 16, 35, 36, 37, 127] {
            for text in texts {
                // The standard library refuses such a radix by a panic.
                let is = (2..=36)
                    .contains(&radix)
                    .then(|| i64::from_str_radix(text, radix as u32).ok())
                    .flatten();
                let said = agreed(&parsers, &written(radix, is.unwrap_or(0), text));
                let (what, there) = (format!("{text:?} in {radix}: {said:?}"), is.is_some());
                assert_eq!(said.is_some(), there, "{what}");
                if there {
                    assert!(said.unwrap().contains(r#""same":"""#), "{what}");
                    let other = agreed(&parsers, &written(radix, is.unwrap() ^ 1, text));
                    assert!(!other.unwrap().contains("same"), "{what}");
                }
            }
        }
    }
}

/// A radix that the description writes and that is none is no match, only
/// where the number is asked for.
#[test]
fn a_radix_that_is_none_is_no_match_where_it_is_asked_for() {
    for radix in ["1", "37", "0", "-10", "256 + 16"] {
        let parsers = parsers(&format!(
            "
meta: {{id: t, endian: le, encoding: UTF-8}}
seq:
  - {{id: n, type: u1}}
  - {{id: x, type: strz}}
  - {{id: same, size: 0, if: 'n == 1 and x.to_i({radix}) != 1'}}
"
        ));
        assert_eq!(agreed(&parsers, b"\x0110\0"), None, "{radix}");
        assert!(agreed(&parsers, b"\x0210\0").is_some(), "{radix}");
    }
}
