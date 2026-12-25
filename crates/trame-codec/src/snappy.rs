//! Raw Snappy blocks, with no frame around them, by the crate `snap`.
//!
//! A block states the length of its data, then holds it: it has no mark of
//! its end, so the whole input is one block.

use crate::{Error, Wrong, error};
use snap::raw::{Decoder, Encoder, decompress_len, max_compress_len};

/// More than what a byte of a block can stand for: a copy of 64 bytes takes
/// 3. A length past this many times the input is not true.
const MOST_PER_BYTE: usize = 32;

pub fn decode(input: &[u8], max: usize, out: &mut Vec<u8>) -> Result<usize, Error> {
    if input.is_empty() {
        return error(Wrong::Truncated, 0);
    }
    let Ok(len) = decompress_len(input) else {
        return error(Wrong::Header, 0);
    };
    if len > max {
        return error(Wrong::TooMuch, 0);
    }
    // No room is made for a length that the input cannot hold.
    if len > input.len().saturating_mul(MOST_PER_BYTE) {
        return error(Wrong::Corrupt, 0);
    }
    out.resize(len, 0);
    match Decoder::new().decompress(input, out) {
        Ok(written) if written == len => Ok(input.len()),
        _ => error(Wrong::Corrupt, 0),
    }
}

pub fn encode(input: &[u8], out: &mut Vec<u8>) {
    out.resize(max_compress_len(input.len()), 0);
    let written = Encoder::new()
        .compress(input, out)
        .expect("an input of under 4 GiB and room for it");
    out.truncate(written);
}
