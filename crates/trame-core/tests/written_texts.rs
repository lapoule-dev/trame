//! Texts written the quick way, for which a description is made into a
//! program once, held to the reference, which follows the description and
//! tries each way in turn ([`Writer::trying_all`]).
//!
//! The two give the same bytes for every value, or refuse it in the same
//! words. What is written is worth what was given when it is read again. This
//! is so of the syntaxes that are known, of descriptions that are drawn, and
//! on each side of what bounds either way: where the quick one stops at one of
//! its own, the reference writes the text.

use std::cell::Cell;

use trame_core::contents::{Item, Kind, contents};
use trame_core::lower::{Lowered, lower};
use trame_core::model::{Attr, Constant, Library, Meaning, Param, Repeat, Text, Type, What, known};
use trame_core::plan::{ByteSet, Error, run};
use trame_core::write::{Made, Put, Refused, Writer};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::model::{expr, literal, lowered, named, number, ty, user};
use trame_testing::{grammars, settings, tag, values};

/// Both ways of writing the texts of a description.
struct Both<'a> {
    lowered: &'a Lowered,
    quick: Writer<'a>,
    reference: Writer<'a>,
    /// A text, which says how any other is compared with what was given.
    text: Made,
}

impl<'a> Both<'a> {
    fn new(library: &'a Library, lowered: &'a Lowered) -> Both<'a> {
        let quick = Writer::new(library, lowered, Vec::new());
        let library = known::json();
        let json = trame_testing::model::lowered(&library);
        Both {
            lowered,
            reference: quick.clone().trying_all(),
            quick,
            text: Writer::new(&library, &json, Vec::new())
                .make(&Put::Null, None)
                .unwrap(),
        }
    }

    /// What both make of a value: the same text, which is worth that value
    /// when it is read again, or the same refusal.
    #[track_caller]
    fn made(&self, data: &Put) -> Result<Vec<u8>, String> {
        let made = self.written(data)?;
        let read = self.read(data, &made);
        let bytes = made.written.bytes;
        assert_eq!(read, Ok(()), "{data:?}: `{}`", bytes.escape_ascii());
        Ok(bytes)
    }

    /// The same for what nests so deep, or goes round in such a circle, that
    /// the reader may refuse it: it says so.
    #[track_caller]
    fn made_deep(&self, data: &Put) -> Result<Vec<u8>, String> {
        let made = self.written(data)?;
        let read = self.read(data, &made);
        assert!(matches!(read, Ok(()) | Err(Unread::TooDeep)), "{read:?}");
        Ok(made.written.bytes)
    }

    /// What both make of a value, whatever it is read as.
    #[track_caller]
    fn written(&self, data: &Put) -> Result<Made, String> {
        let made = |writer: &Writer| {
            let made = writer.make(data, None);
            made.map_err(|why| format!("{:?}", why.refused))
        };
        let (quick, reference) = (made(&self.quick), made(&self.reference));
        let shown = |made: &Result<Made, String>| match made {
            Ok(made) => format!("`{}`", made.written.bytes.escape_ascii()),
            Err(why) => why.clone(),
        };
        let (one, other) = (shown(&quick), shown(&reference));
        let is_same = quick.is_ok() == reference.is_ok() && one == other;
        assert!(
            is_same,
            "{data:?}: {one}, where the reference gives {other}"
        );
        quick
    }

    /// Whether a text is worth this when it is read. When the reader refuses
    /// it, why.
    #[track_caller]
    fn read(&self, data: &Put, made: &Made) -> Result<(), Unread> {
        let bytes = &made.written.bytes[..];
        let shown = || format!("{data:?}: `{}`", bytes.escape_ascii());
        let found = match run(&self.lowered.plan, bytes) {
            Err(Error::TooDeep) => return Err(Unread::TooDeep),
            found => found.unwrap(),
        };
        let found = found.unwrap_or_else(|| panic!("not read again: {}", shown()));
        assert_eq!(found.end, bytes.len(), "{}", shown());
        let read = match contents(self.lowered, &found, bytes) {
            Err(why) if why.to_string().contains(TOO_LARGE) => return Err(Unread::TooLarge),
            read => read.unwrap(),
        };
        let same = |as_what: &Made, data: &Put, read| as_what.same(&grammars::worth(data), read);
        let same = match data {
            // Each text of a file that is none: it says how long they are
            // too, which nobody gave.
            Put::Map(texts) if !self.quick.is_text() => texts.iter().try_for_each(|(name, one)| {
                let read = read.root().get(name).expect("a field of the file");
                match (one, read.kind()) {
                    (Put::Bytes(one), _) => {
                        assert_eq!(read.as_bytes(), Some(&one[..]), "{}", shown());
                        Ok(())
                    }
                    // A mark that is an alternative of a field, and no type
                    // of its own, is read as its bytes.
                    (Put::Str(one) | Put::Word(one), Kind::Bytes(read)) => {
                        assert_eq!(one.as_bytes(), read, "{}", shown());
                        Ok(())
                    }
                    (one, _) => same(&self.text, &as_read(one, read), read).map(|_| ()),
                }
            }),
            data => same(made, data, read.root()).map(|_| ()),
        };
        assert!(same.is_ok(), "{}: {same:?}", shown());
        Ok(())
    }
}

