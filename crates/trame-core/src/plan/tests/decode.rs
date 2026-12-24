//! Bytes that are decoded before they are read: [`Op::Decode`].
//!
//! The compressed bytes were made with the zlib library, through Python 3:
//! `zlib.compress(bytes, 9)`.

use super::*;

/// 69 bytes of text.
const TEXT: &[u8] = b"the weft goes over and under the warp, over and under, over and under";

/// `TEXT` in zlib: 46 bytes.
const ZLIB: &[u8] = b"\x78\xda\x2b\xc9\x48\x55\x28\x4f\x4d\x2b\x51\x48\xcf\x4f\x2d\x56\
    \xc8\x2f\x4b\x2d\x52\x48\xcc\x4b\x51\x28\xcd\x4b\x01\xb2\x4a\x40\
    \x92\x89\x45\x05\x3a\x68\x12\xe8\x7c\x00\x65\x02\x18\xc0";

/// 4096 zeros in zlib: 26 bytes.
const ZEROS: &[u8] = b"\x78\xda\xed\xc1\x01\x0d\x00\x00\x00\xc2\xa0\xf7\x4f\x6d\x0f\x07\
    \x14\x00\x00\x00\xf0\x6e\x10\x00\x00\x01";

/// A gibibyte of zeros in zlib, in zlib, in zlib: 225 bytes, in base64.
const BOMB: &str = "eNqruPX2jqHeUkaJtov/25xEzoho9fL6aF70yPBZvUBsqZPmzHO+F253euVbWScs\
    28QQ2LGCpdBc8ef84mkfpubvs6n/Z/9vrk9b4oy4ffG2ujp8DAwMB074/p97traX\
    8fCt43fPvbMDChmUtZ/2/rw58MHbhNLblkCBhC96ZuZ1Z+xY5vn3P5/LDBRxy3/6\
    NTF7G+udupj/d4r5gSISe6sPAikGD0EeINkgBuZkQDgSyJxRmVGZUZlRmVGZURlC\
    MpZRcVE/bjGdi/fzr+O/n/P32XWDnyxJaZvuAwDXRDs+";

fn zlib() -> Decoder {
    Decoder::Codec(Codec::Zlib)
}

fn xor(key: i64) -> Decoder {
    Decoder::Xor(num(key))
}

fn key_at(pos: impl Into<Num>, len: impl Into<Num>) -> Decoder {
    Decoder::XorAt {
        pos: pos.into(),
        len: len.into(),
    }
}

/// The streams of a run that matches, as `(start, bytes)`.
fn streams(plan: &Plan, input: &[u8]) -> Vec<(u64, Vec<u8>)> {
    let parsed = run(plan, input).unwrap().expect("no match");
    let stream = |stream: Stream| (stream.start, stream.bytes);
    parsed.streams.into_iter().map(stream).collect()
}

/// What a run answers when its streams may hold `decoded` bytes.
fn holding(plan: &Plan, input: &[u8], decoded: u64) -> Result<Option<usize>, Error> {
    let bounds = run::Bounds {
        decoded,
        ..run::Bounds::usual(input)
    };
    let answer = run::run_watched(plan, input, bounds, run::Plain).answer;
    answer.map(|parsed| parsed.map(|parsed| parsed.streams.len()))
}

#[test]
fn decoded_bytes_are_a_stream_with_addresses_of_its_own() {
    let inside = seq([field(A, lit(b"the weft")), field(B, skip(Num::Left))]);
    let plan = one(seq([
        lit(b"<"),
        sub(ZLIB.len() as i64, decode(zlib(), inside)),
        field(A, lit(b">")),
    ]));
    let input = [b"<", ZLIB, b">"].concat();
    let parsed = run(&plan, &input).unwrap().unwrap();
    // The input has the addresses up to its length, the end included.
    let start = input.len() as u64 + 1;
    assert_eq!((parsed.end, start), (48, 49));
    assert_eq!(
        spans(&plan, &input),
        [
            (A, start, start + 8),
            (B, start + 8, start + 69),
            (A, 47, 48)
        ]
    );
    let stream = Stream {
        start,
        bytes: TEXT.to_vec(),
        read: 1..47,
    };
    assert_eq!(parsed.streams, [stream]);
    // A span says by itself which bytes are its own.
    let bytes = |index: usize| parsed.bytes(&input, &parsed.spans[index]);
    assert_eq!(bytes(0), Some(&b"the weft"[..]));
    assert_eq!(bytes(1), Some(&TEXT[8..]));
    assert_eq!(bytes(2), Some(&b">"[..]));
    // Between the input and the stream there is an address that is no byte.
    let span = |start, end| Span {
        start,
        end,
        field: A,
        inside: 0,
    };
    assert_eq!(parsed.bytes(&input, &span(48, 48)), Some(&b""[..]));
    assert_eq!(parsed.bytes(&input, &span(48, 49)), None);
    assert_eq!(parsed.bytes(&input, &span(47, 50)), None);
    assert_eq!(parsed.bytes(&input, &span(49, 49)), Some(&b""[..]));
    assert_eq!(
        parsed.bytes(&input, &span(49 + 69, 49 + 69)),
        Some(&b""[..])
    );
    assert_eq!(parsed.bytes(&input, &span(49 + 69, 49 + 70)), None);
    assert_eq!(parsed.bytes(&input, &span(50, 49)), None);
    assert_eq!(parsed.bytes(&input, &span(u64::MAX, u64::MAX)), None);
}

