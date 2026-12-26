//! Instances: those read at a position, once, before what needs them, and
//! the computed ones, written out where they are used.

use std::collections::{BTreeSet, HashMap};

use crate::expr::Expr;
use crate::model::{Attr, Instance, InstanceBody, What};
use crate::plan::build::{ahead, at, check, field, num, set, skip, slot};
use crate::plan::{Case, Num, NumOp, Op};

use super::divisions::{divides, under};
use super::fields::nothing;
use super::once::{either, kept_once};
use super::reached::{UNSETTLED, asks_for_one, known_as};
use super::refusals::EITHER_THERE;
use super::scope::{It, Scope};
use super::wandering::BEGUN;
use super::{Field, Lowerer, Missing, Reading};

/// Where an instance is read.
pub(super) struct Away {
    pub(super) pos: Num,
    pub(super) end: Num,
    /// What the position must be, checked first.
    pub(super) good: Option<Op>,
    /// The start of its stream when it is not that of its type.
    pub(super) stream: Option<Num>,
    /// Whether it is read like a field of the sequence, before the one that
    /// asks for it, which starts where it ends.
    pub(super) in_line: bool,
    /// The slot that says where it ended, for one that is read from there.
    pub(super) next: Option<usize>,
}

impl Away {
    /// At a position of the stream of its type.
    pub(super) fn at(pos: Num, end: Num) -> Away {
        Away {
            pos,
            end,
            good: None,
            stream: None,
            in_line: false,
            next: None,
        }
    }
}

/// What reads an instance, taken apart: `first`, then at `pos` in a
/// stream that ends at `end`, `body`. Under a condition, `cond` chooses,
/// and `placed` comes after it and before the place is gone to.
#[derive(Clone)]
pub(super) struct Written {
    first: Vec<Op>,
    cond: Option<(Num, Vec<Case>)>,
    placed: Vec<Op>,
    pos: Num,
    end: Num,
    body: Op,
}

