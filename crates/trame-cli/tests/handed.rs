//! Values that one structure needs from another, or from itself at
//! another time, read by every engine: the library gives the same data
//! on the same bytes, whichever ran.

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
        Some(r#"{"d":4,"part":{"flag":1,"body":"6162","n":3,"share":2},"x":"6364","per":2}"#)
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
        Some(r#"{"d":8,"part":{"flag":1,"body":"61","n":0},"x":"63","per":1}"#)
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
            r#"{"ofs_end":248,"end":{"magic":"504b0506","body":"000000000200020"#,
            r#"07b0000007d0000000000"},"first":{"magic":"504b0304","#,
            r#""head":"1400000000000000210"#,
            r#"0c9f6b5b0","len_packed":13,"len_plain":13,"len_name":9,"#,
            r#""len_extra":0,"start":0,"body":"68656c6c6f2c207472616d650a"}}"#
        )
    );
}

/// The data of these bytes and the instances left out of them, which
/// every engine gives.
fn told(parsers: &[Parser; 3], input: &[u8]) -> String {
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.data(input).unwrap().expect("no match"));
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    let mut out = first.json;
    for left in first.left_out {
        out.push_str(&format!("; {left}"));
    }
    out
}

/// A part that is read before the byte it asks for, by an instance that
/// nothing asks for where sequences are read; and an array whose elements
/// ask for its size both ways: so far for a field, in the end for an
/// instance.
const LATER: &str = "
meta:
  id: t
seq:
  - id: a
    type: part
  - id: n
    type: u1
  - id: items
    type: item
    repeat: expr
    repeat-expr: n
types:
  part:
    seq:
      - id: x
        type: u1
    instances:
      far:
        pos: _parent.n
        type: u1
  item:
    seq:
      - id: x
        size: _parent.items.size
    instances:
      far:
        pos: _parent.items.size
        type: u1
";

#[test]
fn every_engine_hands_an_instance_what_is_read_after_its_structure() {
    let parsers = parsers(LATER);
    for parser in &parsers {
        assert!(parser.unread().is_empty(), "{:?}", parser.unread());
    }
    assert_eq!(
        told(&parsers, b"\x05\x03\x0a\x0b\x0b"),
        concat!(
            r#"{"a":{"x":5,"far":11},"n":3,"#,
            r#""items":[{"x":"","far":11},{"x":"0a","far":11},{"x":"0b0b","far":11}]}"#
        )
    );
    // No element: the place is the first byte.
    assert_eq!(
        told(&parsers, b"\x05\x00"),
        r#"{"a":{"x":5,"far":5},"n":0,"items":[]}"#
    );
    assert_eq!(
        told(&parsers, b"\x05\x02\x0a"),
        r#"{"a":{"x":5,"far":10},"n":2,"items":[{"x":"","far":10},{"x":"0a","far":10}]}"#
    );
    assert_eq!(
        told(&parsers, b"\x05\x04\x0a\x0b\x0b\x0c\x0c\x0c\x0d"),
        concat!(
            r#"{"a":{"x":5,"far":11},"n":4,"items":[{"x":"","far":11},"#,
            r#"{"x":"0a","far":11},{"x":"0b0b","far":11},{"x":"0c0c0c","far":11}]}"#
        )
    );
    assert_eq!(agreed(&parsers, b"\x05"), None);
    assert_eq!(agreed(&parsers, b"\x05\x02"), None);
}

/// A sound file whose format has two instances read in the stream of the
/// data, a field that comes after the format.
const FRAMES: &str = "
meta:
  id: t
  endian: le
seq:
  - id: head
    size: 16
  - id: len_fmt
    type: u4
  - id: fmt
    type: fmt
    size: len_fmt
  - id: data_id
    contents: data
  - id: len_data
    type: u4
  - id: data
    type: frames
    size: len_data
types:
  fmt:
    seq:
      - id: head
        size: 12
      - id: frame
        type: u2
      - id: bits
        type: u2
    instances:
      first:
        io: _parent.data._io
        pos: 0
        size: frame
      last:
        io: _parent.data._io
        pos: _parent.len_data - frame
        size: frame
  frames:
    seq:
      - id: all
        size-eos: true
