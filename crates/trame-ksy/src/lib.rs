//! The `.ksy` importer: the one place in trame that knows Kaitai Struct's
//! file format. Written from the public documentation, with no Kaitai code.
//!
//! For now it holds the static scan of milestone M0 (brief, section 5.4,
//! step 4): which constructs a collection of descriptions uses, how often,
//! and whether trame's expression language reads their expressions.

#![forbid(unsafe_code)]

pub mod gallery;
pub mod report;
pub mod scan;
pub mod yaml;