/// The fields of a structure that is drawn, in the order that they are read
/// in, and with the one that is always the same: a file that is no text does
/// not say of a text in it which these are.
fn as_read(given: &Put, read: Item<'_>) -> Put {
    let (Put::Map(fields), Some(read)) = (given, read.as_map()) else {
        return given.clone();
    };
    let mut left = fields.clone();
    if !left
        .iter()
        .all(|(name, _)| grammars::FIELDS.contains(&&name[..]))
    {
        return given.clone();
    }
    let mut all = Vec::new();
    for (name, item) in read {
        let name = name.as_str().expect("the name of a field");
        match left.iter().position(|(is, _)| is == name) {
            Some(place) => all.push(left.remove(place)),
            None if name == grammars::KIND => all.push((name.into(), Put::from(item))),
            None => {}
        }
    }
    all.extend(left);
    Put::Map(all)
}

/// Why the reader refuses a text that is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unread {
    /// The rules of its description go round in a circle before any byte, or
    /// deeper than it goes.
    TooDeep,
    /// It has a number that no float is.
    TooLarge,
}

/// Whether a word that was given is a number that no float is.
fn is_too_large(data: &Put) -> bool {
    match data {
        Put::Word(word) => {
            let has_digits = word.bytes().any(|byte| byte.is_ascii_digit());
            has_digits && word.parse::<f64>().is_ok_and(f64::is_infinite)
        }
        Put::List(all) => all.iter().any(is_too_large),
        Put::Map(all) => all.iter().any(|(_, one)| is_too_large(one)),
        _ => false,
    }
}

const TOO_LARGE: &str = "a number too large for a float";
const NO_WAY: &str = "the description has no way to write it";
const TOO_DEEP: &str = "its types nest too deep to be written";
const TOO_MANY: &str = "there are too many ways to write it";

/// What is told of a file that is one text, which cannot be written.
fn refused(why: &str) -> String {
    format!("Given {{ path: \"\", why: \"{why}\" }}")
}

/// How many values were given, how many were written, and how many of these
/// texts no reader reads.
#[derive(Clone, Copy, Debug, Default)]
struct Count {
    all: usize,
    written: usize,
    unread: usize,
}

impl Count {
    /// Adds a text that is refused, or how it is read again.
    fn add(&mut self, read: Result<Result<(), Unread>, String>) {
        self.all += 1;
        self.written += usize::from(read.is_ok());
        self.unread += usize::from(matches!(read, Ok(Err(_))));
    }
}

/// Holds what is drawn, and that so many in a hundred are written: that is
/// what says that something was held.
fn held(cases: u32, choices: usize, some: usize, property: impl Fn(&mut Choices, &mut Count)) {
    let count = Cell::new(Count::default());
    drawn(cases, choices, |c| {
        let mut counted = count.get();
        property(c, &mut counted);
        count.set(counted);
    });
    let count = count.get();
    assert!(100 * count.written >= some * count.all, "{count:?}");
    println!("{count:?}");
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
    // How many in a hundred are written.
    type Drawn = fn(&mut Choices) -> Put;
    let all: [(Library, Drawn, usize); 4] = [
        (known::json(), |c| values::value(c, 3), 90),
        (known::yaml(), |c| values::value(c, 3), 90),
        (settings::settings(), settings::drawn, 60),
        (known::lines(), lines, 40),
    ];
    for (library, value, some) in &all {
        let lowered = lowered(library);
        let both = Both::new(library, &lowered);
        held(150, 80, *some, |c, count| {
            let data = value(c);
            let again = both.written(&data).map(|made| both.read(&data, &made));
            // What the reader refuses holds a number that no float is.
            let is_read = !matches!(again, Ok(Err(_)));
            assert!(is_read || is_too_large(&data), "{data:?}: {again:?}");
            count.add(again);
        });
    }
}

