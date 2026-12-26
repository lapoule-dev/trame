//! What an expression reaches. Kaitai reads an instance when it is asked
//! for: one that is named where nothing is worked out, as in the side of
//! a `?:` that is not taken, is not read for that, and a file in which it
//! cannot be read matches all the same.
//!
//! A plan reads the instances that a field needs before the field, whether
//! they are used or not. So one that is first named where it may not be
//! reached is tried, as one that nothing asks for is, and a slot says
//! whether it is there. Whoever names it, where it is reached, is no match
//! without it. That is the case of what is named:
//!
//! - on the right of an `and` or an `or`, and on each side of a `?:`;
//! - in a case of a choice that is compared after another, and in what a
//!   case reads;
//! - in a field or an instance that has an `if`, but for that condition;
//! - by the elements of an array that may have none.
//!
//! A computed instance that depends on where the stream is keeps the value
//! it has where it is first asked for. Named where it may not be reached,
//! it is worked out there only if it is, and a slot says whether it was:
//! whoever names it next works it out if nothing had asked for it. The same
//! is done of one that is first named once its field is begun, as in
//! `valid` or `repeat-until`: it is worked out there, once, and kept for the
//! rounds and the fields that follow. One that is read, or that such an
//! instance asks for, is read before the field in any case: another field
//! that names it is refused, as where it would be read depends on what the
//! first one asked. So is one that the elements of an array are handed and
//! may not ask for: the next element is another field, for that matter.
//! Named once the field is begun, it is read there where that is reached
//! for certain, and refused otherwise.

use std::collections::{HashMap, HashSet};

use crate::expr::Expr;
use crate::model::{Attr, Repeat, Type};
use crate::plan::build::{case, num, set, slot, switch_or};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::absent::{about, cond_of};
use super::fields::nothing;
use super::scope::Scope;
use super::sides::computed;
use super::wandering::is_where;

/// What is refused of an instance that depends on where the stream is.
pub(super) const UNSETTLED: &str =
    "instance/that depends on where the stream is, asked for before by a field that may not ask";

/// What is refused of an instance that is a list, or one of two arrays or
/// structures, and depends on where the stream is.
pub(super) const WHOLE_MOVES: &str =
    "expr/array or structure in an instance that depends on where the stream is";

/// How the name ends of a member that is what an expression was where a
/// computed instance was first asked for. No description can write it.
const FIRST_ASKED: &str = " was first asked for";

/// The name under which a rule keeps whether a computed instance was worked
/// out. No field has such a name.
pub(super) fn known_as(id: &str) -> String {
    format!("{id} is known")
}

/// Who asked first for an instance that depends on where the stream is.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Asker {
    /// A field, before anything of it is read, by its place in the sequence.
    Field(usize),
    /// One that is begun, or an instance that is read for it.
    Begun(usize, Option<usize>),
}

/// What an expression was where the instance of this name was first asked
/// for.
fn as_first_asked(expr: Expr, id: &str) -> Expr {
    Expr::Member(Box::new(expr), format!("as {id}{FIRST_ASKED}"))
}

/// The instance that such a member names.
pub(super) fn of_first_asked(name: &str) -> Option<&str> {
    name.strip_prefix("as ")?.strip_suffix(FIRST_ASKED)
}

/// The value of a computed instance of this name, where it is no number of
/// its own: a list, or one of two arrays or structures. It is written out
/// at each place that names it, so where it says that a stream stands, it
/// says where that stood when the instance was first asked for.
pub(super) fn as_it_was(value: &Expr, id: &str) -> Expr {
    let mut value = value.clone();
    value.put(&|part| match part {
        Expr::Member(of, name) if is_where(of, name) => Some(as_first_asked(part.clone(), id)),
        _ => None,
    });
    value
}

/// The parts of an expression that say where a stream stands.
fn wheres(expr: &Expr) -> Vec<&Expr> {
    let (mut wheres, mut left) = (Vec::new(), vec![expr]);
    while let Some(part) = left.pop() {
        match part {
            Expr::Member(of, name) if is_where(of, name) => wheres.push(part),
            _ => left.extend(part.parts()),
        }
    }
    wheres
}