impl Lowerer<'_> {
    /// Writes what reads an instance that an expression names, once, before
    /// the field being written.
    pub(super) fn reach(&mut self, scope: &mut Scope, index: usize) {
        self.names_instance(scope, index);
        let before = scope.done.contains(&index) && !scope.left.contains(&index);
        self.read_at(scope, index, true);
        self.asks_from_a_byte(scope, index, before);
    }

    /// Writes what reads an instance, once, before the field being written.
    ///
    /// Kaitai reads an instance when something asks for it. One that an
    /// expression names (`named`) where the sequence is read, or in an
    /// instance that is itself asked for, must be there: a file in which it
    /// cannot be read does not match. Any other is tried, one that is named
    /// where that may not be reached included: where it cannot be read the
    /// file does without it, a field that covers no byte says so, and
    /// whoever names it and is reached is not there either.
    pub(super) fn read_at(&mut self, scope: &mut Scope, index: usize, named: bool) {
        let ty = self.nodes[scope.ty].ty;
        let instance = &ty.instances[index];
        let InstanceBody::Read { pos, io, attr } = &instance.body else {
            unreachable!("only what is read is reached");
        };
        if named && scope.is_known(index) {
            return;
        }
        if scope.done.contains(&index) {
            if named {
                self.asked_again(scope, index);
                self.asked_late(scope, index);
            }
            if named && scope.left.contains(&index) {
                self.there(scope, index);
            }
            return;
        }
        if let Some(construct) = circular(&scope.expanding, &instance.id) {
            self.refuse(scope, construct);
            return;
        }
        if named {
            // A structure that was handed it did not say where it was read.
            self.asked_again(scope, index);
        }
        if !self.spend(&scope.at, 1) {
            return;
        }
        if self.wanted.insert((self.first_of(scope.ty), index)) {
            self.changed = true;
        }
        if named && self.anew(scope.ty, index).is_some() {
            self.read_by_run(scope, index);
        }
        let turn = self.turn(scope, index);
        let in_line = turn.as_ref().is_some_and(|turn| turn.in_line);
        // One that has none is read there by the run, and passed over.
        let passed = turn.as_ref().and_then(|turn| turn.next);
        let passed = passed.filter(|_| !scope.is_over());
        // Whether it is the same wherever it is first asked for from now on,
        // and whether the run says that this is where.
        let still = self.still_wanders(scope.ty, index, &scope.done);
        if still && scope.is_over() && !self.reads_late(scope, index) {
            return;
        }
        let by_run = self.is_by_run(scope, index) && (still || scope.is_once(index));
        let runs = by_run && named && still && !self.is_all_the_same(scope);
        let unsure = scope.perhaps || scope.tried || scope.wanders.runs;
        // A value worked out whether it is used or not asks for nothing:
        // whoever uses it does. So does one that may not be reached.
        let used = !scope.leaving && scope.is_used(by_run);
        if runs && !self.may_run(scope) {
            self.refuse(scope, UNSETTLED);
            return;
        }
        let here = match named {
            true if still && (runs || !by_run) => {
                self.read_in_place(scope, in_line, by_run.then_some(used))
            }
            _ => Ok(false),
        };
        let here = match here {
            Ok(here) => here,
            Err(construct) => {
                // The run may say so, where it is not in a round.
                let once = construct == BEGUN && unsure && scope.index.is_none();
                if !(once && self.may_run(scope) && self.read_by_run(scope, index)) {
                    self.refuse(scope, construct);
                }
                return;
            }
        };
        // An instance starts at a whole byte, and nothing goes on after it.
        let bits = self.alone(scope.ty, attr);
        let leaving = !named || !used || unsure && !runs;
        let flagged = self.flagged.contains(&(scope.ty, index));
        let flag = match scope.flags.get(&index) {
            Some(&flag) => Some(flag),
            None if leaving && (named || flagged) || runs && flagged => {
                let flag = scope.take();
                scope.flags.insert(index, flag);
                // Whatever read it before this says so too.
                self.changed |= by_run && self.flagged.insert((scope.ty, index));
                Some(flag)
            }
            None => None,
        };
        let path = &self.nodes[scope.ty].path;
        let begun = !scope.stands();
        // The instance is written from the same rule, and as if nothing
        // else was being written.
        let inner = Scope {
            key: scope.key,
            ty: scope.ty,
            order: scope.order,
            slots: scope.slots,
            held: std::mem::take(&mut scope.held),
            members: std::mem::take(&mut scope.members),
            kinds: std::mem::take(&mut scope.kinds),
            which: std::mem::take(&mut scope.which),
            among: BTreeSet::new(),
            read: scope.read,
            reading: Some(ty.seq.len() + index),
            done: std::mem::take(&mut scope.done),
            early: Vec::new(),
            needed: Some(Vec::new()),
            leaving,
            perhaps: attr.cond.is_some() || runs && (unsure || here),
            tried: !runs && (scope.perhaps || scope.tried),
            unsettled: std::mem::take(&mut scope.unsettled),
            left: std::mem::take(&mut scope.left),
            flags: std::mem::take(&mut scope.flags),
            away: None,
            resumes: scope.resumes,
            ahead: true,
            stream: None,
            own: false,
            bits,
            shared: scope.shared,
            taken: Num::Const(0),
            past: false,
            moved: false,
            ends: false,
            calling: false,
            it: It::Nothing,
            index: None,
            step: 0,
            at: format!("{path}/{}", instance.id),
            depth: scope.depth,
            expanding: std::mem::take(&mut scope.expanding),
            before: Vec::new(),
            busy: Vec::new(),
            lasting: Vec::new(),
            spare: std::mem::take(&mut scope.spare),
            given_back: Vec::new(),
            rested: 0,
            places: std::mem::take(&mut scope.places),
            counts: std::mem::take(&mut scope.counts),
            added: false,
            within: 0,
            again: None,
            home: None,
            doubt: None,
            handed: Vec::new(),
            made: Vec::new(),
            alone: None,
            worked: HashMap::new(),
            wanders: std::mem::take(&mut scope.wanders),
        };
        let outer = std::mem::replace(scope, inner);
        let begun = std::mem::replace(&mut scope.wanders.begun, begun);
        let around = scope.wanders.runs;
        scope.wanders.runs |= runs && (unsure || here);
        let rounds = std::mem::take(&mut scope.wanders.rounds);
        let known = scope.wanders.known.clone();
        let mut once_over = std::mem::take(&mut scope.wanders.once_over);
        let mut first = Vec::new();
        let around_turn = scope.wanders.turn;
        if !named {
            scope.wanders.turn = Some(index);
        }
        if let Some(now) = scope.wanders.turn {
            first = self.asked_in_turn(scope, index, now);
        }
        scope.expanding.push(instance.id.clone());
        scope.away = self.away(scope, pos.as_ref(), io.as_ref(), attr, turn);
        scope.perhaps = false;
        let next = scope.away.as_ref().and_then(|away| away.next);
        let mut ops = Vec::new();
        if let Some(away) = scope.away.take() {
            // What it is known to be read as, where nothing says otherwise.
            ops.extend(flag.map(|flag| set(flag, 1)));
            // What the instance needs was put aside: this is what reads it.
            let (mut own, place) = match by_run {
                true => self.once(scope, attr, index, away),
                false => {
                    let place = (away.pos.clone(), away.end.clone());
                    scope.away = Some(away);
                    (self.attr(scope, attr), place)
                }
            };
            if by_run && !named {
                self.once_at_last(scope, index);
            }
            if here && outer.index.is_some() {
                let alone = is_plain(attr) && scope.needed.as_ref().is_none_or(Vec::is_empty);
                own = match Written::of(own, place.clone()).filter(|_| alone) {
                    Some(written) => {
                        let (round, over) = written.in_a_round([scope.take(), scope.take()]);
                        once_over.push(over);
                        round
                    }
                    None => {
                        self.refuse(&outer, BEGUN);
                        Vec::new()
                    }
                };
            }
            match leaving {
                true => {
                    let tried = self.or_left(scope, index, own, place, (flag, next));
                    ops.push(self.tried(scope, flag, tried));
                }
                false => ops.extend(own),
            }
        }
        scope.expanding.pop();
        scope.wanders.turn = around_turn;
        scope.done.extend(first);
        // One that may not have been asked for is still looked at, and so is
        // one that may have said no.
        let anew = by_run && named && self.anew(scope.ty, index).is_some();
        if !(runs && unsure || anew) {
            scope.done.insert(index);
            match leaving {
                true => scope.left.insert(index),
                false => scope.left.remove(&index),
            };
        }
        scope.release();
        let needed = scope.needed.take().unwrap_or_default();
        let inner = std::mem::replace(scope, outer);
        scope.slots = inner.slots;
        scope.shared = inner.shared;
        scope.held = inner.held;
        scope.members = inner.members;
        scope.kinds = inner.kinds;
        scope.which = inner.which;
        scope.done = inner.done;
        scope.left = inner.left;
        scope.flags = inner.flags;
        scope.unsettled = inner.unsettled;
        scope.expanding = inner.expanding;
        scope.spare = inner.spare;
        scope.places = inner.places;
        scope.counts = inner.counts;
        scope.wanders = inner.wanders;
        scope.resumes = inner.resumes;
        scope.wanders.once_over = once_over;
        scope.wanders.begun = begun;
        scope.wanders.runs = around;
        scope.wanders.rounds = rounds;
        scope.wanders.known = known;
        if by_run {
            // What it needs is the same wherever it is asked for, or is with
            // its place.
            scope.first(needed);
            if let Some(end) = passed {
                ops.insert(0, set(end, Num::Pos));
                ops.push(skip(slot(end) - Num::Pos));
            }
            let once = self.if_unread(scope, index, ops);
            let again = self.anew(scope.ty, index).is_some();
            match passed.is_some() || runs && (unsure || here) || again {
                true => scope.reads_once(index, once, again),
                false => scope.first([once]),
            }
            if named && leaving {
                self.there(scope, index);
            }
            return;
        }
        // What it needs is read first and stands by itself: it is there
        // whether this one is or not.
        match here {
            true => self.first_here(scope, needed.into_iter().chain(ops)),
            false => scope.first(needed.into_iter().chain(ops)),
        }
        if named && still && (unsure || scope.wanders.unused()) {
            self.asked_perhaps(scope, index);
        }
        if named && leaving {
            self.there(scope, index);
        }
    }

    /// Says that what is being written needs an instance that a file may
    /// be without: it is no match where the instance was left out, or not
    /// there for a value that may not be used. Asking is what makes the
    /// rule keep whether the instance was read, the next time everything
    /// is written.
    fn there(&mut self, scope: &mut Scope, index: usize) {
        match scope.flags.get(&index) {
            Some(&flag) => {
                let asked = scope.before.len();
                scope.demand(slot(flag), Vec::new());
                // Once is enough: nothing changes it.
                if scope.before[..asked].contains(&scope.before[asked]) {
                    scope.before.pop();
                }
            }
            None => self.changed |= self.flagged.insert((scope.ty, index)),
        }
    }

    /// The field that says, in a file, that the instance being written was
    /// left out and why. It covers no byte and holds nothing.
    fn mark(&mut self, scope: &Scope, index: usize, why: Missing) -> u32 {
        let shape = Field {
            name: self.nodes[scope.ty].ty.instances[index].id.clone(),
            reading: Reading::LeftOut(why),
            names: None,
            instance: Some(index),
            unexplained: false,
        };
        let ids = self.field_ids.entry((scope.ty, scope.place())).or_default();
        if let Some(&id) = ids.iter().find(|&&id| self.shapes[id as usize] == shape) {
            return id;
        }
        let id = self.fields.len() as u32;
        ids.push(id);
        self.fields.push(scope.at.clone());
        self.shapes.push(shape);
        id
    }

    /// What reads an instance where it can be read, and says that it was
    /// left out where it cannot: `own` reads it, at `place`.
    ///
    /// The fields of an alternative that fails are put back, so an instance
    /// read in part is left out whole. A plan does not say why an
    /// alternative failed: what the instance needs before it reads is tried
    /// again, as far as its place and then without it, and how far that
    /// goes is the reason told. All of it stands where a failure that is
    /// caught is forgotten: it is not why a file does not match.
    fn or_left(
        &mut self,
        scope: &Scope,
        index: usize,
        own: Vec<Op>,
        place: (Num, Num),
        (flag, next): (Option<usize>, Option<usize>),
    ) -> Op {
        let Some(written) = Written::of(own.clone(), place) else {
            self.refuse(scope, "instance/read in a way that cannot be left out");
            return Op::Seq(own);
        };
        let mut told = |why, tried: Option<Vec<Op>>| {
            let tried = tried.map(|tried| ahead(together(tried)));
            let mut ops: Vec<Op> = tried.into_iter().collect();
            ops.push(field(self.mark(scope, index, why), nothing()));
            ops.extend(flag.map(|flag| set(flag, 0)));
            // Where it would have ended is not known.
            ops.extend(next.map(|next| set(next, -1)));
            together(ops)
        };
        let (pos, end) = (&written.pos, &written.end);
        // Past the end of the stream an instance that takes no byte is
        // read: one that is not is told to be outside.
        let within = check(pos.clone().at_most(end.clone()));
        let there = written.with(vec![within, at(pos.clone(), end.clone(), nothing())]);
        // A division by zero stops what works out the place: it is worked
        // out with what the place needs.
        let same = |value: &Num| value.clone().is(value.clone());
        let divided = (divides(pos) || divides(end)).then(|| check(same(pos) & same(end)));
        let needs = written.with(divided.into_iter().collect());
        let mut ways = vec![
            together(written.with(vec![at(pos.clone(), end.clone(), written.body.clone())])),
            told(Missing::NoMatch, Some(there)),
        ];
        match needs.is_empty() {
            true => ways.push(told(Missing::Outside, None)),
            false => {
                ways.push(told(Missing::Outside, Some(needs)));
                ways.push(told(Missing::Unplaced, None));
            }
        }
        at(Num::Pos, Num::Pos + Num::Left, Op::Choice(ways))
    }

    /// Where an instance is read: its position in the stream of its type, in
    /// the one that `io` names, or among the bytes that it joins, up to the
    /// end of that stream. With no position it is read where that takes no
    /// byte, or where `turn` says.
    fn away(
        &mut self,
        scope: &mut Scope,
        pos: Option<&Expr>,
        io: Option<&Expr>,
        attr: &Attr,
        turn: Option<Away>,
    ) -> Option<Away> {
        // The bytes that are joined are the stream of the instance: it has
        // a position among them, and no other stream to be read in.
        let nowhere = match (attr.joined.is_some(), pos, io) {
            (true, None, _) => Some("enrich/join by what has no position"),
            (true, _, Some(_)) => Some("enrich/join by what names a stream"),
            _ => None,
        };
        if let Some(why) = nowhere {
            self.refuse(scope, why);
            return None;
        }
        let plain = io.and_then(|io| self.uncast(scope.ty, io));
        let io = self.other_stream(scope.ty, (pos, plain.as_ref().or(io)));
        let Some(pos) = pos else {
            let stream = match io {
                Some(io) => Some(self.named_stream(scope, io)?),
                None => None,
            };
            return self.wherever(scope, stream, attr, turn);
        };
        let pos = self.num(scope, pos);
        let checked = !matches!(pos, Num::Const(0..));
        // What may be left out is one operation less deep: its position
        // says by itself that it is before the start of its stream, by
        // being before that of the input.
        let folded = checked && scope.leaving;
        let good = (checked && !folded).then(|| check(pos.clone().at_least(0)));
        let from = |start: Num| match folded {
            true => pos.clone() + start * pos.clone().at_least(0),
            false => start + pos.clone(),
        };
        let (start, size) = match (&attr.joined, io) {
            (Some(joined), _) => self.put_together(scope, joined)?,
            (None, Some(io)) => self.named_stream(scope, io)?,
            (None, None) => {
                return Some(Away {
                    good,
                    ..Away::at(from(self.start(scope)), Num::Pos + Num::Left)
                });
            }
        };
        Some(Away {
            good,
            stream: Some(start.clone()),
            ..Away::at(from(start.clone()), start + size)
        })
    }

    /// A computed instance, written out where it is used. Kaitai works it
    /// out once, when it is first asked for: one that depends on where the
    /// stream is by then is kept.
    pub(super) fn instance(&mut self, scope: &mut Scope, instance: &Instance) -> Num {
        let InstanceBody::Value {
            value: written,
            cond,
            ..
        } = &instance.body
        else {
            unreachable!("an instance that is read is a field");
        };
        let is = |one: &Instance| std::ptr::eq(one, instance);
        let index = self.nodes[scope.ty].ty.instances.iter().position(is);
        if let Some(index) = index {
            self.names_computed(scope, index);
            if let Some(value) = self.worked(scope, index) {
                return value;
            }
        }
        if let (Some(index), Some(kept)) = (index, scope.held.get(&instance.id))
            && scope.done.contains(&index)
        {
            let kept = slot(*kept);
            self.asked_again(scope, index);
            return kept;
        }
        let still =
            |this: &Self, scope: &Scope, index| this.still_wanders(scope.ty, index, &scope.done);
        if let Some(index) = index.filter(|index| !scope.is_over() && still(self, scope, *index)) {
            let sure = scope.surely() && !scope.wanders.runs;
            *scope.wanders.in_sequence.entry(index).or_default() |= sure;
        }
        let (mark, casts) = (scope.mark(), self.casts);
        let value = self.expanded(scope, &instance.id, written, cond.as_ref());
        let moved = || scope.before[mark.0..].iter().any(moved);
        let late = scope.held.contains_key(&known_as(&instance.id));
        // Once everything is read, it may be a number that the type is handed.
        let last = index.is_some_and(|index| still(self, scope, index));
        let last = last && scope.is_over() && scope.ahead;
        // What it is made of may be nothing now, and something later.
        let anew =
            self.names_anew(written) || cond.as_ref().is_some_and(|cond| self.names_anew(cond));
        let again = index.is_some_and(|index| self.anew(scope.ty, index).is_some());
        let so_far = self.changes_now(scope, &instance.id);
        if so_far && let Some(construct) = self.not_kept_so_far(scope, instance) {
            return self.bad(scope, construct);
        }
        let wanders = moves(&value) || moved() || last || anew;
        if wanders && let Some(construct) = self.first_named(scope) {
            return self.bad(scope, construct);
        }
        let kept = scope.ahead && wanders;
        // Bytes that cannot be made are no match only where it is reached.
        let made = scope.before[mark.0..].iter().any(makes);
        // Once the field is begun, it is kept from there on and not from
        // before the field: so is one that the field may not reach.
        let used = scope.doubt.is_none() || scope.wanders.used();
        let begun = wanders && !scope.ahead && !scope.gives_back();
        let own = scope.home.is_none() && scope.again.is_none();
        // So is what an instance asks for that the run says when it is read.
        let unsure = scope.perhaps || made || scope.wanders.runs;
        if let Some(index) = index
            && (late || so_far || begun && own || kept && unsure && used || wanders && again && own)
        {
            return self.kept_when_reached(scope, (index, &instance.id), value, mark);
        }
        if kept {
            // It is kept before the field, whether it is used there or not.
            // The parts that a number is worked out from in full go with it,
            // when there is nothing to check among them.
            let parts = self.casts == casts && self.in_full(scope, written);
            let ops = &scope.before[mark.0..];
            let filled = scope.doubt.is_none() && ops.iter().all(|op| fills(op, false));
            if divides(&value) || !(ops.is_empty() || parts && filled) {
                // What may be no match is worked out where it is reached.
                if let Some(index) = index.filter(|_| used && own) {
                    return self.kept_when_reached(scope, (index, &instance.id), value, mark);
                }
                let construct = match self.casts > casts {
                    true => "expr/cast in an instance that depends on where the stream is",
                    false if parts && ops.iter().all(|op| fills(op, true)) => EITHER_THERE,
                    false => "expr/element in an instance that depends on where the stream is",
                };
                return self.bad(scope, construct);
            }
            let ops = scope.before.split_off(mark.0);
            let kept = scope.hold(Some(&instance.id));
            scope.done.extend(index);
            if let Some(index) = index {
                self.keeps(scope, index);
            }
            if let (true, Some(index)) = (scope.tried || scope.wanders.unused(), index) {
                self.asked_perhaps(scope, index);
            }
            scope.first(ops.into_iter().chain([set(kept, value)]));
            self.high_kept(scope, &instance.id);
            return slot(kept);
        }
        // A heavy one is kept too, where that is the same number: it is
        // written once, and not at each place that names it.
        if let Some(index) = index
            && kept_once(scope, &value, mark)
        {
            let kept = scope.hold(Some(&instance.id));
            scope.done.insert(index);
            self.keeps(scope, index);
            scope.first([set(kept, value)]);
            return slot(kept);
        }
        value
    }
}

