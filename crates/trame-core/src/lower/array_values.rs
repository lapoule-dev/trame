//! Arrays as values: what is asked of an array as a whole.
//!
//! A plan keeps numbers, and no array. What an expression asks of a whole
//! array is one number, and that is what a rule keeps.
//!
//! The least and the greatest element of an array of numbers (`min`,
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
//! - Floats are kept in the same way, as floats of eight bytes. What is
//!   not a number stands nowhere among others: an array of several floats
//!   one of which is none has no least and no greatest, no match only where
//!   Kaitai looks for it.
//! - Numbers are compared as those they are, elements of eight bytes
//!   without a sign included. Where an array may hold those and numbers
//!   with a sign, by a choice of types, neither is kept.
//!
//! The least and the greatest of the array of another structure are asked
//! of that structure, as any value of it.
//!
//! An element that is bytes or a string is kept nowhere: a plan keeps no
//! string. It can be compared with constants, as a field that is not
//! repeated can: the field looks ahead of each element for those
//! constants, and knows which one the element it read last is. Which one
//! the element at a written place is, is kept in a slot of its own for
//! each such place, set once the element there is read: one operation for
//! each element and each place. An array that has no element there is no
//! match where the element is looked for. What else such an element is
//! asked, and one at any other place, is asked of it where it is
//! (`elements`).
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
use crate::model::Repeat;
use crate::plan::build::{num, set, slot};
use crate::plan::{Num, NumOp, Op};

use super::Lowerer;
use super::arrays::{Array, Pick, Stage};
use super::casts::Cast;
use super::fields::sort;
use super::floats::worked;
use super::names::Found;
use super::paths::WHICH;
use super::reached::{AS_FIRST_ASKED, says_where};
use super::refusals::NOT_YET;
use super::scope::Scope;
use super::sides::computed;
use super::unsigned::{HIGH, read_unsigned, signs_apart};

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

/// The least or the greatest element of an array.
#[derive(Clone, Copy)]
pub(super) enum Extreme {
    Least,
    Greatest,
}

impl Extreme {
    /// The one that a method of an array asks for.
    pub(super) fn asked_by(name: &str) -> Option<Extreme> {
        match name {
            "min" => Some(Extreme::Least),
            "max" => Some(Extreme::Greatest),
            _ => None,
        }
    }

