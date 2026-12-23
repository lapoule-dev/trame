//! Bytes that are decoded before they are read: `Op::Decode` in machine
//! code, against the reference engine.
//!
//! The compressed bytes were made with the zlib library, through Python 3:
//! `zlib.compress(bytes, 9)`.

use super::*;
use crate::emit::{self, Context};
use trame_core::plan::{MAX_NESTING, Stream};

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

fn all(decoder: Decoder) -> Op {
    decode(decoder, field(0, skip(Num::Left)))
}

/// Both engines give the same answer, the same fields, the same streams
/// and the same steps, with the steps of a run, with as many as it takes
/// and with one fewer. Gives the answer.
fn same(plan: &Plan, input: &[u8]) -> Result<Option<Parsed>, Error> {
    let program = Program::compile(plan).unwrap();
    let what = || format!("{plan:?}\non {input:?}");
    agree_at_the_bound(plan, &program, input, &what);
    agree_within(plan, &program, input, most_steps(input.len()), &what).0
}

/// The streams of a run that matches, as `(start, bytes)`.
fn streams(plan: &Plan, input: &[u8]) -> Vec<(u64, Vec<u8>)> {
    let parsed = same(plan, input).unwrap().expect("no match");
    let stream = |stream: Stream| (stream.start, stream.bytes);
    parsed.streams.into_iter().map(stream).collect()
}

fn bomb() -> Vec<u8> {
    let mut bomb = Vec::new();
    trame_codec::decode(Codec::Base64, BOMB.as_bytes(), 1 << 10, &mut bomb).unwrap();
    bomb
}

#[test]
fn compiled_code_reads_real_bytes_once_decoded() {
    let inside = seq([field(0, lit(b"the weft")), field(1, skip(Num::Left))]);
    let plan = one(
        0,
        seq([
            lit(b"<"),
            sub(ZLIB.len() as i64, decode(zlib(), inside)),
            field(2, lit(b">")),
        ]),
    );
    let input = [b"<", ZLIB, b">"].concat();
    let parsed = same(&plan, &input).unwrap().unwrap();
    let spans: Vec<_> = (parsed.spans.iter())
        .map(|span| (span.field, span.start, span.end))
        .collect();
    assert_eq!(spans, [(0, 49, 57), (1, 57, 118), (2, 47, 48)]);
    let stream = Stream {
        start: 49,
        bytes: TEXT.to_vec(),
        read: 1..47,
    };
    assert_eq!((parsed.end, &parsed.streams[..]), (48, &[stream][..]));
    assert_eq!(parsed.bytes(&input, &parsed.spans[1]), Some(&TEXT[8..]));
    // What follows the stream of a codec in its view is not read, and a
    // body that leaves bytes of the stream does not match.
    let followed = [ZLIB, b"..."].concat();
    assert_eq!(streams(&one(0, all(zlib())), &followed)[0].1, TEXT);
    let short = one(0, decode(zlib(), lit(b"the weft")));
    assert_eq!(same(&short, ZLIB), Ok(None));
    // Every codec.
    for codec in Codec::ALL {
        let mut packed = Vec::new();
        trame_codec::encode(codec, TEXT, &trame_codec::Settings::default(), &mut packed).unwrap();
        let plan = one(0, all(Decoder::Codec(codec)));
        let start = packed.len() as u64 + 1;
        assert_eq!(
            streams(&plan, &packed),
            [(start, TEXT.to_vec())],
            "{codec:?}"
        );
    }
}

