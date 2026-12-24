//! What has a size before it is read.
//!
//! A field has one when it is always as long: numbers, bits, fixed bytes,
//! what a size written as a constant bounds, a structure of such fields, and
//! any of these read a number of times that is a constant. A condition does
//! not matter: a field that may not be there counts as if it were.
//!
//! Which types have a size is worked out once for all of them, and without
//! recursion: a type is looked at once, after those it reads.

use super::Typing;
use super::names::Slot;
use super::{Kind, Scope, Wrong};
use crate::expr::Expr;
use crate::lower::Sizes;
use crate::model::{Attr, Extent, Repeat, Size, Switch, ValueType, What};

/// Whether an expression names nothing of the file: it is the same number in
/// all of them.
fn constant(expr: &Expr) -> bool {
    let mut left = vec![expr];
    while let Some(expr) = left.pop() {
        if matches!(expr, Expr::Name(_)) {
            return false;
        }
        left.extend(expr.parts());
    }
    true
}

/// Whether a field takes as many bytes in every file, or the type that
/// settles it.
enum Fixed {
    Yes,
    No,
    /// As the type is.
    As(usize),
}

/// Which types are always as long, by their index in the tree.
pub(super) fn fixed_types(typing: &Typing) -> Vec<bool> {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        New,
        Open,
        Done(bool),
    }
    let nodes = typing.tree.nodes();
    let mut states = vec![State::New; nodes.len()];
    for start in 0..nodes.len() {
        if states[start] != State::New {
            continue;
        }
        states[start] = State::Open;
        // The types being looked at, each inside the one before it, and the
        // field of each that is next.
        let mut open = vec![(start, 0)];
        while let Some((ty, next)) = open.last_mut() {
            let Some(attr) = nodes[*ty].ty.seq.get(*next) else {
                states[*ty] = State::Done(true);
                open.pop();
                continue;
            };
            let fixed = match typing.fixed(*ty, attr, true) {
                Fixed::Yes => true,
                Fixed::No => false,
                Fixed::As(inner) => match states[inner] {
                    State::Done(fixed) => fixed,
                    // It holds itself: its size is that of nothing.
                    State::Open => false,
                    State::New => {
                        states[inner] = State::Open;
                        open.push((inner, 0));
                        continue;
                    }
                },
            };
            match fixed {
                true => *next += 1,
                false => {
                    states[*ty] = State::Done(false);
                    open.pop();
                }
            }
        }
    }
    states
        .into_iter()
        .map(|state| state == State::Done(true))
        .collect()
}

impl<'a> Typing<'a> {
    /// Whether a field that a type writes is always as long. Its elements
    /// alone are looked at when `whole` is not asked for.
    fn fixed(&self, ty: usize, attr: &Attr, whole: bool) -> Fixed {
        let repeated = match &attr.repeat {
            Some(Repeat::Times(count)) => constant(count),
            Some(_) => false,
            None => true,
        };
        if whole && !repeated {
            return Fixed::No;
        }
        let bounded = match &attr.extent {
            Some(Extent::Sized {
                size: Size::Bytes(size),
                ..
            }) => Some(constant(size)),
            Some(_) => Some(false),
            None => None,
        };
        let yes = |yes: bool| if yes { Fixed::Yes } else { Fixed::No };
        match (&attr.what, bounded) {
            (What::Switch(_), _) => Fixed::No,
            (_, Some(fixed)) => yes(fixed),
            (What::Magic(_) | What::Number(_) | What::Bits { .. }, None) => Fixed::Yes,
            (What::User { path, .. }, None) => match self.tree.find_type(ty, path) {
                Some(found) => Fixed::As(found),
                // Nothing is said of a type that is told missing already.
                None => Fixed::Yes,
            },
            // What a composite or a type given holds is not looked at.
            (What::Composite { .. } | What::TypeParam(_), None) => Fixed::Yes,
            (What::Bytes | What::Str { .. } | What::Opaque | What::Text(_), None) => Fixed::No,
        }
    }

