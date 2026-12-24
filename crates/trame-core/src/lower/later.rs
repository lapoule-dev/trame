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
//!   end.
//!
//! An instance is of the first kind as soon as anything that counts where
//! sequences are read names it: a field, a value that the rule gives
//! back, an instance that is itself of the first kind. What it is handed
//! on to counts as the rule that takes it uses it.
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
//! are read asks for none of it. Whether a run is the one ahead is one
//! more value the rule is handed. A rule that is read ahead, or read
//! again for an element, reads nothing ahead itself: what it would learn
//! is used by nothing that such a run keeps.
//!
//! A rule that reads itself ahead reads twice all it reads. A type that
//! does so and may be inside itself is refused: how many times it would
//! read would then depend on the file.
//!
//! An element of an array is read again from its bytes by the rule that
//! asks for it. Where that rule is the one of the element, or one that
//! the element calls, reading it again would read again the one it asks
//! for, and so on to the end of the array. Reading again, as reading
//! ahead, is for the values a rule gives back, and those are of the first
//! kind: so a rule that is told it is read for its values alone leaves
//! the instances of the second kind unread, the ones that ask for another
//! element among them. The types between the element and whoever asks for
//! it are told so, each by one more value. An element that would still be
//! read again without end stays refused: it is asked for where sequences
//! are read.

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};

use crate::expr::Expr;
use crate::model::{Extent, InstanceBody, Repeat, Size, What};
use crate::plan::build::{ahead, call_into, case, num, set, slot, switch_or};
use crate::plan::{Case, Num, Op};

use super::fields::nothing;
use super::paths::there;
use super::refusals::LATER_INSIDE;
use super::scope::Scope;
use super::{Key, Lowerer, unsupported};

/// What a rule is handed to know that it is read for the values it gives
/// back alone, ahead or again: 0 where it is read for good.
pub(super) const FOR_VALUES: &str = "whether it is read for its values alone";

/// The member of a value that says that it is asked for as it is once the
/// structure that hands it is read to its end. No description can write
/// it.
pub(super) const IN_THE_END: &str = "what it is in the end";

/// How many instances a handed value is written with are looked at, to
/// know whether the value can be worked out yet.
const WAITS: usize = 16;

/// A value being handed.
pub(super) struct Handing {
    /// What was being written when handing it started.
    reading: Option<usize>,
    /// Whether whoever takes the value uses it where its sequence is read.
    eagerly: bool,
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
    /// What a type asks for where its sequence is read and is handed as it
    /// is so far, by a structure that is still reading it: as the type and
    /// the value it writes.
    varies: BTreeSet<(usize, String)>,
    /// The types that are told when they are read for their values alone,
    /// besides those that read themselves ahead: an element that would be
    /// read again without end, whoever asks for it, and those between, and
    /// those that an instance may find being read (`again`).
    told: BTreeSet<usize>,

    // While a value is handed.
    handing: Option<Handing>,
    /// Whether the value needs what is not known yet.
    hit: bool,

    // What one pass writes.
    /// The slot that takes each value a rule gives back to itself.
    slots: HashMap<(Key, String), usize>,
    /// The rules that read themselves ahead, each with its type.
    owners: Vec<(usize, usize)>,
}

impl Later {
    /// Forgets what one pass wrote.
    pub(super) fn again(&mut self) {
        self.slots.clear();
        self.owners.clear();
    }
}

