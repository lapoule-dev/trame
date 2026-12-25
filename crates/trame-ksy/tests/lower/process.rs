//! `process`: fields whose bytes are decoded before they are read, lowered
//! to plans, and the plans run on bytes by the reference engine.
//!
//! The bytes were made with Python 3: `bytes(b ^ key ...)` for xor, shifts
//! of each byte for the rotations, and `zlib.compress(bytes, 9)`.

use trame_core::expr::Expr;
use trame_core::lower::lower;
use trame_core::model::Process;
use trame_core::plan;
use trame_testing::lowering::{library, lowered, places, reads, refused, refuses};
use trame_testing::tables::{bytes, table};

/// 13 bytes of text, and what they are once encoded: xored with 0x5a, and
/// with 0x10, 0x20 and 0x30 in turn, each byte rotated right by 3 bits, and
/// left by 3 bits; in zlib, 21 bytes, in zlib twice, 29, and thrice, 40.
const ENCODED: [(&str, &str); 8] = [
    ("TEXT", "7761727020616e642077656674"),
    ("XORED", "2d3b282a7a3b343e7a2d3f3c2e"),
    ("BY_THREE", "6741426000517e441067455664"),
    ("RIGHT", "ee2c4e0e042ccd8c04eeaccc8e"),
    ("LEFT", "bb0b9383010b732301bb2b33a3"),
    ("ZLIB", "78da2b4f2c2a5048cc4b51284f4d2b0100225704e4"),
    (
        "TWICE",
        "78daabb8a5edafa315e071c63b50c3df579b9141299ce509004da60674",
    ),
    (
        "THRICE",
        "78da011d00e2ff78daabb8a5edafa315e071c63b50c3df579b9141299ce509004da60674fd4c0ed7",
    ),
];

/// A gibibyte of zeros in zlib, in zlib, in zlib: 225 bytes.
const BOMB: &str = "\
78daabb8f5f68ea1de524689b68bffdb9c44ce8868f5f2fa685ef4c8f059bd406ca993e6cc73be176e777ae55b59272cdbc4\
10d8b182a5d05cf1e7fce2691fa6e6efb3a9ff67ff6fae4f5be28cb87df1b6ba3a7c0c0c0c074ef8fe9f7bb6b697f1f0ade3\
77cfbdb3030a1994b59ff6febc39f0c1db84d2db964081842f7a66e67567ec58e6f9f73f9fcb0c1471cb7ffa35317b1beb9d\
ba98ff778af98122127bab0f0229060f411e20d92006e664403812c89c5199519951995199519951194232965171513f6e31\
9d8bf7f3afe3bf9ff3f7d975839f2c49699bee0300d7443b3e";

/// What `reads` holds, with the names of the bytes above.
#[track_caller]
fn decodes(source: &str, lines: &str) {
    let lines = ENCODED
        .iter()
        .rev()
        .fold(lines.to_string(), |lines, (name, hex)| {
            lines.replace(name, hex)
        });
    reads(source, &lines);
}

