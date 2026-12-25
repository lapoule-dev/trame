//! Whether a stream has moved by the turn of an instance, once everything is
//! read.
//!
//! Whoever writes the data asks for the instances of a structure after those
//! of what its fields read, in the order in which they are written. One with
//! no position leaves the stream where it ends, the first time it is asked
//! for: by its own turn, or by whatever asks for it before, in any structure.
//! An instance whose turn comes after, and that depends on where that stream
//! stands, is not where the sequences ended.
//!
//! What the instances of one structure do to one another is told by
//! [`super::turns`]. Here it is the others that are looked at, by the types
//! that read them: who comes first where it is not known is taken to.

use std::collections::BTreeSet;

use crate::expr::Expr;
use crate::model::InstanceBody;

use super::Lowerer;
use super::unplaced::{Asker, Asks, said_first};

/// An instance: its type, and its place among the instances of that.
type One = (usize, usize);

/// The instance that asks, when it is one that does.
fn instance((ty, asker): &(usize, Asker)) -> Option<One> {
    Some((*ty, asker.instance()?))
}

impl<'a> Lowerer<'a> {
    /// Whether a stream has moved by the turn of `by`, that depends on where
    /// it stands because `of` says it, itself or another it asks for. How
    /// much was gone through to know.
    pub(super) fn is_moved_by_turn(&mut self, by: One, of: One) -> (bool, usize) {
        // A field may have asked for it by then, whatever the file says.
        let mut steps = 1;
        let inside = self.asked_inside(of.0, of.1, &mut steps);
        let mut asked = self.nodes[of.0].ty.seq.iter().flat_map(said_first);
        if asked.any(|expr| {
            let (found, _) = self.reached_by(of.0, expr, (of.1, &inside), &mut steps);
            found.get(&of.1).is_some_and(|how| how.sure)
        }) {
            return (false, steps);
        }
        let asks = self.who_asks();
        let seen = asks.seen.get();
        // Several of one type may each move the stream of the next.
        let told = !asks.shared.contains_key(&of.0) || self.is_read_once(of.0);
        let said = self.says_of(of, &asks);
        // Those of its own type are told by the turns of that, when only one
        // of it is read.
        let of_type = |ty: usize, itself: bool| {
            let mut streams = self.in_stream_of(ty, &asks);
            if ty == of.0 && ty == by.0 && told && !itself {
                streams.remove(&ty);
            }
            streams
        };
        let streams = |itself: bool| -> BTreeSet<usize> {
            match &said {
                Some(said) => said.iter().flat_map(|ty| of_type(*ty, itself)).collect(),
                None => (0..self.nodes.len()).collect(),
            }
        };
        let (moving, named) = (streams(false), streams(true));
        // It is worked out by the turn of either, whichever is first.
        let by_turn = |one| {
            let mut moving = moving.iter();
            moving.any(|ty| self.moves_before(*ty, one, false, &asks))
                || self.another_moves_before(&named, one, &asks)
        };
        let moved = by_turn(by) && (of == by || by_turn(of));
        (moved, steps + asks.seen.get() - seen)
    }

    /// The same for an instance with no position.
    pub(super) fn is_moved_before(&self, ty: usize, index: usize, asks: &Asks<'a>) -> bool {
        let below = asks.below(ty, true, |_| true);
        let moving = self.in_stream_of(ty, asks).into_iter();
        // Those of what it reads are read right before it, and what reads it
        // in bytes of its own moves another stream.
        let mut moving = moving.filter(|one| *one != ty && !below.contains(one));
        moving.any(|one| self.moves_before(one, (ty, index), true, asks))
    }

    /// Whether the stream that a type is read in, or that of any where it is
    /// not known, has moved by the turn of `by`, that says where it stands or
    /// reads what does. How much was gone through to know.
    pub(super) fn has_moved(&mut self, ty: Option<usize>, by: One) -> (bool, usize) {
        let asks = self.who_asks();
        let seen = asks.seen.get();
        let moving = match ty {
            Some(ty) => self.in_stream_of(ty, &asks),
            None => (0..self.nodes.len()).collect(),
        };
        let mut types = moving.iter();
        let moved = types.any(|one| self.moves_before(*one, by, false, &asks))
            || self.another_moves_before(&moving, by, &asks);
        (moved, asks.seen.get() - seen)
    }

    /// The types whose streams an instance says the place of, by itself: not
    /// those that another it asks for does. Nothing where one is not known.
    fn says_of(&self, (ty, index): One, asks: &Asks<'a>) -> Option<BTreeSet<usize>> {
        let itself = |asker: &Asker| asker.instance() == Some(index);
        let mut here = asks.here.get(&ty).into_iter().flatten();
        let own = here.any(|(_, asker)| itself(asker)).then_some(Some(ty));
        let others = asks
            .streams
            .iter()
            .filter(|((of, asker), _)| *of == ty && itself(asker));
        let others = others.map(|(_, stream)| match stream {
            Expr::Member(of, io) if io == "_io" => self.structure_at(ty, of),
            _ => None,
        });
        own.into_iter().chain(others).collect()
    }

    /// The types that may be read in the same stream as this one.
    fn in_stream_of(&self, ty: usize, asks: &Asks<'a>) -> BTreeSet<usize> {
        let (mut found, mut left) = (BTreeSet::from([ty]), vec![ty]);
        while let Some(ty) = left.pop() {
            let readers = asks.shared.get(&ty).into_iter().flatten();
            asks.seen.set(asks.seen.get() + 1);
            left.extend(
                readers
                    .map(|(one, _)| *one)
                    .filter(|one| found.insert(*one)),
            );
        }
        for around in found.clone() {
            found.extend(asks.below(around, true, |_| true));
        }
        found
    }

