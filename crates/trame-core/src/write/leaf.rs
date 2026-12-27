//! The bytes of one field, from its value.

use std::borrow::Cow;

use super::make::no_room;
use super::{List, Put};
use crate::contents::kept;
use crate::encoding::Charset;
use crate::lower::{Cut, Field, Lowered, Reading};
use crate::prim::{Kind, Order, Prim};
use trame_codec::Codec;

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
    if let Reading::Bits {
        taken,
        width,
        order,
    } = &field.reading
    {
        let number = whole(lowered, field, value)?;
        let number = u64::try_from(number)
            .ok()
            .filter(|number| number.checked_shr(u32::from(*width)).unwrap_or(0) == 0)
            .ok_or_else(|| format!("{number} does not fit in {width} bits"))?;
        return Ok(bits(old.len(), *taken, *width, *order, number));
    }
    let written = alone(lowered, field, value)?;
    let written = match &field.reading {
        Reading::Bytes(cut) | Reading::Text { cut, .. } => in_room(&written, old, cut)?.into(),
        _ => written,
    };
    Ok((written.into_owned(), None))
}

/// How many bits the number of a field takes.
pub(super) fn width(field: &Field) -> Option<u32> {
    match field.reading {
        Reading::Number(prim) => Some(8 * prim.size() as u32),
        Reading::Bits { width, .. } => Some(u32::from(width)),
        _ => None,
    }
}

/// The bytes of a field that takes whole ones, where there was none: in a
/// room of so many bytes, when that is known. What fills it after the value
/// is said by no value: it is taken from how many such bytes may still be
/// made, which comes with the room, and is refused when they are fewer.
pub(super) fn fresh<'v>(
    lowered: &Lowered,
    field: &Field,
    value: &'v Put,
    room: Option<(usize, &mut usize)>,
) -> Result<Cow<'v, [u8]>, String> {
    let mut bytes = alone(lowered, field, value)?;
    let (Reading::Bytes(cut) | Reading::Text { cut, .. }) = &field.reading else {
        return Ok(bytes);
    };
    if *cut == Cut::default() {
        return Ok(bytes);
    }
    let count = bytes.len();
    let (left, most) = match room {
        Some((room, most)) => (Some(room.saturating_sub(count)), Some(most)),
        None => (None, None),
    };
    let mut after = Vec::new();
    if let Some(ender) = cut.terminator.filter(|ender| !ender.included) {
        let long = usize::from(ender.width.max(1));
        after.resize(left.map_or(long, |left| left.min(long)), ender.byte);
    }
    let rest = cut.pad.or(cut.terminator.map(|ender| ender.byte));
    if let (Some(left), Some(most), Some(rest)) = (left, most, rest) {
        // Before one of them is made.
        *most = most.checked_sub(left).ok_or_else(|| no_room(left, *most))?;
        after.resize(left.max(after.len()), rest);
    }
    if !after.is_empty() {
        bytes.to_mut().extend(after);
    }
    // What is kept of them is what they start with.
    match kept(&bytes, cut).len() == count {
        true => Ok(bytes),
        false => Err(CUT.into()),
    }
}

const CUT: &str = "it would end before its end, at a terminator or as padding";

/// The bytes of a value by itself.
fn alone<'v>(lowered: &Lowered, field: &Field, value: &'v Put) -> Result<Cow<'v, [u8]>, String> {
    Ok(match &field.reading {
        Reading::Number(prim) => number(lowered, field, *prim, value)?.into(),
        Reading::Bytes(_) => bytes_in(value).ok_or(match value {
            Put::Said(_) | Put::Word(_) => "bytes are written in hexadecimal",
            _ => "bytes are asked for",
        })?,
        Reading::Text { encoding, .. } => {
            let name = encoding.as_ref().map_or("no encoding", Charset::name);
            let Some(text) = value.as_text() else {
                // One that is not text in its encoding.
                return undecoded_in(value).ok_or("a text is asked for".into());
            };
            let known = encoding.as_ref().and_then(Charset::known);
            let bytes = known.and_then(|known| known.encode(text));
            bytes
                .ok_or_else(|| format!("{name} does not write this text in one way"))?
                .into()
        }
        Reading::Structure | Reading::Array | Reading::Column { .. } => {
            return Err("it holds others: change one of them".into());
        }
        Reading::Means(_) => {
            return Err("a piece of a text that has a meaning is not written yet".into());
        }
        Reading::Bits { .. }
        | Reading::Opaque
        | Reading::Found
        | Reading::Same
        | Reading::Worth(_)
        | Reading::LeftOut(_) => return Err("no bytes of the file say it".into()),
    })
}

/// What a value holds under a name.
pub(super) fn part<'p>(value: &'p Put, name: &str) -> Option<&'p Put> {
    let Put::Map(items) = value else {
        return None;
    };
    items
        .iter()
        .find(|(one, _)| one == name)
        .map(|(_, one)| one)
}

/// The bytes of a text that is told by its encoding and its bytes.
pub(super) fn undecoded(value: &Put) -> Option<Vec<u8>> {
    undecoded_in(value).map(Cow::into_owned)
}

/// Those bytes: its own when it is told by them.
pub(super) fn undecoded_in(value: &Put) -> Option<Cow<'_, [u8]>> {
    part(value, "encoding")?;
    bytes_in(part(value, "bytes")?)
}

/// Why bytes that are always these are no others.
pub(super) fn always(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => format!("it is always {text:?}"),
        Err(_) => {
            let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            format!("it is always {hex}")
        }
    }
}

