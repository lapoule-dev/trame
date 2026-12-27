//! Texts written the quick way, for which a description is made into a
//! program once, held to the reference, which follows the description and
//! tries each way in turn ([`Writer::trying_all`]).
//!
//! What the reference writes of a syntax that is known, the quick way writes
//! byte for byte. What it refuses is refused in the same words, but for some
//! of what it says that there is no way to write: it gives up a way where one
//! that is of no use in it goes against what was before, or leads back to
//! itself, whether or not another would do. That is written, and is worth what
//! was given when it is read again. For the same reason, one text in many of a
//! description that is drawn is another one that is worth the same. Both are
//! counted here.

use std::cell::Cell;

use trame_core::contents::contents;
use trame_core::lower::{Lowered, lower};
use trame_core::model::{Attr, Constant, Library, Meaning, Param, Repeat, Text, Type, What, known};
use trame_core::plan::{ByteSet, run};
use trame_core::write::{Made, Put, Refused, Writer};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::model::{expr, literal, lowered, named, number, ty, user};
use trame_testing::{grammars, settings, tag, values};

/// Both ways of writing the texts of a description.
struct Both<'a> {
    lowered: &'a Lowered,
    quick: Writer<'a>,
    reference: Writer<'a>,
}

impl<'a> Both<'a> {
    fn new(library: &'a Library, lowered: &'a Lowered) -> Both<'a> {
        let quick = Writer::new(library, lowered, Vec::new());
        Both {
            lowered,
            reference: quick.clone().trying_all(),
            quick,
        }
    }

    /// What this makes. Where the two are not the same, each text that there
    /// is is worth what was given, and the reference is the one that has no
    /// way to write it.
    #[track_caller]
    fn told(&self, data: &Put) -> Told {
        let made = |writer: &Writer| match writer.make(data, None) {
            Ok(made) => {
                let bytes = made.written.bytes.clone();
                Ok((made, bytes))
            }
            Err(why) => Err(why.refused),
        };
        let (quick, reference) = (made(&self.quick), made(&self.reference));
        let told = |made: &Result<(Made, Vec<u8>), Refused>| match made {
            Ok((_, bytes)) => Ok(bytes.clone()),
            Err(why) => Err(format!("{why:?}")),
        };
        let all = (told(&quick), told(&reference));
        if all.0 == all.1 {
            return Told::Same(all.0);
        }
        for (made, bytes) in [&quick, &reference].into_iter().flatten() {
            let shown = || format!("{data:?}: `{}`", bytes.escape_ascii());
            let found = run(&self.lowered.plan, bytes).unwrap();
            let found = found.unwrap_or_else(|| panic!("not read again: {}", shown()));
            let read = contents(self.lowered, &found, bytes).unwrap();
            let same = made.same(&grammars::worth(data), read.root());
            assert!(same.is_ok(), "{}: {same:?}", shown());
        }
        match (all, reference) {
            ((Ok(quick), Ok(reference)), _) => Told::Another(quick, reference),
            ((quick, _), Err(Refused::Given { why, .. })) if GIVEN_UP.contains(&&why[..]) => {
                Told::More(quick)
            }
            (all, _) => panic!("{data:?}: {all:?}"),
        }
    }

    /// What both make of it, which is to be the same.
    #[track_caller]
    fn made(&self, data: &Put) -> Result<Vec<u8>, String> {
        match self.told(data) {
            Told::Same(made) => made,
            Told::Another(quick, reference) => panic!(
                "{data:?}: `{}`, where the reference gives `{}`",
                quick.escape_ascii(),
                reference.escape_ascii()
            ),
            Told::More(quick) => panic!("{data:?}: {quick:?}, where the reference gives up"),
        }
    }
}

const NO_WAY: &str = "the description has no way to write it";
const TOO_DEEP: &str = "its types nest too deep to be written";
const TOO_MANY: &str = "there are too many ways to write it";

/// Why the reference may refuse what the quick way writes.
const GIVEN_UP: [&str; 2] = [NO_WAY, TOO_DEEP];

/// What the two ways make of a value.
#[derive(Debug)]
enum Told {
    /// The same text, or no text for the same reason.
    Same(Result<Vec<u8>, String>),
    /// Two texts that are worth it.
    Another(Vec<u8>, Vec<u8>),
    /// A text where the reference has given up. Where there are several in a
    /// file, the next one may still be refused.
    More(Result<Vec<u8>, String>),
}

