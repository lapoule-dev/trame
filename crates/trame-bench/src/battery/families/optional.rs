//! Optional: a field that is there when a bit or a value says so.

use trame_core::model::What;
use trame_core::prim::Order;
use trame_core::write::Put;

use super::{Ask, plain, sized};
use crate::battery::piece::{Bound, Names, Piece, Role, Says, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{named, num, user, when};

/// What may be there: a few numbers, or bytes after their size, as a
/// structure of its own.
fn part(rng: &mut Rng, names: &mut Names) -> Result<crate::battery::piece::Held, Bound> {
    let pieces = match rng.one_in(3) {
        true => vec![sized::part(rng, names, 400)],
        false => vec![plain::few(rng, names, 2, 6)],
    };
    held(&names.next("opt"), pieces)
}

/// At level 1, a byte of flags and a part for each of some of its bits. At
/// level 2 the flags are bit fields, one part holds a part of its own, and
/// one more part is there when a number is at least some value.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let count = rng.count(5, 8);
    // How often each part is there, in a hundred files. The last is the one
    // that few files have.
    let mut odds: Vec<u64> = (0..count - 1).map(|_| 20 + rng.below(60)).collect();
    odds.push(0);
    let mut bits: Vec<u8> = (0..8).collect();
    rng.shuffle(&mut bits);
    bits.truncate(count);
    let flags = names.next("flags");
    let as_bits = ask.level == 2;
    let mut pieces = Vec::new();
    let mut parts = Vec::new();
    // The flags: one byte, or eight fields of one bit, the highest first.
    let bit_names: Vec<String> = (0..8).map(|_| names.next("f")).collect();
    let flag_seq = match as_bits {
        false => vec![num(&flags, "u1")],
        true => bit_names
            .iter()
            .map(|id| {
                let order = Some(Order::Big);
                named(id, What::Bits { width: 1, order })
            })
            .collect(),
    };
    let mut head = Piece {
        seq: flag_seq,
        ..Piece::default()
    };
    for (index, bit) in bits.iter().enumerate() {
        let mut one = part(rng, names)?;
        if as_bits && index == 0 {
            // A part of its own in the first part, by a byte of that part.
            let inner = part(rng, names)?;
            let (has, id) = (names.next("has"), names.next("inner"));
            let seq = vec![
                num(&has, "u1"),
                when(user(&id, &inner.id), &format!("{has} != 0")),
            ];
            let values = inner.values.clone();
            let (said, of) = (has.clone(), id.clone());
            let nested = Piece::of(seq, move |draw| {
                let mut all = vec![(has.clone(), Put::Int(0))];
                if draw.rng.one_in(2) {
                    all[0].1 = Put::Int(draw.rng.between(1, 255));
                    all.push((id.clone(), values(draw)?));
                }
                Ok(all)
            });
            let nested =
                nested
                    .with(&inner)
                    .role(&said, Role::Flag)
                    .says(&said, Says::Presence, &of);
            let first = plain::few(rng, names, 1, 2);
            one = held(&names.next("opt"), vec![first, nested])?;
        }
        let id = names.next("part");
        let holds = match as_bits {
            false => format!("{flags} & {} != 0", 1u32 << bit),
            true => bit_names[7 - usize::from(*bit)].clone(),
        };
        let flag = match as_bits {
            false => flags.clone(),
            true => bit_names[7 - usize::from(*bit)].clone(),
        };
        head = head
            .role(&flag, Role::Flag)
            .says(&flag, Says::Presence, &id);
        let field = Piece::of(vec![when(user(&id, &one.id), &holds)], |_| Ok(Vec::new()));
        pieces.push(field.with(&one));
        parts.push((id, one.values.clone(), *bit));
    }
    let rare_bit = bits[count - 1];
    let fill = move |draw: &mut crate::battery::piece::Draw<'_>| {
        // The bits that say nothing are drawn too.
        let mut byte = draw.rng.byte();
        let mut values = Vec::new();
        for (index, (id, of, bit)) in parts.iter().enumerate() {
            let there = match index + 1 == parts.len() {
                true => draw.rare,
                false => draw.rng.below(100) < odds[index],
            };
            byte = byte & !(1 << bit) | u8::from(there) << bit;
            if there {
                values.push((id.clone(), of(draw)?));
            }
        }
        let mut all: Vec<(String, Put)> = match as_bits {
            false => vec![(flags.clone(), Put::Int(i128::from(byte)))],
            true => (0..8usize)
                .map(|at| (bit_names[at].clone(), Put::Bool(byte >> (7 - at) & 1 == 1)))
                .collect(),
        };
        all.extend(values);
        Ok(all)
    };
    let mut all = vec![head];
    all.extend(pieces);
    let mut piece = joined(all)?;
    piece.fields = std::sync::Arc::new(fill);
    let mut piece = piece.rare(&format!(
        "the part that the bit {rare_bit} of the flags says"
    ));
    if as_bits {
        // One more part, by the value of a number.
        let (version, least) = (names.next("version"), rng.count(2, 4));
        let one = part(rng, names)?;
        let id = names.next("part");
        let seq = vec![
            num(&version, "u1"),
            when(user(&id, &one.id), &format!("{version} >= {least}")),
        ];
        let values = one.values.clone();
        let (said, of) = (version.clone(), id.clone());
        let by_value = Piece::of(seq, move |draw| {
            let drawn = draw.rng.count(0, 2 * least);
            let mut all = vec![(version.clone(), Put::Int(drawn as i128))];
            if drawn >= least {
                all.push((id.clone(), values(draw)?));
            }
            Ok(all)
        });
        let by_value = by_value
            .with(&one)
            .role(&said, Role::Flag)
            .says(&said, Says::Presence, &of);
        piece = joined(vec![piece, by_value])?;
    }
    Ok(piece.note(match as_bits {
        false => "parts that are there when a bit of a byte of flags is set",
        true => "parts that are there when a bit field is set, one in another, and one by the value of a number",
    }))
}