impl<'a> Lowerer<'a> {
    /// Asks for a computed instance that is written out at each place that
    /// names it, the first time that is reached: all that it says of where a
    /// stream stands is kept from there. Gives the slot of what `part` says.
    pub(super) fn first_asked(&mut self, scope: &mut Scope, part: &Expr, id: &str) -> Option<Num> {
        let ty = self.nodes[scope.ty].ty;
        let elsewhere = scope.home.is_some() || scope.again.is_some();
        let Some((value, cond)) = computed(ty, id).filter(|_| !elsewhere) else {
            return Some(self.bad(scope, WHOLE_MOVES));
        };
        if let Some(construct) = self.first_named(scope) {
            return Some(self.bad(scope, construct));
        }
        let mut stands = wheres(value);
        stands.extend(cond.map(wheres).unwrap_or_default());
        let known = scope.hold(Some(&known_as(&format!("all of {id}"))));
        let kept = |scope: &mut Scope, of: &Expr| scope.hold(Some(&format!("{of} where {id}")));
        let mark = scope.mark();
        let mut work = Vec::new();
        for of in &stands {
            let value = self.perhaps(scope, |this, scope| this.num(scope, of));
            work.append(&mut scope.before.split_off(mark.0));
            let kept = kept(scope, of);
            work.push(set(kept, value));
        }
        // Where its `if` says no, it is asked for again the next time.
        let holds = cond.map(|cond| self.perhaps(scope, |this, scope| this.num(scope, cond)));
        work.append(&mut scope.before.split_off(mark.0));
        work.push(set(known, holds.unwrap_or(num(1))));
        let once = switch_or(slot(known), [case(0, Op::Seq(work))], nothing());
        scope.before.push(once);
        stands.contains(&part).then(|| slot(kept(scope, part)))
    }

    /// What `write` writes, where Kaitai may not reach it.
    pub(super) fn perhaps<T>(
        &mut self,
        scope: &mut Scope,
        write: impl FnOnce(&mut Self, &mut Scope) -> T,
    ) -> T {
        let around = std::mem::replace(&mut scope.perhaps, true);
        let each = std::mem::take(&mut scope.wanders.rounds.each);
        let known = scope.wanders.known.clone();
        let written = write(self, scope);
        scope.perhaps = around;
        scope.wanders.rounds.each = each;
        scope.wanders.known = known;
        written
    }

    /// What `write` writes, where Kaitai reaches it only when `holds`: what
    /// must run for it runs only then.
    pub(super) fn only_when<T>(
        &mut self,
        scope: &mut Scope,
        holds: &Num,
        write: impl FnOnce(&mut Self, &mut Scope) -> T,
    ) -> T {
        let mark = scope.mark();
        let written = self.perhaps(scope, write);
        scope.only(mark, holds);
        written
    }

    /// Whether no element of an attribute may be read, as far as the
    /// description says.
    pub(super) fn may_have_none(&self, ty: usize, attr: &Attr) -> bool {
        match &attr.repeat {
            None | Some(Repeat::Until(_)) => false,
            Some(Repeat::Times(count)) => !matches!(self.constant(ty, count), Some(1..)),
            Some(Repeat::ToEnd) => true,
            Some(Repeat::Many { min }) => *min == 0,
        }
    }

    /// The slot that says whether an instance of the type being written was
    /// read, for one that may have been left out.
    pub(super) fn may_be_left(&self, scope: &Scope, index: usize) -> Option<Num> {
        let left = scope.left.contains(&index);
        left.then(|| scope.flags.get(&index).map(|flag| slot(*flag)))?
    }