impl Lowerer<'_> {
    /// The value of a computed instance, written out here under its
    /// condition.
    pub(super) fn expanded(
        &mut self,
        scope: &mut Scope,
        id: &str,
        value: &Expr,
        cond: Option<&Expr>,
    ) -> Num {
        if let Some(construct) = circular(&scope.expanding, id) {
            return self.bad(scope, construct);
        }
        scope.expanding.push(id.to_string());
        // The condition is worked out first: what it asks for is read, or
        // is kept, from where the stream stands.
        if let Some(cond) = cond.filter(|cond| self.asks_in_turn(scope.ty, cond)) {
            self.num(scope, cond);
        }
        let mark = scope.mark();
        let mut value = match cond {
            Some(_) if !scope.perhaps => self.perhaps(scope, |this, scope| this.num(scope, value)),
            _ => self.num(scope, value),
        };
        // Kaitai does not divide, nor look for an element, when the `if` of
        // the instance says no.
        if let Some(cond) = cond
            && (divides(&value) || scope.before.len() > mark.0)
        {
            let ops = scope.before.split_off(mark.0);
            let slots = scope.busy[mark.1..].to_vec();
            let cond = self.num(scope, cond);
            // Where it says no, an instance that is not there is no number.
            let missing = ops.iter().any(|op| asks_for_one(op, &scope.flags));
            scope.only_these(ops, &slots, &cond);
            value = under(value, &cond);
            if missing {
                value = either(cond, value, num(0));
            }
        }
        scope.expanding.pop();
        value
    }
}

