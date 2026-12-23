//! What a type is handed that is no number: a structure, a stream, or an
//! array.
//!
//! Kaitai's guide says that a parameter may be of a user type, `struct`
//! for any of them, or `io` for a stream (section 7.10), and that a stream
//! is had by asking a structure for its `_io` (sections 5.5 and 6.1). Its
//! test suite hands a structure on to a third type, sees a `struct` as the
//! type it is, and reads as many bytes as the stream it is handed has.
//!
//! A rule takes numbers and keeps numbers: nothing of it holds a structure.
//! So a parameter that is handed whole has a slot that holds nothing, and
//! what its type asks of it (`header.len`, `stream.size`, `blocks[0].foo`)
//! is a number that the rule takes after its parameters, as it takes what
//! it asks of the structures above it. Whoever reads the type works that
//! number out, with the argument in place of the name of the parameter:
//! handed `first`, a type that asks for `header.len` is given `first.len`.
//! The argument itself is worked out nowhere.
//!
//! All else follows from what an expression already means where the
//! argument is written:
//!
//! - a parameter handed on to another type is asked there for what that
//!   type asks, and its own type asks whoever handed it;
//! - a member that is a structure, an instance, a cast (`as<block>`), the
//!   stream of the structure (`_io.size`) are what they are of the
//!   argument;
//! - a stream that is handed is where it starts and how many bytes it
//!   has: an instance may be read in it (`io: stream`);
//! - an array is its size and those of its elements that are named by a
//!   place written out (`blocks[1]`, `blocks.last`); of a list written out,
//!   such an element is the one written there;
//! - seen from outside, a parameter of a structure is a value that the
//!   structure gives back, as a field of it is.
//!
//! What a parameter declares is not compared with what it is handed: a
//! member is asked of the structure that is handed, whatever its type.
//!
//! Where a stream stands (`pos`, `eof`) is another matter, since it changes
//! as the stream is read, and a type asks when it is read, which is after
//! the answer is worked out for it. Where the stream that is handed is one
//! that the structure which hands it, or a structure above, still reads,
//! its place is refused by name.

use crate::expr::Expr;
use crate::model::{Param, ValueType};
use crate::plan::Num;
use crate::plan::build::num;

use super::Lowerer;
use super::paths::{anchor, chain};
use super::rules::MAX_KEPT;
use super::scope::Scope;

/// Where a stream stands, asked by a structure that is handed it, while
/// the stream may still be read.
const MOVING: &str = "expr/place in a stream that is still read, asked from another structure";

/// Through how many names and places a member of a parameter is asked, at
/// most. A type that hands itself a member of its parameter (`next(p.next)`)
/// asks for one name more each time everything is written, and its rule
/// would keep a number for each: as many names as a rule keeps numbers is
/// where that stops.
pub const MAX_NAMES: usize = MAX_KEPT;

/// What stands in [`Scope::expanding`] while a type is told where a stream
/// that it is handed stands. No field has such a name.
const PLACED: &str = "where a handed stream stands";

/// Whether a parameter is handed whole, and not as a number: a structure,
/// a stream, or an array.
fn whole(param: &Param) -> bool {
    let whole = |ty: &ValueType| {
        matches!(
            ty,
            ValueType::User(_) | ValueType::Struct | ValueType::Io | ValueType::Array(_)
        )
    };
    param.ty.as_ref().is_some_and(whole)
}