    /// The `if` of an instance that may yet say yes where it said no
    /// ([`asked_anew`]), for one that has it.
    pub(super) fn anew(&self, ty: usize, index: usize) -> Option<&'a Expr> {
        let instances = &self.nodes[ty].ty.instances;
        let id = &instances[index].id;
        let id = about(id).unwrap_or(id);
        let one = instances.iter().find(|one| one.id == *id)?;
        cond_of(one).filter(|_| self.anew.contains(id))
    }

    /// Whether an expression names an instance that may be nothing now and
    /// something later.
    pub(super) fn names_anew(&self, expr: &Expr) -> bool {
        names_one(expr, &self.anew)
    }

    /// Works out a computed instance that depends on where the stream is,
    /// if nothing has yet, and keeps it: `value` is what it is here, with
    /// what was written for it since `mark`. It runs where the instance is
    /// named, so only when that is reached. One whose `if` says no there is
    /// worked out again the next time.
    pub(super) fn kept_when_reached(
        &mut self,
        scope: &mut Scope,
        (index, id): (usize, &str),
        value: Num,
        mark: (usize, usize),
    ) -> Num {
        let known = scope.hold(Some(&known_as(id)));
        let kept = scope.hold(Some(&id.to_string()));
        let mut work = scope.before.split_off(mark.0);
        work.push(set(kept, value));
        if let Some((high, value)) = self.high_when_reached(scope, id) {
            work.append(&mut scope.before.split_off(mark.0));
            work.push(set(high, value));
        }
        let mark = scope.mark();
        let holds = self.anew(scope.ty, index);
        let holds = holds.map(|cond| self.perhaps(scope, |this, scope| this.num(scope, cond)));
        work.append(&mut scope.before.split_off(mark.0));
        work.push(set(known, holds.unwrap_or(num(1))));
        let once = switch_or(slot(known), [case(0, Op::Seq(work))], nothing());
        scope.before.push(once);
        // Known from here on, whatever is reached later.
        self.asked_again(scope, index);
        if scope.tried {
            self.asked_perhaps(scope, index);
        }
        slot(kept)
    }

    /// Runs what reads an instance where it is named, the first time that
    /// is reached.
    pub(super) fn first_here(&mut self, scope: &mut Scope, ops: impl IntoIterator<Item = Op>) {
        let known = scope.take();
        let work = ops.into_iter().chain([set(known, 1)]).collect();
        let once = switch_or(slot(known), [case(0, Op::Seq(work))], nothing());
        scope.before.push(once);
    }

    /// Says that an instance was asked for by what may not be reached, when
    /// it is not the same wherever it is first asked for. One that is handed
    /// to each element of an array, that may not ask for it, is refused: it
    /// is what it was where the first that does started, and no rule says
    /// which that is.
    pub(super) fn asked_perhaps(&mut self, scope: &mut Scope, index: usize) {
        if self.wanders(scope.ty, index) {
            if scope.index.is_some() && scope.wanders.unused() {
                self.refuse(scope, UNSETTLED);
            }
            let asker = asker(scope);
            scope.unsettled.entry(index).or_insert(asker);
        }
    }

    /// Refuses to ask again, from where the stream may stand elsewhere, for
    /// an instance that is not the same wherever it is first asked for, and
    /// that nothing may have asked for before: where it is read is not
    /// known.
    pub(super) fn asked_again(&mut self, scope: &Scope, index: usize) {
        let first = scope.unsettled.get(&index);
        if first.is_some_and(|first| *first != asker(scope)) {
            self.refuse(scope, UNSETTLED);
        }
    }
}

/// Who asks for an instance, for what is being written.
fn asker(scope: &Scope) -> Asker {
    match scope.stands() {
        true => Asker::Field(scope.read),
        false => Asker::Begun(scope.read, scope.reading),
    }
}

/// Whether an operation checks that an instance was read: `flags` are the
/// slots that say so.
pub(super) fn asks_for_one(op: &Op, flags: &HashMap<usize, usize>) -> bool {
    match op {
        Op::Check(Num::Slot(asked)) => flags.values().any(|flag| flag == asked),
        Op::Seq(items) => items.iter().any(|op| asks_for_one(op, flags)),
        Op::Switch { on, cases, default } => {
            // One that may not be used says so by another number.
            let missing =
                matches!(on, Num::Slot(asked) if flags.values().any(|flag| flag == asked));
            let bodies = cases.iter().map(|case| &case.body);
            missing || (bodies.chain(default.as_deref())).any(|op| asks_for_one(op, flags))
        }
        _ => false,
    }
}

/// The names of the instances that may be asked for in vain, and then not:
/// their `if` says where a stream stands, or names another of them. Kaitai
/// keeps nothing of one that says no.
pub(crate) fn asked_anew<'t>(types: impl IntoIterator<Item = &'t Type>) -> HashSet<String> {
    let mut left: Vec<(&str, &Expr)> = Vec::new();
    for ty in types {
        let all = ty.instances.iter();
        left.extend(all.filter_map(|one| Some((one.id.as_str(), cond_of(one)?))));
    }
    let mut anew = HashSet::new();
    loop {
        let (more, others): (Vec<_>, Vec<_>) = left
            .into_iter()
            .partition(|(_, cond)| says_where(cond) || names_one(cond, &anew));
        if more.is_empty() {
            return anew;
        }
        anew.extend(more.into_iter().map(|(id, _)| id.to_string()));
        left = others;
    }
}

/// Whether an expression names one of these, or asks whether there is one.
pub(crate) fn names_one(expr: &Expr, these: &HashSet<String>) -> bool {
    let mut left = vec![expr];
    while let Some(expr) = left.pop() {
        if let Expr::Name(id) | Expr::Member(_, id) = expr
            && these.contains(about(id).unwrap_or(id))
        {
            return true;
        }
        left.extend(expr.parts());
    }
    false
}

/// Whether an expression asks where a stream stands, by itself: what the
/// instances that it names ask is not looked at.
pub(crate) fn says_where(expr: &Expr) -> bool {
    let mut left = vec![expr];
    while let Some(expr) = left.pop() {
        if matches!(expr, Expr::Member(of, name) if is_where(of, name)) {
            return true;
        }
        left.extend(expr.parts());
    }
    false
}
