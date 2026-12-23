//! What `valid` says a number must be, as checks after the field. What it
//! says of bytes and strings is looked for before, with their constants
//! and in their order.
//! Of a structure it says what holds once the structure is read: an
//! expression that names what the structure gives back (`_.len`). What it
//! says of a float is in the module of floats.

use crate::model::{Attr, Valid};
use crate::plan::build::{case, check, slot, switch};
use crate::plan::{Num, Op};

use super::Lowerer;
use super::bytes::text;
use super::divisions::under;
use super::fields::nothing;
use super::numbers::word;
use super::scope::{It, Scope};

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
        if let Some(eq) = &valid.eq {
            let eq = self.num(scope, eq);
            scope.flush(&mut ops);
            ops.push(check(slot(value).is(eq)));
        }
        if let Some(min) = &valid.min {
            let min = self.num(scope, min);
            scope.flush(&mut ops);
            ops.push(check(slot(value).at_least(min)));
        }
        if let Some(max) = &valid.max {
            let max = self.num(scope, max);
            scope.flush(&mut ops);
            ops.push(check(slot(value).at_most(max)));
        }
        let mut any: Option<Num> = None;
        for one in &valid.any_of {
            let mark = scope.mark();
            let mut same = slot(value).is(self.num(scope, one));
            // Kaitai stops at the first that is the number.
            if let Some(any) = &any {
                let open = any.clone().is(0);
                scope.only(mark, &open);
                same = under(same, &open);
            }
            any = Some(match any {
                Some(any) => any | same,
                None => same,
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
                Some(found) => {
                    let known = |(value, _): &(i128, String)| word(*value);
                    let cases: Vec<_> = found.values.iter().filter_map(known).collect();
                    let cases: Vec<_> = cases.into_iter().map(|at| case(at, nothing())).collect();
                    ops.push(switch(slot(value), cases));
                }
                None => self.refuse(scope, "valid/in-enum with no enum"),
            }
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
            // What bytes and strings must be was looked for before them.
            _ if text(Some(sort)).is_some() => {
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
