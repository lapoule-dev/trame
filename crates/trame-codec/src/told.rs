//! What the bytes of a file tell of the encoder that wrote them, and how
//! many bytes an encoder writes at most.
//!
//! Decoding does not need what an encoder was told, and does not keep it. A
//! writer that changes what is under a codec needs it, for the bytes that
//! did not change to stay as they were: [`told`] finds it again, by the
//! shape of a text and by trials of a compressor, and holds what it found
//! against the bytes.

use crate::{Codec, Knob, Settings, encode};

/// How many times [`told`] encodes at most to find the settings of a
/// compressor, whatever is left to find.
pub const TRIALS: usize = 64;

/// How many bytes [`told`] encodes at most over all its trials, when there
/// is more than one: of something longer, fewer settings are tried.
pub const TRIED: usize = 1 << 28;

/// How many bytes [`encode`] writes at most for so many, with these
/// settings: nothing when that is more than can be counted.
///
/// It is for a caller to refuse what would take too much before any of it
/// is written: lines of a few digits that each end with many bytes take as
/// much as the settings say.
pub fn most(codec: Codec, len: usize, settings: &Settings<'_>) -> Option<usize> {
    let lines = |digits: usize| match settings.line_width.unwrap_or(0) {
        0 => Some(digits),
        width => {
            let end = settings.line_end.map_or(1, <[u8]>::len);
            digits.checked_add((digits / width).checked_mul(end)?)
        }
    };
    match codec {
        Codec::Base64 | Codec::Base64Url => lines(len.div_ceil(3).checked_mul(4)?),
        Codec::Hex => lines(len.checked_mul(2)?),
        // What cannot be compressed is stored, in blocks that each have a
        // header: a quarter more covers the smallest blocks of any of them,
        // and what a stream has around its data.
        Codec::Zlib
        | Codec::Gzip
        | Codec::Deflate
        | Codec::Lz4
        | Codec::Zstd
        | Codec::Snappy
        | Codec::Lz4Block => len.checked_add(len / 4)?.checked_add(1024),
    }
}

/// The settings that give `encoded` again from what it decodes to, when the
/// encoder is told what `known` says and the settings `recorded` are those
/// to find. Nothing when none that is tried gives these bytes: they are
/// then those of another encoder, or of settings that are not tried.
///
/// A setting that the bytes do not show, as the padding of a base64 that
/// needs none, stays as `known` has it.
pub fn told<'a>(
    codec: Codec,
    encoded: &'a [u8],
    decoded: &[u8],
    known: &Settings<'a>,
    recorded: &[Knob],
) -> Option<Settings<'a>> {
    let mut out = Vec::new();
    let mut gives = |settings: &Settings<'a>| {
        encode(codec, decoded, settings, &mut out).is_ok() && out == encoded
    };
    let has = |knob: Knob| recorded.contains(&knob) && codec.knobs().contains(&knob);
    let mut settings = *known;
    // A text shows how it was written.
    let is_break = |byte: &u8| matches!(byte, b'\n' | b'\r');
    if has(Knob::LineWidth) || has(Knob::LineEnd) {
        let first = encoded.iter().position(is_break);
        let end = first.map(|first| {
            let after = encoded[first..].iter().position(|byte| !is_break(byte));
            &encoded[first..first + after.unwrap_or(encoded.len() - first)]
        });
        if has(Knob::LineWidth) {
            settings.line_width = Some(first.unwrap_or(0));
        }
        if let (true, Some(end)) = (has(Knob::LineEnd), end) {
            settings.line_end = Some(end);
        }
    }
    if has(Knob::Padding) {
        let last = encoded.iter().rev().find(|byte| !is_break(byte));
        match (last, decoded.len() % 3) {
            (Some(b'='), _) => settings.padding = Some(true),
            (Some(_), 1 | 2) => settings.padding = Some(false),
            _ => {}
        }
    }
    if has(Knob::Upper) {
        let is_upper = |byte: &u8| byte.is_ascii_uppercase();
        let is_lower = |byte: &u8| byte.is_ascii_lowercase();
        match (encoded.iter().any(is_upper), encoded.iter().any(is_lower)) {
            (true, false) => settings.upper = Some(true),
            (false, true) => settings.upper = Some(false),
            _ => {}
        }
    }
    let tried = [Knob::Effort, Knob::Strategy, Knob::Memory, Knob::Window];
    if !tried.into_iter().any(has) {
        return gives(&settings).then_some(settings);
    }
    // A compressor is tried: the settings that most encoders are given
    // first.
    let one = |knob: Knob, known: Option<i32>, all: &[i32]| match has(knob) {
        true => all.iter().map(|value| Some(*value)).collect(),
        false => vec![known],
    };
    // The header of zlib says the window.
    let window = match (codec, encoded.first()) {
        (Codec::Zlib, Some(first)) if first & 0xf == 8 => {
            vec![(i32::from(first >> 4) + 8).clamp(8, 15)]
        }
        _ => vec![15, 14, 13, 12, 11, 10, 9],
    };
    let efforts = one(Knob::Effort, known.effort, &[6, 9, 1, 8, 7, 5, 4, 3, 2, 0]);
    let strategies = one(Knob::Strategy, known.strategy, &[0, 3, 2, 1, 4]);
    let memories = one(Knob::Memory, known.memory, &[8, 9, 7, 6, 5, 4, 3, 2, 1]);
    let windows = one(Knob::Window, known.window, &window);
    let trials = (TRIED / decoded.len().max(1)).clamp(1, TRIALS);
    let mut left = trials;
    for window in &windows {
        for memory in &memories {
            for strategy in &strategies {
                for effort in &efforts {
                    if left == 0 {
                        return None;
                    }
                    left -= 1;
                    let settings = Settings {
                        effort: *effort,
                        strategy: *strategy,
                        memory: *memory,
                        window: *window,
                        ..settings
                    };
                    if gives(&settings) {
                        return Some(settings);
                    }
                }
            }
        }
    }
    None
}
