//! An element of a list written out: `[4, 2, 18][kind]`.
//!
//! A description writes a table as a list and takes one element of it,
//! by a number that is read. A plan has no list: the element is the sum
//! of all of them, each counted only at the place that is asked for.
//!
//! Kaitai builds the list before it takes an element of it. So every
//! element is worked out, and one that cannot be is an error whichever is
//! asked for. A place that the list does not have, below zero or past its
//! end, is an error too: no match here, where the element is used.
//!
//! A list of nothing but bytes written as numbers is bytes for Kaitai, and
//! is left to what reads the elements of bytes.

use crate::expr::Expr;
use crate::plan::Num;
use crate::plan::build::num;

use super::Lowerer;
use super::scope::Scope;

impl Lowerer<'_> {
    /// The element of a list written out that is at a place.
    pub(super) fn written_out(&mut self, scope: &mut Scope, items: &[Expr], at: &Expr) -> Num {
        let at = self.num(scope, at);
        let items: Vec<Num> = items.iter().map(|item| self.num(scope, item)).collect();
        at_place(scope, items, at)
    }
}

/// The one of these numbers that is at a place, whose 64 bits it keeps
/// whatever they stand for. It is no match where there is none.
pub(super) fn at_place(scope: &mut Scope, items: Vec<Num>, at: Num) -> Num {
    let within = at.clone().at_least(0) & at.clone().below(items.len() as i64);
    scope.demand(within, Vec::new());
    let asked = |(place, item): (usize, Num)| item * at.clone().is(place as i64);
    sum(items.into_iter().enumerate().map(asked).collect())
}

/// The sum of numbers, by halves: a plan nests a number only so deep, and
/// a list may be long.
fn sum(mut terms: Vec<Num>) -> Num {
    while terms.len() > 1 {
        let mut pairs = terms.into_iter();
        let mut halved = Vec::new();
        while let Some(one) = pairs.next() {
            halved.push(match pairs.next() {
                Some(other) => one + other,
                None => one,
            });
        }
        terms = halved;
    }
    terms.pop().unwrap_or(num(0))
}
