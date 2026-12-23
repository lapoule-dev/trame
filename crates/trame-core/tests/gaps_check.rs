//! Rules of the check of the model that no test held: how an element is
//! named, the order of two elements, the names of the language after
//! `_root` and `_parent`, and what is known of types that read each other.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use trame_core::expr::{Expr, parse};
use trame_core::model::check::{Fault, Step, Wrong, faults};
use trame_core::model::deps::Place;
use trame_core::model::tree::Tree;
use trame_core::model::{
    Attr, Extent, Library, Number, Quantity, Region, Relation, Repeat, Size, Text, Type, What,
};
use trame_core::prim::Prim;

// Structures.

fn e(text: &str) -> Expr {
    parse(text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

fn ty(id: &str, seq: Vec<Attr>) -> Type {
    Type {
        id: id.into(),
        seq,
        ..Type::default()
    }
}

fn with(types: Vec<Type>, root: Type) -> Type {
    Type { types, ..root }
}

fn attr(what: What) -> Attr {
    Attr::new(what)
}

fn named(id: &str, attr: Attr) -> Attr {
    Attr {
        id: Some(id.into()),
        ..attr
    }
}

fn u4() -> Attr {
    let prim = Prim::from_name("u4le").unwrap();
    attr(What::Number(Number::Exact(prim)))
}

/// Four bytes.
fn bytes(id: &str) -> Attr {
    let extent = Extent::Sized {
        size: Size::Bytes(e("4")),
        terminator: None,
        pad_right: None,
    };
    Attr {
        extent: Some(extent),
        ..named(id, attr(What::Bytes))
    }
}

fn user(name: &str) -> Attr {
    attr(What::User {
        path: vec![name.into()],
        args: Vec::new(),
    })
}

fn lit(bytes: &str) -> Attr {
    attr(What::Magic(bytes.as_bytes().to_vec()))
}

fn choice(alternatives: Vec<Attr>) -> Attr {
    attr(What::Text(Text::Choice(alternatives)))
}

fn repeated(repeat: Repeat, attr: Attr) -> Attr {
    Attr {
        repeat: Some(repeat),
        ..attr
    }
}

fn twice(attr: Attr) -> Attr {
    repeated(Repeat::Times(e("2")), attr)
}

fn len(first: &str, last: &str) -> Quantity {
    Quantity::Len(Region {
        first: e(first),
        last: e(last),
    })
}

/// The field `n`, a number that is this quantity.
fn n(quantity: Quantity) -> Attr {
    Attr {
        relation: Some(Relation::is(quantity)),
        ..named("n", u4())
    }
}

/// The field `n`, a number of this value, from the length of `data`.
fn n_worth(value: &str) -> Attr {
    let relation = Relation {
        value: e(value),
        ..Relation::is(len("data", "data"))
    };
    Attr {
        relation: Some(relation),
        ..named("n", u4())
    }
}

// What is found.

fn all(root: Type) -> Vec<Fault> {
    let library = Library::alone(root);
    faults(&Tree::new(&library))
}

/// One fault and no other, in the first field of this type.
fn only(ty: usize, inside: &[Step], wrong: Wrong) -> Vec<Fault> {
    vec![Fault {
        ty,
        place: Some(Place::Seq(0)),
        inside: inside.to_vec(),
        wrong,
    }]
}

const VALUE: &[Step] = &[Step::Relation];
const MEASURED: &[Step] = &[Step::Relation, Step::Measured(0)];

// How a field is named.

#[test]
fn an_element_of_an_element_is_not_followed() {
    let of = |quantity| all(ty("t", vec![n(quantity), twice(bytes("data"))]));
    assert_eq!(of(Quantity::Offset(e("data[0]"))), []);
    assert_eq!(of(len("data[0]", "data[1]")), []);
    // A second index picks nothing a type names: it is not taken for the
    // first, nor dropped.
    let not_followed = only(0, MEASURED, Wrong::NotFollowed);
    assert_eq!(of(Quantity::Offset(e("data[0][1]"))), not_followed);
    assert_eq!(of(Quantity::Count(e("data[0][1]"))), not_followed);
    assert_eq!(of(len("data[0][1]", "data[1]")), not_followed);
    assert_eq!(of(len("data[0]", "data[1][0]")), not_followed);
}

#[test]
fn one_element_written_in_two_ways_is_not_a_region_backwards() {
    let of = |first, last| {
        let seq = vec![n(len(first, last)), twice(bytes("a")), bytes("b")];
        all(ty("t", seq))
    };
    // An index that needs nothing of the file is worked out: the two name
    // one element, which does not come after itself.
    assert_eq!(of("a[1]", "a[2 - 1]"), []);
    assert_eq!(of("a[0 + 1]", "a[1]"), []);
    assert_eq!(of("a[0]", "a[2 - 1]"), []);
    let backwards = only(0, MEASURED, Wrong::Backwards);
    assert_eq!(of("a[2 - 1]", "a[0]"), backwards);
}

// Expressions.

#[test]
fn a_name_of_the_language_after_the_root_or_the_parent_is_no_field() {
    // `inner` is read by the first type, which is the root too.
    let of = |value: &str| {
        let inner = ty("inner", vec![n_worth(value), bytes("data")]);
        with(vec![inner], ty("t", vec![bytes("head"), user("inner")]))
    };
    for value in [
        "_[0] + _root._io.size",
        "_[0] + _parent._io.size",
        "_root._io.size - _parent._io.pos",
        "_parent.head.size + _[0]",
    ] {
        assert_eq!(all(of(value)), [], "{value}");
    }
    // A name that could be a field is looked up there.
    for (value, name) in [
        ("_[0] + _root.io.size", "io"),
        ("_[0] + _parent.io.size", "io"),
        ("_parent.data.size + _[0]", "data"),
    ] {
        let no_field = only(1, VALUE, Wrong::NoField(name.into()));
        assert_eq!(all(of(value)), no_field, "{value}");
    }
}

// Types that read each other.

/// How long the check of a few types may take before it is said not to end.
const LIMIT: Duration = Duration::from_secs(300);

/// What the check finds. It runs apart, and is left behind if it has not
/// ended in time: the test ends whatever the check does.
fn in_time(root: Type) -> Vec<Fault> {
    let (done, found) = mpsc::channel();
    thread::spawn(move || done.send(all(root)));
    match found.recv_timeout(LIMIT) {
        Ok(faults) => faults,
        Err(RecvTimeoutError::Timeout) => panic!("the check has not ended after {LIMIT:?}"),
        Err(RecvTimeoutError::Disconnected) => panic!("the check failed"),
    }
}

#[test]
fn types_that_read_each_other_are_read_until_nothing_more_is_found() {
    // `a` reads `b` or nothing, and `b` looks at an `a` ahead: each always
    // reads, and neither moves forward. Whichever comes first, one of the
    // two is known of it only once the other is read: it is read again.
    let a = || {
        let maybe = Attr {
            cond: Some(e("true")),
            ..user("b")
        };
        ty("a", vec![choice(vec![maybe, lit("")])])
    };
    let b = || {
        let held = Box::new(user("a").what);
        ty("b", vec![attr(What::Text(Text::Ahead(held)))])
    };
    for types in [vec![a(), b()], vec![b(), a()]] {
        let of = |first: Attr| in_time(with(types.clone(), ty("t", vec![first])));
        for name in ["a", "b"] {
            let to_end = repeated(Repeat::ToEnd, user(name));
            assert_eq!(of(to_end), only(0, &[], Wrong::NeverMoves), "{name}");
            let never_reached = only(0, &[Step::Alternative(1)], Wrong::NeverReached);
            let before = choice(vec![user(name), lit("z")]);
            assert_eq!(of(before), never_reached, "{name}");
            // So many times is so many times, and an alternative after one
            // that requires a byte is reached.
            assert_eq!(of(twice(user(name))), [], "{name}");
            assert_eq!(of(choice(vec![lit("z"), user(name)])), [], "{name}");
        }
    }
}