/// Descriptions that nobody wrote, and those that are known with a few of
/// their pieces altered: most that has a shape that is written at once is
/// there, and what nearly has it. Some are two texts in a file that is none.
#[test]
#[tag(drawn)]
fn any_description_is_written_as_the_reference_does() {
    held(150, 500, 35, |c, count| {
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
        let some = grammars::some(&library);
        let is_many = some.is_some_and(|some| some.repeat.is_some());
        let has_names = some.is_some();
        let value = |c: &mut Choices| match has_names {
            true => grammars::fields(c),
            false => value(c),
        };
        // What is given of a field that is repeated is read as a list.
        let listed = |data: &Put| match data {
            Put::Map(fields) if is_many => {
                let mut fields = fields.clone();
                fields[0].1 = match &fields[0].1 {
                    Put::List(all) => Put::List(all.clone()),
                    Put::Null => Put::List(Vec::new().into()),
                    one => Put::List(vec![one.clone()].into()),
                };
                Put::Map(fields)
            }
            data => data.clone(),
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
            let (data, read) = match is_within {
                true => {
                    let [some, last] = [value(c), value(c)];
                    let file =
                        |some, last| Put::Map(vec![("some".into(), some), ("last".into(), last)]);
                    let read = file(listed(&some), listed(&last));
                    (file(some, last), read)
                }
                false => {
                    let data = value(c);
                    let read = listed(&data);
                    (data, read)
                }
            };
            // What is drawn may read itself before it reads a byte: then the
            // reader reads nothing with it, and says so. The values nest too
            // little for that, and no number is too large.
            let again = both.written(&data).map(|made| both.read(&read, &made));
            assert_ne!(again, Ok(Err(Unread::TooLarge)));
            count.add(again);
        }
    });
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

/// A field takes all that its name has: a list is one value, but where the
/// field is repeated.
#[test]
fn a_field_that_is_not_repeated_may_be_worth_a_list() {
    let library = holding(known::json(), |value| {
        vec![literal(">"), named("some", value)]
    });
    let lowered = lowered(&library);
    let both = Both::new(&library, &lowered);
    let list = |all: &[i64]| {
        let all: Vec<Put> = all.iter().map(|one| Put::Int((*one).into())).collect();
        Put::List(all.into())
    };
    let of = [
        (Put::Int(1), ">1"),
        (Put::Null, ">null"),
        (list(&[]), ">[]"),
        (list(&[1]), ">[1]"),
        (list(&[1, 2]), ">[1,2]"),
    ];
    for (given, text) in of {
        let made = both.made(&Put::Map(vec![("some".into(), given)]));
        assert_eq!(made.unwrap(), text.as_bytes());
    }
    let none = both.made(&Put::Map(Vec::new()));
    let (path, why) = ("some".into(), "it is not given".into());
    assert_eq!(none, Err(format!("{:?}", Refused::Given { path, why })));

    // A list with nothing in it is all taken by one that is repeated.
    let mut library = library.clone();
    let whole = &mut library.roots[0];
    let value = whole.seq.pop().unwrap();
    let many = Attr {
        id: value.id.clone(),
        ..many(Attr::new(user("word")))
    };
    whole.types = vec![
        ty("word", vec![word()]),
        ty("each", vec![many]),
        ty("whole", vec![literal("..."), value]),
    ];
    whole.seq.push(choice(vec![
        Attr::new(user("each")),
        Attr::new(user("whole")),
    ]));
    let lowered = trame_testing::model::lowered(&library);
    let made = Both::new(&library, &lowered).made(&Put::Map(vec![("some".into(), list(&[]))]));
    assert_eq!(made.unwrap(), b">");
}

/// A name that starts as a document does and has the mark of a comment is
/// written between quotes, here as where it is the whole file.
#[test]
fn a_text_in_a_file_that_is_none_is_written_both_ways() {
    let library = holding(known::yaml(), |text| {
        vec![named("n", number("u1")), named("text", text)]
    });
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

/// A constant is what the description says, whether it has a name or not and
/// whether it is given or not, in a text as in what is none. What is given for
/// it and differs is refused, and so is what no field takes: by its name.
#[test]
fn a_constant_is_written_whether_it_is_given_or_not() {
    let magic = || literal("#a\n");
    let is_text = |first: Attr| {
        let word = Attr {
            id: Some("word".into()),
            ..word()
        };
        Library::alone(ty("root", vec![first, word, literal("\n")]))
    };
    let is_none = |first: Attr| Library::alone(ty("root", vec![first, named("n", number("u1"))]));
    let within = |of: Library| {
        let inner = of.roots.into_iter().next().unwrap();
        Library::alone(Type {
            types: vec![inner],
            ..ty("whole", vec![named("root", user("root"))])
        })
    };
    let is = Attr {
        means: Some(Meaning::Is(Constant::Bool(true))),
        ..named("magic", choice(vec![literal("yes "), literal("no ")]).what)
    };
    let word = ("word", Put::Str("abc".into()));
    let n = ("n", Put::Int(7));
    let text = |is: &str| ("magic", Put::Str(is.into()));
    let bytes = |is: &str| ("magic", Put::Bytes(is.into()));
    let map = |all: &[&(&str, Put)]| {
        let all = all.iter().map(|(name, is)| (name.to_string(), is.clone()));
        Put::Map(all.collect())
    };
    let made = |library: Library, data: Put| {
        let lowered = lowered(&library);
        Both::new(&library, &lowered).made(&data)
    };
    let refused = |path: &str, why: &str| {
        let (path, why) = (path.into(), why.into());
        Err(format!("{:?}", Refused::Given { path, why }))
    };
    let with_name = || named("magic", magic().what);
    let other = "it is always \"#a\\n\"";
    let no_field = "the description has no such field";

    let written = Ok(b"#a\nabc\n".to_vec());
    assert_eq!(made(is_text(magic()), map(&[&word])), written);
    assert_eq!(made(is_text(with_name()), map(&[&word])), written);
    assert_eq!(
        made(is_text(with_name()), map(&[&text("#a\n"), &word])),
        written
    );
    let another = made(is_text(with_name()), map(&[&text("#b\n"), &word]));
    assert_eq!(another, refused("magic", other));
    let unnamed = made(is_text(magic()), map(&[&text("#a\n"), &word]));
    assert_eq!(unnamed, refused("magic", no_field));

    let written = Ok(b"#a\n\x07".to_vec());
    assert_eq!(made(is_none(magic()), map(&[&n])), written);
    assert_eq!(made(is_none(with_name()), map(&[&n])), written);
    assert_eq!(
        made(is_none(with_name()), map(&[&bytes("#a\n"), &n])),
        written
    );
    let another = made(is_none(with_name()), map(&[&bytes("#b\n"), &n]));
    assert_eq!(another, refused("magic", other));
    let unnamed = made(is_none(magic()), map(&[&bytes("#a\n"), &n]));
    assert_eq!(unnamed, refused("magic", no_field));

    // That there are none is a value like another, in both.
    let none = |name| (name, Put::List(Vec::new().into()));
    let (of, no_word) = (["foo", "magic", "word"], "it is not given");
    for (name, why) in of.into_iter().zip([no_field, other, NO_WAY]) {
        let given = match name {
            "word" => map(&[&none(name)]),
            name => map(&[&none(name), &word]),
        };
        assert_eq!(made(is_text(with_name()), given), refused(name, why));
    }
    let nothing = made(is_text(with_name()), map(&[]));
    assert_eq!(nothing, refused("word", no_word));
    for (name, why) in [("foo", no_field), ("magic", other)] {
        let given = map(&[&none(name), &n]);
        assert_eq!(made(is_none(with_name()), given), refused(name, why));
    }

    // What a field is worth may be always the same too.
    let written = Ok(b"no abc\n".to_vec());
    assert_eq!(made(is_text(is.clone()), map(&[&word])), written);
    let truth = |is| ("magic", Put::Bool(is));
    assert_eq!(
        made(is_text(is.clone()), map(&[&truth(true), &word])),
        written
    );
    let another = made(is_text(is), map(&[&truth(false), &word]));
    assert_eq!(another, refused("magic", "it is always true"));

    // The names that lead there are told, in both.
    let root = |all: &[&(&str, Put)]| map(&[&("root", map(all))]);
    let another = made(within(is_text(with_name())), root(&[&text("#b\n"), &word]));
    assert_eq!(another, refused("root.magic", other));
    let another = made(within(is_none(with_name())), root(&[&bytes("#b\n"), &n]));
    assert_eq!(another, refused("root.magic", other));
    let nothing = made(within(is_text(with_name())), root(&[&text("#a\n")]));
    assert_eq!(nothing, refused("root.word", "it is not given"));
}

/// The constant that is given is the one of the alternative that is taken.
#[test]
fn a_constant_that_is_given_says_the_alternative() {
    let word = || Attr {
        id: Some("word".into()),
        ..word()
    };
    let one = |id: &str, is: &str, mark: &str| {
        let kind = named("kind", literal(is).what);
        ty(id, vec![kind, literal(mark), word()])
    };
    // The last one has none, and is longer than the others.
    let none = ty("none", vec![literal("..."), word()]);
    let all = ["one", "two", "none"].map(|id| Attr::new(user(id)));
    let library = Library::alone(Type {
        types: vec![one("one", "a", ":"), one("two", "b", "="), none],
        ..ty("root", vec![choice(all.into())])
    });
    let lowered = lowered(&library);
    let both = Both::new(&library, &lowered);
    let made = |kind: Option<&str>| {
        let kind = kind.map(|kind| ("kind".into(), Put::Str(kind.into())));
        let word = ("word".into(), Put::Str("xyz".into()));
        both.made(&Put::Map(kind.into_iter().chain([word]).collect()))
    };
    assert_eq!(made(Some("a")), Ok(b"a:xyz".to_vec()));
    assert_eq!(made(Some("b")), Ok(b"b=xyz".to_vec()));
    assert_eq!(made(None), Ok(b"a:xyz".to_vec()));
    let neither = made(Some("c")).unwrap_err();
    assert!(neither.contains("kind"), "{neither}");
}

/// A map is written the same whatever it is in: from some depth on, the
/// reference writes the text alone.
#[test]
fn a_map_is_the_same_however_deep_it_is() {
    let library = known::yaml();
    let lowered = lowered(&library);
    let both = Both::new(&library, &lowered);
    let made = |deep: usize| {
        let map = Put::Map(vec![("--- #".into(), Put::List(Vec::new().into()))]);
        let data = (0..deep).fold(map, |one, _| Put::List(vec![one].into()));
        both.made(&data)
    };
    for deep in [0, 1, 2, 40, 80, 120] {
        let expected = format!("{}'--- #': []\n", "- ".repeat(deep));
        assert_eq!(String::from_utf8(made(deep).unwrap()).unwrap(), expected);
    }
    let too_deep = made(700).unwrap_err();
    assert!(too_deep.contains(TOO_DEEP), "{too_deep}");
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
        // Its bytes are no text for who reads them.
        let made = both.written(&Put::Map(vec![("n".into(), Put::Int(1)), some]));
        made.map(|made| made.written.bytes)
    };
    assert_eq!(made("abc").unwrap(), b"\x01<abc>");
    assert_eq!(made("-").unwrap(), b"\x01<->");
    let why = made("<").unwrap_err();
    assert!(why.contains("path: \"some\""), "{why}");
}

/// Lists in one another, each a few types and choices further in: both ways
/// stop where the reference has no more room, and the quick one leaves the
/// last ones before that to it.
#[test]
fn lists_in_one_another_are_refused_where_the_reference_has_no_room() {
    let written = |types: usize, choices: usize, most: usize| {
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
        let both = Both::new(&library, &lowered);
        // Long, so that it is not what is tried that is too much.
        let word = "abc".repeat(1_000);
        let is_written = |lists: &usize| {
            let one = |data, _| Put::List(vec![data].into());
            let made = both.made_deep(&(0..*lists).fold(Put::Str(word.clone()), one));
            let expected = format!("{}{word}{}", "(".repeat(*lists), ")".repeat(*lists));
            match &made {
                Ok(bytes) => assert_eq!(*bytes, expected.as_bytes()),
                Err(why) => assert_eq!(*why, refused(TOO_DEEP)),
            }
            made.is_ok()
        };
        let all: Vec<usize> = (1..=most).filter(is_written).collect();
        // Those that are written are the first ones.
        assert_eq!(all, (1..=all.len()).collect::<Vec<_>>());
        all.len()
    };
    // A hundred types for each list, or ten with thirty choices in each.
    assert_eq!(written(100, 0, 24), 19);
    assert_eq!(written(10, 30, 40), 23);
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

/// A text that starts with the first of these types.
fn first_of(types: Vec<Type>, after: Vec<Attr>) -> Library {
    let first = Attr::new(user("t0"));
    Library::alone(Type {
        types,
        ..ty("whole", [vec![first], after].concat())
    })
}

/// Two ways for one piece, which are the same.
fn either(one: Attr) -> Vec<Attr> {
    vec![choice(vec![one.clone(), one])]
}

fn twice(one: Attr) -> Vec<Attr> {
    vec![one.clone(), one]
}

/// What both ways make of `abc`.
fn abc(library: &Library) -> Result<String, String> {
    text_of(library, "abc")
}

fn text_of(library: &Library, text: &str) -> Result<String, String> {
    let lowered = lowered(library);
    let made = Both::new(library, &lowered).made_deep(&Put::Str(text.into()));
    made.map(|bytes| String::from_utf8(bytes).unwrap())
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
    let spaces = |repeat, min| {
        let one = Attr {
            repeat: Some(repeat),
            ..literal(&" ".repeat(min))
        };
        of("spaces", vec![one, word()], Vec::new())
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
    let space = |long| choice(vec![literal(&" ".repeat(long))]);
    let all = [
        (circle(vec![letters(1), itself()]), Ok("abc")),
        (circle(vec![itself(), letters(1)]), Err(TOO_DEEP)),
        // Two ways for each of a hundred types, or twice what each is.
        (
            first_of(chain(100, either, word()), Vec::new()),
            Err(TOO_MANY),
        ),
        (
            first_of(chain(100, twice, space(1)), vec![word()]),
            Err(TOO_MANY),
        ),
        // The same of what is too long to be copied where it is named.
        (
            first_of(chain(40, twice, space(100)), vec![word()]),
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
        let expected = expected.map(str::to_string).map_err(refused);
        assert_eq!(abc(library), expected, "{}", library.roots[0].id);
    }
}

/// How deep the types and the choices of a text may be. The reference stops
/// there; past a thousand types there is no quick way, and it is alone.
#[test]
fn types_and_choices_nest_as_deep_as_the_reference_goes() {
    // Choices in one another, in types that are too.
    let within = |types, choices| {
        let one = |one: Attr| (0..choices).fold(one, |one, _| choice(vec![one]));
        let types = chain(types, |attr| vec![attr], word());
        let types = types.into_iter().map(|mut ty| {
            let attr = ty.seq.remove(0);
            ty.seq.push(one(attr));
            ty
        });
        first_of(types.collect(), Vec::new())
    };
    let is_written = |library: &Library| match abc(library) {
        Ok(text) => text == "abc",
        Err(why) if why == refused(TOO_DEEP) => false,
        Err(why) => panic!("{why}"),
    };
    // The quick way has a thousand types at the most.
    let types = [998, 999, 2_046, 2_047].map(|types| is_written(&within(types, 0)));
    assert_eq!(types, [true, true, true, false]);
    // Pieces, of which it has as many as the reference has levels.
    let levels = [254, 255].map(|types| is_written(&within(types, 31)));
    assert_eq!(levels, [true, false]);
}

/// What the reference tries for nothing counts as what it writes: an
/// alternative that takes no text, and one that is longer. The quick way
/// tries neither.
#[test]
fn what_is_tried_for_nothing_is_refused_where_there_is_too_much() {
    let is = Attr {
        means: Some(Meaning::Is(Constant::Bool(true))),
        ..literal("yes")
    };
    let of = |types: Vec<Type>, all: Vec<Attr>| {
        Library::alone(Type {
            types,
            ..ty("whole", vec![choice(all)])
        })
    };
    let before = |types| of(types, vec![Attr::new(user("t0")), word()]);
    let behind = |types| of(types, vec![word(), Attr::new(user("t0"))]);
    let after = |types: Vec<Type>| {
        let all = vec![word(), Attr::new(user("long"))];
        let long = vec![literal("<<"), Attr::new(user("t0")), literal(">>")];
        of([types, vec![ty("long", long)]].concat(), all)
    };
    // It comes before one that may be the shortest, since it may write a
    // part of the text as less.
    let between = |types: Vec<Type>| {
        let less = Attr {
            means: Some(Meaning::Is(Constant::Str("aaa".into()))),
            ..literal("%")
        };
        let part = many(choice(vec![Attr::new(letters(1).what), less]));
        let own = vec![
            ty("long", vec![literal("<"), Attr::new(user("t0"))]),
            ty("less", vec![literal("("), text(part), literal(")")]),
        ];
        let all = ["long", "less"].map(|id| Attr::new(user(id)));
        of([types, own].concat(), [vec![word()], all.into()].concat())
    };
    let written = |expected: &str, library: &dyn Fn(usize) -> Library| {
        let is_written = |count: &usize| match abc(&library(*count)) {
            Ok(text) => {
                assert_eq!(text, expected);
                true
            }
            Err(why) if why == refused(TOO_MANY) => false,
            Err(why) => panic!("{why}"),
        };
        let all: Vec<usize> = (1..=20).filter(is_written).collect();
        assert_eq!(all, (1..=all.len()).collect::<Vec<_>>());
        all.len()
    };
    let is = |count| chain(count, either, is.clone());
    assert_eq!(written("abc", &|count| before(is(count))), 15);
    assert_eq!(written("abc", &|count| behind(is(count))), 15);
    let words = |count| chain(count, either, word());
    assert_eq!(written("abc", &|count| after(words(count))), 15);
    assert_eq!(written("abc", &|count| between(words(count))), 15);
}

/// Each length that is guessed is counted by what it asks for.
#[test]
fn a_length_may_be_guessed_up_to_what_its_guesses_ask_for() {
    let text = "abc".repeat(300);
    let written = |long: usize| {
        let mut library = indented(&long.to_string(), "next.length == n");
        let spaces = literal(&" ".repeat(1_000));
        let line = [vec![spaces; long / 1_000], vec![word()]].concat();
        let types = &mut library.roots[0].types;
        types[0].seq[1] = choice(vec![Attr {
            cond: Some(expr("next.length == n")),
            ..Attr::new(user("line"))
        }]);
        types.push(ty("line", line));
        match text_of(&library, &text) {
            Ok(is) => {
                assert!(is == " ".repeat(long) + &text);
                true
            }
            Err(why) => {
                assert_eq!(why, refused(TOO_MANY));
                false
            }
        }
    };
    assert!(written(80_000));
    assert!(!written(100_000));
}

/// The reference looks at so many pieces of what follows, and so deep, and
/// takes what is not known then for a doubt: it goes on with another
/// alternative, if there is one.
#[test]
fn what_is_not_known_ahead_is_a_doubt_both_ways() {
    let not = |types: Vec<Type>| {
        let first = What::Text(Text::Not(Box::new(user("t0"))));
        let quoted = vec![literal("'"), word(), literal("'")];
        let all = vec![Attr::new(user("quoted")), Attr::new(user("first"))];
        let own = [
            ty("first", vec![Attr::new(first), word()]),
            ty("quoted", quoted),
        ];
        Library::alone(Type {
            types: [types, own.to_vec()].concat(),
            ..ty("whole", vec![choice(all)])
        })
    };
    let known = |library: &dyn Fn(usize) -> Library, counts: Vec<usize>| {
        let is_known = |count: &usize| match &abc(&library(*count)).unwrap()[..] {
            "abc" => true,
            "'abc'" => false,
            text => panic!("{text}"),
        };
        counts.into_iter().filter(is_known).last()
    };
    let deep = |count| not(chain(count, |one| vec![one], literal("-")));
    assert_eq!(known(&deep, (55..=75).collect()), Some(63));
    let many = |count| not(chain(count, either, literal("-")));
    assert_eq!(known(&many, (1..=20).collect()), Some(12));
}

/// The same, one piece after the other: some are seen at once not to be there,
/// and the last that may be looked at is among those that are not.
#[test]
fn the_last_piece_that_is_looked_at_ahead_is_the_same_both_ways() {
    let run = |set: &[u8]| {
        Attr::new(What::Text(Text::Run {
            set: ByteSet::of(set),
            min: 0,
            max: None,
        }))
    };
    let made = |count: usize, last: &Attr| {
        let mark = |at: usize| literal(["-", "+", "*", "/"][at % 4]);
        let marks = many(Attr::new(user("mark")));
        let not = Attr::new(What::Text(Text::Not(Box::new(user("marks")))));
        let last = vec![last.clone()];
        let all = [vec![marks; 70], vec![run(b"="); 400], last];
        let types = vec![
            ty("mark", vec![choice((0..count).map(mark).collect())]),
            ty("marks", all.concat()),
            ty("first", vec![not, word()]),
            ty("quoted", vec![literal("'"), word(), literal("'")]),
        ];
        let all = ["quoted", "first"].map(|id| Attr::new(user(id)));
        let whole = ty("whole", vec![choice(all.into())]);
        abc(&Library::alone(Type { types, ..whole })).unwrap()
    };
    // It is not there: its first byte says so, or it is gone into.
    for last in [Attr::new(user("mark")), literal("a-")] {
        let all: Vec<String> = (255..290).map(|count| made(count, &last)).collect();
        assert_eq!(all[0], "abc");
        assert_eq!(all[34], "'abc'");
    }
}

/// What the reference sees at once may take the quick way more than it may
/// look at. That is no doubt, and the text is not written with one.
#[test]
fn what_the_quick_way_does_not_see_is_left_to_the_reference() {
    // It is none where the first alternative is, whatever the other one is.
    let null = |attr| Attr {
        means: Some(Meaning::Is(Constant::Null)),
        ..attr
    };
    let some = Attr::new(What::Text(Text::Run {
        set: ByteSet::of(b"x"),
        min: 0,
        max: None,
    }));
    let maybe = choice([vec![null(some)], vec![Attr::new(user("t0")); 10]].concat());
    let after = |before: &[Attr]| {
        let rest = [Attr::new(user("rest"))];
        ty("none", [before, &rest].concat())
    };
    let letter = Attr::new(What::Text(Text::Run {
        set: ByteSet::span(b'a', b'z'),
        min: 1,
        max: Some(1),
    }));
    let not = || Attr::new(What::Text(Text::Not(Box::new(user("none")))));
    let made = |none: Type, all: &[&str], first: Vec<Attr>, text: &str| {
        let quoted = vec![literal("''"), word(), literal("''")];
        let rest = ty("rest", vec![maybe.clone(), literal("z")]);
        let own = vec![rest, none, ty("first", first), ty("quoted", quoted)];
        let all = all.iter().map(|id| Attr::new(user(id)));
        // There are many others, so that as much may be looked at.
        let items = many(Attr::new(user("item")));
        let items = vec![choice(all.collect()), literal("="), items];
        let more = vec![ty("item", vec![word(), literal(";")]), ty("items", items)];
        let whole = Attr {
            means: Some(Meaning::List),
            ..Attr::new(user("items"))
        };
        let library = Library::alone(Type {
            types: [chain(10, either, null(literal("-"))), own, more].concat(),
            ..ty("whole", vec![whole])
        });
        let lowered = lowered(&library);
        let of = |text: &str| Put::Str(text.into());
        let all = [vec![of(text)], vec![of("b"); 1_000]].concat();
        let made = Both::new(&library, &lowered).made_deep(&Put::List(all.into()));
        let made = String::from_utf8(made.unwrap()).unwrap();
        made.split_once('=').unwrap().0.to_string()
    };
    // As the bytes come, and once more of them are there.
    let all = ["quoted", "first"];
    let first = made(after(&[]), &all, vec![not(), word()], "a");
    assert_eq!(first, "a");
    let first = vec![not(), literal("a"), word(), literal(".")];
    let first = made(after(&[literal("aa")]), &all, first, "a");
    assert_eq!(first, "aa.");
    // Where the bytes are there already: an alternative that comes first.
    let all = ["none", "quoted", "first"];
    let first = made(after(&[letter]), &all, vec![word()], "ab");
    assert_eq!(first, "ab");
}

/// A field of a file that is no text may be a mark or a digit: it is written
/// from the characters of the mark, whichever way it is written.
#[test]
fn a_mark_that_is_a_field_of_a_file_is_written_from_its_characters() {
    let digit = Attr::new(What::Text(Text::Run {
        set: ByteSet::span(b'0', b'9'),
        min: 1,
        max: Some(1),
    }));
    let either = choice(vec![digit, literal("no")]);
    let library = Library::alone(ty(
        "file",
        vec![named("long", number("u1")), named("last", either.what)],
    ));
    let lowered = lowered(&library);
    let both = Both::new(&library, &lowered);
    let made = |last: &str| {
        let last = ("last".into(), Put::Str(last.into()));
        both.made(&Put::Map(vec![("long".into(), Put::Int(1)), last]))
    };
    assert_eq!(made("no").unwrap(), b"\x01no");
    assert_eq!(made("7").unwrap(), b"\x017");
    assert!(made("on").unwrap_err().contains(NO_WAY));
}

/// A number that goes against something before it is written in another way,
/// though the quick way sees it once the number is over.
#[test]
fn a_number_that_goes_against_what_was_before_is_written_another_way() {
    let number = || Attr {
        means: Some(Meaning::Number { base: 10 }),
        ..Attr::new(What::Text(Text::Run {
            set: ByteSet::span(b'0', b'9'),
            min: 1,
            max: None,
        }))
    };
    // A list is written in the first way that does, not in the shortest.
    let list = |id: &str| Attr {
        means: Some(Meaning::List),
        ..Attr::new(user(id))
    };
    let not = Attr::new(What::Text(Text::Not(Box::new(literal("-----1").what))));
    let library = Library::alone(Type {
        types: vec![
            ty(
                "first",
                vec![literal("("), not, literal("-----"), number(), literal(")")],
            ),
            ty("second", vec![literal("<"), number(), literal(">")]),
        ],
        ..ty("whole", vec![choice(vec![list("first"), list("second")])])
    });
    let lowered = lowered(&library);
    let made = |value: &str| {
        let made =
            Both::new(&library, &lowered).made(&Put::List(vec![Put::Word(value.into())].into()));
        String::from_utf8(made.unwrap()).unwrap()
    };
    assert_eq!(made("0023"), "(-----23)");
    assert_eq!(made("0012"), "(-----0012)");
}

/// What rests on what follows is looked at again with each piece more, and
/// all of that counts: before a text, once it has begun, and in it.
#[test]
fn what_is_looked_at_ahead_is_refused_where_there_is_too_much() {
    let one = || {
        Attr::new(What::Text(Text::Run {
            set: ByteSet::span(b'a', b'z'),
            min: 1,
            max: Some(1),
        }))
    };
    // Letters up to a mark, which is not there.
    let not = || Attr::new(What::Text(Text::Not(Box::new(user("marked")))));
    let marked = vec![many(Attr::new(user("letter"))), literal("!")];
    let not_read = Attr::new(What::Text(Text::Not(Box::new(user("run")))));
    let letters = "bcdefghijk".repeat(20) + "a";
    let letters = letters.chars().map(|one| literal(&one.to_string()));
    let letters = letters.collect();
    let types = vec![
        ty("marked", marked),
        ty("letter", vec![choice(letters)]),
        ty("part", vec![not(), one()]),
        ty("read", vec![not_read, one()]),
        ty("run", vec![many(one()), literal("!")]),
        ty("wrong", vec![one(), literal("-")]),
        ty("longer", vec![literal("("), word(), literal(")")]),
    ];
    let of = |part| text(many(choice(vec![part])));
    let made = |seq: &[Attr], count: usize| {
        let library = Library::alone(Type {
            types: types.clone(),
            ..ty("whole", seq.to_vec())
        });
        let lowered = lowered(&library);
        let data = Put::Str("a".repeat(count));
        let made = Both::new(&library, &lowered).made_deep(&data);
        made.map(|bytes| bytes.len())
    };
    let before = [vec![not(); 200], vec![of(one())]].concat();
    assert_eq!(made(&before, 5), Ok(5));
    assert_eq!(made(&before, 30), Err(refused(TOO_MANY)));
    let begun = [vec![not(); 200], vec![literal("a"), of(one())]].concat();
    assert_eq!(made(&begun, 5), Ok(6));
    assert_eq!(made(&begun, 30), Err(refused(TOO_MANY)));
    let within = [of(Attr::new(user("part")))];
    assert_eq!(made(&within, 20), Ok(20));
    assert_eq!(made(&within, 60), Err(refused(TOO_MANY)));
    // A letter is one piece there: each of them is looked at with each byte.
    let part = || Attr::new(user("read"));
    assert_eq!(made(&[of(part())], 100), Ok(100));
    assert_eq!(made(&[of(part())], 500), Err(refused(TOO_MANY)));
    let wrong = |count| vec![Attr::new(user("wrong")); count];
    let within = |count| [text(many(choice([wrong(count), vec![part()]].concat())))];
    assert_eq!(made(&within(10), 30), Ok(30));
    assert_eq!(made(&within(10), 150), Err(refused(TOO_MANY)));
    // As often as there are ways to write a letter, of which one does.
    let wrong = [vec![Attr::new(user("wrong")); 60], vec![one()]].concat();
    let ways = [vec![not(); 5], vec![text(many(choice(wrong)))]].concat();
    assert_eq!(made(&ways, 5), Ok(5));
    assert_eq!(made(&ways, 50), Err(refused(TOO_MANY)));
    // And for each alternative that would be longer.
    let longer = |count| [vec![word()], vec![Attr::new(user("longer")); count]].concat();
    let left = |count| [vec![not(); 200], vec![choice(longer(count))]].concat();
    assert_eq!(made(&left(5), 1), Ok(1));
    assert_eq!(made(&left(80), 1), Err(refused(TOO_MANY)));
}

/// Lengths that are guessed are counted by what each asks for: a condition
/// that has to be worked out is given that many bytes.
#[test]
fn lengths_are_guessed_for_no_longer_than_the_values_allow() {
    let made = |by: &str| {
        let mut library = indented(by, "(next.length > n + 10 ? 1 : 0) == 1");
        let whole = &mut library.roots[0];
        let block = whole.seq.remove(0);
        whole.types.push(ty("line", vec![block, literal(";")]));
        whole.seq.push(Attr {
            means: Some(Meaning::List),
            ..many(Attr::new(user("line")))
        });
        let lowered = lowered(&library);
        let words = vec![Put::Str("abc".into()); 1_000];
        Both::new(&library, &lowered).made(&Put::List(words.into()))
    };
    let why = made("0x4000_0000_0000").unwrap_err();
    assert!(why.contains(TOO_MANY), "{why}");
}

/// A character is one number, and a number holds no value: each unit of a
/// text is a piece of its own, and not one that holds others.
#[test]
fn a_number_that_holds_characters_is_no_description() {
    let means = |attr: Attr, meaning| Attr {
        means: Some(meaning),
        ..attr
    };
    let digits = Attr::new(What::Text(Text::Run {
        set: ByteSet::span(b'0', b'9'),
        min: 1,
        max: None,
    }));
    let number = |attr| means(attr, Meaning::Number { base: 10 });
    let character = |one| means(choice(vec![number(one)]), Meaning::Char);
    let refused = |library: &Library| match lower(library) {
        Ok(_) => Vec::new(),
        Err(all) => all.into_iter().map(|one| one.construct).collect(),
    };
    // Each number is a type, or is said where it stands.
    let types = |count: usize| {
        let one = |at: usize| character(Attr::new(user(&format!("t{at}"))));
        let last = ty(&format!("t{}", count - 1), vec![digits.clone()]);
        let held = (1..count).map(|at| {
            let next = many(choice(vec![one(at)]));
            ty(&format!("t{}", at - 1), vec![next])
        });
        Library::alone(Type {
            types: held.chain([last]).collect(),
            ..ty("whole", vec![text(many(choice(vec![one(0)])))])
        })
    };
    let alone = |count: usize| {
        let held = |one, _| character(many(choice(vec![one])));
        let one = (1..count).fold(character(digits.clone()), held);
        Library::alone(ty("whole", vec![text(many(choice(vec![one])))]))
    };
    assert_eq!(refused(&types(1)), [""; 0]);
    assert_eq!(refused(&alone(1)), [""; 0]);
    for count in [2, 3, 4] {
        let held = vec!["text/value inside a constant or a number"; count - 1];
        assert_eq!(refused(&types(count)), held);
        assert_eq!(
            refused(&alone(count)),
            ["text/alternative that is repeated"]
        );
    }
}

/// A description with a field that is another one.
fn holding(mut library: Library, fields: impl Fn(What) -> Vec<Attr>) -> Library {
    let text = std::mem::take(&mut library.roots[0]);
    let text = What::Composite {
        hash: library.define(text),
        args: Vec::new(),
        types: Vec::new(),
    };
    library.roots[0] = ty("whole", fields(text));
    library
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
