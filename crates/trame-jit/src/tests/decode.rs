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

fn all(decoder: Decoder) -> Op {
    decode(decoder, field(0, skip(Num::Left)))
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

/// A constant key of as many bytes as a plan may hold: longer than a
/// register, and than the bytes it is used on.
#[test]
fn a_constant_key_is_of_any_length() {
    let bytes: Vec<u8> = (0..=255).rev().chain(0..100).collect();
    for len in [1, 2, 3, 7, 8, 9, 16, 17, 255, 256] {
        let key: Vec<u8> = (0..=255).take(len).collect();
        let plan = one(0, all(Decoder::XorBytes(key.clone())));
        let keyed = bytes.iter().zip(key.iter().cycle());
        let expected: Vec<u8> = keyed.map(|(byte, key)| byte ^ key).collect();
        assert_eq!(streams(&plan, &bytes)[0].1, expected, "{len}");
        assert_eq!(streams(&plan, &bytes[..5])[0].1, expected[..5], "{len}");
    }
}

#[test]
fn bytes_that_cannot_be_decoded_do_not_match_in_compiled_code() {
    // Cut short, or changed: at the head, in the middle and at the end.
    let changed = |at: usize| {
        let mut changed = ZLIB.to_vec();
        changed[at] ^= 0x10;
        changed
    };
    let plan = one(0, all(zlib()));
    let or_plain = one(0, choice([all(zlib()), field(1, skip(Num::Left))]));
    for at in [0, 1, 2, 20, ZLIB.len() - 4, ZLIB.len() - 1] {
        for wrong in [ZLIB[..at].to_vec(), changed(at)] {
            assert_eq!(same(&plan, &wrong), Ok(None), "{at}");
            // It is a failure as any other: something else may match there.
            let parsed = same(&or_plain, &wrong).unwrap().unwrap();
            assert_eq!((parsed.spans[0].field, parsed.streams.len()), (1, 0));
        }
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
    // that decodes is found in the context, and a constant key stands
    // among the tables of the unit.
    let plan = one(
        0,
        seq([all(Decoder::XorBytes(b"key".to_vec())), all(zlib())]),
    );
    let texts = ir(&plan).unwrap();
    let text = &texts[0].1;
    let decode = std::mem::offset_of!(Context, decode);
    assert_eq!(text.matches(&format!("v0+{decode}")).count(), 2, "{text}");
    // And one that makes room for both fields.
    assert_eq!(text.matches("call_indirect").count(), 3, "{text}");
    assert_eq!(text.matches("explicit_slot").count(), 0, "{text}");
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
