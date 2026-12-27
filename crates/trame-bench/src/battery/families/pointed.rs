//! Pointed: a table of positions and what stands there, with sizes.
//!
//! The truth reads what the positions point to twice: at each position, and
//! in sequence after the table, as bytes of which it says nothing more.
//! Without that second reading it would stop after the table, and no file
//! would be read to its last byte. The writer is not given that field
//! ([`Piece::unwritten`]): it puts what stands at a position after all the
//! rest, and works the positions out.
//!
//! What is read at a position is walked before the bytes read again, so
//! that the fields that say what a byte is are those that pay it: the
//! scorer tells a byte once, for the first field that reads it.

use trame_core::model::{Attr, Instance, InstanceBody, Type, What};
use trame_core::write::Put;

use super::{Ask, plain, sized};
use crate::battery::piece::{Bound, Held, Names, Piece, Place, Related, Role, Says, held};
use crate::battery::rng::Rng;
use crate::battery::say::{bytes, expr, named, number, sized as in_bytes, times, to_end, user};
use crate::battery::values::payload;
use crate::battery::ways::Way;

/// A field that is read at a position.
fn at(id: &str, pos: &str, attr: Attr) -> Instance {
    Instance {
        id: id.into(),
        body: InstanceBody::Read {
            pos: Some(expr(pos)),
            io: None,
            attr: Box::new(attr),
        },
    }
}

/// Entries of a position and a size after their count, and what stands at
/// each: bytes, or a structure when one is given.
fn table(rng: &mut Rng, names: &mut Names, of: Option<&Held>, most: usize) -> Piece {
    let (way, place, size) = (Way::itself(rng), Way::itself(rng), Way::itself(rng));
    let (entry, counter, list) = (
        names.next("entry"),
        names.next("count"),
        names.next("entries"),
    );
    let body = match of {
        Some(held) => in_bytes(user("body", &held.id), "size"),
        None => bytes("body", "size"),
    };
    let mut piece = Piece::default();
    if let Some(held) = of {
        piece = piece.with(held);
    }
    piece.types.push(Type {
        id: entry.clone(),
        seq: vec![number("at", place.prim), number("size", size.prim)],
        instances: vec![at("body", "at", body)],
        ..Type::default()
    });
    piece.depth += 1;
    piece.seq = vec![
        number(&counter, way.prim),
        times(user(&list, &entry), &counter),
    ];
    let within = |field: &str| Place::of(&entry, field);
    piece.roles.push((within("at"), Role::Offset));
    piece.roles.push((within("size"), Role::Length));
    let mut says = |says, field: Place, of: Place| {
        piece.relations.push(Related { says, field, of });
    };
    says(Says::Position, within("at"), within("body"));
    says(Says::Size, within("size"), within("body"));
    let mut piece = piece
        .role(&counter, Role::Count)
        .says(&counter, Says::Count, &list);
    let values = of.map(|held| held.values.clone());
    piece.fields = std::sync::Arc::new(move |draw| {
        let count = draw.some(1, most);
        let mut all = Vec::new();
        for _ in 0..count {
            let body = match &values {
                Some(values) => values(draw)?,
                None => {
                    let len = draw.some(0, 200);
                    Put::Bytes(payload(draw.rng, len))
                }
            };
            all.push(Put::Map(vec![("body".into(), body)]));
        }
        Ok(vec![(list.clone(), Put::List(all.into()))])
    });
    piece
}

/// The bytes after what is read in sequence, which the positions point to.
fn heap(names: &mut Names, mut piece: Piece) -> Piece {
    let heap = names.next("heap");
    piece.seq.push(to_end(named(&heap, What::Bytes)));
    piece.unwritten.push(Place::here(&heap));
    piece.to_end = true;
    piece
}

/// At level 1, a table of positions and sizes, and the bytes that stand at
/// each. At level 2 the table itself stands at a position that a number
/// says, and what its entries point to are structures that start with a
/// constant. When something
/// follows, all of it is in a part whose size a number says: positions are
/// counted from the start of that part.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let piece = if ask.level == 1 {
        let table = table(rng, names, None, 24);
        heap(names, table).note("a table of positions and sizes, and the bytes that stand at each")
    } else {
        // What stands at a position starts with a constant: one byte
        // further, it is not there.
        let pieces = vec![
            plain::fixed(rng, names),
            plain::few(rng, names, 1, 3),
            sized::filler(names, 150),
        ];
        let block = held(&names.next("block"), pieces)?;
        let table = table(rng, names, Some(&block), 16);
        let table = held(&names.next("table"), vec![table])?;
        // The table is read from a structure of no byte that stands before
        // the bytes read again: what is read at a position is then walked
        // first, and it is the fields of the table that pay their bytes.
        let way = Way::itself(rng);
        let (place, id) = (names.next("table_at"), names.next("at"));
        let values = table.values.clone();
        let read = at(
            "table",
            &format!("_parent.{place}"),
            user("table", &table.id),
        );
        let found = Piece {
            instances: vec![read],
            fields: std::sync::Arc::new(move |draw| Ok(vec![("table".into(), values(draw)?)])),
            ..Piece::default()
        };
        let found = held(&names.next("found"), vec![found.with(&table)])?;
        let (field, values) = (id.clone(), found.values.clone());
        let seq = vec![number(&place, way.prim), user(&id, &found.id)];
        let piece = Piece::of(seq, move |draw| Ok(vec![(field.clone(), values(draw)?)]));
        let mut piece = piece.with(&found).role(&place, Role::Offset);
        piece.relations.push(Related {
            says: Says::Position,
            field: Place::here(&place),
            of: Place::of(&found.id, "table"),
        });
        heap(names, piece).note(
            "a number that says where a table stands, whose positions and sizes say where structures stand",
        )
    };
    if ask.last {
        return Ok(piece);
    }
    let part = held(&names.next("area"), vec![piece])?;
    Ok(sized::part_of(rng, names, &part).note("in a part whose size a number says"))
}
