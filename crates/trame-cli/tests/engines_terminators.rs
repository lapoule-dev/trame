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

#[test]
fn the_engines_end_a_wide_string_at_a_zero_of_its_width() {
    // Strings in UTF-16 and in UTF-32, each ended in another way, two of
    // them compared with a constant.
    let source = described(
        r#"
seq:
  - id: plain
    type: strz
    encoding: UTF-16LE
  - id: plain_is
    size: 0
    if: plain == "a"
  - id: left
    type: strz
    encoding: UTF-16BE
    consume: false
  - id: mark
    type: u2
  - id: kept
    type: strz
    encoding: UTF-16LE
    include: true
  - id: sized
    type: strz
    encoding: UTF-16LE
    size: 5
    pad-right: 0x61
  - id: sized_is
    size: 0
    if: sized == "a"
  - id: open
    type: strz
    encoding: UTF-32LE
    eos-error: false
"#,
    );
    let parsers = parsers(&source);
    let input = [
        &[0x61, 0, 0, 0][..],
        &[0, 0x61, 2, 0, 0, 0],
        &[0x61, 0, 0, 2, 0, 0],
        &[0x61, 0, 0x61, 0x61, 0x61],
        &[0x61, 0, 0, 0, 0, 0, 0],
    ]
    .concat();
    let found = agreed(&parsers, &input);
    let expected = concat!(
        r#"{"plain":"a","plain_is":"","left":"aȀ","mark":0,"kept":"aȀ\u0000","#,
        r#""sized":"a","sized_is":"","#,
        r#""open":{"encoding":"UTF-32LE","bytes":"61000000000000"}}"#
    );
    assert_eq!(found.as_deref(), Some(expected));
    // Every stream of up to twelve bytes over two letters: some match,
    // some do not, and the engines say the same of each.
    let inputs = words(&[0x61, 0], 12);
    assert_eq!(inputs.len(), 8191);
    let matched = inputs
        .iter()
        .filter(|input| agreed(&parsers, input).is_some());
    let matched = matched.count();
    assert!(0 < matched && matched < inputs.len(), "{matched}");
}

#[test]
fn the_engines_read_a_structure_in_the_bytes_a_terminator_or_padding_leaves() {
    // Structures up to a terminator, each ended in another way, then
    // structures in counted bytes that a terminator and padding cut.
    let source = described(
        r#"
seq:
  - id: plain
    type: run
    terminator: 0x2e
  - id: left
    type: run
    terminator: 0x3b
    consume: false
  - id: mark
    type: u1
  - id: kept
    type: pair
    terminator: 0x2e
    include: true
  - id: padded
    type: run
    size: 4
    pad-right: 0x2e
  - id: both
    type: run
    size: 4
    terminator: 0x2e
    include: true
    pad-right: 0x2e
  - id: open
    type: run
    terminator: 0x3b
    eos-error: false
    repeat: eos
instances:
  far:
    io: padded._io
    pos: 0
    size: padded._io.size
types:
  run:
    seq:
      - id: all
        size-eos: true
  pair:
    seq:
      - id: a
        type: u1
      - id: b
        type: u1
"#,
    );
    let all = parsers(&source);
    let found = agreed(&all, b"ab.c;d.a.a.a..;a;.");
    let expected = concat!(
        r#"{"plain":{"all":"6162"},"left":{"all":"63"},"mark":59,"#,
        r#""kept":{"a":100,"b":46},"padded":{"all":"612e61"},"#,
        r#""both":{"all":"612e"},"open":[{"all":"61"},{"all":"2e"}],"#,
        r#""far":"612e61"}"#
    );
    assert_eq!(found.as_deref(), Some(expected));
    // The same stream cut and joined again: the engines say the same of
    // each, match or not.
    let whole = b"ab.c;d.a.a.a..;a;.";
    for cut in 0..=whole.len() {
        agreed(&all, &whole[..cut]);
        agreed(&all, &[&whole[cut..], &whole[..cut]].concat());
    }
    // Every stream of up to eight bytes over three letters, for fewer
    // fields: some match, some do not.
    let source = described(
        r#"
seq:
  - id: first
    type: run
    terminator: 0x2e
  - id: sized
    type: run
    size: 3
    terminator: 0x2e
    include: true
    pad-right: 0x3b
  - id: open
    type: run
    terminator: 0x3b
    eos-error: false
    repeat: eos
types:
  run:
    seq:
      - id: all
        size-eos: true
"#,
    );
    let few = parsers(&source);
    let found = agreed(&few, b"a.a;;;a");
    let expected =
        r#"{"first":{"all":"61"},"sized":{"all":"61"},"open":[{"all":""},{"all":"61"}]}"#;
    assert_eq!(found.as_deref(), Some(expected));
    let inputs = words(b"a.;", 8);
    assert_eq!(inputs.len(), 9841);
    let matched = inputs.iter().filter(|input| agreed(&few, input).is_some());
    let matched = matched.count();
    assert!(0 < matched && matched < inputs.len(), "{matched}");
}