#[test]
fn each_process_decodes_as_its_name_says() {
    decodes(
        "meta: {id: t}\nseq: [{id: buf, size-eos: true, process: $}]\n",
        r#"
        xor(0x5a) => XORED => {"buf":"TEXT"}
        # A number is one byte: its low eight bits.
        xor(0x15a) => XORED => {"buf":"TEXT"}
        xor(-166) => XORED => {"buf":"TEXT"}
        # Constant bytes, used in turn and again from the first.
        'xor([0x10, 0x20, 0x30])' => BY_THREE => {"buf":"TEXT"}
        'xor([0x5a])' => XORED => {"buf":"TEXT"}
        # To the left, and to the right, by a count taken modulo 8, to the
        # other side when it is negative.
        rol(3) => RIGHT => {"buf":"TEXT"}
        ror(3) => LEFT => {"buf":"TEXT"}
        rol(11) => RIGHT => {"buf":"TEXT"}
        rol(-5) => RIGHT => {"buf":"TEXT"}
        ror(-5) => LEFT => {"buf":"TEXT"}
        rol(-3) => LEFT => {"buf":"TEXT"}
        ror(8) => TEXT => {"buf":"TEXT"}
        # What follows the stream in the bytes of the field is not read. One
        # that is cut, one whose check does not hold, one of no byte.
        zlib => ZLIB => {"buf":"TEXT"}
        => ZLIB 3f3f => {"buf":"TEXT"}
        => 78da2b4f2c2a5048cc4b51284f4d2b0100225704 => no match
        => 78da2b4f2c2a5048cc4b51284f4d2b0100225704e5 => no match
        => => no match
        # No byte decodes to no byte with the others.
        xor(1) => => {"buf":""}
        "#,
    );
    // Two layers, each decoded from what the other gives.
    let layers = "{meta: {id: t}, seq: [{id: buf, size-eos: true, process: zlib, type: layer}], types: {layer: {seq: [{id: buf, size-eos: true, process: zlib}]}}}";
    decodes(layers, r#"TWICE => {"buf":{"buf":"TEXT"}}"#);
}

#[test]
fn a_field_that_is_decoded_is_in_a_stream_of_its_own() {
    // After the 14 bytes of the input and its end.
    let source =
        "{meta: {id: t}, seq: [{id: buf, size: 13, process: xor(0x5a)}, {id: n, type: u1}]}\n";
    let [text, xored] = [ENCODED[0].1, ENCODED[1].1];
    places(
        source,
        &format!("{xored} 07 => 14: t/buf 15..28, t/n 13..14"),
    );
    let parsed = plan::run(&lowered(source).plan, &bytes(&format!("{xored} 07")))
        .unwrap()
        .unwrap();
    let [stream] = &parsed.streams[..] else {
        panic!("{:?}", parsed.streams)
    };
    assert_eq!(
        (stream.start, stream.read.clone(), &stream.bytes),
        (15, 0..13, &bytes(text))
    );

    // Bytes that are decoded hold bytes that are decoded: the first stream
    // holds the 37 bytes; the two others were decoded from bytes of it, and
    // the key of the last stands in it.
    let source = "
meta: {id: t}
seq: [{id: body, size-eos: true, process: xor(0xff), type: inner}]
types:
  inner: {seq: [{id: key, size: 3}, {id: deep, size: 21, process: zlib, type: leaf}, {id: last, size-eos: true, process: xor(key)}]}
  leaf:
    seq: [{id: word, size: 4}, {id: rest, size-eos: true}]
    instances: {first: {pos: 0, type: u1}}
";
    let decoded = bytes(&format!("102030 {} {}", ENCODED[5].1, ENCODED[2].1));
    let input: Vec<u8> = decoded.iter().map(|byte| byte ^ 0xff).collect();
    let written: String = input.iter().map(|byte| format!("{byte:02x}")).collect();
    let inside = "t/body 38..75, t::inner/key 38..41, t::inner/deep 76..89, t::leaf/word 76..80, t::leaf/rest 80..89, t::leaf/first 76..77, t::inner/last 90..103";
    places(source, &format!("{written} => 37: {inside}"));
    let parsed = plan::run(&lowered(source).plan, &input).unwrap().unwrap();
    let read: Vec<_> = parsed.streams.iter().map(|one| one.read.clone()).collect();
    assert_eq!(read, [0..37, 41..62, 62..75]);
    let expected = r#"{"body":{"key":"102030","deep":{"word":"77617270","rest":"20616e642077656674","first":119},"last":"TEXT"}}"#;
    decodes(source, &format!("{written} => {expected}"));
}

#[test]
fn a_key_is_a_number_or_bytes_read_before() {
    decodes(
        "{meta: {id: t, endian: le}, seq: [{id: key, $}\n",
        r#"
        type: u1}, {id: buf, size-eos: true, process: xor(key)}] => 5a XORED => {"key":90,"buf":"TEXT"}
        type: u1}, {id: buf, size-eos: true, process: xor(key + 1)}] => 59 XORED => {"key":89,"buf":"TEXT"}
        type: u2}, {id: buf, size-eos: true, process: xor(key)}] => 5a01 XORED => {"key":346,"buf":"TEXT"}
        type: u1}, {id: buf, size-eos: true, process: rol(key)}] => 03 RIGHT => {"key":3,"buf":"TEXT"}
        type: u1}, {id: buf, size-eos: true, process: ror(key)}] => 03 LEFT => {"key":3,"buf":"TEXT"}
        => 13 LEFT => {"key":19,"buf":"TEXT"}
        size: 3}, {id: buf, size-eos: true, process: xor(key)}] => 102030 BY_THREE => {"key":"102030","buf":"TEXT"}
        # Without their terminator, and without their padding.
        terminator: 0}, {id: buf, size-eos: true, process: xor(key)}] => 10203000 BY_THREE => {"key":"102030","buf":"TEXT"}
        size: 5, pad-right: 0}, {id: buf, size-eos: true, process: xor(key)}] => 1020300000 BY_THREE => {"key":"102030","buf":"TEXT"}
        # Bytes that were decoded themselves, where they were decoded to.
        size: 3, process: xor(1)}, {id: buf, size-eos: true, process: xor(key)}] => 112131 BY_THREE => {"key":"102030","buf":"TEXT"}
        # Those of another structure, and those that an instance names.
        type: pair}, {id: buf, size-eos: true, process: xor(key.k)}], types: {pair: {seq: [{id: k, size: 3}, {id: more, type: u1}]}}
          => 10203007 BY_THREE => {"key":{"k":"102030","more":7},"buf":"TEXT"}
        size: 3}, {id: buf, size-eos: true, process: xor(k)}], instances: {k: {value: key}} => 102030 BY_THREE => {"key":"102030","buf":"TEXT"}
        # The key of a field that is read at a position.
        size: 3}], instances: {buf: {pos: 3, size: 13, process: xor(key)}} => 102030 BY_THREE => {"key":"102030","buf":"TEXT"}
        # Bytes that are not read are no key: nothing is decoded with them.
        type: u1}, {id: k, size: 1, if: key == 1}, {id: buf, size-eos: true, process: xor(k)}] => 015a XORED => {"key":1,"k":"5a","buf":"TEXT"}
        => 00 XORED => no match
        # Made, once the bytes that are decoded are read: the digits of 3 + 1.
        type: u1}, {id: buf, size: 2, process: xor((_io.pos + key).to_s.to_b("ASCII"))}] => 01 4355 => {"key":1,"buf":"7761"}
        "#,
    );
}

