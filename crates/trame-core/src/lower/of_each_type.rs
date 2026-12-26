//! What is asked of a structure that is of one of several types.
//!
//! ```text
//! seq: [{id: f, type: {switch-on: n, cases: {1: a, 2: b}}}]
//! instances: {end: {value: f._io.pos}}
//! ```
//!
//! Two things are known of such a structure whatever its type is: the stream
//! it was read from, `_io`, and the structure that holds it, `_parent`. Where
//! it was read as none of its types, there is neither.
//!
//! What holds it is the type that has the field, unless a key `parent` says
//! another, and so is the stream where the field has no bytes of its own.
//! `f._io.pos` is then `_io.pos`, once `f` is known to be there. Where the
//! field has a size, what its stream says is what the rule that read it gives
//! back, and rules are written by type: each type is asked, by which one was
//! read. So is whether it was read at all, which is asked beside what is
//! made of it (see `absent`). `f._io.pos` is `f.as<a>._io.pos` where `f` was read as `a`, and
//! `f.as<b>._io.pos` where it was read as `b`.
//!
//! The first of these holds of a structure of one type as well: where the
//! stream of `_root.f` stands is where that of `_root` does, for a field `f`
//! with no bytes of its own. That is asked once `f` is read.

use std::collections::BTreeMap;

use crate::expr::{BinOp, Expr};
use crate::model::{Attr, What};
use crate::plan::Num;
use crate::plan::build::slot;

use super::Lowerer;
use super::absent::READ;
use super::awaited::where_it_is;
use super::casts::seen_as;
use super::names::Found;
use super::paths::anchor;
use super::refusals::NOT_YET;
use super::scope::Scope;
use super::sides::{put, under};
use super::wandering::is_where;

/// The member of a structure that says whether it was read as one of its
/// types, by a case from one on: this, then the place of that case, from 1
/// on. No description can write it.
const FROM: &str = "read as a case from ";

/// The place that such a member names.
fn case_from(name: &str) -> Option<i64> {
    name.strip_prefix(FROM)?.parse().ok()
}

/// A member of a structure, or a name where the structure is the one that
/// names it.
fn member(of: Option<&Expr>, name: &str) -> Expr {
    match of {
        Some(of) => Expr::Member(Box::new(of.clone()), name.into()),
        None => Expr::Name(name.into()),
    }
}

