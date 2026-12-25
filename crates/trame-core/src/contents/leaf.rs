//! One value, from the bytes of a field that holds no other.

use super::mean::{constant, number};
use super::walk::Wrong;
use super::{Builder, Column, Kind, Node};
use crate::encoding::{Charset, Encoding};
use crate::lower::{Cut, Field, Lowered, Reading, Worth};
use crate::model::Meaning;
use crate::prim::Order;

/// What a field is that holds no other, when its bytes say it as they are:
/// text that is to be decoded is not there as it is, nor is what a text
/// means.
#[inline]
pub(super) fn kind_of<'a>(
    lowered: &'a Lowered,
    field: &'a Field,
    bytes: &'a [u8],
) -> Result<Option<Kind<'a>>, &'static str> {
    let node = match &field.reading {
        Reading::Number(prim) => {
            let word = prim.read(bytes).ok_or("shorter than its number")?;
            Node::of_number(*prim, word)
        }
        Reading::Bits {
            taken,
            width,
            order,
        } => {
            let bits = bits(bytes, *taken, *width, *order)?;
            match (width, field.names) {
                (1, None) => Node::Bool(bits == 1),
                _ => Node::of_unsigned(bits),
            }
        }
        Reading::Bytes(cut) => return Ok(Some(Kind::Bytes(kept(bytes, cut)))),
        Reading::Text { encoding, cut } => {
            let bytes = kept(bytes, cut);
            let there = match encoding.as_ref().and_then(Charset::known) {
                Some(Encoding::Utf8) => true,
                Some(Encoding::Ascii) => bytes.is_ascii(),
                Some(_) => return Ok(None),
                None => false,
            };
            let text = std::str::from_utf8(bytes).ok().filter(|_| there);
            let encoding = encoding.as_ref().map(Charset::name);
            return Ok(Some(match text {
                Some(text) => Kind::Str(text),
                None => Kind::Undecoded { encoding, bytes },
            }));
        }
        _ => return Ok(None),
    };
    Ok(node.alone().map(|kind| named(lowered, field, kind)))
}

/// A number, with its name when the field gives names to its values and this
/// one has a name.
#[inline]
pub(super) fn named<'a>(lowered: &'a Lowered, field: &Field, kind: Kind<'a>) -> Kind<'a> {
    let names = field.names.and_then(|names| lowered.enums.get(names));
    match (names, kind) {
        (Some(names), Kind::Int(value)) => {
            // One above `2^63` is named by the same 64 bits.
            let name = names.iter().find(|(named, _)| *named == value as i64);
            name.map_or(kind, |(_, name)| Kind::Named { name, value })
        }
        _ => kind,
    }
}

/// A number that a plan worked out.
#[inline]
pub(super) fn worth<'a>(kind: Worth, number: u64) -> Kind<'a> {
    match kind {
        Worth::Int => Kind::Int((number as i64).into()),
        Worth::Float => Kind::Float(f64::from_bits(number)),
        Worth::Bool => Kind::Bool(number != 0),
    }
}

/// A field that holds no other, from its bytes.
pub(super) fn value_of<'a>(
    to: &mut Builder<'a>,
    lowered: &'a Lowered,
    field: &'a Field,
    bytes: &'a [u8],
) -> Result<(), Wrong> {
    let malformed = Wrong::Malformed;
    if let Some(kind) = kind_of(lowered, field, bytes).map_err(malformed)? {
        to.alone(kind);
        return Ok(());
    }
    match &field.reading {
        Reading::Text { encoding, cut } => {
            let bytes = kept(bytes, cut);
            let encoding = encoding.as_ref();
            match encoding
                .and_then(Charset::known)
                .and_then(|known| known.decode(bytes))
            {
                Some(text) => to.made_str(&text),
                None => to.undecoded(encoding.map(Charset::name), bytes),
            }
        }
        Reading::Column { of, .. } => to.column(Column::new(*of, bytes)),
        // Their bytes always say what they are.
        Reading::Number(_) | Reading::Bits { .. } | Reading::Bytes(_) => {}
        Reading::Means(Meaning::Is(value)) => constant(to, value),
        Reading::Means(Meaning::Number { base }) => {
            number(to, bytes, *base).map_err(Wrong::NoValue)?;
        }
        Reading::Structure | Reading::Array | Reading::Opaque | Reading::Means(_) => {
            return Err(malformed("holds fields"));
        }
        Reading::Found => return Err(malformed("what was found of no type")),
        Reading::Same => return Err(malformed("what stands elsewhere")),
        Reading::LeftOut(_) => return Err(malformed("was left out")),
        Reading::Worth(_) => return Err(malformed("a number of no structure")),
    }
    Ok(())
}

/// The number that `width` bits of these bytes are, after the `taken` first
/// ones, in this order.
pub(crate) fn bits(bytes: &[u8], taken: u8, width: u8, order: Order) -> Result<u64, &'static str> {
    let (taken, width) = (usize::from(taken), usize::from(width));
    let reach = taken + width;
    if width == 0 || width > 64 || taken > 7 || bytes.len() != reach.div_ceil(8) {
        return Err("not the bytes of its bits");
    }
    // The bytes as one number, the first one highest or lowest, then the
    // bits of the field brought down to the bottom. A field of 64 bits that
    // does not start a byte reaches into a ninth.
    let join = |word: u128, byte: &u8| (word << 8) | u128::from(*byte);
    let (word, down) = match order {
        Order::Big => (bytes.iter().fold(0, join), 8 * bytes.len() - reach),
        Order::Little => (bytes.iter().rev().fold(0, join), taken),
    };
    Ok((word >> down) as u64 & (u64::MAX >> (64 - width)))
}

/// The bytes of a value among those of its field: up to the first
/// terminator, or without the padding at their end when there is none. A
/// terminator of several bytes is looked for at the multiples of its width.
pub(crate) fn kept<'a>(bytes: &'a [u8], cut: &Cut) -> &'a [u8] {
    if let Some(ender) = cut.terminator {
        let width = usize::from(ender.width.max(1));
        let mut units = bytes.chunks_exact(width);
        let ends = |unit: &[u8]| unit.iter().all(|byte| *byte == ender.byte);
        if let Some(at) = units.position(ends) {
            return &bytes[..(at + usize::from(ender.included)) * width];
        }
    }
    let padding = |pad: u8| bytes.iter().rev().take_while(|byte| **byte == pad).count();
    &bytes[..bytes.len() - cut.pad.map_or(0, padding)]
}

/// Whether the bytes of a field say by themselves what it is.
#[inline]
pub(super) fn is_leaf(reading: &Reading) -> bool {
    matches!(
        reading,
        Reading::Number(_) | Reading::Bits { .. } | Reading::Bytes(_) | Reading::Text { .. }
    )
}
