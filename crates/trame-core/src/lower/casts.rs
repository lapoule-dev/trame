//! Casts: what one is to, a number seen as another number, and a structure
//! seen as one of the types that may be read there.
//!
//! A cast to bits keeps a number as eight bytes without a sign do, whatever
//! the count of bits: that is what Kaitai holds bits in. One bit is a
//! condition, as `bool` is, and any number but zero is true.

use crate::expr::Expr;
use crate::plan::Num;
use crate::prim::{Kind, Prim, bits_named};

use super::Lowerer;
use super::any::no_copy;
use super::names::Found;
use super::paths::{chain, named_in};
use super::scope::Scope;

/// The member of a structure that is the structure itself, seen as a type:
/// this, then the type. No description can write it. Once a cast is written
/// so, it no longer matters from which type its own type was named.
const SEEN: &str = "seen as type ";

/// What a cast is to.
#[derive(PartialEq)]
pub(super) enum Cast {
    /// An integer of this many bits, signed or not.
    Integer {
        bits: u32,
        signed: bool,
    },
    /// A float, of four bytes or of eight.
    Float {
        single: bool,
    },
    Condition,
    Type(usize),
    NotFound,
    /// Something else, by its name.
    Other(String),
}

impl Cast {
    /// The cast to a number by its name, with its byte order or without.
    /// Nothing for any other.
    fn to_number(written: &str) -> Option<Cast> {
        let number = |order: &str| Prim::from_name(&format!("{written}{order}"));
        if let Some(prim) = number("").or_else(|| number("le")) {
            return Some(match prim.kind() {
                Kind::Float => Cast::Float {
                    single: prim.size() == 4,
                },
                kind => Cast::Integer {
                    bits: 8 * prim.size() as u32,
                    signed: kind == Kind::Signed,
                },
            });
        }
        Some(match bits_named(written) {
            Some(1) => Cast::Condition,
            None if written == "bool" => Cast::Condition,
            None => return None,
            Some(_) => Cast::Integer {
                bits: 64,
                signed: false,
            },
        })
    }

    /// Whether a cast to `written` gives a condition.
    pub(super) fn to_condition(written: &str) -> bool {
        Cast::to_number(written) == Some(Cast::Condition)
    }

    /// Whether a cast to `written` gives a float, or an array of them.
    pub(super) fn to_floats(written: &str) -> bool {
        let of = written.strip_suffix("[]").unwrap_or(written);
        matches!(Cast::to_number(of), Some(Cast::Float { .. }))
    }
}

impl Lowerer<'_> {
    /// The structure that an expression names, seen as a type.
    pub(super) fn find_seen(
        &self,
        scope: &Scope,
        base: &Expr,
        cast: usize,
        left: usize,
    ) -> Option<Found> {
        let as_seen = |of| Found::Structure(cast, Some(named_in(Some(of), &seen_as(cast))));
        match self.find_through(scope, base, left) {
            Some(Found::Structure(ty, of)) => {
                (self.alike(ty, cast)).then_some(Found::Structure(ty, of))
            }
            Some(Found::Choice(owner, field, of)) => {
                self.code(owner, field, cast).map(|_| as_seen(of))
            }
            Some(Found::Array(_)) => None,
            // Several types read this one: each knows whether it is that.
            None => {
                let above = |names: Vec<&str>| {
                    names
                        .iter()
                        .all(|name| matches!(*name, "_parent" | "_root"))
                };
                let above = chain(base).is_some_and(above);
                above.then(|| as_seen(base.clone()))
            }
        }
    }

    /// What a cast is to, by the name it gives from a type. The names of
    /// the language are what they say, whatever types there are.
    pub(super) fn cast(&self, from: usize, written: &str) -> Cast {
        if written.ends_with("[]") {
            return Cast::Other("an array".into());
        }
        if let Some(number) = Cast::to_number(written) {
            return number;
        }
        match written {
            "str" => return Cast::Other("a string".into()),
            "bytes" | "struct" | "io" | "any" => return Cast::Other(written.into()),
            _ => {}
        }
        let path: Vec<String> = written.split("::").map(str::to_string).collect();
        match self.find_type(from, &path) {
            Some(ty) => Cast::Type(ty),
            None => Cast::NotFound,
        }
    }

    /// Why a cast is not lowered. Nothing for one that is.
    pub(super) fn not_cast(&self, from: usize, written: &str) -> Option<String> {
        match self.cast(from, written) {
            Cast::Integer { .. } | Cast::Float { .. } | Cast::Condition | Cast::Type(_) => None,
            Cast::NotFound => {
                no_copy(written).or_else(|| Some("expr/cast to a type that is not found".into()))
            }
            Cast::Other(name) => Some(format!("expr/cast to {name}")),
        }
    }

    /// An expression whose casts to types are written as members, along
    /// what it is a member or an element of. Nothing when there are none.
    pub(super) fn uncast(&self, from: usize, expr: &Expr) -> Option<Expr> {
        let (mut steps, mut at) = (Vec::new(), expr);
        let mut found = false;
        while let Expr::Member(base, _) | Expr::Index(base, _) | Expr::Cast(base, _) = at {
            let cast = match at {
                Expr::Cast(_, written) => match self.cast(from, written) {
                    Cast::Type(ty) => Some(ty),
                    _ => None,
                },
                _ => None,
            };
            found |= cast.is_some();
            steps.push((at, cast));
            at = base;
        }
        let step = |base: Expr, (step, cast): (&Expr, Option<usize>)| {
            let base = Box::new(base);
            match (step, cast) {
                (_, Some(ty)) => Expr::Member(base, seen_as(ty)),
                (Expr::Member(_, name), _) => Expr::Member(base, name.clone()),
                (Expr::Index(_, index), _) => Expr::Index(base, index.clone()),
                (Expr::Cast(_, written), _) => Expr::Cast(base, written.clone()),
                _ => unreachable!("a step has a base"),
            }
        };
        found.then(|| steps.into_iter().rev().fold(at.clone(), step))
    }

    /// A number that is held with a sign, or any number of eight bytes,
    /// seen as an integer of another type.
    pub(super) fn number_as(
        &mut self,
        scope: &mut Scope,
        value: Num,
        bits: u32,
        signed: bool,
    ) -> Num {
        if bits >= 64 {
            return value;
        }
        // What the type holds starts at 0, or below it by half as much.
        let from_zero = match signed {
            true => value.clone() + (1 << (bits - 1)),
            false => value.clone(),
        };
        let fits = (from_zero >> i64::from(bits)).is(0);
        self.casts += 1;
        scope.demand(fits, Vec::new());
        value
    }
}

/// The member of a structure that is itself, seen as a type.
pub(super) fn seen_as(ty: usize) -> String {
    format!("{SEEN}{ty}")
}

/// The type that such a member sees a structure as.
pub(super) fn seen(name: &str) -> Option<usize> {
    name.strip_prefix(SEEN)?.parse().ok()
}
