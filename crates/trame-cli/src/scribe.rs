//! Which engine makes a file from its values.
//!
//! It is the one that the parser reads with. Code makes a file whole or
//! gives up on it, and the reference then makes it, or says why it cannot
//! be made: who asks for a file is told the same whichever made it. What
//! code gives up on is counted, with why ([`Wrote`]).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use trame_core::lower::Lowered;
use trame_core::model::Library;
use trame_core::write::Put;
use trame_core::write::writing::Writing;
use trame_jit::Units;
use trame_jit::write::Program;
use trame_jit::write::tier::Tiered;

use crate::Engine;

/// What each engine wrote of the files that a parser made from their values
/// ([`Parser::wrote`](crate::Parser::wrote)).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wrote {
    /// How many files code made, and how many the reference was asked for
    /// at first.
    pub by_code: u64,
    pub by_reference: u64,
    /// How many files the reference made that code had given up on, by why.
    pub gave_up: BTreeMap<String, u64>,
    /// The fields that the reference wrote for the code, as `type/field`,
    /// and how many times.
    pub asked: BTreeMap<String, u64>,
}

pub(crate) struct Scribe {
    engine: Engine,
    units: Arc<Units>,
    /// Made with the first file.
    tiered: OnceLock<Tiered>,
    wrote: Mutex<Wrote>,
}

impl Scribe {
    pub fn new(engine: Engine, units: Arc<Units>) -> Scribe {
        Scribe {
            engine,
            units,
            tiered: OnceLock::new(),
            wrote: Mutex::default(),
        }
    }

    /// Leaves a file to the reference.
    pub fn none(&self) -> Option<&Program> {
        self.count().by_reference += 1;
        None
    }

    /// The code that makes a file from these values: nothing when the
    /// reference does.
    pub fn code(&self, library: &Library, lowered: &Lowered, data: &Put) -> Option<&Program> {
        if self.engine == Engine::Reference {
            return self.none();
        }
        let tiered = self.tiered.get_or_init(|| {
            let writing = Writing::of(library, lowered);
            Tiered::new(Arc::new(writing), Arc::clone(&self.units))
        });
        let count = match self.engine {
            Engine::Compiled => u64::MAX,
            _ => data.count(),
        };
        let program = tiered.program(count);
        if program.is_none() {
            tiered.made(count);
            let mut wrote = self.count();
            wrote.by_reference += 1;
            if let Some(why) = tiered.failed() {
                *wrote.gave_up.entry(why.to_string()).or_default() += 1;
            }
        }
        program
    }

    fn count(&self) -> MutexGuard<'_, Wrote> {
        self.wrote.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Counts a file that code made, or that the reference did when code
    /// gave up on it.
    pub fn done(&self, gave_up: Option<String>) {
        let mut wrote = self.count();
        match gave_up {
            None => wrote.by_code += 1,
            Some(why) => *wrote.gave_up.entry(why).or_default() += 1,
        }
    }

    pub fn wrote(&self) -> Wrote {
        let mut wrote = self.count().clone();
        if let Some(tiered) = self.tiered.get()
            && let Some(program) = tiered.compiled()
        {
            let names = program.asked().into_iter();
            let names = names.map(|((ty, place), times)| (tiered.writing().name(ty, place), times));
            for (name, times) in names {
                *wrote.asked.entry(name).or_default() += times;
            }
        }
        wrote
    }
}
