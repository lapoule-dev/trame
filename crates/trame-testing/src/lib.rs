//! What the tests of the workspace share: how a description is said, how it
//! is read by every engine, and where the files of the tests are.
//!
//! - [`model`]: a structure written with the types of the model.
//! - `lowering` (feature `ksy`): a description written as `.ksy`, its plan
//!   or what is refused of it, and what the reference engine reads with it.
//! - `engines` (feature `engines`): the same description read by every
//!   engine at once.
//! - `agreement` (feature `engines`): the same of a file, of the suite of
//!   Kaitai Struct as well, with its fields and what checking it says.
//! - [`command`]: a command run in a directory of files.
//! - [`descriptions`]: descriptions drawn at random, which mean something.
//! - [`directory`]: files that a test writes, and that go with it.
//! - [`drawn`]: properties, held for inputs drawn at random.
//! - [`files`]: the samples of the repository, and those of Kaitai Struct.
//! - [`grammars`]: descriptions of texts drawn at random, of any syntax.
//! - [`inputs`]: many small inputs.
//! - [`libraries`]: libraries drawn at random, of all that the model says.
//! - `looked` (feature `engines`): what a file says of itself, looked for in
//!   two ways.
//! - [`plans`]: plans drawn at random, and inputs for them.
//! - [`settings`]: a syntax of text that nothing else knows.
//! - [`tables`]: cases written as text, one line for each.
//! - [`texts`]: texts of JSON, of YAML and of lines.
//! - [`threads`]: work in a time that is given, or on a stack that is.
//! - [`values`]: values drawn at random, to be written as a text.
//!
//! It is for the tests of `crates/*/tests`: a unit test, inside a crate,
//! would see twice that crate and what depends on it. [`drawn`] and
//! [`threads`] know none of them, and are for every test.

#[cfg(feature = "engines")]
pub mod agreement;
pub mod command;
pub mod descriptions;
pub mod directory;
pub mod drawn;
#[cfg(feature = "engines")]
pub mod engines;
pub mod files;
pub mod grammars;
pub mod inputs;
pub mod libraries;
#[cfg(feature = "engines")]
pub mod looked;
#[cfg(feature = "ksy")]
pub mod lowering;
pub mod model;
pub mod plans;
pub mod settings;
pub mod tables;
pub mod texts;
pub mod threads;
pub mod values;

/// Puts a word in the path of a test, which chooses it: `drawn` for one that
/// draws what it tries, `slow` for one that takes seconds.
pub use test_tag::tag;