    /// The method that asks for it.
    pub(super) fn name(self) -> &'static str {
        match self {
            Extreme::Least => "min",
            Extreme::Greatest => "max",
        }
    }

    /// Why it is not known while an element of its array is read again:
    /// what it was so far is not kept.
    pub(super) fn while_again(self) -> String {
        let name = self.name();
        format!("expr/array: {name} of the array it is in, while an element is read again")
    }

    /// The name under which a rule keeps it for the array at a place. No
    /// field has such a name.
    pub(super) fn kept_as(self, place: usize) -> String {
        match self {
            Extreme::Least => format!("{place} least"),
            Extreme::Greatest => format!("{place} greatest"),
        }
    }

    /// Whether a float takes the place of the one that was kept so far, 1
    /// or 0. What is not a number does, and nothing
    /// takes its place after.
    pub(super) fn floats(self, one: &Num, kept: &Num) -> Num {
        let of = |op, a: &Num, b: &Num| worked(op, a.clone(), b.clone());
        let better = match self {
            Extreme::Least => of(NumOp::FLt, one, kept),
            Extreme::Greatest => of(NumOp::FLt, kept, one),
        };
        worked(NumOp::Or, better, of(NumOp::FNe, one, one))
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
            if name == HIGH && signs_apart(&attr.what) {
                // The array of another structure is asked of that structure.
                array.of.is_none().then_some(())?;
                let extreme = Extreme::asked_by(asked)?;
                self.num(scope, base);
                return Some(self.high_of_extreme(scope, &extreme.kept_as(array.field)));
            }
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
        // known.
        if self.stage(scope, &array) == Some(Stage::Again) {
            return Some(self.bad_again(scope, extreme.while_again()));
        }
        Some(self.extreme(scope, &array, extreme, name))
    }

    /// The least or the greatest element of an array of this type. Asking
    /// for it is what makes the array keep it, the next time everything is
    /// written.
    fn extreme(&mut self, scope: &mut Scope, array: &Array, extreme: Extreme, name: &str) -> Num {
        let attr = self.attr_at(array.owner, array.field);
        // Floats are kept as integers are, where one is let through.
        if let Some(sort) = self.not_kept(scope, &attr.what) {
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
        scope.demand(count.clone().above(0), Vec::new());
        if sort(&attr.what).is_some() {
            // Among several, what is not a number has no place.
            let alone = count.is(1);
            scope.demand(slot(kept).f_is(slot(kept)) | alone, Vec::new());
        }
        slot(kept)
    }

    /// Which constant an element of an array of bytes or of strings is,
    /// among those it is compared with, or 0. The element is the last one
    /// read, whose constant the field knows as that of any value it reads,
    /// or one at a written place: its constant is then kept in a slot of
    /// its own, once it is read. Asking is what makes the array keep it,
    /// the next time everything is written. The array of another
    /// structure is asked of that structure.
    pub(super) fn which_element(&mut self, scope: &mut Scope, array: &Array, pick: &Pick) -> Num {
        let attr = self.attr_at(array.owner, array.field);
        let sort = sort(&attr.what).unwrap_or_default();
        let at = match pick {
            Pick::First => Some(0),
            Pick::Last => None,
            Pick::At(Expr::Int(at)) => match u32::try_from(*at) {
                Ok(at) => Some(at),
                Err(_) => return missing(scope),
            },
            Pick::At(_) => {
                let construct =
                    format!("expr/element that is {sort} at a place that is not a constant");
                return self.bad(scope, construct);
            }
        };
        if array.of.is_some() {
            return match self.handed_element(scope, array, pick, &[WHICH]) {
                Some(which) => which,
                None => self.bad(scope, format!("expr/element that is {sort}")),
            };
        }
        let unlike = |number: &i64| self.constants[*number as usize - 1].sort() != sort;
        if scope.among.iter().any(unlike) {
            return self.unlike(scope, sort);
        }
        // A round that fails has said what a round that counts would.
        if let Some(Repeat::Many { .. }) = attr.repeat {
            let construct = format!("expr/element that is {sort} of as many as read");
            return self.bad(scope, construct);
        }
        match (self.arrive(scope, array), at) {
            // Not handed later, as a number is: a field that is not
            // repeated does not say which constant it is before it is read.
            (None, _) => return self.bad(scope, NOT_YET),
            // What the field knows is then of the element it is reading.
            (Some(Stage::Before | Stage::Again), None) => {
                let construct = format!(
                    "expr/element that is {sort}: the last of the array it is in, \
                     where an element is read"
                );
                return self.bad_again(scope, construct);
            }
            _ => {}
        }
        let known = self.compared.entry((scope.ty, array.field)).or_default();
        for number in &scope.among {
            self.changed |= known.insert(*number);
        }
        let count = self.part(scope, array.field, "size");
        let Some(at) = at else {
            scope.demand(count.above(0), Vec::new());
            return (scope.which.get(&array.field)).map_or(num(0), |kept| slot(*kept));
        };
        let kept_as = format!("{}{at}", which_at(array.field));
        let kept = scope.hold(Some(&kept_as));
        self.changed |= self.kept.insert((scope.ty, kept_as));
        scope.demand(count.above(i64::from(at)), Vec::new());
        slot(kept)
    }

    /// What the array being read keeps once an element of it is read: its
    /// least and its greatest, `value` being the slot of the number of
    /// that element, or which constant the element at a written place is.
    /// It is added to `ops`: nothing for an array that is asked for none
    /// of them.
    pub(super) fn kept_as_read(
        &mut self,
        scope: &mut Scope,
        value: Option<usize>,
        ops: &mut Vec<Op>,
    ) {
        // A field that is not repeated is asked for none of them: their
        // names are not looked for.
        if scope.index.is_none() {
            return;
        }
        self.chained_as_read(scope, value, ops);
        self.noted_as_read(scope, value, ops);
        match (value, scope.which.get(&scope.place())) {
            (Some(value), _) => self.extremes(scope, value, ops),
            (None, Some(&which)) => self.which_at_places(scope, which, ops),
            (None, None) => {}
        }
        if value.is_none() {
            self.extremes_of_texts(scope, ops);
        }
    }

    /// What keeps which constant the elements at written places are, once
    /// an element is read: `which` is the slot that says it of that
    /// element.
    fn which_at_places(&mut self, scope: &mut Scope, which: usize, ops: &mut Vec<Op>) {
        let from = which_at(scope.place());
        let asked =
            |(ty, kept_as): &&(usize, String)| *ty == scope.ty && kept_as.starts_with(&from);
        let places = self.kept.range((scope.ty, from.clone())..);
        let places: Vec<String> = (places.take_while(asked))
            .map(|(_, kept_as)| kept_as.clone())
            .collect();
        for kept_as in places {
            let at: i64 = kept_as[from.len()..].parse().expect("a place");
            let kept = scope.hold(Some(&kept_as));
            let here = self.name(scope, "_index").is(at);
            ops.push(set(kept, slot(kept) + (slot(which) - slot(kept)) * here));
        }
    }

    /// What keeps the least and the greatest of the array being read, once
    /// an element of it is: `value` is the slot of the number of that
    /// element.
    fn extremes(&mut self, scope: &mut Scope, value: usize, ops: &mut Vec<Op>) {
        for extreme in [Extreme::Least, Extreme::Greatest] {
            let kept_as = extreme.kept_as(scope.place());
            if !self.kept.contains(&(scope.ty, kept_as.clone())) {
                continue;
            }
            let attr = self.attr_at(scope.ty, scope.place());
            if signs_apart(&attr.what) {
                let least = matches!(extreme, Extreme::Least);
                ops.extend(self.extreme_apart(scope, value, (&kept_as, least)));
                continue;
            }
            let kept = scope.hold(Some(&kept_as));
            // The first element is both, whatever the slot held.
            let first = self.name(scope, "_index").is(0);
            let better = match (extreme, read_unsigned(&attr.what)) {
                _ if sort(&attr.what).is_some() => extreme.floats(&slot(value), &slot(kept)),
                (Extreme::Least, false) => slot(value).below(slot(kept)),
                (Extreme::Greatest, false) => slot(value).above(slot(kept)),
                (Extreme::Least, true) => slot(value).u_below(slot(kept)),
                (Extreme::Greatest, true) => slot(kept).u_below(slot(value)),
            };
            let moved = (slot(value) - slot(kept)) * (better | first);
            ops.push(set(kept, slot(kept) + moved));
        }
    }
}

