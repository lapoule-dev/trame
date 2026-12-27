//! Ordered: a byte order chosen by a field.

use trame_core::expr::Expr;
use trame_core::model::{Endian, Number, Switch, What};
use trame_core::prim::{Order, Prim};
use trame_core::write::Put;

use super::{Ask, plain};
use crate::battery::piece::{Bound, Held, Names, Piece, Role, Says, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{expr, named, num, number, times, user};
use crate::battery::values::{self, Spread};
use crate::battery::ways::Way;

/// Numbers of two bytes or more whose order of bytes is that of their type,
/// and a list of them after its count.
fn numbers(rng: &mut Rng, names: &mut Names, count: usize, most: usize) -> Piece {
    let wide: Vec<Prim> = Prim::ALL
        .iter()
        .copied()
        .filter(|prim| prim.order() == Some(Order::Little))
        .collect();
    let all: Vec<(String, Prim, Spread)> = (0..count)
        .map(|_| {
            let prim = *rng.pick(&wide);
            (names.next("n"), prim, Spread::drawn(rng, prim))
        })
        .collect();
    let default = |prim: Prim| {
        What::Number(Number::Default {
            kind: prim.kind(),
            bytes: prim.size(),
        })
    };
    let mut seq: Vec<_> = all
        .iter()
        .map(|(id, prim, _)| named(id, default(*prim)))
        .collect();
    let (counter, list) = (names.next("count"), names.next("list"));
    let of = *rng.pick(&wide);
    seq.push(named(
        &counter,
        default(crate::battery::say::prim_of("u2le")),
    ));
    seq.push(times(named(&list, default(of)), &counter));
    let (said, spread) = (list.clone(), Spread::drawn(rng, of));
    let piece = Piece::of(seq, move |draw| {
        let mut values: Vec<(String, Put)> = all
            .iter()
            .map(|(id, prim, spread)| (id.clone(), values::number(draw.rng, *prim, spread)))
            .collect();
        let count = draw.some(0, most);
        let listed: Vec<Put> = (0..count)
            .map(|_| values::number(draw.rng, of, &spread))
            .collect();
        values.push((list.clone(), Put::List(listed.into())));
        Ok(values)
    });
    piece
        .role(&counter, Role::Count)
        .says(&counter, Says::Count, &said)
}

/// A number that says an order of bytes, then a structure whose numbers
/// are in that order.
fn part(rng: &mut Rng, names: &mut Names, most: usize) -> Result<Piece, Bound> {
    let flag = names.next("order");
    let prim = *rng.pick(&["u1", "u2le", "u2be"]);
    let top = if prim == "u1" { 255 } else { 65535 };
    let little = rng.between(0, top);
    let big = (little + rng.between(1, top)) % (top + 1);
    let count = rng.count(3, 8);
    let mut inner: Held = held(&names.next("part"), vec![numbers(rng, names, count, most)])?;
    inner.ty_mut().endian = Some(Endian::Switch(Switch {
        on: expr(&format!("_parent.{flag}")),
        cases: vec![
            (Some(Expr::Int(little)), Order::Little),
            (Some(Expr::Int(big)), Order::Big),
        ],
    }));
    let id = names.next("body");
    let seq = vec![num(&flag, prim), user(&id, &inner.id)];
    let (said, of, values) = (flag.clone(), id.clone(), inner.values.clone());
    let piece = Piece::of(seq, move |draw| {
        let order = *draw.rng.pick(&[little, big]);
        Ok(vec![
            (flag.clone(), Put::Int(order)),
            (id.clone(), values(draw)?),
        ])
    });
    Ok(piece
        .with(&inner)
        .role(&said, Role::Flag)
        .says(&said, Says::Order, &of))
}

/// At level 1, a number that says the order of the bytes of a structure of
/// numbers. At level 2, records that each say their own, after their count.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    if ask.level == 1 {
        let piece = part(rng, names, 300)?;
        return Ok(piece.note("a number that says the order of the bytes of what follows"));
    }
    let pieces = vec![plain::few(rng, names, 1, 2), part(rng, names, 12)?];
    let record = held(&names.next("record"), pieces)?;
    let way = Way::itself(rng);
    let (counter, list) = (names.next("count"), names.next("records"));
    let seq = vec![
        number(&counter, way.prim),
        times(user(&list, &record.id), &counter),
    ];
    let (said, values) = (list.clone(), record.values.clone());
    let listed = Piece::of(seq, move |draw| {
        let count = draw.some(1, 40);
        let all: Result<Vec<Put>, String> = (0..count).map(|_| values(draw)).collect();
        Ok(vec![(list.clone(), Put::List(all?.into()))])
    });
    let listed =
        listed
            .with(&record)
            .role(&counter, Role::Count)
            .says(&counter, Says::Count, &said);
    let piece = joined(vec![listed])?;
    Ok(piece.note("records that each say the order of their own bytes, after their count"))
}