    /// Whether an instance with no position of a type is asked for before
    /// the turn of `by`, once the sequences are read. With `there`, only
    /// where the type of `by` is read in the same stream.
    fn moves_before(&self, ty: usize, by: One, there: bool, asks: &Asks<'a>) -> bool {
        asks.seen.set(asks.seen.get() + 1);
        let mut taken = self.that_take(ty);
        taken.retain(|one| !self.is_before(ty, *one));
        if taken.is_empty() {
            return false;
        }
        // One that goes back to where it was may have asked for `by` too.
        let askers = asks.askers(&self.nodes, by.0, by.1);
        let within: BTreeSet<One> = askers.iter().filter_map(instance).collect();
        let first = |asker: &(usize, Asker)| match instance(asker) {
            Some(one) => {
                let back = self.puts_back(one, ty, asks) && !within.contains(&one);
                !back && self.has_turn_before(one, by, asks)
            }
            // The fields of the structure itself ask for it in line.
            None => asker.0 != ty,
        };
        let asked = |one| asks.askers(&self.nodes, ty, one).iter().any(first);
        let mut taken = taken.into_iter();
        taken.any(|one| self.comes_before((ty, one), by, there, asks) || asked(one))
    }

    /// The same for the instances with no position that name one of these
    /// streams, in any type: whatever asks for one moves that stream.
    fn another_moves_before(&self, moving: &BTreeSet<usize>, by: One, asks: &Asks<'a>) -> bool {
        let first = |asker: &(usize, Asker)| {
            instance(asker).is_none_or(|one| self.has_turn_before(one, by, asks))
        };
        self.that_move_others().into_iter().any(|(one, stream)| {
            asks.seen.set(asks.seen.get() + 1);
            stream.is_none_or(|ty| moving.contains(&ty))
                && (self.has_turn_before(one, by, asks)
                    || asks.askers(&self.nodes, one.0, one.1).iter().any(first))
        })
    }

    /// The instances that take bytes where the stream of another structure
    /// stands, each with the type of that when it is known.
    fn that_move_others(&self) -> Vec<(One, Option<usize>)> {
        let mut found = Vec::new();
        for (ty, node) in self.nodes.iter().enumerate() {
            let all = node.ty.instances.iter().enumerate();
            for (index, one) in all.filter(|(_, one)| self.moves_another(ty, one)) {
                let stream = match &one.body {
                    InstanceBody::Read {
                        io: Some(Expr::Member(of, io)),
                        ..
                    } if io == "_io" => self.structure_at(ty, of),
                    _ => None,
                };
                found.push(((ty, index), stream));
            }
        }
        found
    }

    /// Whether an instance may have its turn before another has.
    pub(super) fn has_turn_before(&self, one: One, by: One, asks: &Asks<'a>) -> bool {
        self.comes_before(one, by, false, asks)
    }

    /// The same, with `there` only for where the type of the second is read
    /// in the stream of the first.
    fn comes_before(&self, (of, one): One, (ty, index): One, there: bool, asks: &Asks<'a>) -> bool {
        let fields = |ty: usize| self.nodes[ty].ty.seq.len();
        if of == ty {
            return one < index || !self.is_read_once(ty);
        }
        // What a structure reads has its turn before the instances that are
        // written after what reads it.
        let before = |place| place < fields(ty) + index;
        if asks.below(ty, false, before).contains(&of) {
            return true;
        }
        if asks.below(of, there, |_| true).contains(&ty) {
            let after = asks.below(of, there, |place| place > fields(of) + one);
            return after.contains(&ty) || !there && !self.is_read_once(of);
        }
        self.comes_first(of, ty, asks)
    }

    /// Whether what a type holds has its turn before what another does, and
    /// neither reads the other: something that reads both reads it first.
    fn comes_first(&self, of: usize, ty: usize, asks: &Asks<'a>) -> bool {
        let (mut around, mut left) = (BTreeSet::new(), vec![ty]);
        while let Some(ty) = left.pop() {
            let readers = self.readers_of(ty, true);
            asks.seen.set(asks.seen.get() + 1 + readers.len());
            let readers = readers.into_iter().map(|(reader, _)| reader);
            left.extend(readers.filter(|one| around.insert(*one)));
        }
        around.into_iter().any(|above| {
            asks.first_read(above).get(&of).is_some_and(|&first| {
                // One of several is read before another.
                let again = self.attr_at(above, first).repeat.is_some();
                let after = |place| place > first || again && place == first;
                asks.below(above, false, after).contains(&ty)
            })
        })
    }

    /// Whether an instance leaves the stream of this type where it was,
    /// whatever it asks for: one that has a position goes back there once it
    /// is read, and a condition asks before it goes. One that has none is
    /// among those that move it.
    fn puts_back(&self, (of, one): One, ty: usize, asks: &Asks<'a>) -> bool {
        let goes_back = match &self.nodes[of].ty.instances[one].body {
            InstanceBody::Read { io, attr, .. } => io.is_none() && attr.cond.is_none(),
            InstanceBody::Value { .. } => false,
        };
        let shares = || asks.below(ty, true, |_| true).contains(&of) && self.is_read_once(of);
        goes_back && (of == ty || shares())
    }
}
