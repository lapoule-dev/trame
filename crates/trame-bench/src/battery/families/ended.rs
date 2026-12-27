//! Ended: a list ended by one of its elements, bytes ended by a terminator.

use trame_core::write::Put;

use super::{Ask, plain};
use crate::battery::piece::{Bound, Names, Piece, Place, Related, Role, Says, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{ended, num, ty, until, user};
use crate::battery::values::payload;

/// Bytes up to one that ends them and that none of them is.
pub fn bytes(rng: &mut Rng, names: &mut Names, most: usize) -> Piece {
    let id = names.next("run");
    let by = *rng.pick(&[0x00, 0xff, 0x0a, 0x1a, 0x7e]);
    let seq = vec![ended(&id, by)];
    let said = id.clone();
    let piece = Piece::of(seq, move |draw| {
        let len = draw.some(0, most);
        let mut bytes = payload(draw.rng, len);
        // What would end them sooner is one more than it.
        for byte in &mut bytes {
            if *byte == by {
                *byte = by.wrapping_add(1);
            }
        }
        Ok(vec![(id.clone(), Put::Bytes(bytes))])
    });
    piece
        .note(&format!("bytes ended by {by:#04x}"))
        .says(&said, Says::End, &said)
}

/// Records up to one whose first byte is the one that ends them. Each holds
/// what `inside` draws.
pub fn records(
    rng: &mut Rng,
    names: &mut Names,
    inside: Vec<Piece>,
    most: usize,
) -> Result<Piece, Bound> {
    let inside = joined(inside)?;
    let by = *rng.pick(&[0u8, 0xff, 0x80]);
    let mut others: Vec<u8> = (0..rng.count(2, 5)).map(|_| rng.byte()).collect();
    others.retain(|one| *one != by);
    others.push(by.wrapping_add(1));
    let (record, list) = (names.next("record"), names.next("records"));
    let mut seq = vec![num("mark", "u1")];
    seq.extend(inside.seq.clone());
    let fields = inside.fields.clone();
    let mut piece = Piece {
        seq: vec![until(user(&list, &record), &format!("_.mark == {by}"))],
        depth: inside.depth + 1,
        ..inside
    };
    piece.types.push(ty(&record, seq));
    piece.put_in(&record);
    piece.roles.push((Place::of(&record, "mark"), Role::Tag));
    piece.relations.push(Related {
        says: Says::End,
        field: Place::of(&record, "mark"),
        of: Place::here(&list),
    });
    piece.fields = std::sync::Arc::new(move |draw| {
        let count = draw.some(0, most);
        let mut all = Vec::new();
        for index in 0..=count {
            let mark = match index == count {
                true => by,
                false => *draw.rng.pick(&others),
            };
            let mut values = vec![("mark".to_string(), Put::Int(i128::from(mark)))];
            values.extend(fields(draw)?);
            all.push(Put::Map(values));
        }
        Ok(vec![(list.clone(), Put::List(all.into()))])
    });
    Ok(piece.note(&format!("records up to one that starts with {by:#04x}")))
}

/// Numbers of one byte or two up to one that is zero.
fn numbers(rng: &mut Rng, names: &mut Names, most: usize) -> Piece {
    let id = names.next("numbers");
    let prim = *rng.pick(&["u1", "u2le", "u2be"]);
    let seq = vec![until(num(&id, prim), "_ == 0")];
    let said = id.clone();
    let piece = Piece::of(seq, move |draw| {
        let count = draw.some(0, most);
        let mut all: Vec<Put> = (0..count)
            .map(|_| Put::Int(draw.rng.between(1, 255)))
            .collect();
        all.push(Put::Int(0));
        Ok(vec![(id.clone(), Put::List(all.into()))])
    });
    piece
        .note("numbers up to a zero")
        .says(&said, Says::End, &said)
}

/// At level 1, one of: bytes ended by a byte, numbers up to a zero, records
/// up to one that says it is the last. At level 2, records up to the last,
/// each with bytes ended by a byte, and numbers up to a zero.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    if ask.level == 1 {
        return match rng.below(3) {
            0 => {
                let pieces = vec![bytes(rng, names, 700), bytes(rng, names, 700)];
                joined(pieces)
            }
            1 => Ok(numbers(rng, names, 500)),
            _ => {
                let inside = vec![plain::few(rng, names, 1, 4)];
                records(rng, names, inside, 150)
            }
        };
    }
    let inside = vec![plain::few(rng, names, 1, 2), bytes(rng, names, 60)];
    let listed = records(rng, names, inside, 40)?;
    let block = held(&names.next("block"), vec![numbers(rng, names, 80)])?;
    let id = names.next("block");
    let values = block.values.clone();
    let after = Piece::of(vec![user(&id, &block.id)], move |draw| {
        Ok(vec![(id.clone(), values(draw)?)])
    });
    joined(vec![listed, after.with(&block)])
}
