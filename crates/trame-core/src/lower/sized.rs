//! What an expression is, for the size that `_sizeof` says it has.
//!
//! Kaitai asks what an expression is of the description alone, and gives
//! the size that this has: nothing is read for it, and nothing has to be
//! there. So `points[9]._sizeof` is the size of a point, whether there are
//! nine of them or two. Its guide says nothing of all this; what follows is
//! what its compiler answers.
//!
//! - What is computed has no size, but for one of several things that have
//!   one: an element of an array or of a list, the least or the greatest of
//!   them, a side of a condition, what a type of a choice reads. A number
//!   written from 0 to 255 is a byte.
//! - Several things have the size of any of them when they are of one type:
//!   bytes or strings that are found in the same way, numbers of the same
//!   type, structures of the same type. Of these last, which may be read
//!   in bytes of several sizes, the first is what counts.
//! - Whole numbers of several types have the size of the widest, unless
//!   two are as wide and have not the same sign or the same order.

use crate::expr::Expr;
use crate::model::{Attr, Endian, InstanceBody, Number, ValueType, What};
use crate::prim::{Kind, Order, Prim};

use super::Lowerer;
use super::casts::{Cast, seen};
use super::later::IN_THE_END;
use super::reached::of_first_asked;
use super::values::LOOKS;

