//! What the moves that look at the fields before a leaf share: such a
//! field read as a number, and the first bytes of the views of a leaf.
//! It is no move.

use std::collections::BTreeSet;

use trame_core::prim::Prim;

use crate::moves::{Seen, varies, whole_bits};
use crate::views::{Before, Counts, Is};

/// A field before a leaf read as a number: its name, what makes it a
/// number when it is plain bytes, and what it is worth in each view.
pub(super) struct Number<'a> {
    pub before: &'a Before,
    /// The number that it becomes, when it is plain bytes.
    pub made: Option<Prim>,
    pub values: Vec<u64>,
    /// What it costs more as that number than as plain bytes, in the views
    /// of the leaf: less than nothing when the number costs less.
    pub more: f64,
}

/// The numbers that a field before a leaf may be read as: itself, or for
/// plain bytes a number of each order. None when it is not read in every
/// view, takes one value only, or is one bit.
pub(super) fn numbers(before: &Before, orders: bool) -> Vec<Number<'_>> {
    let values: Option<Vec<u64>> = before.at.iter().map(|at| at.map(|at| at.0)).collect();
    let Some(values) = values.filter(|values| varies(values)) else {
        return Vec::new();
    };
    let swapped = || {
        values
            .iter()
            .map(|value| (value & 0xff) << 8 | value >> 8)
            .collect()
    };
    // Its bytes, as the coder of bytes counts them now.
    let mut counts = Counts::default();
    for value in &values {
        let bytes = value.to_be_bytes();
        counts.add_bytes(&bytes[bytes.len() - before.bytes.min(bytes.len())..]);
    }
    let made = |name: &str, values: Vec<u64>| Number {
        before,
        made: Prim::from_name(name),
        more: whole_bits(values.iter().copied(), 8 * before.bytes as u32) - counts.bits(),
        values,
    };
    match (before.is, before.bytes) {
        (Is::Bytes, 1) => vec![made("u1", values)],
        (Is::Bytes, 2) if orders => vec![made("u2le", swapped()), made("u2be", values)],
        (Is::Bytes, 2) => vec![made("u2be", values)],
        (Is::Bytes, _) => Vec::new(),
        // One bit is true or false, and no number: nothing is so many
        // times it, and no case is one of its values.
        (Is::Bits { width: 1, .. }, _) => Vec::new(),
        (Is::Number(_) | Is::Bits { .. }, _) => vec![Number {
            before,
            made: None,
            values,
            more: 0.0,
        }],
    }
}

/// The values that come twice at least, among those of the views of a leaf:
/// what a value says of the bytes is shown by two views that have it. With
/// one, the bytes of that view are apart from the others and no more: a
/// file never seen has little chance to have the same value, and what the
/// value saved was that one view's.
pub(super) fn twice(values: impl Iterator<Item = u64>) -> BTreeSet<u64> {
    let (mut once, mut again) = (BTreeSet::new(), BTreeSet::new());
    for value in values {
        if !once.insert(value) {
            again.insert(value);
        }
    }
    again
}

impl Number<'_> {
    /// What the move does to the field, in words, and for the description.
    pub fn told(&self) -> String {
        match self.made {
            Some(prim) => format!(", {} being a number, {}", self.before.name, prim.name()),
            None => String::new(),
        }
    }

    pub fn change(&self) -> Option<(usize, Prim)> {
        self.made.map(|prim| (self.before.attr, prim))
    }
}

/// How many bytes of each value the first bytes of each view have: so many
/// in each.
pub(super) fn firsts(seen: &Seen, lens: &[usize]) -> Counts {
    let mut counts = Counts::default();
    for (view, len) in seen.leaf.views.iter().zip(lens) {
        counts.add(&seen.sums.counts(view, 0, *len));
    }
    counts
}
