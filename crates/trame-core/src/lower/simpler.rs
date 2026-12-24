//! Expressions written more simply, before anything is lowered: what they
//! are worth is the same, and a plan can say it.
//!
//! - A cast that says what its base already is changes nothing, and is
//!   taken out: `name.as<str>` of a string, `body.as<bytes>` of bytes,
//!   `list.as<u1[]>` of an array of `u1`, `ratio.as<f8>` of a float. The
//!   base is a field, an instance that is read, a parameter, or a constant:
//!   any value that is known to be bytes or a string, `_` where a field
//!   says what it reads included.
//! - Nor does a cast to what says less of a value than it is: to `struct`,
//!   to `io` or to `any`. One that is asked for what such a value does not
//!   have stays: Kaitai refuses it, whatever the value is.
//! - An element of an array that is seen as an array is the element, seen as
//!   what the cast says of each: `list.as<u2[]>[0]` is `list[0].as<u2>`.
//!   There are as many of them.
//! - An element of a list of constants, at a constant place, is that
//!   constant: `[[1, 2], [3]][0][1]` is `2`.
//!
//! Anything else is left as it is, and refused by name where a plan cannot
//! say it. The data of a file is worked out from the description as it is
//! written.

use crate::expr::{Expr, MAX_DEPTH};
use crate::model::store::MAX_TYPE_DEPTH;
use crate::model::{Attr, InstanceBody, Number, Repeat, Type, ValueType, What, check};
use crate::prim::{Kind, Prim};

use super::casts::Cast;
use super::fields::named_as;
use super::given::each;
use super::paths::chain;
use super::values;
use super::{Lowerer, Rewritten, Source};

/// The library with its expressions written more simply. Nothing when none
/// is written another way.
pub(super) fn simpler(source: Source) -> Option<Rewritten> {
    let simpler = |known: &Lowerer, ty, expr: &mut Expr| known.simpler(ty, expr, MAX_DEPTH);
    rewritten(source, may_be_simpler, of_what_is_read, simpler)
}

/// The library with expressions written another way: `may` says of one
/// whether it is worth a look, and `write` writes one of this type, once
/// `whole` has written those of the type. Both say whether they did. Nothing
/// when none is.
pub(super) fn rewritten(
    source: Source,
    may: impl Fn(&Expr) -> bool,
    whole: impl Fn(&mut Type) -> bool,
    mut write: impl FnMut(&Lowerer, usize, &mut Expr) -> bool,
) -> Option<Rewritten> {
    let mut exprs = to_copy(source)?.into_iter().flat_map(|(_, exprs)| exprs);
    if !exprs.any(&may) {
        return None;
    }
    let mut written = Rewritten::of(source);
    let mut any = false;
    let mut looked: Option<Lowerer> = None;
    written.each_type(&mut |ty, one| {
        any |= whole(one);
        each(one, &mut |expr| {
            if may(expr) {
                let known = looked.get_or_insert_with(|| Lowerer::new(source));
                let ty = ty.or(known.inside[0]).unwrap_or(0);
                any |= write(known, ty, expr);
            }
        });
    });
    any.then_some(written)
}

/// Every type of what is lowered, with the expressions that it writes.
/// Nothing when a type nests deeper than the stored form keeps, or anything
/// it holds: that is refused by name, and not copied.
pub(super) fn to_copy(source: Source<'_>) -> Option<Vec<(&Type, Vec<&Expr>)>> {
    let roots = source.library.roots.iter().chain(source.again);
    let mut left: Vec<(&Type, usize)> = roots.map(|root| (root, 1)).collect();
    let mut found = Vec::new();
    while let Some((ty, depth)) = left.pop() {
        if depth > MAX_TYPE_DEPTH {
            return None;
        }
        found.push((ty, check::expressions(ty)?));
        left.extend(ty.types.iter().map(|ty| (ty, depth + 1)));
    }
    Some(found)
}

/// Whether an expression has a cast, or an element of a list written out.
fn may_be_simpler(expr: &Expr) -> bool {
    let mut left = vec![expr];
    while let Some(part) = left.pop() {
        match part {
            Expr::Cast(..) => return true,
            // A list in a list is reached by its own element.
            Expr::Index(base, _) if matches!(**base, Expr::Array(_)) => return true,
            _ => left.extend(part.parts()),
        }
    }
    false
}

