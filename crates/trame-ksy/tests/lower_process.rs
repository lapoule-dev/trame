//! `process`: fields whose bytes are decoded before they are read, lowered
//! to plans, and the plans run on bytes by the reference engine.
//!
//! The bytes were made with Python 3: `bytes(b ^ key ...)` for xor, shifts
//! of each byte for the rotations, and `zlib.compress(bytes, 9)`.

use trame_core::expr::Expr;
use trame_core::json::json;
use trame_core::lower::{Lowered, Unsupported, lower};
use trame_core::model::{Library, Process};
use trame_core::plan::build::{decode, field, keep, prim as number, set, skip, slot, sub};
use trame_core::plan::{self, Codec, Decoder, Num, Op};
use trame_core::prim::Prim;
use trame_ksy::import::import;

/// 13 bytes of text, and their hexadecimal digits.
const TEXT: &[u8] = b"warp and weft";
const TEXT_HEX: &str = "7761727020616e642077656674";

/// `TEXT` xored with 0x5a, and with 0x10, 0x20 and 0x30 in turn.
const XORED: &[u8] = b"\x2d\x3b\x28\x2a\x7a\x3b\x34\x3e\x7a\x2d\x3f\x3c\x2e";
const XORED_BY_THREE: &[u8] = b"\x67\x41\x42\x60\x00\x51\x7e\x44\x10\x67\x45\x56\x64";

/// `TEXT` with each byte rotated right by 3 bits, and left by 3 bits.
const TO_THE_RIGHT: &[u8] = b"\xee\x2c\x4e\x0e\x04\x2c\xcd\x8c\x04\xee\xac\xcc\x8e";
const TO_THE_LEFT: &[u8] = b"\xbb\x0b\x93\x83\x01\x0b\x73\x23\x01\xbb\x2b\x33\xa3";

/// `TEXT` in zlib: 21 bytes.
const ZLIB: &[u8] = b"\x78\xda\x2b\x4f\x2c\x2a\x50\x48\xcc\x4b\x51\x28\x4f\x4d\x2b\x01\
    \x00\x22\x57\x04\xe4";

/// `TEXT` in zlib, in zlib, in zlib: 40 bytes; and in zlib twice: 29 bytes.
const THRICE: &[u8] = b"\x78\xda\x01\x1d\x00\xe2\xff\x78\xda\xab\xb8\xa5\xed\xaf\xa3\x15\
    \xe0\x71\xc6\x3b\x50\xc3\xdf\x57\x9b\x91\x41\x29\x9c\xe5\x09\x00\x4d\xa6\x06\x74\
    \xfd\x4c\x0e\xd7";
const TWICE: &[u8] = b"\x78\xda\xab\xb8\xa5\xed\xaf\xa3\x15\xe0\x71\xc6\x3b\x50\xc3\xdf\
    \x57\x9b\x91\x41\x29\x9c\xe5\x09\x00\x4d\xa6\x06\x74";

/// A gibibyte of zeros in zlib, in zlib, in zlib: 225 bytes.
const BOMB: &[u8] = b"\x78\xda\xab\xb8\xf5\xf6\x8e\xa1\xde\x52\x46\x89\xb6\x8b\xff\xdb\
    \x9c\x44\xce\x88\x68\xf5\xf2\xfa\x68\x5e\xf4\xc8\xf0\x59\xbd\x40\x6c\xa9\x93\xe6\
    \xcc\x73\xbe\x17\x6e\x77\x7a\xe5\x5b\x59\x27\x2c\xdb\xc4\x10\xd8\xb1\x82\xa5\xd0\
    \x5c\xf1\xe7\xfc\xe2\x69\x1f\xa6\xe6\xef\xb3\xa9\xff\x67\xff\x6f\xae\x4f\x5b\xe2\
    \x8c\xb8\x7d\xf1\xb6\xba\x3a\x7c\x0c\x0c\x0c\x07\x4e\xf8\xfe\x9f\x7b\xb6\xb6\x97\
    \xf1\xf0\xad\xe3\x77\xcf\xbd\xb3\x03\x0a\x19\x94\xb5\x9f\xf6\xfe\xbc\x39\xf0\xc1\
    \xdb\x84\xd2\xdb\x96\x40\x81\x84\x2f\x7a\x66\xe6\x75\x67\xec\x58\xe6\xf9\xf7\x3f\
    \x9f\xcb\x0c\x14\x71\xcb\x7f\xfa\x35\x31\x7b\x1b\xeb\x9d\xba\x98\xff\x77\x8a\xf9\
    \x81\x22\x12\x7b\xab\x0f\x02\x29\x06\x0f\x41\x1e\x20\xd9\x20\x06\xe6\x64\x40\x38\
    \x12\xc8\x9c\x51\x99\x51\x99\x51\x99\x51\x99\x51\x99\x51\x19\x42\x32\x96\x51\x71\
    \x51\x3f\x6e\x31\x9d\x8b\xf7\xf3\xaf\xe3\xbf\x9f\xf3\xf7\xd9\x75\x83\x9f\x2c\x49\
    \x69\x9b\xee\x03\x00\xd7\x44\x3b\x3e";

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}\n{source}"))
}

fn refused(source: &str) -> Vec<String> {
    match lower(&library(source)) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// The fields a plan finds in these bytes, in the order they are read, as
/// `field start..end, ...`; `no match` when it does not match.
fn spans(lowered: &Lowered, input: &[u8]) -> String {
    let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
        return "no match".into();
    };
    let spans = parsed.spans.iter().map(|span| {
        let name = &lowered.plan.fields[span.field as usize];
        format!("{name} {}..{}", span.start, span.end)
    });
    spans.collect::<Vec<_>>().join(", ")
}

