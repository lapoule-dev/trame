//! Deflate alone, in zlib and in gzip, by the crate `zlib-rs`.

use crate::{Codec, Error, Settings, Wrong, error};
use zlib_rs::{
    Deflate, DeflateConfig, DeflateFlush, Inflate, InflateError, InflateFlush, Method, Status,
    Strategy, compress_bound,
};

/// What zlib adds to the window to say gzip.
const GZIP: i32 = 16;

pub fn decode(codec: Codec, input: &[u8], max: usize, out: &mut Vec<u8>) -> Result<usize, Error> {
    let mut state = match codec {
        Codec::Zlib => Inflate::new(true, 15),
        Codec::Gzip => Inflate::new(true, 15 + GZIP as u8),
        _ => Inflate::new(false, 15),
    };
    loop {
        let (taken, given) = (state.total_in() as usize, state.total_out() as usize);
        // Once all that is accepted is there, one byte more is too much; a
        // stream that ends here still has its end to read.
        let mut more = [0];
        let room = if given == max {
            &mut more[..]
        } else {
            if given == out.len() {
                out.resize(room(given, input.len(), max), 0);
            }
            &mut out[given..]
        };
        let status = state.decompress(&input[taken..], room, InflateFlush::NoFlush);
        let (now, total) = (state.total_in() as usize, state.total_out() as usize);
        if total > max {
            return error(Wrong::TooMuch, now);
        }
        match status {
            Ok(Status::StreamEnd) => {
                out.truncate(total);
                return Ok(now);
            }
            // There was room and nothing moved: it waits for more input.
            Ok(_) if (now, total) == (taken, given) => {
                return error(Wrong::Truncated, input.len());
            }
            Ok(_) => {}
            Err(InflateError::NeedDict { .. }) => return error(Wrong::Dictionary, now - 4),
            Err(_) => return Err(wrong(state.error_message(), now)),
        }
    }
}

/// How many bytes there is room for once these are given: twice as many, so
/// that what holds hundreds of times its size is read in a few turns.
fn room(given: usize, input: usize, max: usize) -> usize {
    let first = input.saturating_mul(4).max(64);
    (2 * given).max(first).min(max)
}

/// An error of `zlib-rs`, which says what it is by its message only. The
/// messages are those of zlib.
fn wrong(message: Option<&str>, now: usize) -> Error {
    let (wrong, at) = match message.unwrap_or_default() {
        "incorrect header check"
        | "unknown compression method"
        | "invalid window size"
        | "unknown header flags set" => (Wrong::Header, 0),
        "header crc mismatch" => (Wrong::Checksum, now - 2),
        "incorrect data check" => (Wrong::Checksum, now - 4),
        "incorrect length check" => (Wrong::Length, now - 4),
        _ => (Wrong::Corrupt, now),
    };
    Error { wrong, at }
}

pub fn encode(codec: Codec, input: &[u8], settings: &Settings<'_>, out: &mut Vec<u8>) {
    let window = settings.window.unwrap_or(15);
    let config = DeflateConfig {
        level: settings.effort.unwrap_or(6),
        method: Method::Deflated,
        window_bits: match codec {
            Codec::Zlib => window,
            Codec::Gzip => window + GZIP,
            _ => -window,
        },
        mem_level: settings.memory.unwrap_or(8),
        strategy: Strategy::try_from(settings.strategy.unwrap_or(0)).expect("checked before"),
    };
    // The crate takes less than 4 GiB at a time.
    compress(input, config, 1 << 30, out);
}

fn compress(input: &[u8], config: DeflateConfig, piece: usize, out: &mut Vec<u8>) {
    let mut state = Deflate::new_with_config(config);
    if config.level == 0 {
        // How the data is cut into stored blocks follows the room there is:
        // with room for all of it, it is cut as `compress2` of zlib does.
        out.resize(compress_bound(input.len()), 0);
    }
    loop {
        let (taken, given) = (state.total_in() as usize, state.total_out() as usize);
        if given == out.len() {
            out.resize((2 * given).max(input.len() / 4).max(64), 0);
        }
        let end = input.len().min(taken + piece);
        let flush = match end == input.len() {
            true => DeflateFlush::Finish,
            false => DeflateFlush::NoFlush,
        };
        let status = state.compress(&input[taken..end], &mut out[given..], flush);
        if status.expect("the settings are checked before") == Status::StreamEnd {
            out.truncate(state.total_out() as usize);
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_holds_much_is_read_in_few_turns() {
        // The room of each turn, up to all that is accepted.
        let turns = |input: usize, max: usize| {
            let next = |given: &usize| Some(room(*given, input, max));
            let turns = std::iter::successors(Some(0), next).skip(1);
            let turns: Vec<usize> = turns.take(100).collect();
            let last = turns.iter().position(|&given| given == max);
            turns[..=last.expect("a last turn")].to_vec()
        };
        assert_eq!(turns(10, 1000), [64, 128, 256, 512, 1000]);
        assert_eq!(turns(100, 1000), [400, 800, 1000]);
        assert_eq!(turns(300, 1000), [1000]);
        assert_eq!(turns(10, 1 << 30).len(), 25);
    }

    #[test]
    fn an_input_given_in_pieces_is_one_stream() {
        let input: Vec<u8> = (0..5000u32).flat_map(|n| (n * n).to_le_bytes()).collect();
        for piece in [1000, 19_999, 20_000, 20_001] {
            let (mut packed, mut back) = (Vec::new(), Vec::new());
            compress(&input, DeflateConfig::new(6), piece, &mut packed);
            let used = decode(Codec::Zlib, &packed, input.len(), &mut back);
            assert_eq!(used, Ok(packed.len()), "{piece}");
            assert!(back == input, "{piece}");
        }
    }
}
