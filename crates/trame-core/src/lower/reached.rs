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
//! whoever names it next works it out if nothing had asked for it. One
//! that is read, or that such an instance asks for, is read before the
//! field in any case: another field that names it is refused, as where it
//! would be read depends on what the first one asked.

use std::collections::{BTreeSet, HashMap};

use crate::expr::Expr;
use crate::model::{Attr, InstanceBody, Repeat};
use crate::plan::build::{case, set, slot, switch_or};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::fields::nothing;
use super::scope::Scope;
use super::unplaced::{Said, said};

/// What is refused of an instance that depends on where the stream is.
const UNSETTLED: &str =
    "instance/that depends on where the stream is, asked for before by a field that may not ask";

/// What is refused of an instance that is a list, or one of two arrays or
/// structures, and depends on where the stream is.
pub(super) const WHOLE_MOVES: &str =
    "expr/array or structure in an instance that depends on where the stream is";

/// The member of an item of a list that is what it was where the instance
/// which is the list was first asked for. No description can write it.
pub(super) const AS_FIRST_ASKED: &str = "as it was first asked for";

/// The name under which a rule keeps whether a computed instance was worked
/// out. No field has such a name.
pub(super) fn known_as(id: &str) -> String {
    format!("{id} is known")
}

impl Lowerer<'_> {
    /// What `write` writes, where Kaitai may not reach it.
    pub(super) fn perhaps<T>(
        &mut self,
        scope: &mut Scope,
        write: impl FnOnce(&mut Self, &mut Scope) -> T,
    ) -> T {
        let around = std::mem::replace(&mut scope.perhaps, true);
        let written = write(self, scope);
        scope.perhaps = around;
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

    /// Works out a computed instance that depends on where the stream is,
    /// if nothing has yet, and keeps it: `value` is what it is here, with
    /// what was written for it since `mark`. It runs where the instance is
    /// named, so only when that is reached.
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
        work.push(set(known, 1));
        let once = switch_or(slot(known), [case(0, Op::Seq(work))], nothing());
        scope.before.push(once);
        // Known from here on, whatever is reached later.
        self.asked_again(scope, index);
        if scope.tried {
            self.asked_perhaps(scope, index);
        }
        slot(kept)
    }

    /// Says that an instance was asked for by what may not be reached, when
    /// it is not the same wherever it is first asked for.
    pub(super) fn asked_perhaps(&self, scope: &mut Scope, index: usize) {
        if self.wanders(scope.ty, index) {
            scope.unsettled.entry(index).or_insert(scope.read);
        }
    }

    /// Refuses to ask again, from another field, for an instance that is not
    /// the same wherever it is first asked for, and that nothing may have
    /// asked for before: where it is read is not known.
    pub(super) fn asked_again(&mut self, scope: &Scope, index: usize) {
        let first = scope.unsettled.get(&index);
        if first.is_some_and(|first| *first != scope.read) {
            self.refuse(scope, UNSETTLED);
        }
    }

    /// Whether an instance depends on where the stream is when it is first
    /// asked for: by its value, by its position or its condition, or by
    /// another instance of its type that does.
    fn wanders(&self, ty: usize, index: usize) -> bool {
        let this = self.nodes[ty].ty;
        let shadowed = |name: &str| {
            this.params.iter().any(|param| param.id == name)
                || this.seq.iter().any(|attr| attr.id.as_deref() == Some(name))
        };
        let (mut left, mut seen) = (vec![index], BTreeSet::from([index]));
        while let Some(index) = left.pop() {
            // What is said of an instance, and whether that is worked out
            // before its position is gone to.
            let mut parts: Vec<(&Expr, bool)> = match &this.instances[index].body {
                InstanceBody::Value { value, cond, .. } => [value]
                    .into_iter()
                    .chain(cond)
                    .map(|one| (one, true))
                    .collect(),
                InstanceBody::Read { pos, io, attr } => {
                    let place = pos.iter().chain(io).map(|one| (one, true));
                    let inside = said(attr).into_iter();
                    let inside = inside.map(|(when, one)| (one, when == Said::Cond));
                    place.chain(inside).collect()
                }
            };
            while let Some((part, before)) = parts.pop() {
                match part {
                    Expr::Member(of, name) if before && is_where(of, name) => return true,
                    Expr::Name(name) if shadowed(name) => {}
                    Expr::Name(name) => {
                        let one = this.instances.iter().position(|one| one.id == *name);
                        left.extend(one.filter(|one| seen.insert(*one)));
                    }
                    _ => parts.extend(part.parts().into_iter().map(|part| (part, before))),
                }
            }
        }
        false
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

/// Whether an expression asks where a stream stands, by itself: what the
/// instances that it names ask is not looked at.
pub(super) fn says_where(expr: &Expr) -> bool {
    let mut left = vec![expr];
    while let Some(expr) = left.pop() {
        if matches!(expr, Expr::Member(of, name) if is_where(of, name)) {
            return true;
        }
        left.extend(expr.parts());
    }
    false
}

/// Whether a member is one of a stream that changes as it is read.
fn is_where(of: &Expr, name: &str) -> bool {
    let stream = match of {
        Expr::Name(stream) | Expr::Member(_, stream) => stream,
        _ => return false,
    };
    stream == "_io" && matches!(name, "pos" | "eof")
}
