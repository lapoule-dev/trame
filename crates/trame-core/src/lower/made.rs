//! Strings made of others: two that are joined, a string with values
//! inside, and what is made of what a description writes alone.
//!
//! A string that is made is compared with constants without being made:
//! which constant it is is known from what it is made of (`strings`). What
//! else is asked of it is asked of the string itself (`values`).
//!
//! What is made of constants alone is a constant: strings joined, a
//! string reversed, a part of one, bytes read as text. It is worked out
//! here, from [`MAX_PIECES`] pieces at most, and is then asked and
//! compared as a string that the description writes.
//!
//! Two strings joined are a constant when the first is its head and the
//! second its tail, at one of the places where the constant can be cut in
//! two. So each of the two is asked which head, or which tail, it is, and
//! each answer is kept once. The constants that a joined string is
//! compared with are cut in [`MAX_CUTS`] ways at most, all of them
//! together.
//!
//! A string with values inside (`f"{a}-{b}"`) is its pieces joined. Where
//! Kaitai's documentation says nothing, this is what is taken: a value
//! inside that is not a string is written as `to_s` writes it, which is
//! what the test suite expects of a whole number.

use std::collections::BTreeSet;

use crate::encoding::Encoding;
use crate::expr::{BinOp, Expr};
use crate::plan::Num;
use crate::plan::build::{num, set, slot};

use super::Lowerer;
use super::compared::MAX_PIECES;
use super::constants::Fixed;
use super::paths::WHICH;
use super::scope::Scope;
use super::sides::computed;
use super::strings::sum;
use super::values::Sort;

/// In how many ways the constants that a joined string is compared with
/// are cut in two, at most.
pub const MAX_CUTS: usize = 256;

impl<'a> Lowerer<'a> {
    /// The bytes or the string that an expression makes of what the
    /// description writes alone. Nothing for anything else, or once
    /// `left` expressions were looked at, those inside it and the values
    /// of the computed instances that it names.
    pub(super) fn written_by(&self, scope: &Scope, expr: &Expr, left: &mut usize) -> Option<Fixed> {
        *left = left.checked_sub(1)?;
        if let Some(fixed) = Fixed::of(expr) {
            return Some(fixed);
        }
        let mut text = |expr: &Expr| match self.written_by(scope, expr, left)? {
            Fixed::Text(text) => Some(text),
            Fixed::Bytes(_) => None,
        };
        let made = match expr {
            // A computed instance is what its value makes.
            Expr::Name(name) => {
                return self.written_by(scope, self.computed(scope, name)?, left);
            }
            Expr::Binary(BinOp::Add, a, b) => text(a)? + &text(b)?,
            Expr::Member(of, name) if name == "reverse" => text(of)?.chars().rev().collect(),
            Expr::Call(of, name, args) => match (name.as_str(), &args[..]) {
                // A part that the string does not have whole is not made.
                ("substring", [Expr::Int(from), Expr::Int(to)]) => {
                    let (from, to) = (usize::try_from(*from).ok()?, usize::try_from(*to).ok()?);
                    let text: Vec<char> = text(of)?.chars().collect();
                    text.get(from..to)?.iter().collect()
                }
                ("to_s", [Expr::Str(encoding)]) => {
                    let Fixed::Bytes(bytes) = self.written_by(scope, of, left)? else {
                        return None;
                    };
                    Encoding::named(encoding)?.decode(&bytes)?
                }
                _ => return None,
            },
            Expr::Interp(parts) => {
                let mut whole = String::new();
                for part in parts {
                    whole += &text(part)?;
                }
                whole
            }
            _ => return None,
        };
        Some(Fixed::Text(made))
    }

