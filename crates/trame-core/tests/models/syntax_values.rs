//! A text as the data it writes: what each piece of it is worth, as the
//! model says, then JSON as a reader of JSON gives it and YAML as its core
//! schema says.

use std::cell::RefCell;
use std::collections::BTreeMap;

use serde_json::Value;
use trame_core::contents::{Item, Kind, NoValue, Unwritten, contents};
use trame_core::expr::parse;
use trame_core::found::Found;
use trame_core::json::found;
use trame_core::lower::{Lowered, lower};
use trame_core::model::store::{ErrorKind, parse as read_back, to_bytes};
use trame_core::model::{
    Attr, Constant, Extent, Instance, InstanceBody, Library, Meaning, Number, Param, Process,
    Repeat, Size, Text, Type, What, known,
};
use trame_core::plan::{ByteSet, Functions, most_steps, run, run_with};
use trame_core::prim::Prim;
use trame_testing::drawn::{Choices, drawn};
use trame_testing::model::{named, refused, ty, user};
use trame_testing::texts;

use crate::written::{attr as plain, many};
use trame_testing::tag;

fn means(what: What, meaning: Meaning) -> Attr {
    Attr {
        means: Some(meaning),
        ..plain(what)
    }
}

fn lit(text: &str) -> What {
    What::Magic(text.as_bytes().to_vec())
}

fn some(set: ByteSet) -> What {
    What::Text(Text::Run {
        set,
        min: 1,
        max: None,
    })
}

fn one_of(alternatives: Vec<Attr>) -> What {
    What::Text(Text::Choice(alternatives))
}

const DIGITS: ByteSet = ByteSet::span(b'0', b'9');
const LETTERS: ByteSet = ByteSet::span(b'a', b'z');
/// What a number is written with, in any base up to 16.
const OF_NUMBERS: ByteSet = DIGITS
    .and_span(b'a', b'f')
    .and_span(b'A', b'F')
    .and_bytes(b"+-.");

const DECIMAL: Meaning = Meaning::Number { base: 10 };

fn string(text: &str) -> Meaning {
    Meaning::Is(Constant::Str(text.into()))
}

/// One type, `t`, with this sequence and these types inside it.
fn holding(seq: Vec<Attr>, types: Vec<Type>) -> Library {
    Library::alone(Type {
        types,
        ..ty("t", seq)
    })
}

/// A description of text, ready to read some.
struct Syntax(Lowered);

impl Syntax {
    #[track_caller]
    fn new(library: &Library) -> Syntax {
        Syntax(lower(library).unwrap_or_else(|refused| panic!("{refused:?}")))
    }

    /// What a text is worth, as it is printed for who looks for a fault, or
    /// why it is worth nothing. `None` when it is not of the syntax.
    fn read(&self, input: &[u8]) -> Option<Result<String, &'static str>> {
        let fields = run(&self.0.plan, input).unwrap()?;
        // The same as a value that is held, and in no more bytes than the
        // steps it takes, but for those that nothing but itself takes.
        let held = |mut steps: u64| {
            let held = found(None, &self.0, &fields, input, &mut steps);
            (
                held.map(|held| (held.size() as u64, held.to_string())),
                steps,
            )
        };
        let most = 1 << 40;
        let read = match contents(&self.0, &fields, input) {
            Ok(contents) => {
                let (whole, left) = held(most);
                let (size, written) = whole.expect("it is not held");
                assert_eq!(written, contents.to_json());
                let took = most - left;
                let itself = Found::structure([]).size() as u64;
                assert!(took + itself >= size, "{took} for {size}: {written}");
                // As many as it took are enough, and one fewer is not.
                assert!(matches!(held(took), (Ok(_), 0)));
                if let Some(fewer) = took.checked_sub(1) {
                    let stopped = held(fewer);
                    assert!(matches!(stopped, (Err(Unwritten::TooMuch(_)), 0)));
                }
                Ok(format!("{contents:?}"))
            }
            Err(Unwritten::NoValue(NoValue { span, what })) => {
                let same = Unwritten::NoValue(NoValue { span, what });
                assert_eq!(held(most).0, Err(same));
                Err(what)
            }
            Err(other) => panic!("{other:?}"),
        };
        Some(read)
    }

    #[track_caller]
    fn of(&self, input: &str) -> String {
        match self.read(input.as_bytes()) {
            Some(Ok(value)) => value,
            other => panic!("{other:?}: {input}"),
        }
    }

    /// Why a text that is of the syntax has no value.
    #[track_caller]
    fn why(&self, input: &[u8]) -> &'static str {
        match self.read(input) {
            Some(Err(why)) => why,
            other => panic!("{other:?}: {}", String::from_utf8_lossy(input)),
        }
    }
}

// What a piece is worth.

