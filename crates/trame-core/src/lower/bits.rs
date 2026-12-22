//! Bit fields: where one stands among the fields around it, the bytes it
//! spans, and its number.

use crate::model::{Attr, What};
use crate::plan::build::{also, field, peek, set, skip};
use crate::plan::{Num, Op};
use crate::prim::Order;

use super::scope::Scope;
use super::{Lowerer, Reading};

/// Where a bit field stands among the fields around it.
#[derive(Clone, Copy)]
pub(super) struct Bits {
    /// Bits of its first byte that the fields before it took.
    pub(super) taken: usize,
    pub(super) order: Order,
    /// Whether the field before it left a byte unfinished in the other
    /// order.
    pub(super) turned: bool,
    /// Whether a bit field follows: it starts where this one ends. Anything
    /// else starts at the next byte.
    pub(super) followed: bool,
}

impl Lowerer<'_> {
    /// The order bits are taken in: what a type says, or the nearest type
    /// around it, and from the highest bit of a byte when none does.
    pub(super) fn bit_order(&self, ty: usize) -> Order {
        let mut at = Some(ty);
        while let Some(index) = at {
            let node = &self.nodes[index];
            if let Some(order) = node.ty.bit_endian {
                return order;
            }
            at = node.parent;
        }
        Order::Big
    }

    /// A bit field. Its span is the bytes that hold its bits, and the
    /// field after it may start in the last of them: those bytes are then
    /// read again. Its number is worked out from the bytes ahead, before
    /// they are passed.
    pub(super) fn bits(
        &mut self,
        scope: &mut Scope,
        attr: &Attr,
        width: usize,
        value: Option<usize>,
    ) -> Vec<Op> {
        let Some(bits) = scope.bits else {
            return vec![self.no(scope, "bits/in a choice of types")];
        };
        let reading = Reading::Bits {
            taken: bits.taken as u8,
            width: width as u8,
            order: bits.order,
        };
        let id = self.field(scope, attr, reading);
        let reach = bits.taken + width;
        let refused = [
            (attr.repeat.is_some(), "bits/repeated"),
            (attr.cond.is_some(), "bits/under a condition"),
            (attr.extent.is_some(), "bits/with a size"),
            (bits.turned, "bits/two orders in one byte"),
            (reach > 64, "bits/over more than eight bytes"),
        ];
        for (found, construct) in refused {
            if found {
                self.refuse(scope, construct);
            }
        }
        let (whole, left) = (reach / 8, reach % 8);
        let span = field(id, skip(reach.div_ceil(8) as i64));
        let mut ops = Vec::new();
        if let Some(value) = value {
            ops.push(set(value, bit_field(bits.order, bits.taken, width)));
        }
        if left != 0 && bits.followed {
            ops.push(also(span));
            ops.extend((whole > 0).then(|| skip(whole as i64)));
        } else {
            ops.push(span);
        }
        ops
    }
}

/// Whether a sequence ends inside a byte: its last fields are bit fields
/// that do not fill their last byte.
pub(super) fn ends_inside_a_byte(seq: &[Attr]) -> bool {
    let left = seq.iter().fold(0, |left, attr| match attr.what {
        What::Bits { width, .. } => (left + usize::from(width)) % 8,
        _ => 0,
    });
    left != 0
}

/// The number of a bit field `width` bits wide, from the bytes ahead:
/// `taken` bits of the first of them belong to the fields before it.
///
/// Taken from the highest bit down, the bytes are one number with the first
/// byte highest, and the field is its bits below those taken. Taken from
/// the lowest bit up, the first byte is lowest, and the field is its bits
/// above those taken.
fn bit_field(order: Order, taken: usize, width: usize) -> Num {
    let bytes = (taken + width).div_ceil(8);
    let (place, down): (&dyn Fn(usize) -> usize, usize) = match order {
        Order::Big => (&|index| 8 * (bytes - 1 - index), 8 * bytes - taken - width),
        Order::Little => (&|index| 8 * index, taken),
    };
    let word = ahead_as_one(0, bytes, place);
    let word = match down {
        0 => word,
        down => word >> down as i64,
    };
    word & (u64::MAX >> (64 - width)) as i64
}

/// `count` bytes ahead, from the one `first` places ahead, each shifted to
/// its place in one number.
fn ahead_as_one(first: usize, count: usize, place: &dyn Fn(usize) -> usize) -> Num {
    if count > 1 {
        let half = count / 2;
        let rest = ahead_as_one(first + half, count - half, place);
        return ahead_as_one(first, half, place) | rest;
    }
    match place(first) {
        0 => peek(first as u32),
        up => peek(first as u32) << up as i64,
    }
}
