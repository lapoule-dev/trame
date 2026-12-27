//! Shared: one type used at two places, a type with parameters, and a
//! composite of the library.

use trame_core::model::{
    Attr, Endian, Library, Number, Param, Quantity, Region, Relation, Type, ValueType, What,
};
use trame_core::prim::{Kind, Order, Prim};
use trame_core::write::Put;

use super::{Ask, plain};
use crate::battery::piece::{Bound, Held, Names, Piece, Place, Related, Role, Says, held, joined};
use crate::battery::rng::Rng;
use crate::battery::say::{bytes, expr, named, number, times, user};
use crate::battery::values::{self, Spread, payload};
use crate::battery::ways::Way;

/// A field of a structure, whose values that structure draws.
fn field(id: &str, of: &Held) -> Piece {
    let (name, values) = (id.to_string(), of.values.clone());
    Piece::of(vec![user(id, &of.id)], move |draw| {
        Ok(vec![(name.clone(), values(draw)?)])
    })
}

/// One type at two places, and in a list after its count.
fn twice(rng: &mut Rng, names: &mut Names) -> Result<Piece, Bound> {
    let one = held(&names.next("pair"), vec![plain::few(rng, names, 2, 4)])?;
    let way = Way::itself(rng);
    let (first, second) = (names.next("first"), names.next("second"));
    let (counter, list) = (names.next("count"), names.next("list"));
    let seq = vec![
        number(&counter, way.prim),
        times(user(&list, &one.id), &counter),
    ];
    let (id, each) = (list.clone(), one.values.clone());
    let counted = Piece::of(seq, move |draw| {
        let count = draw.some(0, 40);
        let all: Result<Vec<Put>, String> = (0..count).map(|_| each(draw)).collect();
        Ok(vec![(id.clone(), Put::List(all?.into()))])
    });
    let counted = counted
        .role(&counter, Role::Count)
        .says(&counter, Says::Count, &list);
    let pieces = vec![
        field(&first, &one).with(&one),
        plain::few(rng, names, 1, 2),
        field(&second, &one),
        counted,
    ];
    Ok(joined(pieces)?.note("one type at two places, and in a list after its count"))
}

/// A parameter that is a whole number.
fn param(id: &str) -> Param {
    Param {
        id: id.into(),
        ty: Some(ValueType::Number(Number::Default {
            kind: Kind::Signed,
            bytes: 4,
        })),
        enum_name: None,
    }
}

/// A structure of a type with these arguments.
fn user_with(id: &str, ty: &str, args: &[&str]) -> Attr {
    let (path, args) = (vec![ty.into()], args.iter().map(|arg| expr(arg)).collect());
    named(id, What::User { path, args })
}

/// A type that is given how many numbers it holds and how long its bytes
/// are, used once with numbers that are written there and once with what
/// earlier fields say.
fn with_parameters(rng: &mut Rng, names: &mut Names) -> Result<Piece, Bound> {
    let prim = *rng.pick(Prim::ALL);
    let spread = Spread::drawn(rng, prim);
    let id = names.next("grid");
    let ty = Type {
        id: id.clone(),
        params: vec![param("cells"), param("size")],
        seq: vec![times(number("cell", prim), "cells"), bytes("body", "size")],
        ..Type::default()
    };
    let values = move |draw: &mut crate::battery::piece::Draw<'_>, cells: usize, size: usize| {
        let all: Vec<Put> = (0..cells)
            .map(|_| values::number(draw.rng, prim, &spread))
            .collect();
        Put::Map(vec![
            ("cell".into(), Put::List(all.into())),
            ("body".into(), Put::Bytes(payload(draw.rng, size))),
        ])
    };
    let (fixed, free) = (names.next("fixed"), names.next("free"));
    let (cells, size) = (names.next("cells"), names.next("size"));
    let (way, there) = (Way::itself(rng), (rng.count(2, 6), rng.count(4, 24)));
    let seq = vec![
        user_with(&fixed, &id, &[&there.0.to_string(), &there.1.to_string()]),
        number(&cells, crate::battery::say::prim_of("u1")),
        number(&size, way.prim),
        user_with(&free, &id, &[&cells, &size]),
    ];
    let within = |field: &str| Place::of(&id, field);
    let related = |says, field: &str, of: &str| Related {
        says,
        field: Place::here(field),
        of: within(of),
    };
    let relations = vec![
        related(Says::Count, &cells, "cell"),
        related(Says::Size, &size, "body"),
    ];
    let (ids, counts) = ((fixed, free), (cells.clone(), size.clone()));
    let mut piece = Piece::of(seq, move |draw| {
        let first = values(draw, there.0, there.1);
        let (many, long) = (draw.some(0, 30), draw.some(0, 300));
        Ok(vec![
            (ids.0.clone(), first),
            (counts.0.clone(), Put::Int(many as i128)),
            (counts.1.clone(), Put::Int(long as i128)),
            (ids.1.clone(), values(draw, many, long)),
        ])
    });
    piece.types.push(ty);
    piece.depth = 1;
    piece.relations = relations;
    Ok(piece
        .role(&cells, Role::Count)
        .role(&size, Role::Length)
        .note("a type that is given a count and a size, once as numbers and once as fields"))
}

