//! A model that is made by hand can hold what no description that is read
//! does: it has no score, by name, and is no crash.

use std::mem::forget;

use trame_core::expr::{Expr, MAX_DEPTH, UnOp};
use trame_core::hash::Hash;
use trame_core::model::{
    Attr, Endian, Instance, InstanceBody, Library, Number, Param, Switch, Text, Type, Valid,
    ValueType, What,
};
use trame_core::prim::{Kind, Order, Prim};
use trame_score::{Files, Lack, NoScore, Unscored, description_bits, ruled, score};
use trame_testing::model::{literal, named, number, ty};
use trame_testing::threads::on_an_ordinary_stack;

/// Far deeper than the stack of a test: what calls itself a level does not
/// come back.
const FAR: usize = 200_000;

/// Why there is no score, which every way to ask for one says.
#[track_caller]
fn unscored(library: &Library) -> Unscored {
    let files = Files {
        seen: &[&[0; 8]],
        held: &[],
    };
    let why = ruled(library).expect_err("no rule");
    let said = match score(library, &files) {
        Err(NoScore::Unscored(why)) => why,
        other => panic!("{other:?}"),
    };
    assert_eq!(said, why);
    assert_eq!(why.lack, Lack::Rule);
    assert_eq!(description_bits(library), f64::INFINITY);
    why
}

/// A constant, in so many expressions in one another: that many and one.
fn wrapped(levels: usize) -> Expr {
    (0..levels).fold(Expr::Int(3), |inner, _| {
        Expr::Unary(UnOp::Neg, Box::new(inner))
    })
}

/// A description that says an expression somewhere.
type Place = fn(Expr) -> Type;

fn with(change: impl FnOnce(&mut Attr)) -> Type {
    let mut field = named("n", number("u1"));
    change(&mut field);
    ty("t", vec![field])
}

const PLACES: &[(&str, Place)] = &[
    ("an equality", |it| {
        with(|field| {
            field.valid = Some(Valid {
                eq: Some(it),
                ..Valid::default()
            })
        })
    }),
    ("a list of values", |it| {
        with(|field| {
            field.valid = Some(Valid {
                any_of: vec![Expr::Int(1), it],
                ..Valid::default()
            })
        })
    }),
    ("a condition", |it| with(|field| field.cond = Some(it))),
    ("the key of a case", |it| {
        with(|field| {
            field.what = What::Switch(Switch {
                on: Expr::Int(1),
                cases: vec![(Some(it), number("u1"))],
            })
        })
    }),
    ("the order of the bytes", |it| Type {
        endian: Some(Endian::Switch(Switch {
            on: it,
            cases: vec![(None, Order::Little)],
        })),
        ..with(|_| {})
    }),
    ("a value", |it| Type {
        instances: vec![Instance {
            id: "v".into(),
            body: InstanceBody::Value {
                value: it,
                cond: None,
                enum_name: None,
                evidence: None,
            },
        }],
        ..with(|_| {})
    }),
    ("a place", |it| Type {
        instances: vec![Instance {
            id: "v".into(),
            body: InstanceBody::Read {
                pos: Some(it),
                io: None,
                attr: Box::new(named("v", number("u1"))),
            },
        }],
        ..with(|_| {})
    }),
];

#[test]
fn an_expression_that_is_too_deep_has_no_score() {
    on_an_ordinary_stack(|| {
        for (name, place) in PLACES {
            for levels in [MAX_DEPTH, FAR] {
                let library = Library::alone(place(wrapped(levels)));
                let why = unscored(&library);
                assert_eq!(why.construct, "an expression more than 64 deep", "{name}");
                assert_eq!(why.at, "t", "{name}");
                // Letting go of it calls itself too.
                forget(library);
            }
            // One less is an expression as any other.
            let most = Library::alone(place(wrapped(MAX_DEPTH - 1)));
            assert!(description_bits(&most).is_finite(), "{name}");
        }
    });
}

#[test]
fn a_field_that_holds_others_too_deep_has_no_score() {
    on_an_ordinary_stack(|| {
        let ahead = |what: What| What::Text(Text::Ahead(Box::new(what)));
        let choice = |what: What| What::Text(Text::Choice(vec![Attr::new(what)]));
        let composite = |what: What| What::Composite {
            hash: Hash::of(b"c"),
            args: Vec::new(),
            types: vec![what],
        };
        let ways: [&dyn Fn(What) -> What; 3] = [&ahead, &choice, &composite];
        for way in ways {
            let held = |levels: usize| (0..levels).fold(literal("A").what, |inner, _| way(inner));
            let far = Library::alone(ty("t", vec![named("n", held(FAR))]));
            let why = unscored(&far);
            assert_eq!(why.construct, "a field that holds others more than 65 deep");
            forget(far);
            let most = Library::alone(ty("t", vec![named("n", held(32))]));
            assert!(description_bits(&most).is_finite());
        }
    });
}

#[test]
fn types_and_arrays_that_nest_too_deep_have_no_score() {
    on_an_ordinary_stack(|| {
        let nested = |levels: usize| {
            let field = || vec![named("n", number("u1"))];
            let inside = (0..levels).fold(ty("t", field()), |inner, _| Type {
                types: vec![inner],
                ..ty("t", field())
            });
            Library::alone(inside)
        };
        let far = nested(FAR);
        let why = unscored(&far);
        assert_eq!(why.construct, "types nested more than 64 deep");
        forget(far);
        assert!(description_bits(&nested(64)).is_finite());

        let arrays = |levels: usize| {
            let of = (0..levels).fold(ValueType::Bytes, |inner, _| {
                ValueType::Array(Box::new(inner))
            });
            Library::alone(Type {
                params: vec![Param {
                    id: "p".into(),
                    ty: Some(of),
                    enum_name: None,
                }],
                ..with(|_| {})
            })
        };
        let far = arrays(FAR);
        let why = unscored(&far);
        assert_eq!(why.construct, "arrays nested more than 32 deep");
        forget(far);
        assert!(description_bits(&arrays(32)).is_finite());
    });
}

/// The core reads a number by its kind and its size: there is none of 16
/// bytes, and a program that asks for one stops.
#[test]
fn a_number_of_no_width_has_no_score_wherever_it_stands() {
    let places: [fn(What) -> What; 4] = [
        |what| what,
        |what| What::Text(Text::Not(Box::new(what))),
        |what| What::Text(Text::Choice(vec![Attr::new(what)])),
        |what| {
            What::Switch(Switch {
                on: Expr::Int(1),
                cases: vec![(None, what)],
            })
        },
    ];
    for kind in [Kind::Unsigned, Kind::Signed, Kind::Float] {
        for bytes in (0..=17).chain([1 << 40, usize::MAX]) {
            let known = |prim: &Prim| (prim.kind(), prim.size()) == (kind, bytes);
            let known = Prim::ALL.iter().any(known);
            for place in places {
                let what = place(What::Number(Number::Default { kind, bytes }));
                let library = Library::alone(ty("t", vec![named("n", what)]));
                if known {
                    assert!(description_bits(&library).is_finite());
                    continue;
                }
                let why = unscored(&library);
                assert_eq!(why.construct, format!("a number of {bytes} bytes"));
            }
        }
    }
}