#[test]
fn the_body_matches_all_of_the_stream_and_the_operation_all_of_its_view() {
    // The operation stands at the end of its view, whatever its body read.
    let plan = one(seq([decode(zlib(), skip(Num::Left)), end()]));
    assert_eq!(stop(&plan, ZLIB), Some(46));
    // What follows the stream of a codec in the view is not read.
    let followed = [ZLIB, b"..."].concat();
    let parsed = run(&plan, &followed).unwrap().unwrap();
    assert_eq!((parsed.end, parsed.streams[0].read.clone()), (49, 0..46));
    assert_eq!(parsed.streams[0].bytes, TEXT);
    // A body that leaves bytes of the stream does not match.
    let short = one(decode(zlib(), lit(b"the weft")));
    assert_eq!(stop(&short, ZLIB), None);
    let stopped = stopped(&short, ZLIB);
    assert_eq!(
        (stopped.at, &stopped.tries[0].why),
        (47 + 8, &Reason::Left(61))
    );
    // Where the run stopped is said with its stream.
    let stream = stopped.stream.expect("a stream");
    assert_eq!(
        (stream.start, &stream.bytes[..], stream.read),
        (47, TEXT, 0..46)
    );
    // Why a constant is not found there is told of the bytes of the
    // stream: other bytes, or bytes that its end cuts short.
    let other = one(seq([lit(b"ab"), decode(xor(0x20), lit(b"weft"))]));
    let not_bytes = Reason::NotBytes(b"weft".to_vec());
    assert_eq!(why(&other, b"abWARP"), (7, not_bytes));
    let longer = one(seq([lit(b"ab"), decode(xor(0x20), lit(b"warp and"))]));
    let cut = Reason::Short { wanted: 8, left: 4 };
    assert_eq!(why(&longer, b"abWARP"), (7, cut));
    // Nothing is a stream too: one that only an empty body matches.
    let nothing = one(seq([lit(b"ab"), decode(xor(1), end())]));
    assert_eq!(streams(&nothing, b"ab"), [(3, vec![])]);
    let something = one(seq([lit(b"ab"), decode(xor(1), lit(b"c"))]));
    assert_eq!(stop(&something, b"ab"), None);
}

/// One byte of a set, a run of bytes, a constant, a byte ahead and a
/// number: what matches `Warp 7!` and nothing else.
fn reads() -> Op {
    seq([
        byte(ByteSet::of(b"W")),
        bytes1(ByteSet::span(b'a', b'z')),
        lit(b" "),
        check(peek(1).is(i64::from(b'!'))),
        keep(Prim::U8, 0),
        check(slot(0).is(i64::from(b'7'))),
        byte(ByteSet::of(b"!")),
    ])
}

#[test]
fn every_operation_that_reads_bytes_reads_those_of_the_stream() {
    // Each is found in what was decoded, where the input holds other
    // bytes at the same places and at the same addresses.
    let plan = one(seq([lit(b"ab"), decode(xor(0x20), field(A, reads()))]));
    let input = b"abwARP\x00\x17\x01";
    assert_eq!(streams(&plan, input), [(10, b"Warp 7!".to_vec())]);
    assert_eq!(spans(&plan, input), [(A, 10, 17)]);
    // The bytes as they stand match none of it.
    let plain = one(seq([lit(b"ab"), field(A, reads())]));
    assert_eq!(stop(&plain, input), None);
    assert_eq!(stop(&plain, b"abWarp 7!"), Some(9));
}

