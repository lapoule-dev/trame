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
//!
//! An array that an expression makes is a list written out, a computed
//! instance that is one, or one of those seen as an array of a type or as
//! bytes: each element is then that element seen as the type, a byte being
//! a `u1`. It is not read, and nothing of it is kept: how many elements it
//! has is known as it is written, an element at a place that is written is
//! that element, and what is asked of it is asked of the element. The
//! least and the greatest of numbers that are all written are known too;
//! of numbers that are read, they are worked out where they are asked for,
//! in two slots that are given back after, by two operations for each
//! element.
//!
//! Kaitai builds a list before it asks anything of it, as the module of
//! lists says: every number of it is worked out whatever is asked, and
//! one that cannot be is no match. A number that is worked out for that
//! alone takes one operation, and one slot for all of them, given back
//! after. A list of no element has no first, no last, no least and no
//! greatest: no match where one is looked for.

use crate::expr::Expr;
use crate::model::{InstanceBody, Repeat};
use crate::plan::build::{num, set, slot};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::arrays::{Array, Pick, Stage};
use super::casts::Cast;
use super::fields::sort;
use super::names::Found;
use super::paths::WHICH;
use super::refusals::NOT_YET;
use super::scope::Scope;

/// Through how many computed instances a list is looked for.
const ALIASES: usize = 8;

/// An element of a list at a place that is read, when something is asked
/// of it: only the number it is is worked out there.
const PLACE_READ: &str = "expr/element of a list at a place that is not a constant, \
                          asked for more than its number";

/// An element of an array that the structure of a field makes or is
/// handed, at a place that is read here: that structure is asked for one
/// number, and which one it is has to be written.
const PLACE_ELSEWHERE: &str = "expr/element of an array that another structure does not read, \
                               at a place that is not a constant";

/// An element of an array that an element of an array makes or is handed:
/// an element that is read again gives fields and what is computed of
/// them, and no element of those.
const OF_AN_ELEMENT: &str = "expr/element of an array that an element of an array does not read";