impl Lowerer<'_> {
    /// Whether a name is that of a parameter of a type that is handed
    /// whole.
    pub(super) fn takes_whole(&self, ty: usize, name: &str) -> bool {
        let mut params = self.nodes[ty].ty.params.iter();
        params.any(|param| param.id == name && whole(param))
    }

    /// What a call hands for a parameter: the number the argument is, or
    /// nothing for one that is handed whole.
    pub(super) fn argument(&mut self, scope: &mut Scope, param: &Param, arg: &Expr) -> Num {
        match whole(param) {
            true => num(0),
            false => self.num(scope, arg),
        }
    }

    /// A member that is asked of a parameter handed whole, in the type
    /// that has the parameter, or nothing when it is asked of anything
    /// else. Where a stream that may still be read stands is refused here
    /// while it is worked out for a type that is handed the stream.
    pub(super) fn of_whole(&mut self, scope: &mut Scope, asked: &Expr) -> Option<Num> {
        if moves(asked) && scope.expanding.iter().any(|one| one == PLACED) {
            return Some(self.bad(scope, MOVING));
        }
        let whole = self.takes_whole(scope.ty, anchor(asked));
        whole.then(|| self.of_parameter(scope, asked))
    }

    /// A number asked of a parameter that is handed whole, in the type
    /// that has the parameter: the rule is given it. Asking is what makes
    /// callers work it out, the next time everything is written. It is
    /// asked through [`MAX_NAMES`] names at most.
    pub(super) fn of_parameter(&mut self, scope: &mut Scope, asked: &Expr) -> Num {
        if steps(asked) > MAX_NAMES {
            let construct =
                format!("expr/member of a parameter, through more than {MAX_NAMES} names");
            return self.bad(scope, construct);
        }
        self.need(scope, asked.clone())
    }

    /// What a type asks of a parameter handed whole, worked out by the
    /// field that reads the type: `need` is the value as the type writes
    /// it, and `args` what the field hands.
    pub(super) fn of_argument(
        &mut self,
        scope: &mut Scope,
        callee: usize,
        args: &[Expr],
        need: &Expr,
    ) -> Num {
        let params = self.nodes[callee].ty.params.iter();
        let mut handed = params
            .zip(args)
            .filter(|(param, _)| param.id == anchor(need));
        let written = handed
            .next()
            .map_or_else(|| need.clone(), |(_, arg)| put(arg, need));
        if stands(&written).is_none() {
            return self.handed(scope, callee, need, &written);
        }
        // The type asks when it is read, which is after this is worked
        // out: a stream that is read until then has moved. What was worked
        // out for another value was not looked at for that.
        let known = std::mem::take(&mut scope.handed);
        scope.expanding.push(PLACED.into());
        let value = self.handed(scope, callee, need, &written);
        scope.expanding.pop();
        scope.handed = known;
        value
    }
}

/// What a type asks of a parameter, as whoever hands the parameter writes
/// it: the argument in place of the name. Of a list written out, the
/// size, the first and the last element, and the element at a place
/// written out are what is written there.
fn put(arg: &Expr, need: &Expr) -> Expr {
    match need {
        Expr::Member(base, name) => match (put(arg, base), name.as_str()) {
            (Expr::Array(items), "size") => Expr::Int(items.len() as i128),
            (Expr::Array(mut items), "first") if !items.is_empty() => items.swap_remove(0),
            (Expr::Array(mut items), "last") if !items.is_empty() => {
                items.swap_remove(items.len() - 1)
            }
            (base, _) => Expr::Member(Box::new(base), name.clone()),
        },
        Expr::Index(base, index) => match (put(arg, base), &**index) {
            (Expr::Array(mut items), Expr::Int(at))
                if usize::try_from(*at).is_ok_and(|at| at < items.len()) =>
            {
                items.swap_remove(*at as usize)
            }
            (base, _) => Expr::Index(Box::new(base), index.clone()),
        },
        _ => arg.clone(),
    }
}

/// Through how many names and places an expression asks.
fn steps(expr: &Expr) -> usize {
    let (mut count, mut expr) = (0, expr);
    while let Expr::Member(base, _) | Expr::Index(base, _) = expr {
        (count, expr) = (count + 1, base);
    }
    count
}

/// What an expression asks `pos` or `eof` of, when it asks that of
/// anything, whatever it then asks of the answer (`stream.eof.to_i`): a
/// stream, unless a field has such a name.
fn stands(expr: &Expr) -> Option<&Expr> {
    match expr {
        Expr::Member(of, name) if matches!(name.as_str(), "pos" | "eof") => Some(of),
        Expr::Member(of, _) => stands(of),
        _ => None,
    }
}

/// Whether an expression asks where a stream stands that the structure
/// which asks, or one above it, may still read: its own, or that of a
/// structure above.
fn moves(asked: &Expr) -> bool {
    let above = |name: &&str| matches!(*name, "_parent" | "_root");
    let names = stands(asked).and_then(chain);
    let stream = names.as_deref().and_then(<[&str]>::split_last);
    stream.is_some_and(|(last, of)| *last == "_io" && of.iter().all(above))
}