/// How many texts were asked for, how many were written, and how many of
/// these are not those of the reference, or are none for it.
#[derive(Clone, Copy, Debug, Default)]
struct Count {
    all: usize,
    written: usize,
    another: usize,
    more: usize,
}

impl Count {
    fn add(&mut self, told: &Told) {
        self.all += 1;
        let made = match told {
            Told::Same(made) | Told::More(made) => made.is_ok(),
            Told::Another(..) => true,
        };
        self.written += usize::from(made);
        self.another += usize::from(matches!(told, Told::Another(..)));
        self.more += usize::from(matches!(told, Told::More(_)));
    }
}

/// Holds what is drawn, and that so many in a hundred are written: that is
/// what says that something was held.
fn held(
    cases: u32,
    choices: usize,
    some: usize,
    property: impl Fn(&mut Choices, &mut Count),
) -> Count {
    let count = Cell::new(Count::default());
    drawn(cases, choices, |c| {
        let mut counted = count.get();
        property(c, &mut counted);
        count.set(counted);
    });
    let Count { all, written, .. } = count.get();
    assert!(100 * written >= some * all, "{written} of {all}");
    count.get()
}

#[test]
#[tag(drawn)]
fn the_quick_way_writes_what_the_reference_does() {
    let lines = |c: &mut Choices| {
        let one = |c: &mut Choices| match c.one_in(9) {
            true => values::value(c, 1),
            false => Put::Map(vec![(
                "line".into(),
                Put::Str(c.pick(&["a", "", "b c"]).into()),
            )]),
        };
        let all = (0..c.below(5)).map(|_| one(c)).collect();
        Put::Map(vec![("lines".into(), Put::List(all))])
    };
    // How many in a hundred are written, and how many of 150 may be written
    // where the reference gives up: it is two in a hundred of one of them, and
    // none of the others.
    type Drawn = fn(&mut Choices) -> Put;
    let all: [(Library, Drawn, usize, usize); 4] = [
        (known::json(), |c| values::value(c, 3), 90, 0),
        (known::yaml(), |c| values::value(c, 3), 90, 10),
        (settings::settings(), settings::drawn, 60, 0),
        (known::lines(), lines, 40, 0),
    ];
    for (library, value, some, more) in &all {
        let lowered = lowered(library);
        let both = Both::new(library, &lowered);
        let count = held(150, 80, *some, |c, count| {
            count.add(&both.told(&value(c)));
        });
        let is_so = count.another == 0 && count.more <= *more;
        assert!(is_so, "{}: {count:?}", library.roots[0].id);
    }
}

/// Descriptions that nobody wrote, and those that are known with a few of
/// their pieces altered: most that has a shape that is written at once is
/// there, and what nearly has it. Some are two texts in a file that is none.
#[test]
#[tag(drawn)]
fn any_description_is_written_as_the_reference_does() {
    let count = held(150, 500, 35, |c, count| {
        let (library, value): (_, fn(&mut Choices) -> Put) = match c.below(6) {
            0 => (known::json(), |c| grammars::value(c, 3)),
            1 => (known::yaml(), |c| grammars::value(c, 3)),
            2 => (settings::settings(), settings::drawn),
            _ => (grammars::grammar(c), |c| grammars::value(c, 3)),
        };
        let library = match c.one_in(3) {
            true => library,
            false => grammars::altered(c, &library),
        };
        let has_names = library.roots[0].seq.iter().any(|attr| attr.id.is_some());
        let value = |c: &mut Choices| match has_names {
            true => grammars::fields(c),
            false => value(c),
        };
        let is_within = c.one_in(3);
        let library = match is_within {
            true => grammars::within(c, &library),
            false => library,
        };
        // An alternative may be read as nothing, any number of times.
        let Ok(lowered) = lower(&library) else {
            return;
        };
        let both = Both::new(&library, &lowered);
        for _ in 0..4 {
            let data = match is_within {
                true => {
                    let one = |id: &str, value| (id.to_string(), value);
                    Put::Map(vec![one("some", value(c)), one("last", value(c))])
                }
                false => value(c),
            };
            count.add(&both.told(&data));
        }
    });
    // Of 250 000 values, one in 20 000 was another text, and one in 400 was
    // written where the reference gives up.
    assert!(count.another <= 1 && count.more <= 10, "{count:?}");
}

