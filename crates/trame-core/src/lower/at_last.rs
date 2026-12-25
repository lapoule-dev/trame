//! Where a stream stands once everything is read.
//!
//! Kaitai works an instance out when something first asks for it. What
//! nothing asked for while the sequences were read is asked for by whoever
//! writes the data, once everything is read: `_io.pos` is then where the
//! sequence of the structure that has the stream ended, and not where that
//! of the structure that has the instance did.
//!
//! The two are one where the structure has a stream of its own, or is the
//! last thing read of the one it shares: the plan stands there when it
//! reads the instance, and nothing is written for it
//! ([`Lowerer::ends_the_stream`]). Anywhere else that place is a value that
//! the structure is handed ([`POS`]). Whoever reads it in a stream of its
//! own says that there is none ([`ITS_OWN`]). The structure that has the
//! stream hands where its own sequence ends: it knows that at once where it
//! has ended, and reads itself ahead for it where it has not (`later`).
//!
//! An instance that a structure around asks for right where its own ended is
//! first asked for there, and keeps the place it had. Which of the two
//! comes first is learnt from one pass to the next, for each field that
//! reads the structure ([`Asks`]). Where some of them ask and others do not,
//! the structure is handed which one reads it; where one may not ask, the
//! instance is refused by name.
//!
//! The stream of a structure above (`_root._io.pos`) is asked for in the same
//! way. It is further on once everything is read than right past the bytes
//! of the structure that asks.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use crate::expr::{BinOp, Expr};
use crate::model::InstanceBody;
use crate::plan::Num;
use crate::plan::build::{num, set, slot};

use super::asked_next::always_names;
use super::once::either;
use super::paths::{THERE, anchor, named_in, of_io};
use super::reached::{UNSETTLED, says_where};
use super::reached_by::Reached;
use super::scope::Scope;
use super::unplaced::MOVED;
use super::wandering::{ELSEWHERE, is_where};
use super::{Asked, Lowerer};

/// The member of `_io` that is what `_io.pos` is once everything is read of
/// the stream. No description can write it.
pub(super) const POS: &str = "where it stands once everything is read";

/// The same for `_io.eof`.
pub(super) const EOF: &str = "whether it is at its end once everything is read";

/// What `_io.pos` is where the sequence of the structure being written ends,
/// and what `_io.eof` is there: for that structure alone. No description can
/// write them.
pub(super) const ENDS: &str = "where the sequence ends";
pub(super) const ENDS_ALL: &str = "whether the sequence ends the stream";

/// How the name ends of the member of `_io` that says whether an instance of
/// this name is asked for right where the sequence of its type ends, and how
/// that of the same for the stream of a structure above does. No description
/// can write them.
const ASKED: &str = " is asked for where the sequence ends";
const ASKED_ABOVE: &str = " is asked for where the sequence ends, in a stream above";

/// What a structure is handed for [`POS`] and for [`EOF`] when it has a
/// stream of its own.
const ITS_OWN: i64 = -1;

/// Through how many structures inside one another it is looked for who asks
/// for a value.
const THROUGH: usize = 32;

/// Who asks for a value of a structure right where that ended.
#[derive(Clone, PartialEq)]
pub(super) enum Asks {
    /// A field, whatever the file says.
    Surely,
    /// One that may not.
    Perhaps,
    /// The structure that holds it, for this value that it gives back.
    For(Expr),
}

/// When an instance is first asked for, of those that nothing asks for where
/// the sequence of their type is read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum First {
    /// Where that sequence ended.
    AtItsEnd,
    /// Once everything is read.
    AtLast,
    /// One or the other, as the field that reads the structure says.
    AsRead,
    Unsure,
    /// It may be from the bytes of another instance, before that.
    Elsewhere,
}

/// What each field asks of the structure that it reads, right where that
/// ended: by the type that has the field, and the place of the field there.
type Fields = BTreeMap<(usize, usize), Vec<(Asked, Asks)>>;