#[test]
fn the_bytes_of_a_field_are_found_before_they_are_decoded() {
    reads(
        "meta: {id: t}\nseq: [{id: buf, size: 8, process: xor(0x20), $}]\n",
        r#"
        # Padding and terminators are those of the bytes as they stand.
        pad-right: 0x40 => 'WARP@@@@' => {"buf":"77617270"}
        => 'WAR`@@@@' => {"buf":"77617240"}
        => '@@@@@@@@' => {"buf":""}
        terminator: 0x40 => 'WA@RP@@@' => {"buf":"7761"}
        => 'W`ARP@!!' => {"buf":"7740617270"}
        => 'WARPWEFT' => {"buf":"7761727077656674"}
        terminator: 0x40, include: true => 'WA@RP@@@' => {"buf":"776160"}
        # The terminator is looked for first: padding before it stays.
        terminator: 0x40, pad-right: 0x2b => 'WA++@+++' => {"buf":"77610b0b"}
        => 'WARP++++' => {"buf":"77617270"}
        "#,
    );
    reads(
        "{meta: {id: t}, seq: [{id: $}\n",
        r#"
        # A structure in bytes that are cut, then decoded.
        body, size: 8, terminator: 0x40, process: xor(0x20), type: pair}], types: {pair: {seq: [{id: a, type: u1}, {id: rest, size-eos: true}]}}
          => 'WAR@P@@@' => {"body":{"a":119,"rest":"6172"}}
        # Up to a terminator, which is passed after the bytes are decoded.
        buf, terminator: 0x40, process: xor(0x20)}, {id: n, type: u1}] => 'WARP@' 07 => {"buf":"77617270","n":7}
        => 'W`RP@' 07 => {"buf":"77407270","n":7}
        => '@' 07 => {"buf":"","n":7}
        => 'WARP' => no match
        buf, terminator: 0x40, process: xor(0x20), consume: false}, {id: n, type: u1}] => 'WARP@' 07 => {"buf":"77617270","n":64}
        buf, terminator: 0x40, process: xor(0x20), include: true}, {id: n, type: u1}] => 'WARP@' 07 => {"buf":"7761727060","n":7}
        "#,
    );
    // The place of the field is in what was decoded, whatever was cut.
    let both = "{meta: {id: t}, seq: [{id: buf, size: 8, process: xor(0x20), terminator: 0x40, pad-right: 0x2b}]}\n";
    places(both, "'WA++@+++' => 8: t/buf 9..13");
    let parsed = plan::run(&lowered(both).plan, b"WA++@+++")
        .unwrap()
        .unwrap();
    assert_eq!((parsed.end, parsed.streams[0].read.clone()), (8, 0..4));
    // A count that was read before. One byte less is not a whole stream, and
    // the last field is its end.
    decodes(
        "{meta: {id: t}, seq: [{id: len, type: u1}, {id: buf, size: len, process: zlib}, {id: n, type: u1}]}\n",
        r#"
        15 ZLIB 09 => {"len":21,"buf":"TEXT","n":9}
        14 ZLIB => no match
        "#,
    );
}