/// What stands in [`Scope::expanding`] while a structure that is read is
/// handed the values it asks for from outside: no instance has this name.
pub(super) const INSIDE: &str = "what is read in it";

/// Why an instance that is being written cannot be asked for, when it is.
///
/// Kaitai works an instance out when it is asked for. One whose own keys
/// ask for it, straight or through other instances, never ends: it is
/// defined by itself. One that a structure read in it asks for is another
/// matter. Where what asks is an instance of that structure that nothing
/// names where sequences are read, Kaitai works it out later, when the
/// outer one is read whole, and so does a plan: the structure is handed
/// what it asks for once the outer one is read to its end, and this is
/// not reached. Where the sequence of that structure asks, the outer one
/// is needed while it is read: refused too, by a name of its own.
pub(super) fn circular(expanding: &[String], id: &str) -> Option<&'static str> {
    let at = expanding.iter().position(|one| one == id)?;
    let inside = expanding[at..].iter().any(|one| one == INSIDE);
    Some(match inside {
        true => "instance/asked for by what is read in it",
        false => "instance/defined by itself",
    })
}

/// Whether a number changes as the plan reads on in the same view: it
/// depends on the position, other than for where the view ends.
pub(super) fn moves(value: &Num) -> bool {
    match value {
        Num::Pos | Num::Left | Num::Peek(_) | Num::Found => true,
        Num::Bin(NumOp::Add, a, b) if (&**a, &**b) == (&Num::Pos, &Num::Left) => false,
        Num::Bin(_, a, b) => moves(a) || moves(b),
        Num::Const(_) | Num::Slot(_) => false,
    }
}

