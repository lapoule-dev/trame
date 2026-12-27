//! Byte codecs behind one interface, and checksums ([`sums`]).
//!
//! ```
//! use trame_codec::{Codec, Settings, decode, encode};
//!
//! let (mut packed, mut bytes) = (Vec::new(), Vec::new());
//! encode(Codec::Gzip, b"warp and weft", &Settings::default(), &mut packed).unwrap();
//! let used = decode(Codec::Gzip, &packed, 1 << 20, &mut bytes).unwrap();
//! assert_eq!((used, &bytes[..]), (packed.len(), &b"warp and weft"[..]));
//! ```
//!
//! Nothing here is generic: a codec is a number, the output is a buffer the
//! caller owns and can use again, and an error is two numbers. So a call can
//! be wrapped as a plain function over a pointer and a length.
//!
//! # What decoding gives
//!
//! The bytes, and how many bytes of the input were taken. A compressed
//! format says where it ends, and one call reads one stream: a member of
//! gzip, a frame of LZ4 or Zstandard. Bytes after its end are not an error
//! and are not read: only the caller knows whether something else belongs
//! there. A skippable frame of LZ4 or Zstandard is taken, and gives nothing.
//!
//! [`decode_all`] is for a caller who knows that nothing else belongs there:
//! it reads members or frames one after the other up to the end of the
//! input, and a byte that is in none of them is an error.
//!
//! Base64, hex and a block of Snappy or of LZ4 have no end of their own: the
//! whole input is taken, or it is an error.
//!
//! # What encoding gives
//!
//! Decoding what was encoded gives the input back. Encoding what was decoded
//! gives the *same bytes* only from the encoder that wrote them:
//!
//! | Codec | Encoding again gives |
//! |---|---|
//! | base64, hex | the same bytes as any encoder, once the settings are known: lines all of one width with nothing after the last, unused bits at zero, hex of one case |
//! | zlib, gzip, deflate | the bytes of this version of `zlib-rs`. They are not those of zlib, but for some settings (see [`Settings::effort`]) |
//! | gzip | besides, a header with no name and no date |
//! | LZ4, frame or block | the bytes of this version of `lz4_flex`: not those of the reference encoder |
//! | Zstandard | the bytes of this version of `ruzstd`: not those of the reference encoder |
//! | Snappy | the bytes of this version of `snap` |

#![forbid(unsafe_code)]

mod deflate;
mod lz4;
mod settings;
mod snappy;
pub mod sums;
mod text;
mod told;
mod zstd;

pub use settings::{Knob, Refused, Settings};
pub use told::{TRIALS, TRIED, most, shown, told};

use std::fmt;

/// A codec: bytes in, bytes out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Codec {
    /// Base64 with `+` and `/` (RFC 4648, section 4).
    Base64,
    /// Base64 with `-` and `_` (RFC 4648, section 5).
    Base64Url,
    /// Two digits for each byte, of either case.
    Hex,
    /// RFC 1950.
    Zlib,
    /// One member (RFC 1952).
    Gzip,
    /// Deflate alone, with no header and no checksum (RFC 1951).
    Deflate,
    /// One frame of the LZ4 frame format.
    Lz4,
    /// One frame of Zstandard (RFC 8878).
    Zstd,
    /// One block of Snappy, with no frame around it.
    Snappy,
    /// One block of LZ4, with no frame around it.
    Lz4Block,
}

impl Codec {
    /// Every codec, each at the index that is its number.
    pub const ALL: [Codec; 10] = [
        Codec::Base64,
        Codec::Base64Url,
        Codec::Hex,
        Codec::Zlib,
        Codec::Gzip,
        Codec::Deflate,
        Codec::Lz4,
        Codec::Zstd,
        Codec::Snappy,
        Codec::Lz4Block,
    ];
}

/// Why bytes cannot be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    pub wrong: Wrong,
    /// Where in the input, in bytes from its start. For [`Wrong::Corrupt`]
    /// in a deflate stream it is where the decoder stood when it found out,
    /// and in LZ4 and Zstandard the start of the block that is wrong.
    pub at: usize,
}

/// What is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Wrong {
    /// The input ends too early. The place is its end.
    Truncated,
    /// Not the start of a stream of this codec, or a header it does not
    /// allow.
    Header,
    /// The compressed data means nothing.
    Corrupt,
    /// A checksum is not that of the data. The place is that of the
    /// checksum.
    Checksum,
    /// The length the stream states is not that of the data. The place is
    /// that of the length.
    Length,
    /// A byte that is neither a digit nor a line break.
    Digit,
    /// Base64 whose `=` are too few, too many, or not at the end.
    Padding,
    /// The data does not fit in what the caller accepts. The place is how
    /// far the input was read.
    TooMuch,
    /// The data needs a dictionary, which nobody gave.
    Dictionary,
    /// The input goes on after the end of the stream, where [`decode_all`]
    /// reads. The place is that end.
    After,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.wrong {
            Wrong::Truncated => "the input ends too early",
            Wrong::Header => "not a header of this codec",
            Wrong::Corrupt => "corrupt data",
            Wrong::Checksum => "wrong checksum",
            Wrong::Length => "the length stated is not that of the data",
            Wrong::Digit => "a byte that is not a digit",
            Wrong::Padding => "wrong padding",
            Wrong::TooMuch => "more data than accepted",
            Wrong::Dictionary => "a dictionary is needed",
            Wrong::After => "bytes after the end of the stream",
        };
        write!(f, "{what}, at byte {}", self.at)
    }
}