#[test]
fn bytes_are_xored_with_a_key_or_rotated() {
    let all = |decoder: Decoder| one(decode(decoder, field(A, skip(Num::Left))));
    let decoded = |decoder: Decoder, input: &[u8]| streams(&all(decoder), input).remove(0).1;
    assert_eq!(decoded(xor(0x20), b"WARP"), b"warp");
    // The low eight bits of the number.
    assert_eq!(decoded(xor(0x120), b"WARP"), b"warp");
    assert_eq!(decoded(xor(-1), &[0x0f, 0xff]), [0xf0, 0x00]);
    // A key of several bytes is taken in turn, and again from the first.
    let key = Decoder::XorBytes(vec![0x20, 0, 1]);
    assert_eq!(decoded(key, b"WARP@"), b"wASp@");
    // To the left by a number of bits, to the right when it is negative,
    // and by what is left of it by 8.
    let rotated = |by: i64| decoded(Decoder::Rotate(num(by)), &[0x81, 0x0f]);
    assert_eq!(rotated(1), [0x03, 0x1e]);
    assert_eq!(rotated(3), [0x0c, 0x78]);
    assert_eq!(rotated(-1), [0xc0, 0x87]);
    assert_eq!(rotated(0), [0x81, 0x0f]);
    assert_eq!(rotated(8), [0x81, 0x0f]);
    assert_eq!(rotated(9), rotated(1));
    assert_eq!(rotated(-3), rotated(5));
    assert_eq!(rotated(i64::MIN), rotated(0));
    // A number is worked out where the operation stands.
    let plan = one(seq([
        keep(Prim::U8, 0),
        decode(Decoder::Xor(slot(0)), end()),
    ]));
    assert_eq!(streams(&plan, b"\x20"), [(2, vec![])]);
    let by = Decoder::Xor(slot(0) + Num::Pos + Num::Left);
    let plan = one(seq([keep(Prim::U8, 0), decode(by, skip(Num::Left))]));
    assert_eq!(streams(&plan, &[0x20, 0x44, 0x45]), [(4, b"gf".to_vec())]);
}

#[test]
fn a_key_is_bytes_that_stand_at_an_address() {
    let keyed = |decoder: Decoder| one(seq([skip(2), decode(decoder, field(A, skip(Num::Left)))]));
    // Two bytes read before, which are the key of what follows.
    let input = [0x20, 0x01, b'W', b'`', b'R', b'q'];
    let plan = keyed(key_at(0, 2));
    assert_eq!(streams(&plan, &input), [(7, b"warp".to_vec())]);
    assert_eq!(streams(&keyed(key_at(1, 1)), &input)[0].1, b"VaSp");
    // The key may be bytes of the view itself, or the whole input.
    assert_eq!(
        streams(&keyed(key_at(Num::Pos, 1)), &input)[0].1,
        b"\0\x37\x05\x26"
    );
    assert_eq!(streams(&keyed(key_at(0, 6)), &input)[0].1.len(), 4);
    // What is not bytes of the run is no key, and neither is no byte.
    for (pos, len) in [(0, 0), (6, 0), (0, 7), (5, 2), (-1, 2), (0, -1), (6, 1)] {
        let plan = keyed(key_at(pos, len));
        assert_eq!(stop(&plan, &input), None, "{pos} {len}");
        let reason = Reason::Undecoded(Undecoded::Key { pos, len });
        assert_eq!(why(&plan, &input), (2, reason));
    }
    for (pos, len) in [(i64::MAX, 1), (1, i64::MAX), (i64::MIN, i64::MIN)] {
        assert_eq!(stop(&keyed(key_at(pos, len)), &input), None, "{pos} {len}");
    }
    // A key in a stream: at its address there, from that stream or after.
    let inner = seq([skip(2), decode(key_at(Num::Pos - 2, 2), skip(Num::Left))]);
    let plan = one(decode(xor(0), inner));
    assert_eq!(
        streams(&plan, &input),
        [(7, input.to_vec()), (14, b"warp".to_vec())]
    );
    let later = one(seq([
        ahead(decode(xor(0x21), skip(Num::Left))),
        decode(key_at(3, 1), skip(Num::Left)),
    ]));
    assert_eq!(streams(&later, b"\x41a")[1], (6, b"!\x01".to_vec()));
    // The address between two streams is no byte of either.
    let between = one(seq([
        ahead(decode(xor(0), skip(Num::Left))),
        decode(key_at(4, 2), skip(Num::Left)),
    ]));
    assert_eq!(stop(&between, b"ab"), None);
}