/// Bytes after their length, a composite: `extra` is what the length counts
/// besides the bytes.
fn bytes_after_length(id: &str, order: Order) -> Type {
    let length = Relation {
        value: expr("_[0] + extra"),
        ..Relation::is(Quantity::Len(Region::field("text")))
    };
    let length = Attr {
        relation: Some(length),
        ..named(
            "length",
            What::Number(Number::Default {
                kind: Kind::Unsigned,
                bytes: 2,
            }),
        )
    };
    Type {
        id: id.into(),
        endian: Some(Endian::Fixed(order)),
        params: vec![param("extra")],
        seq: vec![length, bytes("text", "length - extra")],
        ..Type::default()
    }
}

/// A list of anything after its count, a composite that is given the type
/// of its elements.
fn list_after_count(id: &str, order: Order) -> Type {
    let count = Attr {
        relation: Some(Relation::is(Quantity::Count(expr("items")))),
        ..named(
            "count",
            What::Number(Number::Default {
                kind: Kind::Unsigned,
                bytes: 2,
            }),
        )
    };
    let items = times(named("items", What::TypeParam("item".into())), "count");
    Type {
        id: id.into(),
        endian: Some(Endian::Fixed(order)),
        type_params: vec!["item".into()],
        seq: vec![count, items],
        ..Type::default()
    }
}

/// Two composites: bytes after their length, used with two values of what
/// the length counts besides, and a list after its count, used with numbers
/// and with a type of the description.
fn composites(rng: &mut Rng, names: &mut Names) -> Result<Piece, Bound> {
    let order = *rng.pick(&[Order::Little, Order::Big]);
    let (text, list) = (names.next("after_length"), names.next("after_count"));
    let (text_ty, list_ty) = (
        bytes_after_length(&text, order),
        list_after_count(&list, order),
    );
    let hash = |ty: &Type| Library::alone(ty.clone()).hash();
    let (text_hash, list_hash) = (hash(&text_ty), hash(&list_ty));
    let one = held(&names.next("pair"), vec![plain::few(rng, names, 2, 3)])?;
    let prim = *rng.pick(Prim::ALL);
    let spread = Spread::drawn(rng, prim);
    let extra = *rng.pick(&[2, 3, 4]);
    let ids = [
        names.next("name"),
        names.next("label"),
        names.next("numbers"),
        names.next("pairs"),
    ];
    let texts = |id: &str, extra: i64| {
        let (args, types) = (vec![expr(&extra.to_string())], Vec::new());
        let hash = text_hash;
        named(id, What::Composite { hash, args, types })
    };
    let lists = |id: &str, item: What| {
        let (hash, args, types) = (list_hash, Vec::new(), vec![item]);
        named(id, What::Composite { hash, args, types })
    };
    let of_pair = What::User {
        path: vec![one.id.clone()],
        args: Vec::new(),
    };
    let seq = vec![
        texts(&ids[0], 0),
        texts(&ids[1], extra),
        lists(&ids[2], What::Number(Number::Exact(prim))),
        lists(&ids[3], of_pair),
    ];
    let (names_of, each) = (ids.clone(), one.values.clone());
    let mut piece = Piece::of(seq, move |draw| {
        let text = |draw: &mut crate::battery::piece::Draw<'_>| {
            let len = draw.some(0, 120);
            Put::Map(vec![("text".into(), Put::Bytes(payload(draw.rng, len)))])
        };
        let items = |all: Vec<Put>| Put::Map(vec![("items".into(), Put::List(all.into()))]);
        let (first, second) = (text(draw), text(draw));
        let count = draw.some(0, 40);
        let numbers = (0..count).map(|_| values::number(draw.rng, prim, &spread));
        let numbers = items(numbers.collect());
        let count = draw.some(0, 30);
        let pairs: Result<Vec<Put>, String> = (0..count).map(|_| each(draw)).collect();
        Ok(vec![
            (names_of[0].clone(), first),
            (names_of[1].clone(), second),
            (names_of[2].clone(), numbers),
            (names_of[3].clone(), items(pairs?)),
        ])
    });
    piece = piece.with(&one);
    piece.composites = vec![text_ty, list_ty];
    piece
        .roles
        .push((Place::of_composite(&text, "length"), Role::Length));
    piece
        .roles
        .push((Place::of_composite(&list, "count"), Role::Count));
    let related = |says, of: &str, field: &str, about: &str| Related {
        says,
        field: Place::of_composite(of, field),
        of: Place::of_composite(of, about),
    };
    piece
        .relations
        .push(related(Says::Size, &text, "length", "text"));
    piece
        .relations
        .push(related(Says::Count, &list, "count", "items"));
    Ok(piece.note(
        "two composites: bytes after their length, and a list after its count of numbers and of a type",
    ))
}

/// At level 1, one type at two places and a type with parameters. At
/// level 2, composites too.
pub fn piece(ask: &mut Ask<'_>) -> Result<Piece, Bound> {
    let (rng, names) = (&mut *ask.rng, &mut *ask.names);
    let mut pieces = vec![twice(rng, names)?, with_parameters(rng, names)?];
    if ask.level > 1 {
        pieces.push(composites(rng, names)?);
    }
    joined(pieces)
}
