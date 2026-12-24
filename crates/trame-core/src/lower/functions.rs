//! What a function of `process` that the description does not define is
//! handed, and what reads a type that it does not define (`opaque`).
//!
//! The plan names the function and says what it is handed ([`Given`]);
//! whoever runs the plan gives the function, by that name. Kaitai writes
//! each argument in the language of the parser, with the type that the
//! expression has. A plan has numbers alone, so the lowering tells the type,
//! from the description:
//!
//! - bytes and strings that the description writes, or that it chooses with
//!   `?:` among those it writes: the constants are in the plan, and a number
//!   says which;
//! - any other bytes and strings, read or made: where they stand in the run
//!   and how many bytes they are, a string being in UTF-8 there
//!   ([`values`](super::values)). What was not read, its `if` not holding,
//!   is no match, only where it is handed, and so is a string whose bytes
//!   are not text;
//! - a condition: `true`, `false`, what a comparison or `and`, `or`, `not`
//!   gives, a field of one bit that has no enum, a parameter that is a
//!   `bool`, `_io.eof`, and what a computed instance or a member of a
//!   structure is when its own value is one;
//! - a float: what is one anywhere else (the module `floats`);
//! - an integer: anything else that a plan works out. A value of an enum is
//!   its number, and `u8` is the 64 bits of a plan, below zero from 2^63 on.
//!
//! Refused by name, because a plan has no way to hand it: structures,
//! arrays, lists of other than bytes, and an empty list, of which nothing
//! says what it is a list of.

use crate::expr::{self, BinOp, Expr, UnOp};
use crate::model::{Attr, InstanceBody, ValueType, What};
use crate::plan::{Each as Every, Given, Held};

use super::Lowerer;
use super::constants::Fixed;
use super::names::Found;
use super::scope::Scope;
use super::strings::{ALIASES, Named};
use super::values::Sort;

/// Through how many expressions inside one another a condition is looked
/// for, computed instances and members included. It is more than the
/// lowering goes through to work one out: past that the argument is refused.
const LEVELS: usize = 4 * expr::MAX_DEPTH;

/// What an argument is that is bytes by a condition, and a string
/// otherwise.
const EITHER: &str = "bytes or a string";

/// What is asked of a name: what it is, or what the elements of the array
/// that it is are.
#[derive(Clone, Copy)]
enum Each {
    One,
    Element,
}