";

#[test]
fn every_engine_reads_frames_of_a_real_sound_file_from_its_format() {
    let parsers = parsers(FRAMES);
    let wav = sample("tiny.wav");
    let data = told(&parsers, &wav);
    let fmt = r#""frame":4,"bits":16,"first":"0000ffff","last":"0c00f4ff"}"#;
    assert!(data.contains(fmt), "{data}");
    // Frames longer than the data: the file is without both, whichever
    // engine reads it.
    let mut long = wav.clone();
    long[32] = 17;
    let data = told(&parsers, &long);
    assert!(data.contains(r#""frame":17,"bits":16},"#), "{data}");
    assert!(data.contains("; fmt/first (t::fmt/first): "), "{data}");
    assert!(data.contains("; fmt/last (t::fmt/last): "), "{data}");
}

/// The chunks of a picture, each with the body of the chunk after it,
/// which is as long as that chunk says: the last has none, and is told
/// by the size of the array.
const CHUNKS: &str = "
meta:
  id: t
  endian: be
seq:
  - id: magic
    size: 8
  - id: chunks
    type: chunk(_index, _io.pos)
    repeat: eos
types:
  chunk:
    params:
      - id: idx
        type: s4
      - id: ofs
        type: s4
    seq:
      - id: len
        type: u4
      - id: kind
        type: str
        size: 4
        encoding: ASCII
      - id: body
        size: len
      - id: crc
        type: u4
    instances:
      next:
        pos: ofs + len + 20
        size: _parent.chunks[idx + 1].len
        if: idx != _parent.chunks.size - 1
";

#[test]
fn every_engine_gives_each_chunk_of_a_real_picture_the_one_after_it() {
    let parsers = parsers(CHUNKS);
    let data = "78da636060646266616563e760e0e4e2e6e1e5e3171004000401009a";
    assert_eq!(
        told(&parsers, &sample("tiny.png")),
        format!(
            concat!(
                r#"{{"magic":"89504e470d0a1a0a","chunks":[{{"len":13,"kind":"IHDR","#,
                r#""body":"00000003000000020802000000","crc":303493453,"#,
                r#""next":"{data}"}},{{"len":28,"kind":"IDAT","body":"{data}","#,
                r#""crc":4238922739,"next":""}},{{"len":0,"kind":"IEND","#,
                r#""body":"","crc":2923585666}}]}}"#
            ),
            data = data
        )
    );
}

/// Parts read until one that is not there, or the fourth: a part ends
/// where the next one starts, and the last one where the file ends.
const PARTS: &str = "
meta:
  id: t
seq:
  - id: parts
    type: part(_index)
    repeat: until
    repeat-until: _index >= 3 or not _.present
types:
  part:
    params:
      - id: idx
        type: u1
    seq:
      - id: ofs
        type: u1
    instances:
      present:
        value: ofs != 0
      is_last:
        value: (idx == _parent.parts.size - 1) or (not _parent.parts[idx + 1].present)
        if: present
      len:
        value: 'is_last ? _root._io.size - ofs : _parent.parts[idx + 1].ofs - ofs'
        if: present
      body:
        pos: ofs
        size: len
        if: present
";

#[test]
fn every_engine_ends_the_last_part_where_the_file_ends() {
    let parsers = parsers(PARTS);
    assert_eq!(
        told(&parsers, b"\x04\x06\x00\xff\xaa\xbb\xcc\xdd"),
        concat!(
            r#"{"parts":[{"ofs":4,"present":true,"is_last":false,"len":2,"body":"aabb"},"#,
            r#"{"ofs":6,"present":true,"is_last":true,"len":2,"body":"ccdd"},"#,
            r#"{"ofs":0,"present":false}]}"#
        )
    );
    assert_eq!(
        told(&parsers, b"\x04\x05\x06\x07\xaa\xbb\xcc\xdd"),
        concat!(
            r#"{"parts":[{"ofs":4,"present":true,"is_last":false,"len":1,"body":"aa"},"#,
            r#"{"ofs":5,"present":true,"is_last":false,"len":1,"body":"bb"},"#,
            r#"{"ofs":6,"present":true,"is_last":false,"len":1,"body":"cc"},"#,
            r#"{"ofs":7,"present":true,"is_last":true,"len":1,"body":"dd"}]}"#
        )
    );
    // Parts that go backwards, or past the end: left out, the same by
    // every engine.
    let back = told(&parsers, b"\x07\x04\x00\xff\xaa\xbb\xcc\xdd");
    let read = concat!(
        r#"{"parts":[{"ofs":7,"present":true,"is_last":false,"len":-3},"#,
        r#"{"ofs":4,"present":true,"is_last":true,"len":4,"body":"aabbccdd"},"#,
        r#"{"ofs":0,"present":false}]}"#
    );
    assert!(back.starts_with(read), "{back}");
    assert!(back.contains("; parts/0/body (t::part/body): "), "{back}");
}

/// Offsets, one more than there are bodies: a body goes from its offset
/// to the next one, which the element after it holds.
const OFFSETS: &str = "
meta:
  id: t
  endian: le
seq:
  - id: num
    type: u2
  - id: items
    type: item(_index, _index < num)
    repeat: expr
    repeat-expr: num + 1
types:
  item:
    params:
      - id: idx
        type: s4
      - id: has_body
        type: bool
    seq:
      - id: ofs
        type: u2
    instances:
      len:
        value: _parent.items[idx + 1].ofs - ofs
        if: has_body
      body:
        pos: ofs
        size: len
        if: has_body
";

#[test]
fn every_engine_reads_a_long_array_of_elements_that_ask_for_the_next() {
    let parsers = parsers(OFFSETS);
    let count = 1500_usize;
    let first = 2 + 2 * (count + 1);
    let mut input = (count as u16).to_le_bytes().to_vec();
    for at in 0..=count {
        input.extend(((first + 2 * at) as u16).to_le_bytes());
    }
    for at in 0..count {
        input.extend([(at % 251) as u8, (at % 7) as u8]);
    }
    let mut wanted = format!(r#"{{"num":{count},"items":["#);
    for at in 0..count {
        let (ofs, body) = (first + 2 * at, (at % 251, at % 7));
        let body = format!("{:02x}{:02x}", body.0, body.1);
        wanted.push_str(&format!(r#"{{"ofs":{ofs},"len":2,"body":"{body}"}},"#));
    }
    wanted.push_str(&format!(r#"{{"ofs":{}}}]}}"#, first + 2 * count));
    assert_eq!(told(&parsers, &input), wanted);
}

/// Names read in a stream that an instance reads, where rows of another
/// instance say.
const NAMES: &str = "
meta:
  id: t
seq:
  - id: header
    type: head
types:
  head:
    seq:
      - id: n
        type: u1
      - id: idx
        type: u1
    instances:
      rows:
        pos: 2
        type: row
        repeat: expr
        repeat-expr: n
      names:
        pos: rows[idx].ofs
        size: rows[idx].len
        type: strs
  row:
    seq:
      - id: ofs_name
        type: u1
      - id: ofs
        type: u1
      - id: len
        type: u1
    instances:
      name:
        io: _root.header.names._io
        pos: ofs_name
        type: strz
        encoding: ASCII
  strs:
    seq:
      - id: all
        size-eos: true
";

#[test]
fn every_engine_reads_names_in_a_stream_that_waits_for_its_rows() {
    let parsers = parsers(NAMES);
    assert_eq!(
        told(&parsers, b"\x02\x01\x00\x08\x02\x03\x08\x06AB\0CD\0"),
        concat!(
            r#"{"header":{"n":2,"idx":1,"rows":[{"ofs_name":0,"ofs":8,"len":2,"#,
            r#""name":"AB"},{"ofs_name":3,"ofs":8,"len":6,"name":"CD"}],"#,
            r#""names":{"all":"414200434400"}}}"#
        )
    );
    // No row for the stream: every engine leaves the same out.
    let none = told(&parsers, b"\x02\x05\x00\x08\x02\x03\x08\x06AB\0CD\0");
    assert!(
        none.contains("; header/rows/0/name (t::row/name): "),
        "{none}"
    );
    assert!(
        none.contains("; header/rows/1/name (t::row/name): "),
        "{none}"
    );
}