#[test]
fn a_type_is_read_in_the_decoded_bytes() {
    // Every place is one of the stream: its positions and its size count from
    // its first byte, and what is read at a position is read in it. The
    // structure need not fill the bytes, and cannot pass their end.
    let source = "
meta: {id: t}
seq: [{id: head, type: u1}, {id: body, size: 6, process: xor(1), type: inner}, {id: tail, type: u1}]
types:
  inner:
    seq: [{id: len, type: u1}, {id: text, size: len}, {id: at, type: u1, if: _io.pos == 3}]
    instances: {second: {pos: 1, type: u1}, whole: {pos: 0, size: _io.size}}
";
    reads(
        source,
        r#"
        09 030405060708 08 => {"head":9,"body":{"len":2,"text":"0504","at":7,"second":5,"whole":"020504070609"},"tail":8}
        09 040405060708 08 => {"head":9,"body":{"len":5,"text":"0504070609","second":5,"whole":"050504070609"},"tail":8}
        09 070405060708 08 => no match
        "#,
    );
    places(
        source,
        "09 030405060708 08 => 8: t/head 0..1, t/body 9..15, t::inner/len 9..10, t::inner/text 10..12, t::inner/at 12..13, t::inner/second 10..11, t::inner/whole 9..15, t/tail 7..8",
    );
    reads(
        "{meta: {id: t, endian: le}, $}\n",
        r#"
        # One of several types, each read in the decoded bytes; with no type for
        # the value, the bytes are what was decoded.
        seq: [{id: kind, type: u1}, {id: body, size: 2, process: xor(0x20), type: {switch-on: kind, cases: {1: one, 2: two}}}],
            types: {one: {seq: [{id: a, type: u1}]}, two: {seq: [{id: b, type: u2}]}} => 01 'WA' => {"kind":1,"body":{"a":119}}
        => 02 'WA' => {"kind":2,"body":{"b":24951}}
        => 03 'WA' => {"kind":3,"body":"7761"}
        # The byte begun by bits is passed, as before any field of whole bytes.
        # Bits of a decoded structure start at its first one, and those that
        # follow it at a byte of their own.
        seq: [{id: a, type: b3}, {id: buf, size: 2, process: xor(1)}, {id: b, type: b4}, {id: body, size: 2, process: xor(1), type: inner}, {id: c, type: b2}],
            types: {inner: {seq: [{id: x, type: b4}, {id: y, type: b4}, {id: z, type: u1}]}}
          => a0 7660 c0 aa73 40 => {"a":5,"buf":"7761","b":12,"body":{"x":10,"y":11,"z":114},"c":1}
        # One that ends inside a byte leaves nothing begun.
        seq: [{id: body, size: 1, process: xor(0xff), type: half}, {id: after, type: b4}], types: {half: {seq: [{id: x, type: b4}]}}
          => 5f9f => {"body":{"x":10},"after":9}
        "#,
    );
}