impl std::error::Error for Error {}

fn error<T>(wrong: Wrong, at: usize) -> Result<T, Error> {
    Err(Error { wrong, at })
}

/// Decodes one stream at the start of `input` into `out`, and gives how many
/// bytes of the input it took.
///
/// `out` is emptied first, and is empty after an error. It never holds more
/// than `max` bytes: data that is longer is [`Wrong::TooMuch`], found before
/// room is made for it. What a decoder needs to work comes on top, and does
/// not follow what the input claims: under 64 KiB for deflate, under 13 MiB
/// for LZ4, about three times `max` for Zstandard.
pub fn decode(codec: Codec, input: &[u8], max: usize, out: &mut Vec<u8>) -> Result<usize, Error> {
    out.clear();
    let used = match codec {
        Codec::Base64 | Codec::Base64Url => text::decode_base64(codec, input, max, out),
        Codec::Hex => text::decode_hex(input, max, out),
        Codec::Zlib | Codec::Gzip | Codec::Deflate => deflate::decode(codec, input, max, out),
        Codec::Lz4 => lz4::decode(input, max, out),
        Codec::Zstd => zstd::decode(input, max, out),
        Codec::Snappy => snappy::decode(input, max, out),
        Codec::Lz4Block => lz4::decode_block(input, max, out),
    };
    if used.is_err() {
        out.clear();
    }
    used
}

/// Decodes all of `input` into `out`, and gives how many streams it was.
///
/// A file of gzip is a series of members (RFC 1952, section 2.2), and frames
/// of LZ4 or of Zstandard follow one another in the same way (RFC 8878,
/// section 3): what the file holds is what they give, one after the other.
/// Of any other codec there is one stream, and what comes after it is
/// [`Wrong::After`]. An input with no byte is what [`decode`] says of it.
///
/// `max` bounds what all of them give together, and `out` is as [`decode`]
/// leaves it. The place of an error is counted from the start of the input.
pub fn decode_all(
    codec: Codec,
    input: &[u8],
    max: usize,
    out: &mut Vec<u8>,
) -> Result<usize, Error> {
    let mut at = decode(codec, input, max, out)?;
    let (mut streams, mut more) = (1, Vec::new());
    while at < input.len() {
        let next = match codec {
            // Each of these starts with bytes that say what it is: a stream
            // is never empty, and this ends.
            Codec::Gzip | Codec::Lz4 | Codec::Zstd => {
                decode(codec, &input[at..], max - out.len(), &mut more)
            }
            _ => error(Wrong::After, 0),
        };
        match next {
            Ok(used) => at += used,
            Err(Error { wrong, at: inside }) => {
                out.clear();
                return error(wrong, at + inside);
            }
        }
        out.extend_from_slice(&more);
        streams += 1;
    }
    Ok(streams)
}

/// Encodes `input` into `out`, which is emptied first. It fails only when it
/// is told something this codec cannot be told, and then does nothing.
pub fn encode(
    codec: Codec,
    input: &[u8],
    settings: &Settings<'_>,
    out: &mut Vec<u8>,
) -> Result<(), Refused> {
    settings.check(codec)?;
    out.clear();
    match codec {
        Codec::Base64 | Codec::Base64Url => text::encode_base64(codec, input, settings, out),
        Codec::Hex => text::encode_hex(input, settings, out),
        Codec::Zlib | Codec::Gzip | Codec::Deflate => deflate::encode(codec, input, settings, out),
        Codec::Lz4 => lz4::encode(input, out),
        Codec::Zstd => zstd::encode(input, out),
        Codec::Snappy => snappy::encode(input, out),
        Codec::Lz4Block => lz4::encode_block(input, out),
    }
    Ok(())
}

/// The number written in `bytes`, the lowest byte first; `None` past the end.
fn number(input: &[u8], at: usize, size: usize) -> Option<u64> {
    let bytes = input.get(at..at.checked_add(size)?)?;
    let add = |all, byte: &u8| all << 8 | u64::from(*byte);
    Some(bytes.iter().rev().fold(0, add))
}

/// The end of a skippable frame, which LZ4 and Zstandard have in common, if
/// the input starts with one.
fn skippable(input: &[u8]) -> Option<Result<usize, Error>> {
    let magic = number(input, 0, 4)?;
    if magic & !0xf != 0x184d_2a50 {
        return None;
    }
    let end = number(input, 4, 4).and_then(|size| usize::try_from(size).ok()?.checked_add(8));
    Some(match end {
        Some(end) if end <= input.len() => Ok(end),
        _ => error(Wrong::Truncated, input.len()),
    })
}