#[test]
fn compiled_code_xors_and_rotates_as_the_reference_engine() {
    let decoded =
        |decoder: Decoder, input: &[u8]| streams(&one(0, all(decoder)), input).remove(0).1;
    assert_eq!(decoded(xor(0x20), b"WARP"), b"warp");
    assert_eq!(decoded(xor(0x120), b"WARP"), b"warp");
    assert_eq!(decoded(xor(-1), &[0x0f, 0xff]), [0xf0, 0x00]);
    // A constant key, of one byte, of a few, and of as many as a plan may
    // hold: longer than a register, and than the bytes it is used on.
    assert_eq!(decoded(Decoder::XorBytes(vec![0x20]), b"WARP"), b"warp");
    assert_eq!(
        decoded(Decoder::XorBytes(vec![0x20, 0, 1]), b"WARP@"),
        b"wASp@"
    );
    let long: Vec<u8> = (0..=255).collect();
    let zeros = [0; 300];
    let turned = decoded(Decoder::XorBytes(long.clone()), &zeros);
    assert_eq!((&turned[..256], &turned[256..]), (&long[..], &long[..44]));
    for by in [1, 3, -1, 0, 8, 9, -3, i64::MIN, i64::MAX] {
        let rotated = decoded(Decoder::Rotate(num(by)), &[0x81, 0x0f]);
        let left = by.rem_euclid(8) as u32;
        assert_eq!(
            rotated,
            [0x81u8.rotate_left(left), 0x0fu8.rotate_left(left)]
        );
    }
    // Numbers worked out where the operation stands.
    let by = Decoder::Xor(slot(0) + Num::Pos + Num::Left);
    let plan = one(1, seq([keep(Prim::U8, 0), decode(by, skip(Num::Left))]));
    assert_eq!(streams(&plan, &[0x20, 0x44, 0x45]), [(4, b"gf".to_vec())]);
    // A key read before, in the input or in a stream.
    let keyed = |decoder: Decoder| one(0, seq([skip(2), all(decoder)]));
    let input = [0x20, 0x01, b'W', b'`', b'R', b'q'];
    assert_eq!(
        streams(&keyed(key_at(0, 2)), &input),
        [(7, b"warp".to_vec())]
    );
    for (pos, len) in [(0, 0), (6, 0), (0, 7), (5, 2), (-1, 2), (0, -1), (6, 1)] {
        assert_eq!(
            same(&keyed(key_at(pos, len)), &input),
            Ok(None),
            "{pos} {len}"
        );
    }
    for (pos, len) in [(i64::MAX, 1), (1, i64::MAX), (i64::MIN, i64::MIN)] {
        assert_eq!(
            same(&keyed(key_at(pos, len)), &input),
            Ok(None),
            "{pos} {len}"
        );
    }
    let inner = seq([skip(2), decode(key_at(Num::Pos - 2, 2), skip(Num::Left))]);
    let plan = one(0, decode(xor(0), inner));
    assert_eq!(
        streams(&plan, &input),
        [(7, input.to_vec()), (14, b"warp".to_vec())]
    );
}

