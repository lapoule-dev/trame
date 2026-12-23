//! Where the parent key and a first type read again meet what only the
//! model says: text, and the uses of composites.

use trame_core::expr::parse;
use trame_core::hash::Hash;
use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::{Attr, Endian, Library, Number, Switch, Text, Type, What};
use trame_core::plan::{self, ByteSet};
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

fn refused(library: &Library) -> Vec<String> {
    let all = lower(library).expect_err("refused");
    all.iter().map(|one| one.to_string()).collect()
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

#[test]
fn the_parent_key_stays_refused_in_text_and_in_the_use_of_a_composite() {
    let keyed = |what: What| Attr {
        parent: Some(parse("_root").unwrap()),
        ..named("held", what)
    };
    let sub = || ty("sub", vec![named("n", byte())]);
    let root = |held: Attr| Type {
        types: vec![sub()],
        ..ty("t", vec![held])
    };
    let run = Text::Run {
        set: ByteSet::of(b"ab"),
        min: 1,
        max: None,
    };
    let texts = [
        What::Text(Text::Ahead(Box::new(user("sub")))),
        What::Text(Text::Not(Box::new(user("sub")))),
        What::Text(Text::Choice(vec![Attr::new(user("sub"))])),
        What::Text(run),
    ];
    for text in texts {
        let library = Library::alone(root(keyed(text.clone())));
        assert_eq!(refused(&library), ["t/held: attr/parent"], "{text:?}");
        // The same without the key is read.
        lowered(&Library::alone(root(named("held", text))));
    }
    // The use of a composite, alone or as a case of a choice of types.
    let one = Type {
        type_params: vec!["one".into()],
        ..ty("one", vec![named("item", What::TypeParam("one".into()))])
    };
    let case = |used: What| {
        What::Switch(Switch {
            on: parse("1").unwrap(),
            cases: vec![(Some(parse("1").unwrap()), used), (None, user("sub"))],
        })
    };
    for chosen in [false, true] {
        let library = |key: bool| {
            using(one.clone(), |one| {
                let used = What::Composite {
                    hash: one,
                    args: Vec::new(),
                    types: vec![user("sub")],
                };
                let used = match chosen {
                    true => case(used),
                    false => used,
                };
                root(match key {
                    true => keyed(used),
                    false => named("held", used),
                })
            })
        };
        assert_eq!(refused(&library(true)), ["t/held: attr/parent"]);
        let read = data(&library(false), &[5]);
        assert_eq!(read.as_deref(), Some(r#"{"held":{"item":{"n":5}}}"#));
    }
    // What a use is given, where the composite reads it.
    let keyed_inside = Type {
        type_params: vec!["one".into()],
        ..ty("one", vec![keyed(What::TypeParam("one".into()))])
    };
    let library = using(keyed_inside, |one| {
        let used = What::Composite {
            hash: one,
            args: Vec::new(),
            types: vec![user("sub")],
        };
        root(named("used", used))
    });
    assert_eq!(refused(&library), ["one<t::sub>/held: attr/parent"]);
    // A choice of types by their names is none of these: the key is read.
    let library = Library::alone(root(keyed(case(user("sub")))));
    assert_eq!(data(&library, &[5]).as_deref(), Some(r#"{"held":{"n":5}}"#));
}
