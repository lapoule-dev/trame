//! Instances that one that is left out would have asked for first.
//!
//! Whoever writes the data asks for every instance once the sequence is
//! read, in the order they are written. One that depends on where the stream
//! is stands then where the first that asks for it has taken the stream:
//! where everything ended, when that is itself or the place of another, and
//! inside the bytes of another, when it is these that ask for it.
//!
//! An instance that a plan cannot say is left out, and its name is told.
//! What its bytes would have asked for before anything else did is not where
//! the plan finds it: it is left out too, and named. A plan is made without
//! it where it was needed for no field, and is refused otherwise.
//!
//! One that a field outside asks for whatever the file says, once the
//! structure is read, is where it says: nothing of the structure was asked
//! for by then.
//!
//! Who asks is known by name, and what is not certain is taken to ask.

use crate::expr::Expr;
use crate::model::InstanceBody;

use super::reached_by::Reached;
use super::scope::Scope;
use super::unplaced::MOVED;
use super::wandering::written_with;
use super::{Barred, Instances, Lowerer};

const LEFT_FIRST: &str =
    "instance/that depends on where the stream is, asked for before by one that is not read";

/// What is known of the instances that are read once everything is, and that
/// depend on where the stream is by then.
#[derive(Default)]
pub(super) struct Late {
    /// Those that a pass read so.
    read: Instances,
    /// Those that are not to be read then.
    pub(super) barred: Barred,
}

impl Lowerer<'_> {
    /// Notes that an instance is read once everything is. Says whether it
    /// may be: it is refused otherwise.
    pub(super) fn reads_late(&mut self, scope: &mut Scope, index: usize) -> bool {
        let one = (self.first_of(scope.ty), index);
        if let Some(&construct) = self.late.barred.get(&one) {
            // Whatever asks for it.
            let at = std::mem::replace(&mut scope.at, self.path_of(scope.ty, index));
            self.refuse(scope, construct);
            scope.at = at;
            return false;
        }
        self.late.read.insert(one);
        true
    }

    /// The instances read so that one of those left aside asks for before
    /// they are, or a computed one that nothing works out in its turn; and
    /// those that say where a stream stands that has moved by then.
    pub(super) fn spoilt(&mut self) -> Barred {
        let mut spoilt = Barred::new();
        if self.late.read.is_empty() {
            return spoilt;
        }
        let (late, mut steps) = (self.late.read.clone(), 1);
        let moving = self.any_unplaced();
        for (ty, index) in late {
            self.how_read(ty);
            for (of, one) in self.stood_on(ty, index) {
                let (first, seen) = self.is_asked_at_its_end(of, one);
                steps += seen;
                if first {
                    continue;
                }
                let before = if of == ty { index } else { usize::MAX };
                if self.passed_by(of, one, before, &mut steps)
                    || self.passed_outside((ty, index), (of, one), &mut steps)
                {
                    spoilt.insert((ty, index), LEFT_FIRST);
                }
                if moving {
                    let (moved, seen) = self.is_moved_by_turn((ty, index), (of, one));
                    steps += seen;
                    if moved {
                        spoilt.insert((ty, index), MOVED);
                    }
                }
            }
        }
        let at = self.nodes[self.roots[0]].path.clone();
        self.spend(&at, steps);
        spoilt
    }

    /// Whether an instance is first asked for from the bytes of another, by
    /// one of its type that has its turn before this place, and where a plan
    /// does not: by one that is left aside or that is computed.
    fn passed_by(&self, ty: usize, index: usize, before: usize, steps: &mut usize) -> bool {
        let inside = self.asked_inside(ty, index, steps);
        let all = self.nodes[ty].ty.instances.iter().enumerate();
        // By its own turn it was asked for where it is.
        for (at, one) in all.take(before.min(index)) {
            let computed = matches!(one.body, InstanceBody::Value { .. });
            let read = !computed && !self.aside.contains(&(ty, at));
            match self.reaches(ty, at, (index, &inside), steps) {
                _ if read => {}
                Some(Reached { here: false, .. }) => return true,
                Some(Reached { sure: true, .. }) => return false,
                _ => {}
            }
        }
        false
    }

    /// Whether one that is left aside in another type may be the first to ask
    /// for an instance where the stream has gone elsewhere: from its own
    /// bytes, or from those of a third that it asks for. `by` is the one
    /// whose turn it is, and those of the same structure have theirs after.
    fn passed_outside(
        &mut self,
        by: (usize, usize),
        (ty, index): (usize, usize),
        steps: &mut usize,
    ) -> bool {
        if self.aside.is_empty() {
            return false;
        }
        let inside = self.asked_inside(ty, index, steps);
        let after = |(of, one): (usize, usize)| of == by.0 && one > by.1;
        (0..self.nodes[ty].ty.instances.len()).any(|one| {
            let how = self.reaches(ty, one, (index, &inside), steps);
            how.is_some_and(|how| {
                let (askers, seen) = self.asked_by_aside((ty, one), !how.here);
                *steps += 1 + seen;
                askers.iter().any(|one| one.0 != ty && !after(*one))
            })
        })
    }

    /// An instance that depends on where the stream is, and the others that
    /// do which it asks for: it is where they were first asked for.
    fn stood_on(&self, ty: usize, index: usize) -> Instances {
        let mut found = Instances::from([(ty, index)]);
        let mut left = vec![(ty, index)];
        while let Some((ty, index)) = left.pop() {
            let one = &self.nodes[ty].ty.instances[index];
            let mut parts: Vec<&Expr> = written_with(one).iter().map(|(part, _)| *part).collect();
            while let Some(part) = parts.pop() {
                let (among, name) = match part {
                    Expr::Name(name) => (ty..ty + 1, name),
                    Expr::Member(of, name) => match self.structure_at(ty, of) {
                        Some(ty) => (ty..ty + 1, name),
                        // It may be of any.
                        None => (0..self.nodes.len(), name),
                    },
                    _ => (0..0, &self.nodes[ty].ty.id),
                };
                let named = among.filter_map(|ty| Some((ty, self.instance_named(ty, name)?)));
                let named = named.filter(|&(ty, at)| self.wanders(ty, at));
                left.extend(named.filter(|one| found.insert(*one)));
                parts.extend(part.parts());
            }
        }
        found
    }
}
