//! The formats that are known, from the most general to the most particular.
//!
//! One is above another when whatever the lower one reads, the upper one
//! reads, and that is proven for all files at once, not looked for in some:
//! no file is read here.
//!
//! - [`form`]: what a structure requires of a file;
//! - [`draw`]: the form of a structure of the model;
//! - [`proof`]: why a form is inside another, and the kernel that checks it;
//! - [`common`]: what two forms have in common;
//! - [`graph`]: all of them, with what they have in common;
//! - [`tree`]: the known formats in that graph, and what is written of it.

pub mod common;
pub mod draw;
pub mod form;
pub mod graph;
pub mod proof;
pub mod tree;