/// The data a description finds in these bytes, once nothing is left
/// unread.
fn data(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new(), "{source}");
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(&lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// A description whose first type is `t`, little-endian.
fn described(rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n{rest}")
}

/// A description of one field of bytes, `buf`, with these keys.
fn of_bytes(keys: &str) -> String {
    described(&format!("seq:\n  - id: buf\n{keys}"))
}

/// The bytes of `buf` as the data gives them.
fn buf(hex: &str) -> String {
    format!(r#"{{"buf":"{hex}"}}"#)
}

fn xored(bytes: &[u8], key: u8) -> Vec<u8> {
    bytes.iter().map(|byte| byte ^ key).collect()
}

#[test]
fn bytes_are_decoded_before_they_are_the_value() {
    let source = described(
        "
seq:
  - id: buf
    size: 13
    process: xor(0x5a)
  - id: n
    type: u1
",
    );
    let found = lowered(&source);
    // What is left of the bytes of the field is decoded, and the field is
    // all that they decode to.
    let expected = Op::Seq(vec![
        sub(
            13,
            decode(Decoder::Xor(Num::Const(0x5a)), field(0, skip(Num::Left))),
        ),
        field(1, number(Prim::U8)),
    ]);
    assert_eq!(found.plan.rules[0].body, expected);

    let input = [XORED, &[7]].concat();
    // The field is in a stream of its own, after the 14 bytes of the input
    // and its end.
    assert_eq!(spans(&found, &input), "t/buf 15..28, t/n 13..14");
    let parsed = plan::run(&found.plan, &input).unwrap().unwrap();
    assert_eq!(parsed.end, 14);
    let streams = &parsed.streams;
    assert_eq!(streams.len(), 1);
    assert_eq!((streams[0].start, streams[0].read.clone()), (15, 0..13));
    assert_eq!(streams[0].bytes, TEXT);
    let expected = format!(r#"{{"buf":"{TEXT_HEX}","n":7}}"#);
    assert_eq!(data(&source, &input), expected);
    // The bytes that are there are counted before they are decoded.
    assert_eq!(data(&source, XORED), "no match");
}

#[test]
fn each_process_decodes_as_its_name_says() {
    let cases: &[(&str, &[u8])] = &[
        ("xor(0x5a)", XORED),
        // A number is one byte: its low eight bits.
        ("xor(0x15a)", XORED),
        ("xor(-166)", XORED),
        // To the left, and to the right.
        ("rol(3)", TO_THE_RIGHT),
        ("ror(3)", TO_THE_LEFT),
        // By a count taken modulo 8, to the other side when it is negative.
        ("rol(11)", TO_THE_RIGHT),
        ("rol(-5)", TO_THE_RIGHT),
        ("ror(-5)", TO_THE_LEFT),
        ("rol(-3)", TO_THE_LEFT),
        ("ror(8)", TEXT),
        ("rol(0)", TEXT),
        ("zlib", ZLIB),
    ];
    for (process, stored) in cases {
        let source = of_bytes(&format!("    size-eos: true\n    process: {process}\n"));
        assert_eq!(data(&source, stored), buf(TEXT_HEX), "{process}");
    }
    let decoder = |process: &str| {
        let source = of_bytes(&format!("    size-eos: true\n    process: {process}\n"));
        match &lowered(&source).plan.rules[0].body {
            Op::Seq(ops) => match &ops[0] {
                Op::Sub {
                    len: Num::Left,
                    body,
                } => match &**body {
                    Op::Decode { decoder, .. } => decoder.clone(),
                    other => panic!("{other:?}"),
                },
                other => panic!("{other:?}"),
            },
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(decoder("rol(3)"), Decoder::Rotate(Num::Const(3)));
    assert_eq!(
        decoder("ror(3)"),
        Decoder::Rotate(Num::Const(0) - Num::Const(3))
    );
    assert_eq!(decoder("zlib"), Decoder::Codec(Codec::Zlib));

    let zlib = of_bytes("    size-eos: true\n    process: zlib\n");
    // What follows the stream in the bytes of the field is not read.
    assert_eq!(data(&zlib, &[ZLIB, b"??"].concat()), buf(TEXT_HEX));
    // A stream that is cut, and one whose check does not hold.
    assert_eq!(data(&zlib, &ZLIB[..20]), "no match");
    let mut wrong = ZLIB.to_vec();
    wrong[20] ^= 1;
    assert_eq!(data(&zlib, &wrong), "no match");
    assert_eq!(data(&zlib, b""), "no match");
    // No byte decodes to no byte with the others.
    let xor = of_bytes("    size-eos: true\n    process: xor(1)\n");
    assert_eq!(data(&xor, b""), buf(""));
}

#[test]
fn a_key_is_a_constant_a_number_read_before_or_bytes() {
    // Constant bytes, used in turn and again from the first.
    let constant = of_bytes("    size-eos: true\n    process: xor([0x10, 0x20, 0x30])\n");
    assert_eq!(data(&constant, XORED_BY_THREE), buf(TEXT_HEX));
    let one = of_bytes("    size-eos: true\n    process: xor([0x5a])\n");
    assert_eq!(data(&one, XORED), buf(TEXT_HEX));

    // A number read before, and what is computed from it.
    let keyed = |ty: &str, process: &str| {
        let keys = format!("    size-eos: true\n    process: {process}\n");
        described(&format!(
            "seq:\n  - id: key\n    type: {ty}\n  - id: buf\n{keys}"
        ))
    };
    let with = |key: u32| format!(r#"{{"key":{key},"buf":"{TEXT_HEX}"}}"#);
    let read = |ty: &str, process: &str, key: &[u8], stored: &[u8]| {
        data(&keyed(ty, process), &[key, stored].concat())
    };
    assert_eq!(read("u1", "xor(key)", &[0x5a], XORED), with(0x5a));
    assert_eq!(read("u1", "xor(key + 1)", &[0x59], XORED), with(0x59));
    assert_eq!(read("u2", "xor(key)", &[0x5a, 1], XORED), with(0x15a));
    assert_eq!(read("u1", "rol(key)", &[3], TO_THE_RIGHT), with(3));
    assert_eq!(read("u1", "ror(key)", &[3], TO_THE_LEFT), with(3));
    assert_eq!(read("u1", "ror(key)", &[19], TO_THE_LEFT), with(19));
    let found = lowered(&keyed("u1", "xor(key)"));
    let expected = Op::Seq(vec![
        field(0, keep(Prim::U8, 0)),
        sub(
            Num::Left,
            decode(Decoder::Xor(slot(0)), field(1, skip(Num::Left))),
        ),
    ]);
    assert_eq!(found.plan.rules[0].body, expected);

    // Bytes read before in the same structure: where they start and how
    // many they are is kept, as for any that are asked, and they are found
    // there.
    let bytes = described(
        "
seq:
  - id: key
    size: 3
  - id: buf
    size-eos: true
    process: xor(key)
",
    );
    let found = lowered(&bytes);
    let key = Decoder::XorAt {
        pos: slot(1) - 1,
        len: slot(0),
    };
    let read = vec![set(0, Num::Left), set(1, Num::Pos + 1), skip(Num::Left)];
    let expected = Op::Seq(vec![
        field(0, sub(3, Op::Seq(read))),
        sub(Num::Left, decode(key, field(1, skip(Num::Left)))),
    ]);
    assert_eq!(found.plan.rules[0].body, expected);
    let input = [&[0x10, 0x20, 0x30], XORED_BY_THREE].concat();
    let expected = format!(r#"{{"key":"102030","buf":"{TEXT_HEX}"}}"#);
    assert_eq!(data(&bytes, &input), expected);
    assert_eq!(spans(&found, &input), "t/key 0..3, t/buf 17..30");

    // The key of a field that is read at a position.
    let far = described(
        "
seq:
  - id: key
    size: 3
instances:
  buf:
    pos: 3
    size: 13
    process: xor(key)
",
    );
    assert_eq!(data(&far, &input), expected);

    // Bytes that are not read are no key: nothing is decoded with them.
    let maybe = described(
        "
seq:
  - id: has
    type: u1
  - id: key
    size: 1
    if: has == 1
  - id: buf
    size-eos: true
    process: xor(key)
",
    );
    let stored = [&[1, 0x5a], XORED].concat();
    let expected = format!(r#"{{"has":1,"key":"5a","buf":"{TEXT_HEX}"}}"#);
    assert_eq!(data(&maybe, &stored), expected);
    assert_eq!(data(&maybe, &[&[0], XORED].concat()), "no match");
}

#[test]
fn a_key_is_found_where_its_bytes_are_or_made() {
    let cases: &[(&str, &str, &str, &[u8])] = &[
        // Without their terminator, and without their padding.
        ("terminator: 0", "", "f", b"\x10\x20\x30\0"),
        ("size: 5\n    pad-right: 0", "", "f", b"\x10\x20\x30\0\0"),
        // Bytes that were decoded themselves, where they were decoded to.
        ("size: 3\n    process: xor(1)", "", "f", b"\x11\x21\x31"),
        // Those of another structure.
        ("type: pair", "", "f.key", b"\x10\x20\x30\x07"),
        // Those that an instance names.
        (
            "size: 3",
            "instances:\n  k:\n    value: f\n",
            "k",
            b"\x10\x20\x30",
        ),
        // Made, once the bytes that are decoded are read: 1 and 13 of them.
        (
            "type: u1",
            "",
            "(_io.pos + f).to_s.to_b(\"ASCII\")",
            &[0x5a],
        ),
    ];
    for (field, more, with, before) in cases {
        let source = described(&format!(
            "seq:\n  - id: f\n    {field}\n  - id: buf\n    size: 13\n    process: 'xor({with})'\n\
             {more}types:\n  pair:\n    seq:\n      - id: key\n        size: 3\n      \
             - id: more\n        type: u1\n"
        ));
        let stored = match *before {
            // The digits of 14 + 90.
            [_] => TEXT
                .iter()
                .zip(b"104".iter().cycle())
                .map(|(a, b)| a ^ b)
                .collect(),
            _ => XORED_BY_THREE.to_vec(),
        };
        let found = data(&source, &[before, &stored[..]].concat());
        let buf = format!(r#""buf":"{TEXT_HEX}""#);
        assert!(found.contains(&buf), "{with} of {field}: {found}");
    }
}

#[test]
fn the_bytes_of_a_field_are_found_before_they_are_decoded() {
    let sized = |keys: &str| of_bytes(&format!("    size: 8\n    process: xor(0x20)\n{keys}"));
    // Padding and terminators are those of the bytes as they stand.
    let padded = sized("    pad-right: 0x40\n");
    assert_eq!(data(&padded, b"WARP@@@@"), buf("77617270"));
    assert_eq!(data(&padded, b"WAR\x60@@@@"), buf("77617240"));
    assert_eq!(data(&padded, b"@@@@@@@@"), buf(""));
    let ended = sized("    terminator: 0x40\n");
    assert_eq!(data(&ended, b"WA@RP@@@"), buf("7761"));
    assert_eq!(data(&ended, b"W\x60ARP@!!"), buf("7740617270"));
    assert_eq!(data(&ended, b"WARPWEFT"), buf("7761727077656674"));
    let included = sized("    terminator: 0x40\n    include: true\n");
    assert_eq!(data(&included, b"WA@RP@@@"), buf("776160"));
    // The terminator is looked for first: padding before it stays.
    let both = sized("    terminator: 0x40\n    pad-right: 0x2b\n");
    assert_eq!(data(&both, b"WA++@+++"), buf("77610b0b"));
    assert_eq!(data(&both, b"WARP++++"), buf("77617270"));
    // The place of the field is in what was decoded, whatever was cut.
    let found = lowered(&both);
    assert_eq!(spans(&found, b"WA++@+++"), "t/buf 9..13");
    let parsed = plan::run(&found.plan, b"WA++@+++").unwrap().unwrap();
    assert_eq!((parsed.end, parsed.streams[0].read.clone()), (8, 0..4));

    // Up to a terminator, which is passed after the bytes are decoded.
    let up_to = |keys: &str| {
        let keys = format!("    terminator: 0x40\n    process: xor(0x20)\n{keys}");
        described(&format!(
            "seq:\n  - id: buf\n{keys}  - id: n\n    type: u1\n"
        ))
    };
    let with = |hex: &str, n: u8| format!(r#"{{"buf":"{hex}","n":{n}}}"#);
    assert_eq!(data(&up_to(""), b"WARP@\x07"), with("77617270", 7));
    assert_eq!(data(&up_to(""), b"W\x60RP@\x07"), with("77407270", 7));
    assert_eq!(data(&up_to(""), b"@\x07"), with("", 7));
    assert_eq!(data(&up_to(""), b"WARP"), "no match");
    let kept = up_to("    consume: false\n");
    assert_eq!(data(&kept, b"WARP@\x07"), with("77617270", 0x40));
    let included = up_to("    include: true\n");
    assert_eq!(data(&included, b"WARP@\x07"), with("7761727060", 7));
    let found = lowered(&up_to(""));
    assert_eq!(spans(&found, b"WARP@\x07"), "t/buf 7..11, t/n 5..6");

    // A count that was read before.
    let counted = described(
        "
seq:
  - id: len
    type: u1
  - id: buf
    size: len
    process: zlib
  - id: n
    type: u1
",
    );
    let input = [&[21], ZLIB, &[9]].concat();
    let expected = format!(r#"{{"len":21,"buf":"{TEXT_HEX}","n":9}}"#);
    assert_eq!(data(&counted, &input), expected);
    // One byte less is not a whole stream, and the last field is its end.
    let input = [&[20], ZLIB].concat();
    assert_eq!(data(&counted, &input), "no match");

    // A structure in bytes that are cut, then decoded.
    let structure = described(
        "
seq:
  - id: body
    size: 8
    terminator: 0x40
    process: xor(0x20)
    type: pair
types:
  pair:
    seq:
      - id: a
        type: u1
      - id: rest
        size-eos: true
",
    );
    let expected = r#"{"body":{"a":119,"rest":"6172"}}"#;
    assert_eq!(data(&structure, b"WAR@P@@@"), expected);
}

#[test]
fn a_type_is_read_in_the_decoded_bytes() {
    let source = described(
        "
seq:
  - id: head
    type: u1
  - id: body
    size: 6
    process: xor(0x20)
    type: inner
  - id: tail
    type: u1
types:
  inner:
    seq:
      - id: len
        type: u1
      - id: text
        size: len
      - id: at
        type: u1
        if: _io.pos == 3
    instances:
      second:
        pos: 1
        type: u1
      whole:
        pos: 0
        size: _io.size
",
    );
    let found = lowered(&source);
    assert_eq!(found.unread, Vec::<String>::new());
    let decoded = [2, b'w', b'a', 0x33, b'x', b'y'];
    let input = [&[9][..], &xored(&decoded, 0x20), &[8]].concat();
    // Every place is one of the stream: its positions and its size count
    // from its first byte, and what is read at a position is read in it.
    assert_eq!(
        spans(&found, &input),
        "t/head 0..1, t/body 9..15, t::inner/len 9..10, t::inner/text 10..12, \
         t::inner/at 12..13, t::inner/second 10..11, t::inner/whole 9..15, t/tail 7..8"
    );
    let expected = concat!(
        r#"{"head":9,"body":{"len":2,"text":"7761","at":51,"#,
        r#""second":119,"whole":"027761337879"},"tail":8}"#
    );
    assert_eq!(data(&source, &input), expected);
    // The structure need not fill the bytes, and cannot pass their end.
    let decoded = [5, b'w', b'a', 0x33, b'x', b'y'];
    let input = [&[9][..], &xored(&decoded, 0x20), &[8]].concat();
    let expected = concat!(
        r#"{"head":9,"body":{"len":5,"text":"7761337879","#,
        r#""second":119,"whole":"057761337879"},"tail":8}"#
    );
    assert_eq!(data(&source, &input), expected);
    let decoded = [6, b'w', b'a', 0x33, b'x', b'y'];
    let input = [&[9][..], &xored(&decoded, 0x20), &[8]].concat();
    assert_eq!(data(&source, &input), "no match");

    // One of several types, each read in the decoded bytes; with no type
    // for the value, the bytes are what was decoded.
    let choice = described(
        "
seq:
  - id: kind
    type: u1
  - id: body
    size: 2
    process: xor(0x20)
    type:
      switch-on: kind
      cases:
        1: one
        2: two
types:
  one:
    seq:
      - id: a
        type: u1
  two:
    seq:
      - id: b
        type: u2
",
    );
    assert_eq!(data(&choice, b"\x01WA"), r#"{"kind":1,"body":{"a":119}}"#);
    assert_eq!(data(&choice, b"\x02WA"), r#"{"kind":2,"body":{"b":24951}}"#);
    assert_eq!(data(&choice, b"\x03WA"), r#"{"kind":3,"body":"7761"}"#);
}

#[test]
fn each_element_of_a_repeated_field_is_decoded() {
    // A number of times, each with a key of its own.
    let counted = described(
        "
seq:
  - id: bufs
    size: 2
    process: xor(_index + 1)
    repeat: expr
    repeat-expr: 2
",
    );
    let input = [0x76, 0x60, 0x70, 0x72];
    assert_eq!(data(&counted, &input), r#"{"bufs":["7761","7270"]}"#);
    // Each element is a stream.
    let found = lowered(&counted);
    assert_eq!(
        spans(&found, &input),
        "t/bufs 0..4, t/bufs 5..7, t/bufs 8..10"
    );

    // Structures, to the end of the stream and up to a value.
    let repeated = |repeat: &str| {
        described(&format!(
            "
seq:
  - id: blocks
    size: 2
    process: xor(0x20)
    type: pair
{repeat}types:
  pair:
    seq:
      - id: a
        type: u1
      - id: b
        type: u1
"
        ))
    };
    let pairs = r#"{"blocks":[{"a":119,"b":97},{"a":114,"b":112}]}"#;
    let to_the_end = repeated("    repeat: eos\n");
    assert_eq!(data(&to_the_end, b"WARP"), pairs);
    assert_eq!(data(&to_the_end, b""), r#"{"blocks":[]}"#);
    // What is compared is what was decoded.
    let until = repeated("    repeat: until\n    repeat-until: _.b == 0x70\n");
    assert_eq!(data(&until, b"WARPWEFT"), pairs);
    assert_eq!(data(&until, b"WARp"), "no match");

    // An element that is read again is decoded again, with its own key.
    let again = described(
        "
seq:
  - id: blocks
    size: 2
    process: xor(_index + 1)
    type: one
    repeat: expr
    repeat-expr: 2
  - id: more
    size: blocks[1].a
types:
  one:
    seq:
      - id: a
        type: u1
",
    );
    let expected = r#"{"blocks":[{"a":0},{"a":1}],"more":"05"}"#;
    assert_eq!(data(&again, &[1, 2, 3, 4, 5, 6]), expected);
}

#[test]
fn what_depends_on_the_position_is_worked_out_as_kaitai_reads() {
    // A key is worked out once the bytes of the field are read: the
    // position is the one after them.
    let sized = described(
        "
seq:
  - id: n
    type: u1
  - id: buf
    size: 2
    process: xor(_io.pos)
",
    );
    assert_eq!(
        data(&sized, &[9, 0x77 ^ 3, 0x61 ^ 3]),
        r#"{"n":9,"buf":"7761"}"#
    );
    // After the terminator too, when it is consumed.
    let ended = of_bytes("    terminator: 0\n    process: xor(_io.pos)\n");
    assert_eq!(data(&ended, &[0x77 ^ 3, 0x61 ^ 3, 0]), buf("7761"));
    let kept = of_bytes("    terminator: 0\n    consume: false\n    process: xor(_io.pos)\n");
    assert_eq!(data(&kept, &[0x77 ^ 2, 0x61 ^ 2, 0]), buf("7761"));
    // For each element, with its index.
    let each = described(
        "
seq:
  - id: bufs
    size: 2
    process: xor(_index * 16 + _io.pos)
    repeat: eos
",
    );
    let input = [0x77 ^ 2, 0x61 ^ 2, 0x72 ^ 20, 0x70 ^ 20];
    assert_eq!(data(&each, &input), r#"{"bufs":["7761","7270"]}"#);

    // What a type is handed is worked out there too, as it is for a type
    // whose bytes are not decoded.
    let handed = |process: &str| {
        described(&format!(
            "
seq:
  - id: n
    type: u1
  - id: body
    size: 4
{process}    type: inner(_io.pos - 4, _io.size)
types:
  inner:
    params:
      - id: at
        type: u1
      - id: all
        type: u1
    seq:
      - id: a
        size: at
      - id: b
        size: all - 3
"
        ))
    };
    let expected = r#"{"n":9,"body":{"a":"77","b":"6172"}}"#;
    assert_eq!(data(&handed(""), b"\x09warp"), expected);
    assert_eq!(
        data(&handed("    process: xor(0x20)\n"), b"\x09WARP"),
        expected
    );
}

#[test]
fn a_field_that_is_decoded_starts_at_a_whole_byte() {
    // Bit fields that do not end a byte, then bytes that are decoded: the
    // byte begun is passed, as before any field of whole bytes. Bit fields
    // of a decoded structure start at its first bit, and those that follow
    // it at a byte of their own.
    let source = described(
        "
seq:
  - id: a
    type: b3
  - id: buf
    size: 2
    process: xor(0x20)
  - id: b
    type: b4
  - id: body
    size: 2
    process: xor(0x20)
    type: inner
  - id: c
    type: b2
types:
  inner:
    seq:
      - id: x
        type: b4
      - id: y
        type: b4
      - id: z
        type: u1
",
    );
    let input = [0xa0, b'W', b'A', 0xc0, 0xab ^ 0x20, b'R', 0x40];
    let found = lowered(&source);
    assert_eq!(
        spans(&found, &input),
        "t/a 0..1, t/buf 8..10, t/b 3..4, t/body 11..13, t::inner/x 11..12, \
         t::inner/y 11..12, t::inner/z 12..13, t/c 6..7"
    );
    let expected = r#"{"a":5,"buf":"7761","b":12,"body":{"x":10,"y":11,"z":114},"c":1}"#;
    assert_eq!(data(&source, &input), expected);

    // A decoded structure that ends inside a byte leaves nothing begun.
    let ending = described(
        "
seq:
  - id: body
    size: 1
    process: xor(0xff)
    type: half
  - id: after
    type: b4
types:
  half:
    seq:
      - id: x
        type: b4
",
    );
    assert_eq!(
        data(&ending, &[0x5f, 0x9f]),
        r#"{"body":{"x":10},"after":9}"#
    );
}

#[test]
fn bytes_that_are_decoded_hold_bytes_that_are_decoded() {
    let source = described(
        "
seq:
  - id: body
    size-eos: true
    process: xor(0xff)
    type: inner
types:
  inner:
    seq:
      - id: key
        size: 3
      - id: deep
        size: 21
        process: zlib
        type: leaf
      - id: last
        size-eos: true
        process: xor(key)
  leaf:
    seq:
      - id: word
        size: 4
      - id: rest
        size-eos: true
    instances:
      first:
        pos: 0
        type: u1
",
    );
    let decoded = [&[0x10, 0x20, 0x30], ZLIB, XORED_BY_THREE].concat();
    let input = xored(&decoded, 0xff);
    assert_eq!(input.len(), 37);
    let found = lowered(&source);
    // The first stream holds the 37 bytes; the two others were decoded
    // from bytes of it, and the key of the last stands in it.
    assert_eq!(
        spans(&found, &input),
        "t/body 38..75, t::inner/key 38..41, t::inner/deep 76..89, t::leaf/word 76..80, \
         t::leaf/rest 80..89, t::leaf/first 76..77, t::inner/last 90..103"
    );
    let parsed = plan::run(&found.plan, &input).unwrap().unwrap();
    let read: Vec<_> = parsed.streams.iter().map(|one| one.read.clone()).collect();
    assert_eq!(read, [0..37, 41..62, 62..75]);
    let expected = format!(
        concat!(
            r#"{{"body":{{"key":"102030","deep":{{"word":"77617270","#,
            r#""rest":"20616e642077656674","first":119}},"last":"{}"}}}}"#
        ),
        TEXT_HEX
    );
    assert_eq!(data(&source, &input), expected);
}

#[test]
fn what_is_read_goes_from_one_stream_to_another() {
    // A structure in decoded bytes that reads in the stream of the file.
    let outward = described(
        "
seq:
  - id: body
    size: 2
    process: xor(0x20)
    type: inner
types:
  inner:
    seq:
      - id: a
        type: u1
    instances:
      out:
        io: _root._io
        pos: 0
        type: u1
",
    );
    let found = lowered(&outward);
    assert_eq!(found.unread, [""; 0]);
    assert_eq!(
        spans(&found, b"WA"),
        "t/body 3..5, t::inner/a 3..4, t::inner/out 0..1"
    );
    // One that an expression needs: 1 is how many bytes `b` has.
    let needed = outward.replace(
        "    instances:",
        "      - id: b\n        size: out - 0x56\n    instances:",
    );
    assert_eq!(
        spans(&lowered(&needed), b"WA"),
        "t/body 3..5, t::inner/a 3..4, t::inner/out 0..1, t::inner/b 4..5"
    );

    // What reads in decoded bytes from outside them.
    let inward = described(
        "
seq:
  - id: body
    size: 2
    process: xor(0x20)
    type: inner
instances:
  far:
    io: body._io
    pos: 1
    type: u1
types:
  inner:
    seq:
      - id: a
        type: u1
",
    );
    let found = lowered(&inward);
    assert_eq!(found.unread, [""; 0]);
    assert_eq!(
        spans(&found, b"WA"),
        "t/body 3..5, t::inner/a 3..4, t/far 4..5"
    );
    let needed = inward.replace("instances:", "  - id: b\n    size: far - 0x60\ninstances:");
    assert_eq!(
        spans(&lowered(&needed), b"WA!"),
        "t/body 4..6, t::inner/a 4..5, t/far 5..6, t/b 2..3"
    );

    // A type read in decoded bytes and in bytes as they stand.
    let both = described(
        "
seq:
  - id: plain
    size: 2
    type: inner
  - id: body
    size: 2
    process: xor(0x20)
    type: inner
instances:
  far:
    io: plain._io
    pos: 1
    type: u1
types:
  inner:
    seq:
      - id: a
        type: u1
",
    );
    let expected = r#"{"plain":{"a":119},"body":{"a":114},"far":97}"#;
    assert_eq!(data(&both, b"waRP"), expected);

    // Numbers pass from one to the other: they are no place.
    let numbers = described(
        "
seq:
  - id: k
    type: u1
  - id: body
    size: 4
    process: xor(0x20)
    type: inner
  - id: more
    size: body.len
  - id: all
    size: body._io.size - 2
types:
  inner:
    seq:
      - id: len
        type: u1
      - id: a
        size: _parent.k
      - id: b
        size: _parent._io.size - 8
",
    );
    let input = [&[2][..], &xored(&[1, b'w', b'a', b'r'], 0x20), b"xyz"].concat();
    let expected = r#"{"k":2,"body":{"len":1,"a":"7761","b":""},"more":"78","all":"797a"}"#;
    assert_eq!(data(&numbers, &input), expected);
}

/// What a plan finds in these bytes: the data, then each instance left out
/// as `path (type/instance): why`; `no match` when it does not match.
fn told(lowered: &Lowered, input: &[u8]) -> String {
    let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
        return "no match".into();
    };
    let mut out = json(lowered, &parsed, input).unwrap();
    for left in lowered.left_out(&parsed) {
        out.push_str(&format!("; {left}"));
    }
    out
}

#[test]
fn an_instance_that_cannot_be_decoded_is_left_out_of_the_file() {
    const LEFT: &str = "; packed (t/packed): the bytes at its position do not match";
    // One byte that says how many follow, and what follows.
    let file = |packed: &[u8]| [&[packed.len() as u8], packed].concat();
    // Nothing in the sequence asks for the instance: it is tried, and a
    // file where it cannot be read does without it.
    let tried = lowered(&described(
        "
seq:
  - id: len
    type: u1
instances:
  packed:
    pos: 1
    size: len
    process: zlib
",
    ));
    assert_eq!(tried.unread, Vec::<String>::new());
    let whole = format!(r#"{{"len":21,"packed":"{TEXT_HEX}"}}"#);
    assert_eq!(told(&tried, &file(ZLIB)), whole);
    // A checksum that is wrong, a stream that ends too soon, bytes that
    // are no stream, and more bytes than the file has.
    let mut wrong = ZLIB.to_vec();
    wrong[20] ^= 1;
    assert_eq!(
        told(&tried, &file(&wrong)),
        format!(r#"{{"len":21}}{LEFT}"#)
    );
    let short = &ZLIB[..20];
    assert_eq!(told(&tried, &file(short)), format!(r#"{{"len":20}}{LEFT}"#));
    assert_eq!(told(&tried, &file(TEXT)), format!(r#"{{"len":13}}{LEFT}"#));
    let mut longer = file(ZLIB);
    longer[0] = 22;
    assert_eq!(told(&tried, &longer), format!(r#"{{"len":22}}{LEFT}"#));

    // A structure read in decoded bytes is left out whole when it does
    // not match them: the fields it found are put back. The bytes stay
    // decoded, and no field is in them.
    let pair = "types:\n  pair:\n    seq:\n      - id: a\n        type: u1\n      \
                - id: b\n        contents: a\n";
    let structure = lowered(&described(&format!(
        "seq:\n  - id: len\n    type: u1\ninstances:\n  packed:\n    pos: 1\n    \
         size: len\n    process: xor(0x5a)\n    type: pair\n{pair}"
    )));
    assert_eq!(structure.unread, Vec::<String>::new());
    let there = file(&XORED[..2]);
    assert_eq!(
        told(&structure, &there),
        r#"{"len":2,"packed":{"a":119,"b":"61"}}"#
    );
    let other = file(&XORED[2..4]);
    assert_eq!(told(&structure, &other), format!(r#"{{"len":2}}{LEFT}"#));
    let parsed = plan::run(&structure.plan, &other).unwrap().unwrap();
    let streams: Vec<_> = parsed.streams.iter().map(|one| &one.bytes[..]).collect();
    assert_eq!(streams, [&TEXT[2..4]]);
    assert!(parsed.spans.iter().all(|span| span.end <= 3));

    // One that the sequence asks for must be there: without it the file
    // does not match.
    let asked = described(&format!(
        "seq:\n  - id: len\n    type: u1\n  - id: tail\n    size: packed.a - 119\n\
         instances:\n  packed:\n    pos: 1\n    size: len\n    process: xor(0x5a)\n    \
         type: pair\n{pair}"
    ));
    assert_eq!(
        data(&asked, &there),
        r#"{"len":2,"tail":"","packed":{"a":119,"b":"61"}}"#
    );
    assert_eq!(data(&asked, &other), "no match");

    // A few bytes that stand for too much are left out as well, and for
    // that. They are an error for a file that needs them.
    let source = described(
        "
seq:
  - id: len
    type: u1
instances:
  packed:
    pos: 1
    size: len
    process: zlib
    type: layer
types:
  layer:
    seq:
      - id: packed
        size-eos: true
        process: zlib
        type: last
  last:
    seq:
      - id: packed
        size-eos: true
        process: zlib
",
    );
    let layers = lowered(&source);
    assert_eq!(layers.unread, Vec::<String>::new());
    let bomb = file(BOMB);
    assert_eq!(
        told(&layers, &bomb),
        format!(
            r#"{{"len":{}}}; packed (t/packed): reading it takes too many steps"#,
            BOMB.len()
        )
    );
    let asked = "instances:\n  packed:\n    pos: 1\n";
    assert!(source.contains(asked));
    let needed = lowered(&source.replace(asked, "  - id: packed\n"));
    let most = (1 << 18) + 16 * bomb.len() as u64;
    assert_eq!(
        plan::run(&needed.plan, &bomb),
        Err(plan::Error::TooManySteps { most })
    );
    // The same layers around a few bytes are read, and left out whole
    // where the innermost is no stream.
    let small = file(THRICE);
    let expected = format!(r#"{{"len":40,"packed":{{"packed":{{"packed":"{TEXT_HEX}"}}}}}}"#);
    assert_eq!(told(&layers, &small), expected);
    assert_eq!(
        told(&layers, &file(TWICE)),
        format!(r#"{{"len":29}}{LEFT}"#)
    );
}

#[test]
fn what_a_plan_cannot_decode_is_refused_by_name() {
    let cases: &[(&str, &str)] = &[
        // A function handed what a plan has no way to hand.
        (
            "    size: 1\n    process: my.own([])",
            "process/argument that is an empty list",
        ),
        // Kaitai decodes bytes, and the bytes a type is read in.
        (
            "    contents: [1]\n    process: xor(1)",
            "process/on contents",
        ),
        (
            "    size: 1\n    process: rol(1)\n    type:\n      switch-on: 1\n      cases:\n        \
             1: strz",
            "process/on a string",
        ),
        // A key that is no byte, or that a plan does not find.
        (
            "    size: 1\n    process: xor(\"ab\")",
            "process/key that is a string",
        ),
        (
            "    size: 1\n    process: xor([])",
            "process/key of no byte",
        ),
        (
            "    size: 1\n    process: xor([ended, 1])",
            "process/key that is a list of other than bytes",
        ),
        (
            "    size: 1\n    process: xor([1, 256])",
            "process/key that is a list of other than bytes",
        ),
        (
            "    size: 1\n    process: xor(text)",
            "process/key that is a string",
        ),
        (
            "    size: 1\n    process: xor(many)",
            "expr/an array as a value",
        ),
        (
            "    size: 1\n    process: xor(later)",
            "expr/field that is not read yet",
        ),
    ];
    let with_field = |lines: &str| {
        described(&format!(
            "
seq:
  - id: raw
    type: u1
  - id: text
    type: str
    size: 1
  - id: ended
    terminator: 0
  - id: masked
    size: 1
    process: xor(1)
  - id: pair
    type: pair
  - id: many
    size: 1
    repeat: expr
    repeat-expr: 2
  - id: x
{lines}
  - id: later
    size: 1
types:
  pair:
    seq:
      - id: key
        size: 1
"
        ))
    };
    assert_eq!(refused(&with_field("    size: 1")), ["lowered"]);
    for (lines, construct) in cases {
        let found = refused(&with_field(lines));
        assert_eq!(found, [format!("t/x: {construct}")], "{lines}");
    }
    // What a structure may say, and no description: a string, a number, and
    // bytes that nothing counts or ends.
    let cases: &[(&str, &str)] = &[
        ("    type: str\n    size: 1", "process/on a string"),
        ("    type: u1", "process/on a number"),
        ("    type: b3", "process/on a number"),
        ("    type: pair", "process/with no size"),
    ];
    for (lines, construct) in cases {
        let mut library = library(&with_field(lines));
        let seq = &mut library.roots[0].seq;
        let x = seq.iter_mut().find(|attr| attr.id.as_deref() == Some("x"));
        x.unwrap().process = Some(Process::Xor(Expr::Int(1)));
        let found: Vec<String> = match lower(&library) {
            Ok(_) => panic!("lowered: {lines}"),
            Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
        };
        assert_eq!(found, [format!("t/x: {construct}")], "{lines}");
    }

    // A key of 256 bytes is held by a plan, and one more is not.
    let long = |len: usize| {
        let key = vec!["1"; len].join(", ");
        of_bytes(&format!("    size: 1\n    process: xor([{key}])\n"))
    };
    assert_eq!(refused(&long(256)), ["lowered"]);
    assert_eq!(
        refused(&long(257)),
        ["t/buf: process/key of more bytes than a plan holds"]
    );
}

#[test]
fn a_few_bytes_that_stand_for_too_much_end_the_run_with_an_error() {
    let nested = |last: &str| {
        described(&format!(
            "
seq:
  - id: outer
    size-eos: true
    process: zlib
    type: middle
types:
  middle:
    seq:
      - id: inner
        size-eos: true
        process: zlib
        type: last
  last:
    seq:
      - id: zeros
        size-eos: true
{last}"
        ))
    };
    let found = lowered(&nested("        process: zlib\n"));
    // A gibibyte is not decoded: the steps of a run do not pay for it, and
    // the run gives up with an error.
    let most = plan::most_steps(BOMB.len());
    assert_eq!(most, (1 << 18) + 16 * 225);
    assert_eq!(
        plan::run(&found.plan, BOMB),
        Err(plan::Error::TooManySteps { most })
    );
    // Two of the three streams are small, and are read.
    let found = lowered(&nested(""));
    let parsed = plan::run(&found.plan, BOMB).unwrap().unwrap();
    let sizes: Vec<_> = parsed.streams.iter().map(|one| one.bytes.len()).collect();
    assert_eq!(sizes, [1799, 1_043_644]);
}