/// Which constant a value is, asked where no constant is said: by a rule
/// that reads itself ahead to hand the answer later. It is not told which
/// constants are looked for, and would say that the value is none of them.
const UNSAID: &str = "expr/a value compared with a constant, handed later than it is asked for";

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
    pub(super) fn of_array(
        &mut self,
        scope: &mut Scope,
        whole: &Expr,
        base: &Expr,
        name: &str,
    ) -> Option<Num> {
        if let Some(value) = self.of_list(scope, whole) {
            return Some(value);
        }
        // What is asked of either is asked of a number, when it is one.
        if let Expr::Member(of, asked) = base
            && Extreme::asked_by(asked).is_some()
            && let Some(Found::Array(array)) = self.find(scope, of)
        {
            let attr = self.attr_at(array.owner, array.field);
            return Some(match (sort(&attr.what), name) {
                (Some(sort), _) => self.bad(scope, not_kept(asked, sort)),
                (None, WHICH) => self.not_a_constant(scope),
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

    /// A value named through a field that holds one structure, asked of
    /// that structure: which constant it is, only where it is said which
    /// constants are looked for. Nothing for a value that is not named so.
    pub(super) fn held_now(&mut self, scope: &mut Scope, written: &Expr) -> Option<Num> {
        let which = matches!(written, Expr::Member(_, name) if name == WHICH);
        let unsaid = which.then(|| self.unsaid(scope)).flatten();
        unsaid.or_else(|| self.held_by(scope, written))
    }

    /// The refusal of which constant a value is, where no constant is
    /// said. Nothing where one is.
    fn unsaid(&mut self, scope: &Scope) -> Option<Num> {
        scope.among.is_empty().then(|| self.bad(scope, UNSAID))
    }

    /// The refusal of which constant a number is.
    fn not_a_constant(&mut self, scope: &Scope) -> Num {
        match self.unsaid(scope) {
            Some(unsaid) => unsaid,
            None => self.unlike(scope, "a number"),
        }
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

impl Lowerer<'_> {
    /// The elements of a list that an expression makes: one written out,
    /// a computed instance that is one, or one of those seen as an array
    /// of a type or as bytes. Nothing for anything else.
    pub(super) fn listed(&self, scope: &Scope, expr: &Expr) -> Option<Vec<Expr>> {
        self.listed_through(scope, expr, ALIASES)
    }

    /// The same, through `left` computed instances at most.
    fn listed_through(&self, scope: &Scope, expr: &Expr, left: usize) -> Option<Vec<Expr>> {
        match expr {
            Expr::Array(items) => Some(items.clone()),
            Expr::Cast(base, written) => {
                let of = match written.as_str() {
                    "bytes" => "u1",
                    written => written.strip_suffix("[]")?,
                };
                let items = self.listed_through(scope, base, left)?;
                // A number is another once it is seen as a type of number.
                let seen = |item| Expr::Cast(Box::new(item), of.to_string());
                Some(match self.cast(scope.ty, of) {
                    Cast::Integer { .. } => items.into_iter().map(seen).collect(),
                    _ => items,
                })
            }
            Expr::Name(name) => {
                let ty = self.nodes[scope.ty].ty;
                let instance = ty.instances.iter().find(|instance| instance.id == *name)?;
                let InstanceBody::Value { value, .. } = &instance.body else {
                    return None;
                };
                // A parameter or a field is found before an instance.
                let shadowed = ty.params.iter().any(|param| param.id == *name)
                    || ty.seq.iter().any(|attr| attr.id.as_ref() == Some(name));
                match shadowed {
                    true => None,
                    false => self.listed_through(scope, value, left.checked_sub(1)?),
                }
            }
            _ => None,
        }
    }

    /// Why what an expression names has no element that the plan can
    /// read, when it is no array that this type reads: said more exactly
    /// where the structure of a field, or an element of an array, is the
    /// one that knows the array.
    pub(super) fn no_array(&self, scope: &Scope, base: &Expr) -> &'static str {
        let of_structures = |array: &Expr| match self.find(scope, array) {
            Some(Found::Array(array)) => {
                sort(&self.attr_at(array.owner, array.field).what) == Some("a structure")
            }
            _ => false,
        };
        if (self.pick(scope, base)).is_some_and(|(array, ..)| of_structures(array)) {
            return OF_AN_ELEMENT;
        }
        // One at a written place would have been handed.
        match self.holder(scope, base) {
            Some(_) => PLACE_ELSEWHERE,
            None => "expr/element of an array",
        }
    }

    /// What a chain of members asks of a list that an expression makes.
    /// Nothing when it asks nothing of one, or what a list has no answer
    /// to.
    fn of_list(&mut self, scope: &mut Scope, whole: &Expr) -> Option<Num> {
        let (mut expr, mut rest) = (whole, Vec::new());
        let (items, name) = loop {
            let Expr::Member(base, name) = expr else {
                return None;
            };
            if let Some(items) = self.listed(scope, base) {
                break (items, name.as_str());
            }
            rest.push(name.as_str());
            expr = base;
        };
        rest.reverse();
        match name {
            "size" => {
                self.build(scope, &items, None);
                Some(self.asked_as(scope, Expr::Int(items.len() as i128), &rest))
            }
            "first" => Some(self.element_listed(scope, &items, &Pick::First, &rest)),
            "last" => Some(self.element_listed(scope, &items, &Pick::Last, &rest)),
            "min" => Some(self.extreme_listed(scope, &items, Extreme::Least, name, &rest)),
            "max" => Some(self.extreme_listed(scope, &items, Extreme::Greatest, name, &rest)),
            _ => None,
        }
    }

    /// An element of a list that an expression makes, and what is asked of
    /// it.
    pub(super) fn element_listed(
        &mut self,
        scope: &mut Scope,
        items: &[Expr],
        pick: &Pick,
        rest: &[&str],
    ) -> Num {
        let at = match pick {
            Pick::First => Some(0),
            Pick::Last => items.len().checked_sub(1),
            Pick::At(index) => match self.constant(scope.ty, index) {
                Some(at) => usize::try_from(at).ok(),
                // Each number, counted only at the place that is asked for.
                None if rest.is_empty() => return self.written_out(scope, items, index),
                None => return self.bad(scope, PLACE_READ),
            },
        };
        match at.and_then(|at| Some((at, items.get(at)?))) {
            Some((at, item)) => {
                self.build(scope, items, Some(at));
                self.asked_as(scope, item.clone(), rest)
            }
            None => missing(scope),
        }
    }

    /// The least or the greatest element of a list that an expression
    /// makes, and what is asked of it.
    fn extreme_listed(
        &mut self,
        scope: &mut Scope,
        items: &[Expr],
        extreme: Extreme,
        name: &str,
        rest: &[&str],
    ) -> Num {
        if let Some(sort) = items.iter().find_map(|item| self.sort_of(scope, item)) {
            return self.bad(scope, not_kept(name, sort));
        }
        if items.is_empty() {
            return missing(scope);
        }
        // Numbers that are all written: the answer is written too.
        let written: Option<Vec<i64>> = (items.iter())
            .map(|item| self.constant(scope.ty, item))
            .collect();
        if let Some(written) = written {
            let found = match extreme {
                Extreme::Least => written.into_iter().min(),
                Extreme::Greatest => written.into_iter().max(),
            };
            let found = found.expect("a list that has an element");
            return self.asked_as(scope, Expr::Int(found.into()), rest);
        }
        match rest {
            [] => {}
            [WHICH, ..] => return self.not_a_constant(scope),
            [asked, ..] => return self.bad(scope, format!("expr/method: {asked}")),
        }
        let (kept, one) = (scope.borrow(), scope.borrow());
        for (place, item) in items.iter().enumerate() {
            let value = self.num(scope, item);
            if place == 0 {
                scope.before.push(set(kept, value));
                continue;
            }
            scope.before.push(set(one, value));
            let better = match extreme {
                Extreme::Least => slot(one).below(slot(kept)),
                Extreme::Greatest => slot(one).above(slot(kept)),
            };
            let moved = (slot(one) - slot(kept)) * better;
            scope.before.push(set(kept, slot(kept) + moved));
        }
        slot(kept)
    }

    /// What is asked of a value that is written, by these members of it.
    fn asked_as(&mut self, scope: &mut Scope, value: Expr, rest: &[&str]) -> Num {
        let member = |base, name: &&str| Expr::Member(Box::new(base), name.to_string());
        let unsaid = (rest.last() == Some(&WHICH)).then(|| self.unsaid(scope));
        match unsaid.flatten() {
            Some(unsaid) => unsaid,
            None => self.num(scope, &rest.iter().fold(value, member)),
        }
    }

    /// Works out the numbers of a list, as Kaitai does before it asks
    /// anything of the list: all but the one at the place `but`, which
    /// whoever asks for it works out.
    fn build(&mut self, scope: &mut Scope, items: &[Expr], but: Option<usize>) {
        let mut spare = None;
        for (place, item) in items.iter().enumerate() {
            if Some(place) == but || self.sort_of(scope, item).is_some() {
                continue;
            }
            // A number of a plan fails only in an operation that works it
            // out: one that is not used is worked out for that alone.
            match self.num(scope, item) {
                Num::Const(_) | Num::Slot(_) => {}
                value => {
                    let spare = *spare.get_or_insert_with(|| scope.borrow());
                    scope.before.push(set(spare, value));
                }
            }
        }
    }

    /// What an element of a list is when it is known not to be a number.
    fn sort_of(&self, scope: &Scope, item: &Expr) -> Option<&'static str> {
        match item {
            Expr::Float(_) => Some("a float"),
            Expr::Str(_) | Expr::Interp(_) => Some("a string"),
            Expr::Array(_) => Some("an array"),
            _ => match self.find(scope, item) {
                Some(Found::Array(_)) => Some("an array"),
                Some(Found::Structure(..) | Found::Choice(..)) => Some("a structure"),
                None => self.text_held(scope, item),
            },
        }
    }
}

/// What stands for an element that a list does not have: no match where it
/// is looked for.
fn missing(scope: &mut Scope) -> Num {
    scope.demand(num(0), Vec::new());
    num(0)
}

/// Why the least or the greatest of an array is not kept: its elements are
/// of a sort that is not an integer.
fn not_kept(name: &str, sort: &str) -> String {
    let several = match sort {
        "a string" => "strings",
        "a float" => "floats",
        "a structure" => "structures",
        "an array" => "arrays",
        other => other,
    };
    format!("expr/array: {name} of {several}")
}
