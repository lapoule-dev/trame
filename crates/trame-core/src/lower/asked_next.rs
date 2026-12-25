//! Instances with no position that the field after their structure asks for.
//!
//! Kaitai reads such an instance where the stream stands when the field asks:
//! where the structure ended, when the field does so before it reads
//! anything and nothing moved the stream since. The field then starts where
//! the instance ends. The rule of the structure reads it so, in line, once
//! its sequence is read.
//!
//! One such reader is needed, as the rule is the same for all, and the field
//! must ask for nothing else that moves the stream, or says where it stands:
//! that would be before or after, and the rule does not know.

use std::collections::BTreeSet;

use crate::expr::{BinOp, Expr};
use crate::model::InstanceBody;

use super::Lowerer;
use super::unplaced::{Asker, Asks, said_first};

/// Whether working an expression out asks for this member of what is named
/// so, whatever its other values are.
fn always_names(expr: &Expr, named: &str, member: &str) -> bool {
    let mut left = vec![expr];
    while let Some(expr) = left.pop() {
        match expr {
            Expr::Member(of, name) if name == member => match &**of {
                Expr::Name(name) if name == named => return true,
                of => left.push(of),
            },
            Expr::Binary(BinOp::And | BinOp::Or, first, _) => left.push(first),
            Expr::Ternary(cond, ..) => left.push(cond),
            _ => left.extend(expr.parts()),
        }
    }
    false
}

impl<'a> Lowerer<'a> {
    /// The only field that reads a type, when it always does, once, in the
    /// stream of its own type, and is not the last there.
    pub(super) fn is_followed(&self, ty: usize) -> Option<(usize, usize)> {
        let [(holder, place)] = self.readers_of(ty, true)[..] else {
            return None;
        };
        let seq = &self.nodes[holder].ty.seq;
        let attr = seq.get(place).filter(|_| place + 1 < seq.len())?;
        let one = attr.cond.is_none() && attr.extent.is_none();
        let one = one && self.structure_of(holder, &attr.what) == Some(ty);
        one.then_some((holder, place))
    }

    /// Whether the field after a structure of this type asks for one of its
    /// instances, that has no position, right where the structure ended:
    /// `askers` are all that ask for it.
    pub(super) fn is_asked_next(
        &self,
        ty: usize,
        index: usize,
        askers: &BTreeSet<(usize, Asker)>,
        asks: &Asks<'a>,
    ) -> bool {
        let Some((holder, place)) = self.is_followed(ty) else {
            return false;
        };
        let seq = &self.nodes[holder].ty.seq;
        let id = &self.nodes[ty].ty.instances[index].id;
        let asked = |name| said_first(&seq[place + 1]).any(|expr| always_names(expr, name, id));
        if !seq[place].id.as_deref().is_some_and(asked) {
            return false;
        }
        let by = (holder, Asker::Field(place + 1));
        // What asks for it from another place, or while the structure is
        // read, does so before the field or for it. The fields beside do
        // not name it before it is there.
        let after = |&(of, asker): &(usize, Asker)| match asker {
            Asker::Value(_) => true,
            Asker::Field(_) | Asker::Reading(_) => of == holder,
            Asker::Place(one) | Asker::Placed(one) => {
                of == holder && !asks.askers(&self.nodes, of, one).contains(&by)
            }
            Asker::Order => false,
        };
        askers.iter().all(after)
            && !self.says_where(ty, by, asks)
            && !self.asks_for_another((ty, index), by, asks)
            && !self.ends_in_a_byte(ty, index)
            && !self.ends_inside_a_byte(ty)
            && (!self.has_bits() || self.starts_whole(ty))
    }

    /// Whether the stream of a type is said to stand somewhere by the type
    /// itself or by what asks for one of its instances, or any other is.
    fn says_where(&self, ty: usize, by: (usize, Asker), asks: &Asks<'a>) -> bool {
        let here = asks.here.get(&by.0).cloned().unwrap_or_default();
        asks.here.contains_key(&ty)
            || !asks.streams.is_empty()
            || asks.through(&self.nodes, here).contains(&by)
    }

    /// Whether this field may ask for another instance that moves a stream.
    fn asks_for_another(&self, one: (usize, usize), by: (usize, Asker), asks: &Asks<'a>) -> bool {
        let all = self.nodes.iter().enumerate();
        let mut all = all.flat_map(|(ty, node)| {
            let instances = node.ty.instances.iter().enumerate();
            let read = instances.filter(|(_, one)| match &one.body {
                InstanceBody::Read { pos, .. } => pos.is_none(),
                InstanceBody::Value { .. } => false,
            });
            read.map(move |(index, _)| (ty, index))
        });
        all.any(|other| other != one && asks.askers(&self.nodes, other.0, other.1).contains(&by))
    }
}
