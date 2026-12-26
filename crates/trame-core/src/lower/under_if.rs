//! Computed instances with an `if`, where something is asked of them.
//!
//! What a computed instance stands for is known from the description, and
//! what is asked of it is asked of that: a member of a structure, an element
//! of an array, a method. Its `if` counts all the same: where it says no,
//! Kaitai has nothing, and anything asked of nothing is an error. So the
//! `if` of each instance that an expression is found through is demanded
//! where the expression is worked out: where one says no, there is no
//! match. So is there for a member of a structure that was not read, which
//! is written before anything is lowered (see `absent`).
//!
//! Bytes and strings are compared all the same: those whose `if` says no are
//! equal to nothing, as those that were not read. The languages of Kaitai do
//! not agree there: some say that they are not equal, others stop.
//!
//! A list of lists is made with one that is not there as well as with the
//! others: that one is nowhere, which is no fault until it is asked for or
//! handed.
//!
//! A computed instance that is a number is nothing where its `if` says no,
//! as any other, and that is written before anything is lowered (see
//! `absent`). What is lowered of it is the number that it would be, whatever
//! its `if` says. Its size asks nothing of it either: the description alone
//! says it.

use crate::expr::Expr;
use crate::plan::Num;

use super::Lowerer;
use super::compared::{BEGIN, BYTES};
use super::instances::circular;
use super::lists_handed::HANDED;
use super::paths::WHICH;
use super::reached::as_it_was;
use super::scope::Scope;
use super::sides::{bottom, computed, under};
use super::strings::ALIASES;
use super::unsigned::HIGH;
use super::values::IN_UTF8;

impl Lowerer<'_> {
    /// Demands the `if` of each computed instance that a member, an element
    /// or a method is found through. Gives why it cannot be, for one whose
    /// `if` asks for the instance itself.
    pub(super) fn found_through(
        &mut self,
        scope: &mut Scope,
        expr: &Expr,
    ) -> Result<(), &'static str> {
        if under(expr).is_none() || is_compared(expr) || is_of_a_size(expr) {
            return Ok(());
        }
        let ty = self.nodes[scope.ty].ty;
        let mut from = bottom(expr);
        for _ in 0..=ALIASES {
            let Expr::Name(name) = from else { break };
            let Some((value, cond)) = computed(ty, name) else {
                break;
            };
            if let Some(cond) = cond {
                // It says no where the instance was first asked for: one that
                // is kept, bytes or a string, is nowhere then.
                let kept = self.is_kept(scope, name) && self.is_value(scope, from).is_some();
                let holds = match kept {
                    true => self.place_of(scope, from).0,
                    false => self.its_if(scope, name, &as_it_was(cond, name))?,
                };
                scope.demand(holds, Vec::new());
            }
            from = bottom(value);
        }
        Ok(())
    }

    /// The `if` of an instance. Gives why it cannot be worked out, for one
    /// that asks for the instance itself.
    pub(super) fn its_if(
        &mut self,
        scope: &mut Scope,
        id: &str,
        cond: &Expr,
    ) -> Result<Num, &'static str> {
        if let Some(construct) = circular(&scope.expanding, id) {
            return Err(construct);
        }
        scope.expanding.push(id.to_string());
        let holds = self.num(scope, cond);
        scope.expanding.pop();
        Ok(holds)
    }
}

/// Whether an expression is a size, or is asked of one.
fn is_of_a_size(mut expr: &Expr) -> bool {
    loop {
        if matches!(expr, Expr::Member(_, name) if name == "_sizeof") {
            return true;
        }
        match under(expr) {
            Some(base) => expr = base,
            None => return false,
        }
    }
}

/// Whether an expression asks what a comparison needs of bytes or of a
/// string that is named, which constant it is or where it is, where a list
/// is that is handed, or the high part of a number. One that is not there
/// has an answer: it is none of them, and is nowhere, and a number all the
/// same.
fn is_compared(expr: &Expr) -> bool {
    let named = |of: &Expr| match of {
        Expr::Member(of, name) if name == IN_UTF8 => matches!(**of, Expr::Name(_)),
        _ => matches!(of, Expr::Name(_)),
    };
    let asked = |name: &str| matches!(name, WHICH | BEGIN | BYTES | HANDED | HIGH);
    matches!(expr, Expr::Member(of, name) if asked(name) && named(of))
}
