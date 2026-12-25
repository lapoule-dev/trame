//! Batches of files of one format, made from fixed seeds: what the bench
//! `batch` times, and the test that holds the values given for them.

use trame_core::model::Library;
use trame_ksy::import::import;

use super::formats::{BASE64, Format, JPEG};
use super::inputs::{base64_text, jpeg_file, noise};

/// How many files a batch has.
pub const FILES: usize = 20;

/// MP3: what stands before the sound, and its frames, each with all that its
/// four bytes say, how long it is, and its bytes.
const MP3: &str = "
meta: {id: mp3, endian: be}
seq:
  - {id: tag, type: tag}
  - {id: frames, type: frame, repeat: eos}
types:
  tag:
    seq:
      - {id: magic, contents: ID3}
      - {id: version, type: u2}
      - {id: flags, type: u1}
      - {id: sizes, type: u1, repeat: expr, repeat-expr: 4}
      - {id: body, size: '(sizes[0] << 21) + (sizes[1] << 14) + (sizes[2] << 7) + sizes[3]'}
  frame:
    seq:
      - {id: sync, type: b11, valid: 0x7ff}
      - {id: version, type: b2, valid: 3}
      - {id: layer, type: b2, valid: 1}
      - {id: bare, type: b1}
      - {id: bitrate, type: b4, valid: {min: 1, max: 14}}
      - {id: rate, type: b2, valid: {max: 2}}
      - {id: padded, type: b1}
      - {id: private, type: b1}
      - {id: mode, type: b2, enum: mode}
      - {id: mode_extension, type: b2}
      - {id: copyright, type: b1}
      - {id: original, type: b1}
      - {id: emphasis, type: b2}
      - {id: body, size: len - 4}
    instances:
      kilobits: {value: '[0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320][bitrate]'}
      hertz: {value: '[44100, 48000, 32000][rate]'}
      len: {value: '144000 * kilobits / hertz + (padded ? 1 : 0)'}
enums:
  mode: {0: stereo, 1: joint, 2: dual, 3: mono}
";

/// Avro: the header, and the blocks with their records, for one schema. The
/// types `long`, `text` and `bytes` are those of the format; `record` is what
/// [`SCHEMA`] says.
const AVRO: &str = "
meta: {id: avro, endian: le}
seq:
  - {id: magic, contents: [Obj, 1]}
  - {id: metadata, type: entries, repeat: until, repeat-until: _.count.value == 0}
  - {id: sync, size: 16}
  - {id: blocks, type: block, repeat: eos}
types:
  long:
    seq:
      - {id: groups, type: u1, repeat: until, repeat-until: _ < 128}
    instances:
      raw:
        value: >-
          (groups[0] & 127)
          + (groups.size > 1 ? (groups[1] & 127) << 7 : 0)
          + (groups.size > 2 ? (groups[2] & 127) << 14 : 0)
          + (groups.size > 3 ? (groups[3] & 127) << 21 : 0)
          + (groups.size > 4 ? (groups[4] & 127) << 28 : 0)
      value: {value: '(raw >> 1) ^ -(raw & 1)'}
  text:
    seq:
      - {id: len, type: long}
      - {id: value, type: str, size: len.value, encoding: UTF-8}
  bytes:
    seq:
      - {id: len, type: long}
      - {id: value, size: len.value}
  entries:
    seq:
      - {id: count, type: long}
      - {id: entries, type: entry, repeat: expr, repeat-expr: count.value}
  entry:
    seq:
      - {id: key, type: text}
      - {id: value, type: bytes}
  block:
    seq:
      - {id: count, type: long}
      - {id: len, type: long}
      - {id: records, type: records(count.value), size: len.value}
      - {id: sync, size: 16, valid: _root.sync}
  records:
    params: [{id: count, type: s8}]
    seq:
      - {id: records, type: record, repeat: expr, repeat-expr: count}
  record:
    seq:
      - {id: id, type: long}
      - {id: name, type: text}
      - {id: score, type: f8}
      - {id: count, type: long}
      - {id: live, type: u1, valid: {max: 1}}
";

/// What a record of the Avro files holds.
pub const SCHEMA: &str = concat!(
    r#"{"type":"record","name":"reading","fields":[{"name":"id","type":"long"},"#,
    r#"{"name":"name","type":"string"},{"name":"score","type":"double"},"#,
    r#"{"name":"count","type":"int"},{"name":"live","type":"boolean"}]}"#
);

/// Numbers drawn from a seed.
struct Draws(std::vec::IntoIter<u8>);

