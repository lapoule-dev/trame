//! The data of a structure while its file is read, for a function that is
//! handed it ([`Arg::Tree`](crate::plan::Arg::Tree)).
//!
//! It is put together from the fields that the run recorded so far, by what
//! gives the data of a file once that is read ([`super::contents`],
//! [`super::with_computed`]): the same values, whichever engine runs.

use std::sync::{Arc, OnceLock};

use super::Contents;
use super::walk::{NotYet, Unwritten, computes_within, one_within, worth_alone};
use crate::computed::{Known, STEPS_IN_ONE};
use crate::expr::Value;
use crate::lower::{Lowered, Reading, trees};
use crate::model::{Constant, Library, Meaning};
use crate::plan::nodes::Sort;
use crate::plan::{MAX_DEPTH, RUN_STEP, SoFar, Trees, Unhanded};

/// How many levels a run must have left for what is computed to be worked
/// out on its stack: that needs what a run needs for half as many levels as
/// there are. Deeper, it is worked out on a stack of its own.
const SHARED: usize = MAX_DEPTH - MAX_DEPTH / 4;

/// The steps that a stack of its own is counted for.
const APART: u64 = 1 << 10;

/// The steps that beginning to compute is counted for, whatever is computed:
/// the types of the description are gone through.
const BEGUN: u64 = 1 << 5;

/// What gives the data of the structures of a description while a file is
/// read with its plan: see [`Functions::telling`](crate::plan::Functions::telling).
pub struct Shown {
    lowered: Arc<Lowered>,
    library: Arc<Library>,
    /// What each parameter of the first type is.
    given: Vec<Value>,
    /// What is known of what the description computes, when it computes
    /// something.
    known: OnceLock<Option<Arc<Known>>>,
}

impl Shown {
    /// `lowered` is the lowering of the first description of the library,
    /// with these values for its parameters.
    ///
    /// Where the library speaks of the trees of syntaxes, what is computed is
    /// computed with it as the lowering wrote it ([`trees::spoken`]): the
    /// fields of the plan are those of that writing.
    pub fn new(library: Arc<Library>, lowered: Arc<Lowered>, given: Vec<Value>) -> Shown {
        let library = match trees::spoken(&library) {
            Some(spoken) => Arc::new(spoken),
            None => library,
        };
        Shown {
            lowered,
            library,
            given,
            known: OnceLock::new(),
        }
    }

    /// What is known of what the description computes, when it computes
    /// something: found out the first time that it is asked for.
    /// The library that the data is computed with: the one that was given,
    /// or what the lowering wrote of it where it speaks of trees.
    pub fn library(&self) -> &Library {
        &self.library
    }

    pub fn known(&self) -> Option<&Arc<Known>> {
        let known = || {
            let known = Known::of(&self.library, &self.lowered)?;
            Some(Arc::new(known.given(self.given.clone())))
        };
        self.known.get_or_init(known).as_ref()
    }
}

impl Trees for Shown {
    fn tree<'a>(
        &'a self,
        run: SoFar<'a>,
        at: u32,
        steps: &mut u64,
    ) -> Option<Result<Contents<'a>, Unhanded>> {
        let within = |known| computes_within(known, &self.lowered, run.found.spans, at);
        let known = self.known().filter(|known| within(known));
        let apart = known.is_some() && run.levels < SHARED;
        let begun = known.map_or(0, |_| BEGUN) + if apart { APART } else { 0 };
        *steps = steps.checked_sub(begun)?;
        let whole = steps.saturating_mul(STEPS_IN_ONE);
        let mut left = whole;
        let mut tree = || {
            let computed = known.map(|known| (&*self.library, known));
            let of = (run.found, at, run.called_for);
            one_within(computed, &self.lowered, of, run.input, &mut left)
        };
        let tree = match apart {
            true => std::thread::scope(|scope| {
                let tree = scope.spawn(tree).join();
                tree.unwrap_or_else(|panicked| std::panic::resume_unwind(panicked))
            }),
            false => tree(),
        };
        *steps -= (whole - left).div_ceil(STEPS_IN_ONE).min(*steps);
        match tree {
            Ok(tree) => Some(tree.map_err(|NotYet { what, needed }| Unhanded::NotYet {
                what: what.to_string(),
                needed,
            })),
            Err(Unwritten::TooMuch(_)) => None,
            Err(Unwritten::NoValue(_)) => Some(Err(Unhanded::NoValue)),
            Err(Unwritten::Malformed(_)) => Some(Err(Unhanded::Nowhere)),
        }
    }

    fn sort(&self, field: u32) -> Option<Sort> {
        let Reading::Means(meaning) = &self.lowered.fields.get(field as usize)?.reading else {
            return None;
        };
        Some(match meaning {
            Meaning::Map => Sort::Map,
            Meaning::List => Sort::List,
            Meaning::Text | Meaning::Char | Meaning::Is(Constant::Str(_)) => Sort::Text,
            Meaning::Number { .. } => Sort::Number,
            Meaning::Is(Constant::Infinite { .. } | Constant::NotANumber) => Sort::Number,
            Meaning::Is(Constant::Bool(_)) => Sort::Bool,
            Meaning::Is(Constant::Null) => Sort::Null,
        })
    }

    fn worth<'a>(
        &'a self,
        run: SoFar<'a>,
        at: usize,
        steps: &mut u64,
    ) -> Option<Result<Contents<'a>, String>> {
        // What is written of it is gone through once.
        let span = run.found.spans.get(at)?;
        let cost = span.end.saturating_sub(span.start) / RUN_STEP;
        *steps = steps.checked_sub(cost)?;
        let worth = worth_alone(&self.lowered, run.found, at, run.input);
        Some(worth.map_err(|unwritten| unwritten.to_string()))
    }
}
