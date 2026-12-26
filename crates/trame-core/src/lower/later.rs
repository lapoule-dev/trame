//! Values that are asked for where they are not known yet, and known once
//! more is read.
//!
//! Kaitai reads the sequence of a structure where the structure stands,
//! and an instance when something asks for it. An instance that nothing
//! asks for where sequences are read is asked for once everything is
//! read: what it needs may then be a field that comes later than the
//! structure it is in, or the whole of an array of which only a part was
//! read when that structure was.
//!
//! A plan hands a rule what it needs of the structures above it when it
//! calls it. So a value is told apart by how the rule that takes it uses
//! it:
//!
//! - where its sequence is read, by a field or by an instance that a
//!   field names: the value is what it is at that point, and a field
//!   that is not read yet stays refused, as Kaitai has nothing there;
//! - only in instances that nothing names where sequences are read: the
//!   value is what it is once the structure that hands it is read to its
//!   end;
//! - of these, in instances named by a value that is asked only of an
//!   element read again: whoever reads the element again hands it the
//!   value as it is there. Where the rule is read for good, the value is
//!   as those above.
//!
//! An instance is of the first kind as soon as anything that counts where
//! sequences are read names it: a field, a value that the rule gives
//! back there, an instance that is itself of the first kind. What it is
//! handed on to counts as the rule that takes it uses it.
//!
//! What a rule has no use for, it is not handed. An element read again
//! for one value is handed only what that value needs, and leaves unread
//! the instances that need the rest. A rule that is read for good is not
//! handed what only an element read again uses.
//!
//! A rule may use one value both ways. That is the same value, but for
//! what changes while the structure that hands it is read: how many
//! elements the array being read has, and which they are. Such a value is
//! then asked for twice, as it is so far and as it is in the end.
//!
//! For the second kind the rule that hands the value reads itself ahead
//! first, without moving: that run gives the value back as any value of a
//! structure is given back, and the run that counts hands it on. In the
//! run ahead the value is not there, so the instances that need it are
//! left out there, and nothing else differs: what is read where sequences
//! are read asks for none of it. What a rule is read for, for good, ahead
//! or again for an element, is one more value it is handed. One that is
//! told this is handed the values of the last two kinds only where it is
//! read for good, or again. A rule that is read ahead, or read
//! again for an element, reads nothing ahead itself: what it would learn
//! is used by nothing that such a run keeps.
//!
//! A rule that reads itself ahead reads twice all it reads. One of a type
//! that may be inside itself does so at each level, where it is read for
//! good: read ahead, it is told so, and reads nothing ahead. What is at
//! some level is then read once for each level around it and once more. The
//! levels are bounded by how deep a run goes
//! ([`MAX_DEPTH`](crate::plan::MAX_DEPTH)), and the whole by its steps
//! ([`most_steps`](crate::plan::most_steps)): past either the run gives up,
//! with its error. The types between two such levels are told as well.
//!
//! An element of an array is read again from its bytes by the rule that
//! asks for it. Where that rule is the one of the element, or one that
//! the element calls, reading it again would read again the one it asks
//! for, and so on to the end of the array. Reading again, as reading
//! ahead, is for the values a rule gives back, and none of those is of the
//! second kind: so a rule that is told it is read for its values alone
//! leaves the instances of the second kind unread, the ones that ask for
//! another element among them. The types between the element and whoever
//! asks for it are told so, each by one more value. An element that would
//! still be read again without end stays refused: a value asked of it needs
//! another one.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::expr::Expr;
use crate::model::{Extent, InstanceBody, Repeat, Size, What};
use crate::plan::build::{ahead, call_into, case, num, set, slot, switch_or};
use crate::plan::{Case, Num, Op};

use super::at_last::is_at_last;
use super::compared::{BEGIN, BYTES};
use super::fields::nothing;
use super::paths::{THERE, there};
use super::refusals::{LATER_INSIDE, NOT_YET, SO_FAR};
use super::scope::Scope;
use super::wandering::ELSEWHERE;
use super::{Key, Lowerer, ReadAgain, unsupported};

/// What a rule is handed to know that it is read for the values it gives
/// back alone: [`FOR_GOOD`], [`AHEAD`] or [`AGAIN`].
pub(super) const FOR_VALUES: &str = "whether it is read for its values alone";

/// What [`FOR_VALUES`] is for a rule that is read for good.
pub(super) const FOR_GOOD: i64 = 0;

/// The same for a rule that is read ahead, by itself or by a rule around
/// it that is: for what whoever calls it keeps of it.
pub(super) const AHEAD: i64 = 1;

/// The same for the rule of an element that is read again: for what whoever
/// asks for the element wants of it.
const AGAIN: i64 = 2;

/// The member of a value that says that it is asked for as it is once the
/// structure that hands it is read to its end. No description can write
/// it.
pub(super) const IN_THE_END: &str = "what it is in the end";

/// How many instances a handed value is written with are looked at, to
/// know whether the value can be worked out yet.
const WAITS: usize = 16;

/// When a value has to be known. The later of two is the greater.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum When {
    /// Where the sequence of the rule that asks for it is read.
    Now,
    /// Where the rule is that of an element read again. Read for good, it
    /// has the value as one of the last kind.
    Again,
    /// Once the structure that hands it is read to its end.
    Later,
}

/// A value that a type gives back, as the type writes it, whether it is
/// there being the same one. So are the two numbers of bytes or of a string:
/// they are worked out together, and what one needs is learnt with the
/// other. Nothing for any that it gives back.
type Wanted = Option<String>;

