//! The frame format of LZ4, and a block of it with no frame around it, by the
//! crate `lz4_flex`.

use crate::{Error, Wrong, error, number, skippable};
use lz4_flex::block::{DecompressError, compress, decompress_into};
use lz4_flex::frame::{BlockSize, Error as Lz4Error, FrameDecoder, FrameEncoder, FrameInfo};
use std::io::{BufRead, ErrorKind, Write};

/// More than what a byte of a block can stand for: one that makes a copy
/// longer adds 255 to it.
const MOST_PER_BYTE: usize = 256;

/// A block says neither how long it is nor how long its data are: the whole
/// input is one block.
pub fn decode_block(input: &[u8], max: usize, out: &mut Vec<u8>) -> Result<usize, Error> {
    if input.is_empty() {
        return error(Wrong::Truncated, 0);
    }
    // No room is made for more than the input can hold.
    out.resize(max.min(input.len().saturating_mul(MOST_PER_BYTE)), 0);
    match decompress_into(input, out) {
        Ok(written) => {
            out.truncate(written);
            Ok(input.len())
        }
        Err(DecompressError::OutputTooSmall { .. }) => error(Wrong::TooMuch, 0),
        Err(_) => error(Wrong::Corrupt, 0),
    }
}

pub fn encode_block(input: &[u8], out: &mut Vec<u8>) {
    *out = compress(input);
}

const MAGIC: u64 = 0x184d_2204;
const CONTENT_SIZE: u8 = 1 << 3;
/// Where the size of the content stands, when there is one.
const CONTENT_SIZE_AT: usize = 6;

pub fn decode(input: &[u8], max: usize, out: &mut Vec<u8>) -> Result<usize, Error> {
    match number(input, 0, 4) {
        None => return error(Wrong::Truncated, input.len()),
        Some(MAGIC) => {}
        Some(_) => return skippable(input).unwrap_or(error(Wrong::Header, 0)),
    }
    let mut decoder = FrameDecoder::new(input);
    let mut at = 0;
    let mut mark = None;
    // Each turn reads a block; the first reads the header too, the last the
    // mark of the end and the checksum.
    while mark.is_none_or(|mark| at <= mark) {
        let block = match decoder.fill_buf() {
            Ok(block) => block,
            Err(error) => return Err(wrong(error.into(), input, at)),
        };
        let size = block.len();
        let fits = out.len() + size <= max;
        if fits {
            out.extend_from_slice(block);
        }
        decoder.consume(size);
        let now = input.len() - decoder.get_ref().len();
        if !fits {
            return error(Wrong::TooMuch, now);
        }
        // The crate takes an input that ends between two blocks for a whole
        // frame. The header is right here, so the blocks can be followed.
        if mark.is_none() {
            mark = Some(mark_of_end(input).ok_or(Error {
                wrong: Wrong::Truncated,
                at: input.len(),
            })?);
        }
        at = now;
    }
    Ok(at)
}

/// The size of a header, from its flags.
fn header(flags: u8) -> usize {
    let content_size = if flags & CONTENT_SIZE != 0 { 8 } else { 0 };
    let dictionary = if flags & 1 != 0 { 4 } else { 0 };
    7 + content_size + dictionary
}

/// Where the mark that ends a frame stands, from the sizes of its blocks;
/// `None` if the input ends before.
fn mark_of_end(input: &[u8]) -> Option<usize> {
    let flags = *input.get(4)?;
    let checksum = if flags & 1 << 4 != 0 { 4 } else { 0 };
    let mut at = header(flags);
    loop {
        // The highest bit says that the block is stored as it is.
        let block = number(input, at, 4)?;
        if block == 0 {
            return Some(at);
        }
        at = at.checked_add(4 + (block & 0x7fff_ffff) as usize + checksum)?;
    }
}

/// An error of the crate in the block that starts at `at`, or in the header
/// before the first.
fn wrong(error: Lz4Error, input: &[u8], at: usize) -> Error {
    let flags = input.get(4).copied().unwrap_or(0);
    let block = at.max(header(flags));
    let (wrong, at) = match error {
        Lz4Error::IoError(error) if error.kind() == ErrorKind::UnexpectedEof => {
            (Wrong::Truncated, input.len())
        }
        Lz4Error::UnsupportedBlocksize(_)
        | Lz4Error::UnsupportedVersion(_)
        | Lz4Error::ReservedBitsSet => (Wrong::Header, 4),
        Lz4Error::HeaderChecksumError => (Wrong::Checksum, header(flags) - 1),
        Lz4Error::DictionaryNotSupported => (Wrong::Dictionary, header(flags) - 5),
        Lz4Error::ContentLengthError { .. } => (Wrong::Length, CONTENT_SIZE_AT),
        Lz4Error::BlockChecksumError => {
            let size = number(input, block, 4).unwrap_or(0) & 0x7fff_ffff;
            (Wrong::Checksum, block + 4 + size as usize)
        }
        // After the mark of the end.
        Lz4Error::ContentChecksumError => (Wrong::Checksum, block + 4),
        _ => (Wrong::Corrupt, block),
    };
    Error { wrong, at }
}

pub fn encode(input: &[u8], out: &mut Vec<u8>) {
    let info = FrameInfo::new()
        .block_size(BlockSize::Max64KB)
        .content_checksum(true);
    let mut encoder = FrameEncoder::with_frame_info(info, out);
    let written = encoder.write_all(input);
    written.expect("a vector takes every byte");
    encoder.finish().expect("a vector takes every byte");
}
