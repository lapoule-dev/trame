//! Zstandard, by the crate `ruzstd`.

use crate::{Error, Wrong, error, number, skippable};
use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};
use ruzstd::encoding::{CompressionLevel, compress};

const MAGIC: u64 = 0xfd2f_b528;
/// The most a header takes.
const HEADER: usize = 18;
/// The most a block holds.
const BLOCK: usize = 128 << 10;

pub fn decode(input: &[u8], max: usize, out: &mut Vec<u8>) -> Result<usize, Error> {
    let truncated = Error {
        wrong: Wrong::Truncated,
        at: input.len(),
    };
    match number(input, 0, 4) {
        None => return Err(truncated),
        Some(MAGIC) => {}
        Some(_) => return skippable(input).unwrap_or(error(Wrong::Header, 0)),
    }
    let flags = *input.get(4).ok_or(truncated)?;
    let one_segment = flags & 1 << 5 != 0;
    if flags & 1 << 3 != 0 {
        return error(Wrong::Header, 4);
    }
    let size_of_dictionary = [0, 1, 2, 4][usize::from(flags & 3)];
    let size_of_size = match flags >> 6 {
        0 => usize::from(one_segment),
        more => 1 << more,
    };
    let dictionary = 5 + usize::from(!one_segment);
    let size = dictionary + size_of_dictionary;
    let start = size + size_of_size;
    let stated = number(input, size, size_of_size).ok_or(truncated)?;
    // Two bytes count from 256.
    let stated = stated + if size_of_size == 2 { 256 } else { 0 };
    if number(input, dictionary, size_of_dictionary) != Some(0) {
        return error(Wrong::Dictionary, dictionary);
    }

    // The decoder keeps as many bytes as the window of the frame, whatever
    // the frame holds. No more than `max` are ever needed, so a wider window
    // is made narrower before the decoder sees it. A frame of one segment
    // has a window of the size it states.
    let mut header = [0; HEADER];
    header[..start].copy_from_slice(&input[..start]);
    if !one_segment {
        header[5] = header[5].min(window(max.max(BLOCK)));
    } else if stated > max as u64 {
        return error(Wrong::TooMuch, start);
    }
    let mut decoder = FrameDecoder::new();
    decoder.set_max_window_size(u64::MAX);
    if decoder.init(&header[..start]).is_err() {
        return error(Wrong::Header, 4);
    }
    let checksum = if flags & 1 << 2 != 0 { 4 } else { 0 };
    let end = end_of_blocks(input, start).ok_or(truncated)? + checksum;
    if end > input.len() {
        return Err(truncated);
    }

    let mut at = start;
    while !decoder.is_finished() {
        let read = decoder.decode_blocks(&input[at..end], BlockDecodingStrategy::UptoBlocks(1));
        if read.is_err() {
            return error(Wrong::Corrupt, at);
        }
        at = decoder.bytes_read_from_source() as usize;
        if decoder.can_collect() > max - out.len() {
            return error(Wrong::TooMuch, at);
        }
        let collected = decoder.collect_to_writer(&mut *out);
        collected.expect("a vector takes every byte");
    }
    if size_of_size > 0 && stated != out.len() as u64 {
        return error(Wrong::Length, size);
    }
    // The crate reads the checksum and leaves it to its caller.
    if checksum > 0 && decoder.get_checksum_from_data() != decoder.get_calculated_checksum() {
        return error(Wrong::Checksum, end - checksum);
    }
    Ok(end)
}

/// The byte that states the smallest window which is a power of two and
/// holds `size` bytes.
fn window(size: usize) -> u8 {
    let log = usize::BITS - (size - 1).leading_zeros();
    ((log - 10).min(31) as u8) << 3
}

/// Where the blocks that start at `at` end; `None` if the input ends before.
fn end_of_blocks(input: &[u8], mut at: usize) -> Option<usize> {
    loop {
        let block = number(input, at, 3)?;
        // A run is one byte, whatever its length.
        let size = if block >> 1 & 3 == 1 { 1 } else { block >> 3 };
        at += 3 + size as usize;
        if block & 1 == 1 {
            return Some(at);
        }
    }
}

pub fn encode(input: &[u8], out: &mut Vec<u8>) {
    compress(input, out, CompressionLevel::Fastest);
}
