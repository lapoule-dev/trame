//! What the tests of this crate share.
#![allow(dead_code)]

use trame_codec::{Codec, Error, Settings, Wrong, decode, encode};
use trame_testing::drawn::Choices;
pub use trame_testing::threads::in_time;

/// The text the streams of `tests/data` hold, as `make.py` writes it.
pub fn rows(count: usize) -> Vec<u8> {
    let row = |n: usize| {
        let (thread, warp) = (n * n % 13, n * 7 % 11);
        format!("{n:05} the shuttle carries thread {thread} over warp {warp}\n")
    };
    (0..count).map(row).collect::<String>().into_bytes()
}

pub fn data(name: &str) -> Vec<u8> {
    let path = format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}

pub fn encoded(codec: Codec, input: &[u8], settings: &Settings<'static>) -> Vec<u8> {
    let (input, settings) = (input.to_vec(), *settings);
    in_time(move || {
        let mut out = b"what was there before".to_vec();
        encode(codec, &input, &settings, &mut out).unwrap();
        out
    })
}

/// What decoding gives: how many bytes were taken, and the data. What was in
/// the buffer before is never seen, and after an error it holds nothing.
pub fn decoded(codec: Codec, input: &[u8], max: usize) -> Result<(usize, Vec<u8>), Error> {
    let input = input.to_vec();
    in_time(move || {
        let mut out = b"what was there before".to_vec();
        let used = decode(codec, &input, max, &mut out);
        if used.is_err() {
            assert_eq!(out, b"");
        }
        assert!(out.len() <= max);
        Ok((used?, out))
    })
}

pub fn error(codec: Codec, input: &[u8]) -> (Wrong, usize) {
    let error = decoded(codec, input, 1 << 20).unwrap_err();
    (error.wrong, error.at)
}

/// Bytes that follow no rule a codec knows, the same for the same seed.
pub fn noise(seed: usize, len: usize) -> Vec<u8> {
    let mixed = |at: usize| {
        let mixed = (seed as u64 + 1).wrapping_mul(at as u64 + 1);
        let mixed = (mixed ^ mixed >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        (mixed ^ mixed >> 32) as u8
    };
    (0..len).map(mixed).collect()
}

/// At most so many bytes: some written one by one, some repeated, some from
/// before again and some that nothing makes shorter, so that some can be
/// compressed and some cannot.
pub fn bytes(c: &mut Choices, most: usize) -> Vec<u8> {
    let mut all = Vec::new();
    while c.left() && all.len() < most && !c.one_in(6) {
        let long = c.pick(&[10, 300, 5000, 70_000]);
        let len = c.below(long);
        match c.below(4) {
            0 => all.extend(c.bytes(20)),
            1 => all.resize(all.len() + len, c.byte()),
            2 => {
                let from = c.below(all.len() + 1);
                all.extend_from_within(from..all.len().min(from + len));
            }
            _ => all.extend(noise(c.below(1000), len)),
        }
    }
    all.truncate(most);
    all
}
