//! Terminators and padding, read by every engine: the compiled engine gives
//! the data the reference engine gives, on the same bytes.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    Engine::ALL
        .map(|engine| Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}")))
}

/// The data of these bytes, which every engine gives: nothing when they do
/// not match.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.parse(input).unwrap());
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first.map(|(_, data)| data)
}

/// A description whose first type is `t`, little-endian.
fn described(rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n{rest}")
}

/// Every word over these letters, up to a length, the short ones first.
fn words(letters: &[u8], longest: usize) -> Vec<Vec<u8>> {
    let mut all = vec![Vec::new()];
    let mut from = 0;
    for _ in 0..longest {
        let until = all.len();
        for at in from..until {
            for letter in letters {
                all.push([&all[at][..], &[*letter]].concat());
            }
        }
        from = until;
    }
    all
}

#[test]
fn the_engines_cut_bytes_at_the_terminator_before_the_padding() {
    // Bytes and a string of five bytes each, cut by the same byte and by
    // different ones, each compared with a constant.
    let source = described(
        "
seq:
  - id: kept
    size: 5
    terminator: 0x2e
    include: true
    pad-right: 0x2e
  - id: kept_is
    size: 0
    if: kept == [0x61, 0x2e]
  - id: text
    type: str
    size: 5
    terminator: 0x3b
    pad-right: 0x2e
  - id: text_is
    size: 0
    if: text == \"a.\"
  - id: dropped
    size: 5
    terminator: 0x2e
    pad-right: 0x2e
  - id: dropped_is
    size: 0
    if: dropped == [0x61]
",
    );
    let parsers = parsers(&source);
    let found = agreed(&parsers, b"a....a.;..a....");
    let expected = concat!(
        r#"{"kept":"612e","kept_is":"","text":"a.","text_is":"","#,
        r#""dropped":"61","dropped_is":""}"#
    );
    assert_eq!(found.as_deref(), Some(expected));
    let found = agreed(&parsers, b"ab.c.a...;;....");
    let expected = r#"{"kept":"61622e","text":"a...","dropped":"3b"}"#;
    assert_eq!(found.as_deref(), Some(expected));
    assert_eq!(agreed(&parsers, b"a....a.;..a..."), None);
    // Every field of five bytes over three letters, the same in the three
    // fields.
    let fields = words(b"a.;", 5);
    let mut matched = 0;
    for field in fields.iter().filter(|field| field.len() == 5) {
        let input = field.repeat(3);
        matched += usize::from(agreed(&parsers, &input).is_some());
    }
    assert_eq!(matched, 243);
}