fn wanted(mut value: &Expr) -> Wanted {
    while let Expr::Member(of, name) = value
        && matches!(name.as_str(), THERE | BEGIN | BYTES)
    {
        value = of;
    }
    Some(value.to_string())
}

/// How a type uses what it asks of outside.
#[derive(Clone, Default, PartialEq)]
struct Use {
    /// The values it gives back that need it, which Kaitai works out when
    /// something first asks for them: that may be once the structure is
    /// read. Nothing for an instance that is read after the sequence.
    after: BTreeSet<Wanted>,
    /// For what it is, and not only to know whether an array has an
    /// element.
    whole: bool,
}

/// A value being handed.
pub(super) struct Handing {
    /// What was being written when handing it started.
    reading: Option<usize>,
    /// When whoever takes the value uses it.
    when: When,
    /// The type that takes it, and the value as that type writes it.
    to: (usize, String),
}

/// What is known of the values that are asked for later than they are
/// handed.
#[derive(Default)]
pub(super) struct Later {
    // What is learnt from one pass to the next.
    /// What a type asks of outside where its sequence is read, as the
    /// type and the value it writes.
    eager: BTreeSet<(usize, String)>,
    /// The instances that something names where sequences are read, as
    /// the type and the number of the instance in it.
    observed: BTreeSet<(usize, usize)>,
    /// The values that a type gives back where it is read for good: any
    /// other is asked of an element read again alone.
    given: BTreeSet<(usize, String)>,
    /// What a type asks of outside where it is read for good: any other
    /// value is of use to an element read again alone.
    used: BTreeSet<(usize, String)>,
    /// What a type asks of outside for what an element read again gives
    /// back, and the instances that such a value names: each with the
    /// values that it is for.
    eager_again: BTreeMap<(usize, String), BTreeSet<Wanted>>,
    observed_again: BTreeMap<(usize, usize), BTreeSet<Wanted>>,
    /// What a type asks for where its sequence is read and is handed as it
    /// is so far, by a structure that is still reading it: as the type and
    /// the value it writes.
    varies: BTreeSet<(usize, String)>,
    /// How a type uses what it asks of outside before the structure that
    /// hands it is read to its end, as the type and the value it writes.
    uses: BTreeMap<(usize, String), Use>,
    /// The values that a type asks of the structures it holds, as the type
    /// of the structure and the value, and the type that asks: each with
    /// the values which that one gives back that need it, as above.
    asked: BTreeMap<(usize, Wanted, usize), BTreeSet<Wanted>>,
    /// The computed instances that a rule works out once and keeps, where
    /// the first to name one does not need it at once: as the type and the
    /// number of the instance in it.
    kept: BTreeSet<(usize, usize)>,
    /// The types that are told when they are read for their values alone,
    /// besides those that read themselves ahead: an element that would be
    /// read again without end, whoever asks for it, and those between, and
    /// those that an instance may find being read (`again`).
    told: BTreeSet<usize>,

    // While a value is handed.
    /// The value being given back, when it is asked of an element read
    /// again alone.
    giving_again: Wanted,
    /// The value being given back.
    giving: Option<Wanted>,
    /// Whether how many elements an array has is only asked to know whether
    /// it has one.
    bounding: bool,
    handing: Option<Handing>,
    /// Whether the value needs what is not known yet.
    hit: bool,

    // What one pass writes.
    /// The slot that takes each value a rule gives back to itself.
    slots: HashMap<(Key, String), usize>,
    /// The rules that read themselves ahead, each with its type.
    owners: Vec<(usize, usize)>,
    /// The values given back that are worked out with where a stream
    /// stands, as the type and the value: nothing for the value of an
    /// instance that is read after the sequence.
    moving: BTreeSet<(usize, Wanted)>,
}

impl Later {
    /// Forgets what one pass wrote.
    pub(super) fn again(&mut self) {
        self.slots.clear();
        self.owners.clear();
        self.moving.clear();
    }
}

