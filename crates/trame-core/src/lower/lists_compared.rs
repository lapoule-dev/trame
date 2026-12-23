//! Two lists of an expression compared, or put in order:
//! `[n, 3] == [2, 3]`.
//!
//! A list has no place in a plan, and how many items each side has is
//! known as it is written: the two are compared item by item, each pair as
//! the two would be if they stood alone. So numbers are the numbers they
//! are, floats are floats beside an integer too, and an item that cannot
//! be compared with the one beside it is refused by the name that has.
//!
//! Kaitai builds a list before it compares it: every item of both sides is
//! worked out, those past the end of the shorter side among them, and one
//! that cannot be is no match.
//!
//! In Kaitai a list whose items are bytes is bytes, and two of them are
//! compared as bytes are: in the order of the first items that differ, a
//! list that another starts with before it. A list of larger numbers is an
//! array there, and its compiler compares no arrays. What is taken here is
//! that such lists are compared and put in order as lists of bytes are. Of
//! a list with an item that is not a number, only `!=` holds.

use std::cmp::Ordering;

use crate::expr::{BinOp, Expr};
use crate::plan::build::{num, set, slot};
use crate::plan::{Num, NumOp};

use super::Lowerer;
use super::array_values::worked_alone;
use super::floats::{Nature, worked};
use super::scope::Scope;
use super::strings::ALIASES;

/// What the slot of an order holds once two items differ: that the first
/// comes before the second, or that it does not. 0 while they are the same.
const BEFORE: i64 = 1;
const NOT_BEFORE: i64 = 2;

/// How two items beside each other are compared.
#[derive(Clone, Copy)]
enum Asked {
    Same,
    Before,
}

impl Lowerer<'_> {
    /// Two lists compared or put in order, each written out or named by a
    /// computed instance. Nothing when one of the two sides is no list, and
    /// for two that are bytes already known here.
    pub(super) fn lists_compared(
        &mut self,
        scope: &mut Scope,
        op: BinOp,
        a: &Expr,
        b: &Expr,
    ) -> Option<Num> {
        let (ordered, same) = match op {
            BinOp::Eq | BinOp::Ne => (false, true),
            BinOp::Lt | BinOp::Gt => (true, false),
            BinOp::Le | BinOp::Ge => (true, true),
            _ => return None,
        };
        if let Some(either) = self.sides_compared(scope, op, a, b) {
            return Some(self.num(scope, &either));
        }
        let (mut first, mut second) = (self.listed(scope, a)?, self.listed(scope, b)?);
        let known = |side| self.text_named(scope, side, ALIASES).is_some();
        if known(a) && known(b) {
            return None;
        }
        if let BinOp::Gt | BinOp::Ge = op {
            std::mem::swap(&mut first, &mut second);
        }
        // An integer in a list that has a float is a float.
        let mut floats = |side| self.nature_here(scope, side) == Nature::Floats;
        let floats = floats(a) || floats(b);
        let shared = first.len().min(second.len());
        let mut alone = None;
        for item in first[shared..].iter().chain(&second[shared..]) {
            let item = match floats {
                true => self.real(scope, item),
                false => self.num(scope, item),
            };
            worked_alone(scope, &mut alone, item);
        }
        let how = scope.borrow();
        scope.before.push(set(how, 0));
        for pair in first.iter().zip(&second) {
            let differ = self.item_beside(scope, pair, Asked::Same, floats).is(0);
            let stands = match ordered {
                true => {
                    let before = self.item_beside(scope, pair, Asked::Before, floats);
                    num(NOT_BEFORE) - before * (NOT_BEFORE - BEFORE)
                }
                false => num(NOT_BEFORE),
            };
            // The first items that differ are the ones that say.
            let open = slot(how).is(0);
            scope
                .before
                .push(set(how, slot(how) + open * differ * stands));
        }
        // Once every item they share is the same, their sizes say.
        let ended = match (first.len().cmp(&second.len()), ordered) {
            (Ordering::Less, ordered) => ordered,
            (Ordering::Equal, _) => same,
            (Ordering::Greater, _) => false,
        };
        let ended = match ended {
            true => slot(how).is(0),
            false => num(0),
        };
        let holds = match ordered {
            true => slot(how).is(BEFORE) | ended,
            false => ended,
        };
        Some(match op {
            BinOp::Ne => holds.is(0),
            _ => holds,
        })
    }

    /// Two lists one of which is one of two, by a condition, as each of
    /// these compared. Nothing when none is, or when something else is
    /// compared.
    fn sides_compared(&self, scope: &Scope, op: BinOp, a: &Expr, b: &Expr) -> Option<Expr> {
        let of = |a, b| Box::new(Expr::Binary(op, Box::new(a), Box::new(b)));
        if !(self.is_list(scope, a, ALIASES) && self.is_list(scope, b, ALIASES)) {
            return None;
        }
        let (cond, [one, other]) = match self.choice(scope, a) {
            Some((cond, sides)) => (cond, sides.map(|side| of(side, b.clone()))),
            None => {
                let (cond, sides) = self.choice(scope, b)?;
                (cond, sides.map(|side| of(a.clone(), side)))
            }
        };
        Some(Expr::Ternary(Box::new(cond), one, other))
    }

    /// Whether an expression is a list that an expression makes, or one of
    /// two, through `left` choices at most.
    fn is_list(&self, scope: &Scope, expr: &Expr, left: usize) -> bool {
        match (self.choice(scope, expr), left.checked_sub(1)) {
            (None, _) => self.listed(scope, expr).is_some(),
            (Some((_, [one, other])), Some(left)) => {
                self.is_list(scope, &one, left) && self.is_list(scope, &other, left)
            }
            (Some(_), None) => false,
        }
    }

    /// Whether two items beside each other are the same, or the first is
    /// before the second: as `floats`, or as what they are.
    fn item_beside(
        &mut self,
        scope: &mut Scope,
        (one, other): (&Expr, &Expr),
        asked: Asked,
        floats: bool,
    ) -> Num {
        let (op, of_floats) = match asked {
            Asked::Same => (BinOp::Eq, NumOp::FEq),
            Asked::Before => (BinOp::Lt, NumOp::FLt),
        };
        if floats {
            let (one, other) = (self.real(scope, one), self.real(scope, other));
            return worked(of_floats, one, other);
        }
        let [one, other] = [one, other].map(|item| Box::new(item.clone()));
        self.num(scope, &Expr::Binary(op, one, other))
    }
}
