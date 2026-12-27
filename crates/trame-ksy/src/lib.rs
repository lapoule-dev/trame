//! The `.ksy` importer: the one place in trame that knows Kaitai Struct's
//! file format. Written from the public documentation, with no Kaitai code.
//!
//! It holds the importer ([`import`]), which turns a description into the
//! structure language of `trame-core`, and the static scan of milestone M0
//! (brief, section 5.4, step 4): which constructs a collection of
//! descriptions uses, how often, and whether trame's expression language
//! reads their expressions.

#![forbid(unsafe_code)]

pub mod args;
pub mod check;
pub mod coverage;
pub mod deps;
pub mod gallery;
pub mod import;
pub mod joins;
pub mod kst;
pub mod layers;
pub mod load;
mod ours;
pub mod relations;
pub mod report;
mod scalar;
pub mod scan;
mod shape;
pub mod stored;
pub mod yaml;
