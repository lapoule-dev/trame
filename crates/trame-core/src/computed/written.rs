//! What a description says of a field that is to be written, over the values
//! that it is written from.

use super::*;
use crate::model::{Extent, Size};
use crate::prim::Order;

/// A field of a structure, as its description says it: all the elements of a
/// repeated one, or one of them.
#[derive(Clone, Copy)]
pub(crate) struct Slot<'a>(Holding<'a>);

impl<'a> Slot<'a> {
    pub fn attr(&self) -> &'a Attr {
        self.0.attr
    }

    /// The structure that has it.
    pub fn by(&self) -> At {
        self.0.by
    }

    /// Its place in the type: in the sequence, or after it for an instance.
    pub fn place(&self) -> usize {
        self.0.place
    }

    /// Which element of a repeated field it is.
    pub fn index(&self) -> Option<usize> {
        self.0.index
    }

    /// Where its expressions stand.
    pub(super) fn beside(&self) -> Place {
        Place {
            within: self.0.by,
            field: Some(self.0.place),
            index: self.0.index,
            added: false,
            when: When::Unknown,
        }
    }

    pub fn element(self, index: usize) -> Slot<'a> {
        let index = Some(index);
        Slot(Holding { index, ..self.0 })
    }
}

/// Whether the data calls the field at a place of a type so.
pub(crate) fn is_name(of: &Type, place: usize, name: &str) -> bool {
    names::name_of(of, place) == name
}

impl<'a, S: Source> Values<'a, S> {
    /// The type of a structure, by its place in the library, and as it is
    /// said.
    pub(crate) fn type_at(&self, at: At) -> (usize, &'a Type) {
        let ty = self.structure(at).ty;
        (ty, self.ty(ty))
    }

    /// What holds a structure: another, the place of the field there and the
    /// number of the element. Nothing for the first.
    pub(crate) fn held_by(&self, at: At) -> Option<(At, usize, Option<usize>)> {
        let held = self.structure(at).held?;
        Some((held.by, held.place, held.index))
    }

    /// The field at a place of the type of a structure: nothing for an
    /// instance that is computed.
    pub(crate) fn slot(&self, by: At, place: usize) -> Option<Slot<'a>> {
        let attr = self.attr_at(self.structure(by).ty, place)?;
        let index = None;
        Some(Slot(Holding {
            by,
            attr,
            place,
            index,
        }))
    }

    /// The name of the field at a place of a type, as the data has it.
    pub(crate) fn name_at(&self, ty: usize, place: usize) -> std::borrow::Cow<'a, str> {
        names::name_of(self.ty(ty), place)
    }

    /// What a field reads, once a choice is made: nothing when it takes no
    /// case.
    pub(crate) fn read_as(&self, at: At, slot: Slot<'a>) -> Result<Option<&'a What>, EvalError> {
        self.settle(|| self.case(at, slot.0))
    }

    /// Makes a structure of what a field reads.
    pub(crate) fn opened(&self, at: At, slot: Slot<'a>) -> Result<(), EvalError> {
        self.settle(|| self.open(at, slot.0, None))
    }

    /// Works out what a structure is handed, as it is when it is read.
    pub(crate) fn hand(&self, at: At) {
        for index in 0..self.type_at(at).1.params.len() {
            // One that cannot be is asked for again, and says why.
            let _ = self.settle(|| self.param(at, index));
        }
    }

    /// Works out a computed instance, as when it is asked for.
    pub(crate) fn ask(&self, at: At, instance: usize) {
        let _ = self.settle(|| self.instance(at, instance));
    }

    /// Works out what a field asks for before it reads one thing: what its
    /// choice is made on, and its size.
    pub(crate) fn ask_how(&self, slot: Slot<'a>) {
        if let What::Switch(choice) = &slot.0.attr.what {
            let _ = self.said(slot, &choice.on);
        }
        if let Some(Extent::Sized {
            size: Size::Bytes(size),
            ..
        }) = &slot.0.attr.extent
        {
            let _ = self.said(slot, size);
        }
    }

    /// The value of an expression of a field.
    pub(crate) fn said(&self, slot: Slot<'a>, expr: &'a Expr) -> Evaluated {
        self.settle(|| self.whole(self.work_out(expr, slot.beside())?))
    }

    /// The structure that an expression names the stream of.
    pub(crate) fn stream_said(&self, slot: Slot<'a>, expr: &'a Expr) -> Option<At> {
        let of = match expr {
            Expr::Name(name) if name == "_io" => return Some(slot.0.by),
            Expr::Member(of, name) if name == "_io" => of,
            Expr::Ternary(cond, then, other) => {
                let holds = self.settle(|| self.holds(cond, slot.beside()));
                return self.stream_said(slot, if holds.ok()? { then } else { other });
            }
            _ => return None,
        };
        let Value::Obj(one) = self.settle(|| self.work_out(of, slot.beside())).ok()? else {
            return None;
        };
        match Handle::of(one) {
            Handle::Structure(at) => Some(at),
            _ => None,
        }
    }

    /// The order of the bytes of the numbers of a structure that say none.
    pub(crate) fn order_at(&self, at: At) -> Option<Order> {
        let mut ty = Some(self.structure(at).ty);
        while let Some(one) = ty {
            match &self.ty(one).endian {
                Some(Endian::Fixed(order)) => return Some(*order),
                Some(Endian::Switch(choice)) => return self.order_chosen(at, one, choice),
                None => ty = self.tree.nodes()[one].parent,
            }
        }
        None
    }

    /// The order of the bits of a structure that say none.
    pub(crate) fn bit_order_at(&self, at: At) -> Option<Order> {
        let mut ty = Some(self.structure(at).ty);
        while let Some(one) = ty {
            if let Some(order) = self.ty(one).bit_endian {
                return Some(order);
            }
            ty = self.tree.nodes()[one].parent;
        }
        None
    }

    /// The same, when a type chooses it: that of the nearest structure of
    /// the type.
    fn order_chosen(&self, at: At, ty: usize, choice: &'a Switch<Order>) -> Option<Order> {
        let mut at = at;
        while self.structure(at).ty != ty {
            at = self.structure(at).held?.by;
        }
        let from = Place {
            within: at,
            field: None,
            index: None,
            added: false,
            when: When::Unknown,
        };
        let is = |expr: &'a Expr| self.settle(|| self.work_out(expr, from)).ok();
        let on = is(&choice.on)?;
        let cases = &mut choice.cases.iter();
        let taken = cases.find(|(case, _)| match case {
            Some(case) => {
                is(case).is_some_and(|case| expr::equal("==", &on, &case).unwrap_or(false))
            }
            None => true,
        });
        taken.map(|(_, order)| *order)
    }
}
