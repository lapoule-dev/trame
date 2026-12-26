//! What a description of the battery is written with: fields and types of
//! the model, by a few words each.

use trame_core::expr::{Expr, parse};
use trame_core::model::{Attr, Extent, Number, Repeat, Size, Terminator, Type, What};
use trame_core::prim::Prim;

/// An expression that the battery wrote itself.
pub fn expr(text: &str) -> Expr {
    parse(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

pub fn named(id: &str, what: What) -> Attr {
    Attr {
        id: Some(id.into()),
        ..Attr::new(what)
    }
}

/// A number of a type of the table.
pub fn number(id: &str, prim: Prim) -> Attr {
    named(id, What::Number(Number::Exact(prim)))
}

/// A number by the name of its type: `u2le`.
pub fn num(id: &str, prim: &str) -> Attr {
    number(id, prim_of(prim))
}

pub fn prim_of(name: &str) -> Prim {
    Prim::from_name(name).unwrap_or_else(|| panic!("{name}: no such number"))
}

/// These bytes and no others.
pub fn constant(id: &str, bytes: &[u8]) -> Attr {
    named(id, What::Magic(bytes.to_vec()))
}

/// How far a field goes, with nothing that ends it sooner.
pub fn extent(size: Size) -> Option<Extent> {
    Some(Extent::Sized {
        size,
        terminator: None,
        pad_right: None,
    })
}

/// The same field, in so many bytes.
pub fn sized(attr: Attr, size: &str) -> Attr {
    Attr {
        extent: extent(Size::Bytes(expr(size))),
        ..attr
    }
}

/// The same field, in all the bytes that are left.
pub fn to_end(attr: Attr) -> Attr {
    Attr {
        extent: extent(Size::ToEnd),
        ..attr
    }
}

/// So many bytes of which nothing more is said.
pub fn bytes(id: &str, size: &str) -> Attr {
    sized(named(id, What::Bytes), size)
}

/// Bytes up to one that ends them, which is passed over.
pub fn ended(id: &str, by: u8) -> Attr {
    Attr {
        extent: Some(Extent::Terminated(Terminator::new(by))),
        ..named(id, What::Bytes)
    }
}

/// A structure of a type without parameters.
pub fn user(id: &str, ty: &str) -> Attr {
    named(
        id,
        What::User {
            path: vec![ty.into()],
            args: Vec::new(),
        },
    )
}

/// The same field, so many times.
pub fn times(attr: Attr, count: &str) -> Attr {
    Attr {
        repeat: Some(Repeat::Times(expr(count))),
        ..attr
    }
}

/// The same field, to the end of its stream.
pub fn all(attr: Attr) -> Attr {
    Attr {
        repeat: Some(Repeat::ToEnd),
        ..attr
    }
}

/// The same field, until this holds of the last one read.
pub fn until(attr: Attr, holds: &str) -> Attr {
    Attr {
        repeat: Some(Repeat::Until(expr(holds))),
        ..attr
    }
}

/// The same field, there when this holds.
pub fn when(attr: Attr, holds: &str) -> Attr {
    Attr {
        cond: Some(expr(holds)),
        ..attr
    }
}

/// A type that reads these fields.
pub fn ty(id: &str, seq: Vec<Attr>) -> Type {
    Type {
        id: id.into(),
        seq,
        ..Type::default()
    }
}