impl Lowerer<'_> {
    /// An expression that asks for the stream of a structure of one of
    /// several types, or for what holds it, as the same asked of what is of
    /// one type. Nothing for any other expression.
    pub(super) fn of_each_type(&self, scope: &Scope, expr: &Expr) -> Option<Expr> {
        if let Some(there) = self.where_its_holder_stands(scope, expr) {
            return Some(there);
        }
        let (mut at, mut next) = (expr, None);
        let (of, name, owner, field) = loop {
            if let Expr::Member(of, name) = at
                && matches!(name.as_str(), "_io" | "_parent" | READ)
                && let Some(Found::Choice(owner, field, _)) = self.find(scope, of)
            {
                break (&**of, name.as_str(), owner, field);
            }
            next = Some(at);
            at = under(at)?;
        };
        let types = self.types_of_choice(owner, field)?;
        let attr = self.attr_at(owner, field);
        let holder = match of {
            Expr::Member(holder, _) => Some(&**holder),
            _ => None,
        };
        let instead = match name {
            "_io" if attr.extent.is_none() && self.stream_named_by(owner, field).is_none() => {
                put(expr, at, &member(holder, "_io"))
            }
            "_parent" if attr.parent.is_none() => {
                let Expr::Member(_, name) = next? else {
                    return None;
                };
                put(expr, next?, &member(holder, name))
            }
            _ => return Some(asked_of_each(expr, of, &types)),
        };
        // There is no value of any type where it was read as none.
        let (first, ty) = types[0];
        let none = member(Some(&member(Some(of), &seen_as(ty))), "_io");
        Some(Expr::Ternary(
            Box::new(member(Some(of), &format!("{FROM}{first}"))),
            Box::new(instead),
            Box::new(member(Some(&none), "size")),
        ))
    }

    /// Where the stream of a field stands, asked through a structure above:
    /// where that of its holder does. Nothing for any other expression, and
    /// for a field with bytes of its own.
    fn where_its_holder_stands(&self, scope: &Scope, expr: &Expr) -> Option<Expr> {
        let Expr::Member(stream, name) = expr else {
            return None;
        };
        let Expr::Member(of, _) = &**stream else {
            return None;
        };
        let Expr::Member(holder, field) = &**of else {
            return None;
        };
        if !is_where(stream, name) || !matches!(anchor(holder), "_root" | "_parent") {
            return None;
        }
        let Some(Found::Structure(ty, Some(_))) = self.find(scope, holder) else {
            return None;
        };
        let mut fields = self.nodes[ty].ty.seq.iter();
        let place = fields.position(|attr| attr.id.as_ref() == Some(field))?;
        if self.attr_at(ty, place).extent.is_some() {
            return None;
        }
        self.read_by(ty, place)?;
        // What its stream holds is known once it is read, and only then.
        let size = Box::new(member(Some(stream), "size"));
        let read = Expr::Binary(BinOp::Ge, size, Box::new(Expr::Int(0)));
        let stands = member(Some(&member(Some(holder), "_io")), name);
        Some(where_it_is(stands, &read))
    }

    /// The types that a choice may be read as, each by the place of the case
    /// that says so, in order. Nothing where some case is no structure.
    fn types_of_choice(&self, owner: usize, field: usize) -> Option<Vec<(i64, usize)>> {
        let attr = self.attr_at(owner, field);
        let What::Switch(choice) = &attr.what else {
            return None;
        };
        // Bytes that no case is for are not a structure.
        if attr.extent.is_some() && choice.default().is_none() {
            return None;
        }
        let mut types = BTreeMap::new();
        for (_, what) in &choice.cases {
            let ty = self.type_of(owner, what)?;
            types.insert(self.code(owner, field, ty)?, ty);
        }
        Some(types.into_iter().collect())
    }

    /// Whether a field or an instance was read by a case from the one that a
    /// member of it names. Nothing for any other member. What asks this asks
    /// one of the types too, which is what has the case kept.
    pub(super) fn read_from_case(
        &mut self,
        scope: &mut Scope,
        of: &str,
        name: &str,
    ) -> Option<Num> {
        let case = case_from(name)?;
        let this = self.nodes[scope.ty].ty;
        let field = match of {
            "_" => scope.place(),
            of => {
                let named = |attr: &Attr| attr.id.as_deref() == Some(of);
                let field = this.seq.iter().position(named);
                field.or_else(|| self.instance_at(scope.ty, of))?
            }
        };
        if of != "_" && field >= this.seq.len() {
            self.reach(scope, field - this.seq.len());
        } else if of != "_" && field >= scope.known() {
            let later = self.later(scope);
            return Some(later.unwrap_or_else(|| self.bad(scope, NOT_YET)));
        }
        Some(slot(scope.kind(field)).at_least(case))
    }
}

/// An expression asked of each of these types, of which `of` is one, by
/// halves: that is as deep as it has to be.
fn asked_of_each(expr: &Expr, of: &Expr, types: &[(i64, usize)]) -> Expr {
    if let [(_, ty)] = types {
        return put(expr, of, &member(Some(of), &seen_as(*ty)));
    }
    let (first, second) = types.split_at(types.len() / 2);
    Expr::Ternary(
        Box::new(member(Some(of), &format!("{FROM}{}", second[0].0))),
        Box::new(asked_of_each(expr, of, second)),
        Box::new(asked_of_each(expr, of, first)),
    )
}
