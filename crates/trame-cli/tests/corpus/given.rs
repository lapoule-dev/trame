//! The bytes of a file that fields explain, by what the reference engine
//! finds: with descriptions, and with plans written by hand where some are
//! decoded before they are read, or are made by the run.

use trame_cli::corpus::read::given;
use trame_core::model::Library;
use trame_core::plan::build::*;
use trame_core::plan::{self, Codec, Decoder, Num, Op, Parsed, Plan, Rule, Span};

use crate::fixture;

const A: u32 = 0;
const B: u32 = 1;

fn xor(key: i64) -> Decoder {
    Decoder::Xor(Num::Const(key))
}

/// What a plan of one rule finds in these bytes.
fn found(body: Op, input: &[u8]) -> Parsed {
    let rule = Rule {
        name: String::new(),
        params: 0,
        slots: 2,
        body,
        gives: Vec::new(),
    };
    let plan = Plan {
        rules: vec![rule],
        fields: vec!["a".into(), "b".into()],
    };
    plan::run(&plan, input).unwrap().expect("no match")
}

fn counted(body: Op, input: &[u8]) -> u64 {
    given(&found(body, input))
}

#[test]
fn bytes_that_are_decoded_are_given_when_all_they_decode_to_is() {
    // Two bytes as they stand, then four that are decoded.
    let read = |inside: Op| seq([field(A, skip(2)), sub(4, decode(xor(0x20), inside))]);
    let input = b"..WARP!";
    assert_eq!(counted(read(field(B, skip(Num::Left))), input), 6);
    let both = seq([field(A, lit(b"wa")), field(B, lit(b"rp"))]);
    assert_eq!(counted(read(both), input), 6);
    // One byte of the four that no field holds: none of the four bytes
    // they were decoded from is the byte of a field.
    let short = seq([field(B, lit(b"war")), skip(Num::Left)]);
    assert_eq!(counted(read(short), input), 2);
    // No field at all in what is decoded.
    assert_eq!(counted(read(skip(Num::Left)), input), 2);
    // A place of a stream is not a byte of the file: the fields of two
    // bytes that decode to four give the two.
    let hex = decode(Decoder::Codec(Codec::Hex), field(B, skip(Num::Left)));
    assert_eq!(counted(seq([sub(8, hex), skip(1)]), b"77617270!"), 8);
}

#[test]
fn a_stream_in_a_stream_gives_the_bytes_of_the_file_only_when_both_are_whole() {
    // Hexadecimal digits of bytes of which the last two are xored.
    let nested = |first: Op, last: Op| {
        let inner = seq([first, decode(xor(1), last)]);
        seq([lit(b"#"), decode(Decoder::Codec(Codec::Hex), inner)])
    };
    let input = b"#77617270";
    let whole = nested(field(A, lit(b"wa")), field(B, lit(b"sq")));
    assert_eq!(counted(whole, input), 8);
    // The inner stream is not given whole: the outer one is not either.
    let inner_short = nested(field(A, lit(b"wa")), seq([field(B, lit(b"s")), skip(1)]));
    assert_eq!(counted(inner_short, input), 0);
    // The inner stream is whole, and the outer one is not.
    let outer_short = nested(skip(2), field(B, lit(b"sq")));
    assert_eq!(counted(outer_short, input), 0);
}

#[test]
fn what_was_decoded_and_left_gives_nothing_and_bytes_count_once() {
    // A stream whose fields were given up, then the same bytes as they
    // stand.
    let tried = choice([
        seq([decode(xor(1), field(A, skip(Num::Left))), fail()]),
        field(B, skip(1)),
    ]);
    assert_eq!(counted(tried, b"ab"), 1);
    // The same bytes decoded twice, and read once as they stand.
    let again = |inside: Op| at(0, 2, decode(xor(1), inside));
    let twice = seq([
        again(field(A, skip(Num::Left))),
        again(field(A, skip(Num::Left))),
        field(B, skip(3)),
    ]);
    assert_eq!(counted(twice, b"abcd"), 3);
    // Eight bytes that decode to none, `zlib.compress(b"")` of Python 3:
    // they are given when a field is read there, and not otherwise.
    let empty = b"\x78\x9c\x03\x00\x00\x00\x00\x01!";
    let none = |inside: Op| seq([sub(8, decode(Decoder::Codec(Codec::Zlib), inside)), skip(1)]);
    assert_eq!(counted(none(field(A, skip(Num::Left))), empty), 8);
    assert_eq!(counted(none(skip(Num::Left)), empty), 0);
}
#[test]
fn bytes_that_are_made_give_no_byte_of_the_file() {
    let body = seq([
        field(0, lit(b"ab")),
        make([decimal(1234)], [], 0, 1),
        make([], [], 0, 1),
        lit(b"cd"),
    ]);
    let mut parsed = found(body, b"abcd");
    assert_eq!((parsed.streams.len(), given(&parsed)), (2, 2));
    // Nor do fields that hold all of them, were there any.
    for stream in &parsed.streams {
        parsed.spans.push(Span {
            start: stream.start,
            end: stream.start + stream.bytes.len() as u64,
            field: 0,
            inside: 0,
        });
    }
    assert_eq!(given(&parsed), 2);
}

/// Bytes read twice, bytes read elsewhere and bytes no field has.
const OVERLAPPING: &str = "\
meta:
  id: overlapping
seq:
  - id: inner
    type: pair
  - id: skipped
    size: 0
instances:
  again:
    pos: 1
    size: 2
  last:
    pos: _io.size - 1
    type: u1
types:
  pair:
    seq:
      - id: a
        type: u1
      - id: b
        type: u1
";

/// The bytes a reference run of a description gives to a field.
fn described(description: &str, input: &[u8]) -> u64 {
    let library = Library::alone(trame_ksy::import::import(description).unwrap());
    let parser = trame_cli::Parser::new(&library, trame_cli::Engine::Reference).unwrap();
    given(&parser.fields(input).unwrap().unwrap())
}

#[test]
fn a_byte_that_only_a_structure_covers_is_given_to_no_field() {
    let padded = "\
meta:
  id: padded
seq:
  - id: inner
    type: one
    size: 3
types:
  one:
    seq:
      - id: a
        type: u1
";
    assert_eq!(described(padded, b"abc"), 1);
}

#[test]
fn a_byte_given_to_two_fields_counts_once() {
    let count = |input: &[u8]| described(OVERLAPPING, input);
    // Bytes 0 and 1 in the structure, 1 and 2 again, and the last.
    assert_eq!(count(b"abcdef"), 4);
    assert_eq!(count(b"abc"), 3);
}

#[test]
fn a_file_read_elsewhere_to_the_last_byte_is_explained_whole() {
    let fixture = fixture(&[("t/overlapping.ksy", "o", b"abcd")]);
    fixture.describe("t/overlapping.ksy", OVERLAPPING);
    let ran = fixture.read();
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    ran.has("| `t/overlapping.ksy` | `o` | 4 | part: 2 | part: 2 | yes | same | 4 |");
    ran.has("- Explained whole: 1 of 1 files that match and are at most 1 MiB");
}
