//! The benchmark. For now it holds the test [`suite`] of Kaitai Struct, read
//! by trame and judged, the tree of the formats that are known
//! ([`family`]), and the [`battery`] of generated formats on which a search
//! is measured against the truth. The corpus is `trame_cli::corpus`.

#![forbid(unsafe_code)]

pub mod battery;
pub mod family;
pub mod suite;
