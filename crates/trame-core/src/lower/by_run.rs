//! Instances that are read when the run first asks for them.
//!
//! An instance that depends on where the stream is, and that a field may not
//! ask for, is read there only in some files. In those where the field does
//! not ask, it is where the next one that does starts, or where the stream
//! stands once everything is read. No place of the plan is right for all.
//!
//! So it is written at each place that asks for it: a slot says whether it
//! was read, and what reads it runs where that says no and where the place
//! is reached. After one that asks whatever the file says it is known, as any
//! other is. What nothing asked for is read once the sequence is.
//!
//! What reads it is the same operations each time ([`Once`]): what it keeps is
//! then in the same slots, whichever of them ran. Its place alone is worked
//! out each time, and is in two slots until it is gone to: the same two for
//! all of a type.
//!
//! Which instances are read so is learnt from one pass to the next: those
//! that something may not ask for, and that something else asks for after it,
//! or nothing. An instance that names one of them where it is itself read
//! whether it is asked for or not becomes one of them. Any other is written
//! as if there were none.
//!
//! It is refused by name where what asks for it is worked out whether it is
//! used or not, as a value handed to a structure that may not ask for it is,
//! and in a round of a repetition, but where the first one asks for it before
//! it reads anything: it is then read before all of them.

use std::collections::BTreeSet;

use crate::expr::Expr;
use crate::model::{Attr, InstanceBody, Repeat};
use crate::plan::build::{case, num, set, slot, switch_or};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::at_last::First;
use super::fields::nothing;
use super::instances::{Away, Written};
use super::reached::{UNSETTLED, known_as, says_where};
use super::scope::Scope;
use super::wandering::{ELSEWHERE, written_with};

/// The instances that are read so, each by the first type that reads the
/// same bytes as its own and by its place there.
pub(super) type ByRun = BTreeSet<(usize, usize)>;

/// What reads an instance once its place is known: the same wherever it is
/// asked for.
#[derive(Clone)]
pub(super) struct Once {
    written: Written,
    /// Where the stream starts that it is read in, when that is not the one
    /// of its type.
    stream: Option<Num>,
    /// Whether it says where a stream above stands, other than in its place.
    above: bool,
}

/// What the rounds of a repetition ask of the instances that are read so.
#[derive(Default)]
pub(super) struct Rounds {
    /// Whether what is being written is asked of the first round, before it
    /// reads anything, if there is one.
    pub(super) each: bool,
    /// What reads the instances that were asked for so: it comes before the
    /// rounds, as their fields are no part of an element.
    first: Vec<Op>,
}

impl Scope {
    /// Whether what is being written is asked for by the first round of a
    /// repetition, if there is one, and before that reads anything.
    pub(super) fn is_each(&self) -> bool {
        self.wanders.rounds.each && self.stands()
    }

    /// Reads an instance where it is asked for, when it is not read yet. It
    /// may not be known from there on: it is asked for `anew` then.
    pub(super) fn reads_once(&mut self, index: usize, op: Op, anew: bool) {
        match self.is_each() {
            true => self.wanders.rounds.first.push(op),
            false => self.before.push(op),
        }
        if !anew {
            self.wanders.known.insert(index);
        }
    }

    /// Whether an instance that is read so is by now, for what is being
    /// written: something of the same field asked for it, that is reached
    /// wherever this is.
    pub(super) fn is_known(&self, index: usize) -> bool {
        self.wanders.known.contains(&index)
    }

    /// What the rounds of an attribute ask for first, where there is one.
    pub(super) fn asked_first(&mut self, attr: &Attr, count: &Num) -> Option<Op> {
        let first = std::mem::take(&mut self.wanders.rounds).first;
        let one = match &attr.repeat {
            _ if first.is_empty() => return None,
            Some(Repeat::Times(_)) => count.clone().above(0),
            Some(Repeat::ToEnd | Repeat::Many { .. }) => Num::Left.is_not(0),
            Some(Repeat::Until(_)) | None => num(1),
        };
        Some(switch_or(one, [case(0, nothing())], Op::Seq(first)))
    }

    /// Whether an instance of the type was written so for something before
    /// what is being written.
    pub(super) fn is_once(&self, index: usize) -> bool {
        self.wanders.once.contains_key(&index)
    }

    /// Whether what is being written is used wherever it is worked out: a
    /// value that is handed may not be. For one that is read so (`by_run`),
    /// it is where whoever is handed it asks for it whatever the file says.
    pub(super) fn is_used(&self, by_run: bool) -> bool {
        self.doubt.is_none() || by_run && self.wanders.used()
    }
}

impl<'a> Lowerer<'a> {
    /// Whether an instance of the type being written is read so.
    pub(super) fn is_by_run(&self, scope: &Scope, index: usize) -> bool {
        self.by_run.contains(&(self.first_of(scope.ty), index))
    }

    /// Says that one is, for the next time everything is written: nothing
    /// where none can be.
    pub(super) fn read_by_run(&mut self, scope: &Scope, index: usize) -> bool {
        let one = &self.nodes[scope.ty].ty.instances[index];
        let read = matches!(one.body, InstanceBody::Read { .. });
        if !read || self.is_by_run(scope, index) {
            return false;
        }
        self.by_run.insert((self.first_of(scope.ty), index));
        self.changed = true;
        true
    }

    /// Says that these instances of a type, which have no position, are read
    /// so: each is where the stream stands when it is first asked for.
    pub(super) fn wait_for_the_run(&mut self, ty: usize, all: impl IntoIterator<Item = usize>) {
        let first = self.first_of(ty);
        for index in all {
            if self.by_run.insert((first, index)) {
                self.wander_too(ty, index);
                self.changed = true;
            }
        }
    }

