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

#[test]
fn the_engines_compare_made_strings_the_same() {
    // Three characters and two bytes; then a field for each thing that
    // holds of them.
    let source = described_in(
        "UTF-8",
        r#"
seq:
  - id: x
    type: str
    size: 3
  - id: raw
    size: 2
  - id: starts
    size: 0
    if: x.substring(0, 2) == "ab"
  - id: ends
    size: 0
    if: x.length == 3 and x.substring(1, 3) == "ba"
  - id: turned
    size: 0
    if: x.reverse == "aba"
  - id: joined
    size: 0
    if: ("<" + x + ">") == "<abb>"
  - id: body
    type:
      switch-on: kind
      cases:
        '"aa"': u1
        '"ab"': u2
        _: u4
instances:
  kind:
    value: raw.to_s("ASCII")
"#,
    );
    let parsers = parsers(&source);
    let mut seen = [0; 4];
    for word in words(b"ab", 5) {
        if word.len() < 5 {
            continue;
        }
        let input = [&word[..], &[1, 2, 3, 4]].concat();
        let (x, raw) = word.split_at(3);
        let text = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap();
        let hex: String = raw.iter().map(|byte| format!("{byte:02x}")).collect();
        let mut expected = format!("{{\"x\":\"{}\",\"raw\":\"{hex}\"", text(x));
        let holds = [
            ("starts", x.starts_with(b"ab")),
            ("ends", x.ends_with(b"ba")),
            ("turned", x == b"aba"),
            ("joined", x == b"abb"),
        ];
        for (at, (name, holds)) in holds.into_iter().enumerate() {
            if holds {
                expected += &format!(",\"{name}\":\"\"");
                seen[at] += 1;
            }
        }
        let body = match raw {
            b"aa" => 1,
            b"ab" => 0x0201,
            _ => 0x0403_0201,
        };
        expected += &format!(",\"body\":{body},\"kind\":\"{}\"}}", text(raw));
        assert_eq!(agreed(&parsers, &input), Some(expected), "{word:?}");
    }
    assert_eq!(seen, [8, 8, 4, 4]);
    // A string of two characters has no third: no match, where the second
    // part is looked for.
    let short = "a\u{e9}aa\x01\x02\x03\x04".as_bytes();
    let data = agreed(&parsers, short).expect("two characters");
    assert!(data.starts_with("{\"x\":\"a\u{e9}\",\"raw\":\"6161\",\"body\":1"));
    let source = source.replace("x.length == 3 and ", "");
    assert_eq!(agreed(&self::parsers(&source), short), None);
}

#[test]
fn the_engines_read_a_png_as_its_description_says() {
    let Some(kaitai) = kaitai() else {
        return;
    };
    // The description of the gallery ends the chunks on the one whose type,
    // read as text, is IEND, and chooses what a chunk holds on that text.
    let formats = kaitai.join("formats");
    let description = formats.join("image/png.ksy");
    let parsers = Engine::ALL.map(|engine| {
        Parser::load(&description, &formats, engine).unwrap_or_else(|error| panic!("{error}"))
    });
    let png = sample("tiny.png");
    let data = agreed(&parsers, &png).expect("a PNG");
    let expected = concat!(
        r#"{"magic":"89504e470d0a1a0a","ihdr_len":13,"ihdr_type":"49484452","#,
        r#""ihdr":{"width":3,"height":2,"bit_depth":8,"#,
        r#""color_type":{"name":"truecolor","value":2},"#,
        r#""compression_method":{"name":"zlib","value":0},"#,
        r#""filter_method":{"name":"base","value":0},"#,
        r#""interlace_method":{"name":"none","value":0}},"ihdr_crc":303493453,"#,
        r#""chunks":[{"len":28,"type_raw":"49444154","#,
        r#""body":"78da636060646266616563e760e0e4e2e6e1e5e3171004000401009a","#,
        r#""crc":4238922739,"type":"IDAT","is_ancillary":false,"is_private":false,"#,
        r#""reserved_bit":false,"is_safe_to_copy":false},"#,
        r#"{"len":0,"type_raw":"49454e44","body":"","crc":2923585666,"#,
        r#""type":"IEND","is_ancillary":false,"is_private":false,"#,
        r#""reserved_bit":false,"is_safe_to_copy":false}]}"#,
    );
    assert_eq!(data, expected);
    // The chunks stop at the first IEND: what follows it is not read.
    let twice = [&png[..], &png[png.len() - 12..]].concat();
    let read = |input: &[u8]| parsers[0].parse(input).unwrap().map(|(end, _)| end);
    assert_eq!(read(&twice), Some(png.len()));
    assert_eq!(agreed(&parsers, &twice), Some(expected.to_string()));
    // A chunk whose type is not four letters is no chunk.
    let mut broken = png.clone();
    broken[37] = b'1';
    assert_eq!(agreed(&parsers, &broken), None);
    // What a chunk holds is chosen on its type: the same bytes under the
    // type of a text are a keyword up to a zero, then the text.
    let mut text = png.clone();
    text[37..41].copy_from_slice(b"tEXt");
    let data = agreed(&parsers, &text).expect("a PNG with text");
    let chunk = r#"{"len":28,"type_raw":"74455874","body":{"keyword":""#;
    assert!(data.contains(chunk), "{data}");
    // And under a type that the description does not know, bytes.
    text[37..41].copy_from_slice(b"teXt");
    let data = agreed(&parsers, &text).expect("a PNG with a chunk of its own");
    let chunk = r#"{"len":28,"type_raw":"74655874","body":"78da6360"#;
    assert!(data.contains(chunk), "{data}");
}

