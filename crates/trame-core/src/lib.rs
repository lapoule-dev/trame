//! Core of trame: the structure language and, later, views, parsing,
//! serialization and hashing.
//!
//! The language follows the grammar of Kaitai Struct (its constructs and
//! their semantics, modelled from the public documentation) and enriches it.
//! Nothing here reads `.ksy` files or depends on Kaitai code or tools.

#![forbid(unsafe_code)]

pub mod computed;
pub mod contents;
pub mod encoding;
pub mod expr;
pub mod found;
pub mod hash;
pub mod json;
pub mod lower;
pub mod model;
pub mod plan;
pub mod prim;
pub mod typing;
pub mod write;