#[test]
fn compiled_code_reads_the_stream_it_is_in_and_comes_back() {
    // Places in a stream are its addresses, and `Op::At` reads the stream
    // it is in: the input from outside, the stream from inside.
    let whole = |pos: i64, end: i64| {
        let body = seq([at(pos, end, field(0, seq([]))), skip(Num::Left)]);
        one(
            0,
            seq([lit(b"ab"), decode(xor(0x20), body), at(pos, end, seq([]))]),
        )
    };
    let inside = |pos: i64, end: i64| {
        let body = seq([at(pos, end, field(0, seq([]))), skip(Num::Left)]);
        one(0, seq([lit(b"ab"), decode(xor(0x20), body)]))
    };
    let outside = |pos: i64, end: i64| {
        let body = skip(Num::Left);
        one(
            0,
            seq([lit(b"ab"), decode(xor(0x20), body), at(pos, end, seq([]))]),
        )
    };
    for pos in -1..14 {
        for end in -1..14 {
            let in_stream = 7 <= pos && pos <= end && end <= 11;
            let in_input = 0 <= pos && pos <= end && end <= 6;
            let matches = |plan: &Plan| same(plan, b"abCDEF").unwrap().is_some();
            assert_eq!(matches(&inside(pos, end)), in_stream, "{pos} {end}");
            assert_eq!(matches(&outside(pos, end)), in_input, "{pos} {end}");
            assert!(!matches(&whole(pos, end)), "{pos} {end}");
        }
    }
    // The position, what is left and the byte ahead are those of the
    // stream, and those of the input again after it.
    let told = seq([
        lit(b"cd"),
        check(Num::Pos.is(10)),
        check(Num::Left.is(2)),
        check(peek(1).is(i64::from(b'f'))),
        check(peek(2).is(-1)),
        skip(2),
    ]);
    let after = seq([check(Num::Pos.is(6)), check(Num::Left.is(1)), lit(b"!")]);
    let plan = one(0, seq([lit(b"ab"), sub(4, decode(xor(0x20), told)), after]));
    assert_eq!(same(&plan, b"abCDEF!").unwrap().unwrap().end, 7);
    // A rule called in a stream reads that stream, and the rule that
    // called it reads its own again: bytes, a run of them, a primitive.
    let called = rules(vec![
        (
            0,
            1,
            seq([
                lit(b"ab"),
                sub(4, decode(xor(0x20), call(1, []))),
                field(2, bytes(ByteSet::of(b"G"))),
                keep(Prim::U8, 0),
                check(slot(0).is(i64::from(b'!'))),
            ]),
        ),
        (
            0,
            0,
            seq([field(0, lit(b"cdef")), at(12, 13, field(1, lit(b"d")))]),
        ),
    ]);
    let parsed = same(&called, b"abCDEFGGG!").unwrap().unwrap();
    let spans: Vec<_> = (parsed.spans.iter())
        .map(|span| (span.field, span.start, span.end))
        .collect();
    assert_eq!(spans, [(0, 11, 15), (1, 12, 13), (2, 6, 9)]);
    // A body that fails leaves the stream as one that matches does: what
    // is tried next reads the input, sixteen bytes at a time too.
    let long = [b'A'; 40];
    let tried = one(
        0,
        choice([
            decode(
                xor(0x20),
                seq([field(0, bytes(ByteSet::of(b"a"))), lit(b"!")]),
            ),
            seq([field(1, bytes(ByteSet::of(b"A"))), end()]),
        ]),
    );
    let parsed = same(&tried, &long).unwrap().unwrap();
    assert_eq!(
        (parsed.end, parsed.spans.len(), parsed.streams.len()),
        (40, 1, 1)
    );
    assert_eq!((parsed.spans[0].start, parsed.spans[0].end), (0, 40));
    // So does what asks the context where it reads: a place, a rule that
    // is called, another stream.
    let stream = decode(xor(0x20), seq([lit(b"aa"), fail()]));
    let after = |next: Op| {
        rules(vec![
            (0, 0, choice([stream.clone(), next])),
            (
                0,
                0,
                seq([field(0, lit(b"AA")), at(1, 2, field(1, lit(b"A")))]),
            ),
        ])
    };
    let placed = after(seq([at(1, 2, field(1, lit(b"A"))), field(0, lit(b"AA"))]));
    let parsed = same(&placed, b"AA").unwrap().unwrap();
    assert_eq!((parsed.end, parsed.spans.len()), (2, 2));
    let parsed = same(&after(call(1, [])), b"AA").unwrap().unwrap();
    assert_eq!((parsed.end, parsed.spans.len()), (2, 2));
    let again = after(decode(xor(0x20), seq([at(7, 8, lit(b"a")), lit(b"aa")])));
    let parsed = same(&again, b"AA").unwrap().unwrap();
    assert_eq!((parsed.end, parsed.streams.len()), (2, 2));
    // In a repetition, under what catches failures, and in streams of
    // streams: each round and each level comes back where it was.
    let rounds = one(0, many(sub(2, decode(xor(0x20), field(0, lit(b"ab"))))));
    let parsed = same(&rounds, b"ABABxB").unwrap().unwrap();
    assert_eq!(
        (parsed.end, parsed.spans.len(), parsed.streams.len()),
        (4, 2, 3)
    );
    for catcher in [ahead, not, also] {
        let plan = one(0, seq([catcher(decode(xor(0x20), lit(b"ab"))), lit(b"AB")]));
        same(&plan, b"AB").unwrap();
        same(&plan, b"Ab").unwrap();
    }
    let inner = seq([field(0, lit(b"wa")), decode(xor(1), field(1, lit(b"sq")))]);
    let nested = one(
        0,
        seq([lit(b"#"), decode(Decoder::Codec(Codec::Hex), inner), end()]),
    );
    assert_eq!(
        streams(&nested, b"#77617270"),
        [(10, b"warp".to_vec()), (15, b"sq".to_vec())]
    );
}

