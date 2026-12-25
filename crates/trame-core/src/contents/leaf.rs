//! One value, from the bytes of a field that holds no other.

use super::Builder;
use super::mean::{constant, number};
use super::walk::Wrong;
use crate::encoding::{Charset, Encoding};
use crate::lower::{Cut, Field, Lowered, Reading};
use crate::model::Meaning;
use crate::prim::{Kind, Order};

/// A field that holds no other, from its bytes.
pub(super) fn value_of<'a>(
    to: &mut Builder<'a>,
    lowered: &'a Lowered,
    field: &'a Field,
    bytes: &'a [u8],
) -> Result<(), Wrong> {
    let malformed = Wrong::Malformed;
    match &field.reading {
        Reading::Number(prim) => {
            let word = prim
                .read(bytes)
                .ok_or(malformed("shorter than its number"))?;
            match prim.kind() {
                Kind::Float if prim.size() == 4 => to.single(f32::from_bits(word as u32)),
                Kind::Float => to.float(f64::from_bits(word)),
                Kind::Signed => integer(to, lowered, field, word as i64, false),
                Kind::Unsigned => integer(to, lowered, field, word as i64, true),
            }
        }
        Reading::Bits {
            taken,
            width,
            order,
        } => {
            let bits = bits(bytes, *taken, *width, *order).map_err(malformed)?;
            match (width, field.names) {
                (1, None) => to.bool(bits == 1),
                _ => integer(to, lowered, field, bits as i64, true),
            }
        }
        Reading::Bytes(cut) => to.bytes(kept(bytes, cut)),
        Reading::Text { encoding, cut } => {
            let bytes = kept(bytes, cut);
            let known = encoding.as_ref().and_then(Charset::known);
            // It is left where it is when it is there as it is.
            let there: Option<&'a str> = match known {
                Some(Encoding::Utf8) => std::str::from_utf8(bytes).ok(),
                Some(Encoding::Ascii) if bytes.is_ascii() => std::str::from_utf8(bytes).ok(),
                _ => None,
            };
            match there {
                Some(text) => to.str(text),
                None => match known.and_then(|known| known.decode(bytes)) {
                    Some(text) => to.made_str(&text),
                    None => to.undecoded(encoding.as_ref().map(Charset::name), bytes),
                },
            }
        }
        Reading::Means(Meaning::Is(value)) => constant(to, value),
        Reading::Means(Meaning::Number { base }) => {
            number(to, bytes, *base).map_err(Wrong::NoValue)?;
        }
        Reading::Structure | Reading::Array | Reading::Opaque | Reading::Means(_) => {
            return Err(malformed("holds fields"));
        }
        Reading::Column(_) => return Err(malformed("numbers of no array")),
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

/// An integer, with its name when the field gives names to its values and
/// this one has a name. The 64 bits are a number above `2^63` when the
/// field has no sign.
pub(super) fn integer<'a>(
    to: &mut Builder<'a>,
    lowered: &'a Lowered,
    field: &'a Field,
    value: i64,
    unsigned: bool,
) {
    let names = field.names.and_then(|names| lowered.enums.get(names));
    let name = names.and_then(|names| names.iter().find(|(named, _)| *named == value));
    match (name, unsigned) {
        (Some((_, name)), true) => to.named(name, (value as u64).into()),
        (Some((_, name)), false) => to.named(name, value.into()),
        (None, true) => to.unsigned(value as u64),
        (None, false) => to.signed(value),
    }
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