#[test]
fn places_in_a_stream_are_addresses_of_that_stream() {
    // The position, what is left, and a place read from somewhere else.
    let inside = seq([
        field(A, lit(b"cd")),
        at(Num::Pos + 1, Num::Pos + Num::Left, field(B, lit(b"f"))),
        set(0, Num::Pos),
        set(1, Num::Left),
        set(2, peek(1)),
        skip(Num::Left),
    ]);
    let plan = one(seq([
        lit(b"ab"),
        decode(xor(0x20), inside),
        set(3, Num::Pos),
    ]));
    let plan = gives(plan, 0, [slot(0), slot(1), slot(2), slot(3)]);
    assert_eq!(spans(&plan, b"abCDEF"), [(A, 7, 9), (B, 10, 11)]);
    let caller = rules(vec![
        (0, 4, call_into(1, [], [Some(0), Some(1), Some(2), Some(3)])),
        (0, 4, plan.rules[0].body.clone()),
    ]);
    let caller = gives(caller, 1, [slot(0), slot(1), slot(2), slot(3)]);
    let told = one(seq([
        lit(b"ab"),
        decode(
            xor(0x20),
            seq([
                lit(b"cd"),
                check(Num::Pos.is(9)),
                check(Num::Left.is(2)),
                check(peek(1).is(i64::from(b'f'))),
                check(peek(2).is(-1)),
                skip(2),
            ]),
        ),
        check(Num::Pos.is(6)),
    ]));
    assert_eq!(stop(&told, b"abCDEF"), Some(6));
    assert_eq!(stop(&caller, b"abCDEF"), Some(6));
    // A place of the input is not one of the stream, and a place of the
    // stream is not one of the input: `Op::At` reads the one that both of
    // its addresses are of.
    let from_inside =
        |pos: i64, end: i64| one(seq([lit(b"ab"), decode(xor(0x20), at(pos, end, seq([])))]));
    assert_eq!(stop(&from_inside(7, 11), b"abCDEF"), None);
    let whole = |pos: i64, end: i64| {
        let body = seq([at(pos, end, seq([])), skip(Num::Left)]);
        one(seq([lit(b"ab"), decode(xor(0x20), body)]))
    };
    for (pos, end, matches) in [
        (7, 11, true),
        (7, 7, true),
        (11, 11, true),
        (9, 10, true),
        (0, 6, true),
        (0, 0, true),
        (6, 6, true),
        (6, 11, false),
        (7, 12, false),
        (12, 12, false),
        (10, 9, true),
        (12, 11, true),
        (6, 12, false),
    ] {
        let plan = whole(pos, end);
        assert_eq!(stop(&plan, b"abCDEF").is_some(), matches, "{pos} {end}");
        if !matches {
            assert_eq!(why(&plan, b"abCDEF"), (7, outside(pos, end, None)));
        }
    }
    // Once the stream is left, the input is read again, and its places
    // are what they were.
    let after = |pos: i64, end: i64| {
        one(seq([
            ahead(decode(xor(0x20), skip(Num::Left))),
            at(pos, end, lit(b"C")),
        ]))
    };
    assert_eq!(stop(&after(2, 6), b"abCDEF"), Some(0));
    assert_eq!(stop(&after(9, 11), b"abCDEF"), None);
    // A rule called in a stream reads that stream.
    let called = rules(vec![
        (0, 0, seq([lit(b"ab"), decode(xor(0x20), call(1, []))])),
        (
            0,
            0,
            seq([field(A, lit(b"cdef")), at(8, 9, field(B, lit(b"d")))]),
        ),
    ]);
    assert_eq!(spans(&called, b"abCDEF"), [(A, 7, 11), (B, 8, 9)]);
}

#[test]
fn streams_nest_and_each_has_its_addresses() {
    // Hexadecimal digits of bytes that are xored: two streams.
    let inner = seq([field(A, lit(b"wa")), decode(xor(1), field(B, lit(b"sq")))]);
    let plan = one(seq([lit(b"#"), decode(Decoder::Codec(Codec::Hex), inner)]));
    let input = b"#77617270";
    assert_eq!(
        streams(&plan, input),
        [(10, b"warp".to_vec()), (15, b"sq".to_vec())]
    );
    assert_eq!(spans(&plan, input), [(A, 10, 12), (B, 15, 17)]);
    let parsed = run(&plan, input).unwrap().unwrap();
    assert_eq!(
        (
            parsed.streams[0].read.clone(),
            parsed.streams[1].read.clone()
        ),
        (1..9, 12..14)
    );
    // What was decoded and given up keeps its addresses: the stream that
    // comes next starts after it.
    let tried = one(choice([
        seq([decode(xor(1), skip(Num::Left)), fail()]),
        decode(xor(2), field(A, skip(Num::Left))),
    ]));
    assert_eq!(
        streams(&tried, b"ab"),
        [(3, b"`c".to_vec()), (6, b"c`".to_vec())]
    );
    assert_eq!(spans(&tried, b"ab"), [(A, 6, 8)]);
    // Each round of a repetition decodes a stream.
    let rounds = one(many(sub(2, decode(xor(0x20), field(A, skip(Num::Left))))));
    assert_eq!(
        streams(&rounds, b"ABCDE"),
        [(6, b"ab".to_vec()), (9, b"cd".to_vec())]
    );
}

