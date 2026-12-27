//! Counted: a list whose count an earlier number says.

use trame_core::prim::Prim;
use trame_core::write::Put;

use super::{Ask, plain};
use crate::battery::piece::{Bound, Held, Names, Piece, Role, Says, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{number, times, user};
use crate::battery::values::{self, Spread};
use crate::battery::ways::Way;

/// A count as a number says it: itself most often, or one more, one less,
/// twice as many.
fn way(rng: &mut Rng) -> Way {
    let mut way = Way::any(rng);
    (way.a, way.b) = *rng.pick(&[(1, 0), (1, 0), (1, 0), (1, 1), (1, -1), (2, 0)]);
    way
}

/// A number, then as many structures as it says, `most` at most.
pub fn list_of(rng: &mut Rng, names: &mut Names, element: &Held, most: usize) -> Piece {
    let way = way(rng);
    let (count, list) = (names.next("count"), names.next("list"));
    let seq = vec![
        number(&count, way.prim),
        times(user(&list, &element.id), &way.expr(&count)),
    ];
    let (id, values) = (list.clone(), element.values.clone());
    let piece = Piece::of(seq, move |draw| {
        let count = way.some(draw, most);
        let all: Result<Vec<Put>, String> = (0..count).map(|_| values(draw)).collect();
        Ok(vec![(id.clone(), Put::List(all?.into()))])
    });
    piece
        .with(element)
        .role(&count, Role::Count)
        .says(&count, Says::Count, &list)
}

/// A number, then as many numbers of one type as it says.
pub fn numbers(rng: &mut Rng, names: &mut Names, most: usize) -> Piece {
    let way = way(rng);
    let prim = *rng.pick(Prim::ALL);
    let spread = Spread::drawn(rng, prim);
    let (count, list) = (names.next("count"), names.next("list"));
    let seq = vec![
        number(&count, way.prim),
        times(number(&list, prim), &way.expr(&count)),
    ];
    let id = list.clone();
    let piece = Piece::of(seq, move |draw| {
        let count = way.some(draw, most);
        let all: Vec<Put> = (0..count)
            .map(|_| values::number(draw.rng, prim, &spread))
            .collect();
        Ok(vec![(id.clone(), Put::List(all.into()))])
    });
    piece
        .role(&count, Role::Count)
        .says(&count, Says::Count, &list)
}

/// A record of a few numbers.
pub fn record(rng: &mut Rng, names: &mut Names) -> Result<Held, Bound> {
    held(&names.next("item"), vec![plain::few(rng, names, 2, 4)])
}

/// At level 1, a list of records or of numbers after its count. At level 2,
/// records that each hold a list after its count, or two counts and then
/// their two lists.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    if ask.level == 1 {
        return Ok(match rng.one_in(3) {
            true => numbers(rng, names, 400).note("numbers after their count"),
            false => {
                let record = record(rng, names)?;
                list_of(rng, names, &record, 120).note("records after their count")
            }
        });
    }
    if rng.one_in(2) {
        let pieces = vec![plain::few(rng, names, 1, 2), numbers(rng, names, 24)];
        let record = held(&names.next("item"), pieces)?;
        let piece = list_of(rng, names, &record, 40);
        return Ok(piece.note("records after their count, each with numbers after their count"));
    }
    // Both counts first, then both lists.
    let record = record(rng, names)?;
    let (first, second) = (list_of(rng, names, &record, 80), numbers(rng, names, 200));
    let both = joined(vec![first.clone(), second.clone()])?;
    let seq = vec![
        first.seq[0].clone(),
        second.seq[0].clone(),
        first.seq[1].clone(),
        second.seq[1].clone(),
    ];
    Ok(Piece { seq, ..both }.note("two counts, then the list of each"))
}