/// The types of the chunks that data names, as text.
fn chunk_types(data: &str) -> Vec<String> {
    let types = data.match_indices("\"type_raw\":\"").map(|(at, _)| {
        let hex = &data[at + 12..at + 20];
        let byte = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap() as char;
        [0, 2, 4, 6].map(byte).iter().collect()
    });
    types.collect()
}

#[test]
fn the_engines_read_the_png_files_of_the_corpus_the_same() {
    let png = |hash: &str| of_corpus("image/png.ksy", &format!("image/png.ksy/{hash}"));
    // One pixel: the chunks end at IEND.
    let small = "6c91b6098d635ac29572e2d881711320529152dbc0c85f60ce0feb7989f92ee8";
    let Some(data) = png(small) else {
        return;
    };
    let data = data.expect("a PNG");
    let chunks = concat!(
        r#""chunks":[{"len":10,"type_raw":"49444154","body":"789c6300010000050001","#,
        r#""crc":218770868,"type":"IDAT","is_ancillary":false,"is_private":false,"#,
        r#""reserved_bit":false,"is_safe_to_copy":false},"#,
        r#"{"len":0,"type_raw":"49454e44","body":"","crc":2923585666,"#,
        r#""type":"IEND","is_ancillary":false,"is_private":false,"#,
        r#""reserved_bit":false,"is_safe_to_copy":false}]}"#,
    );
    assert!(data.ends_with(chunks), "{data}");
    // A palette and an attachment, whose name is checked by its first
    // character.
    let attached = "2d9b3945ab60a26349a2ddbf4104b83e759bec30a1c043da9007d5eda5a0a82a";
    let data = png(attached).unwrap().expect("a PNG");
    assert_eq!(chunk_types(&data), ["PLTE", "IDAT", "atCh", "IEND"]);
    assert!(data.contains(r#""body":{"entries":[{"r":0,"g":255,"b":0}]}"#));
    let name = r#""type_raw":"61744368","body":{"file_name":"message.txt","compression":"#;
    assert!(data.contains(name), "{data}");
    // Chunks of many types, each read as its type says.
    let many = "49675b6a9bef9e87ffded25a44ab46002f22926fcfa822b3c305bd447e4006a8";
    let data = png(many).unwrap().expect("a PNG");
    let types = [
        "zTXt", "zTXt", "iCCP", "iTXt", "pHYs", "tIME", "tEXt", "IDAT", "IEND",
    ];
    assert_eq!(chunk_types(&data), types);
    let time = concat!(
        r#""type_raw":"74494d45","body":{"year":2021,"month":7,"day":7,"#,
        r#""hour":14,"minute":29,"second":53}"#,
    );
    assert!(data.contains(time), "{data}");
    assert!(data.contains(r#""body":{"keyword":"Comment","text":"Created with GIMP"}"#));
}

#[test]
fn a_file_of_the_corpus_that_writes_no_number_where_one_is_asked_is_no_match() {
    // The description of the gallery reads a rate of compression in every
    // image of a NITF file. This file has none, as its images are not
    // compressed: what is read as the number of bands is then a space,
    // which writes no number.
    let file = "image/nitf.ksy/d350f2a735633f4fee0cc03ef04094fd7d5398613178d85b1eecda6760bcd2bf";
    if let Some(data) = of_corpus("image/nitf.ksy", file) {
        assert_eq!(data, None);
    }
}

#[test]
fn the_engines_hold_what_the_suite_says_of_made_strings() {
    let Some(kaitai) = kaitai() else {
        return;
    };
    // The description of the suite, with one field more: read only where
    // all that the suite expects of its instances holds.
    let description = kaitai.join("tests/formats/expr_str_ops.ksy");
    let description = std::fs::read_to_string(description).unwrap();
    let expected = [
        r#"one_rev == "b|oof""#,
        r#"one_substr_0_to_3 == "foo""#,
        r#"one_substr_2_to_5 == "o|b""#,
        r#"one_substr_3_to_3 == """#,
        r#"one_substr_0_to_0 == """#,
        r#"two == "0123456789""#,
        r#"two_rev == "9876543210""#,
        r#"two_substr_0_to_7 == "0123456""#,
        r#"two_substr_4_to_10 == "456789""#,
        r#"two_substr_0_to_10 == "0123456789""#,
        "one_len == 5",
        "two_len == 10",
        "to_i_attr == 9173",
        "to_i_r10 == -72",
        "to_i_r2 == 0b1010110",
        "to_i_r8 == 0o721",
        "to_i_r16 == 0x47cf",
    ];
    let input = std::fs::read(kaitai.join("tests/src/term_strz.bin")).unwrap();
    let with = |cond: &str| {
        let field = format!("  - id: all\n    size: 0\n    if: '{cond}'\ninstances:\n");
        let source = description.replacen("instances:\n", &field, 1);
        assert_ne!(source, description);
        agreed(&parsers(&source), &input).expect("a file of the suite")
    };
    // What the description computes comes after the field.
    let held = r#"{"one":"foo|b","all":"","one_len":5,"#;
    assert!(with(&expected.join(" and ")).starts_with(held));
    // Each of them alone, and none of them once it is said otherwise.
    for one in expected {
        assert!(with(one).starts_with(held), "{one}");
        let other = one.replace("==", "!=");
        let alone = r#"{"one":"foo|b","one_len":5,"#;
        assert!(with(&other).starts_with(alone), "{other}");
    }
}

#[test]
fn the_engines_compare_bytes_with_a_constant_of_the_suite_the_same() {
    let Some(kaitai) = kaitai() else {
        return;
    };
    // The description of the suite, with one field more: read only where
    // its bytes are the constant that an instance of it names.
    let description = kaitai.join("tests/formats/expr_bytes_cmp.ksy");
    let description = std::fs::read_to_string(description).unwrap();
    let input = std::fs::read(kaitai.join("tests/src/fixed_struct.bin")).unwrap();
    let with = |cond: &str| {
        let field = format!("  - id: all\n    size: 0\n    if: {cond}\ninstances:\n");
        let source = description.replacen("instances:\n", &field, 1);
        assert_ne!(source, description);
        agreed(&parsers(&source), &input).expect("a file of the suite")
    };
    // What the description computes comes after.
    let both = r#"{"one":"50","two":"41434b","all":"","ack":"41434b","#;
    assert!(with("is_eq and not is_ne").starts_with(both));
    assert!(with("two == ack and ack == two").starts_with(both));
    let alone = r#"{"one":"50","two":"41434b","ack":"41434b","#;
    assert!(with("is_ne").starts_with(alone));
    assert!(with("two == ack2 or two == hi_val").starts_with(alone));
}