/// Whether an operation does nothing but fill slots, or check something too
/// when it may.
pub(super) fn fills(op: &Op, may_check: bool) -> bool {
    match op {
        Op::Let { .. } => true,
        Op::Check(_) => may_check,
        Op::Seq(items) => items.iter().all(|op| fills(op, may_check)),
        Op::Switch { cases, default, .. } => {
            let bodies = cases.iter().map(|case| &case.body);
            (bodies.chain(default.as_deref())).all(|op| fills(op, may_check))
        }
        _ => false,
    }
}

/// Whether an operation makes bytes.
fn makes(op: &Op) -> bool {
    match op {
        Op::Make { .. } => true,
        Op::Seq(items) | Op::Choice(items) => items.iter().any(makes),
        Op::Switch { cases, default, .. } => {
            let bodies = cases.iter().map(|case| &case.body);
            bodies.chain(default.as_deref()).any(makes)
        }
        _ => false,
    }
}

/// Whether an instance is one number wherever it is read: nothing else says
/// how.
fn is_plain(attr: &Attr) -> bool {
    let bound = attr.extent.is_some() || !attr.layers.is_empty();
    let checked = attr.valid.is_some() || attr.cond.is_some();
    matches!(attr.what, What::Number(_)) && !bound && !checked && attr.repeat.is_none()
}