#[test]
fn a_field_of_decoded_bytes_ends_where_those_bytes_end_in_the_input() {
    // Two bytes, four that are decoded, and one that no field reads.
    let inside = seq([field(B, lit(b"w")), field(A, lit(b"a")), skip(Num::Left)]);
    let plan = one(seq([
        field(A, skip(2)),
        sub(4, decode(xor(0x20), inside)),
        skip(1),
    ]));
    let parsed = run(&plan, b"..WARP!").unwrap().unwrap();
    assert_eq!(spans(&plan, b"..WARP!"), [(A, 0, 2), (B, 8, 9), (A, 9, 10)]);
    // The fields of the stream end with the bytes it was decoded from: the
    // last of them is the last field read.
    let ends: Vec<_> = (0..3).map(|index| parsed.end_of(index)).collect();
    assert_eq!(ends, [2, 6, 6]);
    assert_eq!((parsed.end, parsed.last()), (7, Some(2)));

    // A stream inside a stream ends where the outer one was decoded from.
    let inner = seq([skip(1), decode(xor(1), field(B, skip(Num::Left)))]);
    let nested = one(seq([
        sub(8, decode(Decoder::Codec(Codec::Hex), inner)),
        field(A, skip(1)),
    ]));
    let parsed = run(&nested, b"77617270!?").unwrap().unwrap();
    assert_eq!(spans(&nested, b"77617270!?"), [(B, 16, 19), (A, 8, 9)]);
    assert_eq!((parsed.end_of(0), parsed.end_of(1)), (8, 9));
    assert_eq!((parsed.end, parsed.last()), (9, Some(1)));

    // What was decoded from bytes past the end reached does not count.
    let far = one(seq([
        field(A, skip(1)),
        at(2, 4, decode(xor(1), field(B, skip(Num::Left)))),
    ]));
    let parsed = run(&far, b"abcd").unwrap().unwrap();
    assert_eq!(
        (parsed.end, parsed.end_of(1), parsed.last()),
        (1, 4, Some(0))
    );
}

#[test]
fn bytes_that_cannot_be_decoded_do_not_match() {
    let plan = one(decode(zlib(), skip(Num::Left)));
    let codec = |wrong, at| Reason::Undecoded(Undecoded::Codec(trame_codec::Error { wrong, at }));
    use trame_codec::Wrong;
    // Cut anywhere, the stream is not one.
    for cut in 0..ZLIB.len() {
        assert_eq!(stop(&plan, &ZLIB[..cut]), None, "{cut}");
    }
    assert_eq!(why(&plan, &ZLIB[..30]), (0, codec(Wrong::Truncated, 30)));
    // A byte changed: the checksum, the header, the data.
    let changed = |at: usize| {
        let mut bytes = ZLIB.to_vec();
        bytes[at] ^= 0x10;
        bytes
    };
    assert_eq!(why(&plan, &changed(45)), (0, codec(Wrong::Checksum, 42)));
    assert_eq!(why(&plan, &changed(0)).1, codec(Wrong::Header, 0));
    for at in 0..ZLIB.len() {
        assert_eq!(stop(&plan, &changed(at)), None, "{at}");
    }
    assert_eq!(why(&plan, TEXT).1, codec(Wrong::Header, 0));
    // It is a failure as any other: something else may match there.
    let or_plain = one(choice([
        decode(zlib(), field(A, skip(Num::Left))),
        field(B, skip(Num::Left)),
    ]));
    assert_eq!(spans(&or_plain, &changed(45)), [(B, 0, 46)]);
    assert_eq!(spans(&or_plain, ZLIB), [(A, 47, 47 + 69)]);
    // Digits that are none.
    let hex = one(decode(Decoder::Codec(Codec::Hex), skip(Num::Left)));
    assert_eq!(streams(&hex, b"7761"), [(5, b"wa".to_vec())]);
    assert_eq!(why(&hex, b"77x1"), (0, codec(Wrong::Digit, 2)));
    // Every codec decodes what it encoded.
    for codec in Codec::ALL {
        let mut packed = Vec::new();
        trame_codec::encode(codec, TEXT, &trame_codec::Settings::default(), &mut packed).unwrap();
        let plan = one(decode(Decoder::Codec(codec), field(A, skip(Num::Left))));
        let start = packed.len() as u64 + 1;
        assert_eq!(
            streams(&plan, &packed),
            [(start, TEXT.to_vec())],
            "{codec:?}"
        );
    }
}

