//! Arrays that a round may add nothing to.
//!
//! An element that is of one of several types is none where no case has the
//! value the choice is made on, when there is no default and no size: Kaitai
//! adds nothing to the array then, and goes on. So the rounds are not the
//! elements, and `_index`, which counts the rounds, is not the place of the
//! element that is read.
//!
//! Such an array counts the elements it takes in a slot of its own, once
//! something asks for more than its last one: how many there are is what the
//! slot holds, and what is kept of an element is kept where one was read
//! alone, with the slot for its place. An element at a place cannot be read
//! again as one of any other array is, for only the rounds before it say
//! where it is: it is found among those that are written down (`noted`).

use crate::model::{Attr, What};
use crate::plan::build::{case, set, slot, switch_or};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::fields::{is_counted, nothing};
use super::scope::Scope;

/// Why an element of such an array is refused where it is not written down.
pub(super) const SKIPPED: &str = "expr/element of an array that a round may add nothing to";

/// The name under which a rule keeps how many elements the array at a place
/// took. No field has such a name.
fn taken_as(place: usize) -> String {
    format!("{place} taken")
}

/// The same of whether the last round added one.
fn added_as(place: usize) -> String {
    format!("{place} added")
}

/// Whether a round of a repeated attribute may add nothing to its array.
pub(super) fn may_skip(attr: &Attr) -> bool {
    match &attr.what {
        What::Switch(choice) => {
            let default = choice.cases.iter().any(|(key, _)| key.is_none());
            attr.repeat.is_some() && !default && !is_counted(attr)
        }
        _ => false,
    }
}

impl Lowerer<'_> {
    /// Whether a round may add nothing to the array at this place of a type.
    pub(super) fn skips(&self, ty: usize, place: usize) -> bool {
        may_skip(self.attr_at(ty, place))
    }

    /// How many elements such an array of the type being written has taken.
    /// Asking is what makes it count them, the next time everything is
    /// written.
    pub(super) fn taken(&mut self, scope: &mut Scope, place: usize) -> Num {
        self.changed |= self.kept.insert((scope.ty, taken_as(place)));
        slot(scope.hold(Some(&taken_as(place))))
    }

    /// Whether the array being read counts the elements it takes.
    fn counts_taken(&self, scope: &Scope) -> bool {
        let place = scope.place();
        scope.index.is_some() && self.kept.contains(&(scope.ty, taken_as(place)))
    }

    /// What such an array starts with: none taken.
    pub(super) fn none_taken(&mut self, scope: &mut Scope, ops: &mut Vec<Op>) {
        let place = scope.place();
        if self.kept.contains(&(scope.ty, taken_as(place))) {
            ops.push(set(scope.hold(Some(&taken_as(place))), 0));
        }
    }

    /// What a case of the choice says once it is read, and what is said
    /// where none is: whether the round adds an element.
    pub(super) fn adds(&mut self, scope: &mut Scope, one: bool) -> Option<Op> {
        let added = added_as(scope.place());
        let counts = scope.again.is_none() && self.counts_taken(scope);
        counts.then(|| set(scope.hold(Some(&added)), i64::from(one)))
    }

    /// What is kept of the element that was just read, as `keep` says it,
    /// only where there is one, with its place for `_index`.
    pub(super) fn kept_where_added(
        &mut self,
        scope: &mut Scope,
        ops: &mut Vec<Op>,
        keep: impl Fn(&mut Self, &mut Scope, &mut Vec<Op>),
    ) {
        let place = scope.place();
        if !self.counts_taken(scope) {
            let mut kept = Vec::new();
            keep(self, scope, &mut kept);
            if kept.is_empty() {
                return;
            }
        }
        self.taken(scope, place);
        let [taken, added] =
            [taken_as(place), added_as(place)].map(|kept_as| scope.hold(Some(&kept_as)));
        let around = (scope.index.replace(Some(taken)), scope.step);
        scope.step = 0;
        let mut kept = Vec::new();
        keep(self, scope, &mut kept);
        (scope.index, scope.step) = around;
        kept.push(set(taken, slot(taken) + 1));
        ops.push(switch_or(slot(added), [case(0, nothing())], Op::Seq(kept)));
    }
}
