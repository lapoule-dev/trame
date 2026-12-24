//! Text lowered from the model: what each piece of text reads, and the
//! structures of JSON, of YAML and of lines held against the plans written
//! by hand for the same syntaxes.

mod by_hand;
mod text_inputs;

use by_hand::Found;
use text_inputs::{cut_and_altered, json_known, json_made, lines_known, lines_made};
use text_inputs::{yaml_known, yaml_made};
use trame_core::expr::parse;
use trame_core::lower::{Field, Lowered, Reading, lower};
use trame_core::model::store::MAX_TEXT_DEPTH;
use trame_core::model::{
    Attr, Extent, Instance, InstanceBody, Library, Number, Param, Process, Repeat, Size, Text,
    Type, Valid, What, known,
};
use trame_core::plan::{self, ByteSet, Error, MAX_DEPTH, Plan, Span};
use trame_core::prim::Prim;

// Structures.

fn ty(id: &str, params: &[&str], seq: Vec<Attr>) -> Type {
    let param = |id: &&str| Param {
        id: id.to_string(),
        ty: None,
        enum_name: None,
    };
    Type {
        id: id.into(),
        params: params.iter().map(param).collect(),
        seq,
        ..Type::default()
    }
}

fn plain(what: What) -> Attr {
    Attr::new(what)
}

fn named(id: &str, what: What) -> Attr {
    Attr {
        id: Some(id.into()),
        ..Attr::new(what)
    }
}

fn user(name: &str, args: &[&str]) -> What {
    What::User {
        path: vec![name.into()],
        args: args.iter().map(|arg| parse(arg).unwrap()).collect(),
    }
}

fn byte() -> What {
    What::Number(Number::Exact(Prim::U8))
}

fn lit(bytes: &[u8]) -> What {
    What::Magic(bytes.to_vec())
}

fn run(set: ByteSet, min: u64, max: Option<u64>) -> What {
    What::Text(Text::Run { set, min, max })
}

fn choice<const N: usize>(alternatives: [Attr; N]) -> What {
    What::Text(Text::Choice(alternatives.into()))
}

fn either<const N: usize>(alternatives: [What; N]) -> What {
    choice(alternatives.map(plain))
}

fn ahead(what: What) -> What {
    What::Text(Text::Ahead(Box::new(what)))
}

fn not(what: What) -> What {
    What::Text(Text::Not(Box::new(what)))
}

fn end() -> What {
    not(run(ByteSet::EMPTY.inverted(), 1, Some(1)))
}

fn many(min: u64, attr: Attr) -> Attr {
    Attr {
        repeat: Some(Repeat::Many { min }),
        ..attr
    }
}

fn times(count: &str, attr: Attr) -> Attr {
    Attr {
        repeat: Some(Repeat::Times(parse(count).unwrap())),
        ..attr
    }
}

fn when(cond: &str, attr: Attr) -> Attr {
    Attr {
        cond: Some(parse(cond).unwrap()),
        ..attr
    }
}

fn sized(attr: Attr, size: &str) -> Attr {
    let extent = Extent::Sized {
        size: Size::Bytes(parse(size).unwrap()),
        terminator: None,
        pad_right: None,
    };
    Attr {
        extent: Some(extent),
        ..attr
    }
}

const DIGIT: ByteSet = ByteSet::span(b'0', b'9');
const LETTER: ByteSet = ByteSet::span(b'a', b'z');

