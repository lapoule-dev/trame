//! Ranged: numbers that are a value of an enumeration, or held in a range
//! or in a list.

use trame_core::expr::Expr;
use trame_core::model::{Enum, Valid};
use trame_core::prim::{Kind, Prim};
use trame_core::write::Put;

use super::Ask;
use crate::battery::piece::{Bound, Names, Piece, Role, Says, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{number, times, user};
use crate::battery::values::{least, most};
use crate::battery::ways::Way;

/// A whole number of a type that is drawn, not a float.
fn whole(rng: &mut Rng) -> Prim {
    loop {
        let prim = *rng.pick(Prim::ALL);
        if prim.kind() != Kind::Float {
            return prim;
        }
    }
}

/// One number that is held to something, which is drawn.
pub fn one(rng: &mut Rng, names: &mut Names) -> Piece {
    let prim = whole(rng);
    let id = names.next("n");
    let (low, high) = (least(prim).max(-70_000), most(prim).min(70_000));
    let mut field = number(&id, prim);
    let mut piece = Piece::default();
    let int = |value: i128| Some(Expr::Int(value));
    let drawn: Box<dyn Fn(&mut Rng) -> Put + Send + Sync> = match rng.below(5) {
        0 | 1 => {
            // The names of an enumeration.
            let enumeration = names.next("names");
            let mut values: Vec<i128> = Vec::new();
            while values.len() < 3 {
                let value = rng.between(low.max(-40), high.min(400));
                if !values.contains(&value) {
                    values.push(value);
                }
            }
            let named: Vec<(i128, String)> = values
                .iter()
                .map(|value| (*value, names.next("v")))
                .collect();
            piece.enums.push(Enum {
                id: enumeration.clone(),
                values: named.clone(),
            });
            field.enum_name = Some(vec![enumeration]);
            field.valid = rng.one_in(2).then(|| Valid {
                in_enum: true,
                ..Valid::default()
            });
            piece.notes.push("a value of an enumeration".into());
            Box::new(move |rng| Put::Str(rng.pick(&named).1.clone()))
        }
        2 | 3 => {
            let from = rng.between(low, high - 1);
            let to = rng.between(from + 1, (from + 5000).min(high));
            field.valid = Some(Valid {
                min: int(from),
                max: int(to),
                ..Valid::default()
            });
            piece.notes.push("a number in a range".into());
            Box::new(move |rng| Put::Int(rng.between(from, to)))
        }
        _ => {
            let count = rng.count(2, 5);
            let among: Vec<i128> = (0..count).map(|_| rng.between(low, high)).collect();
            field.valid = Some(Valid {
                any_of: among.iter().map(|value| Expr::Int(*value)).collect(),
                ..Valid::default()
            });
            piece.notes.push("a number of a list".into());
            Box::new(move |rng| Put::Int(*rng.pick(&among)))
        }
    };
    piece.seq = vec![field];
    piece.fields = std::sync::Arc::new(move |draw| Ok(vec![(id.clone(), drawn(draw.rng))]));
    piece
}

/// At level 1, numbers that are each held to something. At level 2, records
/// of such numbers after their count as well.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let count = rng.count(20, 36);
    let mut pieces: Vec<Piece> = (0..count).map(|_| one(rng, names)).collect();
    if ask.level == 2 {
        let inside = (0..rng.count(2, 4)).map(|_| one(rng, names)).collect();
        let record = held(&names.next("record"), inside)?;
        let way = Way::itself(rng);
        let (counter, list) = (names.next("count"), names.next("records"));
        let seq = vec![
            number(&counter, way.prim),
            times(user(&list, &record.id), &counter),
        ];
        let (said, values) = (list.clone(), record.values.clone());
        let listed = Piece::of(seq, move |draw| {
            let count = draw.some(0, 120);
            let all: Result<Vec<Put>, String> = (0..count).map(|_| values(draw)).collect();
            Ok(vec![(list.clone(), Put::List(all?.into()))])
        });
        pieces.push(listed.with(&record).role(&counter, Role::Count).says(
            &counter,
            Says::Count,
            &said,
        ));
    }
    let mut piece = joined(pieces)?;
    piece.notes.sort();
    piece.notes.dedup();
    Ok(piece)
}
