//! Rules of the codecs that no test held: what a refusal writes, where a
//! frame of Zstandard that names a dictionary goes on, how wide a window
//! its decoder keeps, the bytes of deflate when the room of the encoder had
//! to grow, the turns a stream that holds much takes, and that decoding and
//! encoding end.

mod common;

use common::{data, rows};
use std::panic;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};
use trame_codec::{Codec, Error, Knob, Refused, Settings, Wrong, decode, encode};

const DEFLATED: [Codec; 3] = [Codec::Zlib, Codec::Gzip, Codec::Deflate];

/// How long a call of a codec may take before it is said not to end.
const LIMIT: Duration = Duration::from_secs(300);

/// What a call gives. It runs apart, and is left behind if it has not ended
/// in time: a test ends whatever a codec does.
fn in_time<T: Send + 'static>(call: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, found) = mpsc::channel();
    let apart = thread::spawn(move || done.send(call()));
    match found.recv_timeout(LIMIT) {
        Ok(given) => given,
        Err(RecvTimeoutError::Timeout) => panic!("the codec has not ended after {LIMIT:?}"),
        // It panicked, and so does the test.
        Err(RecvTimeoutError::Disconnected) => panic::resume_unwind(apart.join().unwrap_err()),
    }
}

// What the other tests of the crate call, in time.

fn decoded(codec: Codec, input: &[u8], max: usize) -> Result<(usize, Vec<u8>), Error> {
    let input = input.to_vec();
    in_time(move || common::decoded(codec, &input, max))
}

fn encoded(codec: Codec, input: &[u8], settings: Settings<'static>) -> Vec<u8> {
    let input = input.to_vec();
    in_time(move || common::encoded(codec, &input, &settings))
}

fn error(codec: Codec, input: &[u8]) -> (Wrong, usize) {
    let error = decoded(codec, input, 1 << 20).unwrap_err();
    (error.wrong, error.at)
}

// What a refusal writes.

#[test]
fn a_refusal_is_written_with_the_name_of_the_setting() {
    let knob = Refused::Knob(Knob::Upper);
    assert_eq!(knob.to_string(), "this encoder has no setting Upper");
    let value = Refused::Value(Knob::LineEnd);
    assert_eq!(
        value.to_string(),
        "this encoder does not take this value of LineEnd"
    );
    // As an encoder gives them.
    let effort = Settings {
        effort: Some(10),
        ..Settings::default()
    };
    let told = |codec| encode(codec, b"", &effort, &mut Vec::new()).unwrap_err();
    assert_eq!(
        told(Codec::Lz4).to_string(),
        "this encoder has no setting Effort"
    );
    assert_eq!(
        told(Codec::Zlib).to_string(),
        "this encoder does not take this value of Effort"
    );
}

// Zstandard.

const ZSTD: [u8; 4] = [0x28, 0xb5, 0x2f, 0xfd];
/// The types of block that need no compressor (RFC 8878, 3.1.1.2.2): the
/// bytes as they are, and one byte with the times it is repeated.
const RAW: u32 = 0;
const RUN: u32 = 1;

/// The header of a block (RFC 8878, 3.1.1.2): whether it is the last, its
/// type and its size, on three bytes.
fn block(last: bool, kind: u32, size: usize) -> [u8; 3] {
    let header = (size as u32) << 3 | kind << 1 | u32::from(last);
    let [low, middle, high, _] = header.to_le_bytes();
    [low, middle, high]
}

