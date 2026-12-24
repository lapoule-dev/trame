//! A text as the data it writes: what each piece of it is worth, as the
//! model says, then JSON as a reader of JSON gives it and YAML as its core
//! schema says.

use trame_core::contents::{NoValue, Unwritten, contents};
use trame_core::expr::parse;
use trame_core::found::Found;
use trame_core::json::{found, json};
use trame_core::lower::{Lowered, lower};
use trame_core::model::store::{ErrorKind, parse as read_back, to_bytes};
use trame_core::model::{
    Attr, Constant, Instance, InstanceBody, Library, Meaning, Number, Param, Repeat, Text, Type,
    What,
};
use trame_core::plan::{ByteSet, Functions, most_steps, run, run_with};
use trame_core::prim::Prim;

fn ty(id: &str, seq: Vec<Attr>) -> Type {
    Type {
        id: id.into(),
        seq,
        ..Type::default()
    }
}

fn plain(what: What) -> Attr {
    Attr::new(what)
}

fn named(id: &str, attr: Attr) -> Attr {
    Attr {
        id: Some(id.into()),
        ..attr
    }
}

fn means(what: What, meaning: Meaning) -> Attr {
    Attr {
        means: Some(meaning),
        ..plain(what)
    }
}

fn many(attr: Attr) -> Attr {
    Attr {
        repeat: Some(Repeat::Many { min: 0 }),
        ..attr
    }
}

fn user(name: &str) -> What {
    What::User {
        path: vec![name.into()],
        args: Vec::new(),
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

/// What the lowering refuses.
#[track_caller]
fn refused(library: &Library) -> Vec<String> {
    let all = lower(library).expect_err("it is written");
    all.iter().map(|one| one.to_string()).collect()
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
        many(means(pieces, Meaning::Text)),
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
        ..many(plain(user("each")))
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
        many(plain(user("member"))),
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
    let words = vec![plain(lit(":")), many(plain(user("next"))), count];
    holding(
        vec![many(plain(user("next"))), some],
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
}

#[test]
fn what_has_the_same_name_is_gathered_from_wherever_it_is() {
    // `a` and `b` in any order, and structures among them.
    let digits = || named("n", means(some(DIGITS), DECIMAL));
    let inside = vec![plain(lit("(")), many(plain(user("one"))), plain(lit(")"))];
    let one = vec![plain(one_of(vec![
        named("word", plain(some(LETTERS))),
        digits(),
        named("inside", plain(user("inside"))),
    ]))];
    let library = holding(
        vec![many(plain(user("one"))), named("end", plain(lit(".")))],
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
            many(named("more", plain(user("value")))),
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
        vec![many(named("more", plain(user("value"))))],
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
    assert_eq!(of(vec![many(plain(one_of(vec![digits()])))]), several);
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
        inside(Meaning::Map, vec![many(plain(one_of(vec![digits()])))]),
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
        ..many(plain(one_of(vec![plain(of("2")), plain(of("4"))])))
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
        ..many(other())
    };
    let seq = vec![
        named("one", other()),
        plain(lit(",")),
        many(plain(user("row"))),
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
        json(&lowered, &fields, input.as_bytes()).unwrap()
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