#[derive(Default)]
pub(super) struct AtLast {
    /// What the pass before this one found.
    known: Fields,
    /// What this one does.
    found: Fields,
    /// Whether an instance is looked for where a stream stands at last: that
    /// is done once all that is asked right where structures end is known,
    /// for nothing to be handed that is of no use.
    wished: bool,
    ready: bool,
}

/// What must all hold for a condition to, in the order in which it is asked.
fn all_of(cond: &Expr) -> Vec<&Expr> {
    let (mut found, mut left) = (Vec::new(), vec![cond]);
    while let Some(cond) = left.pop() {
        match cond {
            Expr::Binary(BinOp::And, one, other) => left.extend([&**other, &**one]),
            cond => found.push(cond),
        }
    }
    found
}

/// The member that stands for one of a stream once everything is read, and
/// the one for where a sequence ends.
fn at_last(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "pos" | POS => Some((POS, ENDS)),
        "eof" | EOF => Some((EOF, ENDS_ALL)),
        _ => None,
    }
}

/// The member of a stream that this one is once everything is read.
pub(super) fn while_read(name: &str) -> Option<&'static str> {
    match name {
        POS => Some("pos"),
        EOF => Some("eof"),
        _ => None,
    }
}

/// The stream that a value asked of outside is one of these of, or that it
/// says whether one is there of.
fn asked_of_stream(need: &Expr) -> Option<&Expr> {
    match need {
        Expr::Member(of, name) if name == THERE => asked_of_stream(of),
        Expr::Member(of, name) => while_read(name).map(|_| &**of),
        _ => None,
    }
}

/// Whether a value that a type asks of outside is known only once everything
/// is read of a stream: nothing asks for it before.
pub(super) fn is_at_last(need: &Expr) -> bool {
    asked_of_stream(need).is_some()
}

/// The same of the stream that the type itself is read in.
pub(super) fn is_own_at_last(need: &Expr) -> bool {
    matches!(asked_of_stream(need), Some(Expr::Name(io)) if io == "_io")
}

/// What a type that has a stream of its own is handed for such a value.
pub(super) fn none_handed(need: &Expr) -> Num {
    match need {
        Expr::Member(_, name) if name == THERE => num(1),
        _ => num(ITS_OWN),
    }
}

