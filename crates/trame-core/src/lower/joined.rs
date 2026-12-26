//! Bytes that several elements hold, read as one stream ([`Joined`]).
//!
//! The array makes a record of the bytes of each element that has some, once
//! it is read, as it does for a function that is handed it
//! (`lists_handed`), and counts them. Where the instance is read, the run
//! puts these bytes end to end in a stream that it makes
//! ([`Piece::Each`](crate::plan::Piece::Each)), and the instance is read
//! there as in the stream that an `io` names: from its position on, its
//! extent saying how many it takes.
//!
//! Only an array of the same structure is one that a plan can join, and what
//! says the bytes of an element names nothing but the element, nor where a
//! stream stands. Anything else is refused by name.
//!
//! An array that is not there, its `if` not holding, is no match for what
//! reads its bytes, and neither is one that has an element of which it cannot
//! be said what it holds: the array is read all the same. Where no element
//! holds any, there are none to read: a stream of no byte.

use crate::expr::Expr;
use crate::model::{Attr, InstanceBody, Joined, Repeat};
use crate::plan::build::{case, each_of, make, num, record, set, slot, switch_or};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::arrays::{Array, Stage};
use super::fields::{nothing, sort};
use super::names::Found;
use super::once::either;
use super::reached::says_where;
use super::scope::{It, Scope};
use super::values::{LOOKS, Sort};

/// The names under which a rule keeps where the last record is of what an
/// instance joins of the array at a place, and how many there are. No field
/// has such a name.
fn kept_as(array: usize, instance: usize) -> [String; 2] {
    let of = |what| format!("{array} joined for {instance}: {what}");
    [of("the last"), of("how many")]
}

/// Whether an expression names nothing but the element that was read.
fn is_of_the_element(expr: &Expr) -> bool {
    let mut left = vec![expr];
    while let Some(expr) = left.pop() {
        if matches!(expr, Expr::Name(name) if name != "_") {
            return false;
        }
        left.extend(expr.parts());
    }
    true
}

