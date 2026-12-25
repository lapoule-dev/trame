//! What is done with a field that holds a value by itself, worked out once
//! rather than for each value.

use super::Kind;
use super::leaf::is_leaf;
use crate::lower::{Field, Reading, Worth};
use crate::prim::{self, Order, Prim};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Does {
    /// An integer that has no name, with or without a sign.
    Unsigned(Prim),
    Signed(Prim),
    /// Bits of one byte, this many above the last of them.
    Bit(u8),
    Bits(u8, u8),
    /// A value by itself that is none of these.
    Leaf,
    Structure,
    Array,
    /// The numbers of an array, as one field.
    Column(Prim),
    /// What the plan worked out, and an integer of those that may have a
    /// name.
    Worth(Worth),
    Named,
    /// An instance that was left out: it has no value.
    Nothing,
    /// It asks for more: a value that is made of what it holds, or of what is
    /// around it.
    Other,
}

impl Does {
    /// What is done with a field, wherever its value is to be.
    pub(super) fn of(field: &Field) -> Does {
        let named = field.names.is_some();
        match field.reading {
            Reading::Worth(_) if named => Does::Named,
            Reading::Worth(kind) => Does::Worth(kind),
            Reading::LeftOut(_) => Does::Nothing,
            Reading::Structure => Does::Structure,
            Reading::Array => Does::Array,
            Reading::Column { of, .. } => Does::Column(of),
            Reading::Number(prim) if !named && prim.kind() == prim::Kind::Unsigned => {
                Does::Unsigned(prim)
            }
            Reading::Number(prim) if !named && prim.kind() == prim::Kind::Signed => {
                Does::Signed(prim)
            }
            Reading::Bits {
                taken,
                width: width @ 1..,
                order,
            } if !named && taken.saturating_add(width) <= 8 => {
                let down = match order {
                    Order::Big => 8 - taken - width,
                    Order::Little => taken,
                };
                match width {
                    1 => Does::Bit(down),
                    _ => Does::Bits(down, u8::MAX >> (8 - width)),
                }
            }
            ref reading if is_leaf(reading) => Does::Leaf,
            _ => Does::Other,
        }
    }

    /// The value that these bytes are, when it is a number or a truth that
    /// one of these says all of.
    #[inline]
    pub(super) fn kind_of<'a>(self, bytes: &[u8]) -> Option<Kind<'a>> {
        let byte = || match bytes {
            [byte] => Some(byte),
            _ => None,
        };
        Some(match self {
            Does::Unsigned(prim) => Kind::Int(prim.read(bytes)?.into()),
            Does::Signed(prim) => Kind::Int((prim.read(bytes)? as i64).into()),
            Does::Bit(down) => Kind::Bool((byte()? >> down) & 1 != 0),
            Does::Bits(down, mask) => Kind::Int(((byte()? >> down) & mask).into()),
            _ => return None,
        })
    }
}