#[test]
fn decoding_costs_a_step_for_each_sixteen_bytes_read_and_written() {
    let all = |decoder: Decoder| one(decode(decoder, skip(Num::Left)));
    // The rule, the stream, and nothing for fewer than sixteen bytes.
    assert_eq!(steps(&all(xor(1)), &[0; 15]), 2);
    assert_eq!(steps(&all(xor(1)), &[0; 16]), 4);
    assert_eq!(steps(&all(xor(1)), &[0; 40]), 6);
    assert_eq!(steps(&all(Decoder::Rotate(num(1))), &[0; 40]), 6);
    assert_eq!(steps(&all(Decoder::XorBytes(vec![1, 2])), &[0; 40]), 6);
    assert_eq!(steps(&all(key_at(0, 2)), &[0; 40]), 6);
    // 46 bytes read, 69 written.
    assert_eq!(steps(&all(zlib()), ZLIB), 1 + 1 + 2 + 4);
    // 26 bytes read, 4096 written: decoded twice, with room for 672 bytes
    // and then for sixteen times as many, and counted once.
    assert_eq!(steps(&all(zlib()), ZEROS), 1 + 1 + 1 + 256);
    // A key that is none costs what was read.
    let or_not = |decoder: Decoder| one(choice([decode(decoder, skip(Num::Left)), seq([])]));
    assert_eq!(steps(&or_not(key_at(0, 0)), &[0; 40]), 1 + 1 + 2);
    // A codec that fails costs the room it was given: sixteen bytes for
    // each byte read and sixteen steps' worth more, so a step for each
    // byte read and sixteen more.
    let mut wrong = ZLIB.to_vec();
    wrong[45] ^= 1;
    assert_eq!(steps(&or_not(zlib()), &wrong), 1 + 1 + 2 + 46 + 16);
    assert_eq!(steps(&or_not(zlib()), TEXT), 1 + 1 + 4 + 69 + 16);
    // One that fails after it was given more costs that room: sixteen
    // times the first, of which it wrote 4096 bytes.
    let mut wrong = ZEROS.to_vec();
    wrong[25] ^= 1;
    assert_eq!(steps(&or_not(zlib()), &wrong), 1 + 1 + 1 + (26 + 16) * 16);
    // And never more than the streams may still hold.
    let held = |decoded: u64| {
        let bounds = run::Bounds {
            decoded,
            ..run::Bounds::usual(&wrong)
        };
        let ran = run::run_watched(&or_not(zlib()), &wrong, bounds, run::Plain);
        (
            ran.answer.map(|parsed| parsed.map(|parsed| parsed.end)),
            ran.steps,
        )
    };
    assert_eq!(held(1 << 22), (Ok(Some(0)), 3 + 672));
    assert_eq!(held(10_752), (Ok(Some(0)), 3 + 672));
    assert_eq!(held(10_751), (Ok(Some(0)), 3 + 671));
    assert_eq!(held(4096), (Ok(Some(0)), 3 + 256));
    // With room for less than it writes before it fails, it is too much.
    let over = |most| (Err(Error::TooMuchDecoded { most }), 3);
    assert_eq!(held(4095), over(4095));
    assert_eq!(held(672), over(672));
    assert_eq!(held(0), over(0));
    // What was decoded and given up stays counted.
    let twice = one(seq([
        ahead(decode(xor(1), skip(Num::Left))),
        decode(xor(1), skip(Num::Left)),
    ]));
    assert_eq!(steps(&twice, &[0; 40]), 1 + 5 + 5);
}