impl Lowerer<'_> {
    /// An argument of a function, or nothing when it is refused: `group` is
    /// that of the construct that has it.
    pub(super) fn function_arg(
        &mut self,
        scope: &mut Scope,
        arg: &Expr,
        group: &str,
    ) -> Option<Given> {
        let mut written = Vec::new();
        if let Some(on) = self.one_written(scope, arg, &mut written) {
            return self.written_arg(scope, &on, written, group);
        }
        if let Some(sort) = self.is_value(scope, arg) {
            return self.value_arg(scope, arg, &sort, group);
        }
        if let Some(other) = self.not_handed(scope, arg) {
            self.refuse(scope, format!("{group}/argument that is {other}"));
            return None;
        }
        Some(if self.is_float(scope, arg) {
            Given::Float(self.real(scope, arg))
        } else if self.condition(scope.ty, arg, LEVELS) {
            Given::Bool(self.num(scope, arg))
        } else {
            Given::Int(self.num(scope, arg))
        })
    }

    /// What an expression is, when a plan has no way to hand that.
    fn not_handed(&self, scope: &Scope, arg: &Expr) -> Option<&'static str> {
        match arg {
            Expr::Array(items) if items.is_empty() => Some("an empty list"),
            Expr::Array(_) => Some("a list of other than bytes"),
            Expr::Ternary(_, then, other) => {
                let then = self.not_handed(scope, then);
                then.or_else(|| self.not_handed(scope, other))
            }
            _ => match self.find(scope, arg)? {
                Found::Array(_) => Some("an array"),
                _ => Some("a structure"),
            },
        }
    }

    /// Bytes or a string that are read or made: where they stand.
    fn value_arg(
        &mut self,
        scope: &mut Scope,
        arg: &Expr,
        sort: &Sort,
        group: &str,
    ) -> Option<Given> {
        if !self.all_of(scope, arg, sort) {
            self.refuse(scope, format!("{group}/argument that is {EITHER}"));
            return None;
        }
        let (start, size) = self.place_of(scope, arg);
        let each = match sort {
            Sort::Bytes => Every::Bytes,
            _ => Every::Str,
        };
        Some(Given::Held {
            of: Held { lists: 0, each },
            at: start - 1,
            len: size,
        })
    }

    /// Whether a value is of this sort whichever its conditions choose.
    fn all_of(&self, scope: &Scope, arg: &Expr, sort: &Sort) -> bool {
        match arg {
            Expr::Ternary(_, then, other) => {
                self.all_of(scope, then, sort) && self.all_of(scope, other, sort)
            }
            _ => self.is_value(scope, arg).as_ref() == Some(sort),
        }
    }

    /// The constant that an expression is, or the one that its conditions
    /// choose: each is added to `written`, and what is given back says which
    /// it is, by its place there. Nothing for any other expression.
    fn one_written(&self, scope: &Scope, expr: &Expr, written: &mut Vec<Fixed>) -> Option<Expr> {
        if let Expr::Ternary(cond, then, other) = expr {
            let then = self.one_written(scope, then, written)?;
            let other = self.one_written(scope, other, written)?;
            return Some(Expr::Ternary(cond.clone(), then.into(), other.into()));
        }
        let Named::Fixed(fixed) = self.text_named(scope, expr, ALIASES)? else {
            return None;
        };
        let known = written.iter().position(|known| *known == fixed);
        let place = known.unwrap_or_else(|| {
            written.push(fixed);
            written.len() - 1
        });
        Some(Expr::Int(place as i128))
    }

    /// One of the constants found by [`Lowerer::one_written`].
    fn written_arg(
        &mut self,
        scope: &mut Scope,
        on: &Expr,
        written: Vec<Fixed>,
        group: &str,
    ) -> Option<Given> {
        let (mut texts, mut runs) = (Vec::new(), Vec::new());
        for fixed in written {
            match fixed {
                Fixed::Text(text) => texts.push(text),
                Fixed::Bytes(bytes) => runs.push(bytes),
            }
        }
        if !texts.is_empty() && !runs.is_empty() {
            self.refuse(scope, format!("{group}/argument that is {EITHER}"));
            return None;
        }
        let on = self.num(scope, on);
        Some(match texts.is_empty() {
            true => Given::Bytes { on, of: runs },
            false => Given::Str { on, of: texts },
        })
    }

    /// Whether an expression is a condition, as a type writes it. `left` is
    /// how many levels may still be looked through.
    fn condition(&mut self, ty: usize, expr: &Expr, left: usize) -> bool {
        let Some(left) = left.checked_sub(1) else {
            return false;
        };
        match expr {
            Expr::Bool(_) | Expr::Unary(UnOp::Not, _) => true,
            Expr::Binary(op, ..) => matches!(
                op,
                BinOp::Eq
                    | BinOp::Ne
                    | BinOp::Lt
                    | BinOp::Le
                    | BinOp::Gt
                    | BinOp::Ge
                    | BinOp::And
                    | BinOp::Or
            ),
            // Both sides are of one type.
            Expr::Ternary(_, then, _) => self.condition(ty, then, left),
            Expr::Name(name) => self.condition_named(ty, name, Each::One, left),
            Expr::Index(array, _) => self.condition_in(ty, array, left),
            Expr::Member(base, name) => match name.as_str() {
                "first" | "last" if self.condition_in(ty, base, left) => true,
                name => match self.structure_named(ty, base) {
                    Some(of) => self.condition_named(of, name, Each::One, left),
                    None => name == "eof" && self.is_stream(ty, base).is_ok(),
                },
            },
            _ => false,
        }
    }

    /// Whether an expression is an array of conditions.
    fn condition_in(&mut self, ty: usize, array: &Expr, left: usize) -> bool {
        let Some(left) = left.checked_sub(1) else {
            return false;
        };
        match array {
            Expr::Array(items) => match items.first() {
                Some(item) => self.condition(ty, item, left),
                None => false,
            },
            Expr::Name(name) => self.condition_named(ty, name, Each::Element, left),
            Expr::Member(base, name) => match self.structure_named(ty, base) {
                Some(of) => self.condition_named(of, name, Each::Element, left),
                None => false,
            },
            _ => false,
        }
    }

    /// Whether what a type calls by this name is a condition, or an array
    /// of them: a parameter before a field, a field before an instance. For
    /// an array it says so whatever is asked: an array itself is refused.
    fn condition_named(&mut self, ty: usize, name: &str, each: Each, left: usize) -> bool {
        let node = self.nodes[ty].ty;
        if let Some(param) = node.params.iter().find(|param| param.id == name) {
            let one = match &param.ty {
                Some(ValueType::Array(one)) => Some(&**one),
                one => one.as_ref(),
            };
            let one = matches!(one, Some(ValueType::Bool | ValueType::Bits(1)));
            return one && param.enum_name.is_none();
        }
        // As the data says it: `true` or `false`.
        let read = |attr: &Attr| {
            matches!(attr.what, What::Bits { width: 1, .. }) && attr.enum_name.is_none()
        };
        let is = |attr: &&Attr| attr.id.as_deref() == Some(name);
        if let Some(attr) = node.seq.iter().find(is) {
            return read(attr);
        }
        let Some(instance) = node.instances.iter().find(|one| one.id == name) else {
            return false;
        };
        match (&instance.body, each) {
            (InstanceBody::Read { attr, .. }, _) => read(attr),
            (InstanceBody::Value { value, .. }, Each::One) => self.condition(ty, value, left),
            (InstanceBody::Value { value, .. }, Each::Element) => {
                self.condition_in(ty, value, left)
            }
        }
    }
}