#[test]
fn each_element_of_a_repeated_field_is_decoded() {
    reads(
        "{meta: {id: t}, seq: [{id: bufs, size: 2, process: $}\n",
        r#"
        # A number of times, each with a key of its own.
        xor(_index + 1), repeat: expr, repeat-expr: 2}] => 76607072 => {"bufs":["7761","7270"]}
        # Structures, to the end of the stream, and up to a value: what is
        # compared is what was decoded.
        xor(0x20), type: pair, repeat: eos}], types: {pair: {seq: [{id: a, type: u1}, {id: b, type: u1}]}} => 'WARP' => {"bufs":[{"a":119,"b":97},{"a":114,"b":112}]}
        => => {"bufs":[]}
        xor(0x20), type: pair, repeat: until, repeat-until: _.b == 0x70}], types: {pair: {seq: [{id: a, type: u1}, {id: b, type: u1}]}}
          => 'WARPWEFT' => {"bufs":[{"a":119,"b":97},{"a":114,"b":112}]}
        => 'WARp' => no match
        # An element that is read again is decoded again, with its own key.
        xor(_index + 1), type: one, repeat: expr, repeat-expr: 2}, {id: more, size: 'bufs[1].a'}], types: {one: {seq: [{id: a, type: u1}]}}
          => 010203040506 => {"bufs":[{"a":0},{"a":1}],"more":"05"}
        "#,
    );
    // Each element is a stream.
    places(
        "{meta: {id: t}, seq: [{id: bufs, size: 2, process: xor(1), repeat: expr, repeat-expr: 2}]}",
        "'warp' => 4: t/bufs 0..4, t/bufs 5..7, t/bufs 8..10",
    );
}

#[test]
fn what_depends_on_the_position_is_worked_out_as_kaitai_reads() {
    // A key is worked out once the bytes of the field are read: the position
    // is the one after them, and after the terminator when it is consumed.
    // What a type is handed is worked out there too, as it is for a type
    // whose bytes are not decoded.
    reads(
        "{meta: {id: t}, seq: [$}\n",
        r#"
        {id: n, type: u1}, {id: buf, size: 2, process: xor(_io.pos)}] => 09 7462 => {"n":9,"buf":"7761"}
        {id: buf, terminator: 0, process: xor(_io.pos)}] => 746200 => {"buf":"7761"}
        {id: buf, terminator: 0, consume: false, process: xor(_io.pos)}] => 756300 => {"buf":"7761"}
        {id: bufs, size: 2, process: xor(_index * 16 + _io.pos), repeat: eos}] => 75636664 => {"bufs":["7761","7270"]}
        {id: n, type: u1}, {id: body, size: 4, type: 'in(_io.pos - 4, _io.size)'}],
            types: {in: {params: [{id: at, type: u1}, {id: all, type: u1}], seq: [{id: a, size: at}, {id: b, size: all - 3}]}} => 09 'warp' => {"n":9,"body":{"a":"77","b":"6172"}}
        {id: n, type: u1}, {id: body, size: 4, process: xor(0x20), type: 'in(_io.pos - 4, _io.size)'}],
            types: {in: {params: [{id: at, type: u1}, {id: all, type: u1}], seq: [{id: a, size: at}, {id: b, size: all - 3}]}} => 09 'WARP' => {"n":9,"body":{"a":"77","b":"6172"}}
        "#,
    );
}

