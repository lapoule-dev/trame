//! Streams that `io` names in another way than `_io`, and that are the one of
//! the type nonetheless: `_root._io` in a type that is only read in the
//! stream of the first one, `_parent._io` in one that is only read in the
//! stream of what holds it. An instance with no position is read there as one
//! that names no stream. One that has a position is read in the stream it
//! names: where that starts is known either way.

use std::collections::HashSet;

use crate::expr::Expr;
use crate::model::InstanceBody;

use super::Lowerer;
use super::paths::chain;

/// The types whose stream may not be that of a structure above.
#[derive(Default)]
pub(super) struct Others {
    /// Not that of the first type.
    first: HashSet<usize>,
    /// Not that of the structure that holds one.
    holder: HashSet<usize>,
}

impl<'a> Lowerer<'a> {
    /// The stream that an instance names, when it is not that of its type:
    /// `pos` and `io` are those of the instance.
    pub(super) fn other_stream<'e>(
        &self,
        ty: usize,
        (pos, io): (Option<&Expr>, Option<&'e Expr>),
    ) -> Option<&'e Expr> {
        let first = self.nodes[ty].parent.is_none();
        io.filter(|io| match chain(io).as_deref() {
            Some(["_io"]) => false,
            // The stream of the first type is its own.
            Some(["_root", "_io"]) if first => false,
            Some(["_root", "_io"]) if pos.is_none() => self.others().first.contains(&ty),
            Some(["_parent", "_io"]) if pos.is_none() => self.others().holder.contains(&ty),
            _ => true,
        })
    }

    /// The same of what a field or an instance reads, by its place.
    pub(super) fn stream_named_by(&self, ty: usize, place: usize) -> Option<&Expr> {
        let described = self.nodes[ty].ty;
        let index = place.checked_sub(described.seq.len())?;
        match &described.instances[index].body {
            InstanceBody::Read { pos, io, .. } => {
                self.other_stream(ty, (pos.as_ref(), io.as_ref()))
            }
            InstanceBody::Value { .. } => None,
        }
    }

    fn others(&self) -> &Others {
        self.others.get_or_init(|| self.find_others())
    }

    fn find_others(&self) -> Others {
        let mut others = Others::default();
        let mut left = Vec::new();
        let mut inside = vec![Vec::new(); self.nodes.len()];
        for (ty, node) in self.nodes.iter().enumerate() {
            let fields = node.ty.seq.iter().map(|attr| (attr, None));
            let placed = node.ty.instances.iter().filter_map(|one| match &one.body {
                InstanceBody::Read { io, attr, .. } => Some((&**attr, io.as_ref())),
                InstanceBody::Value { .. } => None,
            });
            for (attr, io) in fields.chain(placed) {
                let named = io.map(chain);
                let own = named.is_none_or(|named| named.is_some_and(|names| names == ["_io"]));
                let types = Self::types_of(attr).into_iter();
                for read in types.filter_map(|path| self.find_type(ty, path)) {
                    let known = attr.extent.is_none() && self.top(read) == self.top(ty);
                    // The first type of another description is the first of
                    // what it reads. That of this one, where it is read
                    // again, is a type of its own.
                    let first = self.nodes[read].parent.is_none();
                    match own && known {
                        true => inside[ty].push(read),
                        false if first => {}
                        false => left.push(read),
                    }
                    if !own || !known || attr.parent.is_some() {
                        others.holder.insert(read);
                    }
                }
            }
        }
        while let Some(ty) = left.pop() {
            if others.first.insert(ty) {
                left.extend(&inside[ty]);
            }
        }
        others
    }
}
