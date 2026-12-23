//! Arrays as values: what is asked of an array as a whole.
//!
//! A plan keeps integers, and no array. What an expression asks of a whole
//! array is one integer, and that is what a rule keeps.
//!
//! The least and the greatest element of an array of integers (`min`,
//! `max`) are kept as the array is read: one slot for each that is asked
//! for, set after each element to the better of what it held and that
//! element. Asking is what makes the array keep it, the next time
//! everything is written. Nothing is read again: it costs one operation
//! for each element, and one where it is asked for. It costs the slot, the
//! one of the number of an element, which the last element shares, and
//! while the array is read the one that counts its rounds.
//!
//! Kaitai's guide says no more than that `min` and `max` give the least
//! and the greatest element. What is taken here where it is silent:
//!
//! - An array with no element has neither: no match, only where Kaitai
//!   looks for it, as for an element that is not there.
//! - While the array is read, they are those of the elements read so far,
//!   as its size is: the element just read counts in `repeat-until` and in
//!   what is checked of it, and not in what says how it is read.
//! - Numbers are compared as a plan compares them: signed, 64 bits wide.
//!
//! The least and the greatest of the array of another structure are asked
//! of that structure, as any value of it.

use crate::expr::Expr;
use crate::model::Repeat;
use crate::plan::build::{set, slot};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::arrays::{Array, Stage};
use super::fields::sort;
use super::names::Found;
use super::paths::WHICH;
use super::refusals::NOT_YET;
use super::scope::Scope;

/// The least or the greatest element of an array.
#[derive(Clone, Copy)]
enum Extreme {
    Least,
    Greatest,
}

impl Extreme {
    /// The one that a method of an array asks for.
    fn asked_by(name: &str) -> Option<Extreme> {
        match name {
            "min" => Some(Extreme::Least),
            "max" => Some(Extreme::Greatest),
            _ => None,
        }
    }

    /// The name under which a rule keeps it for the array at a place. No
    /// field has such a name.
    fn kept_as(self, place: usize) -> String {
        match self {
            Extreme::Least => format!("{place} least"),
            Extreme::Greatest => format!("{place} greatest"),
        }
    }
}

impl Lowerer<'_> {
    /// What a method asks of a whole array that the type being written
    /// reads. Nothing for anything else: the array of another structure is
    /// asked of that structure.
    pub(super) fn of_array(&mut self, scope: &mut Scope, base: &Expr, name: &str) -> Option<Num> {
        // What is asked of either is asked of a number, when it is one.
        if let Expr::Member(of, asked) = base
            && Extreme::asked_by(asked).is_some()
            && let Some(Found::Array(array)) = self.find(scope, of)
        {
            let attr = self.attr_at(array.owner, array.field);
            return Some(match (sort(&attr.what), name) {
                (Some(sort), _) => self.bad(scope, not_kept(asked, sort)),
                (None, WHICH) => self.unlike(scope, "a number"),
                (None, _) => self.bad(scope, format!("expr/method: {name}")),
            });
        }
        let extreme = Extreme::asked_by(name)?;
        let Some(Found::Array(array @ Array { of: None, .. })) = self.find(scope, base) else {
            return None;
        };
        // An element that is read again is read where the whole array is
        // known: what it was so far is not kept.
        if self.stage(scope, &array) == Some(Stage::Again) {
            let construct =
                format!("expr/array: {name} of the array it is in, while an element is read again");
            return Some(self.bad(scope, construct));
        }
        Some(self.extreme(scope, &array, extreme, name))
    }

    /// The least or the greatest element of an array of this type. Asking
    /// for it is what makes the array keep it, the next time everything is
    /// written.
    fn extreme(&mut self, scope: &mut Scope, array: &Array, extreme: Extreme, name: &str) -> Num {
        let attr = self.attr_at(array.owner, array.field);
        if let Some(sort) = sort(&attr.what) {
            return self.bad(scope, not_kept(name, sort));
        }
        // A round that fails has set what a round that counts would.
        if let Some(Repeat::Many { .. }) = attr.repeat {
            return self.bad(scope, format!("expr/array: {name} of as many as read"));
        }
        // No structure is read while an array of integers is: what is
        // handed later than it is asked for is of an array that is read.
        if self.arrive(scope, array).is_none() {
            return match self.later(scope) {
                Some(later) => later,
                None => self.bad(scope, NOT_YET),
            };
        }
        let element = self.name_at(array.owner, array.field);
        self.changed |= self.kept.insert((scope.ty, element.to_string()));
        let kept_as = extreme.kept_as(array.field);
        // The slot is known before the array fills it: an element may ask.
        let kept = scope.hold(Some(&kept_as));
        self.changed |= self.kept.insert((scope.ty, kept_as));
        // An array with no element has neither.
        let count = self.part(scope, array.field, "size");
        scope.demand(count.above(0), Vec::new());
        slot(kept)
    }

    /// What keeps the least and the greatest of the array being read, once
    /// an element of it is: `value` is the slot of the number of that
    /// element. Nothing for an array that is asked for neither.
    pub(super) fn extremes(&mut self, scope: &mut Scope, value: Option<usize>) -> Vec<Op> {
        let Some(value) = value else {
            return Vec::new();
        };
        let mut ops = Vec::new();
        for extreme in [Extreme::Least, Extreme::Greatest] {
            let kept_as = extreme.kept_as(scope.place());
            if !self.kept.contains(&(scope.ty, kept_as.clone())) {
                continue;
            }
            let kept = scope.hold(Some(&kept_as));
            // The first element is both, whatever the slot held.
            let first = self.name(scope, "_index").is(0);
            let better = match extreme {
                Extreme::Least => slot(value).below(slot(kept)),
                Extreme::Greatest => slot(value).above(slot(kept)),
            };
            let moved = (slot(value) - slot(kept)) * (better | first);
            ops.push(set(kept, slot(kept) + moved));
        }
        ops
    }
}

/// Why the least or the greatest of an array is not kept: its elements are
/// of a sort that is not an integer.
fn not_kept(name: &str, sort: &str) -> String {
    let several = match sort {
        "a string" => "strings",
        "a float" => "floats",
        "a structure" => "structures",
        other => other,
    };
    format!("expr/array: {name} of {several}")
}