#[test]
fn what_is_read_goes_from_one_stream_to_another() {
    let body = "id: body, size: 2, process: xor(0x20), type: inner";
    let lines = r#"
        # A structure in decoded bytes that reads in the stream of the file, and
        # one that needs what it reads there.
        seq: [{BODY}], types: {inner: {seq: [{id: a, type: u1}], instances: {out: {io: _root._io, pos: 0, type: u1}}}} => 'WA' => {"body":{"a":119,"out":87}}
        seq: [{BODY}], types: {inner: {seq: [{id: a, type: u1}, {id: b, size: out - 0x56}], instances: {out: {io: _root._io, pos: 0, type: u1}}}}
          => 'WA' => {"body":{"a":119,"b":"61","out":87}}
        # What reads in decoded bytes from outside them.
        seq: [{BODY}], instances: {far: {io: body._io, pos: 1, type: u1}}, types: {inner: {seq: [{id: a, type: u1}]}} => 'WA' => {"body":{"a":119},"far":97}
        seq: [{BODY}, {id: b, size: far - 0x60}], instances: {far: {io: body._io, pos: 1, type: u1}}, types: {inner: {seq: [{id: a, type: u1}]}}
          => 'WA!' => {"body":{"a":119},"b":"21","far":97}
        # A type read in decoded bytes and in bytes as they stand.
        seq: [{id: plain, size: 2, type: inner}, {BODY}], instances: {far: {io: plain._io, pos: 1, type: u1}}, types: {inner: {seq: [{id: a, type: u1}]}}
          => 'waRP' => {"plain":{"a":119},"body":{"a":114},"far":97}
        # Numbers pass from one to the other: they are no place.
        seq: [{id: k, type: u1}, {BODY}, {id: more, size: body.len}, {id: all, size: body._io.size}],
            types: {inner: {seq: [{id: len, type: u1}, {id: a, size: _parent.k}, {id: b, size: _parent._io.size - 6}]}}
          => 01 2157 'xyz' => {"k":1,"body":{"len":1,"a":"77","b":""},"more":"78","all":"797a"}
        "#;
    reads("{meta: {id: t}, $}\n", &lines.replace("BODY", body));
}

#[test]
fn an_instance_that_cannot_be_decoded_is_left_out_of_the_file() {
    let lines = r#"
        # Nothing in the sequence asks for the instance: it is tried, and a file
        # where it cannot be read does without it. A checksum that is wrong, a
        # stream that ends too soon, bytes that are no stream, and more bytes
        # than the file has.
        seq: [{id: len, type: u1}], instances: {packed: {pos: 1, size: len, process: zlib}} => 15 ZLIB => {"len":21,"packed":"TEXT"}
        => 15 78da2b4f2c2a5048cc4b51284f4d2b0100225704e5 => {"len":21}LEFT
        => 14 78da2b4f2c2a5048cc4b51284f4d2b0100225704 => {"len":20}LEFT
        => 0d TEXT => {"len":13}LEFT
        => 16 ZLIB => {"len":22}LEFT
        # A structure read in decoded bytes is left out whole when it does not
        # match them: the fields it found are put back.
        seq: [{id: len, type: u1}], instances: {packed: {pos: 1, size: len, process: xor(0x20), type: pair}}, PAIR => 02 'WA' => {"len":2,"packed":{"a":119,"b":"61"}}
        => 02 'RP' => {"len":2}LEFT
        # One that the sequence asks for must be there: without it the file does
        # not match.
        seq: [{id: len, type: u1}, {id: tail, size: packed.a - 119}], instances: {packed: {pos: 1, size: len, process: xor(0x20), type: pair}}, PAIR
          => 02 'WA' => {"len":2,"tail":"","packed":{"a":119,"b":"61"}}
        => 02 'RP' => no match
        # Layers around a few bytes, left out whole where the innermost is no
        # stream.
        seq: [{id: len, type: u1}], instances: {packed: {pos: 1, size: len, process: zlib, type: layer}}, LAYERS => 28 THRICE => {"len":40,"packed":{"packed":{"packed":"TEXT"}}}
        => 1d TWICE => {"len":29}LEFT
        # A few bytes that stand for too much are left out as well, and for that.
        => e1 BOMB => {"len":225}; packed (t/packed): reading it takes too many steps
        "#;
    let lines = lines.replace(
        "PAIR",
        "types: {pair: {seq: [{id: a, type: u1}, {id: b, contents: a}]}}",
    );
    let layers = "types: {layer: {seq: [{id: packed, size-eos: true, process: zlib, type: last}]}, last: {seq: [{id: packed, size-eos: true, process: zlib}]}}";
    let left = "; packed (t/packed): the bytes at its position do not match";
    let lines = lines
        .replace("LAYERS", layers)
        .replace("LEFT", left)
        .replace("BOMB", BOMB);
    decodes("{meta: {id: t}, $}\n", &lines);

    // The bytes that were decoded in vain stay decoded, and no field is in
    // them.
    let source = "{meta: {id: t}, seq: [{id: len, type: u1}], instances: {packed: {pos: 1, size: len, process: xor(0x20), type: pair}}, types: {pair: {seq: [{id: a, type: u1}, {id: b, contents: a}]}}}";
    let parsed = plan::run(&lowered(source).plan, b"\x02RP")
        .unwrap()
        .unwrap();
    assert_eq!(
        parsed
            .streams
            .iter()
            .map(|one| &one.bytes[..])
            .collect::<Vec<_>>(),
        [b"rp"]
    );
    assert!(parsed.spans.iter().all(|span| span.end <= 3));
}

