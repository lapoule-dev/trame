//! Computed instances that are asked for in their turn.
//!
//! Whoever writes the data asks for every instance once everything is read,
//! in the order they are written, the computed ones as those that are read.
//! One that depends on where the stream is stands where that left it, unless
//! something asked for it before. A plan works a computed one out where
//! something names it, and that may be from the bytes of an instance that is
//! written after it: it is worked out before the plan goes there, and kept.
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
use super::values::Sort;
use super::wandering::ELSEWHERE;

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
                First::AtLast if !passed => {}
                // The stream stands there as it does in its turn, or that is
                // refused where the field outside asks.
                _ if passed => self.keeps_what_it_is(scope, name(before)),
                _ => self.refuse(scope, ELSEWHERE),
            }
        }
        first
    }

    /// Works a computed instance out for what it is here to be kept: a
    /// number, or what bytes and strings are made of. One that may have no
    /// value is refused: Kaitai works it out again where it is asked for
    /// next, and reads the rest of the file whatever comes of it.
    fn keeps_what_it_is(&mut self, scope: &mut Scope, name: Expr) {
        let asked = match self.sort_here(scope, &name) {
            _ if !self.has_a_value(scope.ty, &name) => return self.refuse(scope, ELSEWHERE),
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
