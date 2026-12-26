//! A first search: descriptions that are possible on files, found from the
//! files alone.
//!
//! A **move** changes one leaf of plain bytes of a description into
//! something that says more ([`moves`]). It is proposed from the bytes that
//! the leaf covers in every file ([`views`]), with an estimate of the bits
//! it would gain in all.
//!
//! Nothing here knows a format. A move builds descriptions with the types
//! of the model and has them read by a parser: it reads no description that
//! somebody wrote.

#![forbid(unsafe_code)]

mod chain;
pub mod moves;
mod outline;
mod shape;
pub mod views;

use trame_core::model::Library;

pub use moves::{Kind, Proposal, Proposed, Reached};
pub use outline::outline;
pub use shape::{Place, Reach};

/// Where a search starts: the null, with the names that a search gives.
pub fn start() -> Library {
    let mut start = trame_score::null();
    shape::name(&mut start);
    start
}