/// Takes a cast to what a field reads out of what the field says of an
/// element that it read: `_.as<str>` of a string is `_`. Says whether it
/// did.
fn of_what_is_read(ty: &mut Type) -> bool {
    let mut read: Vec<&mut Attr> = ty.seq.iter_mut().collect();
    for instance in &mut ty.instances {
        if let InstanceBody::Read { attr, .. } = &mut instance.body {
            read.push(attr);
        }
    }
    let mut any = false;
    for attr in read {
        let is = match named_as(&attr.what) {
            What::Bytes | What::Magic(_) => "bytes",
            What::Str { .. } => "str",
            _ => continue,
        };
        let until = match &mut attr.repeat {
            Some(Repeat::Until(until)) => Some(until),
            _ => None,
        };
        let valid = attr.valid.as_mut().and_then(|valid| valid.expr.as_mut());
        for expr in until.into_iter().chain(valid) {
            any |= uncast_it(expr, is, MAX_DEPTH);
        }
    }
    any
}

/// The same for one expression, as far down as `left`.
fn uncast_it(expr: &mut Expr, is: &str, left: usize) -> bool {
    let Some(left) = left.checked_sub(1) else {
        return false;
    };
    let mut any = false;
    for part in expr.parts_mut() {
        any |= uncast_it(part, is, left);
    }
    let it = |base: &Expr| matches!(base, Expr::Name(name) if name == "_");
    if matches!(expr, Expr::Cast(base, written) if written == is && it(base)) {
        *expr = Expr::Name("_".into());
        return true;
    }
    any
}

/// What a constant is: two of one kind may stand in one list.
#[derive(PartialEq)]
enum Sort {
    Integer,
    Float,
    Text,
    Truth,
    List(Box<Sort>),
}

/// Nothing for what is not a constant, or a list of several sorts.
fn sort_of(expr: &Expr) -> Option<Sort> {
    Some(match expr {
        Expr::Int(_) => Sort::Integer,
        Expr::Float(_) => Sort::Float,
        Expr::Str(_) => Sort::Text,
        Expr::Bool(_) => Sort::Truth,
        Expr::Array(items) => {
            let mut sorts = items.iter().map(sort_of);
            let first = sorts.next()??;
            let same = sorts.all(|sort| sort.as_ref() == Some(&first));
            same.then(|| Sort::List(Box::new(first)))?
        }
        _ => return None,
    })
}

