//! When the files of a description are made by code: when compiling it pays.
//!
//! The rule is that of a plan that reads ([`crate::tier`]), but for what counts
//! against compiling. Half of what a file takes is the same whoever writes its
//! structures: what follows from them is worked out, and the fields are held
//! to the values. So what counts is what code is expected to save
//! ([`saved`]). That follows how many values there are, which is known before
//! a file is made: those to come count from the first file.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use trame_core::hash::Hash;
use trame_core::write::writing::Writing;

use super::{Program, parts};
use crate::tier::Waits;
use crate::{CompileError, Units};

/// Nanoseconds that code is expected to save for a value, set as the constants
/// of [`crate::tier`] are.
const VALUE: u64 = 200;

/// What code is expected to save over so many values.
pub fn saved(values: u64) -> Duration {
    Duration::from_nanos(values.saturating_mul(VALUE))
}

/// What makes the files of a description: the reference, until compiling
/// pays.
pub struct Tiered {
    writing: Arc<Writing>,
    program: OnceLock<Program>,
    /// Why there is none, when it was to be compiled and could not be.
    failed: OnceLock<CompileError>,
    waits: Waits,
    /// How many values the reference made files from.
    values: AtomicU64,
}

impl Tiered {
    /// The code is shared through `units`.
    pub fn new(writing: Arc<Writing>, units: Arc<Units>) -> Tiered {
        let parts: Vec<(Hash, usize)> = (parts(&writing).iter())
            .map(|part| (part.key(), part.size()))
            .collect();
        Tiered {
            writing,
            program: OnceLock::new(),
            failed: OnceLock::new(),
            waits: Waits::new(units, parts),
            values: AtomicU64::new(0),
        }
    }

    /// The program, once it pays: it is compiled when it does, with so many
    /// values to come.
    pub fn program(&self, coming: u64) -> Option<&Program> {
        if let Some(program) = self.program.get() {
            return Some(program);
        }
        let all = self.values.load(Ordering::Relaxed).saturating_add(coming);
        if saved(all) >= self.cost() {
            // Where nothing can be compiled the reference goes on.
            let make = |units: &Units| units.compile_writing(Arc::clone(&self.writing));
            match self.waits.compile(make) {
                Some(Ok(program)) => _ = self.program.set(program),
                Some(Err(why)) => _ = self.failed.set(why),
                None => {}
            }
        }
        self.program.get()
    }

    /// What compiling the program is expected to take, now
    /// ([`crate::Tiered::cost`]).
    pub fn cost(&self) -> Duration {
        self.waits.cost()
    }

    /// Counts a file that the reference made from so many values.
    pub fn made(&self, values: u64) {
        self.values.fetch_add(values, Ordering::Relaxed);
    }

    /// The program, if there is one already.
    pub fn compiled(&self) -> Option<&Program> {
        self.program.get()
    }

    /// Why there is no code, when it was to be compiled and could not be.
    pub fn failed(&self) -> Option<&CompileError> {
        self.failed.get()
    }

    pub fn writing(&self) -> &Writing {
        &self.writing
    }
}
