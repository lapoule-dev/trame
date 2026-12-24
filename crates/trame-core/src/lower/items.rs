//! What is asked of an item of a list that an expression makes:
//! `[[n, 300], [n, 400]][0][1]`, `[one, two][k].size`.
//!
//! An item is what the description writes at its place, so what is asked
//! of it is asked of that: `[[n, 300], [n, 400]][0][1]` is `[n, 300][1]`.
//! Kaitai builds a list before it takes an item of it, so the others are
//! worked out too, and one that cannot be is no match.
//!
//! At a place that is worked out, each item is asked the same, but only
//! where it is the one at that place: what the others have no answer to is
//! no fault. A place that the list does not have is no match.
//!
//! What is asked may be a number, a float, or where bytes, a string or a
//! list are. Which item of a list of bytes or of strings is taken is known
//! without asking each what it is asked ([`elements`](super::elements)),
//! and so is which of a list of numbers ([`lists`](super::lists)): these
//! are left to them.

use crate::expr::Expr;
use crate::plan::Num;
use crate::plan::build::{set, slot};

use super::Lowerer;
use super::array_values::missing;
use super::cases::once;
use super::scope::Scope;
use super::sides::{put, under};
use super::values::{Place, Sort};

/// Which item of a list is taken.
enum At {
    /// The one at a place that is written, if the list has it.
    Written(Option<usize>),
    Worked(Expr),
}

/// An item that something is asked of.
pub(super) struct Item {
    items: Vec<Expr>,
    at: At,
    /// What is asked, as it is asked of each item.
    asked: Vec<Expr>,
}

/// Whether what follows an item is a member that no description writes:
/// what is asked of the item itself.
fn of_itself(whole: &Expr, item: &Expr) -> bool {
    matches!(whole, Expr::Member(of, name) if name.contains(' ') && std::ptr::eq(&**of, item))
}

impl Lowerer<'_> {
    /// The item that an expression asks something of. Nothing for anything
    /// else, nor for an item alone.
    pub(super) fn item_asked(&self, scope: &Scope, whole: &Expr) -> Option<Item> {
        let mut item = under(whole)?;
        let (items, at) = loop {
            let taken = match item {
                Expr::Index(list, at) => Some((list, Some(at))),
                Expr::Member(list, name) if matches!(name.as_str(), "first" | "last") => {
                    Some((list, None))
                }
                _ => None,
            };
            if let Some((list, at)) = taken
                && let Some(items) = self.listed_for(scope, list, at.map(|at| &**at))
            {
                break (items, at);
            }
            item = under(item)?;
        };
        let at = match (item, at) {
            (Expr::Member(_, name), _) if name == "last" => At::Written(items.len().checked_sub(1)),
            (_, None) => At::Written(Some(0)),
            (_, Some(at)) => match self.constant(scope.ty, at) {
                Some(at) => At::Written(usize::try_from(at).ok()),
                None if of_itself(whole, item) => return None,
                None => match self.sort_here(scope, item) {
                    Sort::Structure(_) | Sort::Many(_) => At::Worked(Expr::clone(at)),
                    _ => return None,
                },
            },
        };
        let asked = items.iter().map(|one| put(whole, item, one)).collect();
        Some(Item { items, at, asked })
    }

    /// The number that is asked of an item, as `one` works out what is asked
    /// of any value. Nothing when none is asked of one.
    pub(super) fn of_item(
        &mut self,
        scope: &mut Scope,
        whole: &Expr,
        one: fn(&mut Self, &mut Scope, &Expr) -> Num,
    ) -> Option<Num> {
        let asked = self.item_asked(scope, whole)?;
        let [value] = self.item_there(scope, &asked, |own, scope, expr| [one(own, scope, expr)]);
        Some(value)
    }

    /// Where what is asked of an item is, as `stands` says it of any value.
    /// Nothing when nothing is asked of one.
    pub(super) fn place_of_item(
        &mut self,
        scope: &mut Scope,
        whole: &Expr,
        stands: impl Fn(&mut Self, &mut Scope, &Expr) -> Place,
    ) -> Option<Place> {
        let asked = self.item_asked(scope, whole)?;
        let [start, size] = self.item_there(scope, &asked, |own, scope, expr| {
            let (start, size) = stands(own, scope, expr);
            [start, size]
        });
        Some((start, size))
    }

    /// The numbers that say what is asked of an item, which `of` works out
    /// of any value: all 0, and no match, where the list has no such item.
    fn item_there<const N: usize>(
        &mut self,
        scope: &mut Scope,
        Item { items, at, asked }: &Item,
        of: impl Fn(&mut Self, &mut Scope, &Expr) -> [Num; N],
    ) -> [Num; N] {
        let at = match at {
            At::Written(at) => {
                let asked = at.and_then(|at| asked.get(at));
                self.build(scope, items, at.filter(|_| asked.is_some()));
                return match asked {
                    Some(asked) => of(self, scope, asked),
                    None => [(); N].map(|()| missing(scope)),
                };
            }
            At::Worked(at) => at,
        };
        let at = self.num(scope, at);
        let at = once(scope, at);
        let within = at.clone().at_least(0) & at.clone().below(items.len() as i64);
        scope.demand(within, Vec::new());
        self.build(scope, items, None);
        let found = [(); N].map(|()| scope.borrow());
        scope.before.extend(found.map(|kept| set(kept, 0)));
        for (place, asked) in asked.iter().enumerate() {
            let since = scope.busy.len();
            let here = at.clone().is(place as i64);
            let values = self.only_when(scope, &here, |own, scope| of(own, scope, asked));
            for (kept, value) in found.into_iter().zip(values) {
                scope
                    .before
                    .push(set(kept, slot(kept) + value * here.clone()));
            }
            // The slots of one item are free for the next: a rule has few.
            scope.give_back(since, &[]);
        }
        found.map(slot)
    }
}
