//! Refusals: how a construct is refused, and the names of those that take
//! some looking to name.

use crate::expr::Expr;
use crate::plan::build::{fail, num};
use crate::plan::{Num, Op};

use super::casts::seen;
use super::fields::sort;
use super::scope::{It, Scope};
use super::unsigned::HIGH;
use super::{Lowerer, unsupported};

pub(super) const UNNAMED: &str = "expr/element that takes what cannot be named from here";

pub(super) const NEVER: &str = "expr/cast to a type that is never read there";

/// A field that comes later, asked for where the sequence of whoever asks
/// is read: Kaitai has nothing there yet.
pub(super) const NOT_YET: &str = "expr/field that is not read yet";

/// An element that reading it again would read again, without end: it is
/// asked for where sequences are read.
pub(super) const AGAIN_INSIDE: &str = "expr/element read again inside itself";

/// A type that hands a field before it has read it, and may be inside
/// itself.
pub(super) const LATER_INSIDE: &str = "expr/field that is read later, in a structure inside itself";

/// What an array is while it is read, handed to an element of it for a value
/// that Kaitai works out later: it would be what the array is by then.
pub(super) const SO_FAR: &str =
    "expr/array that is still being read, for a value worked out when it is asked for";

/// The same of where the stream stands: it is further on by then.
pub(super) const STANDS: &str =
    "expr/element asked for what depends on where its stream stands when it is asked for";

/// What is refused of an element of a list that a type is handed.
pub(super) const OF_A_PARAMETER: &str = "expr/element of a parameter";

/// The high bits of a number that nothing keeps.
pub(super) const EITHER: &str = "expr/number with a sign or without, where which it is is not kept";

/// The same of one that is kept from where the stream is, before it is known
/// whether anything asks for it: nothing can be checked there.
pub(super) const EITHER_THERE: &str =
    "expr/number with a sign or without, that depends on where the stream is";

impl Lowerer<'_> {
    pub(super) fn refuse(&mut self, scope: &Scope, construct: impl Into<String>) {
        let construct = construct.into();
        // No description writes that name: what is asked for by it is said.
        let construct = match construct.contains(HIGH) {
            true => EITHER.to_string(),
            false => construct,
        };
        self.refused.insert(unsupported(&scope.at, construct));
    }

    /// Refuses a construct where a number was to be written.
    pub(super) fn bad(&mut self, scope: &Scope, construct: impl Into<String>) -> Num {
        self.refuse(scope, construct);
        num(0)
    }

    /// Refuses a construct where an operation was to be written.
    pub(super) fn no(&mut self, scope: &Scope, construct: impl Into<String>) -> Op {
        self.refuse(scope, construct);
        fail()
    }

    /// Why something has no element that the plan can read.
    pub(super) fn no_element(&self, scope: &Scope, base: &Expr) -> String {
        if let Some(sort) = self.text_of(scope, base) {
            return format!("expr/element of {sort}");
        }
        let mut named = base;
        while let Expr::Member(of, _) | Expr::Index(of, _) = named {
            if let Expr::Member(_, name) = named
                && seen(name).is_some()
                && self.find(scope, named).is_none()
            {
                return self.member_of(scope, of, name);
            }
            named = of;
        }
        let ty = self.nodes[scope.ty].ty;
        match named {
            Expr::Cast(_, written) => {
                let number = || "expr/element of a number".into();
                self.not_cast(scope.ty, written).unwrap_or_else(number)
            }
            Expr::Array(_) => "expr/element of a list written out".into(),
            Expr::Name(name) if ty.params.iter().any(|param| param.id == *name) => {
                OF_A_PARAMETER.into()
            }
            _ => self.no_array(scope, base).into(),
        }
    }

    /// Why a member of something is not a number the plan can compute.
    pub(super) fn member_of(&self, scope: &Scope, base: &Expr, name: &str) -> String {
        let ty = self.nodes[scope.ty].ty;
        // A structure of one type was asked what it gives: this one is of
        // a type chosen among several.
        let of = |sort: Option<&str>| match sort {
            _ if seen(name).is_some() => NEVER.to_string(),
            Some("a structure") => "expr/field of a choice of types".to_string(),
            Some("bytes") => format!("expr/bytes: {name}"),
            Some("a string") => format!("expr/string: {name}"),
            _ => format!("expr/method: {name}"),
        };
        match base {
            Expr::Name(it) if it == "_" => match scope.it {
                It::Other(sort) => of(Some(sort)),
                _ => of(None),
            },
            Expr::Name(base) => {
                if ty.params.iter().any(|param| param.id == *base) {
                    return "expr/member of a parameter".into();
                }
                let field = ty.seq.iter().find(|attr| attr.id.as_ref() == Some(base));
                let instance = self.instance_at(scope.ty, base);
                match field.or(instance.map(|place| self.attr_at(scope.ty, place))) {
                    Some(attr) if attr.repeat.is_some() && seen(name).is_none() => {
                        format!("expr/array: {name}")
                    }
                    Some(attr) => of(sort(&attr.what)),
                    None if base.starts_with('_') && seen(name).is_some() => NEVER.into(),
                    None => "expr/name not found".into(),
                }
            }
            Expr::Member(of, member) => self.member_of(scope, of, member),
            Expr::Index(..) => "expr/element of an array".into(),
            Expr::Cast(_, written) => {
                let construct = self.not_cast(scope.ty, written);
                construct.unwrap_or_else(|| of(None))
            }
            _ => of(None),
        }
    }
}
