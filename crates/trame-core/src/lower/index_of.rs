//! Where a byte is in bytes: `b.index_of(3)`.
//!
//! What is kept of bytes that are read is where they start and how many
//! they are, as for a comparison (`compared`). The byte is looked for
//! where the expression is written, by a loop along the bytes that stops
//! at the first one that is the number asked for: one step of the run for
//! each byte it passes, and a slot that is given back after. Nothing is
//! kept for it where the bytes are read.
//!
//! Bytes that a description writes, or makes of a list (`[n, 3]`), have
//! their items compared with the number one by one. A list is bytes for
//! Kaitai when what its items are says that each fits one: of any other
//! it asks no place, and neither is one asked here.
//!
//! Kaitai's guide has no word of this method. Its runtimes give the place
//! of the first such byte, from 0, and -1 where there is none. What is
//! taken here where they do not agree is that a number that no byte holds
//! is nowhere in the bytes: -1 too. Of bytes that were not read, their
//! `if` not holding, nothing is asked: no match, only where it is.

use crate::expr::Expr;
use crate::model::{Instance, InstanceBody, What};
use crate::plan::Num;
use crate::plan::build::{at, case, check, many, num, peek, seq, set, skip, slot, switch_or};

use super::Lowerer;
use super::cases::once;
use super::compared::{BEGIN, BYTES};
use super::floats::Nature;
use super::scope::Scope;
use super::strings::{ALIASES, Named};
use super::unsigned::Span;

impl Lowerer<'_> {
    /// The place of the first byte that is a number, in bytes that are
    /// read, here or in a structure that is named, or that are made of a
    /// list. Nothing for what is not bytes.
    pub(super) fn index_of(
        &mut self,
        scope: &mut Scope,
        bytes: &Expr,
        wanted: &Expr,
    ) -> Option<Num> {
        if let Some(items) = self.list_of_bytes(scope, bytes) {
            return Some(self.index_among(scope, &items, wanted));
        }
        if self.text_held(scope, bytes) != Some("bytes") {
            return None;
        }
        let asked = |name: &str| Expr::Member(Box::new(bytes.clone()), name.into());
        let size = self.num(scope, &asked(BYTES));
        if let Some(fixed) = self.bytes_written(scope, bytes) {
            let items: Vec<Expr> = fixed.iter().map(|item| Expr::Int((*item).into())).collect();
            return Some(self.index_among(scope, &items, wanted));
        }
        let start = self.num(scope, &asked(BEGIN));
        scope.demand(start.clone().is_not(0), Vec::new());
        let wanted = self.num(scope, wanted);
        let wanted = once(scope, wanted);
        let found = scope.borrow();
        let base = start.clone() - 1;
        let round = seq([
            check(Num::Left.is_not(0)),
            check(peek(0).is_not(wanted)),
            skip(1),
        ]);
        // The loop stops at the byte, or at the end of the bytes.
        let place = set(found, Num::Pos - base.clone());
        let stopped = switch_or(Num::Left, [case(0, set(found, -1))], place);
        let looked = at(base.clone(), base + size, seq([many(round), stopped]));
        scope
            .before
            .push(switch_or(start, [case(0, set(found, -1))], looked));
        Some(slot(found))
    }

    /// The items of a list that is bytes: each is a number that a byte
    /// holds, whatever is read. Nothing for any other list, for one that is
    /// seen as an array, and for one of no item that is not said to be
    /// bytes.
    pub(super) fn list_of_bytes(&mut self, scope: &Scope, list: &Expr) -> Option<Vec<Expr>> {
        let items = self.listed(scope, list)?;
        if self.seen_as_array(scope, list) {
            return None;
        }
        let each = match items.is_empty() {
            true => match self.nature_here(scope, list) {
                Nature::Integers(span) => span.within(Span::BYTE),
                _ => false,
            },
            false => items.iter().all(|item| self.is_byte(scope, item)),
        };
        each.then_some(items)
    }

    /// Whether an expression is a number that a byte holds, whatever is
    /// read.
    fn is_byte(&mut self, scope: &Scope, expr: &Expr) -> bool {
        match expr {
            Expr::Ternary(_, one, other) => self.is_byte(scope, one) && self.is_byte(scope, other),
            _ if self.byte_of_bytes(scope, expr) => true,
            _ => match self.nature_here(scope, expr) {
                Nature::Integer(span) => span.within(Span::BYTE),
                _ => false,
            },
        }
    }

    /// Whether a list is seen as an array of a type, where it is written or
    /// by a computed instance that it is named through.
    fn seen_as_array(&self, scope: &Scope, list: &Expr) -> bool {
        let mut list = list;
        for _ in 0..=ALIASES {
            let name = match list {
                Expr::Cast(_, written) => return written.ends_with("[]"),
                Expr::Name(name) => name,
                _ => return false,
            };
            let mut instances = self.nodes[scope.ty].ty.instances.iter();
            match instances.find(|one| one.id == *name) {
                Some(Instance {
                    body: InstanceBody::Value { value, .. },
                    ..
                }) => list = value,
                _ => return false,
            }
        }
        false
    }

    /// Whether an expression is one of the bytes of bytes that it names.
    fn byte_of_bytes(&self, scope: &Scope, expr: &Expr) -> bool {
        let of = match expr {
            Expr::Index(of, _) => of,
            Expr::Member(of, name) if matches!(name.as_str(), "first" | "last" | "min" | "max") => {
                of
            }
            _ => return false,
        };
        self.text_held(scope, of) == Some("bytes")
    }

    /// The place of a number among the items of a list, each of which is worked out.
    fn index_among(&mut self, scope: &mut Scope, items: &[Expr], wanted: &Expr) -> Num {
        let wanted = self.num(scope, wanted);
        let wanted = once(scope, wanted);
        let found = scope.borrow();
        scope.before.push(set(found, -1));
        // The first is the last to say.
        for (place, item) in items.iter().enumerate().rev() {
            let here = self.num(scope, item).is(wanted.clone());
            let nearer = here * (num(place as i64) - slot(found));
            scope.before.push(set(found, slot(found) + nearer));
        }
        slot(found)
    }

    /// The bytes that a field reads when the description writes them.
    pub(super) fn bytes_written(&self, scope: &Scope, bytes: &Expr) -> Option<Vec<u8>> {
        let attr = match self.text_named(scope, bytes, ALIASES) {
            Some(Named::Read(place, _)) => self.attr_at(scope.ty, place),
            Some(Named::Fixed(_)) => return None,
            None => self.field_held(scope, bytes)?.1,
        };
        match &attr.what {
            What::Magic(fixed) => Some(fixed.clone()),
            _ => None,
        }
    }
}