#[test]
fn a_piece_is_the_constant_that_stands_for_it() {
    let float = |negative| Constant::Infinite { negative };
    for (constant, expected) in [
        (Constant::Null, "null"),
        (Constant::Bool(true), "true"),
        (Constant::Bool(false), "false"),
        (Constant::Str("é\n".into()), r#""é\n""#),
        (float(false), "inf"),
        (float(true), "-inf"),
        (Constant::NotANumber, "NaN"),
    ] {
        // With a name it is a member, and without one the whole.
        let piece = || means(lit("x"), Meaning::Is(constant.clone()));
        let alone = Syntax::new(&holding(vec![piece()], vec![]));
        assert_eq!(alone.of("x"), expected);
        let member = Syntax::new(&holding(vec![named("a", piece())], vec![]));
        assert_eq!(member.of("x"), format!(r#"{{"a":{expected}}}"#));
    }
}

#[test]
fn a_piece_is_the_number_that_its_digits_write() {
    let number = |base| {
        let digits = plain(some(OF_NUMBERS));
        let of = means(user("digits"), Meaning::Number { base });
        Syntax::new(&holding(vec![of], vec![ty("digits", vec![digits])]))
    };
    for (base, text, expected) in [
        (10, "12", "12"),
        (10, "-12", "-12"),
        (10, "+12", "12"),
        (10, "0.5", "0.5"),
        (10, "007", "7"),
        (10, "2.0", "2.0"),
        (10, "18446744073709551615", "18446744073709551615"),
        (10, "18446744073709551616", "1.8446744073709552e19"),
        (10, "-9223372036854775808", "-9223372036854775808"),
        (10, "-0", "-0.0"),
        (16, "fF", "255"),
        (16, "-10", "-16"),
        (8, "17", "15"),
        (2, "101", "5"),
        (36, "a", "10"),
    ] {
        assert_eq!(number(base).of(text), expected, "{text} in base {base}");
    }
    // What the pieces let through and no number is written as.
    let long = "f".repeat(33);
    for (base, text, why) in [
        (10, "1.2.3", "not a number in base ten"),
        (10, "a", "not a number in base ten"),
        (10, "--1", "not a number in base ten"),
        (8, "9", "a character that is no digit of its base"),
        (16, "1.5", "a character that is no digit of its base"),
        (16, "-", "a number without a digit"),
        (16, &long, "a number of more than 128 bits"),
    ] {
        let said = number(base).why(text.as_bytes());
        assert_eq!(said, why, "{text} in base {base}");
    }
}

/// Text between angle brackets, in which `\n` ends a line, `\\` is one
/// backslash and `\x2c` a character by its number.
fn quoted() -> Library {
    let hex = What::Text(Text::Run {
        set: DIGITS.and_span(b'a', b'f'),
        min: 1,
        max: Some(6),
    });
    let by_number = vec![
        plain(lit("\\x")),
        means(hex, Meaning::Number { base: 16 }),
        plain(lit(";")),
    ];
    let pieces = one_of(vec![
        plain(some(ByteSet::of(b"\\<>").inverted())),
        means(lit("\\n"), string("\n")),
        means(lit("\\\\"), string("\\")),
        means(user("by_number"), Meaning::Char),
    ]);
    let seq = vec![
        plain(lit("<")),
        many(0, means(pieces, Meaning::Text)),
        plain(lit(">")),
    ];
    holding(seq, vec![ty("by_number", by_number)])
}

#[test]
fn a_text_has_what_its_pieces_stand_for() {
    let text = Syntax::new(&quoted());
    for (written, expected) in [
        ("<>", r#""""#),
        ("<abc>", r#""abc""#),
        (r"<\n>", r#""\n""#),
        (r"<a\nb\\n>", r#""a\nb\\n""#),
        (r"<\x41;\x1f600;b>", r#""A😀b""#),
        ("<été\\n>", r#""été\n""#),
        // The two halves of one character, as UTF-16 writes it.
        (r"<\xd83d;\xde00;>", r#""😀""#),
    ] {
        assert_eq!(text.of(written), expected, "{written}");
    }
    let half = "half a character of UTF-16 alone";
    for written in [
        r"<\xd83d;>",
        r"<\xde00;>",
        r"<\xd83d;a>",
        r"<\xd83d;\n>",
        r"<\xd83d;\x41;>",
        r"<\xd83d;\xd83d;\xde00;>",
        r"<\xde00;\xd83d;>",
    ] {
        assert_eq!(text.why(written.as_bytes()), half, "{written}");
    }
    let none = "a number that no character has";
    assert_eq!(text.why(br"<\x110000;>"), none);
    // Bytes that are not text, alone, among pieces, and cut by one.
    for written in [&b"<\xff>"[..], b"<\\n\xff\\n>", b"<\xc3\\n\xa9>"] {
        assert_eq!(text.why(written), "text that is not UTF-8");
    }
}

#[test]
fn a_character_alone_is_a_text() {
    let digits = means(some(DIGITS), DECIMAL);
    let seq = vec![means(user("code"), Meaning::Char)];
    let code = ty("code", vec![plain(lit("#")), digits]);
    let character = Syntax::new(&holding(seq, vec![code]));
    assert_eq!(character.of("#233"), r#""é""#);
    assert_eq!(character.why(b"#55357"), "half a character of UTF-16 alone");
    assert_eq!(
        character.why(b"#4294967361"),
        "a number that no character has"
    );
}

/// Numbers after one another, each before a comma, as this.
fn numbers(meaning: Meaning) -> Library {
    let each = vec![means(some(DIGITS), DECIMAL), plain(lit(","))];
    let all = Attr {
        means: Some(meaning),
        ..many(0, plain(user("each")))
    };
    holding(vec![all], vec![ty("each", each)])
}

#[test]
fn a_list_holds_the_values_in_it_in_order() {
    let list = Syntax::new(&numbers(Meaning::List));
    assert_eq!(list.of(""), "[]");
    assert_eq!(list.of("1,"), "[1]");
    assert_eq!(list.of("3,1,2,1,"), "[3,1,2,1]");
}

/// Members in braces: letters, a colon, then a number or members again.
fn members(key: fn(What) -> Attr) -> Library {
    let value = one_of(vec![
        means(some(DIGITS), DECIMAL),
        means(user("members"), Meaning::Map),
    ]);
    let member = vec![key(some(LETTERS)), plain(lit(":")), plain(value)];
    let members = vec![
        plain(lit("{")),
        many(0, plain(user("member"))),
        plain(lit("}")),
    ];
    let types = vec![ty("member", member), ty("members", members)];
    holding(vec![means(user("members"), Meaning::Map)], types)
}

#[test]
fn a_map_holds_the_values_in_it_two_by_two() {
    let map = Syntax::new(&members(|key| means(key, Meaning::Text)));
    assert_eq!(map.of("{}"), "{}");
    assert_eq!(map.of("{a:1b:{c:2d:{}}}"), r#"{"a":1,"b":{"c":2,"d":{}}}"#);
    // A key that comes twice is there twice.
    assert_eq!(map.of("{a:1a:2}"), r#"{"a":1,"a":2}"#);
}

// Names.

/// Words, each after a comma, in a structure with a name before them.
fn words() -> Library {
    let word = || named("word", plain(some(LETTERS)));
    let next = vec![plain(lit(",")), word()];
    let count = named("count", means(some(DIGITS), DECIMAL));
    let some = named("some", plain(user("words")));
    let words = vec![plain(lit(":")), many(0, plain(user("next"))), count];
    holding(
        vec![many(0, plain(user("next"))), some],
        vec![ty("next", next), ty("words", words)],
    )
}

#[test]
fn a_name_that_may_come_several_times_is_a_list() {
    let words = Syntax::new(&words());
    // As many as there are, one included, where the first of them is.
    assert_eq!(
        words.of(",a,b:,c,d,e3"),
        r#"{"word":["a","b"],"some":{"word":["c","d","e"],"count":3}}"#
    );
    assert_eq!(
        words.of(",a:,b1"),
        r#"{"word":["a"],"some":{"word":["b"],"count":1}}"#
    );
    // Where there is none, there is no list.
    assert_eq!(words.of(":0"), r#"{"some":{"count":0}}"#);
    // Two that follow each other, with nothing that repeats.
    let one = || plain(user("one"));
    let library = holding(
        vec![one(), plain(lit(",")), one()],
        vec![ty("one", vec![named("word", plain(some(LETTERS)))])],
    );
    assert_eq!(Syntax::new(&library).of("a,b"), r#"{"word":["a","b"]}"#);
}

#[test]
fn elements_of_several_sorts_are_each_what_they_are() {
    let either = one_of(vec![
        means(some(DIGITS), DECIMAL),
        means(some(LETTERS), Meaning::Text),
        means(lit("-"), Meaning::Is(Constant::Null)),
    ]);
    let library = holding(vec![many(0, named("one", plain(either)))], Vec::new());
    assert_eq!(
        Syntax::new(&library).of("1a2--bc34"),
        r#"{"one":[1,"a",2,null,null,"bc",34]}"#
    );
}

/// [`Syntax::read`] holds each against the steps it takes.
#[test]
fn what_holding_a_list_takes_is_counted() {
    // Elements that follow each other, bytes then numbers of a text.
    let bytes = Attr {
        repeat: Some(Repeat::ToEnd),
        ..named("one", plain(What::Number(Number::Exact(Prim::U8))))
    };
    let bytes = Syntax::new(&holding(vec![bytes], Vec::new()));
    assert_eq!(bytes.of(&"!".repeat(1000)).matches("33").count(), 1000);
    let numbers = Syntax::new(&numbers(Meaning::List));
    assert_eq!(numbers.of(&"7,".repeat(1000)).matches('7').count(), 1000);
    // Structures that follow each other, each of one that holds a number.
    let number = named("n", plain(What::Number(Number::Exact(Prim::U8))));
    let within = ty("within", vec![number]);
    let one = ty("one", vec![named("in", plain(user("within")))]);
    let all = Attr {
        repeat: Some(Repeat::ToEnd),
        ..named("all", plain(user("one")))
    };
    let structures = Syntax::new(&holding(vec![all], vec![one, within]));
    let read = structures.of(&"!".repeat(1000));
    assert_eq!(read.matches(r#"{"in":{"n":33}}"#).count(), 1000);
    // The list of a name that may come several times, whose one element
    // holds such a list and nothing else.
    let one = vec![
        plain(lit("(")),
        many(0, plain(user("next"))),
        plain(lit(")")),
    ];
    let next = ty("next", vec![named("one", plain(user("one")))]);
    let one = Syntax::new(&holding(one.clone(), vec![ty("one", one), next]));
    let deep = 60;
    let written = "(".repeat(deep) + &")".repeat(deep);
    assert_eq!(one.of(&written).matches("\"one\":[").count(), deep - 1);
}

#[test]
fn a_piece_inside_a_meaning_has_no_name() {
    // What is chosen has the name of the choice, but what it is made of.
    let escaped = one_of(vec![means(lit("\\n"), string("\n")), plain(some(LETTERS))]);
    let choice = one_of(vec![
        means(escaped, Meaning::Text),
        means(some(DIGITS), DECIMAL),
    ]);
    let library = holding(vec![named("one", plain(choice))], Vec::new());
    let read = Syntax::new(&library);
    let all = ["\\n", "ab", "12"].map(|text| read.of(text));
    assert_eq!(all, [r#"{"one":"\n"}"#, r#"{"one":"ab"}"#, r#"{"one":12}"#]);
}

/// Two words, the first of them in three bytes that are xored with 0x20.
#[test]
fn a_text_in_other_bytes_is_read_there() {
    let hidden = Attr {
        extent: Some(Extent::Sized {
            size: Size::Bytes(parse("3").unwrap()),
            terminator: None,
            pad_right: None,
        }),
        process: Some(Process::Xor(parse("0x20").unwrap())),
        ..named("hidden", plain(user("word")))
    };
    let library = holding(
        vec![hidden, named("shown", plain(user("word")))],
        vec![ty("word", vec![means(some(LETTERS), Meaning::Text)])],
    );
    let read = Syntax::new(&library);
    assert_eq!(read.of("ABCdef"), r#"{"hidden":"abc","shown":"def"}"#);
}

#[test]
fn what_has_the_same_name_is_gathered_from_wherever_it_is() {
    // `a` and `b` in any order, and structures among them.
    let digits = || named("n", means(some(DIGITS), DECIMAL));
    let inside = vec![
        plain(lit("(")),
        many(0, plain(user("one"))),
        plain(lit(")")),
    ];
    let one = vec![plain(one_of(vec![
        named("word", plain(some(LETTERS))),
        digits(),
        named("inside", plain(user("inside"))),
    ]))];
    let library = holding(
        vec![many(0, plain(user("one"))), named("end", plain(lit(".")))],
        vec![ty("one", one), ty("inside", inside)],
    );
    let read = Syntax::new(&library);
    assert_eq!(
        read.of("1a2(3b4)c(d)."),
        concat!(
            r#"{"n":[1,2],"word":["a","c"],"#,
            r#""inside":[{"n":[3,4],"word":["b"]},{"word":["d"]}],"end":"."}"#
        )
    );
}

#[test]
fn a_structure_that_holds_one_value_is_that_value() {
    // Whatever way leads to it, and however deep.
    let value = one_of(vec![
        means(some(DIGITS), DECIMAL),
        means(some(LETTERS), Meaning::Text),
        plain(user("inside")),
    ]);
    let inside = vec![plain(lit("(")), plain(user("value")), plain(lit(")"))];
    let library = holding(
        vec![
            plain(user("value")),
            many(0, named("more", plain(user("value")))),
        ],
        vec![
            ty("value", vec![plain(value.clone())]),
            ty("inside", inside.clone()),
        ],
    );
    // Beside a name, a value without one has no place.
    let expected = ["t: text/value without a name beside a name"];
    assert_eq!(refused(&library), expected);
    let library = holding(
        vec![many(0, named("more", plain(user("value"))))],
        vec![ty("value", vec![plain(value)]), ty("inside", inside)],
    );
    let values = Syntax::new(&library);
    assert_eq!(values.of("1((a))(2)"), r#"{"more":[1,"a",2]}"#);
}

#[test]
fn what_a_piece_means_does_not_change_what_expressions_say_of_it() {
    // Its length is that of what is written.
    let three = Attr {
        cond: Some(parse("word.length == 3").unwrap()),
        ..named("mark", plain(lit("!")))
    };
    let word = named("word", means(some(DIGITS), DECIMAL));
    let mark = plain(one_of(vec![three, plain(lit("?"))]));
    let read = Syntax::new(&holding(vec![word, mark], vec![]));
    assert_eq!(read.of("012!"), r#"{"word":12,"mark":"!"}"#);
    assert_eq!(read.of("012?"), r#"{"word":12}"#);
    assert_eq!(read.read(b"12!"), None);
}

// What is refused.

#[test]
fn values_that_nothing_says_the_place_of_are_refused() {
    let digits = || means(some(DIGITS), DECIMAL);
    let of = |seq: Vec<Attr>| refused(&holding(seq, vec![]));
    let maybe = |attr: Attr| plain(one_of(vec![attr, plain(lit(""))]));
    // Two, any number of them, and one that may be missing.
    let several = ["t: text/values without a name"];
    assert_eq!(of(vec![digits(), plain(lit(",")), digits()]), several);
    assert_eq!(of(vec![many(0, plain(one_of(vec![digits()])))]), several);
    assert_eq!(of(vec![maybe(digits())]), several);
    let beside = ["t: text/value without a name beside a name"];
    let word = || named("word", plain(some(LETTERS)));
    assert_eq!(of(vec![word(), digits()]), beside);
    assert_eq!(of(vec![maybe(digits()), word()]), beside);
    // The same in a structure that is not the first.
    let two = ty("two", vec![digits(), plain(lit(",")), digits()]);
    let library = holding(vec![named("x", plain(user("two")))], vec![two]);
    assert_eq!(refused(&library), ["t/x: text/values without a name"]);
}

#[test]
fn a_type_that_computes_something_is_a_structure() {
    let instance = |id: &str| Instance {
        id: id.into(),
        body: InstanceBody::Value {
            value: parse("1").unwrap(),
            cond: None,
            enum_name: None,
            evidence: None,
        },
    };
    let mut library = holding(vec![means(some(DIGITS), DECIMAL)], vec![]);
    library.roots[0].instances.push(instance("one"));
    let beside = ["t: text/value without a name beside a name"];
    assert_eq!(refused(&library), beside);
}

#[test]
fn pieces_that_do_not_make_what_they_mean_are_refused() {
    let digits = || means(some(DIGITS), DECIMAL);
    let letters = || means(some(LETTERS), Meaning::Text);
    let inside = |meaning: Meaning, seq: Vec<Attr>| {
        let library = holding(vec![means(user("of"), meaning)], vec![ty("of", seq)]);
        match lower(&library) {
            Ok(_) => Vec::new(),
            Err(_) => refused(&library),
        }
    };
    let pairs = ["t/_unnamed0: text/map whose pieces are not two by two"];
    assert_eq!(inside(Meaning::Map, vec![digits()]), pairs);
    assert_eq!(
        inside(Meaning::Map, vec![many(0, plain(one_of(vec![digits()])))]),
        pairs
    );
    let three = vec![letters(), digits(), letters()];
    assert_eq!(inside(Meaning::Map, three.clone()), pairs);
    assert_eq!(inside(Meaning::Map, vec![letters(), digits()]), [""; 0]);
    // A list holds as many as there are.
    assert_eq!(inside(Meaning::List, three), [""; 0]);
    let named_inside = ["t/_unnamed0: text/name inside a piece that has a meaning"];
    for meaning in [Meaning::List, Meaning::Map, Meaning::Text, DECIMAL] {
        let seq = vec![named("a", plain(some(DIGITS)))];
        assert_eq!(inside(meaning, seq), named_inside);
    }
    let no_text = ["t/_unnamed0: text/value that is no text inside a text"];
    assert_eq!(inside(Meaning::Text, vec![digits()]), no_text);
    assert_eq!(inside(Meaning::Text, vec![letters()]), no_text);
    let null = means(lit("~"), Meaning::Is(Constant::Null));
    assert_eq!(inside(Meaning::Text, vec![null]), no_text);
    let no_character = ["t/_unnamed0: text/character that is not one number"];
    let no_number = [
        vec![],
        vec![letters()],
        vec![digits(), plain(lit(",")), digits()],
    ];
    for seq in no_number {
        let seq = [vec![plain(some(ByteSet::of(b"#")))], seq].concat();
        assert_eq!(inside(Meaning::Char, seq), no_character);
    }
    let constant = ["t/_unnamed0: text/value inside a constant or a number"];
    for meaning in [Meaning::Is(Constant::Null), DECIMAL] {
        assert_eq!(inside(meaning, vec![digits()]), constant);
    }
}

#[test]
fn a_meaning_that_is_said_where_it_cannot_be_is_refused() {
    let digits = |base| means(some(DIGITS), Meaning::Number { base });
    let of = |attr: Attr| refused(&holding(vec![attr], vec![]));
    for base in [0, 1, 37] {
        let expected = format!("t/_unnamed0: text/number in base {base}");
        assert_eq!(of(digits(base)), [expected]);
    }
    let when = Attr {
        cond: Some(parse("1 == 1").unwrap()),
        ..digits(10)
    };
    let expected = ["t/_unnamed0: text/meaning of a field that has an if"];
    assert_eq!(of(when), expected);
    // Said in a type that reads anything else.
    let byte = named("byte", plain(What::Number(Number::Exact(Prim::U8))));
    let library = holding(vec![digits(10), byte], vec![]);
    let outside = ["t/_unnamed0: text/meaning outside a text"];
    assert_eq!(refused(&library), outside);
    // Its text would have to be decoded first.
    let mut library = holding(vec![digits(10)], vec![]);
    for (encoding, taken) in [("ASCII", true), ("utf-8", true), ("ISO-8859-1", false)] {
        library.roots[0].encoding = Some(encoding.into());
        let expected = ["t/_unnamed0: text/meaning in an encoding other than UTF-8"];
        match lower(&library) {
            Ok(_) => assert!(taken, "{encoding}"),
            Err(_) => {
                assert!(!taken, "{encoding}");
                assert_eq!(refused(&library), expected);
            }
        }
    }
}

#[test]
fn a_type_given_a_number_reads_the_same_values() {
    // A parameter changes the rule that is written, not what it means.
    let param = Param {
        id: "n".into(),
        ty: None,
        enum_name: None,
    };
    let least = Attr {
        repeat: Some(Repeat::Times(parse("n").unwrap())),
        ..plain(lit(" "))
    };
    let line = Type {
        params: vec![param],
        ..ty(
            "line",
            vec![least, means(some(DIGITS), DECIMAL), plain(lit("\n"))],
        )
    };
    let of = |n: &str| What::User {
        path: vec!["line".into()],
        args: vec![parse(n).unwrap()],
    };
    let all = Attr {
        means: Some(Meaning::List),
        ..many(0, plain(one_of(vec![plain(of("2")), plain(of("4"))])))
    };
    let lines = Syntax::new(&holding(vec![all], vec![line]));
    assert_eq!(lines.of("  1\n    2\n  3\n"), "[1,2,3]");
}

/// A type that a function reads is a value of the text as any other, and
/// what is said there of where it stands is said from the first structure.
#[test]
fn a_type_that_a_function_reads_stands_in_a_text() {
    let other = || plain(user("other"));
    let end = || plain(some(ByteSet::of(b";")));
    let list = Attr {
        means: Some(Meaning::List),
        ..many(0, other())
    };
    let seq = vec![
        named("one", other()),
        plain(lit(",")),
        many(0, plain(user("row"))),
        plain(lit(",")),
        named("only", plain(user("only"))),
        plain(lit(",")),
        named("list", list),
    ];
    let types = vec![
        ty("row", vec![named("x", other()), end()]),
        ty("only", vec![other(), end()]),
    ];
    let mut library = holding(seq, types);
    library.roots[0].opaque_types = true;
    // Both what it means and what it may name are kept.
    assert_eq!(read_back(&to_bytes(&library)).as_ref(), Ok(&library));
    let functions = Functions::new().with_type("other", |_| {
        Ok(Box::new(|bytes: &[u8]| {
            let digit = bytes.first().filter(|byte| byte.is_ascii_digit());
            let digit = digit.ok_or("no digit")? - b'0';
            let found = Found::structure([("v", Found::int(digit)), ("me", Found::path("v"))]);
            Ok((1, found))
        }))
    });
    let lowered = lower(&library).unwrap_or_else(|refused| panic!("{refused:?}"));
    let read = |input: &str| {
        let steps = most_steps(input.len());
        let read = run_with(&lowered.plan, input.as_bytes(), steps, &functions).0;
        let fields = read.unwrap().expect("no match");
        let contents = contents(&lowered, &fields, input.as_bytes());
        contents.unwrap().to_json()
    };
    let one = |v: u8, way: &str| format!(r#"{{"v":{v},"me":{{"path":"{way}/v"}}}}"#);
    assert_eq!(
        read("1,2;3;,4;,56"),
        format!(
            r#"{{"one":{},"x":[{},{}],"only":{},"list":[{},{}]}}"#,
            one(1, "one"),
            one(2, "x/0"),
            one(3, "x/1"),
            one(4, "only"),
            one(5, "list/0"),
            one(6, "list/1"),
        )
    );
}

// What is kept of it.

#[test]
fn a_meaning_is_stored_under_a_tag_of_its_own() {
    let word = |number: u64| number.to_le_bytes().to_vec();
    let infinite = |negative| Meaning::Is(Constant::Infinite { negative });
    let none = holding(vec![plain(lit("xyz"))], vec![]);
    let without = to_bytes(&none);
    // Where the field starts: its absent name, then its three bytes.
    let field = [vec![0, 0], word(3), b"xyz".to_vec()].concat();
    let starts = |at: &usize| without[*at..].starts_with(&field);
    let at = (0..without.len()).find(starts).expect("the field");
    let mut hashes = vec![none.hash()];
    for (meaning, expected) in [
        (Meaning::Is(Constant::Null), vec![2, 0, 0]),
        (Meaning::Is(Constant::Bool(false)), vec![2, 0, 1, 0]),
        (Meaning::Is(Constant::Bool(true)), vec![2, 0, 1, 1]),
        (string("é"), [vec![2, 0, 2], word(2), "é".into()].concat()),
        (infinite(false), vec![2, 0, 3, 0]),
        (infinite(true), vec![2, 0, 3, 1]),
        (Meaning::Is(Constant::NotANumber), vec![2, 0, 4]),
        (DECIMAL, [vec![2, 1], word(10)].concat()),
        (Meaning::Text, vec![2, 2]),
        (Meaning::Char, vec![2, 3]),
        (Meaning::List, vec![2, 4]),
        (Meaning::Map, vec![2, 5]),
    ] {
        let library = holding(vec![means(lit("xyz"), meaning)], vec![]);
        let bytes = to_bytes(&library);
        let written = [&without[..at], &expected, &without[at..]].concat();
        assert_eq!(bytes, written);
        assert_eq!(read_back(&bytes), Ok(library.clone()));
        // Cut anywhere, it is not read.
        for cut in at..bytes.len() {
            assert!(read_back(&bytes[..cut]).is_err(), "{cut}");
        }
        hashes.push(library.hash());
    }
    let count = hashes.len();
    hashes.sort_unstable();
    hashes.dedup();
    assert_eq!(hashes.len(), count, "two meanings with one hash");
    // What no writer writes.
    let refused = |tags: &[u8]| {
        let bytes = [&without[..at], tags, &without[at..]].concat();
        read_back(&bytes).expect_err("it is read").kind
    };
    let unknown = |what, tag| ErrorKind::Tag { what, tag };
    assert_eq!(refused(&[2, 6]), unknown("a meaning", 6));
    assert_eq!(refused(&[2, 0, 5]), unknown("a constant", 5));
    let wide = [vec![2, 1], word(1 << 32)].concat();
    assert_eq!(refused(&wide), ErrorKind::Length(1 << 32));
}

// JSON, next to what `serde_json` makes of the same bytes.

fn json() -> Syntax {
    Syntax::new(&known::json())
}

/// Whether two readers gave the same value: whole numbers and floats are
/// told apart, and floats are compared to the bit. Of a name that comes
/// several times in an object, `serde_json` keeps the last.
fn same(ours: Item, theirs: &Value) -> bool {
    match (ours.kind(), theirs) {
        (Kind::Null, Value::Null) => true,
        (Kind::Bool(one), Value::Bool(other)) => one == *other,
        (Kind::Int(one), Value::Number(other)) => other.as_i128() == Some(one),
        (Kind::Float(one), Value::Number(other)) => {
            let other = other.as_f64().filter(|_| other.is_f64());
            other.map(f64::to_bits) == Some(one.to_bits())
        }
        (Kind::Str(one), Value::String(other)) => one == other,
        (Kind::List(ours), Value::Array(theirs)) => {
            ours.len() == theirs.len() && ours.zip(theirs).all(|(one, other)| same(one, other))
        }
        (Kind::Map(ours), Value::Object(theirs)) => {
            let ours: BTreeMap<_, _> = ours.map(|(key, value)| (key.as_str(), value)).collect();
            let alike = |(key, value): (&Option<&str>, &Item)| {
                let other = key.and_then(|key| theirs.get(key));
                other.is_some_and(|other| same(*value, other))
            };
            ours.len() == theirs.len() && ours.iter().all(alike)
        }
        _ => false,
    }
}

/// How many texts were read and refused, by both readers alike.
#[derive(Default)]
struct Alike {
    read: usize,
    refused: usize,
}

impl Alike {
    /// Both read a text as the same value, or both refuse it.
    #[track_caller]
    fn add(&mut self, json: &Syntax, input: &[u8]) {
        let theirs = serde_json::from_slice::<Value>(input);
        let fields = run(&json.0.plan, input).unwrap();
        let ours = fields
            .as_ref()
            .map(|fields| contents(&json.0, fields, input));
        let shown = String::from_utf8_lossy(input);
        match (ours, theirs) {
            (Some(Ok(ours)), Ok(theirs)) => {
                assert!(same(ours.root(), &theirs), "{ours:?} and {theirs}: {shown}");
                self.read += 1;
            }
            (None | Some(Err(Unwritten::NoValue(_))), Err(_)) => self.refused += 1,
            (ours, theirs) => panic!("{ours:?} and {theirs:?}: {shown}"),
        }
    }
}

impl Syntax {
    /// Both read alike the texts that are drawn, and one in ten at least is
    /// read, and one in ten refused.
    #[track_caller]
    fn alike(&self, cases: u32, choices: usize, text: impl Fn(&mut Choices) -> Vec<u8>) {
        let alike = RefCell::new(Alike::default());
        drawn(cases, choices, |c| alike.borrow_mut().add(self, &text(c)));
        let Alike { read, refused } = alike.into_inner();
        let enough = cases as usize / 10;
        assert!(read > enough && refused > enough, "{read} and {refused}");
    }
}

#[test]
fn json_is_the_data_it_writes() {
    let json = json();
    for text in [
        r#"{"a":1,"b":[2,3]}"#,
        "{}",
        "[]",
        "null",
        "true",
        "false",
        "0",
        "-12",
        r#""""#,
        r#"[[],{},[{}],{"a":[]}]"#,
        "[1.5,1e300,0.0001,-0.0]",
    ] {
        assert_eq!(json.of(text), text);
    }
    assert_eq!(json.of(" [ 1 ,\r\n\t2 ] "), "[1,2]");
    assert_eq!(
        json.of(r#"["\"\\\/\b\f\n\r\t"]"#),
        r#"["\"\\/\u0008\u000c\n\r\t"]"#
    );
    assert_eq!(json.of(r#""a\u00E9\u0000b""#), r#""aé\u0000b""#);
}

#[test]
fn json_is_read_as_the_examples_of_its_standard_say() {
    // RFC 8259, section 13, and section 7 for the character.
    let image = r#"
      {
        "Image": {
            "Width":  800,
            "Height": 600,
            "Title":  "View from 15th Floor",
            "Thumbnail": {
                "Url":    "http://www.example.com/image/481989943",
                "Height": 125,
                "Width":  100
            },
            "Animated" : false,
            "IDs": [116, 943, 234, 38793]
          }
      }"#;
    let data = concat!(
        r#"{"Image":{"Width":800,"Height":600,"Title":"View from 15th Floor","#,
        r#""Thumbnail":{"Url":"http://www.example.com/image/481989943","#,
        r#""Height":125,"Width":100},"Animated":false,"#,
        r#""IDs":[116,943,234,38793]}}"#
    );
    let places = r#"
      [
        {
           "precision": "zip",
           "Latitude":  37.7668,
           "Longitude": -122.3959,
           "City":      "SAN FRANCISCO"
        },
        {
           "precision": "zip",
           "Latitude":  37.371991,
           "Longitude": -122.026020,
           "City":      "SUNNYVALE"
        }
      ]"#;
    let cities = concat!(
        r#"[{"precision":"zip","Latitude":37.7668,"Longitude":-122.3959,"#,
        r#""City":"SAN FRANCISCO"},{"precision":"zip","Latitude":37.371991,"#,
        r#""Longitude":-122.02602,"City":"SUNNYVALE"}]"#
    );
    let json = json();
    for (text, expected) in [
        (image, data),
        (places, cities),
        (r#""Hello world!""#, r#""Hello world!""#),
        ("42", "42"),
        ("true", "true"),
        (r#""\uD834\uDD1E""#, r#""𝄞""#),
    ] {
        assert_eq!(json.of(text), expected);
        Alike::default().add(&json, text.as_bytes());
    }
}

#[tag(drawn)]
#[test]
fn json_of_every_test_is_read_as_serde_json_reads_it() {
    let json = json();
    let mut known = Alike::default();
    for input in texts::JSON.known() {
        known.add(&json, &input);
    }
    assert_eq!((known.read, known.refused), (18, 32));
    json.alike(3000, 120, |c| texts::JSON.near(c));
}

/// From 1 to `most` of these pieces.
fn made_of(c: &mut Choices, most: usize, pieces: &[&[u8]]) -> Vec<u8> {
    let count = 1 + c.below(most);
    let pieces = (0..count).map(|_| c.pick(pieces));
    pieces.collect::<Vec<_>>().concat()
}

#[tag(drawn)]
#[test]
fn numbers_of_json_are_those_of_serde_json_to_the_bit() {
    let json = json();
    let pieces: [&[u8]; 20] = [
        b"0", b"1", b"2", b"3", b"4", b"5", b"6", b"7", b"8", b"9", b"0000", b"9007", b"-", b"+",
        b".", b".", b"e", b"E-", b"e2", b"e-30",
    ];
    // Most are no number, and what is one goes from the smallest floats to
    // past the largest.
    json.alike(5000, 15, |c| made_of(c, 14, &pieces));
    // At the edges of 64 bits and of floats.
    let mut edges = Alike::default();
    for text in [
        "9223372036854775807",
        "9223372036854775808",
        "18446744073709551615",
        "18446744073709551616",
        "-9223372036854775808",
        "-9223372036854775809",
        "-0",
        "-0.0",
        "0e999",
        "1.7976931348623157e308",
        "1.7976931348623159e308",
        "5e-324",
        "2e-324",
        "9007199254740993",
        "9007199254740993.0",
        "0.1000000000000000055511151231257827021181583404541015625",
        "123456789012345678901234567890123456789012345678901234567890",
        "1e-999999999999999999999",
        "1e999999999999999999999",
    ] {
        edges.add(&json, text.as_bytes());
    }
    assert_eq!((edges.read, edges.refused), (17, 2));
    assert_eq!(json.why(b"[1e999]"), "a number too large for a float");
}

#[tag(drawn)]
#[test]
fn strings_of_json_are_those_of_serde_json() {
    let json = json();
    let pieces: [&[u8]; 20] = [
        b"a",
        b"bcd",
        "é".as_bytes(),
        "😀".as_bytes(),
        b"\\n",
        b"\\\\",
        b"\\\"",
        b"\\/",
        b"\\u0041",
        b"\\u00e9",
        b"\\u0000",
        b"\\uD83D",
        b"\\ude00",
        b"\\ud83d\\ude00",
        b"\\u20AC",
        b"\\",
        b"\"",
        b"\n",
        b"\xc3",
        b"\xa9",
    ];
    // Half characters, bytes that are not UTF-8, quotes too many.
    json.alike(5000, 8, |c| {
        [b"\"", &made_of(c, 7, &pieces)[..], b"\""].concat()
    });
    // The first and the last character that take two halves.
    let (first, last) = ('\u{10000}', '\u{10ffff}');
    assert_eq!(
        json.of(r#"["\ud800\udc00\uDBFF\uDFFF"]"#),
        format!("[\"{first}{last}\"]")
    );
    let half = "half a character of UTF-16 alone";
    assert_eq!(json.why(br#"["\ud800\ue000"]"#), half);
    assert_eq!(json.why(br#"["\ud800\udbff"]"#), half);
    assert_eq!(json.why(br#"["\ud83d"]"#), half);
    assert_eq!(json.why(br#"{"\ude00":1}"#), half);
    assert_eq!(json.why(b"[\"\xc3\"]"), "text that is not UTF-8");
}

/// What an engine gives always holds together. Fields that do not are not
/// taken for data, whatever is missing.
#[test]
fn fields_that_are_not_those_of_the_text_are_refused() {
    let json = json();
    let text = br#"{"a":1,"b":[true,"c\n"]}"#;
    let fields = run(&json.0.plan, text).unwrap().unwrap();
    let mut said = Vec::new();
    for out in 0..fields.spans.len() {
        let mut fields = fields.clone();
        let gone = 1 + fields.spans[out].inside;
        for (at, span) in fields.spans.iter_mut().enumerate().take(out) {
            if out <= at + span.inside as usize {
                span.inside -= gone;
            }
        }
        fields.spans.drain(out..out + gone as usize);
        said.push(match contents(&json.0, &fields, text) {
            Ok(data) => format!("{data:?}"),
            Err(why) => why.to_string(),
        });
    }
    let pair = "field 7: a key without its value";
    assert_eq!(
        said,
        [
            "field 0: not one value",
            pair,
            pair,
            pair,
            "field 4: a key without its value",
            r#"{"a":1,"b":["c\n"]}"#,
            r#"{"a":1,"b":[true]}"#,
            r#"{"a":1,"b":[true,"c\\n"]}"#,
        ]
    );
}

#[test]
fn a_name_that_comes_twice_in_json_is_kept_twice() {
    let json = json();
    let text = r#"{"a":1,"b":2,"a":{"a":3}}"#;
    assert_eq!(json.of(text), text);
    let fields = run(&json.0.plan, text.as_bytes()).unwrap().unwrap();
    let data = contents(&json.0, &fields, text.as_bytes()).unwrap();
    let last = data.root().get("a").and_then(|last| last.get("a"));
    assert_eq!(last.and_then(Item::as_int), Some(3));
}

// YAML, as its core schema says.

fn yaml() -> Syntax {
    Syntax::new(&known::yaml())
}

#[test]
fn a_scalar_of_yaml_is_what_the_core_schema_says() {
    let yaml = yaml();
    for (written, expected) in [
        // Null, and what is missing.
        ("null", "null"),
        ("Null", "null"),
        ("NULL", "null"),
        ("~", "null"),
        ("nULL", r#""nULL""#),
        ("nullable", r#""nullable""#),
        ("null x", r#""null x""#),
        ("~x", r#""~x""#),
        ("true", "true"),
        ("True", "true"),
        ("TRUE", "true"),
        ("false", "false"),
        ("False", "false"),
        ("FALSE", "false"),
        ("tRue", r#""tRue""#),
        // No truth since 1.2.
        ("yes", r#""yes""#),
        ("off", r#""off""#),
        ("0", "0"),
        ("12", "12"),
        ("+12", "12"),
        ("-12", "-12"),
        ("012", "12"),
        ("0o14", "12"),
        ("0xC", "12"),
        ("0xfF", "255"),
        ("18446744073709551616", "1.8446744073709552e19"),
        // What looks like one of these and is not.
        ("0o18", r#""0o18""#),
        ("0x", r#""0x""#),
        ("0xfg", r#""0xfg""#),
        ("-0x1", r#""-0x1""#),
        ("0b1", r#""0b1""#),
        ("1_000", r#""1_000""#),
        ("1 000", r#""1 000""#),
        ("2024-01-01", r#""2024-01-01""#),
        ("12:30", r#""12:30""#),
        ("+", r#""+""#),
        ("--", r#""--""#),
        ("1.5", "1.5"),
        ("1.", "1.0"),
        (".5", "0.5"),
        ("-.5", "-0.5"),
        ("12e03", "12000.0"),
        ("-2E+05", "-200000.0"),
        ("1.e1", "10.0"),
        (".", r#"".""#),
        (".e1", r#"".e1""#),
        ("1e", r#""1e""#),
        ("1.2.3", r#""1.2.3""#),
        (".inf", "inf"),
        ("-.Inf", "-inf"),
        ("+.INF", "inf"),
        (".iNF", r#"".iNF""#),
        (".nan", "NaN"),
        (".NaN", "NaN"),
        (".NAN", "NaN"),
        ("+.nan", r#""+.nan""#),
        // Text, up to where it ends.
        ("a b  c", r#""a b  c""#),
        ("a#b", r#""a#b""#),
        ("a # b", r#""a""#),
        ("12 # b", "12"),
        ("12  ", "12"),
        ("12 a", r#""12 a""#),
        ("http://a.b:80/c", r#""http://a.b:80/c""#),
        ("::a", r#""::a""#),
        ("-a", r#""-a""#),
        ("?a", r#""?a""#),
        ("a, b [c] {d} & e", r#""a, b [c] {d} & e""#),
        ("it's \"so\"", r#""it's \"so\"""#),
        ("été", r#""été""#),
        // Between quotes it is text whatever it says.
        ("'12'", r#""12""#),
        ("\"null\"", r#""null""#),
        ("''", r#""""#),
        ("'it''s'", r#""it's""#),
        ("''''", r#""'""#),
        (r"'a\n'", r#""a\\n""#),
        ("'a: b # c'", r#""a: b # c""#),
        (r#""""#, r#""""#),
        (r#""a\tb\\""#, r#""a\tb\\""#),
        (r#""\"\/\ \n\r""#, r#""\"/ \n\r""#),
        (r#""\x41\u00e9\U0001f600""#, r#""Aé😀""#),
        (r#""\ud83d\ude00""#, r#""😀""#),
        (r#""\_\N\L\P""#, "\"\u{a0}\u{85}\u{2028}\u{2029}\""),
        (
            r#""\0\a\b\v\f\e""#,
            r#""\u0000\u0007\u0008\u000b\u000c\u001b""#,
        ),
        ("\"\\\t\"", r#""\t""#),
    ] {
        // As the value of a key, as an item, and before a comment.
        for text in [
            format!("a: {written}\n"),
            format!("a: {written}"),
            format!("a:\t{written}\t\r\n"),
            format!("a: {written} # b\n"),
        ] {
            let read = format!(r#"{{"a":{expected}}}"#);
            assert_eq!(yaml.of(&text), read, "{text:?}");
        }
        let items = format!("- {written}\n-   {written}\n");
        assert_eq!(yaml.of(&items), format!("[{expected},{expected}]"));
        // Alone in its document.
        for text in [
            written.to_string(),
            format!("{written}\t\r\n"),
            format!("---\n# a\n\n{written} # b\n\n#"),
        ] {
            assert_eq!(yaml.of(&text), expected, "{text:?}");
        }
    }
}

#[test]
fn a_block_of_yaml_is_the_lists_and_the_maps_it_writes() {
    let yaml = yaml();
    for (text, expected) in [
        ("a: 1\nb: 2\n", r#"{"a":1,"b":2}"#),
        ("- 1\n- a\n", r#"[1,"a"]"#),
        (
            "a:\n  b:\n    c: 1\n  d: 2\n",
            r#"{"a":{"b":{"c":1},"d":2}}"#,
        ),
        // A list may stand as deep as the key it is the value of.
        ("a:\n- 1\n- 2\nb: 3\n", r#"{"a":[1,2],"b":3}"#),
        ("a:\n  - 1\n  - 2\n", r#"{"a":[1,2]}"#),
        ("- a: 1\n  b: 2\n- c: 3\n", r#"[{"a":1,"b":2},{"c":3}]"#),
        ("- - 1\n  - 2\n-   - 3\n", "[[1,2],[3]]"),
        ("-\n  a: 1\n-\n  - 2\n", r#"[{"a":1},[2]]"#),
        ("- a:\n    - 1\n  b:\n  - 2\n", r#"[{"a":[1],"b":[2]}]"#),
        // What holds nothing, where a scalar may stand.
        ("[]", "[]"),
        ("# a\n{ } # b\n", "{}"),
        ("a: []\nb: {}\nc:\t[ \t] # d\n", r#"{"a":[],"b":{},"c":[]}"#),
        (
            "- {}\n- - []\n- a: {}\n  b: []",
            r#"[{},[[]],{"a":{},"b":[]}]"#,
        ),
        // What is missing is null.
        ("a:\nb:\n", r#"{"a":null,"b":null}"#),
        ("-\n- 1\n-", "[null,1,null]"),
        ("a:\n  b:\nc: 1\n", r#"{"a":{"b":null},"c":1}"#),
        // Comments, blank lines, the start of a document.
        ("---\n# x\n\na: 1 # y\n\n  # z\nb: 2\n#", r#"{"a":1,"b":2}"#),
        ("a: # x\n  - 1\n", r#"{"a":[1]}"#),
        ("a: 1\r\nb:\r\n  - 2\r\n", r#"{"a":1,"b":[2]}"#),
        // Keys are scalars too.
        ("1: a\ntrue: b\n~: c\n", r#"{1:"a",true:"b",null:"c"}"#),
        ("'1': a\n\"b\\n\": c\n", r#"{"1":"a","b\n":"c"}"#),
        ("a b: 1\nc:d: 2\ne : 3\n", r#"{"a b":1,"c:d":2,"e":3}"#),
        ("a: 1\na: 2\n", r#"{"a":1,"a":2}"#),
        ("- a:b\n- c: d\n", r#"["a:b",{"c":"d"}]"#),
        // Tabs separate, and only the start of a line starts a document.
        ("-\ta \t\n- b\t: \tc\t# d\n", r#"["a",{"b":"c"}]"#),
        (
            "---a: 1\n....b: 2\nc:\n  --- d: 3\n",
            r#"{"---a":1,"....b":2,"c":{"--- d":3}}"#,
        ),
    ] {
        assert_eq!(yaml.of(text), expected, "{text:?}");
    }
}

#[test]
fn what_is_not_the_block_style_of_yaml_is_no_match() {
    let yaml = yaml();
    for text in [
        // Flow collections, and what only they or a node may start with.
        "[1]",
        "{a: 1}",
        "a: [1]",
        "a: {b: 1}",
        "- [1]",
        "a: ,b",
        "a: ]",
        "a: &x b",
        "a: *x",
        "a: !t b",
        "a: |\n  b",
        "a: >\n  b",
        "a: %b",
        "a: @b",
        "a: `b",
        // A key in the value of a key on its line.
        "a: b: c",
        "a: 'b': c",
        "- a: b: c",
        // Quotes that do not end, or that something follows.
        "a: 'b",
        "a: \"b",
        "a: 'b' c",
        "a: \"b\"c",
        "a: \"\\q\"",
        "a: \"\\x4\"",
        // Indentation that is none, or made of tabs.
        "a:\n\tb: 1\n",
        "\ta: 1\n",
        "-\t- a\n",
        "- \t- a\n",
        "-\tkey: a\n",
        // Another document, or something on the line that starts one.
        "--- a: 1\n",
        "---\ta: 1\n",
        "a: 1\n---\nb: 2\n",
        "a: 1\n--- b: 2\n",
        "a: 1\n... b: 2\n",
        "- a\n...\n",
        "a: 1\n b: 2\n",
        "a:\n  b: 1\n c: 2\n",
        "- 1\n - 2\n",
        // A document that is nothing, or more than a value.
        "",
        "# a\n",
        "a\nb\n",
        "a\n- b\n",
        "a\nb: 1\n",
        "[]\n{}\n",
        "a: 'b",
        "'a' b",
        "-- - a\n...\n",
        "--- a\n",
        "...\n",
        // What holds nothing is on one line, and nothing follows it.
        "[",
        "[ ",
        "{\n}",
        "[}",
        "a: [] b",
        "a: {}b",
        "- [], b",
        "[]: a",
        "{}: a",
        // One kind of entry after the other.
        "a: 1\n- 2\n",
        "- 1\na: 2\n",
    ] {
        assert_eq!(yaml.read(text.as_bytes()), None, "{text:?}");
    }
    // Of the syntax, and worth nothing.
    let half = "half a character of UTF-16 alone";
    assert_eq!(yaml.why(br#"a: "\ud83d""#), half);
    assert_eq!(yaml.why(b"a: \xff"), "text that is not UTF-8");
    assert_eq!(yaml.why(b"a: 1e999"), "a number too large for a float");
    let long = format!("a: 0x{}", "f".repeat(33));
    assert_eq!(yaml.why(long.as_bytes()), "a number of more than 128 bits");
    let none = "a number that no character has";
    assert_eq!(yaml.why(br#"a: "\UFFFFFFFF""#), none);
}
