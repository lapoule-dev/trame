//! Why a file is not what a structure says, in words, where no test
//! looked: how a class of bytes is told when it is half of them.

use trame_cli::{Engine, Parser};
use trame_core::model::{Attr, Library, Text, Type, What};
use trame_core::plan::ByteSet;

/// A real file: the samples of `trame-core`.
fn sample(name: &str) -> Vec<u8> {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../trame-core/tests/data");
    std::fs::read(format!("{data}/{name}")).unwrap()
}

/// Why a file does not start with a byte of this class, as the command
/// says it.
fn said(set: ByteSet, file: &str) -> Vec<String> {
    let input = &sample(file);
    let run = Text::Run {
        set,
        min: 1,
        max: None,
    };
    let text = Attr {
        id: Some("text".into()),
        ..Attr::new(What::Text(run))
    };
    let library = Library::alone(Type {
        id: "t".into(),
        seq: vec![text],
        ..Type::default()
    });
    let parser = Parser::new(&library, Engine::Reference);
    let parser = parser.unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(parser.check(input), Ok(None));
    parser.explain(input).unwrap().expect("a reason").lines()
}

/// A class is told by the bytes it leaves out when those are fewer than
/// the bytes it holds, and by the bytes it holds otherwise.
#[test]
fn a_class_of_half_the_bytes_is_told_by_the_bytes_it_holds() {
    // A real PNG starts with a byte that is not ASCII, so that a transfer
    // that keeps seven bits shows.
    let ascii = ByteSet::span(0x00, 0x7f);
    assert_eq!(ascii.len(), 128);
    assert_eq!(
        said(ascii, "tiny.png"),
        ["at byte 0, in text: the byte 89 is not one of [00-7f]"]
    );
    // And a real JSON file with one that is: the other half.
    assert_eq!(
        said(ascii.inverted(), "sample.json"),
        ["at byte 0, in text: the byte 7b is not one of [80-ff]"]
    );
    // One byte fewer is told the same way, and one more by what is left
    // out.
    assert_eq!(
        said(ByteSet::span(0x00, 0x7e), "tiny.png"),
        ["at byte 0, in text: the byte 89 is not one of [00-7e]"]
    );
    assert_eq!(
        said(ByteSet::span(0x00, 0x7f).and_bytes(&[0xff]), "tiny.png"),
        ["at byte 0, in text: the byte 89 is not one of every byte but [80-fe]"]
    );
}
