//! What is asked of an array as a whole, read by every engine: the compiled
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

/// These numbers as the data writes an array of them.
fn listed(numbers: &[u8]) -> String {
    let numbers: Vec<String> = numbers.iter().map(u8::to_string).collect();
    format!("[{}]", numbers.join(","))
}

#[test]
fn the_engines_keep_the_least_and_the_greatest_of_an_array_the_same() {
    // A count, as many bytes, and a field of as many bytes as each says.
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: a
    type: u1
    repeat: expr
    repeat-expr: n
  - id: least
    size: a.min
  - id: greatest
    size: a.max
";
    let parsers = parsers(source);
    for elements in words(&[0, 1, 3, 4], 4) {
        let input = [&[elements.len() as u8][..], &elements, &[0xee; 8]].concat();
        let expected = elements.iter().min().zip(elements.iter().max());
        let expected = expected.map(|(min, max)| {
            format!(
                r#"{{"n":{},"a":{},"least":{},"greatest":{}}}"#,
                elements.len(),
                listed(&elements),
                filler(*min),
                filler(*max)
            )
        });
        // An array with no element has neither: no match for any engine.
        assert_eq!(agreed(&parsers, &input), expected, "{elements:?}");
    }
}

#[test]
fn the_engines_keep_them_the_same_however_the_array_is_read() {
    // Signed numbers up to one that is zero, bits two to a byte up to the
    // end of their stream, and an array that an instance reads.
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: until
    type: s2
    repeat: until
    repeat-until: _ == 0
  - id: len
    type: u1
  - id: halves
    size: len
    type: halves
  - id: low
    size: 0
    if: until.min == -2 and until.max == 0
  - id: spread
    size: halves.a.max - halves.a.min
  - id: far
    size: last.max
    if: last.min != 9
instances:
  last:
    pos: _io.size - 2
    type: u1
    repeat: expr
    repeat-expr: 2
types:
  halves:
    seq:
      - id: a
        type: b4
        repeat: eos
";
    let parsers = parsers(source);
    let input = [
        &[0xfe, 0xff, 0xff, 0xff, 0, 0][..],
        &[2, 0x3a, 0x51],
        &[0xee; 12],
        &[3, 1],
    ]
    .concat();
    assert_eq!(
        agreed(&parsers, &input).as_deref(),
        Some(
            r#"{"until":[-2,-1,0],"len":2,"halves":{"a":[3,10,5,1]},"low":"","spread":"eeeeeeeeeeeeeeeeee","far":"eeeeee","last":[3,1]}"#
        )
    );
    // Other numbers: the first field is passed over, the last one too.
    let input = [&[1, 0, 0, 0][..], &[1, 0x77], &[0xee; 9], &[9, 9]].concat();
    assert_eq!(
        agreed(&parsers, &input).as_deref(),
        Some(r#"{"until":[1,0],"len":1,"halves":{"a":[7,7]},"spread":"","last":[9,9]}"#)
    );
    // No element of bits: neither, and no match.
    let input = [&[0, 0][..], &[0], &[0xee; 9], &[3, 1]].concat();
    assert_eq!(agreed(&parsers, &input), None);
}

/// The directory of the submodules of Kaitai Struct, when both are there.
fn kaitai() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai");
    if !root.join("tests/formats").is_dir() || !root.join("formats/font").is_dir() {
        eprintln!("skipped: no suite and gallery of Kaitai Struct (git submodule update --init)");
        return None;
    }
    Some(root)
}

/// What every engine gives of a file of the suite, read with a description
/// of the suite that has one field more: `all`, read only where a
/// condition holds.
fn of_suite_where(kaitai: &Path, name: &str, file: &str, cond: &str) -> String {
    let description = kaitai.join(format!("tests/formats/{name}.ksy"));
    let description = std::fs::read_to_string(description).unwrap();
    let field = format!("  - id: all\n    size: 0\n    if: '{cond}'\ninstances:\n");
    let source = description.replacen("instances:\n", &field, 1);
    assert_ne!(source, description);
    let input = std::fs::read(kaitai.join("tests/src").join(file)).unwrap();
    agreed(&parsers(&source), &input).expect("a file of the suite")
}

#[test]
fn the_engines_hold_what_the_suite_says_of_the_extremes_of_an_array() {
    let Some(kaitai) = kaitai() else {
        return;
    };
    let with = |cond: &str| of_suite_where(&kaitai, "expr_array", "expr_array.bin", cond);
    let read = with("aint_min == 49185 and aint_max == 1123362332");
    assert!(
        read.starts_with(r#"{"aint":[7657765,49185,1123362332,16272640],"afloat":["#),
        "{read}"
    );
    assert!(read.ends_with(r#","all":""}"#), "{read}");
    for (one, other) in [
        ("aint_min == 49185", "aint_min == 7657765"),
        ("aint_max == 1123362332", "aint_max == 16272640"),
        ("aint.max - aint.min == 1123313147", "aint.max == aint.min"),
    ] {
        assert!(with(one).ends_with(r#","all":""}"#), "{one}");
        assert!(!with(other).contains("\"all\""), "{other}");
    }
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
fn the_engines_read_the_first_glyph_of_the_fonts_of_the_corpus_the_same() {
    // A glyph of TrueType has as many flags as its greatest end point
    // says, and one more: the end points of the first glyph of each font,
    // and how many instructions it has before its flags.
    for (file, glyph, flags) in [
        (
            "467316fb0eb734ee15c154e593ad9ed551edf670be35b156e6986741a8c7255f",
            r#""end_pts_of_contours":[3,7],"instruction_length":46,"#,
            8,
        ),
        (
            "7f23ca148a942e0f8320eeb85564ffa0e756f1ce90b6d34f231d739d81badbde",
            r#""end_pts_of_contours":[3,7,11,15],"instruction_length":0,"#,
            16,
        ),
        (
            "e073b60e609adc86395b107cad35e74eaebbc31dc3d0cae3a6ac3c5199d8fb06",
            r#""end_pts_of_contours":[15,20],"instruction_length":0,"#,
            21,
        ),
    ] {
        let Some(data) = of_corpus("font/ttf.ksy", &format!("font/ttf.ksy/{file}")) else {
            return;
        };
        let data = data.expect("a TrueType font");
        assert_eq!(data.matches(glyph).count(), 1, "{file}");
        assert_eq!(data.matches("\"on_curve\":").count(), flags, "{file}");
    }
}
