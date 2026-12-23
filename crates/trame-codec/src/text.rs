//! Base64 and hex, on one line or on several.
//!
//! The digits are decoded and encoded by the crates `base64` and
//! `faster-hex`, which were measured faster than what trame wrote
//! (`benches/own`, run by `benches/codecs.rs`). Lines, padding, the bound
//! and the place of what is wrong are done here.
//!
//! Decoding steps over line feeds and carriage returns wherever they stand,
//! takes base64 with its padding or with none, and does not look at the
//! unused bits of the last digit: they are what an encoder chose.

use crate::{Codec, Error, Settings, Wrong, error};
use base64::Engine;
use base64::engine::general_purpose::GeneralPurposeConfig;
use base64::engine::{DecodePaddingMode, Simd};
use std::borrow::Cow;
use std::sync::LazyLock;

fn is_break(byte: u8) -> bool {
    matches!(byte, b'\n' | b'\r')
}

/// The text without its line breaks.
fn on_one_line(input: &[u8]) -> Cow<'_, [u8]> {
    let mut breaks = memchr::memchr2_iter(b'\n', b'\r', input).peekable();
    if breaks.peek().is_none() {
        return Cow::Borrowed(input);
    }
    let mut line = Vec::with_capacity(input.len());
    let mut from = 0;
    for at in breaks {
        line.extend_from_slice(&input[from..at]);
        from = at + 1;
    }
    line.extend_from_slice(&input[from..]);
    Cow::Owned(line)
}

/// Cuts a text of one line into lines.
fn cut(out: &mut Vec<u8>, settings: &Settings<'_>) {
    let width = settings.line_width.unwrap_or(0);
    let end = settings.line_end.unwrap_or(b"\n");
    let len = out.len();
    if width == 0 || len <= width {
        return;
    }
    let breaks = (len - 1) / width;
    out.resize(len + breaks * end.len(), 0);
    // From the last line to the first: each moves to the right, over what
    // has already moved.
    for line in (1..=breaks).rev() {
        let from = line * width;
        let to = from + line * end.len();
        out.copy_within(from..len.min(from + width), to);
        out[to - end.len()..to].copy_from_slice(end);
    }
}

// Base64.

/// For each alphabet, without and with padding. Making one fills its tables,
/// which takes longer than a short text.
static ENGINES: LazyLock<[[Simd; 2]; 2]> = LazyLock::new(|| {
    let config = |padded| {
        GeneralPurposeConfig::new()
            .with_encode_padding(padded)
            .with_decode_padding_mode(DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true)
    };
    [
        [false, true].map(|padded| Simd::standard(config(padded))),
        [false, true].map(|padded| Simd::url_safe(config(padded))),
    ]
});

fn engine(codec: Codec, padded: bool) -> &'static Simd {
    &ENGINES[usize::from(codec == Codec::Base64Url)][usize::from(padded)]
}

fn is_base64(codec: Codec, byte: u8) -> bool {
    let more = if codec == Codec::Base64Url {
        b"-_"
    } else {
        b"+/"
    };
    byte.is_ascii_alphanumeric() || more.contains(&byte)
}

/// How many bytes so many digits of base64 hold.
fn held(digits: usize) -> usize {
    digits / 4 * 3 + [0, 0, 1, 2][digits % 4]
}

pub fn decode_base64(
    codec: Codec,
    input: &[u8],
    max: usize,
    out: &mut Vec<u8>,
) -> Result<usize, Error> {
    let line = on_one_line(input);
    let padding = line.iter().rev().take(2).take_while(|byte| **byte == b'=');
    let pads = padding.count();
    let size = held(line.len() - pads);
    // The crate takes a group that lacks one `=` of two.
    let whole = pads == 0 || line.len().is_multiple_of(4);
    if whole && size <= max {
        out.resize(size, 0);
        if engine(codec, true).decode_slice(&line, out) == Ok(size) {
            return Ok(input.len());
        }
    }
    Err(wrong_base64(codec, input, max))
}

/// What is wrong first in a text that was refused.
fn wrong_base64(codec: Codec, input: &[u8], max: usize) -> Error {
    let (mut digits, mut pads) = (0, 0);
    for (at, &byte) in input.iter().enumerate() {
        let wrong = if is_break(byte) {
            continue;
        } else if byte == b'=' {
            pads += 1;
            // A group holds two digits at least, and four characters.
            (digits % 4 < 2 || digits % 4 + pads > 4).then_some(Wrong::Padding)
        } else if !is_base64(codec, byte) {
            Some(Wrong::Digit)
        } else if pads > 0 {
            Some(Wrong::Padding)
        } else {
            digits += 1;
            (held(digits) > max).then_some(Wrong::TooMuch)
        };
        if let Some(wrong) = wrong {
            return Error { wrong, at };
        }
    }
    let wrong = if pads > 0 {
        Wrong::Padding
    } else {
        Wrong::Truncated
    };
    let at = input.len();
    Error { wrong, at }
}

pub fn encode_base64(codec: Codec, input: &[u8], settings: &Settings<'_>, out: &mut Vec<u8>) {
    let padded = settings.padding.unwrap_or(true);
    let size = base64::encoded_len(input.len(), padded).expect("the text fits in memory");
    out.resize(size, 0);
    engine(codec, padded)
        .encode_slice(input, out)
        .expect("the buffer has the size of the text");
    cut(out, settings);
}

// Hex.

pub fn decode_hex(input: &[u8], max: usize, out: &mut Vec<u8>) -> Result<usize, Error> {
    let line = on_one_line(input);
    if line.len() / 2 <= max {
        out.resize(line.len() / 2, 0);
        if faster_hex::hex_decode(&line, out).is_ok() {
            return Ok(input.len());
        }
    }
    let mut digits = 0;
    for (at, &byte) in input.iter().enumerate() {
        if is_break(byte) {
            continue;
        }
        if !byte.is_ascii_hexdigit() {
            return error(Wrong::Digit, at);
        }
        digits += 1;
        if digits / 2 > max {
            return error(Wrong::TooMuch, at);
        }
    }
    error(Wrong::Truncated, input.len())
}

pub fn encode_hex(input: &[u8], settings: &Settings<'_>, out: &mut Vec<u8>) {
    out.resize(2 * input.len(), 0);
    match settings.upper.unwrap_or(false) {
        true => faster_hex::hex_encode_upper(input, out),
        false => faster_hex::hex_encode(input, out),
    }
    .expect("the buffer has the size of the text");
    cut(out, settings);
}
