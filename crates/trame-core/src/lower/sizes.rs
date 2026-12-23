//! Sizes known before anything is read: of a type, of a field, and of what
//! `sizeof` names.
//!
//! The guide of Kaitai says nothing of `_sizeof` and `sizeof<>`: its test
//! suite gives the size of a number, of bytes of a constant size, of a
//! structure whose fields all have one, and of a field with a `size`,
//! which is that size. Two readings are added, for what the descriptions
//! of its gallery ask:
//!
//! - what is asked of an instance read like a field is what its
//!   description says, as for a field of the sequence: where it is read
//!   changes nothing of its size;
//! - a field under a condition has a size when it takes no byte where it
//!   is there: it takes none either way.

use crate::expr::Expr;
use crate::model::{Attr, Extent, Library, Number, Repeat, Size, What};
use crate::plan::Num;
use crate::plan::build::num;
use crate::prim::Prim;

use super::casts::seen;
use super::paths::chain;
use super::scope::Scope;
use super::{Lowerer, Source};

/// Through how many types inside one another a size is worked out.
const SIZED: usize = 64;

/// The sizes, in bits, that the types of a library have before anything is
/// read, for whoever works a value out without a plan.
pub(crate) struct Sizes<'a>(Lowerer<'a>);

impl<'a> Sizes<'a> {
    pub(crate) fn new(library: &'a Library) -> Sizes<'a> {
        Sizes(Lowerer::new(Source {
            library,
            again: None,
        }))
    }

    /// That of a type, by its place in [`crate::model::tree::Tree`].
    pub(crate) fn of_type(&self, ty: usize) -> Option<u64> {
        self.0.bits_of_type(ty, &mut Vec::new())
    }

    /// That of what an expression names, from the type it stands in.
    pub(crate) fn of(&self, from: usize, named: &Expr) -> Option<u64> {
        self.0.bits_of(from, named)
    }

    /// That of what `sizeof<name>` names.
    pub(crate) fn of_name(&self, from: usize, name: &str) -> Option<u64> {
        self.0.bits_of_name(from, name)
    }
}

impl<'a> Lowerer<'a> {
    /// How many bits the sequence of a type takes, when that is known
    /// without reading anything: every field is there and has a size of
    /// its own. `inside` is the types this one is sized for, each inside
    /// the one before: a type inside itself has no such size, nor one
    /// more than [`SIZED`] types down.
    pub(super) fn bits_of_type(&self, ty: usize, inside: &mut Vec<usize>) -> Option<u64> {
        if inside.len() >= SIZED || inside.contains(&ty) {
            return None;
        }
        inside.push(ty);
        let mut fields = self.nodes[ty].ty.seq.iter();
        let total = fields.try_fold(0u64, |total, attr| {
            // What is not bits starts on a byte.
            let start = match attr.what {
                What::Bits { .. } => total,
                _ => total.next_multiple_of(8),
            };
            // A field that may not be there, and takes nothing where it
            // is, still ends a byte that bits began: only where it is.
            if attr.cond.is_some() && start != total {
                return None;
            }
            start.checked_add(self.bits_of_field(ty, attr, inside)?)
        });
        inside.pop();
        total
    }

    /// How many bits a field takes, all its elements together, when that
    /// is known without reading anything. A field under a condition takes
    /// as many whether it is there or not only when it takes none.
    pub(super) fn bits_of_field(
        &self,
        ty: usize,
        attr: &Attr,
        inside: &mut Vec<usize>,
    ) -> Option<u64> {
        let bits = self.bits_where_read(ty, attr, inside)?;
        (attr.cond.is_none() || bits == 0).then_some(bits)
    }