#[test]
fn bytes_that_cannot_be_decoded_do_not_match_in_compiled_code() {
    let plan = one(0, all(zlib()));
    for cut in 0..ZLIB.len() {
        assert_eq!(same(&plan, &ZLIB[..cut]), Ok(None), "{cut}");
    }
    for at in 0..ZLIB.len() {
        let mut changed = ZLIB.to_vec();
        changed[at] ^= 0x10;
        assert_eq!(same(&plan, &changed), Ok(None), "{at}");
        // It is a failure as any other: something else may match there.
        let or_plain = one(0, choice([all(zlib()), field(1, skip(Num::Left))]));
        let parsed = same(&or_plain, &changed).unwrap().unwrap();
        assert_eq!(
            (parsed.spans[0].field, parsed.streams.len()),
            (1, 0),
            "{at}"
        );
    }
    assert_eq!(same(&plan, TEXT), Ok(None));
    let hex = one(0, all(Decoder::Codec(Codec::Hex)));
    assert_eq!(streams(&hex, b"7761"), [(5, b"wa".to_vec())]);
    assert_eq!(same(&hex, b"77x1"), Ok(None));
    // A stream that is shown to need more room and then fails.
    let mut wrong = ZEROS.to_vec();
    wrong[25] ^= 1;
    assert_eq!(same(&plan, &wrong), Ok(None));
}

#[test]
fn both_engines_give_up_where_a_stream_is_too_much() {
    let within = |plan: &Plan, input: &[u8], most: u64| {
        let program = Program::compile(plan).unwrap();
        let what = || format!("{plan:?}");
        let (answer, steps) = agree_within(plan, &program, input, most, &what);
        (answer.map(|parsed| parsed.map(|parsed| parsed.end)), steps)
    };
    let gave_up = |most| (Err(Error::TooManySteps { most }), most);
    // The steps: forty bytes xored take six, 4096 zeros in zlib 259.
    let xored = one(0, all(xor(1)));
    assert_eq!(within(&xored, &[0; 40], 6), (Ok(Some(40)), 6));
    for most in 0..6 {
        assert_eq!(within(&xored, &[0; 40], most), gave_up(most));
    }
    let zeros = one(0, all(zlib()));
    assert_eq!(within(&zeros, ZEROS, 259), (Ok(Some(26)), 259));
    for most in [258, 200, 45, 44, 3, 2, 1, 0] {
        assert_eq!(within(&zeros, ZEROS, most), gave_up(most));
    }
    // A failure that the run cannot pay for.
    let mut wrong = ZLIB.to_vec();
    wrong[45] ^= 1;
    let or_not = one(0, choice([all(zlib()), seq([])]));
    assert_eq!(within(&or_not, &wrong, 66), (Ok(Some(0)), 66));
    for most in [65, 30, 4, 3] {
        assert_eq!(within(&or_not, &wrong, most), gave_up(most));
    }
    // The bytes the streams hold, all together.
    let holding = |plan: &Plan, input: &[u8], decoded: u64| {
        let program = Program::compile(plan).unwrap();
        let (mut spans, mut streams) = (Vec::new(), Vec::new());
        let bounds = Bounds {
            fields: usize::MAX,
            steps: most_steps(input.len()),
            decoded,
        };
        let answer = (program.run_within(input, &mut spans, &mut streams, bounds)).0;
        answer.map(|end| end.map(|_| streams.len()))
    };
    let over = |most| Err(Error::TooMuchDecoded { most });
    assert_eq!(holding(&xored, &[0; 40], 40), Ok(Some(1)));
    assert_eq!(holding(&xored, &[0; 40], 39), over(39));
    assert_eq!(holding(&xored, &[], 0), Ok(Some(1)));
    assert_eq!(
        holding(&one(0, all(Decoder::Rotate(num(1)))), &[0; 40], 39),
        over(39)
    );
    assert_eq!(holding(&zeros, ZLIB, 69), Ok(Some(1)));
    assert_eq!(holding(&zeros, ZLIB, 68), over(68));
    assert_eq!(holding(&zeros, ZEROS, 4096), Ok(Some(1)));
    assert_eq!(holding(&zeros, ZEROS, 4095), over(4095));
    assert_eq!(holding(&zeros, ZEROS, 600), over(600));
    let two = one(0, seq([sub(16, all(xor(1))), all(xor(1))]));
    assert_eq!(holding(&two, &[0; 40], 40), Ok(Some(2)));
    assert_eq!(holding(&two, &[0; 40], 39), over(39));
    let tried = one(0, choice([seq([all(xor(1)), fail()]), all(xor(2))]));
    assert_eq!(holding(&tried, &[0; 40], 80), Ok(Some(2)));
    assert_eq!(holding(&tried, &[0; 40], 79), over(79));
    // Neither is a failure that something catches.
    let caught = one(0, choice([all(xor(1)), seq([])]));
    assert_eq!(holding(&caught, &[0; 40], 39), over(39));
    assert_eq!(within(&caught, &[0; 40], 5), gave_up(5));
    for catcher in [ahead, not, also, many] {
        let plan = one(0, seq([catcher(all(xor(1))), many(skip(1))]));
        assert_eq!(holding(&plan, &[0; 40], 39), over(39), "{plan:?}");
        assert_eq!(within(&plan, &[0; 40], 5), gave_up(5), "{plan:?}");
    }
    // Nor one that the rule which called keeps to itself.
    let plan = rules(vec![
        (0, 0, choice([call(1, []), seq([])])),
        (0, 0, all(xor(1))),
    ]);
    assert_eq!(holding(&plan, &[0; 40], 39), over(39));
    assert_eq!(within(&plan, &[0; 40], 6), gave_up(6));
}