/// A value as bytes.
pub(super) fn as_bytes(value: &Put) -> Option<Vec<u8>> {
    bytes_in(value).map(Cow::into_owned)
}

/// A value as bytes: its own when it is that.
pub(super) fn bytes_in(value: &Put) -> Option<Cow<'_, [u8]>> {
    if let Put::Bytes(bytes) = value {
        return Some(bytes.into());
    }
    let text = value.written()?;
    let mut bytes = Vec::new();
    let hex = trame_codec::decode(Codec::Hex, text.as_bytes(), text.len(), &mut bytes);
    hex.ok().map(|_| bytes.into())
}

/// A value as a whole number, when it takes no name: that of one that is
/// told with its name.
pub(super) fn as_int(value: &Put) -> Option<i128> {
    match value {
        Put::Int(number) => Some(*number),
        Put::Bool(truth) => Some(i128::from(*truth)),
        Put::Said(text) | Put::Word(text) => match text.as_str() {
            "true" => Some(1),
            "false" => Some(0),
            text => match text.strip_prefix("0x") {
                Some(digits) => i128::from_str_radix(digits, 16).ok(),
                None => text.parse().ok(),
            },
        },
        Put::Map(_) => part(value, "name").and_then(|_| as_int(part(value, "value")?)),
        _ => None,
    }
}

/// A value as a float.
pub(super) fn as_float(value: &Put) -> Option<f64> {
    match value {
        Put::Float(number) => Some(*number),
        Put::Int(number) => Some(*number as f64),
        value => value.written()?.parse().ok(),
    }
}

fn number(lowered: &Lowered, field: &Field, prim: Prim, value: &Put) -> Result<Vec<u8>, String> {
    let word = match (prim.kind(), value) {
        (Kind::Float, value) => {
            let number = as_float(value).ok_or("a number is asked for")?;
            let is_exact = match value {
                Put::Int(whole) => number as i128 == *whole,
                _ => true,
            };
            let word = prim.float(number).filter(|_| is_exact);
            word.ok_or_else(|| format!("{number:?} does not fit in {}", prim.name()))?
        }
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

/// The bytes of numbers that follow one another, at once. Nothing when one of
/// them is told in another way than as a number, in digits of ten for a whole
/// one, or does not fit: each by itself then says.
///
/// Numbers that are kept as this type has them are those bytes.
pub(super) fn column(prim: Prim, values: &List) -> Option<Cow<'_, [u8]>> {
    let mut bytes = Vec::new();
    let is_float = prim.kind() == Kind::Float;
    if let Some((column, is_in_digits)) = values.numbers() {
        // A value says that a float is no number, and not which of these.
        if column.prim() == prim && !column.has_nan() {
            return Some(Cow::Borrowed(column.bytes()));
        }
        let written = match (column.floats(), is_float) {
            (Some(all), true) => prim.write_floats(&all, &mut bytes),
            (None, false) => prim.write_wholes(&column.wholes()?, &mut bytes),
            // In digits, one is the float next to it.
            (None, true) if is_in_digits => {
                let all = column.wholes()?.into_iter();
                prim.write_floats(&all.map(|one| one as f64).collect::<Vec<_>>(), &mut bytes)
            }
            _ => return None,
        };
        return written.ok().map(|()| Cow::Owned(bytes));
    }
    let written = match is_float {
        true => {
            let float = |value: &Put| match value {
                Put::Float(number) => Some(*number),
                value => value.written()?.parse().ok(),
            };
            let all: Vec<f64> = values.iter().map(float).collect::<Option<_>>()?;
            prim.write_floats(&all, &mut bytes)
        }
        false => {
            let whole = |value: &Put| match value {
                Put::Int(number) => i64::try_from(*number).ok(),
                value => value.written()?.parse().ok(),
            };
            let all: Vec<i64> = values.iter().map(whole).collect::<Option<_>>()?;
            prim.write_wholes(&all, &mut bytes)
        }
    };
    written.ok().map(|()| Cow::Owned(bytes))
}

fn does_not_fit(number: i128, prim: Prim) -> String {
    format!("{number} does not fit in {}", prim.name())
}

/// The whole number that a value is: that of a name when the field names
/// its values.
pub(super) fn whole(lowered: &Lowered, field: &Field, value: &Put) -> Result<i128, String> {
    let names = field.names.and_then(|names| lowered.enums.get(names));
    let named = |name: &str| {
        let named = names.and_then(|names| names.iter().find(|(_, one)| one == name));
        named.map(|(number, _)| i128::from(*number))
    };
    let is_truth = match value {
        Put::Bool(_) => true,
        value => matches!(value.written(), Some("true" | "false")),
    };
    let one_bit = matches!(field.reading, Reading::Bits { width: 1, .. });
    let number = as_int(value).filter(|_| !is_truth || one_bit);
    let name = (value.as_text()).or_else(|| part(value, "name").and_then(Put::as_text));
    match (number, name.map(|name| (name, named(name)))) {
        (Some(number), Some((name, Some(is)))) if is != number => Err(format!(
            "{name} is {is}, and its value is said to be {number}"
        )),
        (Some(number), Some((_, Some(_))) | None) => Ok(number),
        (Some(number), _) if value.as_text().is_some() => Ok(number),
        (None, Some((_, Some(number)))) => Ok(number),
        (_, Some((name, None))) if names.is_some() => {
            Err(format!("no value of it is named {name}"))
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
        false => Err(CUT.into()),
    }
}
