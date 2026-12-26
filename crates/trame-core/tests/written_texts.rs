//! Texts written from their descriptions.

use trame_core::model::{Attr, Library, Meaning, Param, Repeat, Text, Type, What};
use trame_core::plan::ByteSet;
use trame_core::write::{Put, Writer};
use trame_testing::model::{expr, literal, lowered, named, ty, user};

/// A text whose types are named one by the other, `count` of them, before
/// `last`: each has so many of the next as `of` says.
fn chain(count: usize, of: fn(Attr) -> Vec<Attr>, last: Attr) -> Vec<Type> {
    let next = |at: usize| Attr::new(user(&format!("t{at}")));
    let types = (0..count).map(|at| ty(&format!("t{at}"), of(next(at + 1))));
    let last = ty(&format!("t{count}"), vec![last]);
    types.chain([last]).collect()
}

/// What a description may ask for without end has an end.
#[test]
fn a_description_that_asks_for_too_much_is_refused() {
    let of = |id: &str, seq, types| {
        Library::alone(Type {
            types,
            ..ty(id, seq)
        })
    };
    let first = || Attr::new(user("t0"));
    let alone = |count| {
        of(
            "alone",
            vec![first()],
            chain(count, |one| vec![one], word()),
        )
    };
    let either = |one: Attr| vec![choice(vec![one.clone(), one])];
    let twice = |one: Attr| vec![one.clone(), one];
    let spaces = |repeat, min| {
        let one = Attr {
            repeat: Some(repeat),
            ..literal(&" ".repeat(min))
        };
        of("spaces", vec![one, word()], Vec::new())
    };
    let many = "there are too many ways to write it";
    let all = [
        (alone(500), Ok("abc")),
        (alone(1_200), Ok("abc")),
        (alone(2_100), Err("its types nest too deep to be written")),
        // Two ways for each of a hundred types, or twice what each is.
        (
            of("either", vec![first()], chain(100, either, word())),
            Err(many),
        ),
        (
            of(
                "twice",
                vec![first(), word()],
                chain(100, twice, choice(vec![literal(" ")])),
            ),
            Err(many),
        ),
        // The same of what is too long to be copied where it is named.
        (
            of(
                "twice",
                vec![first(), word()],
                chain(40, twice, choice(vec![literal(&" ".repeat(100))])),
            ),
            Err(many),
        ),
        (spaces(Repeat::Times(expr("3")), 1), Ok("   abc")),
        (spaces(Repeat::Times(expr("0x8000_0000")), 1), Err(many)),
        (spaces(Repeat::Times(expr("0x8000_0000")), 0), Err(many)),
        (spaces(Repeat::Many { min: 1 << 31 }, 1), Err(many)),
        // Words that follow more spaces than there can be.
        (indented("0x4000_0000_0000"), Err(many)),
    ];
    for (library, expected) in &all {
        let lowered = lowered(library);
        let writer = Writer::new(library, &lowered, Vec::new());
        let made = match writer.make(&Put::Str("abc".into()), None) {
            Ok(made) => Ok(String::from_utf8(made.written.bytes).unwrap()),
            Err(why) => Err(format!("{:?}", why.refused)),
        };
        let expected = expected.map(str::to_string);
        let refused = |why| format!("Given {{ path: \"\", why: \"{why}\" }}");
        let expected = expected.map_err(refused);
        assert_eq!(made, expected, "{}", library.roots[0].id);
    }
}

fn letters(min: u64) -> Attr {
    let set = ByteSet::span(b'a', b'z');
    Attr::new(What::Text(Text::Run {
        set,
        min,
        max: None,
    }))
}

fn text(attr: Attr) -> Attr {
    Attr {
        means: Some(Meaning::Text),
        ..attr
    }
}

fn word() -> Attr {
    text(letters(1))
}

fn choice(all: Vec<Attr>) -> Attr {
    Attr::new(What::Text(Text::Choice(all)))
}

/// A word after ten spaces more than so many.
fn indented(by: &str) -> Library {
    let spaces = What::Text(Text::Run {
        set: ByteSet::of(b" "),
        min: 0,
        max: None,
    });
    let next = Attr::new(What::Text(Text::Ahead(Box::new(spaces))));
    let after = Attr {
        cond: Some(expr("next.length > n + 10")),
        ..word()
    };
    let block = Type {
        params: vec![Param {
            id: "n".into(),
            ty: None,
            enum_name: None,
        }],
        ..ty("block", vec![named("next", next), choice(vec![after])])
    };
    let handed = Attr::new(What::User {
        path: vec!["block".into()],
        args: vec![expr(by)],
    });
    Library::alone(Type {
        types: vec![block],
        ..ty("indented", vec![handed])
    })
}
