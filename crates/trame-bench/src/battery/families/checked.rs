//! Checked: a checksum over a region, and a length or a count that nothing
//! reads by, held as a relation.

use trame_core::model::{Algorithm, Quantity, Region, Relation};
use trame_core::write::Put;

use super::{Ask, ended, plain, sized};
use crate::battery::piece::{Bound, Names, Piece, Role, Says, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{expr, num, times, user};
use crate::battery::ways::Way;

/// A checksum, the type of the number that holds it, and what is made of
/// the sum when it is not the number itself.
const SUMS: [(Algorithm, &str, Option<&str>); 12] = [
    (Algorithm::Crc32, "u4le", None),
    (Algorithm::Crc32, "u4be", None),
    (Algorithm::Crc32c, "u4le", None),
    (Algorithm::Adler32, "u4be", None),
    (Algorithm::Crc16Arc, "u2le", None),
    (Algorithm::Crc16Ccitt, "u2be", None),
    (Algorithm::Crc16Xmodem, "u2be", None),
    (Algorithm::Sum, "u4le", None),
    (Algorithm::Sum, "u1", Some("_[0] % 256")),
    (Algorithm::Sum, "u2be", Some("_[0] % 65536")),
    (Algorithm::Xor, "u1", None),
    (Algorithm::XorU2Le, "u2le", None),
];

/// Pieces, and a number that is the checksum of all their bytes: after
/// them, or before them for one in four.
pub fn summed(rng: &mut Rng, names: &mut Names, inside: Vec<Piece>) -> Result<Piece, Bound> {
    let inside = joined(inside)?;
    let id = |attr: Option<&trame_core::model::Attr>| attr.and_then(|attr| attr.id.clone());
    let (Some(first), Some(last)) = (id(inside.seq.first()), id(inside.seq.last())) else {
        return Err(Bound::NotDrawn("a checksum over no field".into()));
    };
    let (algorithm, prim, value) = *rng.pick(&SUMS);
    let sum = names.next("sum");
    let quantity = Quantity::checksum(algorithm, Region::span(&first, &last));
    let mut field = num(&sum, prim);
    field.relation = Some(match value {
        Some(value) => Relation::worth(vec![quantity], expr(value)),
        None => Relation::is(quantity),
    });
    let words = format!("a checksum ({}) over a region", algorithm.name());
    let mut piece = inside;
    match rng.one_in(4) && !piece.to_end {
        true => piece.seq.insert(0, field),
        false => piece.seq.push(field),
    }
    let piece = piece.role(&sum, Role::Checksum).note(&words);
    let piece = piece.says(&sum, Says::Checksum, &first);
    Ok(piece.says(&sum, Says::Checksum, &last))
}

/// A number that is the length of bytes that end by themselves.
fn length(rng: &mut Rng, names: &mut Names) -> Result<Piece, Bound> {
    let run = ended::bytes(rng, names, 300);
    let of = run.seq[0].id.clone().unwrap_or_default();
    let way = Way::itself(rng);
    let len = names.next("len");
    let mut field = crate::battery::say::number(&len, way.prim);
    field.relation = Some(Relation::is(Quantity::Len(Region::field(&of))));
    let head = Piece::of(vec![field], |_| Ok(Vec::new()));
    let piece = joined(vec![head, run])?;
    Ok(piece
        .role(&len, Role::Length)
        .says(&len, Says::Size, &of)
        .note("a length that nothing reads by"))
}

/// A number that is the count of records that end by themselves.
fn count(rng: &mut Rng, names: &mut Names) -> Result<Piece, Bound> {
    let inside = vec![plain::few(rng, names, 1, 3)];
    let list = ended::records(rng, names, inside, 60)?;
    let of = list.seq[0].id.clone().unwrap_or_default();
    let way = Way::itself(rng);
    let counter = names.next("count");
    let mut field = crate::battery::say::number(&counter, way.prim);
    field.relation = Some(Relation::is(Quantity::Count(expr(&of))));
    let head = Piece::of(vec![field], |_| Ok(Vec::new()));
    let piece = joined(vec![head, list])?;
    Ok(piece
        .role(&counter, Role::Count)
        .says(&counter, Says::Count, &of)
        .note("a count that nothing reads by"))
}

/// At level 1, a checksum over some numbers and a sized part, and a length
/// or a count that nothing reads by. At level 2, records that each have a
/// checksum, after their count, with both, and a checksum over all of it.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let region = |rng: &mut Rng, names: &mut Names, most: usize| {
        vec![
            plain::few(rng, names, 1, 3),
            sized::part(rng, names, most),
            plain::few(rng, names, 1, 2),
        ]
    };
    if ask.level == 1 {
        let inside = region(rng, names, 800);
        let summed = summed(rng, names, inside)?;
        let other = match rng.one_in(2) {
            true => length(rng, names)?,
            false => count(rng, names)?,
        };
        return joined(vec![summed, other]);
    }
    let inside = region(rng, names, 120);
    let record = held(&names.next("record"), vec![summed(rng, names, inside)?])?;
    let way = Way::itself(rng);
    let (counter, list) = (names.next("count"), names.next("records"));
    let seq = vec![
        crate::battery::say::number(&counter, way.prim),
        times(user(&list, &record.id), &counter),
    ];
    let (said, values) = (list.clone(), record.values.clone());
    let listed = Piece::of(seq, move |draw| {
        let count = draw.some(1, 24);
        let all: Result<Vec<Put>, String> = (0..count).map(|_| values(draw)).collect();
        Ok(vec![(list.clone(), Put::List(all?.into()))])
    });
    let listed =
        listed
            .with(&record)
            .role(&counter, Role::Count)
            .says(&counter, Says::Count, &said);
    let all = vec![
        plain::few(rng, names, 1, 2),
        listed,
        length(rng, names)?,
        count(rng, names)?,
        plain::few(rng, names, 1, 1),
    ];
    summed(rng, names, all)
}
