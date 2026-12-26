//! The benchmark. For now it holds the test [`suite`] of Kaitai Struct, read
//! by trame and judged, and the tree of the formats that are known
//! ([`family`]). The corpus is `trame_cli::corpus`.

#![forbid(unsafe_code)]

pub mod battery;
pub mod family;
pub mod suite;
