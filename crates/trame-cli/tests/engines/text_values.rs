//! What bytes and strings are asked for, read by every engine: the compiled
//! engine gives the data the reference engine gives, on the same bytes, and
//! that data is what the bytes hold.

use trame_testing::agreement::{hex, json as agreed, kaitai, loaded, of_corpus};
use trame_testing::engines::parsers;
use trame_testing::files::sample;
use trame_testing::inputs::words;
use trame_testing::lowering::described_in;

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
fn the_engines_read_files_of_the_corpus_that_ask_bytes_the_same() {
    // A header of zchunk says by the third byte of its magic whether it
    // is detached: a file with its data, then a header alone.
    let whole = "610ad42a1296d3404bd6263f4fac1e0c17231ab685bc7d8e223da7a2b1295de3";
    let Some(data) = read("archive/zchunk.ksy", whole) else {
        return;
    };
    let data = data.expect("a zchunk file");
    assert!(
        data.starts_with(r#"{"lead":{"magic":"005a434b31""#),
        "{data}"
    );
    assert_eq!(data.matches("\"chunks\":[\"").count(), 1, "{data}");
    let alone = "d2535ce5076edf80183e41d8aab1b8e43d0d0040d783158148f472727bf3b9bf";
    let data = read("archive/zchunk.ksy", alone).unwrap();
    let data = data.expect("a zchunk header");
    assert!(
        data.starts_with(r#"{"lead":{"magic":"005a485231""#),
        "{data}"
    );
    assert_eq!(data.matches("\"chunks\":[\"").count(), 0, "{data}");
    // A block of UF2 has extension tags when its last bytes are not all
    // 0xef: the first and the last byte of the payload say so.
    let blocks = "8fce666ba641fed09293d6ac53b450c8758e7981e1bf8d45ae9ae7224a8dc51e";
    let data = read("firmware/uf2.ksy", blocks).unwrap();
    let data = data.expect("a UF2 file");
    assert!(data.starts_with(r#"{"first_block":{"magic":"5546320a""#));
    assert!(data.contains(r#""num_blocks_raw":78,"#));
    assert_eq!(data.matches("\"final_magic\":\"306fb10a\"").count(), 78);
}

#[test]
fn the_engines_read_a_png_as_its_description_says() {
    let Some(kaitai) = kaitai() else {
        return;
    };
    // The description of the gallery ends the chunks on the one whose type,
    // read as text, is IEND, and chooses what a chunk holds on that text.
    let formats = kaitai.join("formats");
    let parsers = loaded(&formats.join("image/png.ksy"), &formats);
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

/// The data of a file of the corpus, when it is there.
fn read(description: &str, file: &str) -> Option<Option<String>> {
    let (parsers, input) = of_corpus(description, &format!("{description}/{file}"))?;
    Some(agreed(&parsers, &input))
}

/// The types of the chunks that data names, as text.
fn chunk_types(data: &str) -> Vec<String> {
    let types = data
        .match_indices("\"type_raw\":\"")
        .map(|(at, _)| String::from_utf8(hex(&data[at + 12..at + 20])).unwrap());
    types.collect()
}

#[test]
fn the_engines_read_the_png_files_of_the_corpus_the_same() {
    let png = |hash: &str| read("image/png.ksy", hash);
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
    let file = "d350f2a735633f4fee0cc03ef04094fd7d5398613178d85b1eecda6760bcd2bf";
    if let Some(data) = read("image/nitf.ksy", file) {
        assert_eq!(data, None);
    }
}
