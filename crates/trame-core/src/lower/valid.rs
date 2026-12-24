//! What `valid` says a number must be, as checks after the field. What it
//! says of bytes and strings with a constant is looked for before, with
//! their constants and in their order; with anything else, it is checked
//! after them, as a comparison of two values.
//!
//! Of a structure it says what holds once the structure is read: an
//! expression that names what the structure gives back (`_.len`). What it
//! says of a float is in the module of floats.

use crate::expr::{BinOp, Expr};
use crate::model::{Attr, Valid, What};
use crate::plan::build::{case, check, num, slot, switch};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::bytes::text;
use super::constants::{Fixed, all_fixed};
use super::divisions::under;
use super::fields::{named_as, nothing};
use super::numbers::word;
use super::order::bound_of;
use super::scope::{It, Scope};
use super::unsigned::{may_read, signs_apart};
use super::values::said;

impl Lowerer<'_> {
    /// What a number must be, as checks after it.
    pub(super) fn valid(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        valid: &Valid,
        value: usize,
    ) -> Vec<Op> {
        let mut ops = Vec::new();
        let read = (value, &attr.what);
        let said = [
            (&valid.eq, BinOp::Eq),
            (&valid.min, BinOp::Ge),
            (&valid.max, BinOp::Le),
        ];
        for (with, op) in said {
            if let Some(with) = with {
                let holds = self.compared(scope, op, read, with);
                scope.flush(&mut ops);
                ops.push(check(holds));
            }
        }
        let mut any: Option<Num> = None;
        for one in &valid.any_of {
            // Kaitai stops at the first that is the number.
            any = Some(match any {
                Some(any) => {
                    let open = any.clone().is(0);
                    let same = self.only_when(scope, &open, |own, scope| {
                        own.compared(scope, BinOp::Eq, read, one)
                    });
                    any | under(same, &open)
                }
                None => self.compared(scope, BinOp::Eq, read, one),
            });
        }
        scope.flush(&mut ops);
        ops.extend(any.map(check));
        if let Some(holds) = &valid.expr {
            scope.it = It::Value(slot(value));
            let holds = self.num(scope, holds);
            scope.flush(&mut ops);
            ops.push(check(holds));
            scope.it = It::Nothing;
        }
        if valid.in_enum {
            let path = attr.enum_name.as_deref().unwrap_or_default();
            match self.find_enum(scope.ty, path) {
                Some(found) if signs_apart(&attr.what) => {
                    let mut any: Num = num(0);
                    for (one, _) in &found.values {
                        any = any | self.read_is(scope, read, *one);
                    }
                    ops.push(check(any));
                }
                Some(found) => {
                    let values = found.values.iter();
                    let known = values.filter(|(value, _)| may_read(&attr.what, *value));
                    let known = known.filter_map(|(value, _)| word(*value));
                    let cases: Vec<_> = known.map(|at| case(at, nothing())).collect();
                    ops.push(switch(slot(value), cases));
                }
                None => self.refuse(scope, "valid/in-enum with no enum"),
            }
        }
        ops
    }

    /// How the number that was just read compares with an expression.
    fn compared(
        &mut self,
        scope: &mut Scope,
        op: BinOp,
        (value, what): (usize, &What),
        with: &Expr,
    ) -> Num {
        if let Some(holds) = self.read_against(scope, op, (value, what), with) {
            return holds;
        }
        let with = self.num(scope, with);
        match op {
            BinOp::Ge => slot(value).at_least(with),
            BinOp::Le => slot(value).at_most(with),
            _ => slot(value).is(with),
        }
    }

    /// What `valid` says of bytes or of a string that is not looked for
    /// ahead of them, as checks after the field: each compares the value
    /// that was just read with another.
    fn valid_beside(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        valid: &Valid,
        sort: &'static str,
    ) -> Vec<Op> {
        let encoding = match named_as(&attr.what) {
            What::Str { encoding, .. } => encoding.clone().or_else(|| self.encoding(scope.ty)),
            _ => None,
        };
        let beside = |op, with: &Expr| {
            let read = Expr::Name("_".into());
            Expr::Binary(op, Box::new(read), Box::new(with.clone()))
        };
        // A list of bytes is bytes: that is what it is compared with here.
        let mut seen = |with: &Expr| match sort {
            "bytes" if Fixed::of(with).is_none() && self.list_of_bytes(scope, with).is_some() => {
                Expr::Cast(Box::new(with.clone()), sort.into())
            }
            _ => with.clone(),
        };
        let [eq, min, max] =
            [&valid.eq, &valid.min, &valid.max].map(|with| with.as_ref().map(&mut seen));
        let any_of: Vec<Expr> = valid.any_of.iter().map(&mut seen).collect();
        // Another value of the same sort, to compare them.
        let alike = |with: &Expr| self.is_value(scope, with).as_ref().map(said) == Some(sort);
        let mut said = [&eq, &min, &max].into_iter().flatten().chain(&any_of);
        if !said.all(alike) {
            self.refuse(scope, format!("valid/on {sort} with other than a constant"));
            return Vec::new();
        }
        let mut said = Vec::new();
        if let Some(eq) = &eq
            && all_fixed(sort, std::slice::from_ref(eq)).is_none()
        {
            said.push(beside(BinOp::Eq, eq));
        }
        for (op, bound) in [(BinOp::Ge, &min), (BinOp::Le, &max)] {
            if let Some(bound) = bound
                && bound_of(bound, (sort, encoding.as_deref())) == Ok(None)
            {
                said.push(beside(op, bound));
            }
        }
        if all_fixed(sort, &any_of).is_none() {
            // Kaitai stops at the first that is the value. Two by two, for
            // an expression that is no deeper than it has to be.
            let same = any_of.iter().map(|one| beside(BinOp::Eq, one));
            let mut any: Vec<Expr> = same.collect();
            while any.len() > 1 {
                let or = |a, b| Expr::Binary(BinOp::Or, Box::new(a), Box::new(b));
                let pair = |pair: &[Expr]| pair.iter().cloned().reduce(or);
                any = any.chunks(2).filter_map(pair).collect();
            }
            said.extend(any);
        }
        let mut ops = Vec::new();
        for said in said {
            (scope.own, scope.it) = (true, It::Other(sort));
            let holds = self.num(scope, &said);
            scope.flush(&mut ops);
            ops.push(check(holds));
            (scope.own, scope.it) = (false, It::Nothing);
        }
        ops
    }

    /// What `valid` says of what is not an integer, as checks after the
    /// field: `sort` is what the field reads.
    /// `bits` is the slot that keeps the bits of a float.
    pub(super) fn valid_of(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        valid: &Valid,
        (sort, bits): (&'static str, Option<usize>),
    ) -> Vec<Op> {
        let mut ops = Vec::new();
        let ranged = valid.min.is_some() || valid.max.is_some();
        let compared = valid.eq.is_some() || !valid.any_of.is_empty();
        match (sort, bits) {
            // A float is compared by its bits.
            ("a float", Some(bits)) => {
                ops = self.valid_float(scope, &attr.what, valid, bits);
                if valid.in_enum {
                    self.refuse(scope, "valid/in-enum on a float");
                }
            }
            // What bytes and strings must be was looked for before them,
            // when a constant says it.
            _ if text(Some(sort)).is_some() => {
                ops = self.valid_beside(scope, attr, valid, sort);
                if valid.in_enum {
                    self.refuse(scope, format!("valid/in-enum on {sort}"));
                }
            }
            // A structure is not compared: what holds of it is said by an
            // expression.
            ("a structure", _) if !(ranged || compared || valid.in_enum) => {}
            _ => {
                self.refuse(scope, format!("valid/on {sort}"));
                return ops;
            }
        }
        if let Some(holds) = &valid.expr {
            (scope.own, scope.it) = (true, It::Other(sort));
            let holds = self.num(scope, holds);
            scope.flush(&mut ops);
            ops.push(check(holds));
            (scope.own, scope.it) = (false, It::Nothing);
        }
        ops
    }
}
