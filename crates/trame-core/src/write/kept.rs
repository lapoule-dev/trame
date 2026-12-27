//! What is known of a description for all the files that are written with it.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use super::make::{self, Fields};
use super::text;
use crate::computed::{Known, Works};
use crate::expr::Value;
use crate::lower::Lowered;
use crate::model::Library;

/// What the files of one description need before anything of them is looked
/// at: each part is found out when a file first asks for it, and is there for
/// all the others, on every thread.
#[derive(Debug)]
pub struct Kept {
    pub(super) known: Arc<Known>,
    is_text: OnceLock<bool>,
    has_text: OnceLock<bool>,
    fields: OnceLock<Arc<Fields>>,
    uses: OnceLock<Arc<HashMap<String, usize>>>,
    works: AtomicUsize,
}

impl Kept {
    /// For the files of a library that `lowered` reads, whose first type is
    /// given these values for its parameters
    /// ([`Given::values`](crate::lower::Given::values)).
    pub fn new(library: &Library, lowered: &Lowered, given: Vec<Value>) -> Kept {
        Kept::knowing(Known::whole(library, lowered).given(given))
    }

    /// The same, with what is known already for the files that are read. What
    /// a plan recorded is what the file was: every value is worked out by
    /// name.
    pub fn knowing(known: Known) -> Kept {
        Kept {
            known: Arc::new(known.by_name_only()),
            is_text: OnceLock::new(),
            has_text: OnceLock::new(),
            fields: OnceLock::new(),
            uses: OnceLock::new(),
            works: AtomicUsize::new(0),
        }
    }

    /// What was worked out so far of the library alone: for the tests of that
    /// work.
    pub fn works(&self) -> Works {
        let known = self.known.works();
        Works {
            all: known.all + self.works.load(Ordering::Relaxed),
            ..known
        }
    }

    /// Counts one that is worked out.
    fn work<T>(&self, of: impl FnOnce() -> T) -> T {
        self.works.fetch_add(1, Ordering::Relaxed);
        of()
    }

    /// Whether the files of the library are texts, and nothing else.
    pub(super) fn is_text(&self, library: &Library) -> bool {
        let is_text = || self.work(|| text::of_text(library).is_some());
        *self.is_text.get_or_init(is_text)
    }

    /// Whether something in the library is text.
    pub(super) fn has_text(&self, library: &Library) -> bool {
        let has_text = || self.work(|| text::has_text(library));
        *self.has_text.get_or_init(has_text)
    }

    /// The fields that each member of a type may be: see [`make::fields_of`].
    pub(super) fn fields(&self, library: &Library, lowered: &Lowered) -> Arc<Fields> {
        let fields = || self.work(|| Arc::new(make::fields_of(library, lowered)));
        Arc::clone(self.fields.get_or_init(fields))
    }

    /// The types of the composites that are given others: see [`make::uses`].
    pub(super) fn uses(&self, library: &Library, lowered: &Lowered) -> Arc<HashMap<String, usize>> {
        let uses = || self.work(|| Arc::new(make::uses(library, lowered)));
        Arc::clone(self.uses.get_or_init(uses))
    }
}