impl Lowerer<'_> {
    /// When what is being written has to be known.
    ///
    /// Where the sequence of the rule is read, for what counts there: a
    /// file in which it cannot be read, or in which it is not there, would
    /// not match. That is not so in an instance that is tried and that
    /// nothing names from where it counts, nor in a value handed to a rule
    /// that does not use it where its own sequence is read.
    pub(super) fn when(&self, scope: &Scope) -> When {
        let named = |index: usize| match (scope.ty, index) {
            one if self.later.observed.contains(&one) => When::Now,
            one if self.later.observed_again.contains_key(&one) => When::Again,
            _ => When::Later,
        };
        if let Some(index) = self.worked_out_once(scope) {
            return named(index);
        }
        let after = self.nodes[scope.ty].ty.seq.len();
        let instance = scope.reading.and_then(|place| place.checked_sub(after));
        let written = match instance {
            Some(index) if scope.leaving => named(index),
            Some(_) => When::Now,
            None if self.later.giving_again.is_some() => When::Again,
            None => When::Now,
        };
        // A value is handed from the place that was being written when
        // handing it started: an instance reached for it is another.
        match &self.later.handing {
            Some(handing) if handing.reading == scope.reading => written.max(handing.when),
            _ => written,
        }
    }

    /// The computed instance being worked out that the rule keeps, by its
    /// number in the type: what it needs is needed as soon as anything that
    /// names it does, whichever is the first to.
    fn worked_out_once(&self, scope: &Scope) -> Option<usize> {
        let ty = self.nodes[scope.ty].ty;
        let mut kept = self
            .later
            .kept
            .range((scope.ty, 0)..=(scope.ty, usize::MAX));
        kept.next()?;
        let read = scope.reading.and_then(|at| at.checked_sub(ty.seq.len()));
        let around = scope.expanding.iter().rev();
        let around = around.map_while(|id| ty.instances.iter().position(|one| one.id == *id));
        let mut around = around.take_while(|index| Some(*index) != read);
        around.find(|index| self.later.kept.contains(&(scope.ty, *index)))
    }

    /// Says that the rule being written works a computed instance out once,
    /// for all that name it. Where that is for something needed at once, all
    /// that it needs is.
    pub(super) fn keeps(&mut self, scope: &Scope, index: usize) {
        if !self.now(scope) {
            self.changed |= self.later.kept.insert((scope.ty, index));
        }
    }

    /// Says that an expression names a computed instance, which counts for
    /// one that the rule keeps.
    pub(super) fn names_computed(&mut self, scope: &Scope, index: usize) {
        if self.later.kept.contains(&(scope.ty, index)) {
            self.names_instance(scope, index);
        }
    }

    /// The values given back that what is being written is for, where that
    /// is for an element read again.
    fn wanted_for(&self, scope: &Scope) -> BTreeSet<Wanted> {
        let after = self.nodes[scope.ty].ty.seq.len();
        let instance = scope.reading.map(|place| place.checked_sub(after));
        let known = match (self.worked_out_once(scope), instance) {
            (Some(index), _) => Some(index),
            (None, None) => return BTreeSet::from([self.later.giving_again.clone()]),
            (None, Some(instance)) => instance.filter(|_| scope.leaving),
        };
        let known = known.and_then(|index| self.later.observed_again.get(&(scope.ty, index)));
        known.cloned().unwrap_or_else(|| BTreeSet::from([None]))
    }

    /// Whether what is being written has to be known where the sequence of
    /// the rule is read.
    pub(super) fn now(&self, scope: &Scope) -> bool {
        self.when(scope) == When::Now
    }

    /// Says that the rule being written asks for a value of outside, and
    /// gives the value as it is asked for. Where that counts, the value is
    /// needed when the rule is called. Where it does not, a value that
    /// changes while it is read is asked for as it is in the end.
    pub(super) fn asks(&mut self, scope: &Scope, value: Expr) -> Expr {
        let asked = (scope.ty, value.to_string());
        if is_at_last(&value) {
            self.changed |= self.later.used.insert(asked);
            return value;
        }
        let varies = self.later.varies.contains(&asked);
        let value = match self.when(scope) {
            When::Now => {
                self.used(scope, &asked);
                self.changed |= self.later.eager.insert(asked);
                return value;
            }
            _ if varies => Expr::Member(Box::new(value), IN_THE_END.into()),
            _ => value,
        };
        let asked = (scope.ty, value.to_string());
        if self.when(scope) == When::Again {
            self.used(scope, &asked);
            let wanted = self.wanted_for(scope);
            let known = self.later.eager_again.entry(asked.clone()).or_default();
            let before = known.len();
            known.extend(wanted);
            self.changed |= known.len() > before;
        }
        // An instance is read for good, whatever else names it.
        if scope.reading.is_some() || self.later.giving_again.is_none() {
            self.changed |= self.later.used.insert(asked);
        }
        value
    }

    /// Says how the rule being written uses a value that it asks of outside:
    /// as what it is being worked out for does.
    fn used(&mut self, scope: &Scope, asked: &(usize, String)) {
        let handed = self.handed_for(scope).map(|(_, used)| used.whole);
        let whole = handed.unwrap_or(true) && !self.later.bounding;
        let after = self.after(scope);
        let known = self.later.uses.entry(asked.clone()).or_default();
        let before = (known.after.len(), known.whole);
        known.after.extend(after);
        known.whole |= whole;
        self.changed |= (known.after.len(), known.whole) != before;
    }

    /// The type that is being handed a value, where one is, and how it uses
    /// it.
    fn handed_for(&self, scope: &Scope) -> Option<(usize, Use)> {
        let handing = self.later.handing.as_ref();
        let handing = handing.filter(|handing| handing.reading == scope.reading)?;
        let used = self.later.uses.get(&handing.to).cloned();
        Some((handing.to.0, used.unwrap_or_default()))
    }

    /// The values which the rule being written gives back that need what is
    /// being worked out, and nothing for an instance that is read after the
    /// sequence. None for what is of use where the sequence is read.
    fn after(&self, scope: &Scope) -> BTreeSet<Wanted> {
        let read = self.nodes[scope.ty].ty.seq.len();
        let instance = scope.reading.is_some_and(|place| place >= read) && scope.read >= read;
        let mut after = BTreeSet::from_iter(instance.then_some(None));
        after.extend(self.later.giving.clone());
        // What a structure needs for a value is for what the value is for.
        if let Some((ty, used)) = self.handed_for(scope) {
            for value in used.after {
                match value {
                    None => after.extend([None]),
                    value => {
                        let asked = self.later.asked.get(&(ty, value, scope.ty));
                        after.extend(asked.into_iter().flatten().cloned());
                    }
                }
            }
        }
        after
    }

    /// Whether what is being handed is of use once the structure that takes
    /// it is read, for more than to know that an element is there.
    pub(super) fn is_for_after(&self, scope: &Scope) -> bool {
        let handed = self.handed_for(scope);
        handed.is_some_and(|(ty, used)| {
            let asked = |value: &Wanted| {
                let asked = (ty, value.clone(), scope.ty);
                value.is_none() || self.later.asked.contains_key(&asked)
            };
            used.whole && !self.later.bounding && used.after.iter().any(asked)
        })
    }

    /// Refuses what an array is so far, where it is handed to one of its
    /// elements for a value that Kaitai works out when something asks for
    /// it: there may be more elements by then. An element that is asked for
    /// by its place is the same then, if it is there.
    pub(super) fn is_so_far(&mut self, scope: &Scope) {
        if self.is_for_after(scope) {
            self.refuse(scope, SO_FAR);
        }
    }

    /// Says that what is being worked out depends on where a stream stands,
    /// for the values that need it.
    pub(super) fn stands_there(&mut self, scope: &Scope) {
        let own = self.after(scope);
        let own = own.into_iter().map(|value| (scope.ty, value));
        let handed = self.handed_for(scope).into_iter();
        let handed = handed.flat_map(|(ty, used)| used.after.into_iter().map(move |one| (ty, one)));
        let moving: Vec<_> = own.chain(handed).collect();
        self.later.moving.extend(moving);
    }

    /// The values given back that depend on where a stream stands when they
    /// are worked out, as the type and the value: those that need such a
    /// value of a structure they hold among them.
    fn moving(&self) -> BTreeSet<(usize, Wanted)> {
        let mut moving = self.later.moving.clone();
        let mut todo: Vec<_> = moving.iter().cloned().collect();
        while let Some(one) = todo.pop() {
            for ((ty, value, by), needed_by) in &self.later.asked {
                if (*ty, value) == (one.0, &one.1) || (*ty == one.0 && one.1.is_none()) {
                    let new = needed_by.iter().map(|value| (*by, value.clone()));
                    todo.extend(new.filter(|new| moving.insert(new.clone())));
                }
            }
        }
        moving
    }

    /// Whether one of these values that a type gives back depends on where a
    /// stream stands when it is worked out.
    pub(super) fn any_moves<'e>(&self, values: impl Iterator<Item = &'e (usize, Expr)>) -> bool {
        let moving = self.moving();
        let mut values = values;
        values.any(|(ty, value)| {
            moving.contains(&(*ty, wanted(value))) || moving.contains(&(*ty, None))
        })
    }

    /// What `ask` asks of how many elements an array has, only to know
    /// whether it has one.
    pub(super) fn bounding<T>(
        &mut self,
        scope: &mut Scope,
        ask: impl FnOnce(&mut Self, &mut Scope) -> T,
    ) -> T {
        let around = std::mem::replace(&mut self.later.bounding, true);
        let asked = ask(self, scope);
        self.later.bounding = around;
        asked
    }

    /// Says that an expression names an instance. Where that counts, so
    /// does all that the instance asks for.
    pub(super) fn names_instance(&mut self, scope: &Scope, index: usize) {
        let named = (scope.ty, index);
        match self.when(scope) {
            When::Now => self.changed |= self.later.observed.insert(named),
            When::Again => {
                let wanted = self.wanted_for(scope);
                let known = self.later.observed_again.entry(named).or_default();
                let before = known.len();
                known.extend(wanted);
                self.changed |= known.len() > before;
            }
            When::Later => {}
        }
    }

    /// Has a type give a value back where it is read for good. Asking is
    /// what makes it do so, the next time everything is written.
    pub(super) fn gives_back(&mut self, scope: &Scope, ty: usize, value: &Expr) {
        self.gives_again(scope, ty, value);
        self.changed |= self.later.given.insert((ty, value.to_string()));
    }

    /// The same for a value that is asked of an element read again.
    pub(super) fn gives_again(&mut self, scope: &Scope, ty: usize, value: &Expr) {
        let after = self.after(scope);
        let asked = self.later.asked.entry((ty, wanted(value), scope.ty));
        let known = asked.or_default();
        let before = known.len();
        known.extend(after);
        self.changed |= known.len() > before;
        let gives = self.gives.entry(ty).or_default();
        if !gives.contains(value) {
            gives.push(value.clone());
            self.changed = true;
        }
    }

    /// A value that the rule being written gives back, worked out where the
    /// rule ends.
    pub(super) fn giving(&mut self, scope: &mut Scope, value: &Expr) -> Num {
        if let Some(told) = self.tells_back(scope, value) {
            return told;
        }
        let ty = scope.ty;
        let for_good = self.later.given.contains(&(ty, value.to_string()));
        self.later.giving_again = wanted(value).filter(|_| !for_good);
        self.later.giving = Some(wanted(value));
        let worked_out = self.given_back(scope, ty, value);
        self.later.giving = None;
        self.later.giving_again = None;
        worked_out
    }

    /// Starts handing a type a value it asks for, and says how values
    /// were handed until then, for [`Lowerer::handed_on`].
    pub(super) fn handing(&mut self, scope: &Scope, callee: usize, need: &Expr) -> Option<Handing> {
        let to = (callee, need.to_string());
        let taken = match () {
            () if self.later.eager.contains(&to) => When::Now,
            // This is where the element is read again.
            () if scope.home.is_some() => When::Now,
            () if self.later.eager_again.contains_key(&to) => When::Again,
            () => When::Later,
        };
        let when = self.when(scope).max(taken);
        let reading = scope.reading;
        self.later.handing.replace(Handing { reading, when, to })
    }

    /// Whether what is being worked out is handed to a type that asks for it
    /// later than where its sequence is read.
    pub(super) fn is_handed_for_later(&self, scope: &Scope) -> bool {
        let handing = self.later.handing.as_ref();
        let handing = handing.filter(|handing| handing.reading == scope.reading);
        handing.is_some_and(|Handing { to, .. }| {
            !(self.later.eager.contains(to) || self.later.eager_again.contains_key(to))
        })
    }

    pub(super) fn handed_on(&mut self, before: Option<Handing>) {
        self.later.handing = before;
    }

    /// For what the array being read is so far: whether it is handed to
    /// a rule that asks for it later, which wants what it is in the end.
    /// A rule that is handed it as it is so far is one for which the
    /// value changes.
    pub(super) fn in_the_end(&mut self, scope: &Scope) -> bool {
        let later = self.for_later(scope);
        if let (false, Some(handing)) = (later, &self.later.handing)
            && handing.reading == scope.reading
            && self.later.varies.insert(handing.to.clone())
        {
            self.changed = true;
        }
        later
    }

    /// A value as the rule being written works it out: one that is asked
    /// for as it is in the end is written as any other.
    pub(super) fn written<'e>(&self, value: &'e Expr) -> &'e Expr {
        match value {
            Expr::Member(written, name) if name == IN_THE_END => written,
            _ => value,
        }
    }

    /// Whether what is being worked out is a value handed to a rule that
    /// asks for it later. An element that is read again is read as it
    /// was.
    pub(super) fn for_later(&self, scope: &Scope) -> bool {
        let again = scope.home.is_some() || scope.again.is_some();
        scope.doubt.is_some() && !again && !self.now(scope)
    }

    /// For a value that is not known yet where it is worked out: whether
    /// it is handed to a rule that asks for it later. The value then
    /// stands for nothing: the rule being written reads itself ahead for
    /// it.
    pub(super) fn later(&mut self, scope: &Scope) -> Option<Num> {
        self.for_later(scope).then(|| {
            self.later.hit = true;
            num(0)
        })
    }

    /// What is named before it is read: it is asked for later, or it is no
    /// match where that is reached, as Kaitai stops there. It is refused
    /// where a file that matches has to reach it, and where something else
    /// than the field being written may ask for the same value later.
    pub(super) fn not_yet(&mut self, scope: &mut Scope) -> Num {
        if let Some(later) = self.later(scope) {
            return later;
        }
        let own = scope.home.is_none() && scope.again.is_none() && scope.reading.is_none();
        if own && scope.perhaps && scope.doubt.is_none() && !scope.tried {
            scope.demand(num(0), Vec::new());
            return num(0);
        }
        self.bad(scope, NOT_YET)
    }

    /// Starts working out a value that may not be known yet, and says
    /// whether the one around it is, for [`Lowerer::found_late`].
    pub(super) fn looking(&mut self) -> bool {
        std::mem::replace(&mut self.later.hit, false)
    }

    /// A value that is handed, worked out where it is handed. One that
    /// would read an instance that cannot be read yet is not worked out
    /// for a rule that asks for it later: what reads an instance is
    /// written once, and stays.
    pub(super) fn worked_out(&mut self, scope: &mut Scope, value: &Expr) -> Num {
        let waits = self.waits(scope, value, false, &Cell::new(WAITS));
        match waits.then(|| self.later(scope)).flatten() {
            Some(later) => later,
            None => self.num(scope, value),
        }
    }

    /// Whether working out a value where the rule being written stands
    /// would read an instance that cannot be read yet: one that is being
    /// read, or that is read with a field that is not read yet, with the
    /// array being read, or with another such instance. So does one that
    /// depends on where the stream is, and that nothing asked for yet.
    ///
    /// It looks at how the value is written, and at `left` instances at
    /// most, each as many times as it is named: past that it says that
    /// the value waits. A rule that needs the value at once works it out
    /// whatever is said here, and one that asks for it later is handed it
    /// by a run ahead, which costs more and gives the same. `inside` says
    /// that what is looked at is written in an instance.
    fn waits(&self, scope: &Scope, value: &Expr, inside: bool, left: &Cell<usize>) -> bool {
        if let Some(here) = self.held_here(scope.ty, value) {
            return self.waits(scope, &here, inside, left);
        }
        let waits = |value: &Expr| self.waits(scope, value, inside, left);
        let any = |values: &[Expr]| values.iter().any(waits);
        match value {
            Expr::Name(name) => self.waits_for(scope, name, inside, left),
            // The first structure names itself so.
            Expr::Member(base, name) if self.is_itself(scope.ty, base) => {
                self.waits_for(scope, name, inside, left)
            }
            // A number that the description says.
            Expr::Member(_, name) if name == "_sizeof" => false,
            Expr::Member(base, _) | Expr::Cast(base, _) | Expr::Unary(_, base) => waits(base),
            Expr::Index(a, b) | Expr::Binary(_, a, b) => waits(a) || waits(b),
            Expr::Ternary(a, b, c) => waits(a) || waits(b) || waits(c),
            Expr::Call(base, _, args) => waits(base) || any(args),
            Expr::Array(items) | Expr::Interp(items) => any(items),
            Expr::Int(_)
            | Expr::Float(_)
            | Expr::Str(_)
            | Expr::Bool(_)
            | Expr::EnumLit { .. }
            | Expr::SizeOf { .. } => false,
        }
    }

    /// The same for a name of the type being written.
    fn waits_for(&self, scope: &Scope, name: &str, inside: bool, left: &Cell<usize>) -> bool {
        let ty = self.nodes[scope.ty].ty;
        if name.starts_with('_') || ty.params.iter().any(|param| param.id == name) {
            return false;
        }
        if let Some(field) = ty
            .seq
            .iter()
            .position(|attr| attr.id.as_deref() == Some(name))
        {
            // A field does not make the value wait by itself: where it is
            // not read yet, working the value out says so.
            let read_now = scope.reading.is_none() && scope.index.is_some();
            return inside && (field >= scope.read || (read_now && field == scope.read));
        }
        let Some(index) = ty.instances.iter().position(|one| one.id == name) else {
            return false;
        };
        match left.get().checked_sub(1) {
            Some(fewer) => left.set(fewer),
            None => return true,
        }
        // One that depends on where the stream is when it is first asked
        // for: that is the end, when nothing asked for it before.
        let known = scope.done.contains(&index);
        if !known && self.still_wanders(scope.ty, index, &scope.done) {
            return true;
        }
        let deeper = |value: &Expr| self.waits(scope, value, true, left);
        match &ty.instances[index].body {
            InstanceBody::Value { value, cond, .. } => {
                deeper(value) || cond.as_ref().is_some_and(deeper)
            }
            InstanceBody::Read { .. } if scope.done.contains(&index) => false,
            InstanceBody::Read { .. } if scope.expanding.iter().any(|id| id == name) => true,
            InstanceBody::Read { pos, io, attr } => {
                let mut with: Vec<&Expr> = pos.iter().chain(io).chain(&attr.cond).collect();
                with.extend(attr.joined.iter().map(|joined| &joined.of));
                if let Some(Extent::Sized {
                    size: Size::Bytes(size),
                    ..
                }) = &attr.extent
                {
                    with.push(size);
                }
                if let Some(Repeat::Times(by) | Repeat::Until(by)) = &attr.repeat {
                    with.push(by);
                }
                match &attr.what {
                    What::User { args, .. } => with.extend(args),
                    What::Switch(choice) => with.push(&choice.on),
                    _ => {}
                }
                with.into_iter().any(deeper)
            }
        }
    }

    /// Whether the value just worked out is not known yet.
    pub(super) fn found_late(&mut self, around: bool) -> bool {
        std::mem::replace(&mut self.later.hit, around)
    }

    /// A value that the rule being written knows only at its end, and
    /// whether it is there: the run ahead gives both back. They are not
    /// there in that run itself.
    pub(super) fn ahead_of_itself(&mut self, scope: &mut Scope, value: &Expr) -> (Num, Num) {
        let ty = scope.key.0;
        if let Some(construct) = self.not_read_ahead_for(ty, value) {
            return (self.bad(scope, construct), num(1));
        }
        // It is as nothing asked for it before the end, and not as it is for
        // who does from elsewhere.
        let bytes = scope.wanders.is_from_bytes() && self.may_wander(value);
        if bytes || self.has_gone_on_above(scope, value) {
            return (self.bad(scope, ELSEWHERE), num(1));
        }
        let alone = self.need(scope, Expr::Name(FOR_VALUES.into()));
        let known = self.late_slot(scope, value);
        // The run ahead works the value out as this rule asks for it: it
        // is told the constants that the value is compared with here.
        self.hand_on(scope, ty, value);
        let mut sure = alone.is(FOR_GOOD);
        if self.doubtful.contains(&(ty, value.to_string())) {
            sure = sure & slot(self.late_slot(scope, &there(value.clone())));
        }
        (slot(known), sure)
    }

    /// The slot of a value that the rule gives back to itself. Asking is
    /// what makes the rule give it, the next time everything is written.
    fn late_slot(&mut self, scope: &mut Scope, value: &Expr) -> usize {
        self.gives_back(scope, scope.key.0, value);
        let at = (scope.key, value.to_string());
        match self.later.slots.get(&at) {
            Some(&kept) => kept,
            None => {
                let kept = scope.take();
                self.later.slots.insert(at, kept);
                kept
            }
        }
    }

    /// The slot that tells a rule that it is read for its values alone,
    /// when it is told.
    fn told_slot(&self, key: Key) -> Option<usize> {
        let params = self.nodes[key.0].ty.params.len();
        let told = self.needs.get(&key)?.iter().position(is_told)?;
        Some(params + told)
    }

    /// What a rule hands to one that is told whether it is read for its
    /// values alone: that it is where the rule reads an element again, or
    /// is itself read for its values, so that nothing is read ahead twice.
    /// Of what is inside an element read again only what the element keeps
    /// is of use, as it is when it is read ahead.
    pub(super) fn for_values(&self, scope: &Scope) -> Num {
        match (&scope.home, self.told_slot(scope.key)) {
            (Some(_), _) => num(AGAIN),
            (None, Some(told)) => handed_on(told),
            (None, None) => num(FOR_GOOD),
        }
    }

    /// Whether a rule uses a value it asks for where its sequence is read.
    pub(super) fn uses_now(&self, callee: usize, need: &Expr) -> bool {
        self.later.eager.contains(&(callee, need.to_string()))
    }

    /// Whether the rule of an element that is read again uses a value it
    /// asks for: there, or for what is wanted of the element. What it asks
    /// for otherwise, it is not handed.
    pub(super) fn uses_again(&self, scope: &Scope, callee: usize, need: &Expr) -> bool {
        let asked = (callee, need.to_string());
        if self.later.eager.contains(&asked) {
            return true;
        }
        let Some(uses) = self.later.eager_again.get(&asked) else {
            return false;
        };
        let members = scope.again.iter().flat_map(|again| &again.members);
        let mut members = members.filter(|((ty, _), _)| *ty == callee);
        uses.contains(&None) || members.any(|((_, value), _)| uses.contains(&wanted(value)))
    }

    /// Whether a rule that is read for good uses a value it asks for.
    pub(super) fn uses_for_good(&self, callee: usize, need: &Expr) -> bool {
        let asked = (callee, need.to_string());
        self.later.eager.contains(&asked) || self.later.used.contains(&asked)
    }

    /// The slot that says that a value is of no use where it is handed, when
    /// one does: the rule that hands it is told when it is read for its
    /// values alone, and the rule that takes it uses it only where it is
    /// read for good.
    pub(super) fn idle(&self, scope: &Scope, callee: usize, need: &Expr) -> Option<usize> {
        let alone = self.told_slot(scope.key).filter(|_| scope.home.is_none())?;
        (!is_told(need) && !self.uses_now(callee, need)).then_some(alone)
    }

    /// What the first type is handed for each value it asks for: where
    /// its stream starts, and that it is read for good.
    pub(super) fn first_handed(&self, key: Key) -> Vec<Num> {
        let handed = |need: &Expr| match is_told(need) {
            true => num(FOR_GOOD),
            false => Num::Pos,
        };
        let needs = self.needs.get(&key);
        needs.map_or(Vec::new(), |needs| needs.iter().map(handed).collect())
    }

    /// What tries the instance being written, in a rule that may be read
    /// for its values alone: nothing then, when nothing that counts names
    /// the instance, and nothing ahead when it is named for an element read
    /// again alone. `flag` is the slot that says whether it was read.
    pub(super) fn tried(&mut self, scope: &mut Scope, flag: Option<usize>, tried: Op) -> Op {
        let told = self.later.told.contains(&scope.key.0) || self.told_slot(scope.key).is_some();
        let when = self.when(scope);
        if !told || when == When::Now || scope.ty != scope.key.0 {
            return tried;
        }
        // Asked for in this pass: everything is written again.
        let Num::Slot(alone) = self.need(scope, Expr::Name(FOR_VALUES.into())) else {
            return tried;
        };
        let unread = flag.map(|flag| set(flag, 0)).into_iter().collect();
        let unread = Op::Seq(unread);
        match when {
            When::Again => switch_or(slot(alone), [case(AHEAD, unread)], tried),
            _ => switch_or(slot(alone), [case(FOR_GOOD, tried)], unread),
        }
    }

    /// The body of a rule, after the run ahead that gives the rule what it
    /// hands before it has read it. `params` is how many values the rule
    /// is given.
    pub(super) fn ahead_first(&mut self, scope: &mut Scope, params: usize, body: Op) -> Op {
        let key = scope.key;
        // A type that is told hands it on, whatever else it does with it.
        if self.later.told.contains(&key.0) {
            self.need(scope, Expr::Name(FOR_VALUES.into()));
        }
        let gives = self.gives.get(&key.0).cloned().unwrap_or_default();
        let kept = |give: &Expr| self.later.slots.get(&(key, give.to_string())).copied();
        let into: Vec<Option<usize>> = gives.iter().map(kept).collect();
        if into.iter().all(Option::is_none) {
            return body;
        }
        // Asked for in this pass: everything is written again.
        let Some(alone) = self.told_slot(key).filter(|alone| *alone < params) else {
            return body;
        };
        let given = |at: usize| match at == alone {
            true => num(AHEAD),
            false => slot(at),
        };
        let args: Vec<Num> = (0..params).map(given).collect();
        let rule = self.index[&key];
        self.later.owners.push((rule, key.0));
        let first = ahead(call_into(rule, args, into));
        Op::Seq(vec![
            switch_or(slot(alone), [case(FOR_GOOD, first)], nothing()),
            body,
        ])
    }

    /// Refuses a type that would read itself ahead while it is read ahead:
    /// how many times it would read all it reads would then double with each
    /// level at which it is inside itself.
    pub(super) fn refuse_ahead_inside(&mut self) {
        let told = self.told_slots();
        for (owner, ty) in std::mem::take(&mut self.later.owners) {
            if self
                .reached_ahead(owner, &told)
                .contains(&(owner, FOR_GOOD))
            {
                let at = self.nodes[ty].path.clone();
                self.refused.insert(unsupported(&at, LATER_INSIDE));
            }
        }
    }

    /// Has the rules between one that reads itself ahead and itself told
    /// when they are read for their values alone, the next time everything
    /// is written: it is then told so by them, and reads nothing ahead.
    pub(super) fn tell_ahead(&mut self) {
        let told = self.told_slots();
        let mut between = BTreeSet::new();
        for (owner, _) in &self.later.owners {
            let reached = self.reached_ahead(*owner, &told);
            if reached.contains(&(*owner, FOR_GOOD)) {
                let whole = reached.iter().filter(|(_, read_for)| *read_for == FOR_GOOD);
                let whole = whole.map(|(rule, _)| *rule);
                between.extend(whole.filter(|rule| self.reached(*rule, &told).contains(owner)));
            }
        }
        self.tell_rules(&between);
    }

    /// The rules that a rule calls when it is read ahead, and those that they
    /// do, each with what it is read for.
    fn reached_ahead(&self, rule: usize, told: &[Option<usize>]) -> BTreeSet<(usize, i64)> {
        let start = (rule, AHEAD);
        self.all_called(start, told)
    }

    /// The rules that a rule calls when it is read for good, itself, and
    /// those that they call, whatever for.
    fn reached(&self, rule: usize, told: &[Option<usize>]) -> BTreeSet<usize> {
        let (mut seen, mut todo) = (BTreeSet::from([rule]), vec![rule]);
        while let Some(rule) = todo.pop() {
            let new = self.calls(rule, FOR_GOOD, told);
            let new = new.into_iter().map(|call| call.rule);
            todo.extend(new.filter(|called| seen.insert(*called)));
        }
        seen
    }

    /// A rule with what it is read for, and all that are called then.
    fn all_called(&self, start: (usize, i64), told: &[Option<usize>]) -> BTreeSet<(usize, i64)> {
        let (mut seen, mut todo) = (BTreeSet::from([start]), vec![start]);
        while let Some((rule, read_for)) = todo.pop() {
            let new = self.calls(rule, read_for, told);
            let new = new.into_iter().map(|call| (call.rule, call.read_for));
            todo.extend(new.filter(|called| seen.insert(*called)));
        }
        seen
    }

    /// Has the types of these rules told when they are read for their values
    /// alone.
    fn tell_rules(&mut self, rules: &BTreeSet<usize>) {
        let types = self.index.iter().filter(|(_, rule)| rules.contains(rule));
        let types: Vec<usize> = types.map(|(key, _)| key.0).collect();
        for ty in types {
            self.tell(ty);
        }
    }

    /// For each rule, the slot that tells it that it is read for its
    /// values alone, when it is told.
    pub(super) fn told_slots(&self) -> Vec<Option<usize>> {
        let mut told = vec![None; self.rules.len()];
        for (key, rule) in &self.index {
            told[*rule] = self.told_slot(*key);
        }
        told
    }

    /// The rules that a rule calls when it is read for this: for good, ahead
    /// or again.
    fn calls(&self, rule: usize, read_for: i64, told: &[Option<usize>]) -> Vec<Call> {
        let mut found = Vec::new();
        if let Some(written) = &self.rules[rule] {
            let told_at = told[rule].map(|slot| (slot, read_for));
            calls(&written.body, told_at, told, &mut found);
        }
        found
    }

    /// The elements read again by a rule that reading them reads.
    ///
    /// A rule that is read for its values alone reads less, and so calls
    /// less: what is followed is each rule with what it is read for. The
    /// rules of a plan are that many three times at most, which is where
    /// this ends.
    pub(super) fn endless(&self) -> Vec<ReadAgain> {
        let told = self.told_slots();
        let mut endless = Vec::new();
        for one in &self.again {
            let ReadAgain {
                reader, element, ..
            } = one;
            let read_for = told[*element].map_or(FOR_GOOD, |_| AGAIN);
            let seen = self.all_called((*element, read_for), &told);
            // Read for its values alone, it may leave the element unread.
            let again = |call: &Call| call.rule == *element && call.again;
            let still = |read_for: &i64| {
                let reader = (*reader, *read_for);
                seen.contains(&reader) && self.calls(reader.0, reader.1, &told).iter().any(again)
            };
            if [FOR_GOOD, AHEAD, AGAIN].iter().any(still) {
                endless.push(one.clone());
            }
        }
        endless
    }

    /// Has the rules between an element that is read again without end
    /// and whoever asks for it told when they are read for their values
    /// alone, the next time everything is written.
    pub(super) fn tell_between(&mut self) {
        let told = self.told_slots();
        let reached = |from: usize| self.reached(from, &told);
        let mut between = BTreeSet::new();
        for again in self.endless() {
            let ReadAgain {
                reader, element, ..
            } = again;
            let after = reached(element);
            between.extend(
                after
                    .into_iter()
                    .filter(|rule| reached(*rule).contains(&reader)),
            );
        }
        self.tell_rules(&between);
    }

    /// Has a type told when it is read for its values alone, the next time
    /// everything is written.
    pub(super) fn tell(&mut self, ty: usize) {
        self.changed |= self.later.told.insert(ty);
    }
}

