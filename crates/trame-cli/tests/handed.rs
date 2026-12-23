//! Values that one structure needs from another, read by every engine: the
//! library gives the same data on the same bytes, whichever ran.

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

fn sample(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../trame-core/tests/data/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

/// A quotient that a structure gives back, and one that it is handed: the
/// part is as long as 8 divided by the first byte says when its flag is
/// up, and `x` as long as 6 divided by the byte of the part.
const DIVIDED: &str = "
meta:
  id: t
seq:
  - id: d
    type: u1
  - id: part
    type: part
  - id: x
    size: 'part.n == 0 ? 1 : part.share'
instances:
  per:
    value: 8 / d
types:
  part:
    seq:
      - id: flag
        type: u1
      - id: body
        size: _parent.per
        if: flag != 0
      - id: n
        type: u1
    instances:
      share:
        value: 6 / n
";

#[test]
fn every_engine_divides_what_is_handed_and_fails_by_zero_only_where_it_is_used() {
    let parsers = parsers(DIVIDED);
    assert_eq!(
        agreed(&parsers, b"\x04\x01ab\x03cd").as_deref(),
        Some(r#"{"d":4,"part":{"flag":1,"body":"6162","n":3},"x":"6364"}"#)
    );
    // Neither quotient is used.
    assert_eq!(
        agreed(&parsers, b"\x00\x00\x00c").as_deref(),
        Some(r#"{"d":0,"part":{"flag":0,"n":0},"x":"63"}"#)
    );
    // The one handed down is, by zero.
    assert_eq!(agreed(&parsers, b"\x00\x01ab\x03cd"), None);
    // The one given back is, by zero, were it not for the `?:`.
    assert_eq!(
        agreed(&parsers, b"\x08\x01a\x00c").as_deref(),
        Some(r#"{"d":8,"part":{"flag":1,"body":"61","n":0},"x":"63"}"#)
    );
}

/// The frames of a sound file, each as long as the bytes of a second
/// divided by the frames of a second.
const WAV: &str = "
meta:
  id: t
  endian: le
seq:
  - id: head
    size: 20
  - id: fmt
    type: fmt
    size: 16
  - id: data_id
    contents: data
  - id: len_data
    type: u4
  - id: frames
    size: fmt.frame
    repeat: expr
    repeat-expr: len_data / fmt.frame
types:
  fmt:
    seq:
      - id: format
        type: u2
      - id: channels
        type: u2
      - id: rate
        type: u4
      - id: bytes_per_second
        type: u4
    instances:
      frame:
        value: bytes_per_second / rate
";

#[test]
fn every_engine_cuts_a_real_sound_file_in_frames() {
    let parsers = parsers(WAV);
    let wav = sample("tiny.wav");
    let data = agreed(&parsers, &wav).expect("no match");
    let frames = r#""frames":["0000ffff","e80318fc","ff7f0080","0c00f4ff"]}"#;
    assert!(data.ends_with(frames), "{data}");
    // A rate of zero: no frame can be cut.
    let mut silent = wav.clone();
    silent[24..28].fill(0);
    assert_eq!(agreed(&parsers, &silent), None);
}

/// An archive read from its end: where the last record starts is the
/// size of the file less the sizes of its two fields, asked of the
/// instance that reads it; the first member is as long as its type,
/// whose first field takes no byte and is there under a condition.
const ZIP: &str = "
meta:
  id: t
  endian: le
instances:
  ofs_end:
    value: _io.size - end.magic._sizeof - end.body._sizeof
  end:
    pos: ofs_end
    type: end
  first:
    pos: 0
    type: member
types:
  end:
    seq:
      - id: magic
        contents: [0x50, 0x4b, 5, 6]
      - id: body
        size: 18
  member:
    seq:
      - size: 0
        if: start < 0
      - id: magic
        contents: [0x50, 0x4b, 3, 4]
      - id: head
        size: 14
      - id: len_packed
        type: u4
      - id: len_plain
        type: u4
      - id: len_name
        type: u2
      - id: len_extra
        type: u2
    instances:
      start:
        value: _io.pos
      body:
        pos: start + _sizeof + len_name + len_extra
        size: len_packed
";

#[test]
fn every_engine_reads_a_real_archive_by_the_sizes_of_what_is_there() {
    let parsers = parsers(ZIP);
    let data = agreed(&parsers, &sample("tiny.zip")).expect("no match");
    assert_eq!(
        data,
        concat!(
            r#"{"end":{"magic":"504b0506","body":"000000000200020"#,
            r#"07b0000007d0000000000"},"first":{"magic":"504b0304","#,
            r#""head":"1400000000000000210"#,
            r#"0c9f6b5b0","len_packed":13,"len_plain":13,"len_name":9,"#,
            r#""len_extra":0,"body":"68656c6c6f2c207472616d650a"}}"#
        )
    );
}
