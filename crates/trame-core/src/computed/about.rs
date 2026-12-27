//! What follows from a library and what reads its files, whatever a file
//! holds.
//!
//! It is found out when something first asks for it, and kept beside
//! [`Known`](super::Known) for all the files after it and for every thread
//! that reads or writes one: a file of a few bytes would take less time than
//! the types of its description do to be gone through.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use super::names::{self, Naming, Table};
use super::ready::Ready;
use crate::lower::{OfTypes, Sizes};
use crate::model::Library;
use crate::model::hash::Hashes;
use crate::model::tree::{Names, Tree};

/// Names, and whether each is that of an instance that is read, or may ask
/// through one that is.
pub(super) type MayAsk = HashMap<String, bool>;

#[derive(Debug, Default)]
pub(super) struct About {
    /// The instances that no file has read, as `type/instance`.
    unread: Vec<String>,
    /// What names the types.
    names: OnceLock<Arc<Names>>,
    /// The members of each type.
    tables: Vec<OnceLock<Arc<Table>>>,
    sizes: OnceLock<OfTypes>,
    naming: OnceLock<Naming>,
    /// What may ask for an instance, by its name.
    may_ask: Each<String, MayAsk>,
    /// What may be asked for while an array is read, by the type that has the
    /// array and the place of its field there.
    asked_with: Each<(usize, usize), HashSet<String>>,
    /// The first type of each description, by its hash.
    hashes: OnceLock<Hashes>,
    /// What is said of the fields, once a file was gone along for it: nothing
    /// where only the evaluator says it.
    ready: OnceLock<Option<Ready>>,
    works: AtomicUsize,
    lowerings: AtomicUsize,
}

/// How many times something was worked out of a library alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Works {
    /// Whatever it is.
    pub all: usize,
    /// What takes the lowering of all the types, their sizes above all.
    pub lowerings: usize,
}

/// One thing for each of several, made when it is first asked for.
#[derive(Debug)]
struct Each<K, T>(Mutex<HashMap<K, Arc<T>>>);

impl<K, T> Default for Each<K, T> {
    fn default() -> Each<K, T> {
        Each(Mutex::default())
    }
}

impl<K: Eq + Hash, T> Each<K, T> {
    /// Who else asks waits for it: it is made once. It asks for no other of
    /// the same.
    fn get(&self, key: K, of: impl FnOnce() -> T) -> Arc<T> {
        // Nothing is left half made where one of them panicked.
        let mut all = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(all.entry(key).or_insert_with(|| Arc::new(of())))
    }
}

impl About {
    pub(super) fn new(tree: &Tree<'_>, unread: &[String]) -> About {
        // Those that nothing defines come after them.
        let count = tree.nodes().len() + tree.not_defined().len();
        About {
            unread: unread.to_vec(),
            tables: (0..count).map(|_| OnceLock::new()).collect(),
            ..About::default()
        }
    }

    pub(super) fn works(&self) -> Works {
        Works {
            all: self.works.load(Ordering::Relaxed),
            lowerings: self.lowerings.load(Ordering::Relaxed),
        }
    }

    /// Counts one that is worked out.
    fn work<T>(&self, of: impl FnOnce() -> T) -> T {
        self.works.fetch_add(1, Ordering::Relaxed);
        of()
    }

    /// The same for what takes the lowering of all the types.
    fn lowering<T>(&self, of: impl FnOnce() -> T) -> T {
        self.lowerings.fetch_add(1, Ordering::Relaxed);
        self.work(of)
    }

    /// The types of the library, with those that nothing defines.
    pub(super) fn tree<'a>(&self, library: &'a Library) -> Tree<'a> {
        let names = || self.work(|| Arc::clone(Tree::with_opaque(library).names()));
        Tree::with_names(library, self.names.get_or_init(names))
    }

    /// The members of a type, by their names, where these instances are read
    /// in no file: nothing when it is not known for those.
    pub(super) fn table(
        &self,
        ty: usize,
        unread: &[String],
        of: impl FnOnce() -> Table,
    ) -> Option<Arc<Table>> {
        let one = self.tables.get(ty).filter(|_| self.unread == unread)?;
        Some(Arc::clone(one.get_or_init(|| self.work(|| Arc::new(of())))))
    }

    /// What is known of the types before anything is read.
    pub(super) fn sizes(&self, library: &Library) -> &OfTypes {
        self.sizes
            .get_or_init(|| self.lowering(|| OfTypes::of(library)))
    }

    /// The same for what that does not have: an expression that no type of
    /// the library writes.
    pub(super) fn other_sizes<'a>(&self, library: &'a Library) -> Sizes<'a> {
        self.lowering(|| Sizes::new(library))
    }

    pub(super) fn may_ask(&self, tree: &Tree<'_>, name: &str) -> Arc<MayAsk> {
        let naming = || self.work(|| names::naming(tree));
        let naming = self.naming.get_or_init(naming);
        let of = || self.work(|| names::may_ask(naming, name));
        self.may_ask.get(name.to_string(), of)
    }

    pub(super) fn asked_with(
        &self,
        array: (usize, usize),
        of: impl FnOnce() -> HashSet<String>,
    ) -> Arc<HashSet<String>> {
        self.asked_with.get(array, || self.work(of))
    }

    /// What a description says of its fields.
    pub(super) fn ready(&self, of: impl FnOnce() -> Option<Ready>) -> Option<&Ready> {
        self.ready.get_or_init(|| self.work(of)).as_ref()
    }

    pub(super) fn hashes(&self, tree: &Tree<'_>) -> &Hashes {
        self.hashes.get_or_init(|| self.work(|| Hashes::of(tree)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Type;

    #[test]
    fn the_members_are_kept_for_the_instances_that_no_file_has_read() {
        let library = Library::alone(Type::default());
        let unread = ["t/one".to_string()];
        let about = About::new(&Tree::new(&library), &unread);
        let new = || Table::new(&library.roots[0], "t", &unread);
        for _ in 0..2 {
            assert!(about.table(0, &unread, new).is_some());
            assert_eq!(about.works().all, 1);
        }
        // Others may be worth something else, and so may another type.
        assert!(about.table(0, &[], new).is_none());
        assert!(about.table(1, &unread, new).is_none());
        assert_eq!(about.works().all, 1);
    }
}
