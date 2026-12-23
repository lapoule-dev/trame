//! JSON written with a composite: what an object and an array hold is one
//! description, used by its hash and given a member or a value.
//!
//! Shared by the tests of the lowering and by those that hold the two
//! engines against each other.

use trame_core::model::{Attr, Library, Repeat, Text, Type, What, known};
use trame_core::plan::ByteSet;

fn plain(what: What) -> Attr {
    Attr::new(what)
}

fn named(id: &str, what: What) -> Attr {
    Attr {
        id: Some(id.into()),
        ..Attr::new(what)
    }
}

fn user(name: &str) -> What {
    What::User {
        path: vec![name.into()],
        args: Vec::new(),
    }
}

/// Something, then as many more as there are commas.
fn held() -> Type {
    let ws = || {
        plain(What::Text(Text::Run {
            set: ByteSet::of(b" \t\n\r"),
            min: 0,
            max: None,
        }))
    };
    let one = || What::TypeParam("one".into());
    let next = vec![
        ws(),
        plain(What::Magic(b",".to_vec())),
        ws(),
        named("next", one()),
    ];
    let others = Attr {
        repeat: Some(Repeat::Many { min: 0 }),
        ..named("others", user("next"))
    };
    Type {
        id: "held".into(),
        type_params: vec!["one".into()],
        seq: vec![named("first", one()), others],
        types: vec![Type {
            id: "next".into(),
            seq: next,
            ..Type::default()
        }],
        ..Type::default()
    }
}

/// JSON as the model writes it, but for what an object and an array hold:
/// the first and the others are the composite, given a member for one and
/// a value for the other. The types that said the others are gone.
pub fn json_with_a_composite() -> Library {
    let mut library = known::json();
    let hash = library.define(held());
    let json = &mut library.roots[0];
    let before = json.types.len();
    json.types
        .retain(|ty| !["next_member", "next_item"].contains(&ty.id.as_str()));
    assert_eq!(json.types.len(), before - 2);
    for (some, one) in [("members", "member"), ("items", "value")] {
        let ty = json.types.iter_mut().find(|ty| ty.id == some);
        let ty = ty.expect("the model names what an object and an array hold");
        let ids: Vec<_> = ty.seq.iter().map(|attr| attr.id.as_deref()).collect();
        assert_eq!(ids[..2], [Some("first"), Some("others")]);
        let composite = What::Composite {
            hash,
            args: Vec::new(),
            types: vec![user(one)],
        };
        ty.seq.splice(0..2, [plain(composite)]);
    }
    library
}
