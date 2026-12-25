//! Instances with no position of a structure, after those of what it reads
//! last.
//!
//! Whoever writes the data asks for the instances of a structure after those
//! of what its fields hold. Where the last field is a structure that shares
//! the stream, and that has instances with no position, those of the holder
//! start where the last of these ended. The plan reads them in that order
//! too, but goes on from where the sequence ended: the inner rule gives back
//! where the stream stood for Kaitai, or -1 when that is not known, one that
//! could not be read having no end.
//!
//! It is so through several structures, each the last field of the next.

use std::collections::BTreeSet;

use crate::plan::Num;
use crate::plan::build::slot;

use super::Lowerer;
use super::paths::of_io;
use super::scope::Scope;
use super::unplaced::{Asker, Asks, BESIDE, IN_A_BYTE};

/// What a rule gives back so: no description can name it.
pub(super) const WENT: &str = "where the instances with no position ended";

/// Instances with no position, each with what may ask for it.
pub(super) type After = [(usize, BTreeSet<(usize, Asker)>)];

impl<'a> Lowerer<'a> {
    /// The types that one reads in its own stream, through any number of
    /// structures, and that have instances with no position.
    pub(super) fn below_too(&self, ty: usize, asks: &Asks<'a>) -> BTreeSet<usize> {
        let below = asks.below(ty, true, |_| true).into_iter();
        below.filter(|one| self.takes_unplaced(*one)).collect()
    }

    /// Why these instances of a type are not read right after those of what
    /// it reads, when that has some.
    pub(super) fn not_after_below(
        &self,
        ty: usize,
        after: &After,
        asks: &Asks<'a>,
    ) -> Option<&'static str> {
        let below = self.below_too(ty, asks);
        if below.is_empty() {
            return None;
        }
        let (mut at, mut left, mut seen) = (ty, below.clone(), BTreeSet::from([ty]));
        while !left.is_empty() {
            match self.reads_last(at, asks).filter(|one| seen.insert(*one)) {
                Some(next) => at = next,
                None => return Some(BESIDE),
            }
            left.remove(&at);
        }
        let mut ends = below
            .iter()
            .flat_map(|ty| self.that_take(*ty).into_iter().map(|one| (*ty, one)));
        if ends.any(|(ty, one)| self.ends_in_a_byte(ty, one)) {
            return Some(IN_A_BYTE);
        }
        // What is computed there, or anywhere that comes before, may ask for
        // them first.
        let first = |index: usize, (of, asker): &(usize, Asker)| {
            let before = |one| self.has_turn_before((*of, one), (ty, index), asks);
            *of != ty && asker.instance().is_none_or(before)
        };
        let mut after = after.iter();
        let any = after.any(|(index, askers)| askers.iter().any(|one| first(*index, one)));
        any.then_some(BESIDE)
    }

    /// The structure that the last field of a type is, when it is always
    /// read, once, in the same stream.
    fn reads_last(&self, ty: usize, asks: &Asks<'a>) -> Option<usize> {
        let (attr, before) = self.nodes[ty].ty.seq.split_last()?;
        let last = self.structure_of(ty, &attr.what)?;
        let shares = asks.shared.get(&last)?.contains(&(ty, before.len()));
        (shares && attr.cond.is_none() && attr.repeat.is_none()).then_some(last)
    }

    /// Where the instances with no position of what the type being written
    /// reads last ended: the rule of that gives it back. Nothing where it has
    /// none.
    pub(super) fn went_below(&mut self, scope: &mut Scope) -> Option<Num> {
        let asks = self.who_asks();
        let below = self.below_too(scope.ty, &asks);
        let last = self.reads_last(scope.ty, &asks)?;
        if below.is_empty() {
            return None;
        }
        for ty in below {
            let first = self.first_of(ty);
            for one in self.that_take(ty) {
                self.changed |= self.wanted.insert((first, one));
            }
        }
        let asked = (last, of_io(None, WENT));
        self.gives_back(scope, last, &asked.1);
        let place = self.nodes[scope.ty].ty.seq.len() - 1;
        let of_field = self.asked.entry((scope.ty, place)).or_default();
        if !of_field.contains(&asked) {
            of_field.push(asked.clone());
            self.changed = true;
        }
        Some(slot(scope.member(place, &asked)))
    }

    /// Whether the rule being written says where its instances with no
    /// position ended.
    pub(super) fn goes_on(&self, ty: usize) -> bool {
        let gives = self.gives.get(&ty).into_iter().flatten();
        let went = of_io(None, WENT);
        gives.into_iter().any(|give| *give == went)
    }

    /// Where they did, for a rule that gives it back.
    pub(super) fn went(&mut self, scope: &mut Scope) -> Num {
        let turns = self.unplaced.turns.get(&scope.ty);
        match turns.and_then(|turns| turns.ends_after_one()) {
            Some(true) => slot(scope.resumes()),
            _ => self.went_below(scope).unwrap_or(Num::Pos),
        }
    }
}