#[test]
fn a_few_bytes_that_stand_for_a_gibibyte_end_both_runs_at_the_same_point() {
    let bomb = bomb();
    assert_eq!(bomb.len(), 225);
    let plan = one(0, decode(zlib(), decode(zlib(), all(zlib()))));
    let program = Program::compile(&plan).unwrap();
    let what = || "the bomb".to_string();
    // The steps of a run pay for less than a gibibyte.
    let most = most_steps(bomb.len());
    let ended = agree_within(&plan, &program, &bomb, most, &what);
    assert_eq!(ended, (Err(Error::TooManySteps { most }), most));
    // With steps enough, the streams would hold more than they may.
    let ended = agree_within(&plan, &program, &bomb, 1 << 40, &what);
    let held = most_decoded(bomb.len());
    assert_eq!(ended, (Err(Error::TooMuchDecoded { most: held }), 130_696));
    // Two levels of it are a stream as any other.
    let two = one(0, decode(zlib(), all(zlib())));
    let program = Program::compile(&two).unwrap();
    let parsed = agree_within(&two, &program, &bomb, most, &what).0;
    assert_eq!(parsed.unwrap().unwrap().streams[1].bytes.len(), 1_043_644);
}

#[test]
fn streams_that_nest_without_end_are_too_deep_in_both_engines() {
    let forever = one(0, decode(xor(1), call(0, [])));
    assert_eq!(same(&forever, b"a"), Err(Error::TooDeep));
    assert_eq!(same(&forever, b""), Err(Error::TooDeep));
    let mut nested = end();
    for _ in 0..MAX_NESTING - 1 {
        nested = decode(xor(1), nested);
    }
    assert_eq!(streams(&one(0, nested), b"").len(), MAX_NESTING - 1);
    // Through calls, as deep as the bound allows and no deeper.
    let levels = |count: i64| {
        rules(vec![
            (0, 0, call(1, [num(count)])),
            (
                1,
                1,
                switch_or(
                    slot(0),
                    [case(0, skip(Num::Left))],
                    decode(xor(1), call(1, [slot(0) - 1])),
                ),
            ),
        ])
    };
    let deepest = (MAX_DEPTH as i64 - 2) / 3;
    let parsed = same(&levels(deepest), b"ab").unwrap().unwrap();
    assert_eq!(parsed.streams.len(), deepest as usize);
    assert_eq!(same(&levels(deepest + 1), b"ab"), Err(Error::TooDeep));
}

