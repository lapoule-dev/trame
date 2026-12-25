//! The formats whose values are timed, and the bytes they are read from:
//! shared by the bench, and by the test that holds the values against those
//! of the parsers they are timed next to.
//!
//! JSON and YAML are structures of the model. The others are descriptions
//! written here, for what each other parser gives.

use std::hint::black_box;

use trame_cli::{Engine, Event, Parser};
use trame_codec::{Codec, Settings, decode, encode};
use trame_core::model::{Attr, Library, Meaning, Repeat, Text, Type, What, known};
use trame_core::plan::{BothWays, ByteSet, Functions};
use trame_ksy::import::import;

use super::inputs::{
    ascii_text, base64_text, jpeg_file, json_text, png_file, sizes, wav_file, yaml_text,
};

/// PNG: its chunks, and what the first of them says of the image.
const PNG: &str = "
meta: {id: png, endian: be}
seq:
  - {id: magic, contents: [0x89, PNG, 0x0d, 0x0a, 0x1a, 0x0a]}
  - {id: chunks, type: chunk, repeat: eos}
types:
  chunk:
    seq:
      - {id: len, type: u4}
      - {id: kind, type: str, size: 4, encoding: ASCII}
      - id: body
        size: len
        type:
          switch-on: kind
          cases: {'\"IHDR\"': header}
      - {id: crc, type: u4}
  header:
    seq:
      - {id: width, type: u4}
      - {id: height, type: u4}
      - {id: depth, type: u1}
      - {id: color, type: u1, enum: color}
      - {id: compression, type: u1}
      - {id: filter, type: u1}
      - {id: interlaced, type: u1}
enums:
  color: {0: grey, 2: rgb, 3: indexed, 4: grey_alpha, 6: rgba}
";

/// JPEG: its segments up to the scan, and the scan.
pub const JPEG: &str = "
meta: {id: jpeg, endian: be}
seq:
  - {id: start, contents: [0xff, 0xd8]}
  - {id: segments, type: segment, repeat: until, repeat-until: _.marker == marker::scan}
  - {id: scan, size-eos: true}
types:
  segment:
    seq:
      - {id: magic, contents: [0xff]}
      - {id: marker, type: u1, enum: marker}
      - {id: len, type: u2}
      - id: body
        size: len - 2
        type:
          switch-on: marker
          cases: {marker::frame: frame}
  frame:
    seq:
      - {id: depth, type: u1}
      - {id: height, type: u2}
      - {id: width, type: u2}
      - {id: components, type: u1}
      - {id: tables, size-eos: true}
enums:
  marker: {0xc0: frame, 0xda: scan}
";

/// RIFF: a sound, its format and its samples, each a number.
const WAV: &str = "
meta: {id: wav, endian: le}
seq:
  - {id: magic, contents: RIFF}
  - {id: len, type: u4}
  - {id: body, type: body, size: len}
types:
  body:
    seq:
      - {id: magic, contents: WAVE}
      - {id: chunks, type: chunk, repeat: eos}
  chunk:
    seq:
      - {id: kind, type: str, size: 4, encoding: ASCII}
      - {id: len, type: u4}
      - id: body
        size: len
        type:
          switch-on: kind
          cases: {'\"fmt \"': format, '\"data\"': samples}
  format:
    seq:
      - {id: tag, type: u2}
      - {id: channels, type: u2}
      - {id: rate, type: u4}
      - {id: bytes_per_second, type: u4}
      - {id: block, type: u2}
      - {id: bits, type: u2}
  samples:
    seq:
      - {id: samples, type: s2, repeat: eos}
";

/// Base64, decoded by the codec of this repository.
pub const BASE64: &str = "
meta: {id: base64}
seq:
  - {id: data, size-eos: true, process: base64}
";