/// A call that a rule makes.
struct Call {
    rule: usize,
    /// What the rule is called to be read for.
    read_for: i64,
    /// Whether it is called to be read for its values alone whatever the
    /// rule that calls it is read for: an element that is read again, or the
    /// run ahead. A rule that is not told cannot say, and is taken to be.
    again: bool,
}

pub(super) fn is_told(need: &Expr) -> bool {
    matches!(need, Expr::Name(name) if name == FOR_VALUES)
}

/// Adds the calls that an operation makes. `own` is the slot that tells its
/// rule what it is read for, and what that is: what runs only where it is
/// something else is passed over. `told` is the same slot for each rule.
fn calls(op: &Op, own: Option<(usize, i64)>, told: &[Option<usize>], found: &mut Vec<Call>) {
    let mut inside = |op: &Op| calls(op, own, told, found);
    match op {
        Op::Switch { on, cases, default } => {
            let known = own.filter(|(slot, _)| *on == Num::Slot(*slot));
            let run = |case: &&Case| known.is_none_or(|(_, is)| (case.lo..=case.hi).contains(&is));
            let mut chosen = cases.iter().filter(run).peekable();
            if known.is_none() || chosen.peek().is_none() {
                default.iter().for_each(|body| inside(body));
            }
            chosen.for_each(|case| inside(&case.body));
        }
        Op::Call { rule, args, .. } => {
            let handed = told[*rule].and_then(|at| args.get(at));
            let (read_for, again) = match (handed, own) {
                // It is not told: it is read whole, and may be an element
                // read again.
                (None, _) => (FOR_GOOD, true),
                (Some(Num::Const(said)), _) => (*said, *said != FOR_GOOD),
                // Its own, handed on.
                (Some(said), Some((slot, is))) if *said == handed_on(slot) => {
                    (if is == FOR_GOOD { FOR_GOOD } else { AHEAD }, false)
                }
                (Some(_), _) => (FOR_GOOD, true),
            };
            let rule = *rule;
            found.push(Call {
                rule,
                read_for,
                again,
            });
        }
        _ => op.parts().for_each(inside),
    }
}

/// What a rule that this slot tells what it is read for hands to one it
/// calls: that it is read for its values alone, whichever way, is that the
/// other is read ahead.
fn handed_on(told: usize) -> Num {
    slot(told).is_not(FOR_GOOD)
}