/// The name of a dictionary is a field of 1, 2 or 4 bytes between the
/// window and the size (RFC 8878, 3.1.1.1 and 3.1.1.1.1.6), and 0 names
/// none (section 5): the frame is read, and what follows the field is read
/// where it stands.
#[test]
fn a_frame_of_zstandard_that_names_dictionary_0_is_read() {
    let weft = [b"the weft".repeat(37), b"warp".to_vec()].concat();
    assert_eq!(weft.len(), 300);
    let blocks = [&block(true, RAW, 300)[..], &weft].concat();
    for (flag, name) in [(1, &[0; 4][..1]), (2, &[0; 4][..2]), (3, &[0; 4])] {
        let frame = |flags: u8, window: &[u8], size: &[u8]| {
            [&ZSTD[..], &[flags | flag], window, name, size, &blocks].concat()
        };
        let whole = |frame: &[u8]| {
            let read = decoded(Codec::Zstd, frame, 300);
            assert!(read == Ok((frame.len(), weft.clone())), "{flag} {read:?}");
        };
        // No size, then a size on two bytes, which count from 256, then
        // one segment, whose size takes the place of the window.
        whole(&frame(0, &[0x38], &[]));
        whole(&frame(0x40, &[0x38], &[44, 0]));
        whole(&frame(0x60, &[], &[44, 0]));
        // A size that is not that of the data is told where the size is.
        let after = 5 + name.len();
        assert_eq!(
            error(Codec::Zstd, &frame(0x40, &[0x38], &[45, 0])),
            (Wrong::Length, after + 1),
            "{flag}"
        );
        assert_eq!(
            error(Codec::Zstd, &frame(0x60, &[], &[45, 0])),
            (Wrong::Length, after),
            "{flag}"
        );
    }
}

/// A frame whose blocks are `count` runs of 128 KiB, the most a block holds
/// (RFC 8878, 3.1.1.2.4), in a window of 8 MiB, which is the one that
/// `data/zstd-19.bin` states: four bytes for each run.
fn runs(count: usize) -> Vec<u8> {
    let mut frame = [&ZSTD[..], &[0, 0x68]].concat();
    for index in 1..=count {
        frame.extend(block(index == count, RUN, 128 << 10));
        frame.push(b'w');
    }
    frame
}

/// The decoder keeps the window of the frame before it gives anything, and
/// a frame states the window it likes (RFC 8878, 3.1.1.1.2). So the window
/// is made as narrow as what is accepted: the smallest power of two that
/// holds it, and a block at least. Too much is then told at the first block
/// that neither the window nor what is accepted can take, and not once the
/// decoder holds all of a bomb.
#[test]
fn a_bomb_of_zstandard_is_stopped_whatever_window_it_states() {
    const BLOCK: usize = 128 << 10;
    let bomb = runs(64);
    for (max, blocks) in [
        // A window of one block: the second is one too many.
        (0, 2),
        (1000, 2),
        (BLOCK - 1, 2),
        // The first block is given, and the third finds no room.
        (BLOCK, 3),
        // A window of two blocks, and room for one more, then for two.
        (BLOCK + 1, 4),
        (2 * BLOCK, 5),
        // A window of four blocks, and room for two more.
        (300_000, 7),
    ] {
        let error = decoded(Codec::Zstd, &bomb, max).unwrap_err();
        let expected = (Wrong::TooMuch, 6 + 4 * blocks);
        assert_eq!((error.wrong, error.at), expected, "{max}");
    }
    // What is accepted is read to its end, in a window that is narrower
    // than the one stated.
    let frame = runs(5);
    let read = decoded(Codec::Zstd, &frame, 5 * BLOCK);
    assert!(read == Ok((frame.len(), vec![b'w'; 5 * BLOCK])));
}

// Deflate.

/// FNV-1a.
fn hash(bytes: &[u8]) -> u64 {
    let step = |hash: u64, byte: &u8| (hash ^ u64::from(*byte)).wrapping_mul(0x100_0000_01b3);
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, step)
}

