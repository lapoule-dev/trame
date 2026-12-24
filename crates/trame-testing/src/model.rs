//! A structure written with the types of the model.

use trame_core::expr::{Expr, parse};
use trame_core::lower::{Lowered, lower};
use trame_core::model::{Attr, Extent, Library, Number, Size, Type, What};
use trame_core::prim::Prim;

/// An expression.
pub fn expr(text: &str) -> Expr {
    parse(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

/// What a field can be written as: what it reads, or all of it.
pub trait Field {
    fn field(self) -> Attr;
}

impl Field for What {
    fn field(self) -> Attr {
        Attr::new(self)
    }
}

impl Field for Attr {
    fn field(self) -> Attr {
        self
    }
}

/// A field with a name.
pub fn named(id: &str, field: impl Field) -> Attr {
    Attr {
        id: Some(id.into()),
        ..field.field()
    }
}

/// A field cut to a size, which is an expression.
pub fn sized(field: impl Field, size: &str) -> Attr {
    let extent = Extent::Sized {
        size: Size::Bytes(expr(size)),
        terminator: None,
        pad_right: None,
    };
    Attr {
        extent: Some(extent),
        ..field.field()
    }
}

/// A number, by the name of its type: `u2le`.
pub fn number(name: &str) -> What {
    What::Number(Number::Exact(Prim::from_name(name).unwrap()))
}

/// A structure of a type without parameters, by its path: `outer::inner`.
pub fn user(path: &str) -> What {
    What::User {
        path: path.split("::").map(str::to_string).collect(),
        args: Vec::new(),
    }
}

/// These bytes and no others.
pub fn literal(bytes: &str) -> Attr {
    Attr::new(What::Magic(bytes.as_bytes().to_vec()))
}

/// A type that reads a sequence.
pub fn ty(id: &str, seq: Vec<Attr>) -> Type {
    Type {
        id: id.into(),
        seq,
        ..Type::default()
    }
}

/// The plan of a library, which nothing of it is refused for.
pub fn lowered(library: &Library) -> Lowered {
    lower(library).unwrap_or_else(|refused| {
        let refused: Vec<String> = refused.iter().map(ToString::to_string).collect();
        panic!("{refused:?}")
    })
}

/// What is refused of a library, by name.
pub fn refused(library: &Library) -> Vec<String> {
    let refused = lower(library).expect_err("refused");
    refused.iter().map(ToString::to_string).collect()
}