/// Lines of ASCII: the list of them, each a text without its end.
fn lines() -> Library {
    let run = |min| {
        What::Text(Text::Run {
            set: ByteSet::span(0x20, 0x7e).and_bytes(b"\t"),
            min,
            max: None,
        })
    };
    let text = |min| Attr {
        means: Some(Meaning::Text),
        ..Attr::new(run(min))
    };
    let line = vec![text(0), Attr::new(What::Magic(b"\n".to_vec()))];
    let user = What::User {
        path: vec!["line".into()],
        args: Vec::new(),
    };
    // The last one may lack its end.
    let one = What::Text(Text::Choice(vec![Attr::new(user), text(1)]));
    let all = Attr {
        repeat: Some(Repeat::Many { min: 0 }),
        means: Some(Meaning::List),
        ..Attr::new(one)
    };
    let end = What::Text(Text::Not(Box::new(What::Text(Text::Run {
        set: ByteSet::EMPTY.inverted(),
        min: 1,
        max: Some(1),
    }))));
    Library::alone(Type {
        id: "lines".into(),
        seq: vec![all, Attr::new(end)],
        types: vec![Type {
            id: "line".into(),
            seq: line,
            ..Type::default()
        }],
        ..Type::default()
    })
}

/// A format, and bytes that follow it.
pub struct Format {
    pub title: &'static str,
    pub library: Library,
    pub functions: Functions,
    pub input: Vec<u8>,
    /// What the values are.
    pub gives: &'static str,
}

impl Format {
    pub fn new(
        title: &'static str,
        library: Library,
        input: Vec<u8>,
        gives: &'static str,
    ) -> Format {
        let from_text = |bytes: &[u8]| {
            let mut out = Vec::new();
            let used = decode(Codec::Base64, bytes, bytes.len(), &mut out);
            used.map(|_| out).map_err(|error| error.to_string())
        };
        let to_text = |bytes: &[u8]| {
            let mut out = Vec::new();
            let made = encode(Codec::Base64, bytes, &Settings::default(), &mut out);
            made.map(|()| out).map_err(|error| error.to_string())
        };
        let base64 = BothWays(from_text, to_text);
        Format {
            title,
            library,
            functions: Functions::new().with("base64", move |_| Ok(Box::new(base64))),
            input,
            gives,
        }
    }

    pub fn parser(&self, engine: Engine) -> Parser {
        Parser::new_with(&self.library, &[], engine, &self.functions)
            .unwrap_or_else(|error| panic!("{}: {error}", self.title))
    }
}

/// The formats, each with the input that the bench of plans times it on.
pub fn all(quick: bool) -> Vec<Format> {
    let described = |source: &str| Library::alone(import(source).expect("a description"));
    let (size, side) = sizes(quick);
    vec![
        Format::new(
            "JSON, compact",
            known::json(),
            json_text(size, false),
            "the tree: numbers converted, escapes resolved, UTF-8 validated",
        ),
        Format::new(
            "JSON, indented",
            known::json(),
            json_text(size, true),
            "the tree: numbers converted, escapes resolved, UTF-8 validated",
        ),
        Format::new(
            "YAML, block style",
            known::yaml(),
            yaml_text(size),
            "the tree: scalars resolved by the core schema; block style only",
        ),
        Format::new(
            "PNG",
            described(PNG),
            png_file(side),
            "each chunk with its length, kind, bytes and checksum, not verified; the header in full",
        ),
        Format::new(
            "JPEG",
            described(JPEG),
            jpeg_file(side),
            "each segment up to the scan with its marker, length and bytes; the header in full; the scan as bytes",
        ),
        Format::new(
            "WAV",
            described(WAV),
            wav_file(size / 2),
            "each chunk; the format in full; every sample as a number",
        ),
        Format::new(
            "Lines of ASCII",
            lines(),
            ascii_text(size),
            "the list of the lines, each a text, checked as printable ASCII",
        ),
        Format::new(
            "Base64",
            described(BASE64),
            base64_text(size),
            "the bytes decoded",
        ),
    ]
}

/// Reads each value of a file, one after the other, and gives how many parts
/// they are told in: none is kept.
pub fn told(parser: &Parser, input: &[u8]) -> usize {
    let fields = parser.fields(input).unwrap().expect("a match");
    let mut count = 0;
    let told = parser.told(input, &fields);
    let read = told.each(|event| {
        count += 1;
        match event {
            // They are told where they are: those of a sound are read here.
            Event::Column(column) => drop(black_box(column.numbers::<i16>())),
            event => drop(black_box(event)),
        }
    });
    assert!(read.unwrap().is_empty(), "some value is not told");
    count
}