    /// Which constant two strings joined are, among those that they are
    /// compared with, or 0.
    pub(super) fn which_joined(&mut self, scope: &mut Scope, a: &Expr, b: &Expr) -> Num {
        let unlike = |number: &i64| self.constants[*number as usize - 1].sort() != "a string";
        if scope.among.iter().any(unlike) {
            return self.unlike(scope, "a string");
        }
        // Each constant, cut at each place between two characters.
        let mut cuts = Vec::new();
        for number in &scope.among {
            let Fixed::Text(text) = &self.constants[*number as usize - 1] else {
                continue;
            };
            let places = text.char_indices().map(|(at, _)| at).chain([text.len()]);
            cuts.extend(places.map(|at| (text[..at].to_string(), text[at..].to_string(), *number)));
            if cuts.len() > MAX_CUTS {
                let construct = format!(
                    "expr/a joined string compared with constants cut in more than {MAX_CUTS} ways"
                );
                return self.bad(scope, construct);
            }
        }
        // A cut is looked for among every constant there is.
        let work = cuts.len() * (1 + self.constants.len() / 64);
        if !self.spend(&scope.at, work) {
            return num(0);
        }
        if cuts.is_empty() {
            // What is kept from where it is first asked for is asked.
            for piece in [a, b] {
                if self.may_wander(piece) {
                    self.which(scope, piece, BTreeSet::new());
                }
            }
            return num(0);
        }
        let among = std::mem::take(&mut scope.among);
        let mut piece = |piece| self.number_of(Fixed::Text(piece));
        let numbered = |(head, tail, number)| (piece(head), piece(tail), number);
        let cuts: Vec<(i64, i64, i64)> = cuts.into_iter().map(numbered).collect();
        let often = cuts.len() > 1;
        let heads = cuts.iter().map(|cut| cut.0).collect();
        let first = self.which_piece(scope, a, heads, often);
        let tails = cuts.iter().map(|cut| cut.1).collect();
        let second = self.which_piece(scope, b, tails, often);
        scope.among = among;
        let is = |(head, tail, number): (i64, i64, i64)| {
            (first.clone().is(head) & second.clone().is(tail)) * number
        };
        sum(cuts.into_iter().map(is).collect())
    }

    /// Which of these constants a piece of a joined string is: kept in a
    /// slot when it is looked at `often`, more than once.
    fn which_piece(
        &mut self,
        scope: &mut Scope,
        piece: &Expr,
        among: BTreeSet<i64>,
        often: bool,
    ) -> Num {
        let which = self.which(scope, piece, among);
        if !often || matches!(which, Num::Slot(_) | Num::Const(_)) {
            return which;
        }
        let kept = scope.borrow();
        scope.before.push(set(kept, which));
        slot(kept)
    }

    /// Which constant a string with values inside is: its pieces joined,
    /// a value that is not a string being written as `to_s` writes it.
    pub(super) fn which_filled(&mut self, scope: &mut Scope, parts: &[Expr]) -> Num {
        let piece = |part: &Expr| match self.is_string(scope, part) {
            true => part.clone(),
            false => Expr::Member(Box::new(part.clone()), "to_s".into()),
        };
        let join = |a, b| Expr::Binary(BinOp::Add, Box::new(a), Box::new(b));
        let joined = parts.iter().map(piece).reduce(join);
        let joined = joined.unwrap_or_else(|| Expr::Str(String::new()));
        self.num(scope, &Expr::Member(Box::new(joined), WHICH.into()))
    }

    /// Whether an expression is a string, as far as it shows: one that is
    /// written, read, or made by what makes strings.
    pub(super) fn is_string(&self, scope: &Scope, expr: &Expr) -> bool {
        self.shows_string(scope, expr, &mut { MAX_PIECES })
    }

    /// The same, until `left` expressions were looked at, those inside it
    /// and the values of the computed instances that it names: it is no
    /// string past that.
    fn shows_string(&self, scope: &Scope, expr: &Expr, left: &mut usize) -> bool {
        let Some(less) = left.checked_sub(1) else {
            return false;
        };
        *left = less;
        let made = match expr {
            Expr::Str(_) | Expr::Interp(_) => true,
            Expr::Binary(BinOp::Add, a, b) => {
                self.shows_string(scope, a, left) || self.shows_string(scope, b, left)
            }
            // What these are asked of says whether it has them.
            Expr::Member(_, name) => matches!(name.as_str(), "to_s" | "reverse"),
            Expr::Call(_, name, _) => matches!(name.as_str(), "to_s" | "substring"),
            Expr::Name(name) => match self.computed(scope, name) {
                Some(value) => self.shows_string(scope, value, left),
                None => false,
            },
            _ => false,
        };
        let named = matches!(
            expr,
            Expr::Name(_) | Expr::Member(..) | Expr::Index(..) | Expr::Ternary(..)
        );
        made || (named && self.is_value(scope, expr) == Some(Sort::Text))
    }

    /// The value of a computed instance of the type being written, by its
    /// name: nothing for a name that is read, or given.
    fn computed(&self, scope: &Scope, name: &str) -> Option<&'a Expr> {
        self.computed_as(scope, name).map(|(value, _)| value)
    }

    /// The same, with the condition under which it has that value.
    pub(super) fn computed_as(
        &self,
        scope: &Scope,
        name: &str,
    ) -> Option<(&'a Expr, Option<&'a Expr>)> {
        computed(self.nodes[scope.ty].ty, name)
    }
}