#[test]
fn a_few_bytes_that_stand_for_too_much_end_the_run_with_an_error() {
    let nested = "{meta: {id: t}, seq: [{id: outer, size-eos: true, process: zlib, type: middle}], types: {middle: {seq: [{id: inner, size-eos: true, process: zlib, type: last}]}, last: {seq: [{id: zeros, size-eos: true, process: zlib}]}}}";
    // A gibibyte is not decoded: the steps of a run do not pay for it, and the
    // run gives up with an error.
    let bomb = bytes(BOMB);
    let most = plan::most_steps(bomb.len());
    assert_eq!(most, (1 << 18) + 16 * 225);
    assert_eq!(
        plan::run(&lowered(nested).plan, &bomb),
        Err(plan::Error::TooManySteps { most })
    );
    // Two of the three streams are small, and are read.
    let found = lowered(&nested.replace(
        "{id: zeros, size-eos: true, process: zlib}",
        "{id: zeros, size-eos: true}",
    ));
    let parsed = plan::run(&found.plan, &bomb).unwrap().unwrap();
    let sizes: Vec<_> = parsed.streams.iter().map(|one| one.bytes.len()).collect();
    assert_eq!(sizes, [1799, 1_043_644]);
}

#[test]
fn what_a_plan_cannot_decode_is_refused_by_name() {
    let source = "
meta: {id: t}
seq:
  - {id: raw, type: u1}
  - {id: text, type: str, size: 1, encoding: ASCII}
  - {id: ended, terminator: 0}
  - {id: pair, type: pair}
  - {id: many, size: 1, repeat: expr, repeat-expr: 2}
  - {id: x, $}
  - {id: later, size: 1}
types: {pair: {seq: [{id: key, size: 1}]}}
";
    let lines = r#"
        size: 1, process: 'xor(1)' => lowered
        # A function handed what a plan has no way to hand.
        size: 1, process: 'my.own([])' => t/x: process/argument that is an empty list
        # Kaitai decodes bytes, and the bytes a type is read in.
        contents: [], process: xor(1) => t/x: process/on contents
        # A key that is no byte, or that a plan does not find.
        size: 1, process: 'xor("ab")' => t/x: process/key that is a string
        size: 1, process: 'xor([])' => t/x: process/key of no byte
        size: 1, process: 'xor([ended, 1])' => t/x: process/key that is a list of other than bytes
        size: 1, process: 'xor([1, 256])' => t/x: process/key that is a list of other than bytes
        size: 1, process: xor(text) => t/x: process/key that is a string
        size: 1, process: xor(many) => t/x: expr/an array as a value
        size: 1, process: xor(later) => t/x: expr/field that is not read yet
        "#;
    refuses(source, lines);
    // What a structure may say, and no description: a string, a number, and
    // bytes that nothing counts or ends.
    let lines = "
        type: str, size: 1, encoding: ASCII => t/x: process/on a string
        type: u1 => t/x: process/on a number
        type: b3 => t/x: process/on a number
        type: pair => t/x: process/with no size
        ";
    table(lines, |cells| {
        let mut library = library(&source.replace('$', cells[0]));
        library.roots[0].seq[5].process = Some(Process::Xor(Expr::Int(1)));
        lower(&library).err().map_or("lowered".into(), |refused| {
            refused.iter().map(ToString::to_string).collect()
        })
    });
    // A key of 256 bytes is held by a plan, and one more is not.
    let long = |len: usize| {
        refused(&format!(
            "{{meta: {{id: t}}, seq: [{{id: buf, size: 1, process: 'xor([{}])'}}]}}",
            vec!["1"; len].join(", ")
        ))
    };
    assert_eq!(
        [256, 257].map(long),
        [
            ["lowered"],
            ["t/buf: process/key of more bytes than a plan holds"]
        ]
    );
}
