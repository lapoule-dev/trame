//! Where a first type read again meets what only the model says: the
//! uses of composites.

use trame_core::expr::parse;
use trame_core::hash::Hash;
use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::{Attr, Endian, Library, Number, Type, What};
use trame_core::plan;
use trame_core::prim::{Order, Prim};

fn ty(id: &str, seq: Vec<Attr>) -> Type {
    Type {
        id: id.into(),
        endian: Some(Endian::Fixed(Order::Little)),
        seq,
        ..Type::default()
    }
}

fn named(id: &str, what: What) -> Attr {
    Attr {
        id: Some(id.into()),
        ..Attr::new(what)
    }
}

fn byte() -> What {
    What::Number(Number::Exact(Prim::U8))
}

fn user(name: &str) -> What {
    What::User {
        path: vec![name.into()],
        args: Vec::new(),
    }
}

/// A library whose first description is made with the hash of a
/// composite.
fn using(composite: Type, root: impl Fn(Hash) -> Type) -> Library {
    let mut library = Library::alone(Type::default());
    let hash = library.define(composite);
    library.roots[0] = root(hash);
    library
}

fn lowered(library: &Library) -> Lowered {
    lower(library).unwrap_or_else(|refused| {
        let refused: Vec<String> = refused.iter().map(|one| one.to_string()).collect();
        panic!("{refused:?}")
    })
}

/// The data that the plan of a structure finds in an input, when it
/// matches all of it.
fn data(library: &Library, input: &[u8]) -> Option<String> {
    let lowered = lowered(library);
    let parsed = plan::run(&lowered.plan, input).unwrap()?;
    assert_eq!(parsed.end, input.len());
    Some(json(&lowered, &parsed, input).unwrap())
}

/// A number, then the same again for as long as a byte before says so:
/// a composite that reads itself by its name.
fn chain() -> Type {
    let next = Attr {
        cond: Some(parse("more != 0").unwrap()),
        ..named("next", user("chain"))
    };
    let seq = vec![
        named("more", byte()),
        named("item", What::TypeParam("one".into())),
        next,
    ];
    Type {
        type_params: vec!["one".into()],
        ..ty("chain", seq)
    }
}

#[test]
fn a_use_of_a_composite_that_reads_itself_reads_the_same_use_again() {
    let library = using(chain(), |chain| {
        let given = |what: What| What::Composite {
            hash: chain,
            args: Vec::new(),
            types: vec![what],
        };
        let wide = What::Number(Number::Exact(Prim::U16Le));
        ty(
            "t",
            vec![named("bytes", given(byte())), named("words", given(wide))],
        )
    });
    assert_eq!(
        data(&library, &[1, 7, 0, 8, 1, 9, 0, 0, 10, 0]).as_deref(),
        Some(concat!(
            r#"{"bytes":{"more":1,"item":7,"next":{"more":0,"item":8}},"#,
            r#""words":{"more":1,"item":9,"next":{"more":0,"item":10}}}"#,
        ))
    );
}
