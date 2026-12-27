//! Choices that no number of the description makes by itself: those made
//! on a float, and those with a case that is worked out.
//!
//! A case that is written, a number or a string, is a case of the plan. In
//! Kaitai a case is any expression, and it is compared with what the
//! choice is made on. So where one of them is not written, they are tried
//! one after the other, in the order of the description, and the plan
//! chooses by the place of the first that is the same. A case is worked
//! out only where none before it was the one: nothing in it stops a file
//! that an earlier case reads. The default comes last, wherever the
//! description has it.
//!
//! A choice made on a float, or with a case that is one, compares floats:
//! a case written `2` is `2.0`, the two zeros are one, and what is not a
//! number is no case.
//!
//! What a field says of its bytes, a size, a terminator or a `process`, is
//! for the cases that are bytes, a string or a structure. Kaitai reads a
//! number or bits from the stream of the field, as if the field said
//! nothing: what follows is right after the number, and the size is not
//! even worked out. Under a layer it is read as any other case is, in what
//! the bytes decode to.

use crate::expr::{BinOp, Expr, UnOp};
use crate::model::{Attr, What};
use crate::plan::build::{float as float_of, set, slot};
use crate::plan::{Num, NumOp};

use super::Lowerer;
use super::constants::Fixed;
use super::divisions::under;
use super::floats::worked;
use super::scope::Scope;

/// What a choice is made on, worked out once where its cases are compared
/// with one number of the plan.
enum On {
    Float(Num),
    /// An integer or a condition that is held with a sign.
    Number(Num),
    /// Anything else: it is compared as the description writes it.
    Written,
}

impl Lowerer<'_> {
    /// What a choice is made on, and the number of each case, `None` for
    /// the default: for one that is made on floats, or that has a case that
    /// is not written. Nothing for any other.
    pub(super) fn chosen_in_turn(
        &mut self,
        scope: &mut Scope,
        on: &Expr,
        whens: &[Option<&Expr>],
    ) -> Option<(Num, Vec<Option<i64>>)> {
        let cases = || whens.iter().copied().flatten();
        let floats = self.is_float(scope, on) || cases().any(|when| self.is_float(scope, when));
        let numbers = cases().all(|when| self.constant(scope.ty, when).is_some());
        if !floats && (numbers || cases().all(|when| Fixed::of(when).is_some())) {
            return None;
        }
        if floats {
            // Adding zero makes one of the two zeros, and changes no other.
            let key = |when: &Expr| Some((self.float_written(scope.ty, when)? + 0.0).to_bits());
            let written: Option<Vec<u64>> = cases().map(key).collect();
            if let Some(written) = written {
                let on = self.real(scope, on);
                let mut written = written.into_iter().map(|bits| bits as i64);
                let keys = whens.iter().map(|when| when.and_then(|_| written.next()));
                return Some((worked(NumOp::FAdd, on, float_of(0.0)), keys.collect()));
            }
        }
        let once = self.on_once(scope, on);
        let found = scope.borrow();
        for (place, when) in cases().enumerate() {
            let number = place as i64 + 1;
            let since = (scope.busy.len(), scope.made.len());
            let is = match place {
                0 => self.is_case(scope, (on, &once), when),
                _ => {
                    let open = slot(found).is(0);
                    let is = self.only_when(scope, &open, |own, scope| {
                        own.is_case(scope, (on, &once), when)
                    });
                    let is = under(is, &open) & open;
                    slot(found) + is * number
                }
            };
            scope.before.push(set(found, is));
            // The slots of one case are free for the next: a rule has few.
            scope.give_back_all(since);
        }
        let mut numbers = 1..;
        let keys = whens.iter().map(|when| when.and_then(|_| numbers.next()));
        Some((slot(found), keys.collect()))
    }

    /// The float that an expression is when it is written there. An integer
    /// is the nearest one.
    fn float_written(&self, ty: usize, expr: &Expr) -> Option<f64> {
        match expr {
            Expr::Float(value) => Some(*value),
            Expr::Unary(UnOp::Neg, inner) => Some(-self.float_written(ty, inner)?),
            _ => self.known(ty, expr).map(|value| value as f64),
        }
    }

    /// What a choice is made on, worked out once for all its cases where it
    /// is one number of the plan.
    fn on_once(&mut self, scope: &mut Scope, on: &Expr) -> On {
        if self.is_float(scope, on) {
            let value = self.real(scope, on);
            return On::Float(once(scope, value));
        }
        match self.is_signed(scope, on) {
            true => {
                let value = self.num(scope, on);
                On::Number(once(scope, value))
            }
            false => {
                // A value that is made is made once, before any case is
                // worked out.
                if self.is_value(scope, on).is_some() && self.made_here(scope, on) {
                    self.place_of(scope, on);
                }
                On::Written
            }
        }
    }

    /// Whether an expression that is no float is a number held with a sign.
    fn is_signed(&mut self, scope: &Scope, expr: &Expr) -> bool {
        !self.bytes_or_string(scope, expr) && self.span(scope, expr).signed()
    }

    /// Whether a case is what the choice is made on, 1 or 0: `once` is that
    /// worked out, and `on` as it is written.
    fn is_case(&mut self, scope: &mut Scope, (on, once): (&Expr, &On), when: &Expr) -> Num {
        match once {
            On::Float(on) => {
                let when = self.real(scope, when);
                worked(NumOp::FEq, on.clone(), when)
            }
            On::Number(on) if !self.is_float(scope, when) && self.is_signed(scope, when) => {
                let when = self.num(scope, when);
                on.clone().is(when)
            }
            _ => {
                let [on, when] = [on, when].map(|side| Box::new(side.clone()));
                self.num(scope, &Expr::Binary(BinOp::Eq, on, when))
            }
        }
    }
}

/// Whether a case of a choice is read as if its field said nothing of its
/// bytes: a number or bits.
pub(super) fn as_it_stands(attr: &Attr, case: &What) -> bool {
    let number = matches!(case, What::Number(_) | What::Bits { .. });
    number && matches!(attr.what, What::Switch(_)) && !attr.is_layered()
}

/// Whether a field is a choice with such a case.
pub(super) fn may_stand(attr: &Attr) -> bool {
    match &attr.what {
        What::Switch(choice) => (choice.cases.iter()).any(|(_, case)| as_it_stands(attr, case)),
        _ => false,
    }
}

/// A number that is written several times: kept in a slot, unless it is one
/// or a constant.
pub(super) fn once(scope: &mut Scope, value: Num) -> Num {
    if let Num::Const(_) | Num::Slot(_) = value {
        return value;
    }
    let kept = scope.borrow();
    scope.before.push(set(kept, value));
    slot(kept)
}
