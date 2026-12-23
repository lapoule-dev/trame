//! The benchmark. For now it holds the corpus only: the [`manifest`] git
//! keeps, and the [`store`] outside git that holds the files it names.

#![forbid(unsafe_code)]

pub mod manifest;
pub mod store;
