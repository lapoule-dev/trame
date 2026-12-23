//! What a repetition keeps of the element before the one that it just
//! read.
//!
//! An element that was read is found again by reading the array from its
//! start (`arrays`): that is what `entries[_index - 1]` costs once the
//! element after it is read, and a structure that holds itself is not
//! read again inside itself. Where the bytes or a string of the element
//! before are (`compared`) is asked that way by a description that keeps
//! an array in order, and is kept from one round to the next instead.
//! Before an element is read, the slots that take what its structure
//! gives back still hold what the last element gave: they are put aside
//! then, in slots of the rule, and those are what the element before is
//! asked.
//!
//! Only where bytes or a string are is kept this way, two slots for each
//! value. Anything else of the element before is read again, as before.

use crate::model::What;
use crate::plan::build::{num, set, slot};
use crate::plan::{Num, Op};

use super::arrays::Array;
use super::casts::seen;
use super::compared::{BEGIN, BYTES};
use super::paths::{members, there};
use super::scope::Scope;
use super::{Asked, Lowerer};

impl Lowerer<'_> {
    /// Whether what is asked of the element before the one that was just
    /// read is kept from one round to the next: where bytes or a string
    /// of its structure are. Anything else of it is read again, and so is
    /// an element seen as one type of several, which the element before
    /// may not be.
    pub(super) fn carries(&self, array: &Array, rest: &[&str]) -> bool {
        let what = &self.attr_at(array.owner, array.field).what;
        let cast = rest.first().is_some_and(|name| seen(name).is_some());
        let placed = matches!(rest.last(), Some(&BEGIN | &BYTES));
        matches!(what, What::User { .. }) && array.of.is_none() && placed && !cast
    }

    /// What is asked of the element before the one that was just read:
    /// no match for the first element, only where it is looked for.
    pub(super) fn before_it(&mut self, scope: &mut Scope, array: &Array, rest: &[&str]) -> Num {
        let round = self.name(scope, "_index");
        scope.demand(round.above(0), Vec::new());
        let Some(asked) = self.asked_of(array.owner, array.field, &members(rest)) else {
            return self.bad(scope, "type/not found");
        };
        let value = self.carried(scope, array.field, asked.clone());
        if self.may_miss(&asked) {
            let (callee, member) = asked;
            let there = self.carried(scope, array.field, (callee, there(member)));
            scope.demand(there, Vec::new());
        }
        value
    }

    /// The slot that keeps, of the element before the one being read, a
    /// value that its structure gives back. Asking is what makes the
    /// structure give it and the field keep it, the next time everything
    /// is written.
    fn carried(&mut self, scope: &mut Scope, field: usize, asked: Asked) -> Num {
        let (callee, value) = &asked;
        let gives = self.gives.entry(*callee).or_default();
        if !gives.contains(value) {
            gives.push(value.clone());
            self.changed = true;
        }
        for kept in [&mut self.asked, &mut self.measures.carried] {
            let of_field = kept.entry((scope.ty, field)).or_default();
            if !of_field.contains(&asked) {
                of_field.push(asked.clone());
                self.changed = true;
            }
        }
        let kept = scope.held.get(&carried_as(field, &asked));
        kept.map_or(num(0), |kept| slot(*kept))
    }

    /// Keeps what is asked of the element before the one that `one`
    /// reads, before it is read: what the slots still hold of the last
    /// element. Says how many operations do it, the first ones of `one`:
    /// they are not to be done twice for one element, which would then be
    /// the one before itself.
    pub(super) fn carry(&mut self, scope: &mut Scope, one: &mut Vec<Op>) -> usize {
        let place = scope.place();
        let Some(carried) = self.measures.carried.get(&(scope.ty, place)) else {
            return 0;
        };
        let keep = |asked: &Asked| {
            let kept = scope.hold(Some(&carried_as(place, asked)));
            set(kept, slot(scope.member(place, asked)))
        };
        let kept: Vec<Op> = carried.iter().map(keep).collect();
        let carried = kept.len();
        one.splice(0..0, kept);
        carried
    }
}

/// The name under which a rule keeps a value of the element before the
/// one that the field at a place reads. No field has such a name.
fn carried_as(place: usize, (callee, value): &Asked) -> String {
    format!("{place} before, {callee} {value}")
}