/// An alternative that does not do leaves the others, whatever it goes
/// against: the first byte of `-yes` is one that may not stand there, and the
/// value is no `-yes`.
#[test]
fn an_alternative_goes_against_what_was_before_for_itself_alone() {
    let is = |bytes, is| Attr {
        means: Some(Meaning::Is(Constant::Bool(is))),
        ..literal(bytes)
    };
    let list = |id: &str| Attr {
        means: Some(Meaning::List),
        ..Attr::new(user(id))
    };
    let letter = What::Text(Text::Run {
        set: ByteSet::span(b'a', b'z'),
        min: 1,
        max: Some(1),
    });
    let one = || Attr::new(user("one"));
    let next = Attr::new(What::Text(Text::Ahead(Box::new(letter))));
    let after = |last: Attr| {
        let all = many(Attr::new(user("yes")));
        vec![literal("["), next.clone(), all, last, literal("]")]
    };
    let types = vec![
        ty(
            "one",
            vec![choice(vec![Attr::new(user("yes")), is("no", false)])],
        ),
        ty("yes", vec![literal("-"), is("yes", true)]),
        ty(
            "first",
            vec![literal("("), next.clone(), one(), literal(")")],
        ),
        ty("second", vec![literal("<"), one(), literal(">")]),
        // An element of a repetition: it is none when it does not take the
        // value where nothing is before it.
        ty("no_after", after(is("no", false))),
        // It is one that does not do when it takes it, and what comes after
        // the repetition does not take it in its place.
        ty("yes_after", after(is("yes", true))),
    ];
    let told = |all: &[&str], given: bool| {
        let library = Library::alone(Type {
            types: types.clone(),
            ..ty(
                "whole",
                vec![choice(all.iter().map(|id| list(id)).collect())],
            )
        });
        let lowered = lowered(&library);
        let data = Put::List(vec![Put::Bool(given)].into());
        let made = Both::new(&library, &lowered).made(&data);
        made.map(|bytes| String::from_utf8(bytes).unwrap())
    };
    assert_eq!(told(&["first", "second"], false).unwrap(), "(no)");
    assert_eq!(told(&["first"], false).unwrap(), "(no)");
    assert_eq!(told(&["first", "second"], true).unwrap(), "<-yes>");
    let path = format!("Given {{ path: \"[0]\", why: \"{NO_WAY}\" }}");
    assert_eq!(told(&["first"], true), Err(path));
    assert_eq!(told(&["no_after", "second"], false).unwrap(), "[no]");
    assert_eq!(told(&["yes_after", "second"], true).unwrap(), "<-yes>");
    assert!(told(&["yes_after"], true).unwrap_err().contains(NO_WAY));
}

/// The same for a length that is guessed: a word may not stand where a space
/// is to be, and it does after two of them.
#[test]
fn a_length_goes_against_what_was_before_for_itself_alone() {
    let ahead = |what| Attr::new(What::Text(Text::Ahead(Box::new(what))));
    let mut library = indented("4", "true");
    let block = &mut library.roots[0].types[0];
    let spaces = Attr {
        repeat: Some(Repeat::Times(expr("next.length"))),
        ..literal(" ")
    };
    block.seq.insert(1, spaces);
    // That a space is to be there is asked for by a choice.
    let whole = &mut library.roots[0];
    let block = whole.seq.remove(0);
    whole
        .types
        .push(ty("first", vec![ahead(literal(" ").what), block]));
    whole.seq.push(choice(vec![Attr::new(user("first"))]));
    let lowered = lowered(&library);
    let made = Both::new(&library, &lowered).made(&Put::Str("abc".into()));
    assert_eq!(made.unwrap(), b"  abc");
}

/// When no alternative does, the last choice that one goes against is the
/// one that is made otherwise: the first is left as it was.
#[test]
fn the_last_choice_that_is_gone_against_is_made_otherwise() {
    // After it, there is none of what could be repeated.
    let then = |id: &str, first: &[u8], more| {
        let first = What::Text(Text::Run {
            set: ByteSet::of(first),
            min: 1,
            max: Some(1),
        });
        ty(id, vec![Attr::new(first), many(literal(more))])
    };
    let is = |bytes| Attr {
        means: Some(Meaning::Is(Constant::Bool(true))),
        ..literal(bytes)
    };
    let either = |first: &str, other| choice(vec![Attr::new(user(first)), literal(other)]);
    let library = Library::alone(Type {
        types: vec![then("one", b"a", "cx"), then("two", b"c", "y")],
        ..ty(
            "whole",
            vec![
                either("one", "b"),
                either("two", "d"),
                choice(vec![is("x"), is("y")]),
            ],
        )
    });
    let lowered = lowered(&library);
    let made = Both::new(&library, &lowered).made(&Put::Bool(true));
    assert_eq!(made.unwrap(), b"adx");
}

