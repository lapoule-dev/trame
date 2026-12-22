//! The benchmark. For now it holds the corpus only: the [`manifest`] git
//! keeps, the [`store`] outside git that holds the files it names, and what
//! [`read`]ing them with the description of their type gives.

#![forbid(unsafe_code)]

pub mod manifest;
pub mod read;
pub mod store;
