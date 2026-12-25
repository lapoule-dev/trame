//! The bytes of one field, from its value.

use super::Put;
use crate::contents::kept;
use crate::encoding::Charset;
use crate::lower::{Cut, Field, Lowered, Reading};
use crate::prim::{Kind, Order, Prim};

/// The bytes that a field takes, and which of their bits are its own:
/// nothing when all are.
pub(super) type Bytes = (Vec<u8>, Option<Vec<u8>>);

/// The bytes of a field that is to be worth `value`, in the place of `old`:
/// or why there are none.
///
/// Where the bytes of the field end with padding, or after a terminator,
/// the value takes as much room as the one before when it can.
pub(super) fn bytes(
    lowered: &Lowered,
    field: &Field,
    old: &[u8],
    value: &Put,
) -> Result<Bytes, String> {
    let written = match &field.reading {
        Reading::Number(prim) => number(lowered, field, *prim, value)?,
        Reading::Bits {
            taken,
            width,
            order,
        } => {
            let number = whole(lowered, field, value)?;
            let number = u64::try_from(number)
                .ok()
                .filter(|number| number.checked_shr(u32::from(*width)).unwrap_or(0) == 0)
                .ok_or_else(|| format!("{number} does not fit in {width} bits"))?;
            return Ok(bits(old.len(), *taken, *width, *order, number));
        }
        Reading::Bytes(cut) => match value {
            Put::Bytes(value) => in_room(value, old, cut)?,
            _ => return Err("bytes are asked for".into()),
        },
        Reading::Text { encoding, cut } => {
            let Put::Str(text) = value else {
                return Err("a text is asked for".into());
            };
            let name = encoding.as_ref().map_or("no encoding", Charset::name);
            let known = encoding.as_ref().and_then(Charset::known);
            let value = known
                .and_then(|known| known.encode(text))
                .ok_or_else(|| format!("{name} does not write this text in one way"))?;
            in_room(&value, old, cut)?
        }
        Reading::Structure | Reading::Array | Reading::Column { .. } => {
            return Err("it holds others: change one of them".into());
        }
        Reading::Means(_) => {
            return Err("a piece of a text that has a meaning is not written yet".into());
        }
        Reading::Opaque
        | Reading::Found
        | Reading::Same
        | Reading::Worth(_)
        | Reading::LeftOut(_) => return Err("no bytes of the file say it".into()),
    };
    Ok((written, None))
}

fn number(lowered: &Lowered, field: &Field, prim: Prim, value: &Put) -> Result<Vec<u8>, String> {
    let word = match (prim.kind(), value) {
        (Kind::Float, Put::Float(value)) if prim.size() == 4 => {
            u64::from((*value as f32).to_bits())
        }
        (Kind::Float, Put::Float(value)) => value.to_bits(),
        (Kind::Float, Put::Int(value)) => {
            return number(lowered, field, prim, &Put::Float(*value as f64));
        }
        (Kind::Float, _) => return Err("a number is asked for".into()),
        (Kind::Unsigned, value) => {
            let number = whole(lowered, field, value)?;
            u64::try_from(number).map_err(|_| does_not_fit(number, prim))?
        }
        (Kind::Signed, value) => {
            let number = whole(lowered, field, value)?;
            i64::try_from(number).map_err(|_| does_not_fit(number, prim))? as u64
        }
    };
    let mut bytes = Vec::new();
    match prim.write(word, &mut bytes) {
        Ok(()) => Ok(bytes),
        Err(_) => Err(does_not_fit(whole(lowered, field, value)?, prim)),
    }
}

fn does_not_fit(number: i128, prim: Prim) -> String {
    format!("{number} does not fit in {}", prim.name())
}

/// The whole number that a value is: that of a name when the field names
/// its values.
fn whole(lowered: &Lowered, field: &Field, value: &Put) -> Result<i128, String> {
    match value {
        Put::Int(number) => Ok(*number),
        Put::Bool(truth) => Ok(i128::from(*truth)),
        Put::Str(name) => {
            let names = field.names.and_then(|names| lowered.enums.get(names));
            let named = names.and_then(|names| names.iter().find(|(_, one)| one == name));
            match named {
                Some((number, _)) => Ok(i128::from(*number)),
                None => Err(format!("no value of it is named {name}")),
            }
        }
        _ => Err("a whole number is asked for".into()),
    }
}

/// A number in some bits of so many bytes: what [`crate::contents::bits`]
/// reads.
fn bits(len: usize, taken: u8, width: u8, order: Order, number: u64) -> Bytes {
    let reach = usize::from(taken) + usize::from(width);
    let down = match order {
        Order::Big => 8 * len - reach,
        Order::Little => usize::from(taken),
    };
    let all = |word: u64| {
        let mut bytes = (u128::from(word) << down).to_le_bytes()[..len].to_vec();
        if order == Order::Big {
            bytes.reverse();
        }
        bytes
    };
    (all(number), Some(all(u64::MAX >> (64 - width))))
}

/// A value in the bytes of its field, with the terminator and the padding
/// that they end with.
fn in_room(value: &[u8], old: &[u8], cut: &Cut) -> Result<Vec<u8>, String> {
    let mut bytes = value.to_vec();
    let was = kept(old, cut).len();
    // Those of one that is not part of the value.
    let ender = (cut.terminator).filter(|ender| !ender.included && old.len() > was);
    let end = ender.map_or(Vec::new(), |ender| {
        vec![ender.byte; usize::from(ender.width.max(1))]
    });
    if value.len() < old.len() {
        // As much of the end as there is room for.
        let room = old.len() - value.len();
        match (ender, cut.pad) {
            (Some(ender), pad) => {
                bytes.extend(&end[..end.len().min(room)]);
                bytes.resize(old.len(), pad.unwrap_or(ender.byte));
            }
            (None, Some(pad)) => bytes.resize(old.len(), pad),
            (None, None) => {}
        }
    } else if value.len() > old.len() {
        bytes.extend(end);
    }
    match kept(&bytes, cut) == value {
        true => Ok(bytes),
        false => Err("it would end before its end, at a terminator or as padding".into()),
    }
}
