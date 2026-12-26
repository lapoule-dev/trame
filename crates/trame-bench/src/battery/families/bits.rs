//! Bits: bit fields of drawn widths, in both bit orders.

use trame_core::model::What;
use trame_core::prim::Order;
use trame_core::write::Put;

use super::{Ask, plain};
use crate::battery::piece::{Bound, Names, Piece, Role, Says, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{named, times, user};

/// Widths that fill so many bytes to the last bit.
fn widths(rng: &mut Rng, bytes: usize) -> Vec<u8> {
    let mut left = 8 * bytes;
    let mut all = Vec::new();
    while left > 0 {
        let width = rng.count(1, left.min(13));
        all.push(width as u8);
        left -= width;
    }
    all
}

/// A value of so many bits: a truth for one bit, as the data has it.
fn value(rng: &mut Rng, width: u8) -> Put {
    match width {
        1 => Put::Bool(rng.one_in(2)),
        _ => Put::Int(i128::from(rng.below(1 << width))),
    }
}

/// Bit fields that fill so many bytes, in one bit order.
pub fn group(rng: &mut Rng, names: &mut Names, order: Order, bytes: usize) -> Piece {
    let all: Vec<(String, u8)> = widths(rng, bytes)
        .into_iter()
        .map(|width| (names.next("b"), width))
        .collect();
    let field = |(id, width): &(String, u8)| {
        let order = Some(order);
        named(
            id,
            What::Bits {
                width: *width,
                order,
            },
        )
    };
    let seq = all.iter().map(field).collect();
    Piece::of(seq, move |draw| {
        let one = |(id, width): &(String, u8)| (id.clone(), value(draw.rng, *width));
        Ok(all.iter().map(one).collect())
    })
}

/// A group in each bit order, and a few more.
fn groups(rng: &mut Rng, names: &mut Names, more: usize) -> Vec<Piece> {
    let mut orders = vec![Order::Big, Order::Little];
    orders.extend((0..more).map(|_| *rng.pick(&[Order::Big, Order::Little])));
    rng.shuffle(&mut orders);
    let mut pieces = Vec::new();
    for order in orders {
        let bytes = rng.count(1, 4);
        pieces.push(group(rng, names, order, bytes));
        if rng.one_in(3) {
            pieces.push(plain::few(rng, names, 1, 1));
        }
    }
    pieces
}

/// At level 1, groups of bit fields in both orders, then a fixed number of
/// records of bit fields. At level 2 the number of records is said by a
/// bit field.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let more = rng.count(4, 10);
    let mut pieces = groups(rng, names, more);
    let order = *rng.pick(&[Order::Big, Order::Little]);
    let bytes = rng.count(2, 4);
    let record = held(&names.next("bits"), vec![group(rng, names, order, bytes)])?;
    let list = names.next("records");
    let values = record.values.clone();
    if ask.level == 1 {
        let fixed = rng.count(24, 60);
        let seq = vec![times(user(&list, &record.id), &fixed.to_string())];
        let piece = Piece::of(seq, move |draw| {
            let all: Result<Vec<Put>, String> = (0..fixed).map(|_| values(draw)).collect();
            Ok(vec![(list.clone(), Put::List(all?.into()))])
        });
        pieces.push(piece.with(&record));
        let piece = joined(pieces)?;
        return Ok(
            piece.note("bit fields in both bit orders, and a fixed number of records of them")
        );
    }
    // Two bytes: a count of some bits, between other bits.
    let width = rng.count(4, 7) as u8;
    let before = rng.count(1, 16 - usize::from(width) - 1) as u8;
    let after = 16 - width - before;
    let (count, first, last) = (names.next("count"), names.next("b"), names.next("b"));
    let bits = |id: &str, width: u8| {
        let order = Some(order);
        named(id, What::Bits { width, order })
    };
    let seq = vec![
        bits(&first, before),
        bits(&count, width),
        bits(&last, after),
        times(user(&list, &record.id), &count),
    ];
    let said = list.clone();
    let piece = Piece::of(seq, move |draw| {
        let most = (1 << width) - 1;
        let count = draw.some(0, most);
        let all: Result<Vec<Put>, String> = (0..count).map(|_| values(draw)).collect();
        Ok(vec![
            (first.clone(), value(draw.rng, before)),
            (last.clone(), value(draw.rng, after)),
            (list.clone(), Put::List(all?.into())),
        ])
    });
    pieces.push(
        piece
            .with(&record)
            .role(&count, Role::Count)
            .says(&count, Says::Count, &said),
    );
    let piece = joined(pieces)?;
    Ok(piece.note("bit fields in both bit orders, and records of them counted by a bit field"))
}