impl Lowerer<'_> {
    /// The elements of a list that an expression makes: one written out,
    /// a computed instance that is one, or one of those seen as an array
    /// of a type or as bytes. Nothing for anything else.
    pub(super) fn listed(&self, scope: &Scope, expr: &Expr) -> Option<Vec<Expr>> {
        self.listed_in(scope.ty, expr)
    }

    /// The same of an expression as a type writes it.
    pub(super) fn listed_in(&self, ty: usize, expr: &Expr) -> Option<Vec<Expr>> {
        self.listed_through(ty, expr, ALIASES)
    }

    /// The same, through `left` computed instances at most.
    fn listed_through(&self, from: usize, expr: &Expr, left: usize) -> Option<Vec<Expr>> {
        match expr {
            Expr::Array(items) => Some(items.clone()),
            Expr::Cast(base, written) => {
                let of = match written.as_str() {
                    "bytes" => "u1",
                    written => written.strip_suffix("[]")?,
                };
                let items = self.listed_through(from, base, left)?;
                // A number is another once it is seen as a type of number.
                let seen = |item| Expr::Cast(Box::new(item), of.to_string());
                Some(match self.cast(from, of) {
                    Cast::Integer { .. } | Cast::Float { .. } | Cast::Condition => {
                        items.into_iter().map(seen).collect()
                    }
                    _ => items,
                })
            }
            Expr::Name(name) => {
                let (value, _) = computed(self.nodes[from].ty, name)?;
                let items = self.listed_through(from, value, left.checked_sub(1)?)?;
                // One that depends on where the stream is has the value it
                // had where the instance was first asked for.
                let kept = |item: Expr| match says_where(&item) {
                    true => Expr::Member(Box::new(item), AS_FIRST_ASKED.into()),
                    false => item,
                };
                Some(items.into_iter().map(kept).collect())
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
        // A list is a member of nothing: it is what the chain starts from.
        let (first, _) = members_of(whole).last()?;
        let items = self.listed(scope, first)?;
        // What is asked of the list, then what is asked of the answer.
        let mut rest: Vec<&str> = members_of(whole).map(|(_, name)| name).collect();
        let name = rest.pop()?;
        rest.reverse();
        match name {
            // Bytes have a length too, and any other list has none.
            "size" | "length" if name == "size" || self.list_of_bytes(scope, first).is_some() => {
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
                // A condition or a value of an enum as a number is itself.
                None if matches!(rest, [] | ["to_i"]) => {
                    return self.written_out(scope, items, index);
                }
                None if rest == [HIGH] => {
                    let high = |item: &Expr| Expr::Member(Box::new(item.clone()), HIGH.into());
                    let items: Vec<Expr> = items.iter().map(high).collect();
                    return self.written_out(scope, &items, index);
                }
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
        let written: Option<Vec<i128>> = (items.iter())
            .map(|item| self.known(scope.ty, item))
            .collect();
        if let Some(written) = written {
            let found = match extreme {
                Extreme::Least => written.into_iter().min(),
                Extreme::Greatest => written.into_iter().max(),
            };
            let found = found.expect("a list that has an element");
            return self.asked_as(scope, Expr::Int(found), rest);
        }
        if let [] | [HIGH] = rest {
            let least = matches!(extreme, Extreme::Least);
            let found = self.extreme_whole(scope, items, least, !rest.is_empty());
            if let Some(found) = found {
                return found;
            }
        }
        match rest {
            [] => {}
            [WHICH, ..] => return self.unlike(scope, "a number"),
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
        self.num(scope, &rest.iter().fold(value, member))
    }

    /// Works out the numbers of a list, as Kaitai does before it asks
    /// anything of the list: all but the one at the place `but`, which
    /// whoever asks for it works out.
    pub(super) fn build(&mut self, scope: &mut Scope, items: &[Expr], but: Option<usize>) {
        let mut spare = None;
        for (place, item) in items.iter().enumerate() {
            if Some(place) == but {
                continue;
            }
            // Bytes or a string that is made may be one that cannot be.
            if self.is_value(scope, item).is_some() {
                if self.made_here(scope, item) && self.fixed(scope, item).is_none() {
                    self.place_of(scope, item);
                }
                continue;
            }
            if self.holds_others(scope, item) {
                self.built_inside(scope, item);
                continue;
            }
            if self.sort_of(scope, item).is_some() {
                continue;
            }
            let value = match self.is_float(scope, item) {
                true => self.real(scope, item),
                false => self.num(scope, item),
            };
            worked_alone(scope, &mut spare, value);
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

/// The members of a chain, from the last one: what each is a member of,
/// and its name.
fn members_of(whole: &Expr) -> impl Iterator<Item = (&Expr, &str)> {
    fn member(expr: &Expr) -> Option<(&Expr, &str)> {
        match expr {
            Expr::Member(base, name) => Some((base, name)),
            _ => None,
        }
    }
    std::iter::successors(member(whole), |(base, _)| member(base))
}

/// The start of the names under which a rule keeps which constant the
/// elements of the array at a place are, the place of the element being
/// what follows. No field has such a name.
fn which_at(place: usize) -> String {
    format!("{place} is at ")
}

/// What stands for an element that a list does not have: no match where it
/// is looked for.
pub(super) fn missing(scope: &mut Scope) -> Num {
    scope.demand(num(0), Vec::new());
    num(0)
}

/// Works out a number that is not used: a number of a plan fails only in an
/// operation that works it out. `spare` is the slot that takes all of them,
/// once there is one.
pub(super) fn worked_alone(scope: &mut Scope, spare: &mut Option<usize>, value: Num) {
    if !matches!(value, Num::Const(_) | Num::Slot(_)) {
        let spare = *spare.get_or_insert_with(|| scope.borrow());
        scope.before.push(set(spare, value));
    }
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