#[test]
fn a_run_gives_up_where_a_stream_is_more_than_its_steps_pay() {
    let within = |plan: &Plan, input: &[u8], most| {
        let (answer, _, steps) = run_bounded(plan, input, most);
        (answer.map(|parsed| parsed.map(|parsed| parsed.end)), steps)
    };
    let gave_up = |most| (Err(Error::TooManySteps { most }), most);
    let all = |decoder: Decoder| one(decode(decoder, skip(Num::Left)));
    // Forty bytes xored: six steps, and no fewer.
    assert_eq!(within(&all(xor(1)), &[0; 40], 6), (Ok(Some(40)), 6));
    for most in 0..6 {
        assert_eq!(within(&all(xor(1)), &[0; 40], most), gave_up(most));
    }
    assert_eq!(within(&all(zlib()), ZLIB, 8), (Ok(Some(46)), 8));
    for most in 0..8 {
        assert_eq!(within(&all(zlib()), ZLIB, most), gave_up(most));
    }
    // 4096 zeros for 26 bytes: the steps that are left say how much may
    // be written, before it is.
    assert_eq!(within(&all(zlib()), ZEROS, 259), (Ok(Some(26)), 259));
    for most in [258, 200, 45, 44, 3, 2, 1, 0] {
        assert_eq!(within(&all(zlib()), ZEROS, most), gave_up(most));
    }
    // It is not a failure that something catches.
    let caught = one(choice([decode(zlib(), skip(Num::Left)), seq([])]));
    assert_eq!(within(&caught, ZEROS, 258), gave_up(258));
    let caught = one(seq([not(decode(xor(1), skip(Num::Left))), many(skip(1))]));
    assert_eq!(within(&caught, &[0; 40], 5), gave_up(5));
}

#[test]
fn the_streams_of_a_run_hold_a_bounded_number_of_bytes() {
    let over = |most| Err(Error::TooMuchDecoded { most });
    let all = |decoder: Decoder| one(decode(decoder, skip(Num::Left)));
    assert_eq!(holding(&all(xor(1)), &[0; 40], 40), Ok(Some(1)));
    assert_eq!(holding(&all(xor(1)), &[0; 40], 39), over(39));
    assert_eq!(holding(&all(xor(1)), &[0; 40], 0), over(0));
    assert_eq!(holding(&all(xor(1)), &[], 0), Ok(Some(1)));
    assert_eq!(
        holding(&all(Decoder::Rotate(num(1))), &[0; 40], 39),
        over(39)
    );
    assert_eq!(holding(&all(zlib()), ZLIB, 69), Ok(Some(1)));
    assert_eq!(holding(&all(zlib()), ZLIB, 68), over(68));
    assert_eq!(holding(&all(zlib()), ZEROS, 4096), Ok(Some(1)));
    assert_eq!(holding(&all(zlib()), ZEROS, 4095), over(4095));
    assert_eq!(holding(&all(zlib()), ZEROS, 600), over(600));
    // All the streams together, those of what was given up included.
    let two = one(seq([
        sub(16, decode(xor(1), skip(Num::Left))),
        decode(xor(1), skip(Num::Left)),
    ]));
    assert_eq!(holding(&two, &[0; 40], 40), Ok(Some(2)));
    assert_eq!(holding(&two, &[0; 40], 39), over(39));
    let tried = one(choice([
        seq([decode(xor(1), skip(Num::Left)), fail()]),
        decode(xor(2), skip(Num::Left)),
    ]));
    assert_eq!(holding(&tried, &[0; 40], 80), Ok(Some(2)));
    assert_eq!(holding(&tried, &[0; 40], 79), over(79));
    // A stream that cannot be decoded holds nothing, though it must fit
    // to be found wrong: 69 bytes with a wrong checksum, then 46.
    let mut wrong = ZLIB.to_vec();
    wrong[45] ^= 1;
    let or_xor = one(choice([
        decode(zlib(), skip(Num::Left)),
        decode(xor(1), skip(Num::Left)),
    ]));
    assert_eq!(holding(&or_xor, &wrong, 69), Ok(Some(1)));
    assert_eq!(holding(&or_xor, &wrong, 68), over(68));
    // It is not a failure that something catches.
    let caught = one(choice([decode(xor(1), skip(Num::Left)), seq([])]));
    assert_eq!(holding(&caught, &[0; 40], 39), over(39));
    // The bound of a run whose caller gives none.
    assert_eq!(most_decoded(0), 1 << 22);
    assert_eq!(most_decoded(1000), (1 << 22) + 16_000);
    assert_eq!(most_decoded(usize::MAX), u64::MAX);
    let error = Error::TooMuchDecoded { most: 7 };
    assert_eq!(error.to_string(), "more than 7 bytes decoded");
}

