//! Computed instances that are asked for in their turn.
//!
//! Whoever writes the data asks for every instance once everything is read,
//! in the order they are written, the computed ones as those that are read.
//! One that depends on where the stream is stands where that left it, unless
//! something asked for it before. A plan works a computed one out where
//! something names it, and that may be from the bytes of an instance that is
//! written after it: it is worked out before the plan goes there, and kept.
//! So is one that is written later, when another computed one that had its
//! turn asks for it whatever the file says. What only may have asked for it,
//! as what is computed in the structures that were read by then, has the
//! instance that is read there refused.
//!
//! Where a field outside asked for the instance that is read there, and for
//! nothing else before, it is from its bytes that the computed one is first
//! asked for, and it stays there.

use std::collections::BTreeSet;

use crate::expr::{BinOp, Expr};
use crate::model::{Attr, InstanceBody};

use super::Lowerer;
use super::at_last::First;
use super::paths::chain;
use super::scope::Scope;
use super::unplaced::Asks;
use super::values::Sort;
use super::wandering::{ELSEWHERE, written_with};

/// What is refused of an instance that is read, when another one that had
/// its turn may have asked for what its bytes need.
const PERHAPS: &str =
    "instance/that depends on where the stream is, asked for before by one that may not ask";

impl Lowerer<'_> {
    /// Works out, before the plan goes to the place of an instance that is
    /// read once the sequence is, the computed ones that it would ask for
    /// from its own bytes and that were asked for by then, where the stream
    /// stands before that: those written before the one whose `turn` it is,
    /// and those that a field outside asked for. Gives those that it is
    /// still the first to ask for, as a field outside asked for it before
    /// anything else was: they are known once it is read.
    pub(super) fn asked_in_turn(
        &mut self,
        scope: &mut Scope,
        index: usize,
        turn: usize,
    ) -> Vec<usize> {
        if self.wandering.names.is_empty() {
            return Vec::new();
        }
        self.how_read(scope.ty);
        let mut first = Vec::new();
        let this = self.nodes[scope.ty].ty;
        let name = |index: usize| Expr::Name(this.instances[index].id.clone());
        for before in 0..this.instances.len() {
            let computed = matches!(this.instances[before].body, InstanceBody::Value { .. });
            if !computed || !self.still_wanders(scope.ty, before, &scope.done) {
                continue;
            }
            let mut steps = 1;
            let inside = self.asked_inside(scope.ty, before, &mut steps);
            let mut asks = |one: usize| {
                let how = self.reaches(scope.ty, one, (before, &inside), &mut steps);
                how.filter(|how| !how.here)
            };
            let how = asks(index);
            let alone = how.is_some_and(|how| how.sure)
                && (0..this.instances.len()).all(|one| one == index || asks(one).is_none());
            let (named, more) = self.asked_outside(scope.ty, before);
            let (around, again) = self.asked_outside(scope.ty, index);
            self.spend(&scope.at, steps + more + again);
            if how.is_none() || self.was_asked_where_read(scope, index, before) {
                continue;
            }
            let passed = before < turn;
            match named {
                First::AtItsEnd => self.keeps_what_it_is(scope, name(before)),
                // A field outside has it asked for from these bytes alone.
                First::Elsewhere if alone && !passed => {}
                First::Elsewhere if alone && around == First::AtItsEnd => first.push(before),
                First::AtLast if !passed => {
                    self.asked_by_then(scope, before, (turn, &inside));
                }
                // The stream stands there as it does in its turn, or that is
                // refused where the field outside asks.
                _ if passed => self.keeps_what_it_is(scope, name(before)),
                _ => self.refuse(scope, ELSEWHERE),
            }
        }
        first
    }

    /// Has an instance be what it is where the stream stands, before the
    /// plan goes to the place of the one whose `turn` it is, when something
    /// asked for it by then: a computed one that had its turn. Where that
    /// may not have asked, it is worked out itself. What a structure that is
    /// read before may ask for is refused. `inside` is as for
    /// [`Lowerer::reached_by`].
    fn asked_by_then(
        &mut self,
        scope: &mut Scope,
        wanted: usize,
        (turn, inside): (usize, &BTreeSet<usize>),
    ) {
        // The sequence asked for it, whatever the file says.
        if scope.wanders.in_sequence.get(&wanted) == Some(&true) {
            return;
        }
        let this = self.nodes[scope.ty].ty;
        let name = |one: usize| Expr::Name(this.instances[one].id.clone());
        let mut steps = 1;
        let mut asking = Vec::new();
        for one in 0..turn {
            let InstanceBody::Value { value, cond, .. } = &this.instances[one].body else {
                continue;
            };
            // What asks from the bytes of another one is seen to before: see
            // `left_first`.
            let how = self.reaches(scope.ty, one, (wanted, inside), &mut steps);
            if how.is_some_and(|how| how.here) {
                asking.push((one, [Some(value), cond.as_ref()]));
            }
        }
        let asks = self.who_asks();
        let seen = asks.seen.get();
        let beside = self.asked_beside(&asks, scope.ty, wanted, (turn, inside), &mut steps);
        let sure = asking
            .iter()
            .any(|(one, _)| self.is_sure_to_ask(scope.ty, *one, wanted, &mut steps));
        self.spend(&scope.at, steps + asks.seen.get() - seen);
        if beside != Some(false) && sure {
            return self.keeps_what_it_is(scope, name(wanted));
        }
        if beside.is_some() {
            return self.refuse(scope, PERHAPS);
        }
        for (one, parts) in asking {
            let mut parts = parts.into_iter().flatten();
            match parts.all(|part| self.has_a_value(scope.ty, part)) {
                true => self.works_out(scope, name(one)),
                false => return self.refuse(scope, PERHAPS),
            }
        }
    }

    /// Whether a computed instance of a type asks for another one whatever
    /// the file says, before anything that may fail.
    fn is_sure_to_ask(&self, ty: usize, one: usize, wanted: usize, steps: &mut usize) -> bool {
        let this = self.nodes[ty].ty;
        let first = |one: usize| match &this.instances[one].body {
            InstanceBody::Value { value, cond, .. } => Some(cond.as_ref().unwrap_or(value)),
            InstanceBody::Read { .. } => None,
        };
        let mut seen = BTreeSet::from([wanted, one]);
        // What is worked out next comes last: nothing stands for what may
        // fail, or not be reached.
        let mut left = vec![None, first(one)];
        while let Some(Some(part)) = left.pop() {
            *steps += 1;
            if self.has_a_value(ty, part) && !self.wandering.roams(part) {
                continue;
            }
            match part {
                Expr::Name(name) => {
                    let Some(at) = self.instance_named(ty, name) else {
                        return false;
                    };
                    if !seen.insert(at) {
                        // Another one is known by now.
                        if at == wanted {
                            return true;
                        }
                        continue;
                    }
                    left.extend((!self.has_a_value(ty, part)).then_some(None));
                    left.push(first(at));
                }
                Expr::Ternary(first, ..) | Expr::Binary(BinOp::And | BinOp::Or, first, _) => {
                    left.extend([None, Some(&**first)]);
                }
                _ => {
                    let parts = part.parts().into_iter().rev();
                    left.push(None);
                    left.extend(parts.map(Some));
                }
            }
        }
        false
    }

    /// Whether an instance of a structure that is read before may have asked
    /// for this one of a type, and whether all that may are where the stream
    /// stands once everything is read: no bytes of theirs ask for it.
    fn asked_beside(
        &self,
        asks: &Asks,
        ty: usize,
        wanted: usize,
        (turn, inside): (usize, &BTreeSet<usize>),
        steps: &mut usize,
    ) -> Option<bool> {
        let this = self.nodes[ty].ty;
        // Those of the type that ask for it, which others may name.
        let names: Vec<(&str, bool)> = (0..this.instances.len())
            .filter_map(|one| {
                let how = self.reaches(ty, one, (wanted, inside), steps)?;
                Some((this.instances[one].id.as_str(), how.here))
            })
            .collect();
        let mut before = asks.below(ty, false, |place| place < this.seq.len() + turn);
        // What is read before the type, or before a structure around it.
        let (mut left, mut around) = (vec![ty], BTreeSet::new());
        while let Some(one) = left.pop() {
            for (reader, place) in self.readers_of(one, true) {
                before.extend(asks.below(reader, false, |at| at < place));
                left.extend(around.insert(reader).then_some(reader));
            }
        }
        let mut found = None;
        for of in before.into_iter().filter(|of| *of != ty) {
            for (part, there) in self.nodes[of].ty.instances.iter().flat_map(written_with) {
                let mut parts = vec![part];
                while let Some(part) = parts.pop() {
                    *steps += 1;
                    parts.extend(part.parts());
                    let Expr::Member(base, name) = part else {
                        continue;
                    };
                    let Some((_, here)) = names.iter().find(|(id, _)| id == name) else {
                        continue;
                    };
                    if self.structure_at(of, base).is_none_or(|is| is == ty) {
                        found = Some(found.unwrap_or(true) && there && *here);
                    }
                }
            }
        }
        found
    }

    /// Works a computed instance out for what it is here to be kept: a
    /// number, or what bytes and strings are made of. One that may have no
    /// value is refused: Kaitai works it out again where it is asked for
    /// next, and reads the rest of the file whatever comes of it.
    fn keeps_what_it_is(&mut self, scope: &mut Scope, name: Expr) {
        match self.has_a_value(scope.ty, &name) {
            true => self.works_out(scope, name),
            false => self.refuse(scope, ELSEWHERE),
        }
    }

    fn works_out(&mut self, scope: &mut Scope, name: Expr) {
        let asked = match self.sort_here(scope, &name) {
            Sort::Bytes | Sort::Text => Expr::Member(Box::new(name), "length".into()),
            Sort::Structure(_) | Sort::Many(_) => return,
            Sort::Other => name,
        };
        self.num(scope, &asked);
    }

    /// Whether a value names the stream of the type, or that of a structure
    /// above it.
    fn is_stream_around(value: &Expr) -> bool {
        let names = chain(value).unwrap_or_default();
        let names = names.split_last().filter(|(last, _)| **last == "_io");
        names.is_some_and(|(_, above)| {
            let mut above = above.iter();
            above.all(|name| matches!(*name, "_parent" | "_root"))
        })
    }

    /// Whether a value of a type is one whatever the file says: it is made
    /// of constants, of its own fields that are always read, and of where
    /// its stream stands, by nothing that may fail.
    fn has_a_value(&self, ty: usize, value: &Expr) -> bool {
        let this = self.nodes[ty].ty;
        let (mut left, mut seen) = (vec![value], BTreeSet::new());
        while let Some(part) = left.pop() {
            match part {
                Expr::Int(_) | Expr::Str(_) | Expr::Bool(_) | Expr::EnumLit { .. } => {}
                Expr::Name(name) => match self.instance_named(ty, name) {
                    Some(index) => match &this.instances[index].body {
                        InstanceBody::Value {
                            value, cond: None, ..
                        } => left.extend(seen.insert(index).then_some(value)),
                        _ => return false,
                    },
                    None => {
                        let is = |attr: &&Attr| attr.id.as_deref() == Some(name);
                        let field = this.seq.iter().find(is);
                        if field.is_some_and(|attr| attr.cond.is_some() || attr.repeat.is_some()) {
                            return false;
                        }
                    }
                },
                Expr::Member(of, name) => match name.as_str() {
                    "pos" | "eof" | "size" if Self::is_stream_around(of) => {}
                    "to_s" | "length" => left.push(of),
                    _ => return false,
                },
                Expr::Binary(BinOp::Div | BinOp::Rem | BinOp::Shl | BinOp::Shr, of, by) => {
                    if !matches!(**by, Expr::Int(1..)) {
                        return false;
                    }
                    left.push(of);
                }
                Expr::Unary(..) | Expr::Binary(..) | Expr::Ternary(..) => left.extend(part.parts()),
                _ => return false,
            }
        }
        true
    }
}