    /// The same of those that something may have asked for, once the
    /// sequence is read: they are read by now where nothing did.
    pub(super) fn left_by_run(&mut self, scope: &Scope) {
        let mut left: Vec<usize> = scope.unsettled.keys().copied().collect();
        left.sort_unstable();
        for index in left {
            self.read_by_run(scope, index);
        }
    }

    /// Whether what is being written asks for an instance once the sequence is
    /// read, for one that is tried then: where the stream stands is the same
    /// for all of these, whichever of them asks and whether it does or not.
    pub(super) fn is_all_the_same(&self, scope: &Scope) -> bool {
        scope.leaving && scope.is_over() && scope.stands()
    }

    /// Whether one that is read so may be asked for here.
    pub(super) fn may_run(&self, scope: &Scope) -> bool {
        let own = scope.home.is_none() && scope.again.is_none();
        // One that is left out where it cannot be read is written several
        // times: so is what is put with its place.
        own && !scope.leaving && scope.is_used(true)
    }

    /// Runs what reads one where nothing has read it yet.
    pub(super) fn if_unread(&mut self, scope: &mut Scope, index: usize, mut ops: Vec<Op>) -> Op {
        let id = &self.nodes[scope.ty].ty.instances[index].id;
        let known = scope.hold(Some(&known_as(id)));
        // One whose `if` says no is asked for again the next time.
        let mark = scope.mark();
        let holds = self.anew(scope.ty, index);
        let holds = holds.map(|cond| self.perhaps(scope, |this, scope| this.num(scope, cond)));
        let mut first = scope.before.split_off(mark.0);
        first.push(set(known, holds.unwrap_or(num(1))));
        ops.splice(0..0, first);
        switch_or(slot(known), [case(0, Op::Seq(ops))], nothing())
    }

    /// What reads the instance being written, at the place that is about to
    /// be gone to, and the slots that say which.
    pub(super) fn once(
        &mut self,
        scope: &mut Scope,
        attr: &'a Attr,
        index: usize,
        away: Away,
    ) -> (Vec<Op>, (Num, Num)) {
        let place = match scope.wanders.place {
            Some(place) => place,
            None => [scope.take(), scope.take()],
        };
        scope.wanders.place = Some(place);
        let there = (slot(place[0]), slot(place[1]));
        let gone = [set(place[0], away.pos), set(place[1], away.end)];
        scope.before.extend(away.good.into_iter().chain(gone));
        if let Some(once) = scope.wanders.once.get(&index).cloned() {
            if once.stream != away.stream {
                self.refuse(scope, UNSETTLED);
            }
            let placed = std::mem::take(&mut scope.before);
            return (once.written.there(placed, &there), there);
        }
        let stream = away.stream.clone();
        scope.away = Some(Away {
            stream: away.stream,
            next: away.next,
            ..Away::at(there.0.clone(), there.1.clone())
        });
        let around = std::mem::take(&mut scope.wanders.above);
        // It runs elsewhere too, where what is known here may not be.
        let known = std::mem::take(&mut scope.wanders.known);
        let own = self.attr(scope, attr);
        scope.wanders.known.extend(known);
        let above = scope.wanders.above;
        scope.wanders.above |= around;
        match Written::of(own.clone(), there.clone()) {
            Some(written) => {
                let once = Once {
                    written,
                    stream,
                    above,
                };
                scope.wanders.once.insert(index, once);
            }
            None => self.refuse(scope, UNSETTLED),
        }
        (own, there)
    }

    /// Whether what reads an instance, other than its place, says where a
    /// stream stands: that is not the same once everything is read.
    fn keys_roam(&self, ty: usize, index: usize) -> bool {
        let one = &self.nodes[ty].ty.instances[index];
        let InstanceBody::Read { pos, io, .. } = &one.body else {
            return false;
        };
        let placed: Vec<&Expr> = pos.iter().chain(io).collect();
        written_with(one).into_iter().any(|(part, there)| {
            let key = !placed.iter().any(|one| std::ptr::eq(*one, part));
            key && (there && says_where(part) || self.wandering.roams(part))
        })
    }

    /// Refuses one that nothing may have asked for by the end, where what
    /// its keys say is not the same then.
    pub(super) fn once_at_last(&mut self, scope: &Scope, index: usize) {
        let above = scope.wanders.once.get(&index).is_some_and(|one| one.above);
        let elsewhere = self.keys_roam(scope.ty, index) && self.is_once_all_is_read(scope)
            || above && !self.ends_the_stream(scope, scope.ty, true);
        if elsewhere {
            self.refuse(scope, UNSETTLED);
        }
        if self.asks_second(scope, index) {
            self.refuse(scope, ELSEWHERE);
        }
    }
    /// Whether one that is read once everything is asks from its own bytes for
    /// another that is read so, when a field outside may have asked for that
    /// by then: it is where the stream stood for the field.
    fn asks_second(&mut self, scope: &Scope, index: usize) -> bool {
        self.how_read(scope.ty);
        let mut others = 0..self.nodes[scope.ty].ty.instances.len();
        others.any(|other| {
            if !self.is_by_run(scope, other) || scope.done.contains(&other) {
                return false;
            }
            let mut steps = 1;
            let inside = self.asked_inside(scope.ty, other, &mut steps);
            let how = self.reaches(scope.ty, index, (other, &inside), &mut steps);
            let (first, more) = self.asked_outside(scope.ty, other);
            self.spend(&scope.at, steps + more);
            how.is_some_and(|how| !how.here) && first != First::AtLast
        })
    }
}