/// What went wrong after one length that is guessed, or in one way to write a
/// number, may do after the next, though it stands at the same place.
#[test]
fn what_went_wrong_after_one_guess_may_do_after_the_next() {
    let not = |what: Attr| Attr::new(What::Text(Text::Not(Box::new(what.what))));
    let ahead = |what: Attr| Attr::new(What::Text(Text::Ahead(Box::new(what.what))));
    let spaces = Attr {
        repeat: Some(Repeat::Times(expr("next.length"))),
        ..literal(" ")
    };
    // Neither does where the word is not indented.
    let either = choice(vec![not(literal("a")), ahead(literal("   "))]);
    let block = vec![named("next", ahead(blank())), either, spaces, word()];
    let block = ty("block", block);
    assert_eq!(first_told(vec![block], Put::Str("abc".into())), "  abc");
    // Neither does where the number has no sign.
    let digits = Attr::new(What::Text(Text::Run {
        set: ByteSet::of(b"+0123456789"),
        min: 1,
        max: None,
    }));
    let either = choice(vec![not(literal("5")), ahead(literal("++"))]);
    let number = Attr {
        means: Some(Meaning::Number { base: 10 }),
        ..Attr::new(user("digits"))
    };
    let types = vec![
        ty("block", vec![number]),
        ty("digits", vec![either, digits]),
    ];
    assert_eq!(first_told(types, Put::Word("+5".into())), "+5");
}

/// What tells that a length was wrong may come after the type that guesses.
#[test]
fn a_length_that_went_wrong_is_not_guessed_again() {
    let next = Attr::new(What::Text(Text::Ahead(Box::new(blank().what))));
    let types = vec![
        ty(
            "block",
            vec![Attr::new(user("peek")), literal("  "), word()],
        ),
        ty("peek", vec![named("next", next)]),
    ];
    assert_eq!(first_told(types, Put::Str("abc".into())), "  abc");
}

/// Where the same bytes go against two choices, the one that asked first is
/// made otherwise.
#[test]
fn what_is_asked_for_first_is_told_first() {
    let not = |bytes| Attr::new(What::Text(Text::Not(Box::new(literal(bytes).what))));
    let either = |one, other| choice(vec![Attr::new(user(one)), Attr::new(user(other))]);
    let types = vec![
        ty(
            "block",
            vec![
                either("one", "one_too"),
                either("two", "two_too"),
                literal("x"),
                word(),
            ],
        ),
        ty("one", vec![literal("a"), not("cx")]),
        ty("one_too", vec![literal("b"), not("y")]),
        ty("two", vec![literal("c"), not("x")]),
        ty("two_too", vec![literal("d"), not("y")]),
    ];
    assert_eq!(first_told(types, Put::Str("e".into())), "bdxe");
}

/// What both ways write by the first of these types.
#[track_caller]
fn first_told(types: Vec<Type>, data: Put) -> String {
    let first = Attr::new(user(&types[0].id));
    let library = Library::alone(Type {
        types,
        ..ty("whole", vec![first])
    });
    let lowered = lowered(&library);
    let made = Both::new(&library, &lowered).made(&data);
    String::from_utf8(made.unwrap()).unwrap()
}

/// A name that starts as a document does and has the mark of a comment is
/// written between quotes, here as where it is the whole file.
#[test]
fn a_text_in_a_file_that_is_none_is_written_both_ways() {
    let mut library = known::yaml();
    let text = std::mem::take(&mut library.roots[0]);
    let text = What::Composite {
        hash: library.define(text),
        args: Vec::new(),
        types: Vec::new(),
    };
    library.roots[0] = ty("file", vec![named("n", number("u1")), named("text", text)]);
    let lowered = lowered(&library);
    let both = Both::new(&library, &lowered);
    let of = |name: &str| {
        let text = Put::Map(vec![(name.into(), Put::List(Vec::new().into()))]);
        both.made(&Put::Map(vec![
            ("n".into(), Put::Int(1)),
            ("text".into(), text),
        ]))
    };
    assert_eq!(of("a").unwrap(), b"\x01a: []\n");
    assert_eq!(of("--- #").unwrap(), b"\x01'--- #': []\n");
}

