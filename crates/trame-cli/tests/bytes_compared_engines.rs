//! Bytes and strings compared with each other or put in order, read by
//! every engine: the compiled engine gives the data the reference engine
//! gives, on the same bytes, and that data is what the bytes hold.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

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

/// A description whose first type is `t`, little-endian, with strings in
/// an encoding.
fn described_in(encoding: &str, rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: {encoding}\n{rest}")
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

/// The fields of no byte that the data has, of those that say how two
/// values stand: `lt`, `le`, `eq`, `ne`, `ge`, `gt`.
fn relations(data: &str) -> Vec<&'static str> {
    let names = ["lt", "le", "eq", "ne", "ge", "gt"];
    let found = |name: &&str| data.contains(&format!("\"{name}\":"));
    names.into_iter().filter(found).collect()
}

/// The same of an order.
fn expected(order: Ordering) -> Vec<&'static str> {
    match order {
        Ordering::Less => vec!["lt", "le", "ne"],
        Ordering::Equal => vec!["le", "eq", "ge"],
        Ordering::Greater => vec!["ne", "ge", "gt"],
    }
}

/// A field of no byte for each way two values may stand.
const RELATIONS: &str = "
  - id: lt
    size: 0
    if: a < b
  - id: le
    size: 0
    if: a <= b
  - id: eq
    size: 0
    if: a == b
  - id: ne
    size: 0
    if: a != b
  - id: ge
    size: 0
    if: a >= b
  - id: gt
    size: 0
    if: a > b
";

#[test]
fn the_engines_put_bytes_in_the_same_order() {
    // Two values, each up to a zero: every pair of words of three bytes
    // at most, over four bytes that are far apart.
    let source = described_in(
        "ASCII",
        &format!("seq:\n  - id: a\n    terminator: 0\n  - id: b\n    terminator: 0{RELATIONS}"),
    );
    let parsers = parsers(&source);
    let words = words(&[0x01, 0x7f, 0x80, 0xff], 3);
    for a in &words {
        for b in &words {
            let input = [&a[..], &[0], &b[..], &[0]].concat();
            let data = agreed(&parsers, &input).expect("two values");
            assert_eq!(relations(&data), expected(a.cmp(b)), "{a:?} {b:?}");
        }
    }
}

#[test]
fn the_engines_put_strings_in_the_same_order() {
    // The same of strings in three encodings where the bytes say the
    // order, the second value being joined from two that are read.
    let fields =
        "seq:\n  - id: a\n    type: strz\n  - id: b1\n    type: strz\n  - id: b2\n    type: strz\n";
    let joined = RELATIONS.replace(" b\n", " b1 + b2\n");
    for encoding in ["ASCII", "UTF-8", "ISO-8859-1"] {
        let parsers = parsers(&described_in(encoding, &format!("{fields}{joined}")));
        let words = words(b"ab\xc3", 2);
        for a in &words {
            for b1 in &words {
                for b2 in &words[..4] {
                    let input = [&a[..], &[0], &b1[..], &[0], &b2[..], &[0]].concat();
                    let data = agreed(&parsers, &input).expect("three strings");
                    let b = [&b1[..], &b2[..]].concat();
                    assert_eq!(relations(&data), expected(a.cmp(&b)), "{a:?} {b1:?} {b2:?}");
                }
            }
        }
    }
}

#[test]
fn the_engines_order_the_characters_of_a_code_page_the_same() {
    // One character each, in code page 437: every pair of bytes, in the
    // order of the characters that the bytes are.
    let source = described_in(
        "IBM437",
        &format!(
            "seq:\n  - id: a\n    type: str\n    size: 1\n  - id: b\n    type: str\n    size: 1{RELATIONS}"
        ),
    );
    let parsers = parsers(&source);
    let character = |byte: u8| {
        let text = trame_core::encoding::Encoding::Ibm437.decode(&[byte]);
        text.unwrap().chars().next().unwrap()
    };
    for a in 0..=255_u8 {
        for b in (0..=255_u8).step_by(7).chain([a]) {
            let data = agreed(&parsers, &[a, b]).expect("two characters");
            let order = character(a).cmp(&character(b));
            assert_eq!(relations(&data), expected(order), "{a:#x} {b:#x}");
        }
    }
}