impl Lowerer<'_> {
    /// Looks at what the last pass found of what is asked where structures
    /// end. Says whether everything is to be written again for it: `settled`
    /// says that nothing else asks for that.
    pub(super) fn asked_otherwise(&mut self, settled: bool) -> bool {
        let found = std::mem::take(&mut self.at_last.found);
        let other = found != self.at_last.known;
        self.at_last.known = found;
        let wished = std::mem::take(&mut self.at_last.wished);
        let starts = settled && !other && wished && !self.at_last.ready;
        self.at_last.ready |= starts;
        other || starts
    }

    /// Notes that a value is asked of the structure of a field right where
    /// that ended.
    pub(super) fn asked_at_its_end(&mut self, owner: (usize, usize), asked: &Asked, asks: Asks) {
        let of_field = self.at_last.found.entry(owner).or_default();
        let one = (asked.clone(), asks);
        if !of_field.contains(&one) {
            of_field.push(one);
        }
    }

    /// Whether something asks a value of the structure of a field right where
    /// that ended, whatever the file says, as the last pass found.
    pub(super) fn is_asked_there(&self, owner: (usize, usize), asked: &Asked) -> bool {
        let known = self.at_last.known.get(&owner);
        let mut known = known.into_iter().flatten();
        known.any(|(one, asks)| one == asked && *asks == Asks::Surely)
    }

    /// Where the stream of the type stands, for an instance that says it
    /// once the sequence is read and before it goes to its own place, or
    /// whether it is at its end, as `name` says. Nothing where the plan
    /// stands there.
    pub(super) fn once_all_is_read(&mut self, scope: &mut Scope, name: &str) -> Option<Num> {
        let (name, ends) = at_last(name)?;
        self.first_or_last(
            scope,
            false,
            |own, scope| own.num(scope, &of_io(None, ends)),
            |own, scope| own.at_last(scope, name),
        )
    }

    /// Whether the plan stands elsewhere than what is being written says that
    /// the stream of the type does.
    pub(super) fn is_once_all_is_read(&mut self, scope: &Scope) -> bool {
        Self::is_after(scope) && scope.ahead && {
            let ends = self.ends_the_stream(scope, scope.ty, false);
            let (_, when) = self.first_asked_for(scope, (ends, false));
            match ends {
                true => when == First::Elsewhere,
                false => when != First::AtItsEnd,
            }
        }
    }

    /// The same for the stream of a structure above, that the type does not
    /// share.
    pub(super) fn above_once_all_is_read(
        &mut self,
        scope: &mut Scope,
        asked: &Expr,
    ) -> Option<Num> {
        scope.wanders.above = true;
        let mut last = asked.clone();
        last.put(&|part| match part {
            Expr::Member(of, name) if is_where(of, name) => {
                let (name, _) = at_last(name)?;
                Some(named_in(Some((**of).clone()), name))
            }
            _ => None,
        });
        self.first_or_last(
            scope,
            true,
            |own, scope| own.need(scope, asked.clone()),
            |own, scope| own.outside(scope, &last),
        )
    }

    /// Whether what is being written may be asked for only once everything is
    /// read, when a stream above may have moved since the type was read.
    pub(super) fn may_be_afterwards(&mut self, scope: &Scope) -> bool {
        scope.wanders.is_afterwards()
            || Self::is_after(scope)
                && self.first_asked_for(scope, (true, true)).1 != First::AtItsEnd
    }

    /// What `first` writes for an instance that is asked for right where the
    /// sequence ended, and what `last` writes for one that is once everything
    /// is read. Nothing where it is the first whatever reads the type.
    fn first_or_last(
        &mut self,
        scope: &mut Scope,
        above: bool,
        first: impl FnOnce(&mut Self, &mut Scope) -> Num,
        last: impl FnOnce(&mut Self, &mut Scope) -> Num,
    ) -> Option<Num> {
        // A stream above stands still while the plan is at that place.
        if !(Self::is_after(scope) && (above || scope.ahead)) {
            return None;
        }
        if above {
            // One that was asked for while the sequence was read is where the
            // stream was then: it stood still.
            match self.asked_in_sequence(scope) {
                Some(true) => return None,
                Some(false) => return Some(self.bad(scope, UNSETTLED)),
                None if self.may_be_there(scope) => return Some(self.bad(scope, ELSEWHERE)),
                None => {}
            }
        }
        if self.ends_the_stream(scope, scope.ty, above) {
            // It is the same place, unless the stream was elsewhere.
            let (_, when) = self.first_asked_for(scope, (true, above));
            return (when == First::Elsewhere).then(|| self.bad(scope, ELSEWHERE));
        }
        let (index, when) = self.first_asked_for(scope, (above, above));
        let read = scope
            .reading
            .map(|place| place - self.nodes[scope.ty].ty.seq.len());
        if when == First::AtItsEnd
            || read.is_some_and(|read| self.was_asked_where_read(scope, read, index))
        {
            return None;
        }
        self.at_last.wished = true;
        if !self.at_last.ready {
            return None;
        }
        Some(match when {
            First::AtItsEnd | First::Unsure | First::Elsewhere => self.bad(scope, ELSEWHERE),
            First::AtLast => last(self, scope),
            First::AsRead => {
                let id = &self.nodes[scope.ty].ty.instances[index].id;
                let ends = if above { ASKED_ABOVE } else { ASKED };
                let asked = self.need(scope, of_io(None, &format!("{id}{ends}")));
                let first = first(self, scope);
                // It is not there while the structure around reads itself
                // ahead: whoever asks by then has no use for it.
                let last = self.only_when(scope, &asked.clone().is(0), last);
                either(asked, first, last)
            }
        })
    }

    /// Whether a field asked for an instance of the type wherever another one
    /// is `read`: the `if` of the field says all that this one's does before
    /// it asks. It is known by then, and nothing is to be handed for it.
    pub(super) fn was_asked_where_read(
        &mut self,
        scope: &Scope,
        read: usize,
        index: usize,
    ) -> bool {
        let this = self.nodes[scope.ty].ty;
        let InstanceBody::Read { attr, .. } = &this.instances[read].body else {
            return false;
        };
        let fixed = |cond: &&Expr| !self.wandering.roams(cond) && !says_where(cond);
        let Some(there) = attr.cond.as_ref().filter(fixed).map(all_of) else {
            return false;
        };
        self.spend(&scope.at, 1 + this.seq.len());
        let named = Expr::Name(this.instances[index].id.clone());
        let mut conds = this.seq.iter().filter_map(|attr| attr.cond.as_ref());
        conds.any(|cond| {
            let mut parts = all_of(cond).into_iter();
            let asks = parts.find(|part| !there.contains(part));
            asks.is_some_and(|part| always_names(part, &named))
        })
    }

    /// What a type is handed to know whether one of its instances is asked
    /// for right where its sequence ends, by the field being written. Nothing
    /// for any other value that it is handed.
    pub(super) fn asked_there(&mut self, scope: &Scope, callee: usize, need: &Expr) -> Option<Num> {
        let Expr::Member(_, name) = need else {
            return None;
        };
        let (id, above) = match name.strip_suffix(ASKED) {
            Some(id) => (id, false),
            None => (name.strip_suffix(ASKED_ABOVE)?, true),
        };
        let mut instances = self.nodes[callee].ty.instances.iter();
        let index = instances.position(|one| one.id == id)?;
        let reader = (scope.ty, scope.place());
        let (first, steps) = self.first_of_all(callee, index, (above, above), &[reader]);
        self.spend(&scope.at, steps);
        Some(num(i64::from(first == First::AtItsEnd)))
    }

    /// Whether what is being written is said by an instance of the type
    /// that is read once the sequence is.
    fn is_after(scope: &Scope) -> bool {
        let own = scope.home.is_none() && scope.again.is_none();
        own && scope.is_over() && scope.reading.is_some()
    }

    /// Whether the plan is at the place of an instance that is read in a
    /// stream above, which may be the one that is asked about.
    fn may_be_there(&self, scope: &Scope) -> bool {
        let this = self.nodes[scope.ty].ty;
        let instance = scope.reading.filter(|_| scope.stream.is_some());
        let instance = instance.map(|place| &this.instances[place - this.seq.len()].body);
        match instance {
            Some(InstanceBody::Read { io: Some(io), .. }) => {
                matches!(anchor(io), "_parent" | "_root")
            }
            _ => false,
        }
    }

    /// What `_io.pos` or `_io.eof` is in the type being written once
    /// everything is read of the stream.
    pub(super) fn at_last(&mut self, scope: &mut Scope, name: &'static str) -> Num {
        let ends = at_last(name).map_or(ENDS, |(_, ends)| ends);
        let (shared, apart) = self.how_read(scope.ty);
        // The last thing read of a stream ends where that does.
        let last = self.ends_the_stream(scope, scope.ty, false);
        let told = shared && !last;
        let over = scope.is_over();
        if over && self.moved_by_then(scope) {
            return self.bad(scope, MOVED);
        }
        let own = match over {
            _ if told && !apart => None,
            true => Some(self.where_it_ended(scope, ends)),
            false if !self.for_later(scope) => return self.bad(scope, ELSEWHERE),
            false => {
                let (value, sure) = self.ahead_of_itself(scope, &of_io(None, ends));
                scope.demand(sure, Vec::new());
                Some(value)
            }
        };
        let told = told.then(|| self.need(scope, of_io(None, name)));
        match (told, own) {
            (Some(told), Some(own)) => either(told.clone().at_least(0), told, own),
            (Some(one), None) | (None, Some(one)) => one,
            (None, None) => unreachable!("one that nothing tells has a stream of its own"),
        }
    }

    /// Where the sequence of the type being written ended, for what is read
    /// after it: worked out before the plan goes elsewhere.
    fn where_it_ended(&mut self, scope: &mut Scope, ends: &str) -> Num {
        let value = self.num(scope, &of_io(None, ends));
        if scope.reading.is_none() || scope.ahead {
            return value;
        }
        let kept = scope.borrow_for_long();
        scope.goes_elsewhere(set(kept, value));
        slot(kept)
    }

    /// A value of a stream once everything is read of it, which `need` is
    /// for a type that reads in it, as the field that reads the type says
    /// it.
    pub(super) fn at_last_there(&self, scope: &Scope, need: &Expr) -> Expr {
        let place = scope.reading.filter(|_| scope.stream.is_some());
        let this = self.nodes[scope.ty].ty;
        let instance = place.map(|place| &this.instances[place - this.seq.len()].body);
        let Some(InstanceBody::Read { io: Some(io), .. }) = instance else {
            return need.clone();
        };
        let plain = self.uncast(scope.ty, io);
        let mut there = need.clone();
        there.put(&|part| match part {
            Expr::Name(name) if name == "_io" => Some(plain.as_ref().unwrap_or(io).clone()),
            _ => None,
        });
        there
    }

    /// Whether a computed instance that is being worked out was asked for
    /// while the sequence was read, and whether that was whatever the file
    /// says.
    fn asked_in_sequence(&self, scope: &Scope) -> Option<bool> {
        let instances = &self.nodes[scope.ty].ty.instances;
        let named = |id: &String| instances.iter().position(|one| one.id == *id);
        let before = scope.expanding.iter().filter_map(named);
        let before = before.filter_map(|index| scope.wanders.in_sequence.get(&index));
        before.copied().reduce(|one, other| one || other)
    }

    /// The instance that is being worked out, and when it is first asked for:
    /// with `above`, by whatever reads the type, in its own stream or not,
    /// and with `still`, for a stream that is not moved by what the type
    /// reads.
    fn first_asked_for(&mut self, scope: &Scope, (above, still): (bool, bool)) -> (usize, First) {
        let this = self.nodes[scope.ty].ty;
        let named = |id: &String| this.instances.iter().position(|one| one.id == *id);
        let read = scope.reading.map(|place| place - this.seq.len());
        let found = scope.expanding.iter().rev().find_map(named).or(read);
        let Some(index) = found else {
            return (0, First::Unsure);
        };
        let readers = self.readers_of(scope.ty, above);
        let (first, steps) = self.first_of_all(scope.ty, index, (above, still), &readers);
        self.spend(&scope.at, steps);
        (index, first)
    }

    /// The same for an instance of a type that these fields read, and how
    /// much was gone through.
    fn first_of_all(
        &self,
        ty: usize,
        index: usize,
        (above, still): (bool, bool),
        readers: &[(usize, usize)],
    ) -> (First, usize) {
        let mut steps = 1;
        let inside = self.asked_inside(ty, index, &mut steps);
        let asked = |this: &Self, value: &Expr, steps: &mut usize| {
            let (found, _) = this.reached_by(ty, value, (index, &inside), steps);
            let how = found.get(&index)?;
            Some(Reached {
                here: how.here || still,
                ..*how
            })
        };
        let first = self.agreed((ty, above), readers, &asked, THROUGH, &mut steps);
        (first, steps)
    }

    /// Whether an instance of a type is asked for once the structure is read
    /// and before everything is, whatever reads it, and how much was gone
    /// through.
    pub(super) fn is_asked_at_its_end(&self, ty: usize, index: usize) -> (bool, usize) {
        let (first, steps) = self.asked_outside(ty, index);
        (first == First::AtItsEnd, steps)
    }

    /// When the fields that read a type ask for an instance of it: once
    /// everything is read where none does.
    pub(super) fn asked_outside(&self, ty: usize, index: usize) -> (First, usize) {
        let readers = self.readers_of(ty, true);
        match readers.is_empty() {
            // Nothing asks the first type of all for anything.
            true => (First::AtLast, 1),
            false => self.first_of_all(ty, index, (true, false), &readers),
        }
    }

    /// What the fields that read a type agree on. `asked` says whether a
    /// value of the type asks for what is looked for, and then how.
    fn agreed(
        &self,
        (ty, above): (usize, bool),
        readers: &[(usize, usize)],
        asked: &dyn Fn(&Self, &Expr, &mut usize) -> Option<Reached>,
        through: usize,
        steps: &mut usize,
    ) -> First {
        let mut agreed = None;
        for reader in readers {
            let (mut first, mut moved) = (First::AtLast, false);
            let of_field = self.at_last.known.get(reader).into_iter().flatten();
            for ((_, value), asks) in of_field.filter(|((of, _), _)| *of == ty) {
                *steps += 1;
                // The try is over by then: whoever counts them says so.
                if *steps > self.left {
                    return First::Unsure;
                }
                let Some(how) = asked(self, value, steps) else {
                    continue;
                };
                let one = match asks {
                    Asks::Surely => First::AtItsEnd,
                    Asks::Perhaps => First::Unsure,
                    Asks::For(given) => {
                        match self.first_given((reader.0, given, above), through, steps) {
                            // The field is not the one that says which.
                            First::AsRead => First::Unsure,
                            first => first,
                        }
                    }
                };
                moved |= !how.here && one != First::AtLast;
                first = match (one, first) {
                    (_, First::AtItsEnd) => First::AtItsEnd,
                    _ if moved => First::Elsewhere,
                    (First::AtItsEnd, _) if how.sure => First::AtItsEnd,
                    (First::AtLast, first) => first,
                    _ => First::Unsure,
                };
            }
            agreed = Some(match agreed {
                Some(known @ (First::Unsure | First::Elsewhere)) => known,
                _ if first == First::Elsewhere => first,
                Some(known) if known != first && first != First::Unsure => First::AsRead,
                _ => first,
            });
        }
        // Whatever holds it has a stream of its own, and ends with it.
        agreed.unwrap_or(First::AtItsEnd)
    }

    /// The same for a value that a type gives back, which asks for one of
    /// the structure that it ends with.
    fn first_given(
        &self,
        (ty, given, above): (usize, &Expr, bool),
        through: usize,
        steps: &mut usize,
    ) -> First {
        let Some(through) = through.checked_sub(1) else {
            return First::Unsure;
        };
        let readers = self.readers_of(ty, above);
        let asked =
            |_: &Self, value: &Expr, _: &mut usize| (value == given).then_some(Reached::SURELY);
        self.agreed((ty, above), &readers, &asked, through, steps)
    }

    /// The streams of structures above a type that a value it gives back says
    /// the place of, as its own expressions do: also what it asks for of
    /// these structures.
    pub(super) fn places_above(&self, ty: usize, value: &Expr) -> BTreeSet<Vec<String>> {
        let none = (0, &BTreeSet::new());
        let (mut found, mut seen) = (BTreeSet::new(), HashSet::new());
        let mut left = vec![(ty, Vec::new(), value.clone())];
        while let Some((ty, from, value)) = left.pop() {
            for (above, one) in self.reached_by(ty, &value, none, &mut 0).1 {
                let names = [&from[..], &above].concat();
                if let Some(one) = one
                    && let Some(around) = self.structure_above(ty, &above)
                    && seen.insert((around, one.clone()))
                {
                    left.push((around, names.clone(), Expr::Name(one)));
                }
                found.insert(names);
            }
        }
        found
    }

    /// The same names from the structure that reads the one they start from:
    /// nothing for its own stream.
    pub(super) fn from_above(names: &[String]) -> &[String] {
        match names.first().map(String::as_str) {
            Some("_parent") => &names[1..],
            _ => names,
        }
    }

    /// Whether the stream that names from above lead to may still be read by
    /// the type being written.
    pub(super) fn may_move(&mut self, scope: &Scope, names: &[String]) -> bool {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        self.is_in_stream_of(scope, &names) != Some(false)
    }
}
