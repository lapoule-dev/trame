//! What a move gathers of the sources left out: how many of them are
//! refused by what the same move says of the files of the others.
//!
//! Each function stands for making a claim again without each source in its
//! turn, and trying it on the files of that source: [`crate::claim`] says
//! why the two are the same, and `tests/sources.rs` holds that they are. It
//! is no move.

use std::collections::{BTreeMap, BTreeSet};

use crate::moves::{MAX_CONSTANT, Seen};
use crate::views::View;

/// The source of each view of the leaf, in their order.
fn sources<'a>(seen: &'a Seen) -> impl Iterator<Item = usize> + 'a {
    let sources = seen.sums.sources();
    let views = seen.leaf.views.iter();
    views.map(|view| sources.of_file(view.file))
}

/// Of the longest run of bytes that all views start with, or end with, as
/// `same` says of two of them: the source that alone keeps it from being
/// longer. Without any other source the run is what it is, and holds. With
/// that one left out, it is longer, and its files do not have it.
///
/// A run is no longer than a constant may be, whichever files it is of.
pub(super) fn of_run(seen: &Seen, same: fn(&[u8], &[u8]) -> usize) -> usize {
    let of: Vec<(&View, usize)> = seen.leaf.views.iter().zip(sources(seen)).collect();
    // The longest run that these views share.
    let run = |of: &mut dyn Iterator<Item = &View>| {
        let first = of.next()?;
        let shared = |so_far: usize, view: &View| so_far.min(same(first.bytes, view.bytes));
        Some(of.fold(first.bytes.len(), shared).min(MAX_CONSTANT))
    };
    let Some((first, own)) = of.first() else {
        return 0;
    };
    // What each source shares with the first view, at the least. The run of
    // all views is the least of these, and that of all but one source, when
    // it is not that of the first view, the least of the others.
    let mut least: BTreeMap<usize, usize> = BTreeMap::new();
    for (view, source) in &of {
        let shared = same(first.bytes, view.bytes).min(MAX_CONSTANT);
        let least = least.entry(*source).or_insert(shared);
        *least = shared.min(*least);
    }
    let all = least.values().copied().min().unwrap_or(0);
    let mut shortest = least.iter().filter(|(_, shared)| **shared == all);
    let alone = shortest.next().map(|(source, _)| *source);
    let alone = alone.filter(|source| shortest.next().is_none() && source != own);
    // Without the source of the first view, the run is of another view.
    let without_own = run(&mut of.iter().filter(|one| one.1 != *own).map(|one| one.0));
    usize::from(alone.is_some()) + usize::from(without_own.is_some_and(|run| run > all))
}

/// Of the values that the views have: the sources with one that no other
/// source has.
pub(super) fn of_values(seen: &Seen, values: &[u64]) -> usize {
    // The source that has each value, when it is one.
    let mut of: BTreeMap<u64, Option<usize>> = BTreeMap::new();
    for (value, source) in values.iter().zip(sources(seen)) {
        let one = of.entry(*value).or_insert(Some(source));
        *one = one.filter(|one| *one == source);
    }
    of.into_values()
        .flatten()
        .collect::<BTreeSet<usize>>()
        .len()
}

/// Of the least and the greatest of the values that the views have: the
/// sources that alone have the one or the other.
pub(super) fn of_bounds(seen: &Seen, values: &[u64]) -> usize {
    let alone = |bound: Option<&u64>| {
        let has = values.iter().zip(sources(seen));
        let has = has.filter(|(value, _)| Some(*value) == bound);
        let has: BTreeSet<usize> = has.map(|(_, source)| source).collect();
        has.first().copied().filter(|_| has.len() == 1)
    };
    let bounds = [alone(values.iter().min()), alone(values.iter().max())];
    bounds
        .into_iter()
        .flatten()
        .collect::<BTreeSet<usize>>()
        .len()
}
