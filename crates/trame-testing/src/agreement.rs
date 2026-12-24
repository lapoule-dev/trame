//! What every engine gives of a file, which has to be the same: the fields,
//! the data, and what is said of a file that is only checked.

use std::path::{Path, PathBuf};

use trame_cli::{Checked, Data, Engine, Parser};

/// The data of a file, or nothing for no match.
#[track_caller]
pub fn found(parsers: &[Parser; 3], input: &[u8]) -> Option<Data> {
    let [(first, fields), others @ ..] = parsers.each_ref().map(|parser| {
        let data = parser.data(input);
        let data = data.unwrap_or_else(|error| panic!("{error} on {input:02x?}"));
        // What is checked is what is read, up to the same byte, and leaves
        // out the same.
        let checked = data.as_ref().map(|data| Checked {
            end: data.end,
            left_out: Ok(data.left_out.clone()),
        });
        assert_eq!(parser.check_told(input), Ok(checked), "{input:02x?}");
        (data, parser.fields(input))
    });
    for ((data, spans), engine) in others.into_iter().zip(&Engine::ALL[1..]) {
        assert_eq!(spans, fields, "{engine:?} on {input:02x?}");
        assert_eq!(data, first, "{engine:?} on {input:02x?}");
    }
    first
}

/// How far a file is read, and its data.
#[track_caller]
pub fn whole(parsers: &[Parser; 3], input: &[u8]) -> Option<(usize, String)> {
    found(parsers, input).map(|data| (data.end, data.json))
}

/// The data of a file.
#[track_caller]
pub fn json(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    found(parsers, input).map(|data| data.json)
}

/// The bytes that these digits write.
pub fn hex(digits: &str) -> Vec<u8> {
    assert!(digits.len().is_multiple_of(2), "{digits}");
    let byte = |at| u8::from_str_radix(&digits[at..at + 2], 16).unwrap();
    (0..digits.len()).step_by(2).map(byte).collect()
}

/// The parsers of a description that is in a file.
#[track_caller]
pub fn loaded(description: &Path, root: &Path) -> [Parser; 3] {
    Engine::ALL.map(|engine| {
        Parser::load(description, root, engine).unwrap_or_else(|error| panic!("{error}"))
    })
}

/// The directory of the submodules of Kaitai Struct, when its suite and its
/// gallery are both there.
pub fn kaitai() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai");
    if !root.join("tests/formats").is_dir() || !root.join("formats/image").is_dir() {
        eprintln!("skipped: no suite and gallery of Kaitai Struct (git submodule update --init)");
        return None;
    }
    Some(root)
}

/// The data of a file of the suite, read with a description of the suite.
#[track_caller]
pub fn of_suite(kaitai: &Path, description: &str, file: &str) -> Option<String> {
    let formats = kaitai.join("tests/formats");
    let parsers = loaded(&formats.join(format!("{description}.ksy")), &formats);
    json(&parsers, &source(kaitai, file))
}

/// The bytes of a file of the suite.
#[track_caller]
pub fn source(kaitai: &Path, file: &str) -> Vec<u8> {
    let path = kaitai.join("tests/src").join(file);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// A description of the gallery and a file of the corpus, when both are
/// there.
#[track_caller]
pub fn of_corpus(description: &str, file: &str) -> Option<([Parser; 3], Vec<u8>)> {
    let formats = kaitai()?.join("formats");
    let Some(store) = std::env::var_os("TRAME_CORPUS_STORE").map(PathBuf::from) else {
        eprintln!("skipped: no store of the corpus (set TRAME_CORPUS_STORE to its directory)");
        return None;
    };
    let parsers = loaded(&formats.join(description), &formats);
    Some((parsers, std::fs::read(store.join(file)).unwrap()))
}
