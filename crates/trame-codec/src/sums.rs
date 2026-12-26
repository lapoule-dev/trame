//! Checksums: a number, or a few bytes, worked out from others.
//!
//! ```
//! use trame_codec::sums::{Algorithm, Sum, sum};
//!
//! assert_eq!(sum(Algorithm::Crc32, b"IEND"), Sum::Number(0xae42_6082));
//! assert_eq!(sum(Algorithm::SumU2Be, &[1, 2, 3]), Sum::Number(0x0402));
//! ```
//!
//! CRC-32 and Adler-32 are those of `zlib-rs`, the other CRCs those of the
//! crate `crc`, and the digests those of RustCrypto.

use crc::{Crc, Table};
use sha2::Digest;

/// How a checksum is worked out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Algorithm {
    /// The CRC-32 of gzip, PNG and ZIP: polynomial `0x04c11db7`, bits taken
    /// from the lowest, started from and complemented with all ones.
    Crc32,
    /// Adler-32, as zlib computes it (RFC 1950).
    Adler32,
    /// The sum of the bytes, each a number from 0 to 255, not cut.
    Sum,
    /// The CRC-32 of Castagnoli, polynomial `0x1edc6f41`: iSCSI, ext4.
    Crc32c,
    /// The polynomial of CRC-32, bits taken from the highest: bzip2.
    Crc32Bzip2,
    /// The same, started from zero and not complemented: Ogg.
    Crc32Ogg,
    /// Polynomial `0x8005`, bits taken from the lowest, from zero: LHA, ARC.
    Crc16Arc,
    /// The same, from all ones: Modbus.
    Crc16Modbus,
    /// Polynomial `0x8005`, bits taken from the highest, from zero: FLAC.
    Crc16Umts,
    /// Polynomial `0x1021`, bits taken from the highest, from zero.
    Crc16Xmodem,
    /// The same, from all ones: what is often named CCITT.
    Crc16Ccitt,
    /// Polynomial `0x1021`, bits taken from the lowest, from zero.
    Crc16Kermit,
    /// The same, started from and complemented with all ones: X.25, HDLC.
    Crc16X25,
    /// The sum of the words, of two bytes or of four, not cut. The last word
    /// is completed with zeros.
    SumU2Le,
    SumU2Be,
    SumU4Le,
    SumU4Be,
    /// Each bit set when it is in an odd number of bytes, or of words, the
    /// last of which is completed with zeros.
    Xor,
    XorU2Le,
    XorU2Be,
    XorU4Le,
    XorU4Be,
    /// The complement of the sum of the words of two bytes, the highest byte
    /// first, in which what does not fit in two bytes is added again: IPv4,
    /// ICMP, UDP, TCP (RFC 1071).
    Internet,
    /// Digests, which are bytes: 16 of them, 20, 32 and 64.
    Md5,
    Sha1,
    Sha256,
    Sha512,
    /// The first 16 bytes of the one before: zchunk. It is not one of
    /// SHA-512/t, which start from other numbers.
    Sha512Start,
    /// One that is not worked out here: its algorithm is not known, or it is
    /// over something else than bytes that stand together. A description
    /// that says so has it told, where nothing would be otherwise.
    Unknown,
}

/// What a checksum is worth.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sum {
    Number(u128),
    Bytes(Vec<u8>),
    Unknown,
}

type Crc32 = Crc<u32, Table<16>>;
/// Those of old formats, whose files are short: a table for one byte.
type Crc16 = Crc<u16, Table<1>>;

static CRC32C: Crc32 = Crc32::new(&crc::CRC_32_ISCSI);
static CRC32_BZIP2: Crc32 = Crc32::new(&crc::CRC_32_BZIP2);
/// The one of `cksum`, but for its complement.
static CRC32_CKSUM: Crc32 = Crc32::new(&crc::CRC_32_CKSUM);
static CRC16_ARC: Crc16 = Crc16::new(&crc::CRC_16_ARC);
static CRC16_MODBUS: Crc16 = Crc16::new(&crc::CRC_16_MODBUS);
static CRC16_UMTS: Crc16 = Crc16::new(&crc::CRC_16_UMTS);
static CRC16_XMODEM: Crc16 = Crc16::new(&crc::CRC_16_XMODEM);
static CRC16_CCITT: Crc16 = Crc16::new(&crc::CRC_16_IBM_3740);
static CRC16_KERMIT: Crc16 = Crc16::new(&crc::CRC_16_KERMIT);
static CRC16_X25: Crc16 = Crc16::new(&crc::CRC_16_IBM_SDLC);

impl Algorithm {
    /// Every algorithm with its name, each at the index that is its number.
    pub const ALL: [(Algorithm, &str); 29] = [
        (Algorithm::Crc32, "crc32"),
        (Algorithm::Adler32, "adler32"),
        (Algorithm::Sum, "sum"),
        (Algorithm::Crc32c, "crc32c"),
        (Algorithm::Crc32Bzip2, "crc32-bzip2"),
        (Algorithm::Crc32Ogg, "crc32-ogg"),
        (Algorithm::Crc16Arc, "crc16-arc"),
        (Algorithm::Crc16Modbus, "crc16-modbus"),
        (Algorithm::Crc16Umts, "crc16-umts"),
        (Algorithm::Crc16Xmodem, "crc16-xmodem"),
        (Algorithm::Crc16Ccitt, "crc16-ccitt"),
        (Algorithm::Crc16Kermit, "crc16-kermit"),
        (Algorithm::Crc16X25, "crc16-x25"),
        (Algorithm::SumU2Le, "sum-u2le"),
        (Algorithm::SumU2Be, "sum-u2be"),
        (Algorithm::SumU4Le, "sum-u4le"),
        (Algorithm::SumU4Be, "sum-u4be"),
        (Algorithm::Xor, "xor"),
        (Algorithm::XorU2Le, "xor-u2le"),
        (Algorithm::XorU2Be, "xor-u2be"),
        (Algorithm::XorU4Le, "xor-u4le"),
        (Algorithm::XorU4Be, "xor-u4be"),
        (Algorithm::Internet, "internet"),
        (Algorithm::Md5, "md5"),
        (Algorithm::Sha1, "sha1"),
        (Algorithm::Sha256, "sha256"),
        (Algorithm::Sha512, "sha512"),
        (Algorithm::Sha512Start, "sha512-start16"),
        (Algorithm::Unknown, "unknown"),
    ];

