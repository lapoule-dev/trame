//! Instances with no position that are asked for where bits of a byte are
//! left.
//!
//! Kaitai forgets the bits that are left of a byte when it reads whole
//! bytes. An instance with no position that starts with whole bytes does so
//! where it is read: before the field that asks for it first. When the field
//! asks whatever the file says, the field before it may leave the plan after
//! the byte it ends in, as before a field that starts with whole bytes
//! itself ([`Lowerer::closes`]). What the field reads then starts at a whole
//! byte, whether it is there or not.

use std::collections::HashSet;

use super::Lowerer;
use super::unplaced::{Asker, Asks};

/// How many steps are gone through to find these fields, in a whole
/// description. The others are refused, as any that goes on inside a byte.
const THROUGH: usize = 1 << 16;

impl Lowerer<'_> {
    /// Whether an instance that starts with whole bytes is read before a
    /// field, whatever the file says: the bits left before it are not read.
    pub(super) fn is_passed_over(&self, ty: usize, field: usize) -> bool {
        let find = || self.passed_over();
        self.bits.passed.get_or_init(find).contains(&(ty, field))
    }

    fn passed_over(&self) -> HashSet<(usize, usize)> {
        let mut found = HashSet::new();
        let taking = (0..self.nodes.len()).filter(|ty| self.takes_unplaced(*ty));
        let taking: Vec<usize> = taking.filter(|_| self.has_bits()).collect();
        if taking.is_empty() {
            return found;
        }
        let asks = Asks::of(self);
        for ty in taking {
            let that = self.that_take(ty);
            for (field, attr) in self.nodes[ty].ty.seq.iter().enumerate().skip(1) {
                if asks.seen.get() > THROUGH {
                    return found;
                }
                // The first that is read here: what asked for the others
                // comes before the field.
                let mut asked = self.asked_first(ty, attr).into_iter();
                let first = asked.find(|index| {
                    that.contains(index) && self.first_field(ty, *index, &asks) == Some(field)
                });
                if first.is_some_and(|index| self.instance_closes(ty, index)) {
                    found.insert((ty, field));
                }
            }
        }
        found
    }

    /// The first field that may ask for an instance, when nothing asks for it
    /// before the fields.
    fn first_field(&self, ty: usize, index: usize, asks: &Asks) -> Option<usize> {
        let askers = asks.askers(&self.nodes, ty, index);
        let fields = askers.iter().filter_map(|&(of, asker)| match asker {
            Asker::Field(field) if of == ty => Some(field),
            _ => None,
        });
        let first = fields.min()?;
        (!askers.contains(&(ty, Asker::Order))).then_some(first)
    }
}
