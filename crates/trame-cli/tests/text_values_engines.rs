//! What bytes and strings are asked for, read by every engine: the compiled
//! engine gives the data the reference engine gives, on the same bytes, and
//! that data is what the bytes hold.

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

/// So many bytes of filler as the data writes them.
fn filler(count: u8) -> String {
    format!("\"{}\"", "ee".repeat(count.into()))
}

fn sample(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../trame-core/tests/data/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

#[test]
fn the_engines_ask_bytes_the_same() {
    // Three bytes whose value loses its padding, then a field of as many
    // bytes as each thing asked of the value says.
    let source = described_in(
        "ASCII",
        "
seq:
  - id: x
    size: 3
    pad-right: 0
  - id: size
    size: x.size
  - id: first
    size: x.first
    if: x.size > 0
  - id: second
    size: x[1]
    if: x.length > 1
  - id: last
    size: x.last
    if: x.size != 0
  - id: min
    size: x.min
    if: x.size != 0
  - id: max
    size: x.max
    if: x.size != 0
",
    );
    let parsers = parsers(&source);
    for word in words(&[0, 1, 2, 3], 3) {
        if word.len() < 3 {
            continue;
        }
        let input = [&word[..], &[0xee; 20]].concat();
        let kept = word
            .iter()
            .rposition(|byte| *byte != 0)
            .map_or(0, |at| at + 1);
        let value = &word[..kept];
        let hex: String = value.iter().map(|byte| format!("{byte:02x}")).collect();
        let mut expected = format!("{{\"x\":\"{hex}\",\"size\":{}", filler(kept as u8));
        let mut field = |name: &str, count: Option<u8>| {
            if let Some(count) = count {
                expected += &format!(",\"{name}\":{}", filler(count));
            }
        };
        field("first", value.first().copied());
        field("second", value.get(1).copied());
        field("last", value.last().copied());
        field("min", value.iter().min().copied());
        field("max", value.iter().max().copied());
        expected.push('}');
        assert_eq!(agreed(&parsers, &input), Some(expected), "{word:?}");
    }
    // A byte that is not there is no match for any engine.
    let unguarded = described_in(
        "ASCII",
        "seq:\n  - id: x\n    size: 2\n    pad-right: 0\n  - id: n\n    size: x[1] + x.max\n",
    );
    let parsers = self::parsers(&unguarded);
    for word in words(&[0, 1, 2], 2) {
        if word.len() < 2 {
            continue;
        }
        let input = [&word[..], &[0xee; 8]].concat();
        let found = agreed(&parsers, &input);
        assert_eq!(found.is_some(), word[1] != 0, "{word:?}");
    }
}

#[test]
fn the_engines_read_the_number_a_string_writes_the_same() {
    // A field of as many bytes as the string says, in two radixes.
    let source = described_in(
        "ASCII",
        "
seq:
  - id: x
    type: str
    size: 3
    pad-right: 0x2e
  - id: n
    size: x.to_i
    if: x.length != 0 and x.length != 3
  - id: hex
    size: x.to_i(16)
    if: x.length == 3
",
    );
    let parsers = parsers(&source);
    let mut read = 0;
    for word in words(b"01a-+. ", 3) {
        if word.len() < 3 {
            continue;
        }
        let input = [&word[..], &[0xee; 300]].concat();
        let kept = word
            .iter()
            .rposition(|byte| *byte != b'.')
            .map_or(0, |at| at + 1);
        let text = std::str::from_utf8(&word[..kept]).unwrap();
        // What the string says, when it says a number a field can have.
        let radix = if kept == 3 { 16 } else { 10 };
        let count = match kept {
            0 => Some(None),
            _ => match i64::from_str_radix(text, radix) {
                Ok(count @ 0..=300) => Some(Some(count as usize)),
                _ => None,
            },
        };
        let expected = count.map(|count| {
            let name = if kept == 3 { "hex" } else { "n" };
            let field = count.map(|count| format!(",\"{name}\":\"{}\"", "ee".repeat(count)));
            format!("{{\"x\":\"{text}\"{}}}", field.unwrap_or_default())
        });
        read += usize::from(expected.is_some());
        assert_eq!(agreed(&parsers, &input), expected, "{text:?}");
    }
    assert!(read > 30, "{read}");
}

#[test]
fn the_engines_count_the_characters_of_a_string_the_same() {
    // Bytes that make characters of one, two and four bytes in UTF-8, and
    // bytes that make none: every byte that does not continue a character
    // counts for one.
    let source = described_in(
        "UTF-8",
        "seq:\n  - id: x\n    type: str\n    size: 4\n  - id: n\n    size: x.length\n",
    );
    let parsers = parsers(&source);
    let two = described_in(
        "UTF-16LE",
        "seq:\n  - id: x\n    type: str\n    size: 4\n  - id: n\n    size: x.length\n",
    );
    let pairs = self::parsers(&two);
    for word in words(&[0x61, 0xc3, 0xa9, 0xf0, 0x9f, 0xd8, 0xdc], 4) {
        if word.len() < 4 {
            continue;
        }
        let input = [&word[..], &[0xee; 4]].concat();
        let ends = |data: Option<String>, count: usize| {
            let data = data.unwrap_or_else(|| panic!("no match: {word:?}"));
            let n = format!(",\"n\":\"{}\"}}", "ee".repeat(count));
            assert!(data.ends_with(&n), "{word:?}: {data}");
        };
        let starts = word.iter().filter(|byte| !(0x80..0xc0).contains(*byte));
        ends(agreed(&parsers, &input), starts.count());
        // The second half of a pair has 0xdc to 0xdf for its last byte.
        let halves = [word[1], word[3]];
        let units = halves.iter().filter(|high| !(0xdc..0xe0).contains(*high));
        ends(agreed(&pairs, &input), units.count());
    }
}

#[test]
fn the_engines_ask_the_chunks_of_a_png_the_same() {
    // A description written for this test: what a PNG says of a chunk in
    // the bytes of its type.
    let source = described_in(
        "ASCII",
        "
seq:
  - id: magic
    contents: [137, 80, 78, 71, 13, 10, 26, 10]
  - id: chunks
    type: chunk
    repeat: until
    repeat-until: _.kind[1] == 0x45 and _.kind.last == 0x44
types:
  chunk:
    seq:
      - id: len
        type: u4be
      - id: kind
        size: 4
        valid:
          expr: _.min >= 0x41 and _.max <= 0x7a and _.size == 4
      - id: critical
        size: 0
        if: kind[0] & 0x20 == 0
      - id: ancillary
        size: 0
        if: kind.first & 0x20 != 0
      - id: body
        size: len
      - id: crc
        size: 4
      - id: first_letter
        size: 0
        if: kind.min == 0x41
",
    );
    let parsers = parsers(&source);
    let png = sample("tiny.png");
    let data = agreed(&parsers, &png).expect("a PNG");
    // IHDR, IDAT and IEND: all are critical, and only the second has an A.
    let kinds: Vec<&str> = data
        .match_indices("\"kind\":\"")
        .map(|(at, _)| &data[at + 8..at + 16])
        .collect();
    assert_eq!(kinds, ["49484452", "49444154", "49454e44"]);
    assert_eq!(data.matches("\"critical\"").count(), 3);
    assert_eq!(data.matches("\"ancillary\"").count(), 0);
    assert_eq!(data.matches("\"first_letter\"").count(), 1);
    // A chunk whose type has a byte that is no letter is no chunk.
    let mut broken = png.clone();
    broken[12] = b'1';
    assert_eq!(agreed(&parsers, &broken), None);
    // A lower case first letter makes a chunk ancillary.
    let mut other = png;
    other[12] = b'i';
    let data = agreed(&parsers, &other).expect("a PNG");
    assert_eq!(data.matches("\"critical\"").count(), 2);
    assert_eq!(data.matches("\"ancillary\"").count(), 1);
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
        read("repeat_until_bytes", "repeat_until_process.bin").as_deref(),
        Some(r#"{"records":["e8baaaaaaa","fa9eb8aaaa","aa55555555"]}"#)
    );
    assert_eq!(
        read("repeat_until_bytes_pad", "repeat_until_process.bin").as_deref(),
        Some(r#"{"records":["e8ba","fa9eb8","aa55555555"]}"#)
    );
    assert_eq!(read("valid_fail_contents_inst", "fixed_struct.bin"), None);
}

/// The data that every engine gives of a file of the corpus, read with the
/// description of the gallery for its type: nothing is read without the
/// gallery and the store of the corpus.
fn of_corpus(description: &str, file: &str) -> Option<Option<String>> {
    let kaitai = kaitai()?;
    let Some(store) = std::env::var_os("TRAME_CORPUS_STORE").map(PathBuf::from) else {
        eprintln!("skipped: no store of the corpus (set TRAME_CORPUS_STORE to its directory)");
        return None;
    };
    let formats = kaitai.join("formats");
    let description = formats.join(description);
    let parsers = Engine::ALL.map(|engine| {
        Parser::load(&description, &formats, engine).unwrap_or_else(|error| panic!("{error}"))
    });
    let input = std::fs::read(store.join(file)).unwrap();
    Some(agreed(&parsers, &input))
}

#[test]
fn the_engines_read_files_of_the_corpus_that_ask_bytes_the_same() {
    // A header of zchunk says by the third byte of its magic whether it
    // is detached: a file with its data, then a header alone.
    let whole =
        "archive/zchunk.ksy/610ad42a1296d3404bd6263f4fac1e0c17231ab685bc7d8e223da7a2b1295de3";
    let Some(data) = of_corpus("archive/zchunk.ksy", whole) else {
        return;
    };
    let data = data.expect("a zchunk file");
    assert!(
        data.starts_with(r#"{"lead":{"magic":"005a434b31""#),
        "{data}"
    );
    assert_eq!(data.matches("\"chunks\":[\"").count(), 1, "{data}");
    let alone =
        "archive/zchunk.ksy/d2535ce5076edf80183e41d8aab1b8e43d0d0040d783158148f472727bf3b9bf";
    let data = of_corpus("archive/zchunk.ksy", alone).unwrap();
    let data = data.expect("a zchunk header");
    assert!(
        data.starts_with(r#"{"lead":{"magic":"005a485231""#),
        "{data}"
    );
    assert_eq!(data.matches("\"chunks\":[\"").count(), 0, "{data}");
    // A block of UF2 has extension tags when its last bytes are not all
    // 0xef: the first and the last byte of the payload say so.
    let blocks =
        "firmware/uf2.ksy/8fce666ba641fed09293d6ac53b450c8758e7981e1bf8d45ae9ae7224a8dc51e";
    let data = of_corpus("firmware/uf2.ksy", blocks).unwrap();
    let data = data.expect("a UF2 file");
    assert!(data.starts_with(r#"{"first_block":{"magic":"5546320a""#));
    assert!(data.contains(r#""num_blocks_raw":78,"#));
    assert_eq!(data.matches("\"final_magic\":\"306fb10a\"").count(), 78);
}