    pub fn name(self) -> &'static str {
        Algorithm::ALL[self as usize].1
    }

    pub fn named(name: &str) -> Option<Algorithm> {
        let mut all = Algorithm::ALL.iter();
        Some(all.find(|(_, one)| *one == name)?.0)
    }

    /// The one whose number this is.
    pub fn numbered(number: u8) -> Option<Algorithm> {
        Some(Algorithm::ALL.get(usize::from(number))?.0)
    }

    /// Whether it may give bytes, and no number.
    pub fn is_digest(self) -> bool {
        use Algorithm::{Md5, Sha1, Sha256, Sha512, Sha512Start, Unknown};
        matches!(self, Md5 | Sha1 | Sha256 | Sha512 | Sha512Start | Unknown)
    }
}

/// The checksum of these bytes.
pub fn sum(algorithm: Algorithm, bytes: &[u8]) -> Sum {
    let number = match algorithm {
        Algorithm::Crc32 => zlib_rs::crc32::crc32(0, bytes).into(),
        Algorithm::Adler32 => zlib_rs::adler32::adler32(1, bytes).into(),
        Algorithm::Crc32c => CRC32C.checksum(bytes).into(),
        Algorithm::Crc32Bzip2 => CRC32_BZIP2.checksum(bytes).into(),
        Algorithm::Crc32Ogg => (!CRC32_CKSUM.checksum(bytes)).into(),
        Algorithm::Crc16Arc => CRC16_ARC.checksum(bytes).into(),
        Algorithm::Crc16Modbus => CRC16_MODBUS.checksum(bytes).into(),
        Algorithm::Crc16Umts => CRC16_UMTS.checksum(bytes).into(),
        Algorithm::Crc16Xmodem => CRC16_XMODEM.checksum(bytes).into(),
        Algorithm::Crc16Ccitt => CRC16_CCITT.checksum(bytes).into(),
        Algorithm::Crc16Kermit => CRC16_KERMIT.checksum(bytes).into(),
        Algorithm::Crc16X25 => CRC16_X25.checksum(bytes).into(),
        Algorithm::Sum => added(bytes, u8::from_le_bytes),
        Algorithm::SumU2Le => added(bytes, u16::from_le_bytes),
        Algorithm::SumU2Be => added(bytes, u16::from_be_bytes),
        Algorithm::SumU4Le => added(bytes, u32::from_le_bytes),
        Algorithm::SumU4Be => added(bytes, u32::from_be_bytes),
        Algorithm::Xor => xored(words(bytes, u8::from_le_bytes)),
        Algorithm::XorU2Le => xored(words(bytes, u16::from_le_bytes)),
        Algorithm::XorU2Be => xored(words(bytes, u16::from_be_bytes)),
        Algorithm::XorU4Le => xored(words(bytes, u32::from_le_bytes)),
        Algorithm::XorU4Be => xored(words(bytes, u32::from_be_bytes)),
        Algorithm::Internet => {
            let mut sum = added(bytes, u16::from_be_bytes);
            while sum > 0xffff {
                sum = (sum & 0xffff) + (sum >> 16);
            }
            0xffff - sum
        }
        Algorithm::Md5 => return Sum::Bytes(md5::Md5::digest(bytes).to_vec()),
        Algorithm::Sha1 => return Sum::Bytes(sha1::Sha1::digest(bytes).to_vec()),
        Algorithm::Sha256 => return Sum::Bytes(sha2::Sha256::digest(bytes).to_vec()),
        Algorithm::Sha512 => return Sum::Bytes(sha2::Sha512::digest(bytes).to_vec()),
        Algorithm::Sha512Start => {
            return Sum::Bytes(sha2::Sha512::digest(bytes)[..16].to_vec());
        }
        Algorithm::Unknown => return Sum::Unknown,
    };
    Sum::Number(number)
}

/// The words of so many bytes, the last completed with zeros.
fn words<const N: usize, W: Into<u64>>(
    bytes: &[u8],
    word: fn([u8; N]) -> W,
) -> impl Iterator<Item = u64> {
    let (whole, rest) = bytes.as_chunks::<N>();
    let last = (!rest.is_empty()).then(|| {
        let mut last = [0; N];
        last[..rest.len()].copy_from_slice(rest);
        last
    });
    let all = whole.iter().copied().chain(last);
    all.map(move |bytes| word(bytes).into())
}

/// So many bytes at a time that the sum of their words is a number of 64 bits,
/// and that they are whole words, but for the last.
const AT_ONCE: usize = 1 << 16;

fn added<const N: usize, W: Into<u64>>(bytes: &[u8], word: fn([u8; N]) -> W) -> u128 {
    let some = bytes.chunks(AT_ONCE);
    let sums = some.map(|some| words(some, word).sum::<u64>());
    sums.map(u128::from).sum()
}

fn xored(words: impl Iterator<Item = u64>) -> u128 {
    words.fold(0, |all, word| all ^ word).into()
}