#[test]
fn a_few_bytes_that_stand_for_a_gibibyte_end_the_run() {
    let mut bomb = Vec::new();
    trame_codec::decode(Codec::Base64, BOMB.as_bytes(), 1 << 10, &mut bomb).unwrap();
    assert_eq!(bomb.len(), 225);
    let third = decode(zlib(), field(A, skip(Num::Left)));
    let plan = one(decode(zlib(), decode(zlib(), third)));
    // The steps of a run pay for less than a gibibyte: it gives up where
    // the third stream starts, having decoded 1799 bytes and 1 043 644.
    let most = most_steps(bomb.len());
    let (answer, work, steps) = run_bounded(&plan, &bomb, most);
    assert_eq!(answer, Err(Error::TooManySteps { most }));
    assert_eq!((steps, work.bytes), (most, 225 + 1799 + 1799 + 1_043_644));
    // With steps enough, the streams would hold more than they may.
    let (answer, _, steps) = run_bounded(&plan, &bomb, 1 << 40);
    let held = most_decoded(bomb.len());
    assert_eq!(answer, Err(Error::TooMuchDecoded { most: held }));
    assert_eq!(
        steps,
        1 + (1 + 14 + 112) + (1 + 112 + 65_227) + (1 + 65_227)
    );
    // Two levels of it are a stream as any other.
    let two = one(decode(zlib(), decode(zlib(), skip(Num::Left))));
    let parsed = run(&two, &bomb).unwrap().unwrap();
    assert_eq!(parsed.streams[1].bytes.len(), 1_043_644);
}

#[test]
fn streams_that_nest_without_end_are_too_deep() {
    // A rule that decodes its view and calls itself there.
    let forever = one(decode(xor(1), call(0, [])));
    assert_eq!(run(&forever, b"a"), Err(Error::TooDeep));
    assert_eq!(run(&forever, b""), Err(Error::TooDeep));
    // Each level is two operations deep, the stream and the call, and
    // two steps, the rule and the stream: as many as the depth allows.
    let (_, _, steps) = run_bounded(&forever, b"a", most_steps(1));
    assert_eq!(steps, 2 * (MAX_DEPTH as u64 / 2));
    // In one rule, a stream is one more operation deep.
    let mut nested = end();
    for _ in 0..MAX_NESTING - 1 {
        nested = decode(xor(1), nested);
    }
    assert_eq!(nested.nesting(), MAX_NESTING);
    assert_eq!(one(nested.clone()).check(), Ok(()));
    assert_eq!(streams(&one(nested.clone()), b"").len(), MAX_NESTING - 1);
    let deeper = one(decode(xor(1), nested));
    assert_eq!(
        deeper.check().unwrap_err().what,
        "nested more than 256 deep"
    );
}

#[test]
fn a_plan_that_decodes_is_checked_as_any_other() {
    let refused = |decoder: Decoder| one(decode(decoder, end())).check().unwrap_err().what;
    assert_eq!(refused(Decoder::Xor(slot(4))), "slot 4 of 4");
    assert_eq!(refused(Decoder::Rotate(slot(4))), "slot 4 of 4");
    assert_eq!(refused(key_at(slot(4), 1)), "slot 4 of 4");
    assert_eq!(refused(key_at(1, slot(4))), "slot 4 of 4");
    assert_eq!(
        refused(Decoder::XorBytes(vec![])),
        "a key of 0 bytes, from 1 to 256"
    );
    assert_eq!(
        refused(Decoder::XorBytes(vec![1; 257])),
        "a key of 257 bytes, from 1 to 256"
    );
    assert_eq!(
        one(decode(Decoder::XorBytes(vec![1; 256]), end())).check(),
        Ok(())
    );
    assert_eq!(
        one(decode(xor(1), set(4, 0))).check().unwrap_err().what,
        "slot 4 of 4"
    );
    assert_eq!(
        run(&one(decode(Decoder::XorBytes(vec![]), end())), b"")
            .unwrap_err()
            .to_string(),
        "rule 0: a key of 0 bytes, from 1 to 256"
    );
    // It may match without moving: its view may be empty.
    let plan = one(decode(xor(1), lit(b"a")));
    assert_eq!(plan.moves(), [false]);
    // A counted repetition in it is one of the rule.
    let counted = decode(xor(1), times(2, lit(b"a")));
    assert_eq!(counted.counted(), [&lit(b"a")]);
    // Without its fields a plan decodes the same.
    let fields = one(sub(
        46,
        decode(
            zlib(),
            field(A, seq([field(B, lit(b"the")), skip(Num::Left)])),
        ),
    ));
    let bare = fields.bare();
    assert_eq!(
        bare.rules[0].body,
        sub(46, decode(zlib(), seq([lit(b"the"), skip(Num::Left)])))
    );
    let parsed = run(&bare, ZLIB).unwrap().unwrap();
    assert_eq!(
        (parsed.end, parsed.spans.len(), parsed.streams.len()),
        (46, 0, 1)
    );
}