/// Whether what an operation works out where it stands is such a number.
pub(super) fn moved(op: &Op) -> bool {
    match op {
        Op::Seq(items) | Op::Choice(items) => items.iter().any(moved),
        Op::Ahead(body) | Op::Also(body) | Op::Not(body) => moved(body),
        Op::Switch { on, cases, default } => {
            moves(on)
                || cases.iter().any(|case| moved(&case.body))
                || default.iter().any(|body| moved(body))
        }
        Op::Let { value, .. } | Op::Check(value) => moves(value),
        Op::Make { make, .. } => make.nums().any(moves),
        // What goes nowhere, so that a failure in it is caught there: what
        // is in it says where that reads.
        Op::At { pos, end, body } if goes_nowhere(pos, end) => reads_there(body),
        Op::At { pos, end, .. } => moves(pos) || moves(end),
        _ => false,
    }
}

/// Whether what is read from one address to another is read where the plan
/// stands, in the same view.
fn goes_nowhere(pos: &Num, end: &Num) -> bool {
    *pos == Num::Pos && !moves(end)
}

/// Whether an operation reads what stands where it is, or works out a
/// number that changes as the plan reads on.
fn reads_there(op: &Op) -> bool {
    match op {
        Op::Seq(items) | Op::Choice(items) => items.iter().any(reads_there),
        Op::Tried { ways, past } => ways.iter().chain(past.iter()).any(reads_there),
        Op::Ahead(body) | Op::Also(body) | Op::Not(body) => reads_there(body),
        // One that covers no byte, and says that an instance was left out.
        Op::Field { body, .. } => reads_there(body),
        Op::Switch { on, cases, default } => {
            moves(on)
                || cases.iter().any(|case| reads_there(&case.body))
                || default.iter().any(|body| reads_there(body))
        }
        Op::Let { .. } | Op::Check(_) | Op::Make { .. } | Op::At { .. } => moved(op),
        _ => true,
    }
}