#[test]
fn a_unit_that_decodes_holds_no_address_and_is_kept_as_any_other() {
    // The text of the code is the same wherever it is made: the function
    // that decodes is found in the context, and a constant key is written
    // in the frame.
    let plan = one(
        0,
        seq([all(Decoder::XorBytes(b"key".to_vec())), all(zlib())]),
    );
    let texts = ir(&plan).unwrap();
    let text = &texts[0].1;
    let decode = std::mem::offset_of!(Context, decode);
    assert_eq!(text.matches(&format!("v0+{decode}")).count(), 2, "{text}");
    assert_eq!(text.matches("call_indirect").count(), 2, "{text}");
    assert_eq!(text.matches("explicit_slot 3").count(), 1, "{text}");
    assert_eq!(text.matches("iconst.i8").count(), 3, "{text}");
    assert_eq!(ir(&plan).unwrap(), texts);
    // From its text, and from a store, it runs as when it was compiled.
    let input = b"\x1c\x04\x0b\x1b";
    let expected = run(&one(0, all(Decoder::XorBytes(b"key".to_vec()))), input);
    let keyed = one(0, all(Decoder::XorBytes(b"key".to_vec())));
    let learned = Program::from_ir(&keyed, &ir(&keyed).unwrap()).unwrap();
    assert_eq!(learned.run(input), expected);
    assert_eq!(expected.unwrap().unwrap().streams[0].bytes, b"warp");
    let dir = store::Dir::new();
    let first = dir.units();
    assert_eq!(
        first.compile(&keyed).unwrap().run(input),
        learned.run(input)
    );
    let again = dir.units();
    assert_eq!(
        again.compile(&keyed).unwrap().run(input),
        learned.run(input)
    );
    assert_eq!(again.counts().taken, 1);
    // What the code is handed when a stream cannot be had.
    assert_eq!((emit::FAIL, emit::TOO_LONG, emit::TOO_MUCH), (-1, -4, -5));
}

#[test]
fn a_list_kept_between_runs_holds_the_streams_of_the_last_one() {
    let plan = one(
        0,
        choice([
            seq([lit(b"x"), all(xor(0x20))]),
            field(1, seq([lit(b"y"), skip(Num::Left)])),
        ]),
    );
    let program = Program::compile(&plan).unwrap();
    let (mut spans, mut streams) = (Vec::new(), Vec::new());
    assert_eq!(
        program.run_into(b"xAB", &mut spans, &mut streams),
        Ok(Some(3))
    );
    assert_eq!((spans.len(), streams.len()), (1, 1));
    assert_eq!(streams[0].bytes, b"ab");
    assert_eq!(
        program.run_into(b"yAB", &mut spans, &mut streams),
        Ok(Some(3))
    );
    assert_eq!((spans.len(), streams.len()), (1, 0));
    // A run that does not match leaves nothing of the one before.
    let ran = program.run_into(b"xAB", &mut spans, &mut streams);
    assert_eq!((ran, streams.len()), (Ok(Some(3)), 1));
    let ran = program.run_into(b"", &mut spans, &mut streams);
    assert_eq!((ran, spans.len(), streams.len()), (Ok(None), 0, 0));
    // In the tiers too, whichever engine runs.
    let tiered = Tiered::new(plan, Arc::new(Units::new())).unwrap();
    for compiled in [false, true] {
        assert_eq!(tiered.compiled(), compiled);
        assert_eq!(
            tiered.run_into(b"xAB", &mut spans, &mut streams),
            Ok(Some(3))
        );
        assert_eq!((spans.len(), streams[0].bytes.as_slice()), (1, &b"ab"[..]));
        assert_eq!(
            tiered.run_into(b"yAB", &mut spans, &mut streams),
            Ok(Some(3))
        );
        assert_eq!((spans.len(), streams.len()), (1, 0));
        let ran = tiered.run_into(b"xAB", &mut spans, &mut streams);
        assert_eq!((ran, streams.len()), (Ok(Some(3)), 1));
        let ran = tiered.run_into(b"", &mut spans, &mut streams);
        assert_eq!((ran, spans.len(), streams.len()), (Ok(None), 0, 0));
        assert_eq!(tiered.run(b"xAB").unwrap().unwrap().streams.len(), 1);
        tiered.expect(u64::MAX);
        tiered.run(b"xAB").unwrap();
    }
}