impl Draws {
    fn new(seed: u64, count: usize) -> Draws {
        Draws(noise(seed, count * 4).into_iter())
    }

    /// A number below another.
    fn below(&mut self, count: u32) -> u32 {
        let mut byte = || u32::from(self.0.next().expect("enough of them"));
        (byte() | byte() << 8 | byte() << 16 | byte() << 24) % count
    }
}

/// A sound whose frames are not all as long, after a tag of a kibibyte.
fn mp3_file(seed: u64, size: usize) -> Vec<u8> {
    const KILOBITS: [usize; 15] = [
        0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320,
    ];
    let mut out = b"ID3\x03\0\0\0\0\x08\0".to_vec();
    out.extend([0; 1024]);
    let mut draws = Draws::new(seed, size / 100 + 100);
    let bodies = noise(seed ^ 0x006d_7033, 2048);
    while out.len() < size {
        let (bitrate, padded) = (9 + draws.below(6) as usize, draws.below(2) as usize);
        out.extend([0xff, 0xfb, (bitrate << 4 | padded << 1) as u8, 0x64]);
        let body = 144_000 * KILOBITS[bitrate] / 44_100 + padded - 4;
        let from = draws.below(512) as usize;
        out.extend(&bodies[from..from + body]);
    }
    out
}

/// A number as Avro writes it: its sign last, then seven bits a byte.
fn long(value: i64, out: &mut Vec<u8>) {
    let mut left = (value << 1 ^ value >> 63) as u64;
    while left > 127 {
        out.push(left as u8 | 128);
        left >>= 7;
    }
    out.push(left as u8);
}

fn bytes(value: &[u8], out: &mut Vec<u8>) {
    long(value.len() as i64, out);
    out.extend(value);
}

/// Blocks of a hundred records, not compressed.
fn avro_file(seed: u64, size: usize) -> Vec<u8> {
    let mut out = b"Obj\x01".to_vec();
    long(2, &mut out);
    for (key, value) in [("avro.schema", SCHEMA), ("avro.codec", "null")] {
        bytes(key.as_bytes(), &mut out);
        bytes(value.as_bytes(), &mut out);
    }
    long(0, &mut out);
    let sync = noise(seed ^ 0x6176_726f, 16);
    out.extend(&sync);
    let mut draws = Draws::new(seed, size + 1000);
    while out.len() < size {
        let mut block = Vec::new();
        for _ in 0..100 {
            long(i64::from(draws.below(1 << 30)) - (1 << 29), &mut block);
            let len = 4 + draws.below(20);
            let name: Vec<u8> = (0..len).map(|_| b'a' + draws.below(26) as u8).collect();
            bytes(&name, &mut block);
            block.extend((f64::from(draws.below(100_000)) / 8.0).to_le_bytes());
            long(i64::from(draws.below(1000)), &mut block);
            block.push(draws.below(2) as u8);
        }
        long(100, &mut out);
        bytes(&block, &mut out);
        out.extend(&sync);
    }
    out
}

/// A format, and files of it that are not the same.
pub struct Batch {
    pub format: Format,
    pub files: Vec<Vec<u8>>,
}

/// The batches: some mebibytes each, or as little as shows that the bench
/// still runs.
pub fn all(quick: bool) -> Vec<Batch> {
    let (size, side) = match quick {
        true => (6 << 10, 24),
        false => (1 << 20, 512),
    };
    let batch = |title, source: &str, gives, file: &dyn Fn(usize) -> Vec<u8>| {
        let library = Library::alone(import(source).expect("a description"));
        let mut files: Vec<Vec<u8>> = (0..FILES).map(file).collect();
        let input = files[0].clone();
        // Not all of one size, as the files of a directory.
        files.rotate_left(FILES / 2);
        Batch {
            format: Format::new(title, library, input, gives),
            files,
        }
    };
    let grown = |at: usize, size: usize| size / 2 + size * at / FILES;
    vec![
        batch(
            "MP3",
            MP3,
            "each frame with what its header says, how long it is and its bytes",
            &|at| mp3_file(at as u64 + 1, grown(at, size)),
        ),
        batch(
            "JPEG",
            JPEG,
            "each segment up to the scan with its marker, length and bytes; the header in full; the scan as bytes",
            &|at| jpeg_file(grown(at, side) & !7),
        ),
        batch("Base64", BASE64, "the bytes decoded", &|at| {
            base64_text(grown(at, size) & !3)
        }),
        batch(
            "Avro",
            AVRO,
            "the header; each record with its fields, each number with the bytes that write it",
            &|at| avro_file(at as u64 + 1, grown(at, size)),
        ),
    ]
}