impl Lowerer<'_> {
    /// Writes an expression of a type more simply, from the inside out, as
    /// far down as `left`. Says whether it did.
    fn simpler(&self, ty: usize, expr: &mut Expr, left: usize) -> bool {
        let Some(left) = left.checked_sub(1) else {
            return false;
        };
        let mut any = false;
        let more = asks_more(expr);
        for (place, part) in expr.parts_mut().into_iter().enumerate() {
            let part = match part {
                Expr::Cast(base, _) if more && place == 0 => &mut **base,
                part => part,
            };
            any |= self.simpler(ty, part, left);
        }
        let instead = match expr {
            _ if let Some(one) = self.one_by_one(ty, expr) => one,
            Expr::Cast(base, written) if self.is_already(ty, base, written) => (**base).clone(),
            Expr::Index(base, index) => match (&**base, &**index) {
                (Expr::Array(items), Expr::Int(at)) if sort_of(base).is_some() => {
                    match usize::try_from(*at).ok().and_then(|at| items.get(at)) {
                        Some(item) => item.clone(),
                        None => return any,
                    }
                }
                _ => return any,
            },
            _ => return any,
        };
        *expr = instead;
        true
    }

    /// What is asked of an array that is seen as another, asked of the array
    /// that it is. Nothing for anything else: bytes, a list written out, and
    /// what is asked of all the elements together.
    fn one_by_one(&self, from: usize, expr: &Expr) -> Option<Expr> {
        let (Expr::Index(cast, _) | Expr::Member(cast, _)) = expr else {
            return None;
        };
        let Expr::Cast(base, written) = &**cast else {
            return None;
        };
        let of = written.strip_suffix("[]")?;
        let array = matches!(self.sort_in_type(from, base), values::Sort::Many(_));
        if !array || self.listed_in(from, base).is_some() {
            return None;
        }
        let one = match expr {
            Expr::Index(_, index) => Expr::Index(base.clone(), index.clone()),
            Expr::Member(_, name) if name == "size" => {
                return Some(Expr::Member(base.clone(), name.clone()));
            }
            Expr::Member(_, name) if matches!(name.as_str(), "first" | "last") => {
                Expr::Member(base.clone(), name.clone())
            }
            _ => return None,
        };
        Some(Expr::Cast(one.into(), of.to_string()))
    }

    /// Whether what stands before a cast is already what the cast says.
    fn is_already(&self, from: usize, base: &Expr, written: &str) -> bool {
        let (one, many) = match written.strip_suffix("[]") {
            Some(one) => (one, true),
            None => (written, false),
        };
        // Whatever it is, it is no less than that.
        if let "struct" | "io" | "any" = one {
            return true;
        }
        // A number seen as an integer is lowered as it is written.
        if !many && matches!(self.cast(from, one), Cast::Integer { .. }) {
            return false;
        }
        match self.sort_in_type(from, base) {
            values::Sort::Text => return written == "str",
            values::Sort::Bytes => return written == "bytes",
            _ => {}
        }
        match base {
            Expr::Str(_) => return written == "str",
            Expr::Float(_) => return written == "f8",
            Expr::Array(items) => {
                let byte = |item: &Expr| matches!(item, Expr::Int(0..=255));
                return written == "bytes" && !items.is_empty() && items.iter().all(byte);
            }
            _ => {}
        }
        let plain = self.uncast(from, base);
        let Some(names) = chain(plain.as_ref().unwrap_or(base)) else {
            return false;
        };
        let Some((ty, names)) = self.named_from(from, &names) else {
            return false;
        };
        if let [name] = names
            && let Some(param) = self.nodes[ty].ty.params.iter().find(|one| one.id == *name)
        {
            return match (&param.ty, many) {
                (Some(ValueType::Array(of)), true) => is_a(of, one),
                (Some(ty), false) => is_a(ty, one),
                // One with no type is bytes.
                (None, many) => !many && one == "bytes" && param.enum_name.is_none(),
                _ => false,
            };
        }
        let Some((owner, attr)) = self.attr_named(ty, names) else {
            return false;
        };
        if attr.repeat.is_some() != many {
            return false;
        }
        match &attr.what {
            What::Bytes | What::Magic(_) => one == "bytes",
            What::Str { .. } => one == "str",
            What::Number(number) => is_a(&ValueType::Number(*number), one),
            what => {
                let cast = self.cast(from, one);
                many && self.type_of(owner, what).map(Cast::Type) == Some(cast)
            }
        }
    }
}

/// Whether an expression asks of a value seen as `struct`, `io` or `any` what
/// such a value does not have.
fn asks_more(expr: &Expr) -> bool {
    let (base, name) = match expr {
        Expr::Member(base, name) => (base, name.as_str()),
        Expr::Index(base, _) | Expr::Call(base, ..) => (base, ""),
        _ => return false,
    };
    let Expr::Cast(_, written) = &**base else {
        return false;
    };
    match written.as_str() {
        "struct" => !matches!(name, "_io" | "_parent"),
        "io" => !matches!(name, "size" | "pos" | "eof"),
        "any" => true,
        _ => false,
    }
}

/// Whether a value of this type is what a cast to `written` gives, with
/// nothing to check. A float of four bytes is one of eight.
fn is_a(ty: &ValueType, written: &str) -> bool {
    let number = |order: &str| Prim::from_name(&format!("{written}{order}"));
    let cast = number("").or_else(|| number("le"));
    match (ty, cast) {
        (ValueType::Str, None) => written == "str",
        (ValueType::Bytes, None) => written == "bytes",
        (ValueType::Number(held), Some(cast)) => {
            let (kind, bytes) = match held {
                Number::Exact(prim) => (prim.kind(), prim.size()),
                Number::Default { kind, bytes } => (*kind, *bytes),
            };
            let wider = kind == Kind::Float && bytes < cast.size();
            kind == cast.kind() && (bytes == cast.size() || wider)
        }
        _ => false,
    }
}