    /// The type that a choice reads, when it is the same in every case: a
    /// structure whatever it is handed, a string whatever ends it.
    fn only_type<'w>(&self, ty: usize, choice: &'w Switch<What>) -> Option<&'w What> {
        let mut types = choice.cases.iter().map(|(_, what)| what);
        let first = types.next()?;
        let same = |other: &What| match (first, other) {
            (What::User { path, .. }, What::User { path: other, .. }) => {
                self.tree.find_type(ty, path) == self.tree.find_type(ty, other)
            }
            (What::Str { .. }, What::Str { .. }) => true,
            (first, other) => first == other,
        };
        types.all(same).then_some(first)
    }

    pub(super) fn type_has_size(&self, ty: usize) -> bool {
        self.fixed.get(ty).copied().unwrap_or(true)
    }

    /// Whether what a type names of its own has a size. A choice has that
    /// of its type, when it is the same in every case: that is asked of the
    /// field alone, and a type that holds a choice has no size.
    fn field_has_size(&self, ty: usize, attr: &Attr, whole: bool) -> bool {
        let one = match &attr.what {
            What::Switch(choice) => match self.only_type(ty, choice) {
                Some(what) => {
                    // A number is read as if nothing were said of its bytes.
                    let stands = matches!(what, What::Number(_) | What::Bits { .. });
                    &Attr {
                        what: what.clone(),
                        extent: attr.extent.clone().filter(|_| !stands),
                        ..attr.clone()
                    }
                }
                None => return false,
            },
            _ => attr,
        };
        match self.fixed(ty, one, whole) {
            Fixed::Yes => true,
            Fixed::No => false,
            Fixed::As(found) => self.type_has_size(found),
        }
    }

    fn value_has_size(&self, ty: usize, value: &ValueType) -> bool {
        match value {
            ValueType::Number(_) | ValueType::Bits(_) => true,
            ValueType::User(path) => {
                let found = self.tree.find_type(ty, path);
                found.is_none_or(|found| self.type_has_size(found))
            }
            _ => false,
        }
    }

    /// `value._sizeof`: that the value has a size.
    pub(super) fn size_of(
        &self,
        at: &Scope<'a>,
        value: &Expr,
        depth: usize,
    ) -> Result<Kind<'a>, Wrong> {
        // A field has a size that what it holds alone does not show.
        let mut named = None;
        let kind = match value {
            Expr::Member(base, name) if name != "_sizeof" => {
                let base = self.at_depth(at, base, depth)?;
                if let Kind::Struct(ty) = base {
                    named = self.slot(ty, name).map(|slot| (ty, slot, true));
                }
                self.member_of(at, &base, name, depth)?
            }
            _ => self.at_depth(at, value, depth)?,
        };
        if let Expr::Name(name) = value {
            named = self.slot(at.ty, name).map(|slot| (at.ty, slot, true));
        }
        if let Expr::Index(base, _) = value
            && let Expr::Name(name) = &**base
        {
            named = self.slot(at.ty, name).map(|slot| (at.ty, slot, false));
        }
        let fixed = match (named, &kind) {
            (_, Kind::Unknown) => true,
            (Some((ty, Slot::Field(attr), whole)), _) => self.field_has_size(ty, attr, whole),
            (Some((ty, Slot::Param(param), true)), _) => {
                let ty_of = param.ty.as_ref();
                ty_of.is_some_and(|value| self.value_has_size(ty, value))
            }
            (_, Kind::Struct(ty)) => self.type_has_size(*ty),
            _ => false,
        };
        // One of several things that have a size has one as well.
        let sizes = || self.sizes.get_or_init(|| Sizes::new(self.library));
        let fixed = fixed || sizes().of(at.ty, at.read, value).is_some();
        match fixed {
            true => Ok(Kind::Int),
            false => Err(Wrong::NoSize(self.said(&kind))),
        }
    }
}