/// Fields that are no type of their own: what one of them writes is not what
/// another does, whether a value says it or none does.
#[test]
fn each_field_of_a_type_is_written_as_it_says() {
    let either = |one: &str| choice(vec![letters(2), literal(one)]);
    let library = Library::alone(ty(
        "file",
        vec![
            named("n", number("u1")),
            either("<"),
            named("some", either("-").what),
            either(">"),
        ],
    ));
    let lowered = lowered(&library);
    let both = Both::new(&library, &lowered);
    let made = |some: &str| {
        let some = ("some".into(), Put::Str(some.into()));
        both.made(&Put::Map(vec![("n".into(), Put::Int(1)), some]))
    };
    assert_eq!(made("abc").unwrap(), b"\x01<abc>");
    assert_eq!(made("-").unwrap(), b"\x01<->");
    let why = made("<").unwrap_err();
    assert!(why.contains("path: \"some\""), "{why}");
}

/// Lists in one another, each a few types and choices further in.
#[test]
fn lists_in_one_another_are_refused_where_the_reference_has_no_room() {
    let made = |types: usize, choices: usize, lists: usize| {
        let list = Attr {
            means: Some(Meaning::List),
            ..Attr::new(user("list"))
        };
        let within = |one: Attr| vec![(0..choices).fold(one, |one, _| choice(vec![one]))];
        let mut all = chain(types, |one| vec![one], Attr::new(user("value")));
        for ty in &mut all {
            ty.seq = within(ty.seq.remove(0));
        }
        all.push(ty("value", vec![choice(vec![list, word()])]));
        let first = Attr::new(user("t0"));
        all.push(ty("list", vec![literal("("), first, literal(")")]));
        let library = Library::alone(Type {
            types: all,
            ..ty("whole", vec![Attr::new(user("value"))])
        });
        let lowered = lowered(&library);
        // Long, so that it is not what is tried that is too much.
        let word = "abc".repeat(1_000);
        let expected = format!("{}{word}{}", "(".repeat(lists), ")".repeat(lists));
        let one = |data, _| Put::List(vec![data].into());
        let data = (0..lists).fold(Put::Str(word), one);
        let made = Both::new(&library, &lowered).made(&data);
        made.map(|bytes| bytes == expected.as_bytes())
    };
    let refused = Err(format!("Given {{ path: \"\", why: \"{TOO_DEEP}\" }}"));
    // A hundred types for each list, or ten with thirty choices in each.
    assert_eq!(made(100, 0, 15), Ok(true));
    assert_eq!(made(100, 0, 30), refused);
    assert_eq!(made(10, 30, 15), Ok(true));
    assert_eq!(made(10, 30, 60), refused);
}

/// A composite is given a type, with what that type is handed, and is handed
/// something too.
#[test]
fn a_composite_writes_the_type_that_it_is_given() {
    let mut library = Library::alone(Type::default());
    let of = Attr::new(What::TypeParam("of".into()));
    let times = |bytes| Attr {
        repeat: Some(Repeat::Times(expr("n"))),
        ..literal(bytes)
    };
    let hash = library.define(Type {
        type_params: vec!["of".into()],
        ..taking("some", vec![times("#"), many(of)])
    });
    let some = |count: &str| {
        let item = What::User {
            path: vec!["item".into()],
            args: vec![expr(count)],
        };
        Attr::new(What::Composite {
            hash,
            args: vec![expr("2")],
            types: vec![item],
        })
    };
    library.roots[0] = Type {
        types: vec![
            taking("item", vec![times(" "), word(), literal(";")]),
            ty("all", vec![some("1"), literal("|"), some("3")]),
        ],
        ..ty(
            "whole",
            vec![Attr {
                means: Some(Meaning::List),
                ..Attr::new(user("all"))
            }],
        )
    };
    let lowered = lowered(&library);
    let words = ["ab", "c"].map(|word| Put::Str(word.into()));
    let made = Both::new(&library, &lowered).made(&Put::List(words.into_iter().collect()));
    assert_eq!(String::from_utf8(made.unwrap()).unwrap(), "## ab; c;|##");
}