impl<'a> Lowerer<'a> {
    /// What the instance of a type at a place joins, when it does.
    fn joined_by(&self, ty: usize, instance: usize) -> Option<&'a Joined> {
        match &self.nodes[ty].ty.instances[instance].body {
            InstanceBody::Read { attr, .. } => attr.joined.as_ref(),
            InstanceBody::Value { .. } => None,
        }
    }

    /// Refuses bytes that are joined where nothing has a place among them.
    pub(super) fn joined(&mut self, scope: &Scope, attr: &Attr) {
        if attr.joined.is_some() && scope.reading.is_none() {
            self.refuse(scope, "enrich/join in what is no instance");
        }
    }

    /// Where the bytes that the instance being read joins start, and how
    /// many they are: they are put end to end before it is read. Nothing,
    /// and a refusal, for what a plan cannot join.
    pub(super) fn put_together(
        &mut self,
        scope: &mut Scope,
        joined: &Joined,
    ) -> Option<(Num, Num)> {
        let instance = scope.reading? - self.nodes[scope.ty].ty.seq.len();
        let array = match self.find(scope, &joined.of) {
            Some(Found::Array(
                array @ Array {
                    of: None,
                    handed: None,
                    ..
                },
            )) => array,
            _ => {
                self.refuse(scope, "enrich/join of what is no array of the same type");
                return None;
            }
        };
        // A round that fails has made what a round that counts would.
        if let Some(Repeat::Many { .. }) = self.attr_at(array.owner, array.field).repeat {
            self.refuse(scope, "enrich/join of as many as there are");
            return None;
        }
        let said = || [&joined.each].into_iter().chain(&joined.cond);
        if !said().all(is_of_the_element) {
            self.refuse(scope, "enrich/join by more than the element");
            return None;
        }
        // It is worked out where the element is read, and not when the bytes
        // are asked for.
        if said().any(|expr| says_where(expr) || self.wandering.roams(expr)) {
            self.refuse(scope, "enrich/join by where a stream stands");
            return None;
        }
        let it = Some(array.field);
        if self.sort_in(scope.ty, it, &joined.each, &mut { LOOKS }) != Sort::Bytes {
            self.refuse(scope, "enrich/join of what is not bytes");
            return None;
        }
        if self.arrive(scope, &array) != Some(Stage::Past) {
            self.not_yet(scope);
            return None;
        }
        let kept_as = kept_as(array.field, instance);
        let [last, count] = kept_as.each_ref().map(|kept_as| scope.hold(Some(kept_as)));
        for kept_as in kept_as {
            self.changed |= self.kept.insert((scope.ty, kept_as));
        }
        // It is the address of a record, or of none, once the array is read.
        scope.demand(slot(last).is_not(0), Vec::new());
        let [start, size] = [scope.borrow(), scope.borrow()];
        let made = make([each_of(last, slot(count))], [], start, size);
        scope.attempt(made, [set(start, 0), set(size, 0)]);
        Some((slot(start), slot(size)))
    }

    /// The instances that join what the array being read holds, each with
    /// the slots that it is kept in.
    fn joins_here(&mut self, scope: &mut Scope) -> Vec<(&'a Joined, [usize; 2])> {
        let mut all = Vec::new();
        for instance in 0..self.nodes[scope.ty].ty.instances.len() {
            let Some(joined) = self.joined_by(scope.ty, instance) else {
                continue;
            };
            let kept_as = kept_as(scope.place(), instance);
            if self.kept.contains(&(scope.ty, kept_as[0].clone())) {
                all.push((joined, kept_as.map(|kept_as| scope.hold(Some(&kept_as)))));
            }
        }
        all
    }

    /// What says that the array to be read is there, before its first
    /// element: nothing is joined yet.
    pub(super) fn joins_started(&mut self, scope: &mut Scope, ops: &mut Vec<Op>) {
        for (_, [last, count]) in self.joins_here(scope) {
            ops.extend([set(last, 1), set(count, 0)]);
        }
    }

    /// What adds the bytes that the element which was just read holds to
    /// those that are joined.
    pub(super) fn joined_as_read(&mut self, scope: &mut Scope, ops: &mut Vec<Op>) {
        let joins = self.joins_here(scope);
        if joins.is_empty() {
            return;
        }
        let outer = std::mem::take(&mut scope.before);
        let it = match sort(&self.attr_at(scope.ty, scope.place()).what) {
            Some(sort) => It::Other(sort),
            None => It::Nothing,
        };
        let it = std::mem::replace(&mut scope.it, it);
        for (Joined { each, cond, .. }, [last, count]) in joins {
            let since = scope.busy.len();
            // Whether it can be said what an element holds is no matter of
            // the array, but of what reads its bytes.
            let doubt = scope.doubt.replace(None);
            let rested = std::mem::replace(&mut scope.rested, scope.given_back.len());
            let holds = cond.as_ref().map(|cond| self.num(scope, cond));
            let mut said = std::mem::take(&mut scope.before);
            let (start, size) = match holds {
                Some(_) => self.perhaps(scope, |own, scope| own.place_of(scope, each)),
                None => self.place_of(scope, each),
            };
            let sure = std::mem::replace(&mut scope.doubt, doubt).flatten();
            scope.rested = scope.rested.min(rested);
            let (holds, start) = match sure {
                Some(sure) => {
                    said.insert(0, set(sure, 1));
                    let holds = holds.map(|holds| either(slot(sure), holds, num(1)));
                    (holds, either(slot(sure), start, num(0)))
                }
                None => (holds, start),
            };
            let taken = scope.borrow();
            let mut added = std::mem::take(&mut scope.before);
            added.push(record(last, (start - 1, size), taken));
            added.push(set(count, slot(count) + 1));
            ops.append(&mut said);
            match holds {
                None => ops.append(&mut added),
                Some(holds) => {
                    ops.push(switch_or(holds, [case(0, nothing())], Op::Seq(added)));
                }
            }
            scope.give_back(since, &[]);
        }
        scope.it = it;
        scope.before = outer;
    }
}
