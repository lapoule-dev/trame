//! Lists of floats that an expression makes: `[1.5, x].max`.
//!
//! A list is one of floats when one of its elements is: the integers beside
//! it are then the nearest floats, as in an operation with a float. What is
//! asked of such a list is asked as of a list of integers, by the same
//! rules: every element is worked out, as Kaitai builds the list before it
//! asks anything of it, and one that is not there is no match.
//!
//! What is not a number stands nowhere among others: a list of several
//! floats one of which is none has no least and no greatest. A list of one
//! element is that element, whatever it is.

use crate::expr::Expr;
use crate::plan::build::{num, set, slot};
use crate::plan::{Num, NumOp};

use super::Lowerer;
use super::array_values::{Extreme, missing, worked_alone};
use super::floats::{Nature, worked};
use super::lists::at_place;
use super::scope::Scope;

/// Which one float of a list is asked for.
enum Asked<'e> {
    At(&'e Expr),
    First,
    Last,
    Extreme(Extreme),
}

impl Asked<'_> {
    /// What an expression asks of the list `base` that it names first.
    fn of(expr: &Expr) -> Option<(&Expr, Asked<'_>)> {
        match expr {
            Expr::Index(base, at) => Some((base, Asked::At(at))),
            Expr::Member(base, name) => {
                let asked = match name.as_str() {
                    "first" => Asked::First,
                    "last" => Asked::Last,
                    name => Asked::Extreme(Extreme::asked_by(name)?),
                };
                Some((base, asked))
            }
            _ => None,
        }
    }
}

impl Lowerer<'_> {
    /// The float that an expression asks of a list that an expression makes.
    /// Nothing when it asks none of one.
    pub(super) fn float_listed(&mut self, scope: &mut Scope, expr: &Expr) -> Option<Num> {
        let (base, asked) = Asked::of(expr)?;
        let place = match asked {
            Asked::At(at) => Some(at),
            _ => None,
        };
        let items = self.listed_for(scope, base, place)?;
        if self.nature_here(scope, base) != Nature::Floats {
            return None;
        }
        let at = match asked {
            Asked::At(at) => match self.constant(scope.ty, at) {
                Some(at) => usize::try_from(at).ok(),
                None => {
                    let at = self.num(scope, at);
                    let items = self.reals(scope, &items, None);
                    return Some(at_place(scope, items, at));
                }
            },
            Asked::First => Some(0),
            Asked::Last => items.len().checked_sub(1),
            Asked::Extreme(extreme) => {
                let items = self.reals(scope, &items, None);
                return Some(extreme_of(scope, items, extreme));
            }
        };
        let Some(at) = at.filter(|at| *at < items.len()) else {
            return Some(missing(scope));
        };
        let mut items = self.reals(scope, &items, Some(at));
        Some(items.swap_remove(at))
    }

    /// The numbers of a list of floats. When one alone is asked for, the
    /// others are worked out for that they may not be there.
    fn reals(&mut self, scope: &mut Scope, items: &[Expr], one: Option<usize>) -> Vec<Num> {
        let mut spare = None;
        let mut reals = Vec::new();
        for (place, item) in items.iter().enumerate() {
            let real = self.real(scope, item);
            if one.is_some_and(|one| one != place) {
                worked_alone(scope, &mut spare, real.clone());
            }
            reals.push(real);
        }
        reals
    }
}

/// The least or the greatest of floats: a constant when all of them are.
fn extreme_of(scope: &mut Scope, items: Vec<Num>, extreme: Extreme) -> Num {
    let several = items.len() > 1;
    let mut items = items.into_iter();
    let mut best = items.next().unwrap_or(num(0));
    // The slots that keep the best so far and the float beside it.
    let mut slots = None;
    for item in items {
        if let (Num::Const(_), Num::Const(_)) = (&best, &item) {
            let takes = extreme.floats(&item, &best) == num(1);
            best = if takes { item } else { best };
            continue;
        }
        let (kept, one) = *slots.get_or_insert_with(|| (scope.borrow(), scope.borrow()));
        if best != slot(kept) {
            scope.before.push(set(kept, best));
        }
        scope.before.push(set(one, item));
        let moved = (slot(one) - slot(kept)) * extreme.floats(&slot(one), &slot(kept));
        best = slot(kept);
        scope.before.push(set(kept, slot(kept) + moved));
    }
    if several {
        let known = worked(NumOp::FEq, best.clone(), best.clone());
        if known != num(1) {
            scope.demand(known, Vec::new());
        }
    }
    best
}