/// What an expression is.
enum Is<'a> {
    /// What a repeated field reads, all of it.
    Many(usize, &'a Attr),
    /// What a field reads, or one element of it, when its description says
    /// how many bytes it is.
    One(usize, &'a Attr),
    Structure(usize),
    /// A number of a type, with the order of its bytes when that is known.
    Number(Kind, usize, Option<Order>),
    Bits(u8),
    /// A list of things that are each this.
    List(Box<Is<'a>>),
}

/// A number of one byte.
const BYTE: Is = Is::Number(Kind::Unsigned, 1, None);

impl<'a> Lowerer<'a> {
    /// How many bits what an expression names takes, as `_sizeof` says it,
    /// from the type it stands in: `it` is the field that `_` stands for.
    pub(super) fn bits_of(&self, from: usize, it: Option<&'a Attr>, named: &Expr) -> Option<u64> {
        match self.is(from, it, named, &mut { LOOKS })? {
            Is::Many(ty, attr) => self.bits_said(ty, attr),
            Is::One(ty, attr) => {
                let repeat = None;
                let one = Attr {
                    repeat,
                    ..attr.clone()
                };
                self.bits_said(ty, &one)
            }
            Is::Structure(ty) => self.bits_of_type(ty),
            Is::Number(_, bytes, _) => Some(8 * bytes as u64),
            Is::Bits(width) => Some(width.into()),
            Is::List(_) => None,
        }
    }

    /// What an expression is, as a type writes it: nothing that has a size,
    /// or nothing that is known once `left` expressions were looked at.
    fn is(&self, ty: usize, it: Option<&'a Attr>, expr: &Expr, left: &mut usize) -> Option<Is<'a>> {
        *left = left.checked_sub(1)?;
        match expr {
            Expr::Int(0..=255) => Some(BYTE),
            Expr::Name(name) => match (name.as_str(), it) {
                ("_", Some(attr)) if attr.repeat.is_some() => self.is_element(Is::Many(ty, attr)),
                ("_", Some(attr)) => self.is_read(ty, attr),
                (name, _) => self.is_named(ty, name, left),
            },
            Expr::Index(base, _) => self.is_element(self.is(ty, it, base, left)?),
            Expr::Member(base, name) => {
                if let Some(of) = seen(name) {
                    return Some(Is::Structure(of));
                }
                let base = self.is(ty, it, base, left)?;
                match name.as_str() {
                    IN_THE_END => Some(base),
                    name if of_first_asked(name).is_some() => Some(base),
                    name => match self.is_structure(&base) {
                        Some(of) => self.is_named(of, name, left),
                        None if matches!(name, "first" | "last" | "min" | "max") => {
                            self.is_element(base)
                        }
                        None => None,
                    },
                }
            }
            Expr::Cast(_, written) => match written.strip_suffix("[]") {
                Some(of) => Some(Is::List(Box::new(self.is_cast(ty, of)?))),
                None => self.is_cast(ty, written),
            },
            Expr::Array(items) => {
                let mut items = items.iter().map(|item| self.is(ty, it, item, left));
                let first = items.next()??;
                let all = items.try_fold(first, |all, item| self.both(all, item?))?;
                Some(Is::List(Box::new(all)))
            }
            Expr::Ternary(_, one, other) => {
                let one = self.is(ty, it, one, left)?;
                self.both(one, self.is(ty, it, other, left)?)
            }
            _ => None,
        }
    }

    /// What a name is in a type: a parameter before a field, a field before
    /// an instance.
    fn is_named(&self, ty: usize, name: &str, left: &mut usize) -> Option<Is<'a>> {
        match name {
            "_root" => return Some(Is::Structure(self.top(ty))),
            "_parent" => return self.above[ty].map(Is::Structure),
            _ => {}
        }
        let node = self.nodes[ty].ty;
        if let Some(param) = node.params.iter().find(|param| param.id == name) {
            return self.is_typed(ty, param.ty.as_ref()?);
        }
        let mut fields = node.seq.iter();
        if let Some(attr) = fields.find(|attr| attr.id.as_deref() == Some(name)) {
            return self.is_read(ty, attr);
        }
        let instance = node.instances.iter().find(|one| one.id == name)?;
        match &instance.body {
            InstanceBody::Read { attr, .. } => self.is_read(ty, attr),
            InstanceBody::Value { value, .. } => self.is(ty, None, value, left),
        }
    }

    /// What a field reads.
    fn is_read(&self, ty: usize, attr: &'a Attr) -> Option<Is<'a>> {
        match (&attr.repeat, &attr.extent) {
            (Some(_), _) => Some(Is::Many(ty, attr)),
            (None, None) => self.is_of(ty, attr, &attr.what),
            (None, Some(_)) => Some(Is::One(ty, attr)),
        }
    }

    /// What a field reads, or a type that it may read, when no number of
    /// bytes is said of it.
    fn is_of(&self, ty: usize, attr: &'a Attr, what: &'a What) -> Option<Is<'a>> {
        match what {
            What::Number(number) => Some(self.is_number(ty, *number)),
            What::Bits { width, .. } => Some(Is::Bits(*width)),
            What::User { path, .. } => self.find_type(ty, path).map(Is::Structure),
            What::Switch(choice) => {
                // Bytes or a string of a choice have no size of their own.
                let sized = |is: &Is| !matches!(is, Is::One(..));
                let of = |what| self.is_of(ty, attr, what).filter(sized);
                let mut cases = choice.cases.iter().map(|(_, what)| of(what));
                let first = cases.next()??;
                cases.try_fold(first, |all, case| self.both(all, case?))
            }
            _ => Some(Is::One(ty, attr)),
        }
    }

    fn is_number(&self, ty: usize, number: Number) -> Is<'a> {
        match number {
            Number::Exact(prim) => Is::Number(prim.kind(), prim.size(), prim.order()),
            Number::Default { kind, bytes } => {
                let order = match self.endian(ty) {
                    Some((_, Endian::Fixed(order))) => Some(*order),
                    _ => None,
                };
                Is::Number(kind, bytes, order)
            }
        }
    }

    /// What a parameter is, by the type that it declares.
    fn is_typed(&self, ty: usize, of: &ValueType) -> Option<Is<'a>> {
        match of {
            ValueType::Number(number) => Some(self.is_number(ty, *number)),
            ValueType::Bits(width) => Some(Is::Bits(*width)),
            ValueType::User(path) => self.find_type(ty, path).map(Is::Structure),
            ValueType::Array(of) => Some(Is::List(Box::new(self.is_typed(ty, of)?))),
            _ => None,
        }
    }

    /// What something is that is seen as a type.
    fn is_cast(&self, ty: usize, written: &str) -> Option<Is<'a>> {
        let number = |order: &str| Prim::from_name(&format!("{written}{order}"));
        if let Some(prim) = number("") {
            return Some(self.is_number(ty, Number::Exact(prim)));
        }
        if let Some(prim) = number("le") {
            let (kind, bytes) = (prim.kind(), prim.size());
            return Some(self.is_number(ty, Number::Default { kind, bytes }));
        }
        let width = written
            .strip_prefix('b')
            .and_then(|width| width.parse().ok());
        match (width, self.cast(ty, written)) {
            (Some(width), _) => Some(Is::Bits(width)),
            (None, Cast::Type(of)) => Some(Is::Structure(of)),
            _ => None,
        }
    }

    /// The type of what is a structure, whatever bytes it is read in.
    fn is_structure(&self, is: &Is<'a>) -> Option<usize> {
        match is {
            Is::Structure(ty) => Some(*ty),
            Is::One(ty, attr) => match self.is_of(*ty, attr, &attr.what)? {
                Is::Structure(ty) => Some(ty),
                _ => None,
            },
            _ => None,
        }
    }

    /// What an element is of an array, of a list or of bytes.
    fn is_element(&self, is: Is<'a>) -> Option<Is<'a>> {
        match is {
            Is::Many(ty, attr) if attr.extent.is_some() => Some(Is::One(ty, attr)),
            Is::Many(ty, attr) => self.is_of(ty, attr, &attr.what),
            Is::List(one) => Some(*one),
            Is::One(_, attr) => match attr.what {
                What::Bytes | What::Opaque | What::Magic(_) => Some(BYTE),
                _ => None,
            },
            _ => None,
        }
    }

    /// What one of two things is, whichever it is.
    fn both(&self, one: Is<'a>, other: Is<'a>) -> Option<Is<'a>> {
        if let (Some(ty), Some(also)) = (self.is_structure(&one), self.is_structure(&other)) {
            return (ty == also).then_some(one);
        }
        match (&one, &other) {
            (Is::Number(kind, bytes, order), Is::Number(also, others, as_well)) => {
                let float = |kind: &Kind| *kind == Kind::Float;
                match (float(kind), float(also)) {
                    (false, false) if bytes == others && *bytes == 1 => Some(one),
                    (false, false) if bytes < others => Some(other),
                    (false, false) if bytes > others => Some(one),
                    _ => ((kind, bytes, order) == (also, others, as_well)).then_some(one),
                }
            }
            (Is::Bits(width), Is::Bits(also)) => (width == also).then_some(one),
            (Is::One(ty, attr), Is::One(also, of)) => {
                let text = |ty: usize, attr: &Attr| match &attr.what {
                    What::Str {
                        encoding,
                        zero_ended,
                    } => {
                        let encoding = encoding.clone().or_else(|| self.encoding(ty));
                        Some((encoding, *zero_ended))
                    }
                    _ => None,
                };
                let alike = match (text(*ty, attr), text(*also, of)) {
                    (None, None) => attr.what == of.what,
                    (one, other) => one == other,
                };
                (alike && attr.extent == of.extent).then_some(one)
            }
            (Is::Many(..) | Is::List(_), Is::Many(..) | Is::List(_)) => {
                let one = self.both(self.is_element(one)?, self.is_element(other)?)?;
                Some(Is::List(Box::new(one)))
            }
            _ => None,
        }
    }
}