#[test]
fn the_engines_compare_what_was_not_read_the_same() {
    // A value that was not read is like no other: only `!=` holds.
    let source = described_in(
        "ASCII",
        &format!(
            "seq:\n  - id: n\n    type: u1\n  - id: a\n    size: 1\n    if: n & 1 != 0\n  - id: b\n    size: 1\n    if: n & 2 != 0{RELATIONS}"
        ),
    );
    let parsers = parsers(&source);
    for n in 0..3_u8 {
        let input = [n, b'x', b'x'];
        let data = agreed(&parsers, &input).expect("a count");
        assert_eq!(relations(&data), ["ne"], "{n}");
    }
    let data = agreed(&parsers, b"\x03xy").expect("two values");
    assert_eq!(relations(&data), expected(Ordering::Less));
}

#[test]
fn the_engines_compare_values_of_other_structures_the_same() {
    // Records of a name and bytes, up to one whose bytes are those of the
    // first; each says how its name stands to the name above.
    let source = described_in(
        "UTF-8",
        "
seq:
  - id: key
    type: strz
  - id: first
    type: record
  - id: records
    type: record
    repeat: until
    repeat-until: _.raw == first.raw
types:
  record:
    seq:
      - id: name
        type: strz
      - id: len
        type: u1
      - id: raw
        size: len
      - id: before
        size: 0
        if: name < _root.key
      - id: same
        size: 0
        if: name == _parent.key
      - id: after
        size: 0
        if: name > _root.key
",
    );
    let parsers = parsers(&source);
    let input = b"key\0a\0\x02xy\
        kex\0\x02xz\
        key\0\x03xy!\
        kez\0\x01x\
        \xc3\xa9\0\x02xy\
        left";
    let data = agreed(&parsers, input).expect("records");
    assert_eq!(
        data,
        concat!(
            r#"{"key":"key","first":{"name":"a","len":2,"raw":"7879","before":""},"#,
            r#""records":[{"name":"kex","len":2,"raw":"787a","before":""},"#,
            r#"{"name":"key","len":3,"raw":"787921","same":""},"#,
            r#"{"name":"kez","len":1,"raw":"78","after":""},"#,
            r#"{"name":"é","len":2,"raw":"7879","after":""}]}"#
        )
    );
    // Records that never have the bytes of the first are no match.
    assert_eq!(agreed(&parsers, b"key\0a\0\x02xy\0\x02xz"), None);
}

/// The directory of the submodules of Kaitai Struct, when both are there.
fn kaitai() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai");
    if !root.join("tests/formats").is_dir() || !root.join("formats/image").is_dir() {
        eprintln!("skipped: no suite and gallery of Kaitai Struct (git submodule update --init)");
        return None;
    }
    Some(root)
}

/// The data that every engine gives of a file of the suite, read with a
/// description of the suite.
fn of_suite(kaitai: &Path, name: &str, file: &str) -> Option<String> {
    let formats = kaitai.join("tests/formats");
    let description = formats.join(format!("{name}.ksy"));
    let parsers = Engine::ALL.map(|engine| {
        Parser::load(&description, &formats, engine).unwrap_or_else(|error| panic!("{error}"))
    });
    let input = std::fs::read(kaitai.join("tests/src").join(file)).unwrap();
    agreed(&parsers, &input)
}

#[test]
fn the_engines_read_the_files_of_the_suite_the_same() {
    let Some(kaitai) = kaitai() else {
        return;
    };
    let read = |name: &str, file: &str| of_suite(&kaitai, name, file);
    assert_eq!(
        read("expr_bytes_cmp", "fixed_struct.bin").as_deref(),
        Some(r#"{"one":"50","two":"41434b"}"#)
    );
    assert_eq!(
        read("expr_3", "fixed_struct.bin").as_deref(),
        Some(r#"{"one":80,"two":"ACK"}"#)
    );
    // What the suite says of that file, in a description written for
    // this test: one byte, then three, and how they stand.
    let source = described_in(
        "ASCII",
        &format!(
            "seq:\n  - id: b\n    size: 1\n  - id: a\n    size: 3{RELATIONS}  - id: low\n    size: 0\n    if: a < ack2\n  - id: high\n    size: 0\n    if: hi_val > a\ninstances:\n  ack2:\n    value: '[65, 67, 75, 50]'\n  hi_val:\n    value: '[0x90, 67]'\n"
        ),
    );
    let input = std::fs::read(kaitai.join("tests/src/fixed_struct.bin")).unwrap();
    let data = agreed(&parsers(&source), &input).expect("four bytes");
    assert!(data.starts_with(r#"{"b":"50","a":"41434b","#), "{data}");
    assert_eq!(relations(&data), expected(Ordering::Less));
    assert!(data.ends_with(r#","low":"","high":""}"#), "{data}");
}
