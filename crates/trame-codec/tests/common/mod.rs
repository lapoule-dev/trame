//! What the tests of this crate share.
#![allow(dead_code)]

use trame_codec::{Codec, Error, Settings, Wrong, decode, encode};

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

pub fn encoded(codec: Codec, input: &[u8], settings: &Settings<'_>) -> Vec<u8> {
    let mut out = b"what was there before".to_vec();
    encode(codec, input, settings, &mut out).unwrap();
    out
}

/// What decoding gives: how many bytes were taken, and the data. What was in
/// the buffer before is never seen, and after an error it holds nothing.
pub fn decoded(codec: Codec, input: &[u8], max: usize) -> Result<(usize, Vec<u8>), Error> {
    let mut out = b"what was there before".to_vec();
    let used = decode(codec, input, max, &mut out);
    if used.is_err() {
        assert_eq!(out, b"");
    }
    assert!(out.len() <= max);
    Ok((used?, out))
}

pub fn error(codec: Codec, input: &[u8]) -> (Wrong, usize) {
    let error = decoded(codec, input, 1 << 20).unwrap_err();
    (error.wrong, error.at)
}

/// xorshift64*, the generator of the other tests of the workspace.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn below(&mut self, bound: usize) -> usize {
        (self.next() >> 11) as usize % bound
    }

    /// Up to `most` bytes, of few or of many different values, so that some
    /// can be compressed and some cannot.
    pub fn bytes(&mut self, most: usize) -> Vec<u8> {
        let len = self.below(most + 1);
        let values = [1, 2, 5, 60, 256][self.below(5)];
        (0..len).map(|_| self.below(values) as u8).collect()
    }
}