/// One type, `t`, with this sequence and these types inside it.
fn holding(seq: Vec<Attr>, types: Vec<Type>) -> Library {
    Library::alone(Type {
        types,
        ..ty("t", &[], seq)
    })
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

/// Where a plan stops in an input, and the fields it finds there.
fn found(plan: &Plan, input: &[u8]) -> Result<Option<(usize, Vec<Found>)>, Error> {
    let name = |field: u32| {
        let path = &plan.fields[field as usize];
        path.rsplit('/').next().unwrap_or_default().to_string()
    };
    let parsed = plan::run(plan, input)?;
    Ok(parsed.map(|parsed| {
        let spans = parsed.spans.iter();
        let place = |at: u64| at as usize;
        let found = spans.map(|span| (name(span.field), place(span.start), place(span.end)));
        (parsed.end, found.collect())
    }))
}

/// Where the plan of a structure stops in an input: nothing where it does
/// not match.
fn stops(library: &Library, input: &[u8]) -> Option<usize> {
    let found = found(&lowered(library).plan, input).unwrap();
    found.map(|(end, _)| end)
}

/// The bytes of the fields of this name that the plan of a structure finds.
fn texts(library: &Library, input: &[u8], name: &str) -> Vec<String> {
    let (_, found) = found(&lowered(library).plan, input)
        .unwrap()
        .expect("a match");
    let of = |(_, start, end): &Found| String::from_utf8_lossy(&input[*start..*end]).into_owned();
    let named = found.iter().filter(|(field, ..)| field == name);
    named.map(of).collect()
}

// What each piece reads.

#[test]
fn a_run_is_the_longest_and_fails_under_its_least() {
    let digits = |min, max| holding(vec![named("n", run(DIGIT, min, max)), plain(end())], vec![]);
    // The longest run: what follows it is not asked.
    assert_eq!(stops(&digits(0, None), b"2026"), Some(4));
    assert_eq!(stops(&digits(0, None), b""), Some(0));
    assert_eq!(stops(&digits(0, None), b"20x"), None);
    assert_eq!(stops(&digits(3, None), b"202"), Some(3));
    assert_eq!(stops(&digits(3, None), b"20"), None);
    // A run takes all there is: nothing of its class is left for what
    // follows, whatever that would allow.
    let then = holding(
        vec![plain(run(DIGIT, 0, None)), plain(lit(b"7")), plain(end())],
        vec![],
    );
    assert_eq!(stops(&then, b"127"), None);
    assert_eq!(stops(&then, b"12x7"), None);
}

#[test]
fn a_run_takes_no_more_than_its_most() {
    let open = |min, max| holding(vec![named("n", run(DIGIT, min, max))], vec![]);
    assert_eq!(stops(&open(1, Some(3)), b"12345"), Some(3));
    assert_eq!(stops(&open(1, Some(3)), b"123"), Some(3));
    assert_eq!(stops(&open(1, Some(3)), b"12"), Some(2));
    assert_eq!(stops(&open(1, Some(3)), b"1x"), Some(1));
    assert_eq!(stops(&open(1, Some(3)), b"x"), None);
    assert_eq!(stops(&open(2, Some(3)), b"1x"), None);
    assert_eq!(stops(&open(0, Some(3)), b"x"), Some(0));
    // So many and no fewer.
    assert_eq!(stops(&open(4, Some(4)), b"12345"), Some(4));
    assert_eq!(stops(&open(4, Some(4)), b"123"), None);
    assert_eq!(stops(&open(4, Some(4)), b"123x"), None);
    assert_eq!(stops(&open(1, Some(1)), b"12"), Some(1));
    assert_eq!(stops(&open(1, Some(1)), b"x"), None);
    // None at all reads nothing, and always does.
    assert_eq!(stops(&open(0, Some(0)), b"12"), Some(0));
    assert_eq!(texts(&open(1, Some(3)), b"12345", "n"), ["123"]);
}

#[test]
fn the_first_alternative_that_reads_is_taken() {
    let word = choice([
        named("short", lit(b"ab")),
        named("long", lit(b"abc")),
        named("other", run(LETTER, 1, None)),
    ]);
    let library = holding(vec![named("word", word), plain(end())], vec![]);
    // The first that reads, not the one that reads most: nothing comes
    // back to it when what follows fails.
    assert_eq!(stops(&library, b"ab"), Some(2));
    assert_eq!(stops(&library, b"abc"), None);
    assert_eq!(stops(&library, b"xyz"), Some(3));
    assert_eq!(stops(&library, b""), None);
    // The data says which by its id.
    assert_eq!(texts(&library, b"ab", "short"), ["ab"]);
    assert!(texts(&library, b"ab", "other").is_empty());
    assert_eq!(texts(&library, b"xyz", "other"), ["xyz"]);
    assert_eq!(texts(&library, b"xyz", "word"), ["xyz"]);
    // A choice of nothing never reads.
    let none = holding(vec![plain(choice([]))], vec![]);
    assert_eq!(stops(&none, b""), None);
}

#[test]
fn an_alternative_whose_if_does_not_hold_is_passed_over() {
    let letters = choice([
        when("kind == 1", named("one", run(LETTER, 1, Some(1)))),
        when("kind == 2", named("two", run(LETTER, 2, Some(2)))),
        named("any", run(LETTER, 0, None)),
    ]);
    let seq = vec![named("kind", byte()), plain(letters), plain(end())];
    let library = holding(seq, vec![]);
    assert_eq!(texts(&library, b"\x01a", "one"), ["a"]);
    // It reads there, and its `if` does not hold: the next one is tried.
    assert_eq!(texts(&library, b"\x02ab", "two"), ["ab"]);
    assert_eq!(texts(&library, b"\x03ab", "any"), ["ab"]);
    assert!(texts(&library, b"\x03ab", "one").is_empty());
    // Its `if` holds and it does not read: the next one again.
    assert_eq!(texts(&library, b"\x02a", "any"), ["a"]);
    // Nothing is left to try when the `if` of the last does not hold.
    let only = choice([when("kind == 1", plain(lit(b"a")))]);
    let library = holding(vec![named("kind", byte()), plain(only)], vec![]);
    assert_eq!(stops(&library, b"\x01a"), Some(2));
    assert_eq!(stops(&library, b"\x00a"), None);
}

#[test]
fn an_optional_piece_is_a_choice_that_ends_with_no_bytes() {
    let sign = choice([named("minus", lit(b"-")), plain(lit(b""))]);
    let seq = vec![plain(sign), named("n", run(DIGIT, 1, None)), plain(end())];
    let library = holding(seq, vec![]);
    assert_eq!(texts(&library, b"-12", "minus"), ["-"]);
    assert_eq!(texts(&library, b"-12", "n"), ["12"]);
    assert!(texts(&library, b"12", "minus").is_empty());
    assert_eq!(stops(&library, b"+12"), None);
}

#[test]
fn what_is_read_ahead_is_read_again_and_is_no_field() {
    let seq = vec![
        named("first", ahead(run(DIGIT, 2, None))),
        named("all", run(DIGIT.and_span(b'a', b'z'), 0, None)),
    ];
    let library = holding(seq, vec![]);
    assert_eq!(stops(&library, b"12ab"), Some(4));
    assert_eq!(stops(&library, b"1ab"), None);
    assert_eq!(texts(&library, b"12ab", "all"), ["12ab"]);
    assert!(texts(&library, b"12ab", "first").is_empty());
    // Nor is a field of a structure read ahead.
    let inner = ty("inner", &[], vec![named("digits", run(DIGIT, 1, None))]);
    let seq = vec![
        named("next", ahead(user("inner", &[]))),
        named("again", user("inner", &[])),
    ];
    let library = holding(seq, vec![inner]);
    assert_eq!(texts(&library, b"12", "digits"), ["12"]);
    assert_eq!(texts(&library, b"12", "again"), ["12"]);
    assert!(texts(&library, b"12", "next").is_empty());
}

#[test]
fn what_must_not_be_there_reads_nothing() {
    let seq = vec![
        plain(not(lit(b"--"))),
        named("word", run(ByteSet::of(b"-").and_span(b'a', b'z'), 1, None)),
    ];
    let library = holding(seq, vec![]);
    assert_eq!(texts(&library, b"-a-", "word"), ["-a-"]);
    assert_eq!(stops(&library, b"--a"), None);
    // The end of the content is where no byte can be read.
    let library = holding(vec![plain(lit(b"a")), plain(end())], vec![]);
    assert_eq!(stops(&library, b"a"), Some(1));
    assert_eq!(stops(&library, b"ab"), None);
}

#[test]
fn as_many_as_read_stop_where_one_does_not() {
    let item = ty(
        "item",
        &[],
        vec![named("n", run(DIGIT, 1, None)), plain(lit(b";"))],
    );
    let list = |min| {
        let seq = vec![
            many(min, named("items", user("item", &[]))),
            named("rest", run(ByteSet::EMPTY.inverted(), 0, None)),
        ];
        holding(seq, vec![item.clone()])
    };
    assert_eq!(texts(&list(0), b"1;22;3", "n"), ["1", "22"]);
    // What stops it is not an error, and is read by what follows.
    assert_eq!(texts(&list(0), b"1;22;3", "rest"), ["3"]);
    assert_eq!(texts(&list(0), b"x", "rest"), ["x"]);
    assert_eq!(texts(&list(0), b"1;22;3", "items").len(), 3);
    // Fewer than its least count is no match.
    assert_eq!(stops(&list(2), b"1;22;3"), Some(6));
    assert_eq!(stops(&list(3), b"1;22;3"), None);
    assert_eq!(stops(&list(1), b""), None);
}

#[test]
fn a_round_that_does_not_move_ends_the_rounds() {
    // Whether a round moves depends on the bytes: digits or nothing.
    let rounds = |min| {
        let seq = vec![
            many(min, named("runs", run(DIGIT, 0, None))),
            plain(lit(b".")),
        ];
        holding(seq, vec![])
    };
    // The rounds, then the one round that moved.
    assert_eq!(texts(&rounds(0), b"12.", "runs"), ["12", "12"]);
    assert_eq!(stops(&rounds(1), b"12."), Some(3));
    // The round that reads nothing is not one: the least count is not met.
    assert_eq!(stops(&rounds(1), b"."), None);
    assert_eq!(stops(&rounds(2), b"12."), None);
    assert_eq!(stops(&rounds(0), b"."), Some(1));
    // What the model knows never to move is refused by name.
    for still in [
        lit(b""),
        ahead(lit(b"a")),
        not(lit(b"a")),
        run(DIGIT, 0, Some(0)),
        either([lit(b""), ahead(run(DIGIT, 1, None))]),
        user("empty", &[]),
    ] {
        let empty = ty("empty", &[], vec![plain(not(lit(b"a")))]);
        let library = holding(vec![many(0, named("x", still))], vec![empty]);
        assert_eq!(
            refused(&library),
            ["t/x: text/as many as read of what never moves forward"]
        );
    }
}

#[test]
fn the_rounds_of_as_many_as_read_are_counted() {
    let seq = vec![
        many(0, named("items", lit(b"ab"))),
        sized(named("rest", What::Bytes), "items.size"),
        plain(end()),
    ];
    let library = holding(seq, vec![]);
    assert_eq!(stops(&library, b"ababxy"), Some(6));
    assert_eq!(stops(&library, b"ababx"), None);
    assert_eq!(stops(&library, b""), Some(0));
    // A round that reads nothing does not count.
    let seq = vec![
        many(0, named("items", run(DIGIT, 0, Some(1)))),
        sized(named("rest", What::Bytes), "items.size"),
        plain(end()),
    ];
    let library = holding(seq, vec![]);
    assert_eq!(stops(&library, b"12xy"), Some(4));
    assert_eq!(stops(&library, b"12xyz"), None);
}

#[test]
fn the_elements_of_as_many_as_read_can_be_named() {
    // Each is told how many came before it.
    let counted = vec![
        named("n", byte()),
        plain(choice([when("n == i", plain(lit(b"")))])),
    ];
    let seq = vec![
        many(0, named("items", user("item", &["_index"]))),
        plain(end()),
    ];
    let library = holding(seq, vec![ty("item", &["i"], counted)]);
    assert_eq!(stops(&library, b"\x00\x01\x02"), Some(3));
    assert_eq!(stops(&library, b"\x00\x01\x03"), None);
    assert_eq!(stops(&library, b""), Some(0));
    // One is read again, by its place.
    let rest = |size: &str| {
        let item = ty("item", &[], vec![plain(lit(b"<")), named("n", byte())]);
        let seq = vec![
            many(1, named("items", user("item", &[]))),
            sized(named("rest", What::Bytes), size),
            plain(end()),
        ];
        holding(seq, vec![item])
    };
    for last in ["items.last.n", "items[items.size - 1].n", "items.size"] {
        assert_eq!(stops(&rest(last), b"<\x01<\x02ab"), Some(6), "{last}");
        assert_eq!(stops(&rest(last), b"<\x01<\x02a"), None, "{last}");
        // A round that fails is no element.
        assert_eq!(stops(&rest(last), b"<\x01<\x02<"), None, "{last}");
    }
    for first in ["items.first.n", "items[0].n"] {
        assert_eq!(stops(&rest(first), b"<\x01<\x02a"), Some(5), "{first}");
        assert_eq!(stops(&rest(first), b"<\x01<\x02<"), Some(5), "{first}");
        assert_eq!(stops(&rest(first), b"<\x01<\x02ab"), None, "{first}");
    }
    // An element that is text has no number.
    let seq = vec![
        many(1, named("items", run(DIGIT, 1, Some(1)))),
        sized(named("rest", What::Bytes), "items.last"),
    ];
    assert_eq!(
        refused(&holding(seq, vec![])),
        ["t/rest: expr/element that is bytes"]
    );
}

#[test]
fn a_round_that_is_not_one_says_nothing_of_the_last_element() {
    // The round that fails has read a number, which is not the last.
    let small = Valid {
        max: Some(parse("5").unwrap()),
        ..Valid::default()
    };
    let small = Attr {
        valid: Some(small),
        ..named("items", byte())
    };
    let seq = vec![
        many(1, small),
        sized(named("rest", What::Bytes), "items.last"),
        plain(end()),
    ];
    let library = holding(seq, vec![]);
    assert_eq!(stops(&library, b"\x01\x02\x09a"), Some(4));
    assert_eq!(stops(&library, b"\x01\x02\x09abcdefgh"), None);
    assert_eq!(stops(&library, b"\x01\x02\x09"), None);
    // The round that does not move has read a structure, with no number.
    for holds in ["_io.pos < 2", "i < 2"] {
        let item = ty("item", &["i"], vec![when(holds, named("n", byte()))]);
        let seq = vec![
            many(1, named("items", user("item", &["_index"]))),
            sized(named("rest", What::Bytes), "items.last.n"),
            plain(end()),
        ];
        let library = holding(seq, vec![item]);
        assert_eq!(stops(&library, b"\x01\x02ab"), Some(4), "{holds}");
        assert_eq!(stops(&library, b"\x01\x02a"), None, "{holds}");
    }
}

#[test]
fn the_length_of_a_run_is_a_number() {
    // As many letters as there are digits.
    let seq = vec![
        named("digits", run(DIGIT, 0, None)),
        sized(named("letters", What::Bytes), "digits.length"),
        plain(end()),
    ];
    let library = holding(seq, vec![]);
    assert_eq!(stops(&library, b"123abc"), Some(6));
    assert_eq!(stops(&library, b"123ab"), None);
    assert_eq!(stops(&library, b""), Some(0));
    // Of a run read ahead too, which does not move.
    let seq = vec![
        named("digits", ahead(run(DIGIT, 0, None))),
        sized(named("twice", What::Bytes), "digits.length * 2"),
        plain(end()),
    ];
    let library = holding(seq, vec![]);
    assert_eq!(stops(&library, b"12ab"), Some(4));
    assert_eq!(texts(&library, b"12ab", "twice"), ["12ab"]);
    assert_eq!(stops(&library, b"12a"), None);
}

#[test]
fn a_value_of_what_is_read_ahead_can_be_used() {
    let space = ByteSet::of(b" ");
    let measured = ty("measured", &[], vec![named("spaces", run(space, 0, None))]);
    // Twice as many bytes as the spaces that start them.
    let seq = vec![
        named("next", ahead(user("measured", &[]))),
        sized(named("taken", What::Bytes), "next.spaces.length * 2"),
        plain(end()),
    ];
    let library = holding(seq, vec![measured.clone()]);
    assert_eq!(texts(&library, b"  ab", "taken"), ["  ab"]);
    assert_eq!(stops(&library, b"  a"), None);
    assert_eq!(stops(&library, b"ab"), None);
    assert_eq!(stops(&library, b""), Some(0));
    assert!(texts(&library, b"  ab", "spaces").is_empty());
    // Given to a type, which holds its own spaces against it.
    let given = |holds: &str| {
        let line = vec![
            named("spaces", run(space, 0, None)),
            plain(choice([when(holds, plain(lit(b"")))])),
            named("word", run(LETTER, 1, None)),
        ];
        let seq = vec![
            named("next", ahead(user("measured", &[]))),
            plain(lit(b" ")),
            plain(user("line", &["next.spaces.length"])),
            plain(end()),
        ];
        holding(seq, vec![measured.clone(), ty("line", &["wanted"], line)])
    };
    let one_less = given("spaces.length == wanted - 1");
    assert_eq!(texts(&one_less, b"   ab", "word"), ["ab"]);
    assert_eq!(stops(&one_less, b" ab"), Some(3));
    assert_eq!(stops(&one_less, b"ab"), None);
    assert_eq!(stops(&given("spaces.length == wanted"), b"   ab"), None);
    assert_eq!(stops(&given("spaces.length == 2"), b"   ab"), Some(5));
    assert_eq!(stops(&given("wanted == 3"), b"   ab"), Some(5));
    assert_eq!(stops(&given("wanted == 3"), b"  ab"), None);
}

// What is refused.

#[test]
fn what_text_cannot_say_yet_is_refused_by_name() {
    let one = |attr: Attr| refused(&holding(vec![attr], vec![]));
    let digits = || run(DIGIT, 0, None);
    assert_eq!(
        one(sized(named("x", digits()), "2")),
        ["t/x: text/in bytes that are counted or ended"]
    );
    let valid = Valid {
        min: Some(parse("1").unwrap()),
        ..Valid::default()
    };
    let checked = Attr {
        valid: Some(valid.clone()),
        ..named("x", digits())
    };
    assert!(one(checked).contains(&"t/x: valid/on text".to_string()));
    let repeated = many(0, plain(lit(b"a")));
    assert_eq!(
        one(named("x", choice([repeated]))),
        ["t/x: text/alternative that is repeated"]
    );
    let checked = Attr {
        valid: Some(valid),
        ..plain(byte())
    };
    assert_eq!(
        one(named("x", choice([checked]))),
        ["t/x: valid/on an alternative"]
    );
    // Counts that a plan does not hold.
    let wide = u64::from(u32::MAX) + 1;
    let count = ["t/x: text/count of more than 32 bits"];
    assert_eq!(one(named("x", run(DIGIT, wide, None))), count);
    assert_eq!(one(named("x", run(DIGIT, 0, Some(wide)))), count);
    assert_eq!(one(many(wide, named("x", lit(b"a")))), count);
    assert!(
        lower(&holding(
            vec![many(wide - 1, named("x", lit(b"a")))],
            vec![]
        ))
        .is_ok()
    );
    assert_eq!(
        one(named("x", run(DIGIT, 3, Some(2)))),
        ["t/x: text/run whose most is under its least"]
    );
    // A text has no value to compare.
    let compared = vec![
        named("x", digits()),
        when("x == [49, 50]", named("y", lit(b"!"))),
    ];
    let said = refused(&holding(compared, vec![]));
    assert!(
        said.contains(&"t/x: expr/text compared with a constant".to_string()),
        "{said:?}"
    );
    // Only a run has a length, and only a field of the sequence a name.
    let length = |what: What| {
        let seq = vec![named("x", what), sized(plain(What::Bytes), "x.length")];
        refused(&holding(seq, vec![]))
    };
    assert_eq!(
        length(either([lit(b"a"), lit(b"b")])),
        ["t/_unnamed1: expr/bytes: length"]
    );
    assert_eq!(length(not(lit(b"a"))), ["t/_unnamed1: expr/bytes: length"]);
    let seq = vec![
        plain(choice([named("x", digits())])),
        sized(plain(What::Bytes), "x.length"),
    ];
    assert_eq!(
        refused(&holding(seq, vec![])),
        ["t/_unnamed1: expr/name not found"]
    );
    let seq = vec![sized(plain(What::Bytes), "x.length"), named("x", digits())];
    assert_eq!(
        refused(&holding(seq, vec![])),
        ["t/_unnamed0: expr/field that is not read yet"]
    );
    let inner = ty("inner", &[], vec![named("x", digits())]);
    let seq = vec![
        sized(plain(What::Bytes), "next.x.length"),
        named("next", ahead(user("inner", &[]))),
    ];
    assert_eq!(
        refused(&holding(seq, vec![inner])),
        ["t/_unnamed0: expr/field that is not read yet"]
    );
    // A run that may be passed over has no length.
    let seq = vec![
        named("k", byte()),
        when("k == 1", named("x", digits())),
        sized(plain(What::Bytes), "x.length"),
    ];
    assert_eq!(
        refused(&holding(seq, vec![])),
        ["t/_unnamed2: expr/length of text that has an if"]
    );
}

/// How deep the texts are that the lowering is given past its bound.
const DEPTHS: [usize; 3] = [MAX_TEXT_DEPTH + 1, 1_000, 100_000];

/// `depth` texts inside one another around a byte.
fn deep(depth: usize) -> Library {
    let mut what = lit(b"x");
    for level in 0..depth {
        what = match level % 3 {
            0 => ahead(what),
            1 => not(what),
            _ => either([what]),
        };
    }
    holding(vec![named("x", what)], vec![])
}

#[test]
fn text_nested_too_deep_is_refused_and_does_not_crash() {
    // What the model nests is met before what a plan does: each text is
    // an operation, or two, inside the one before, and a plan nests deeper
    // than twice what the model stores.
    for depth in 1..=MAX_TEXT_DEPTH {
        let plan = lower(&deep(depth)).unwrap_or_else(|refused| panic!("{depth}: {refused:?}"));
        assert!(plan::run(&plan.plan, b"x").is_ok(), "{depth}");
    }
    let deepest = &lower(&deep(MAX_TEXT_DEPTH)).unwrap().plan;
    let nesting = deepest.rules.iter().map(|rule| rule.body.nesting()).max();
    assert!((MAX_TEXT_DEPTH..=2 * MAX_TEXT_DEPTH + 4).contains(&nesting.unwrap()));
    // Beyond what the model stores, nothing is followed any further.
    for depth in DEPTHS {
        let library = deep(depth);
        let said = refused(&library);
        assert_eq!(said, ["t/x: text/nested more than 32 deep"], "{depth}");
        // Letting go of it is what would run out of stack.
        std::mem::forget(library);
    }
}

// The structures of the model, against the plans written by hand.

/// A plan lowered from the model and the plan written by hand for the same
/// syntax, with how many inputs they were given.
struct Pair {
    lowered: Lowered,
    by_hand: Plan,
    /// Whether an input holds what only the model takes as the syntax does.
    model_alone: fn(&[u8]) -> bool,
    /// Whether the plan by hand takes what the syntax does not.
    wider: bool,
    /// How many inputs both match, how many neither does, and how many were
    /// left apart: those of `model_alone`, and those that only a wider plan
    /// matches.
    matched: usize,
    not: usize,
    apart: usize,
}

impl Pair {
    fn new(library: &Library, by_hand: Plan) -> Pair {
        Pair {
            lowered: lowered(library),
            by_hand,
            model_alone: |_| false,
            wider: false,
            matched: 0,
            not: 0,
            apart: 0,
        }
    }

    /// What the plan of the model finds, in the names of the plan by hand,
    /// or both in the words of `by_hand` where a piece has no name but is
    /// worth something.
    fn found(&self, input: &[u8]) -> [Option<(usize, Vec<Found>)>; 2] {
        let shown = String::from_utf8_lossy(input);
        let found = |plan| found(plan, input).unwrap_or_else(|error| panic!("{error}: {shown}"));
        let (ours, theirs) = (found(&self.lowered.plan), found(&self.by_hand));
        let meaning = |field: &Field| match &field.reading {
            Reading::Means(meaning) => Some(by_hand::word(meaning)),
            _ => None,
        };
        let words: Vec<_> = self.lowered.fields.iter().map(meaning).collect();
        if words.iter().all(Option::is_none) {
            let shared = |(end, mut found): (usize, Vec<Found>)| {
                found.retain(|(name, ..)| self.by_hand.fields.contains(name));
                (end, found)
            };
            return [ours.map(shared), theirs];
        }
        let parsed = plan::run(&self.lowered.plan, input).unwrap();
        let ours = parsed.map(|parsed| {
            let word = |span: &Span| {
                let word = words[span.field as usize].clone()?;
                Some((word, span.start as usize, span.end as usize))
            };
            let found = parsed.spans.iter().filter_map(word).collect();
            (parsed.end, by_hand::of_the_model(found))
        });
        let theirs = theirs.map(|(end, found)| (end, by_hand::of_the_plan(input, found)));
        [ours, theirs]
    }

    /// The two match the same inputs, stop at the same byte and find the
    /// same at the same places, but for the inputs left apart. Whether the
    /// plan of the model matches.
    #[track_caller]
    fn agree(&mut self, input: &[u8]) -> bool {
        let [ours, theirs] = self.found(input);
        let matches = ours.is_some();
        if (self.model_alone)(input) || (self.wider && !matches && theirs.is_some()) {
            self.apart += 1;
            return matches;
        }
        assert_eq!(ours, theirs, "{}", String::from_utf8_lossy(input));
        *(if matches {
            &mut self.matched
        } else {
            &mut self.not
        }) += 1;
        matches
    }

    /// The same on each of these inputs, as it is, then cut and altered at
    /// every place. How many match as they are.
    #[track_caller]
    fn agree_around(&mut self, inputs: &[Vec<u8>], others: &[u8]) -> usize {
        let mut whole = 0;
        for input in inputs {
            whole += usize::from(self.agree(input));
            cut_and_altered(input, others, |input| {
                self.agree(input);
            });
        }
        whole
    }
}

fn json() -> Pair {
    Pair::new(&known::json(), plan::known::json())
}

fn yaml() -> Pair {
    // By hand, a tab is a character as any other, and a colon or a hash in
    // a key ends it: YAML has them in a scalar where they are not beside a
    // space, and a space before the colon of any key.
    let model_alone = |input: &[u8]| {
        let is = |set: &[u8], byte: Option<&u8>| byte.is_none_or(|byte| set.contains(byte));
        (0..input.len()).any(|at| {
            let before = at.checked_sub(1).map(|at| &input[at]);
            match input[at] {
                b'\t' => true,
                b':' => before == Some(&b' ') || !is(b" \r\n", input.get(at + 1)),
                b'#' => !is(b" \n", before),
                _ => false,
            }
        })
    };
    Pair {
        model_alone,
        wider: true,
        ..Pair::new(&known::yaml(), plan::known::yaml())
    }
}

fn lines() -> Pair {
    Pair::new(&known::lines(), plan::known::ascii_lines())
}

/// Bytes that mean something to each syntax, put in place of each byte.
const IN_JSON: &[u8] = b"\"\\,}]0 e";
const IN_YAML: &[u8] = b" -:\n#'\"\t";
const IN_LINES: &[u8] = b"\n\r\x7f a";

#[test]
fn the_structures_of_text_are_plans() {
    for library in [known::json(), known::yaml(), known::lines()] {
        let lowered = lowered(&library);
        assert_eq!(lowered.plan.check(), Ok(()));
        assert!(lowered.unread.is_empty());
    }
}

#[test]
fn json_from_the_model_reads_what_the_plan_by_hand_reads() {
    let mut pair = json();
    // 48 inputs, of which 16 follow the grammar.
    let whole = pair.agree_around(&json_known(), IN_JSON);
    assert_eq!((whole, pair.matched, pair.not), (16, 2_672, 8_404));
}

#[test]
fn json_written_for_these_tests_is_read_alike() {
    let mut pair = json();
    let written = [text_inputs::MENU.to_vec(), text_inputs::EDGE.to_vec()];
    assert_eq!(pair.agree_around(&written, IN_JSON), 2);
    assert_eq!((pair.matched, pair.not), (2_449, 5_075));
}

#[test]
fn json_made_by_a_formula_is_read_alike() {
    let mut pair = json();
    // Seed 1, 300 texts: all follow the grammar.
    assert_eq!(pair.agree_around(&json_made(1, 300), IN_JSON), 300);
    assert_eq!((pair.matched, pair.not), (17_774, 52_203));
}

#[test]
fn yaml_from_the_model_reads_what_the_plan_by_hand_reads() {
    let mut pair = yaml();
    // 40 inputs, of which 25 are in the subset.
    let whole = pair.agree_around(&yaml_known(), IN_YAML);
    assert_eq!(
        (whole, pair.matched, pair.not, pair.apart),
        (25, 2_292, 2_483, 2_649)
    );
}

#[test]
fn yaml_written_for_these_tests_is_read_alike() {
    let mut pair = yaml();
    let written = [text_inputs::BUILD.to_vec(), text_inputs::NOTES.to_vec()];
    assert_eq!(pair.agree_around(&written, IN_YAML), 2);
    assert_eq!((pair.matched, pair.not, pair.apart), (2_699, 1_740, 1_980));
}

#[test]
fn yaml_made_by_a_formula_is_read_alike() {
    let mut pair = yaml();
    // Seed 2, 100 texts: the plan by hand takes them all. In 8 of them the
    // value of a key is another key and its value on the same line, which
    // YAML refuses.
    assert_eq!(pair.agree_around(&yaml_made(2, 100), IN_YAML), 92);
    assert_eq!(
        (pair.matched, pair.not, pair.apart),
        (12_696, 12_731, 26_987)
    );
}

#[test]
fn lines_from_the_model_read_what_the_plan_by_hand_reads() {
    let mut pair = lines();
    let written = [text_inputs::POEM.to_vec(), text_inputs::DOS.to_vec()];
    let known = pair.agree_around(&lines_known(), IN_LINES);
    assert_eq!(pair.agree_around(&written, IN_LINES), 2);
    // Seed 3, 300 texts: all are lines.
    assert_eq!(pair.agree_around(&lines_made(3, 300), IN_LINES), 300);
    // 13 inputs of the tests of the plans, of which 8 are lines.
    assert_eq!((known, pair.matched, pair.not), (8, 20_234, 8_707));
}

// Bounds.

#[test]
fn json_nested_too_deep_is_an_error_not_a_crash() {
    let nested = |depth: usize| [vec![b'['; depth], vec![b']'; depth]].concat();
    // The first depth that a plan gives up at: every one under it matches.
    let first = |plan: &Plan| {
        let ends =
            |depth: usize| found(plan, &nested(depth)).map(|found| found.map(|(end, _)| end));
        let first = (1..MAX_DEPTH)
            .find(|depth| ends(*depth).is_err())
            .expect("no depth of JSON is refused");
        for depth in 1..first {
            assert_eq!(ends(depth), Ok(Some(2 * depth)), "{depth}");
        }
        for depth in [first, first + 1, MAX_DEPTH, 100_000] {
            assert_eq!(ends(depth), Err(Error::TooDeep), "{depth}");
        }
        assert_eq!(found(plan, &vec![b'['; 100_000]), Err(Error::TooDeep));
        first
    };
    let pair = json();
    // The small rules of the model are written where they are read: a level
    // of JSON is fewer levels of operations than in the plan by hand.
    assert_eq!(
        (first(&pair.lowered.plan), first(&pair.by_hand)),
        (169, 146)
    );
}

// The data.

/// The data that the plan of a structure finds in an input.
fn data(library: &Library, input: &[u8]) -> String {
    let lowered = lowered(library);
    let parsed = plan::run(&lowered.plan, input).unwrap().expect("a match");
    trame_core::json::json(&lowered, &parsed, input).unwrap()
}

/// The fields of the plan of a structure, by their names.
fn fields(library: &Library) -> Vec<String> {
    lowered(library).plan.fields
}

#[test]
fn the_data_of_lines_is_its_lines() {
    assert_eq!(
        data(&known::lines(), b"one\r\n\ntwo\tthree\nlast"),
        r#"{"lines":[{"line":"one"},{"line":""},{"line":"two\tthree"}],"line":"last"}"#
    );
    assert_eq!(data(&known::lines(), b""), r#"{"lines":[]}"#);
    // What ends a line has no name, and is no field.
    let names = ["lines", "lines", "line", "ended/line"];
    let names = names.map(|name| format!("ascii_lines/{name}").replace("s/ended/", "s::ended/"));
    assert_eq!(fields(&known::lines()), names);
}

#[test]
fn json_and_yaml_are_the_data_they_write() {
    // The pieces of these have no name: each is what it is worth.
    assert_eq!(
        data(&known::json(), br#" {"a": [1, true, "x\n"], "b": {}} "#),
        r#"{"a":[1,true,"x\n"],"b":{}}"#
    );
    assert_eq!(data(&known::json(), b"-0.5e3"), "-500");
    assert_eq!(data(&known::json(), b"[]"), "[]");
    assert_eq!(
        data(&known::yaml(), b"# c\na: 1\nb:\n  - x\n  - y: 2 # z\n"),
        r#"{"a":1,"b":["x",{"y":2}]}"#
    );
    assert_eq!(
        data(&known::yaml(), b"a:\n    b: 'c'\n"),
        r#"{"a":{"b":"c"}}"#
    );
}

#[test]
fn a_piece_of_text_without_a_name_is_no_field() {
    let word = || named("word", run(LETTER, 1, None));
    let seq = vec![
        plain(lit(b"<")),
        word(),
        plain(run(DIGIT, 0, None)),
        plain(end()),
    ];
    let library = holding(seq, vec![]);
    assert_eq!(data(&library, b"<ab12"), r#"{"word":"ab"}"#);
    assert_eq!(fields(&library), ["t/word"]);
    // Nor is one that is repeated, or one that holds a name: the name is
    // of the type, and a list when it may come several times.
    let item = ty("item", &[], vec![plain(lit(b",")), word()]);
    let seq = vec![
        plain(choice([named("first", user("item", &[])), plain(lit(b""))])),
        many(0, plain(user("item", &[]))),
        plain(end()),
    ];
    let library = holding(seq, vec![item]);
    assert_eq!(
        data(&library, b",a,b,c"),
        r#"{"first":{"word":"a"},"word":["b","c"]}"#
    );
    assert_eq!(fields(&library), ["t/first", "t::item/word"]);
    // A type that reads anything else is not text: its fields stay, with
    // the names that Kaitai gives them.
    let mut mixed = vec![
        plain(lit(b"<")),
        word(),
        plain(run(DIGIT, 0, None)),
        plain(end()),
    ];
    mixed.insert(0, plain(byte()));
    let library = holding(mixed, vec![]);
    assert_eq!(
        data(&library, b"\x07<ab12"),
        r#"{"_unnamed0":7,"_unnamed1":"3c","word":"ab","_unnamed3":"12"}"#
    );
    // Nor is one that only names text.
    let seq = vec![plain(byte()), plain(user("inner", &[]))];
    let library = holding(seq, vec![ty("inner", &[], vec![plain(lit(b"<")), word()])]);
    assert_eq!(
        data(&library, b"\x07<ab"),
        r#"{"_unnamed0":7,"_unnamed1":{"word":"ab"}}"#
    );
    // Fixed bytes and types alone are not text.
    let seq = vec![plain(lit(b"<")), plain(user("inner", &[]))];
    let library = holding(seq, vec![ty("inner", &[], vec![plain(lit(b">"))])]);
    assert_eq!(
        data(&library, b"<>"),
        r#"{"_unnamed0":"3c","_unnamed1":{"_unnamed0":"3e"}}"#
    );
}

#[test]
fn the_alternative_taken_is_said_by_its_id() {
    let sign = choice([named("minus", lit(b"-")), named("plus", lit(b"+"))]);
    let seq = vec![named("sign", sign), named("n", run(DIGIT, 1, None))];
    let library = holding(seq, vec![]);
    assert_eq!(data(&library, b"-12"), r#"{"sign":{"minus":"-"},"n":"12"}"#);
    assert_eq!(data(&library, b"+1"), r#"{"sign":{"plus":"+"},"n":"1"}"#);
    // Without a name of its own it is what its choice read.
    let sign = choice([named("minus", lit(b"-")), plain(lit(b"+"))]);
    let seq = vec![named("sign", sign), named("n", run(DIGIT, 1, None))];
    let library = holding(seq, vec![]);
    assert_eq!(data(&library, b"+1"), r#"{"sign":"+","n":"1"}"#);
    // A choice without a name says it in the type.
    let sign = choice([named("minus", lit(b"-")), plain(lit(b""))]);
    let seq = vec![plain(sign), named("n", run(DIGIT, 1, None))];
    let library = holding(seq, vec![]);
    assert_eq!(data(&library, b"-1"), r#"{"minus":"-","n":"1"}"#);
    assert_eq!(data(&library, b"1"), r#"{"n":"1"}"#);
    // An alternative inside another.
    let inner = choice([
        named("zero", lit(b"0")),
        named("digits", run(DIGIT, 1, None)),
    ]);
    let outer = choice([named("number", inner), named("word", run(LETTER, 1, None))]);
    let library = holding(vec![named("x", outer)], vec![]);
    assert_eq!(data(&library, b"0"), r#"{"x":{"number":{"zero":"0"}}}"#);
    assert_eq!(data(&library, b"42"), r#"{"x":{"number":{"digits":"42"}}}"#);
    assert_eq!(data(&library, b"ab"), r#"{"x":{"word":"ab"}}"#);
}

#[test]
fn a_structure_that_holds_no_name_is_one_string() {
    let quoted = || {
        let inside = either([run(LETTER, 1, None), user("escape", &[])]);
        vec![plain(lit(b"'")), many(0, plain(inside)), plain(lit(b"'"))]
    };
    let escape = || {
        ty(
            "escape",
            &[],
            vec![plain(lit(b"\\")), plain(run(LETTER, 1, Some(1)))],
        )
    };
    let types = || vec![ty("quoted", &[], quoted()), escape()];
    let seq = vec![
        named("first", user("quoted", &[])),
        named("last", either([user("quoted", &[]), lit(b"-")])),
        many(0, named("more", user("quoted", &[]))),
    ];
    let library = holding(seq, types());
    assert_eq!(
        data(&library, br"'a\nb''c''d'"),
        r#"{"first":"'a\\nb'","last":"'c'","more":["'d'"]}"#
    );
    assert_eq!(
        data(&library, b"'a'-'b''c'"),
        r#"{"first":"'a'","last":"-","more":["'b'","'c'"]}"#
    );
    // A name anywhere inside, and it is a structure.
    let mut named_inside = escape();
    named_inside.seq[1].id = Some("letter".into());
    let library = holding(
        vec![named("first", user("quoted", &[]))],
        vec![ty("quoted", &[], quoted()), named_inside],
    );
    assert_eq!(data(&library, br"'a\nb'"), r#"{"first":{"letter":["n"]}}"#);
    // A name that is only read ahead is none.
    let mut ahead_inside = escape();
    ahead_inside.seq.insert(0, named("next", ahead(lit(b"\\"))));
    let library = holding(
        vec![named("first", user("quoted", &[]))],
        vec![ty("quoted", &[], quoted()), ahead_inside],
    );
    assert_eq!(data(&library, br"'a\nb'"), r#"{"first":"'a\\nb'"}"#);
    // Types that name each other and hold no name.
    let nested = vec![
        plain(lit(b"(")),
        plain(either([user("nested", &[]), lit(b"")])),
        plain(lit(b")")),
    ];
    let library = holding(
        vec![named("all", user("nested", &[]))],
        vec![ty("nested", &[], nested)],
    );
    assert_eq!(data(&library, b"((()))"), r#"{"all":"((()))"}"#);
}

#[test]
fn text_that_is_not_utf_8_is_given_as_its_bytes() {
    let any = ByteSet::EMPTY.inverted();
    let library = holding(vec![named("all", run(any, 0, None))], vec![]);
    assert_eq!(
        data(&library, "caf\u{e9}".as_bytes()),
        "{\"all\":\"caf\u{e9}\"}"
    );
    assert_eq!(
        data(&library, b"caf\xe9"),
        r#"{"all":{"encoding":"UTF-8","bytes":"636166e9"}}"#
    );
    // In the encoding that the type says.
    let latin = Type {
        encoding: Some("ISO-8859-1".into()),
        ..ty("t", &[], vec![named("all", run(any, 0, None))])
    };
    assert_eq!(
        data(&Library::alone(latin), b"caf\xe9"),
        "{\"all\":\"caf\u{e9}\"}"
    );
}

#[test]
fn nothing_read_ahead_is_in_the_data() {
    let inner = ty("inner", &[], vec![named("digits", run(DIGIT, 1, None))]);
    let seq = vec![
        named("next", ahead(user("inner", &[]))),
        named("never", not(lit(b"x"))),
        named("all", run(DIGIT, 0, None)),
    ];
    let library = holding(seq, vec![inner]);
    assert_eq!(data(&library, b"12"), r#"{"all":"12"}"#);
    // The fields of the type that is read ahead are those of its rule:
    // none is of the field that reads it.
    assert_eq!(fields(&library), ["t/all", "t::inner/digits"]);
}

#[test]
fn a_type_that_names_one_that_is_not_text_is_not_text() {
    // The type inside reads a number: the one around it, which reads only
    // text itself, keeps every piece as a field.
    let inner = ty("inner", &[], vec![named("n", byte())]);
    let seq = vec![
        plain(run(LETTER, 1, None)),
        named("inner", user("inner", &[])),
    ];
    let library = holding(seq, vec![inner]);
    assert_eq!(
        data(&library, b"ab\x07"),
        r#"{"_unnamed0":"ab","inner":{"n":7}}"#
    );
    // With text inside, it is text, and the piece without a name is none.
    let inner = ty("inner", &[], vec![named("n", run(DIGIT, 1, None))]);
    let seq = vec![
        plain(run(LETTER, 1, None)),
        named("inner", user("inner", &[])),
    ];
    let library = holding(seq, vec![inner]);
    assert_eq!(data(&library, b"ab7"), r#"{"inner":{"n":"7"}}"#);
}

#[test]
fn an_alternative_that_has_a_name_makes_a_structure() {
    let word = |id: Option<&str>| {
        let letters = Attr {
            id: id.map(str::to_string),
            ..plain(run(LETTER, 1, None))
        };
        let seq = vec![plain(choice([letters, plain(lit(b"-"))]))];
        holding(
            vec![named("x", user("word", &[]))],
            vec![ty("word", &[], seq)],
        )
    };
    assert_eq!(
        data(&word(Some("letters")), b"ab"),
        r#"{"x":{"letters":"ab"}}"#
    );
    assert_eq!(data(&word(Some("letters")), b"-"), r#"{"x":{}}"#);
    // Without the name, the type holds none: it is one string.
    assert_eq!(data(&word(None), b"ab"), r#"{"x":"ab"}"#);
    assert_eq!(data(&word(None), b"-"), r#"{"x":"-"}"#);
}

#[test]
fn fixed_bytes_that_have_a_name_are_a_string_in_text() {
    let seq = vec![
        named("open", lit(b"[")),
        named("word", run(LETTER, 1, None)),
    ];
    let library = holding(seq, vec![]);
    assert_eq!(data(&library, b"[ab"), r#"{"open":"[","word":"ab"}"#);
    // Beside a number they are bytes, as in any structure.
    let seq = vec![named("open", lit(b"[")), named("n", byte())];
    let library = holding(seq, vec![]);
    assert_eq!(data(&library, b"[\x07"), r#"{"open":"5b","n":7}"#);
}

#[test]
fn the_parent_of_a_type_is_the_only_type_that_reads_it_text_or_not() {
    // The cells are as many as an element of an array of the parent says:
    // which element, another value of the parent says.
    let size = "_parent.items[_parent.rec.x - 1]";
    let inner = || ty("inner", &[], vec![sized(named("cells", What::Bytes), size)]);
    let rec = || ty("rec", &[], vec![named("x", byte())]);
    let wide = What::Number(Number::Exact(Prim::U16Le));
    let library = |by_name: bool| {
        let mut a = vec![
            times("2", named("items", byte())),
            named("rec", user("rec", &[])),
        ];
        if by_name {
            a.push(named("inner", user("inner", &[])));
        }
        let chosen = choice([named("inner", user("inner", &[])), plain(lit(b"-"))]);
        let b = vec![
            times("2", named("items", wide.clone())),
            named("rec", user("rec", &[])),
            named("chosen", chosen),
        ];
        let seq = vec![named("a", user("a", &[])), named("b", user("b", &[]))];
        let types = vec![inner(), rec(), ty("a", &[], a), ty("b", &[], b)];
        holding(seq, types)
    };
    // Read by a text only, the type has that parent: the second element
    // of its array is two bytes wide, and says three.
    assert_eq!(
        data(&library(false), b"\x01\x02\x02\x01\0\x03\0\x02\xcc\xdd\xee"),
        concat!(
            r#"{"a":{"items":[1,2],"rec":{"x":2}},"#,
            r#""b":{"items":[1,3],"rec":{"x":2},"chosen":{"inner":{"cells":"ccddee"}}}}"#,
        )
    );
    // Read by name too, where the elements are one byte wide, it has no
    // one parent: an element is not read as that of the other.
    assert_eq!(
        refused(&library(true)),
        ["t::inner/cells: expr/element of an array"]
    );
}

// Instances that a file may be without.

/// An instance that reads this at a place of the file.
fn placed(id: &str, pos: &str, what: What) -> Instance {
    Instance {
        id: id.into(),
        body: InstanceBody::Read {
            pos: Some(parse(pos).unwrap()),
            io: None,
            attr: Box::new(plain(what)),
        },
    }
}

/// The data of an input, then each instance that was left out of it.
fn told(library: &Library, input: &[u8]) -> String {
    let lowered = lowered(library);
    assert_eq!(lowered.unread, Vec::<String>::new());
    let parsed = plan::run(&lowered.plan, input).unwrap().expect("a match");
    let mut out = trame_core::json::json(&lowered, &parsed, input).unwrap();
    for left in lowered.left_out(&parsed) {
        out.push_str(&format!("; {left}"));
    }
    out
}

#[test]
fn an_instance_of_a_text_is_decoded_with_what_its_type_is_given() {
    // The same small type in one structure, given two keys.
    let mut first = placed("first", "0", What::Bytes);
    if let InstanceBody::Read { attr, .. } = &mut first.body {
        attr.process = Some(Process::Xor(parse("key").unwrap()));
        attr.extent = Some(Extent::Sized {
            size: Size::Bytes(parse("2").unwrap()),
            terminator: None,
            pad_right: None,
        });
    }
    let word = Type {
        instances: vec![first],
        ..ty("word", &["key"], vec![named("w", run(DIGIT, 1, None))])
    };
    let seq = vec![
        named("a", user("word", &["1"])),
        plain(run(ByteSet::of(b";"), 1, None)),
        named("b", user("word", &["2"])),
    ];
    assert_eq!(
        told(&holding(seq, vec![word]), b"12;34"),
        r#"{"a":{"w":"12","first":"3033"},"b":{"w":"34","first":"3330"}}"#
    );
}

#[test]
fn an_instance_of_a_type_that_text_reads_is_read_or_left_out() {
    // Words, each some digits and `;`, with the eighth byte of the file
    // as an instance of each.
    let words = |digits: Attr| {
        let word = Type {
            instances: vec![placed("far", "7", byte())],
            ..ty("word", &[], vec![digits, plain(lit(b";"))])
        };
        let one = choice([named("w", user("word", &[]))]);
        holding(vec![many(1, named("words", one))], vec![word])
    };
    let library = words(named("digits", run(DIGIT, 1, None)));
    // Where the file has that byte, each word holds it.
    assert_eq!(
        told(&library, b"12;3;45;"),
        concat!(
            r#"{"words":[{"w":{"digits":"12","far":59}},"#,
            r#"{"w":{"digits":"3","far":59}},{"w":{"digits":"45","far":59}}]}"#,
        )
    );
    // Where it has not, the word is read without it, and that is told.
    assert_eq!(
        told(&library, b"12;"),
        concat!(
            r#"{"words":[{"w":{"digits":"12"}}]}"#,
            "; words/0/w/far (t::word/far): its position is not in its stream",
        )
    );
    // An instance is a name: a type that has one is a structure and not
    // one string, whether the file has the instance or not.
    let library = words(plain(run(DIGIT, 1, None)));
    assert_eq!(
        told(&library, b"12;3;45;"),
        r#"{"words":[{"w":{"far":59}},{"w":{"far":59}},{"w":{"far":59}}]}"#
    );
    assert_eq!(
        told(&library, b"12;"),
        r#"{"words":[{"w":{}}]}; words/0/w/far (t::word/far): its position is not in its stream"#
    );
}