/// Operations one after the other: one alone is itself, which is less deep.
fn together(mut ops: Vec<Op>) -> Op {
    match ops.len() {
        1 => ops.remove(0),
        _ => Op::Seq(ops),
    }
}

impl Written {
    /// Takes apart what reads an instance at this place. Nothing when it
    /// is not written as an instance is.
    pub(super) fn of(mut own: Vec<Op>, place: (Num, Num)) -> Option<Written> {
        // The body alone is less deep than a sequence of one.
        let found = |last: Option<Op>| match last {
            Some(Op::At { pos, end, body }) if (&pos, &end) == (&place.0, &place.1) => {
                Some(match *body {
                    Op::Seq(mut items) if items.len() == 1 => items.remove(0),
                    body => body,
                })
            }
            _ => None,
        };
        let (cond, placed, body) = match own.pop() {
            Some(Op::Switch {
                on,
                cases,
                default: Some(default),
            }) => {
                let Op::Seq(mut placed) = *default else {
                    return None;
                };
                let body = found(placed.pop())?;
                (Some((on, cases)), placed, body)
            }
            last => (None, Vec::new(), found(last)?),
        };
        let (pos, end) = place;
        Some(Written {
            first: own,
            cond,
            placed,
            pos,
            end,
            body,
        })
    }

