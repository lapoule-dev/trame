//! Content hashes: what names a piece of a structure in a cache, in this
//! process and between machines.
//!
//! A hash is BLAKE3 over bytes written in a fixed way, 256 bits wide: two
//! contents with the same hash are taken to be the same content.

use std::fmt;

/// The hash of some content.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Hash([u8; 32]);

impl Hash {
    pub fn of(content: &[u8]) -> Hash {
        Hash(*blake3::hash(content).as_bytes())
    }

    pub const fn from_bytes(bytes: [u8; 32]) -> Hash {
        Hash(bytes)
    }

    pub const fn bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

/// Sixty-four hexadecimal digits.
impl fmt::Display for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.iter().try_for_each(|byte| write!(f, "{byte:02x}"))
    }
}

impl fmt::Debug for Hash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

#[cfg(test)]
mod tests {
    use super::Hash;

    #[test]
    fn a_hash_is_blake3_and_prints_as_hexadecimal() {
        // The published BLAKE3 of the empty input.
        let empty = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";
        assert_eq!(Hash::of(b"").to_string(), empty);
        assert_eq!(format!("{:?}", Hash::of(b"")), empty);
        assert_ne!(Hash::of(b""), Hash::of(b"\0"));
        let bytes = *Hash::of(b"trame").bytes();
        assert_eq!(Hash::from_bytes(bytes), Hash::of(b"trame"));
        assert_eq!((bytes[0], bytes[31]), (0x16, 0x99));
    }
}
