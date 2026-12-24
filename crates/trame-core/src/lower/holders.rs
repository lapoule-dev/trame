//! A structure named from inside itself, through the field that holds it.
//!
//! A type may reach what is read so far of the structure it is part of by
//! way of the field that holds that structure: in the type that the field
//! `tag` of the first type reads, and in the types under it,
//! `_root.tag.header` is the header of the tag being read. Asked of the
//! first type it would be a field that is not read yet, since the field
//! is read whole only once its structure ends.
//!
//! So a value named through the one field that reads the type being
//! written is that type's own: it is worked out there, from what is read
//! so far. Kaitai's documentation does not say that a field names its
//! structure before the structure is read whole. Descriptions count on it,
//! and a parser that builds a structure, names it and then reads it gives
//! it: that is the reading taken here.
//!
//! It holds when the structure named can only be this one: one field
//! reads the type, in the sequence of one type, once. A type that anything
//! else reads may be named while another structure of it is read, and
//! stays what it was. An instance read at a position holds a structure as
//! a field does: asked of the type that has the instance, it would be an
//! instance that is being read.

use crate::expr::Expr;
use crate::model::{Attr, InstanceBody, What};

use super::Lowerer;
use super::paths::{chain, members};
use super::text::read;

impl Lowerer<'_> {
    /// A value named through the field that holds the structure being
    /// written, as that structure writes it: `_root.tag.x` is `x` in the
    /// type that `tag` reads. Nothing for any other value.
    pub(super) fn held_here(&self, ty: usize, expr: &Expr) -> Option<Expr> {
        let names = chain(expr)?;
        let [from, field, rest @ ..] = &names[..] else {
            return None;
        };
        let holder = match *from {
            "_root" => self.top(ty),
            "_parent" => self.above[ty]?,
            _ => return None,
        };
        let named = |attr: &&Attr| attr.id.as_deref() == Some(*field);
        let in_seq = self.nodes[holder].ty.seq.iter().find(named);
        let placed = || Some(self.attr_at(holder, self.instance_at(holder, field)?));
        let attr = in_seq.or_else(placed)?;
        let this = attr.repeat.is_none() && self.type_of(holder, &attr.what) == Some(ty);
        if rest.is_empty() || !this {
            return None;
        }
        // Nothing else reads the type: the structure named is this one.
        (self.readers[ty] == 1).then(|| members(rest))
    }

    /// How many times each type is read, by any field of any type: once
    /// for each place that reads it. The types of a library and what
    /// their fields read are the same for as long as it is lowered, so
    /// they are counted once: counting them again for each value that
    /// names a structure above took most of the time of a description
    /// with many such values.
    pub(super) fn count_readers(&mut self) {
        let mut readers = vec![0; self.nodes.len()];
        for (reader, node) in self.nodes.iter().enumerate() {
            for (what, _) in read(node.ty) {
                if let Some(ty) = self.structure_of(reader, what) {
                    readers[ty] += 1;
                }
            }
            // A choice of one type is one place, whatever its cases are.
            let placed = node.ty.instances.iter().filter_map(|one| match &one.body {
                InstanceBody::Read { attr, .. } => Some(&**attr),
                InstanceBody::Value { .. } => None,
            });
            for attr in node.ty.seq.iter().chain(placed) {
                if let What::Switch(choice) = &attr.what
                    && let Some(ty) = self.type_of(reader, &attr.what)
                {
                    readers[ty] -= choice.cases.len() - 1;
                }
            }
        }
        self.readers = readers;
    }
}