    /// How many bits a field takes where it is read, all its elements
    /// together.
    fn bits_where_read(&self, ty: usize, attr: &Attr, inside: &mut Vec<usize>) -> Option<u64> {
        let fixed = |count: &Expr| u64::try_from(self.constant(ty, count)?).ok();
        let count = match &attr.repeat {
            Some(Repeat::ToEnd | Repeat::Until(_) | Repeat::Many { .. }) => return None,
            Some(Repeat::Times(count)) => fixed(count)?,
            None => 1,
        };
        let one = match (&attr.extent, &attr.what) {
            (Some(Extent::Sized { size, .. }), _) => match size {
                Size::Bytes(len) => fixed(len)?.checked_mul(8)?,
                Size::ToEnd => return None,
            },
            (Some(Extent::Terminated(_)), _) => return None,
            (None, What::Magic(fixed)) => 8 * fixed.len() as u64,
            (None, What::Number(Number::Exact(prim))) => 8 * prim.size() as u64,
            (None, What::Number(Number::Default { bytes, .. })) => 8 * *bytes as u64,
            (None, What::Bits { width, .. }) => u64::from(*width),
            // A structure that ends inside a byte has no size in bytes.
            (None, What::User { path, .. }) => {
                let callee = self.find_type(ty, path)?;
                let bits = self.bits_of_type(callee, inside)?;
                (bits % 8 == 0).then_some(bits)?
            }
            (None, What::Bytes | What::Str { .. } | What::Switch(_)) => return None,
            (None, What::Opaque | What::Text(_) | What::Composite { .. }) => return None,
            (None, What::TypeParam(_)) => return None,
        };
        count.checked_mul(one)
    }

    /// The field that names lead to from a type, each a field of the
    /// structure before it, and the type it stands in. A name may be that
    /// of an instance read like a field: its size is what its description
    /// says, wherever it is read.
    fn attr_named(&self, mut ty: usize, names: &[&str]) -> Option<(usize, &'a Attr)> {
        let (last, through) = names.split_last()?;
        let place = |ty: usize, name: &str| {
            let mut fields = self.nodes[ty].ty.seq.iter();
            let field = fields.position(|attr| attr.id.as_deref() == Some(name));
            field.or_else(|| self.instance_at(ty, name))
        };
        let mut through = through.iter();
        while let Some(name) = through.next() {
            let at = place(ty, name)?;
            let next = through.as_slice().first().and_then(|name| seen(name));
            ty = match (next, &self.attr_at(ty, at).what) {
                (Some(cast), _) => {
                    through.next();
                    Some(cast).filter(|cast| self.reads(ty, at, *cast))?
                }
                (None, What::User { path, .. }) => self.find_type(ty, path)?,
                _ => return None,
            };
        }
        Some((ty, self.attr_at(ty, place(ty, last)?)))
    }

    /// How many bits what an expression names takes: a field or an
    /// instance read like one, named from the type the expression stands
    /// in or from the first type, or one of these types itself.
    pub(super) fn bits_of(&self, from: usize, named: &Expr) -> Option<u64> {
        let plain = self.uncast(from, named);
        let mut names = chain(plain.as_ref().unwrap_or(named))?;
        let mut ty = from;
        if names[0] == "_root" {
            while let Some(parent) = self.nodes[ty].parent {
                ty = parent;
            }
            names.remove(0);
        }
        if names.is_empty() {
            return self.bits_of_type(ty, &mut Vec::new());
        }
        let (ty, attr) = self.attr_named(ty, &names)?;
        self.bits_of_field(ty, attr, &mut Vec::new())
    }

    /// How many bits a type takes, by the name `sizeof` gives it: a
    /// number, bits, or a type of the description.
    pub(super) fn bits_of_name(&self, from: usize, name: &str) -> Option<u64> {
        let number = |order: &str| Prim::from_name(&format!("{name}{order}"));
        if let Some(prim) = number("").or_else(|| number("le")) {
            return Some(8 * prim.size() as u64);
        }
        let digits = name.strip_prefix('b').map(|rest| {
            let order = rest.strip_suffix("le").or(rest.strip_suffix("be"));
            order.unwrap_or(rest)
        });
        if let Some(width) = digits.and_then(|digits| digits.parse::<u64>().ok()) {
            return (1..=64).contains(&width).then_some(width);
        }
        let path: Vec<String> = name.split("::").map(str::to_string).collect();
        self.bits_of_type(self.find_type(from, &path)?, &mut Vec::new())
    }

    /// A size in bytes as a number of the plan, or the refusal of what has
    /// none: `construct` says how it was asked for.
    pub(super) fn sized(&mut self, scope: &Scope, bits: Option<u64>, construct: &str) -> Num {
        let bytes = bits.filter(|bits| bits % 8 == 0).map(|bits| bits / 8);
        match bytes.and_then(|bytes| i64::try_from(bytes).ok()) {
            Some(bytes) => num(bytes),
            None => self.bad(scope, format!("expr/{construct} of what has no fixed size")),
        }
    }
}
