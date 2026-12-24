//! What the structures of these tests are written with, beside what every
//! test has in `trame_testing::model`.

use trame_core::hash::Hash;
use trame_core::json::json;
use trame_core::model::{
    Attr, Endian, Instance, InstanceBody, Library, Number, Param, Repeat, Type, What,
};
use trame_core::plan;
use trame_core::prim::{Kind, Order, Prim};
use trame_testing::model::{expr, lowered, named, sized, ty, user};

// Fields.

pub fn attr(what: What) -> Attr {
    Attr::new(what)
}

/// A field that reads a structure of a type, by its path.
pub fn structure(path: &str) -> Attr {
    attr(user(path))
}

pub fn when(cond: &str, attr: Attr) -> Attr {
    Attr {
        cond: Some(expr(cond)),
        ..attr
    }
}

pub fn times(count: &str, attr: Attr) -> Attr {
    Attr {
        repeat: Some(Repeat::Times(expr(count))),
        ..attr
    }
}

/// As many as read, this many at least.
pub fn many(min: u64, attr: Attr) -> Attr {
    Attr {
        repeat: Some(Repeat::Many { min }),
        ..attr
    }
}

pub fn value(id: &str, text: &str) -> Instance {
    let body = InstanceBody::Value {
        value: expr(text),
        enum_name: None,
        cond: None,
        evidence: None,
    };
    Instance {
        id: id.into(),
        body,
    }
}

// What a field holds.

pub fn path(written: &str) -> Vec<String> {
    written.split("::").map(str::to_string).collect()
}

/// A structure of a type that takes values.
pub fn user_with(name: &str, args: &[&str]) -> What {
    What::User {
        path: path(name),
        args: args.iter().map(|arg| expr(arg)).collect(),
    }
}

/// An unsigned number of so many bytes, in the byte order of its type.
pub fn unsigned(bytes: usize) -> What {
    match bytes {
        1 => What::Number(Number::Exact(Prim::U8)),
        _ => What::Number(Number::Default {
            kind: Kind::Unsigned,
            bytes,
        }),
    }
}

/// What the use of a composite gives for its type parameter of this name.
pub fn type_param(name: &str) -> What {
    What::TypeParam(name.into())
}

/// A use of a composite that is given these types.
pub fn given(hash: Hash, types: Vec<What>) -> What {
    given_with(hash, &[], types)
}

/// The same, given values too.
pub fn given_with(hash: Hash, args: &[&str], types: Vec<What>) -> What {
    let args = args.iter().map(|arg| expr(arg)).collect();
    What::Composite { hash, args, types }
}

// Types.

pub fn with(types: Vec<Type>, root: Type) -> Type {
    Type { types, ..root }
}

pub fn little(root: Type) -> Type {
    Type {
        endian: Some(Endian::Fixed(Order::Little)),
        ..root
    }
}

/// A type with parameters that are said to be of no kind.
pub fn taking(id: &str, params: &[&str], seq: Vec<Attr>) -> Type {
    let param = |id: &&str| Param {
        id: id.to_string(),
        ty: None,
        enum_name: None,
    };
    Type {
        params: params.iter().map(param).collect(),
        ..ty(id, seq)
    }
}

/// A composite with type parameters.
pub fn generic(id: &str, type_params: &[&str], seq: Vec<Attr>) -> Type {
    Type {
        type_params: type_params.iter().map(|name| name.to_string()).collect(),
        ..ty(id, seq)
    }
}

/// A string after its length: `extra` is what the length counts besides
/// the text. As the one of the model, without what says how its length
/// follows from its text, which nothing reads yet.
pub fn string_after_length() -> Type {
    let text = What::Str {
        encoding: Some("UTF-8".into()),
        zero_ended: false,
    };
    let seq = vec![
        named("length", unsigned(2)),
        sized(named("text", text), "length - extra"),
    ];
    little(taking("string_after_length", &["extra"], seq))
}

// Libraries.

/// One type, with this sequence.
pub fn holding(seq: Vec<Attr>) -> Library {
    Library::alone(ty("t", seq))
}

/// A library whose first description is made with the hashes of these
/// composites.
pub fn using<const N: usize>(
    composites: [Type; N],
    root: impl FnOnce([Hash; N]) -> Type,
) -> Library {
    let mut library = Library::alone(Type::default());
    let hashes = composites.map(|composite| library.define(composite));
    library.roots[0] = root(hashes);
    library
}

/// The data that the plan of a structure finds in an input, when it
/// matches all of it.
pub fn data(library: &Library, input: &[u8]) -> Option<String> {
    let lowered = lowered(library);
    let parsed = plan::run(&lowered.plan, input).unwrap()?;
    assert_eq!(parsed.end, input.len());
    Some(json(&lowered, &parsed, input).unwrap())
}
