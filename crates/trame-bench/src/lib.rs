//! The benchmark. For now it holds two things. The corpus: the [`manifest`]
//! git keeps, the [`store`] outside git that holds the files it names, and
//! what [`read`]ing them with the description of their type gives, or says of
//! the [`relations`] that are known of their formats. And the
//! test [`suite`] of Kaitai Struct, read by trame and judged. Both commands
//! take the directories of imports the same way ([`args`]).

#![forbid(unsafe_code)]

pub mod args;
pub mod each;
pub mod family;
pub mod made;
pub mod manifest;
pub mod read;
pub mod relations;
pub mod store;
pub mod suite;
pub mod swapped;
pub mod times;
pub mod written;
