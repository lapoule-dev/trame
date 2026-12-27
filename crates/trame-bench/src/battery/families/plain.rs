//! Plain: numbers of every width, sign and order, floats, constants at the
//! start and the end. Every file of such a format has the same length.

use trame_core::model::{Endian, Number, What};
use trame_core::prim::{Order, Prim};

use super::Ask;
use crate::battery::piece::{Bound, Names, Piece, Role, held};
use crate::battery::rng::Rng;
use crate::battery::say::{constant, named, number, user};
use crate::battery::values::{self, Spread};

/// A constant of a few bytes, none of which is zero.
pub fn magic(rng: &mut Rng) -> Vec<u8> {
    let len = rng.count(2, 6);
    (0..len).map(|_| 1 + rng.below(255) as u8).collect()
}

/// So many numbers, each of a type and of a spread that are drawn.
pub fn numbers(rng: &mut Rng, names: &mut Names, count: usize) -> Piece {
    let all: Vec<(String, Prim, Spread)> = (0..count)
        .map(|_| {
            let prim = *rng.pick(Prim::ALL);
            (names.next("n"), prim, Spread::drawn(rng, prim))
        })
        .collect();
    of_numbers(all)
}

/// These numbers, one after the other.
pub fn of_numbers(all: Vec<(String, Prim, Spread)>) -> Piece {
    let seq = all.iter().map(|(id, prim, _)| number(id, *prim)).collect();
    Piece::of(seq, move |draw| {
        let one = |(id, prim, spread): &(String, Prim, Spread)| {
            (id.clone(), values::number(draw.rng, *prim, spread))
        };
        Ok(all.iter().map(one).collect())
    })
}

/// From `least` to `most` plain numbers.
pub fn few(rng: &mut Rng, names: &mut Names, least: usize, most: usize) -> Piece {
    let count = rng.count(least, most);
    numbers(rng, names, count)
}

/// A constant, which the writer writes by itself.
pub fn fixed(rng: &mut Rng, names: &mut Names) -> Piece {
    let id = names.next("magic");
    Piece::of(vec![constant(&id, &magic(rng))], |_| Ok(Vec::new())).role(&id, Role::Magic)
}

/// What a format starts with: a constant, for two formats in three, and a
/// few numbers.
pub fn opening(rng: &mut Rng, names: &mut Names) -> Piece {
    let mut pieces = Vec::new();
    if !rng.one_in(3) {
        pieces.push(fixed(rng, names));
    }
    pieces.push(few(rng, names, 1, 3));
    crate::battery::piece::joined(pieces).expect("none reads to the end")
}

/// What a format may end with: a few numbers, and a constant for one in
/// two.
pub fn closing(rng: &mut Rng, names: &mut Names) -> Piece {
    let mut pieces = vec![few(rng, names, 0, 2)];
    if rng.one_in(2) {
        pieces.push(fixed(rng, names));
    }
    crate::battery::piece::joined(pieces).expect("none reads to the end")
}

/// Numbers whose order of bytes is that of their type, which says it once
/// for all.
fn ordered(rng: &mut Rng, names: &mut Names, order: Order, count: usize) -> Piece {
    let all: Vec<(String, Prim, Spread)> = (0..count)
        .map(|_| {
            let wide: Vec<Prim> = Prim::ALL
                .iter()
                .copied()
                .filter(|prim| prim.order() == Some(order))
                .collect();
            let prim = *rng.pick(&wide);
            (names.next("n"), prim, Spread::drawn(rng, prim))
        })
        .collect();
    let default = |prim: Prim| Number::Default {
        kind: prim.kind(),
        bytes: prim.size(),
    };
    let seq = all
        .iter()
        .map(|(id, prim, _)| named(id, What::Number(default(*prim))))
        .collect();
    Piece {
        seq,
        ..of_numbers(all)
    }
}

/// At level 1: a constant, every type of number once and some again, a
/// constant. At level 2 some of them stand in two structures, each with an
/// order of bytes that it says once.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let mut every: Vec<Prim> = Prim::ALL.to_vec();
    rng.shuffle(&mut every);
    let more = rng.count(4, 16);
    every.extend((0..more).map(|_| *rng.pick(Prim::ALL)));
    let all: Vec<(String, Prim, Spread)> = every
        .into_iter()
        .map(|prim| (names.next("n"), prim, Spread::drawn(rng, prim)))
        .collect();
    let mut pieces = vec![fixed(rng, names)];
    if ask.level == 1 {
        pieces.push(of_numbers(all));
    } else {
        let third = all.len() / 3;
        let mut parts = all.chunks(third.max(1)).map(<[_]>::to_vec);
        pieces.push(of_numbers(parts.next().unwrap_or_default()));
        for order in [Order::Little, Order::Big] {
            let count = rng.count(4, 9);
            let inside = ordered(rng, names, order, count);
            let mut inner = held(&names.next("part"), vec![inside])?;
            inner.ty_mut().endian = Some(Endian::Fixed(order));
            let id = names.next("part");
            let values = inner.values.clone();
            let field = Piece::of(vec![user(&id, &inner.id)], move |draw| {
                Ok(vec![(id.clone(), values(draw)?)])
            });
            pieces.push(field.with(&inner));
            pieces.push(of_numbers(parts.next().unwrap_or_default()));
        }
        pieces.push(of_numbers(parts.flatten().collect()));
    }
    pieces.push(fixed(rng, names));
    let piece = crate::battery::piece::joined(pieces)?;
    Ok(piece.note(match ask.level {
        1 => "numbers of every type between two constants",
        _ => "numbers of every type, some in two structures that say an order of bytes",
    }))
}