    /// What reads it in a round of a repetition, and what writes its field
    /// once the repetition is over: it is no element. `kept` are the slots
    /// that say where it is.
    fn in_a_round(self, kept: [usize; 2]) -> (Vec<Op>, Op) {
        let [pos, end] = kept;
        let there = at(slot(pos), slot(end), self.body.clone());
        let mut found = vec![set(pos, self.pos.clone()), set(end, self.end.clone())];
        found.push(ahead(there.clone()));
        (self.with(found), there)
    }

    /// The whole of it once more, with this to work its place out.
    pub(super) fn there(mut self, placed: Vec<Op>, (pos, end): &(Num, Num)) -> Vec<Op> {
        // With no condition nothing else comes first.
        match self.cond {
            Some(_) => self.placed = placed,
            None => self.first = placed,
        }
        self.with(vec![at(pos.clone(), end.clone(), self.body.clone())])
    }

    /// The same with this in place of what is read at the place. Where
    /// nothing is left that a condition decides, the condition is not
    /// worked out, unless that may stop.
    fn with(&self, inside: Vec<Op>) -> Vec<Op> {
        let mut ops = self.first.clone();
        let Some((on, cases)) = &self.cond else {
            ops.extend(inside);
            return ops;
        };
        let mut under = self.placed.clone();
        under.extend(inside);
        if !under.is_empty() || divides(on) {
            ops.push(Op::Switch {
                on: on.clone(),
                cases: cases.clone(),
                default: Some(Box::new(together(under))),
            });
        }
        ops
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::build::{decimal, held, make, num, seq, slot};

    /// Bytes made of numbers that change as the plan reads on are made
    /// where they stand, and making them may fail.
    #[test]
    fn what_makes_bytes_is_moved_by_its_numbers() {
        let made = |piece| make([held(slot(0), 1), piece], [], 0, 1);
        assert!(moved(&made(held(Num::Pos, 1))));
        assert!(moved(&seq([made(decimal(num(1) + Num::Left))])));
        assert!(!moved(&made(decimal(slot(1) + 1))));
        for may_check in [false, true] {
            assert!(!fills(&made(decimal(1)), may_check));
        }
    }

    /// What goes nowhere, to catch what fails in it, is moved by what it
    /// reads there, and not by what it reads at a place of its own.
    #[test]
    fn what_goes_nowhere_is_moved_by_what_it_reads() {
        let at = |pos, end, body| Op::At {
            pos,
            end,
            body: Box::new(body),
        };
        let here = |body| at(Num::Pos, slot(0), body);
        let byte = || Op::Skip(num(1));
        assert!(!moved(&here(at(slot(1), slot(0), byte()))));
        assert!(!moved(&here(seq([]))));
        assert!(moved(&here(byte())));
        assert!(moved(&here(seq([at(slot(1), slot(0), byte()), byte()]))));
        assert!(moved(&here(at(Num::Pos + 1, slot(0), byte()))));
        // It fails where fewer bytes than those are left.
        assert!(moved(&at(Num::Pos, Num::Pos + 4, seq([]))));
    }
}
