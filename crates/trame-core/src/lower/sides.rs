//! What is asked of a choice between two things that are no numbers:
//! `(big ? these : those)[i].size`.
//!
//! A plan has no array, no structure and no stream as a value, so neither
//! has it one of two of them. What an expression asks of one is a number,
//! and is asked of each side instead: `(big ? a : b).x` is
//! `big ? a.x : b.x`, whatever is asked, a member, an element, a method or
//! the thing seen as a type, and however many of them. The choice is then
//! one between two numbers, and nothing is asked of the side that is not
//! taken.
//!
//! A computed instance that is such a choice stands for it, under its own
//! condition: `one[1]`, when `one` is `big ? these : those`.
//!
//! Two lists of an expression are compared in the same way when one of them
//! is a choice (`lists_compared`).

use crate::expr::Expr;
use crate::model::{InstanceBody, Type};
use crate::plan::Num;

use super::Lowerer;
use super::reached::{WHOLE_MOVES, says_where};
use super::scope::Scope;
use super::strings::ALIASES;

impl Lowerer<'_> {
    /// What an expression asks of an element of a computed instance that
    /// chooses between two things. Nothing when it starts from no such
    /// instance.
    pub(super) fn of_named_choice(&mut self, scope: &mut Scope, whole: &Expr) -> Option<Num> {
        let ty = self.nodes[scope.ty].ty;
        let Expr::Name(name) = bottom(whole) else {
            return None;
        };
        let (value, cond) = computed(ty, name)?;
        // Through other computed instances, some at most.
        let mut start = bottom(value);
        for _ in 0..ALIASES {
            match start {
                Expr::Name(name) => start = bottom(computed(ty, name)?.0),
                _ => break,
            }
        }
        if !matches!(start, Expr::Ternary(..)) {
            return None;
        }
        // It is the one it was where it was first asked for.
        if says_where(start) || says_where(value) || cond.is_some_and(says_where) {
            return Some(self.bad(scope, WHOLE_MOVES));
        }
        let written = put(whole, bottom(whole), value);
        Some(self.expanded(scope, name, &written, cond))
    }

    /// The condition and the two sides of a choice between two things: one
    /// that an expression writes, or that the computed instance it names
    /// is. An instance that has a condition of its own is none here, nor is
    /// one that depends on where the stream is.
    pub(super) fn choice(&self, scope: &Scope, expr: &Expr) -> Option<(Expr, [Expr; 2])> {
        let ty = self.nodes[scope.ty].ty;
        let mut expr = expr;
        for _ in 0..=ALIASES {
            match expr {
                Expr::Ternary(cond, one, other) => {
                    let sides = [one, other].map(|side| Expr::clone(side));
                    return Some((Expr::clone(cond), sides));
                }
                Expr::Name(name) => match computed(ty, name)? {
                    (value, None) if !says_where(value) => expr = value,
                    _ => return None,
                },
                _ => return None,
            }
        }
        None
    }
}

/// The value of a computed instance of a type, and its condition. Nothing
/// for a name that is read, or given: a parameter or a field is found
/// before an instance.
pub(super) fn computed<'a>(ty: &'a Type, name: &str) -> Option<(&'a Expr, Option<&'a Expr>)> {
    let shadowed = ty.params.iter().any(|param| param.id == name)
        || ty.seq.iter().any(|attr| attr.id.as_deref() == Some(name));
    let instance = ty.instances.iter().find(|one| one.id == name)?;
    match &instance.body {
        InstanceBody::Value { value, cond, .. } if !shadowed => Some((value, cond.as_ref())),
        _ => None,
    }
}

/// What an expression takes a member, an element or a method of, or sees as
/// a type.
pub(super) fn under(expr: &Expr) -> Option<&Expr> {
    match expr {
        Expr::Member(base, _)
        | Expr::Index(base, _)
        | Expr::Cast(base, _)
        | Expr::Call(base, ..) => Some(base),
        _ => None,
    }
}

/// What a chain of members, elements and methods starts from.
pub(super) fn bottom(mut expr: &Expr) -> &Expr {
    while let Some(base) = under(expr) {
        expr = base;
    }
    expr
}

/// The same chain, with something else in the place of `of`, which is what
/// it starts from or a part of it.
pub(super) fn put(expr: &Expr, of: &Expr, instead: &Expr) -> Expr {
    if std::ptr::eq(expr, of) {
        return instead.clone();
    }
    let again = |base: &Expr| Box::new(put(base, of, instead));
    match expr {
        Expr::Member(base, name) => Expr::Member(again(base), name.clone()),
        Expr::Index(base, index) => Expr::Index(again(base), index.clone()),
        Expr::Cast(base, written) => Expr::Cast(again(base), written.clone()),
        Expr::Call(base, name, args) => Expr::Call(again(base), name.clone(), args.clone()),
        _ => instead.clone(),
    }
}

/// What is asked of one of two things, by a condition, as the same asked of
/// each: `(big ? a : b).size` is `big ? a.size : b.size`. Nothing for any
/// other expression.
pub(super) fn spread(expr: &Expr) -> Option<Expr> {
    under(expr)?;
    let Expr::Ternary(cond, one, other) = bottom(expr) else {
        return None;
    };
    let start = bottom(expr);
    let [one, other] = [one, other].map(|side| Box::new(put(expr, start, side)));
    Some(Expr::Ternary(cond.clone(), one, other))
}
