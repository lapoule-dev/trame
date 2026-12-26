//! Sized: a part whose size an earlier number says, as `a * n + b`; a size
//! that counts the bytes before the part too, as the length of a file does;
//! sized parts in one another.

use trame_core::write::Put;

use super::{Ask, plain};
use crate::battery::piece::{Bound, Held, Names, Piece, Role, Says, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{bytes, constant, named, number, sized, to_end, user};
use crate::battery::values::payload;
use crate::battery::ways::Way;
use trame_core::model::What;

/// Bytes to the end of the stream they stand in, `most` at most.
pub fn filler(names: &mut Names, most: usize) -> Piece {
    let id = names.next("rest");
    let field = to_end(named(&id, What::Bytes));
    let mut piece = Piece::of(vec![field], move |draw| {
        let len = draw.some(0, most);
        Ok(vec![(id.clone(), Put::Bytes(payload(draw.rng, len)))])
    });
    piece.to_end = true;
    piece
}

/// A number, then bytes whose size it says, `most` at most.
pub fn part(rng: &mut Rng, names: &mut Names, most: usize) -> Piece {
    let way = Way::any(rng);
    let (len, body) = (names.next("len"), names.next("body"));
    let seq = vec![number(&len, way.prim), bytes(&body, &way.expr(&len))];
    let id = body.clone();
    let piece = Piece::of(seq, move |draw| {
        let size = way.some(draw, most);
        Ok(vec![(id.clone(), Put::Bytes(payload(draw.rng, size)))])
    });
    piece.role(&len, Role::Length).says(&len, Says::Size, &body)
}

/// A number, then a structure in the bytes whose size it says.
pub fn part_of(rng: &mut Rng, names: &mut Names, inside: &Held) -> Piece {
    let way = Way::every(rng);
    let (len, body) = (names.next("len"), names.next("body"));
    let seq = vec![
        number(&len, way.prim),
        sized(user(&body, &inside.id), &way.expr(&len)),
    ];
    let (id, values) = (body.clone(), inside.values.clone());
    let piece = Piece::of(seq, move |draw| Ok(vec![(id.clone(), values(draw)?)]));
    piece
        .with(inside)
        .role(&len, Role::Length)
        .says(&len, Says::Size, &body)
}

/// A constant, a number, then all the rest in bytes whose size the number
/// says, counted from before the constant: the length of the whole.
fn whole(rng: &mut Rng, names: &mut Names, inside: &Held) -> Piece {
    let magic = plain::magic(rng);
    let mut way = Way::itself(rng);
    way.b = -((magic.len() + way.prim.size()) as i64);
    let (tag, len, body) = (names.next("magic"), names.next("total"), names.next("body"));
    let seq = vec![
        constant(&tag, &magic),
        number(&len, way.prim),
        sized(user(&body, &inside.id), &way.expr(&len)),
    ];
    let (id, values) = (body.clone(), inside.values.clone());
    let piece = Piece::of(seq, move |draw| Ok(vec![(id.clone(), values(draw)?)]));
    piece
        .with(inside)
        .role(&tag, Role::Magic)
        .role(&len, Role::Length)
        .says(&len, Says::Size, &body)
}

/// A few numbers, then bytes to the end: what a sized part holds.
fn inside(rng: &mut Rng, names: &mut Names, most: usize) -> Result<Held, Bound> {
    let pieces = vec![plain::few(rng, names, 1, 4), filler(names, most)];
    held(&names.next("part"), pieces)
}

/// At level 1, one of: bytes after their size; a structure in bytes after
/// their size; a size that counts from the start of the whole. At level 2,
/// sized parts in one another.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    if ask.level == 1 {
        return Ok(match rng.below(3) {
            0 => part(rng, names, 1500).note("bytes after a number that says their size"),
            1 => {
                let inside = inside(rng, names, 1200)?;
                part_of(rng, names, &inside)
                    .note("a structure in bytes after a number that says their size")
            }
            _ => {
                let inside = inside(rng, names, 1500)?;
                whole(rng, names, &inside)
                    .note("a size that counts all from its constant on, as the length of a file")
            }
        });
    }
    // Two sized parts in a sized part, the second with a structure in it.
    let innermost = inside(rng, names, 500)?;
    let pieces = vec![
        plain::few(rng, names, 1, 3),
        part(rng, names, 600),
        part_of(rng, names, &innermost),
        filler(names, 300),
    ];
    let outer = held(&names.next("part"), pieces)?;
    let piece = match rng.one_in(2) {
        true => whole(rng, names, &outer),
        false => part_of(rng, names, &outer),
    };
    Ok(piece.note("sized parts in a sized part, one with a structure in it"))
}

/// Sized parts in one another, so many deep: for the bound on depth.
pub fn nested(rng: &mut Rng, names: &mut Names, deep: usize) -> Result<Piece, Bound> {
    let mut inner = inside(rng, names, 50)?;
    for _ in 1..deep {
        let pieces = vec![part_of(rng, names, &inner), filler(names, 20)];
        inner = held(&names.next("part"), pieces)?;
    }
    joined(vec![part_of(rng, names, &inner)])
}