impl Lowerer<'_> {
    /// Whether what is being written counts where the sequence of the
    /// rule is read: a file in which it cannot be read, or in which it is
    /// not there, would not match.
    ///
    /// It does not in an instance that is tried and that nothing names
    /// from where it counts, nor in a value handed to a rule that does
    /// not use it where its own sequence is read.
    fn now(&self, scope: &Scope) -> bool {
        let after = self.nodes[scope.ty].ty.seq.len();
        let instance = scope.reading.and_then(|place| place.checked_sub(after));
        let counts = match instance {
            Some(index) => !scope.leaving || self.later.observed.contains(&(scope.ty, index)),
            None => true,
        };
        // A value is handed from the place that was being written when
        // handing it started: an instance reached for it is another.
        let handed = match &self.later.handing {
            Some(handing) if handing.reading == scope.reading => handing.eagerly,
            _ => true,
        };
        counts && handed
    }

    /// Says that the rule being written asks for a value of outside, and
    /// gives the value as it is asked for. Where that counts, the value is
    /// needed when the rule is called. Where it does not, a value that
    /// changes while it is read is asked for as it is in the end.
    pub(super) fn asks(&mut self, scope: &Scope, value: Expr) -> Expr {
        let asked = (scope.ty, value.to_string());
        if self.now(scope) {
            self.changed |= self.later.eager.insert(asked);
            return value;
        }
        match self.later.varies.contains(&asked) {
            true => Expr::Member(Box::new(value), IN_THE_END.into()),
            false => value,
        }
    }

    /// Says that an expression names an instance. Where that counts, so
    /// does all that the instance asks for.
    pub(super) fn names_instance(&mut self, scope: &Scope, index: usize) {
        if self.now(scope) && self.later.observed.insert((scope.ty, index)) {
            self.changed = true;
        }
    }

    /// Starts handing a type a value it asks for, and says how values
    /// were handed until then, for [`Lowerer::handed_on`].
    pub(super) fn handing(&mut self, scope: &Scope, callee: usize, need: &Expr) -> Option<Handing> {
        let to = (callee, need.to_string());
        let eagerly = self.now(scope) && self.later.eager.contains(&to);
        let reading = scope.reading;
        self.later.handing.replace(Handing {
            reading,
            eagerly,
            to,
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
    fn for_later(&self, scope: &Scope) -> bool {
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
    /// array being read, or with another such instance.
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
        let deeper = |value: &Expr| self.waits(scope, value, true, left);
        match &ty.instances[index].body {
            InstanceBody::Value { value, cond, .. } => {
                deeper(value) || cond.as_ref().is_some_and(deeper)
            }
            InstanceBody::Read { .. } if scope.done.contains(&index) => false,
            InstanceBody::Read { .. } if scope.expanding.iter().any(|id| id == name) => true,
            InstanceBody::Read { pos, io, attr } => {
                let mut with: Vec<&Expr> = pos.iter().chain(io).chain(&attr.cond).collect();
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
        let alone = self.need(scope, Expr::Name(FOR_VALUES.into()));
        let known = self.late_slot(scope, value);
        // The run ahead works the value out as this rule asks for it: it
        // is told the constants that the value is compared with here.
        self.hand_on(scope, ty, value);
        let mut sure = alone.is(0);
        if self.doubtful.contains(&(ty, value.to_string())) {
            sure = sure & slot(self.late_slot(scope, &there(value.clone())));
        }
        (slot(known), sure)
    }

    /// The slot of a value that the rule gives back to itself. Asking is
    /// what makes the rule give it, the next time everything is written.
    fn late_slot(&mut self, scope: &mut Scope, value: &Expr) -> usize {
        let gives = self.gives.entry(scope.key.0).or_default();
        if !gives.contains(value) {
            gives.push(value.clone());
            self.changed = true;
        }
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
    /// is itself read that way, so that nothing is read ahead twice.
    pub(super) fn for_values(&self, scope: &Scope) -> Num {
        match scope.home {
            Some(_) => num(1),
            None => self.told_slot(scope.key).map_or(num(0), slot),
        }
    }

    /// Whether a rule uses a value it asks for where that counts. An
    /// element that is read again is read for what it gives back, which
    /// counts: what it asks for otherwise, it is not handed.
    pub(super) fn uses_now(&self, callee: usize, need: &Expr) -> bool {
        self.later.eager.contains(&(callee, need.to_string()))
    }

    /// What the first type is handed for each value it asks for: where
    /// its stream starts, and that it is read for good.
    pub(super) fn first_handed(&self, key: Key) -> Vec<Num> {
        let handed = |need: &Expr| match is_told(need) {
            true => num(0),
            false => Num::Pos,
        };
        let needs = self.needs.get(&key);
        needs.map_or(Vec::new(), |needs| needs.iter().map(handed).collect())
    }

    /// What tries the instance being written, in a rule that may be read
    /// for its values alone: nothing then, when nothing that counts names
    /// the instance. `flag` is the slot that says whether it was read.
    pub(super) fn tried(&mut self, scope: &mut Scope, flag: Option<usize>, tried: Op) -> Op {
        let told = self.later.told.contains(&scope.key.0) || self.told_slot(scope.key).is_some();
        if !told || self.now(scope) || scope.ty != scope.key.0 {
            return tried;
        }
        match self.need(scope, Expr::Name(FOR_VALUES.into())) {
            Num::Slot(alone) => {
                let unread = flag.map(|flag| set(flag, 0)).into_iter().collect();
                switch_or(slot(alone), [case(0, tried)], Op::Seq(unread))
            }
            // Asked for in this pass: everything is written again.
            _ => tried,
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
            true => num(1),
            false => slot(at),
        };
        let args: Vec<Num> = (0..params).map(given).collect();
        let rule = self.index[&key];
        self.later.owners.push((rule, key.0));
        let first = ahead(call_into(rule, args, into));
        Op::Seq(vec![
            switch_or(slot(alone), [case(0, first)], nothing()),
            body,
        ])
    }

    /// Refuses a type that reads itself ahead and may be inside itself.
    pub(super) fn refuse_ahead_inside(&mut self) {
        let told = self.told_slots();
        let owners = std::mem::take(&mut self.later.owners);
        for (owner, ty) in owners {
            let (mut seen, mut todo) = (BTreeSet::new(), vec![owner]);
            let mut inside = false;
            while let Some(rule) = todo.pop() {
                let found = self.calls(rule, false, &told);
                // The run ahead is the one call of itself that is counted.
                let own = usize::from(rule == owner);
                let itself = |call: &&Call| call.rule == owner;
                inside |= found.iter().filter(itself).count() > own;
                let new = found.into_iter().map(|call| call.rule);
                todo.extend(new.filter(|called| seen.insert(*called)));
            }
            if inside {
                let at = self.nodes[ty].path.clone();
                self.refused.insert(unsupported(&at, LATER_INSIDE));
            }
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

    /// The rules that a rule calls when it is read for good, or for its
    /// values alone.
    fn calls(&self, rule: usize, alone: bool, told: &[Option<usize>]) -> Vec<Call> {
        let mut found = Vec::new();
        if let Some(written) = &self.rules[rule] {
            let own = told[rule].filter(|_| alone);
            calls(&written.body, told[rule], own, told, &mut found);
        }
        found
    }

    /// The elements read again by a rule that reading them reads: the
    /// rule that reads, the rule of the element, and where that is
    /// written.
    ///
    /// A rule that is read for its values alone reads less, and so calls
    /// less: what is followed is each rule with the way it is read. The
    /// rules of a plan are that many twice at most, which is where this
    /// ends.
    pub(super) fn endless(&self) -> Vec<(usize, usize, String)> {
        let told = self.told_slots();
        let mut endless = Vec::new();
        for (reader, element, at) in &self.again {
            let start = (*element, told[*element].is_some());
            let (mut seen, mut todo) = (BTreeSet::from([start]), vec![start]);
            while let Some((rule, alone)) = todo.pop() {
                let found = self.calls(rule, alone, &told);
                let new = found.into_iter().map(|call| (call.rule, call.alone));
                todo.extend(new.filter(|called| seen.insert(*called)));
            }
            // Read for its values alone, it may leave the element unread.
            let again = |call: &Call| call.rule == *element && call.again;
            let still = || self.calls(*reader, true, &told).iter().any(again);
            if seen.contains(&(*reader, false)) || (seen.contains(&(*reader, true)) && still()) {
                endless.push((*reader, *element, at.clone()));
            }
        }
        endless
    }

    /// Has the rules between an element that is read again without end
    /// and whoever asks for it told when they are read for their values
    /// alone, the next time everything is written.
    pub(super) fn tell_between(&mut self) {
        let told = self.told_slots();
        let reached = |from: usize| {
            let (mut seen, mut todo) = (BTreeSet::from([from]), vec![from]);
            while let Some(rule) = todo.pop() {
                let new = self
                    .calls(rule, false, &told)
                    .into_iter()
                    .map(|call| call.rule);
                todo.extend(new.filter(|called| seen.insert(*called)));
            }
            seen
        };
        let mut between = BTreeSet::new();
        for (reader, element, _) in self.endless() {
            let after = reached(element);
            between.extend(
                after
                    .into_iter()
                    .filter(|rule| reached(*rule).contains(&reader)),
            );
        }
        let types = self.index.iter().filter(|(_, rule)| between.contains(rule));
        let types: Vec<usize> = types.map(|(key, _)| key.0).collect();
        for ty in types {
            self.tell(ty);
        }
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
    /// Whether the rule is called to be read for its values alone.
    alone: bool,
    /// Whether it is so called whatever the rule that calls it is read
    /// for: an element that is read again, or the run ahead. A rule that
    /// is not told cannot say, and is taken to be.
    again: bool,
}

pub(super) fn is_told(need: &Expr) -> bool {
    matches!(need, Expr::Name(name) if name == FOR_VALUES)
}

/// Adds the calls that an operation makes. `slot` tells its rule that it
/// is read for its values alone, and `own` is that slot where the rule is
/// read so: what runs only where it is 0 is then passed over. `told` is
/// the same slot for each rule.
fn calls(
    op: &Op,
    slot: Option<usize>,
    own: Option<usize>,
    told: &[Option<usize>],
    found: &mut Vec<Call>,
) {
    let mut inside = |op: &Op| calls(op, slot, own, told, found);
    match op {
        Op::Seq(items) | Op::Choice(items) => items.iter().for_each(inside),
        Op::Tried { ways, past } => ways.iter().chain(&past[..]).for_each(inside),
        Op::Many { body, .. }
        | Op::Times { body, .. }
        | Op::Sub { body, .. }
        | Op::At { body, .. }
        | Op::Decode { body, .. }
        | Op::Field { body, .. }
        | Op::Open { body, .. }
        | Op::Ahead(body)
        | Op::Not(body)
        | Op::Also(body) => inside(body),
        Op::Switch { on, cases, default } => {
            // Read for its values alone, the rule passes over what it
            // does only where it is read for good.
            let alone = own.is_some_and(|own| *on == Num::Slot(own));
            let passed = |case: &&Case| alone && (case.lo, case.hi) == (0, 0);
            let run = cases.iter().filter(|case| !passed(case));
            run.for_each(|case| inside(&case.body));
            default.iter().for_each(|body| inside(body));
        }
        Op::Call { rule, args, .. } => {
            let handed = told[*rule].and_then(|at| args.get(at));
            let (alone, again) = match handed {
                // It is not told: it is read whole, and may be an element
                // read again.
                None => (false, true),
                Some(Num::Const(0)) => (false, false),
                Some(Num::Const(_)) => (true, true),
                Some(Num::Slot(kept)) if Some(*kept) == slot => (own.is_some(), false),
                Some(_) => (false, true),
            };
            let rule = *rule;
            found.push(Call { rule, alone, again });
        }
        Op::Lit(_)
        | Op::Byte(_)
        | Op::Run { .. }
        | Op::Prim { .. }
        | Op::Skip(_)
        | Op::Let { .. }
        | Op::Make { .. }
        | Op::Again { .. }
        | Op::Check(_)
        | Op::End => {}
    }
}
