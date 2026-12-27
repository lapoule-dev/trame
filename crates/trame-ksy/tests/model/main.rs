//! The model that a description gives: how it is stored, the hashes of its
//! types, the strings written in it. Written and read in `trame-core`, it is
//! tested here because this is where a structure can be written as a
//! description.

mod drawn;
mod hash;
mod joins;
mod layers;
mod opaque;
mod store;
mod strings;