/// At levels 5 and 6 `zlib-rs` looks one match ahead, and forgets what it
/// saw when a block finds no room to go to. There the bytes follow the room
/// the encoder makes: a quarter of the input, then twice as much each time
/// it is full. So the room is part of the encoder, and the settings kept
/// with a file give its bytes back as long as the room grows the same way.
#[test]
fn an_encoder_gives_the_bytes_it_gave_when_its_room_had_to_grow() {
    // What LZ4 wrote leaves something to pack, and more than a quarter.
    let input = data("lz4-high.bin");
    let given = [4, 1].map(|memory| {
        let settings = Settings {
            effort: Some(6),
            memory: Some(memory),
            ..Settings::default()
        };
        let text = encoded(Codec::Deflate, &input, settings);
        assert!(text.len() > input.len() / 4);
        let back = decoded(Codec::Deflate, &text, input.len());
        assert!(back == Ok((text.len(), input.clone())));
        (text.len(), hash(&text))
    });
    assert_eq!(
        given,
        [(5818, 16958687814382253626), (6476, 13274557815419585590)]
    );
}

/// How long each of two calls takes: the shortest of many, taken in turn,
/// so that a busy machine weighs on both.
fn shortest(mut calls: [&mut dyn FnMut(); 2]) -> [Duration; 2] {
    let mut shortest = [Duration::MAX; 2];
    for _ in 0..25 {
        for (call, shortest) in calls.iter_mut().zip(&mut shortest) {
            let start = Instant::now();
            call();
            *shortest = start.elapsed().min(*shortest);
        }
    }
    shortest
}

/// The decoder makes room for four times its input, then for twice as much
/// each time the room is full: what holds hundreds of times its size is
/// read in a few turns, in about the time one turn takes. With room for two
/// bytes more each time, it takes ten times as long and more.
#[test]
fn a_stream_that_holds_much_is_read_in_few_turns() {
    let zeros = vec![0; 256 << 10];
    for codec in DEFLATED {
        let packed = encoded(codec, &zeros, Settings::default());
        assert!(packed.len() < zeros.len() / 500);
        // Bytes after a stream are not read, and count in the room that is
        // made first: with these, it is made at once for all that comes out.
        let mut followed = packed.clone();
        followed.resize(zeros.len() / 4, 0);
        let (len, used) = (zeros.len(), packed.len());
        let ([in_turns, in_one], out) = in_time(move || {
            // Each in a buffer of its own, which is used again.
            let read = |input: &[u8], out: &mut Vec<u8>| {
                assert_eq!(decode(codec, input, len, out), Ok(used));
            };
            let (mut grown, mut at_once) = (Vec::new(), Vec::new());
            let mut in_turns = || read(&packed, &mut grown);
            let mut in_one = || read(&followed, &mut at_once);
            let times = shortest([&mut in_turns, &mut in_one]);
            (times, [grown, at_once])
        });
        assert!(out[0] == zeros && out[1] == zeros);
        assert!(in_turns < 4 * in_one, "{codec:?}: {in_turns:?} {in_one:?}");
    }
}

// What ends.

/// Each turn of the decoder of deflate takes input, gives data, or is the
/// last: a stream that ends too early is told, and is not waited for.
#[test]
fn a_stream_of_deflate_cut_short_is_told_in_time() {
    for (codec, name) in [
        (Codec::Zlib, "zlib-9.bin"),
        (Codec::Gzip, "gzip-stdin.bin"),
        (Codec::Deflate, "deflate.bin"),
    ] {
        let input = data(name);
        let len = input.len();
        for cut in [0, 1, 2, 9, 10, 11, len / 2, len - 9, len - 1] {
            let expected = (Wrong::Truncated, cut);
            assert_eq!(error(codec, &input[..cut]), expected, "{name}");
        }
    }
}

/// Each turn of the encoder of deflate takes input or writes: it ends, at
/// the level that stores as at those that pack.
#[test]
fn encoding_deflate_ends() {
    let long = rows(3000);
    for codec in DEFLATED {
        for effort in [0, 1, 6, 9] {
            let settings = Settings {
                effort: Some(effort),
                ..Settings::default()
            };
            let text = encoded(codec, &long, settings);
            let back = decoded(codec, &text, long.len());
            assert!(back == Ok((text.len(), long.clone())), "{codec:?} {effort}");
        }
    }
}