#[test]
fn a_syntax_that_nothing_knows_is_written_as_a_loop_made_for_it_does() {
    let library = settings::settings();
    let lowered = lowered(&library);
    let sections = settings::sections(20_000);
    let made = Both::new(&library, &lowered).made(&sections).unwrap();
    let printed = settings::printed(&sections);
    assert_eq!(
        String::from_utf8(made).unwrap(),
        String::from_utf8(printed).unwrap()
    );
}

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
    // Choices in one another, in types that are too.
    let within = |types, choices| {
        let one = |one: Attr| (0..choices).fold(one, |one, _| choice(vec![one]));
        let types = chain(types, |attr| vec![attr], word());
        let types = types.into_iter().map(|mut ty| {
            let attr = ty.seq.remove(0);
            ty.seq.push(one(attr));
            ty
        });
        of("within", vec![first()], types.collect())
    };
    // A type that is itself before anything is read, or after letters.
    let circle = |all: Vec<Attr>| {
        let text = text(many(choice(vec![Attr::new(user("circle"))])));
        of(
            "circular",
            vec![text],
            vec![ty("circle", vec![choice(all)])],
        )
    };
    let itself = || Attr::new(user("circle"));
    let all = [
        (alone(500), Ok("abc")),
        (alone(1_200), Ok("abc")),
        (alone(2_100), Err(TOO_DEEP)),
        (within(250, 30), Ok("abc")),
        (within(2_000, 2), Ok("abc")),
        (within(990, 30), Err(TOO_DEEP)),
        (circle(vec![letters(1), itself()]), Ok("abc")),
        (circle(vec![itself(), letters(1)]), Err(TOO_DEEP)),
        // Two ways for each of a hundred types, or twice what each is.
        (
            of("either", vec![first()], chain(100, either, word())),
            Err(TOO_MANY),
        ),
        (
            of(
                "twice",
                vec![first(), word()],
                chain(100, twice, choice(vec![literal(" ")])),
            ),
            Err(TOO_MANY),
        ),
        // The same of what is too long to be copied where it is named.
        (
            of(
                "twice",
                vec![first(), word()],
                chain(40, twice, choice(vec![literal(&" ".repeat(100))])),
            ),
            Err(TOO_MANY),
        ),
        (spaces(Repeat::Times(expr("3")), 1), Ok("   abc")),
        (spaces(Repeat::Times(expr("0x8000_0000")), 1), Err(TOO_MANY)),
        (spaces(Repeat::Times(expr("0x8000_0000")), 0), Err(TOO_MANY)),
        (spaces(Repeat::Many { min: 1 << 31 }, 1), Err(TOO_MANY)),
        // Words that follow more spaces than there can be.
        (
            indented("0x4000_0000_0000", "next.length > n + 10"),
            Err(TOO_MANY),
        ),
        (
            indented("0xffff_ffff_ffff_fffe", "next.length > n + 10"),
            Err(TOO_MANY),
        ),
    ];
    for (library, expected) in &all {
        let lowered = lowered(library);
        let made = Both::new(library, &lowered).made(&Put::Str("abc".into()));
        let made = made.map(|bytes| String::from_utf8(bytes).unwrap());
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

/// Spaces, or none.
fn blank() -> Attr {
    Attr::new(What::Text(Text::Run {
        set: ByteSet::of(b" "),
        min: 0,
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

fn many(attr: Attr) -> Attr {
    Attr {
        repeat: Some(Repeat::Many { min: 0 }),
        ..attr
    }
}

/// A type that is handed `n`.
fn taking(id: &str, seq: Vec<Attr>) -> Type {
    let n = Param {
        id: "n".into(),
        ty: None,
        enum_name: None,
    };
    Type {
        params: vec![n],
        ..ty(id, seq)
    }
}

/// A word after as many spaces as `cond` takes, by what it is handed.
fn indented(by: &str, cond: &str) -> Library {
    let next = Attr::new(What::Text(Text::Ahead(Box::new(blank().what))));
    let after = Attr {
        cond: Some(expr(cond)),
        ..word()
    };
    let block = taking("block", vec![named("next", next), choice(vec![after])]);
    let handed = Attr::new(What::User {
        path: vec!["block".into()],
        args: vec![expr(by)],
    });
    Library::alone(Type {
        types: vec![block],
        ..ty("indented", vec![handed])
    })
}
