//! What the tests of the workspace share: how a description is said, how it
//! is read by every engine, and where the files of the tests are.
//!
//! - [`model`]: a structure written with the types of the model.
//! - `lowering` (feature `ksy`): a description written as `.ksy`, its plan
//!   or what is refused of it, and what the reference engine reads with it.
//! - `engines` (feature `engines`): the same description read by every
//!   engine at once.
//! - [`descriptions`]: descriptions drawn at random, which mean something.
//! - [`drawn`]: properties, held for inputs drawn at random.
//! - [`files`]: the samples of the repository, and those of Kaitai Struct.
//! - [`inputs`]: many small inputs.
//!
//! It is for the tests of `crates/*/tests`: a unit test, inside a crate,
//! would see that crate twice.

pub mod descriptions;
pub mod drawn;
#[cfg(feature = "engines")]
pub mod engines;
pub mod files;
pub mod inputs;
#[cfg(feature = "ksy")]
pub mod lowering;
pub mod model;
