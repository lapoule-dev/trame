//! Which texts are written straight on, by what their descriptions look
//! like, and which are left to the printer: a description that nearly has a
//! shape that is known goes the general way, and gives the right bytes.

use trame_testing::tables::table;

use super::super::{Frame, Of, Printer, STACK, Types};
use super::*;
use crate::expr::parse;
use crate::model::{Attr, Constant, Library, Param, Repeat, Text, Type, What};
use crate::plan::ByteSet;

const LETTERS: ByteSet = ByteSet::span(b'a', b'z');
const DIGITS: ByteSet = ByteSet::span(b'0', b'9');

fn lit(bytes: &str) -> Attr {
    Attr::new(What::Magic(bytes.as_bytes().to_vec()))
}

fn run(set: ByteSet, min: u64, max: Option<u64>) -> Attr {
    Attr::new(What::Text(Text::Run { set, min, max }))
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

fn means(attr: Attr, meaning: Meaning) -> Attr {
    Attr {
        means: Some(meaning),
        ..attr
    }
}

fn stands(bytes: &str, text: &str) -> Attr {
    means(lit(bytes), Meaning::Is(Constant::Str(text.into())))
}

fn user(name: &str, args: &[&str]) -> Attr {
    Attr::new(What::User {
        path: vec![name.into()],
        args: args.iter().map(|arg| parse(arg).unwrap()).collect(),
    })
}

/// A type, which is handed `n` when it is said so: `lines(n)`.
fn ty(id: &str, seq: Vec<Attr>) -> Type {
    let name = id.trim_end_matches("(n)");
    let param = Param {
        id: "n".into(),
        ty: None,
        enum_name: None,
    };
    Type {
        id: name.into(),
        params: (name != id).then_some(param).into_iter().collect(),
        seq,
        ..Type::default()
    }
}

/// A text between two bytes, of these parts.
fn between(parts: Vec<Attr>) -> Vec<Type> {
    let text = means(many(choice(parts)), Meaning::Text);
    vec![ty("whole", vec![lit("<"), text, lit(">")])]
}

/// Words one under the other, indented by as much as `cond` takes, and by
/// what follows the text before them.
fn indented(cond: &str) -> Vec<Type> {
    let spaces = What::Text(Text::Run {
        set: ByteSet::of(b" "),
        min: 0,
        max: None,
    });
    let next = Attr {
        id: Some("next".into()),
        ..Attr::new(What::Text(Text::Ahead(Box::new(spaces))))
    };
    let all = Attr {
        cond: Some(parse(cond).unwrap()),
        ..means(user("lines", &["next.length"]), Meaning::List)
    };
    let indent = Attr {
        repeat: Some(Repeat::Times(parse("n").unwrap())),
        ..lit(" ")
    };
    let word = means(run(LETTERS, 1, None), Meaning::Text);
    vec![
        ty("whole", vec![lit(":\n"), next, choice(vec![all])]),
        ty("lines(n)", vec![many(user("line", &["n"]))]),
        ty("line(n)", vec![indent, word, lit("\n")]),
    ]
}

/// Words between brackets, with this after each of them but the last.
fn separated(by: Attr) -> Vec<Type> {
    let word = || means(run(LETTERS, 1, None), Meaning::Text);
    let next = vec![by, word()];
    let all = means(user("all", &[]), Meaning::List);
    vec![
        ty("whole", vec![lit("("), all, lit(")")]),
        ty("all", vec![word(), many(user("next", &[]))]),
        ty("next", next),
    ]
}

/// A text of parts that a type tells, which may be one of them.
fn looped(all: Vec<Attr>) -> Vec<Type> {
    let text = means(many(choice(vec![user("one", &[])])), Meaning::Text);
    vec![ty("whole", vec![text]), ty("one", vec![choice(all)])]
}

/// Letters that so many types lead to: each reads the next one, or reads it.
fn either(count: usize) -> Vec<Type> {
    let next = |at: usize| user(&format!("t{at}"), &[]);
    let whole = ty("whole", vec![means(next(0), Meaning::Text)]);
    let one = |at| ty(&format!("t{at}"), vec![choice(vec![next(at + 1); 2])]);
    let last = ty(&format!("t{count}"), vec![run(LETTERS, 0, None)]);
    let types = (0..count).map(one);
    [whole].into_iter().chain(types).chain([last]).collect()
}

fn number(digits: Attr, base: u32) -> Vec<Type> {
    vec![ty("whole", vec![means(digits, Meaning::Number { base })])]
}

fn types(shape: &str) -> Vec<Type> {
    let plain = ByteSet::of(b"<>\\").inverted();
    let part = || run(plain, 1, None);
    let coded = |digits: u64| {
        let digits = run(DIGITS, digits, Some(digits));
        let coded = vec![lit("\\"), means(digits, Meaning::Number { base: 10 })];
        let mut all = between(vec![part(), means(user("coded", &[]), Meaning::Char)]);
        all.push(ty("coded", coded));
        all
    };
    match shape {
        "parts" => between(vec![part(), stands("\\g", ">"), stands("\\b", "\\")]),
        "the plain part last" => between(vec![stands("\\g", ">"), part()]),
        "a run that has the mark of a part" => {
            between(vec![stands("\\g", ">"), run(LETTERS, 1, None), {
                run(ByteSet::of(b">").inverted(), 1, None)
            }])
        }
        "a part that starts as a run does" => {
            between(vec![stands("ab", "!"), run(LETTERS, 1, None)])
        }
        "short runs" => between(vec![run(plain, 1, Some(2)), stands("\\g", ">")]),
        "a part for two bytes" => between(vec![part(), stands("\\p", "<>")]),
        "parts of a code" => coded(3),
        "parts of a code of one digit" => coded(1),
        "an end that the text would read" => {
            let text = means(run(LETTERS, 1, None), Meaning::Text);
            let end = choice(vec![lit("--"), run(LETTERS, 1, Some(1))]);
            vec![ty("whole", vec![text, end])]
        }
        "two letters that the text would read" => {
            let text = means(run(LETTERS, 1, None), Meaning::Text);
            let end = Attr {
                repeat: Some(Repeat::Times(parse("2").unwrap())),
                ..lit("a")
            };
            vec![ty("whole", vec![text, end])]
        }
        "digits" => number(run(DIGITS, 1, None), 10),
        "three digits at least" => number(run(DIGITS, 3, None), 10),
        "digits by two" => number(many(run(DIGITS, 2, Some(2))), 10),
        "digits of eight" => number(run(ByteSet::span(b'0', b'7'), 1, None), 8),
        "deeper" => indented("next.length > 0"),
        "by an odd number" => indented("next.length % 2 == 1"),
        "by six" => indented("next.length == 6"),
        "a comma between" => separated(lit(",")),
        "a comma or a space between" => separated(choice(vec![lit(", "), lit(" ")])),
        "a comma or nothing between" => separated(choice(vec![lit(","), lit("")])),
        "digits after digits" => {
            let signs = run(DIGITS.or(ByteSet::of(b"+-")), 1, None);
            let number = means(signs, Meaning::Number { base: 10 });
            vec![ty("whole", vec![run(DIGITS, 0, None), number])]
        }
        "nothing after digits" => {
            let nothing = |bytes| means(lit(bytes), Meaning::Is(Constant::Null));
            let nothing = || choice(vec![nothing("0"), nothing("~")]);
            let after = vec![lit("("), run(DIGITS, 0, None), nothing(), lit(")")];
            let either = choice(vec![user("after", &[]), user("alone", &[])]);
            vec![
                ty("whole", vec![either]),
                ty("after", after),
                ty("alone", vec![lit("<"), nothing(), lit(">")]),
            ]
        }
        "digits after digits of a choice" => {
            let signs = run(DIGITS.or(ByteSet::of(b"+-")), 1, None);
            let number = means(signs, Meaning::Number { base: 10 });
            let digits = choice(vec![run(DIGITS, 0, None)]);
            vec![ty("whole", vec![digits, number])]
        }
        "digits after digits or a mark" => {
            let signs = run(DIGITS.or(ByteSet::of(b"+-")), 1, None);
            let number = means(signs, Meaning::Number { base: 10 });
            let digits = choice(vec![run(DIGITS, 0, None), lit("x")]);
            vec![ty("whole", vec![digits, number])]
        }
        "letters by a type" => looped(vec![run(LETTERS, 1, None)]),
        "letters, or this again" => looped(vec![run(LETTERS, 1, None), user("one", &[])]),
        "two ways to go on" => either(4),
        shape => panic!("no such shape: {shape}"),
    }
}

/// How a value is written, and as what. Both ways give the same.
fn written(shape: &str, data: &Put) -> String {
    let (way, printed) = both(types(shape), data);
    match printed {
        Some(printed) => format!("{way}: {}", printed.escape_ascii()),
        None => way.into(),
    }
}

/// The same for a description, the first of these types.
fn both(mut types: Vec<Type>, data: &Put) -> (&'static str, Option<Vec<u8>>) {
    let whole = types.remove(0);
    let library = Library::alone(Type { types, ..whole });
    let types = Types::new(&library);
    let of = || Of::Type(Frame::new(types.tree.roots()[0]));
    let write = || {
        let straight = types.straight(&of(), true);
        let straight = straight.and_then(|straight| straight.write(&types, &of(), Some(data)));
        (
            straight,
            Printer::new(&types, Some(data)).whole(of(), Some(data)),
        )
    };
    let made = std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(STACK);
        thread.spawn_scoped(scope, write).unwrap().join().unwrap()
    });
    match made {
        (None, Err(_)) => ("refused", None),
        (None, Ok(printed)) => ("in turn", Some(printed)),
        (Some(straight), printed) => {
            assert_eq!(Ok(&straight), printed.as_ref());
            ("at once", Some(straight))
        }
    }
}

#[test]
fn a_text_of_parts_is_written_at_once_when_each_byte_says_its_part() {
    table(
        r"
        parts => a>b\ => at once: <a\\gb\\b>
        parts => <a => refused
        the plain part last => a>b => at once: <a\\gb>
        a run that has the mark of a part => a>b => in turn: <a\\gb>
        => a\b => in turn: <a\\b>
        => \g => refused
        a part that starts as a run does => xab => at once: <xab>
        => ac => in turn: <ac>
        => abx => refused
        => !x => at once: <abx>
        short runs => abc => in turn: <abc>
        => a>c => in turn: <a\\gc>
        a part for two bytes => abc => at once: <abc>
        => a<>c => in turn: <a\\pc>
        => a<c => refused
        an end that the text would read => abc => at once: abc--
        two letters that the text would read => abc => refused
        parts of a code => a<b => at once: <a\\060b>
        parts of a code of one digit => a<b => refused
        letters by a type => abc => at once: abc
        => a1 => refused
        letters, or this again => abc => in turn: abc
        two ways to go on => abc => at once: abc
        ",
        |cells| written(cells[0], &Put::Str(cells[1].into())),
    );
}

/// A text that is gone through by its states is so within bounds. Past each,
/// it is read piece by piece, and gives the same.
#[test]
fn a_text_that_has_too_many_states_is_read_piece_by_piece() {
    let is_known = |mut types: Vec<Type>, text: &str| {
        let whole = types.remove(0);
        let library = Library::alone(Type { types, ..whole });
        let types = Types::new(&library);
        let of = Of::Type(Frame::new(types.tree.roots()[0]));
        let straight = types.straight(&of, true).expect("a short description");
        let own = straight.steps.texts.iter().find_map(|text| match text {
            steps::Text::Own(own) => Some(own),
            _ => None,
        });
        let own = own.expect("a text that stays as it is");
        own.states(&straight.program)
            .is_some_and(|states| states.end(text.as_bytes()).is_some())
    };
    let known = |counts: [usize; 4], types: &dyn Fn(usize) -> Vec<Type>, text: &str| {
        counts.map(|count| {
            let text = text.repeat(count);
            both(types(count), &Put::Str(text.clone()));
            is_known(types(count), &text)
        })
    };
    // Each type has two ways to read nothing, and what each of them asks for
    // is counted once: all the ways of all the types would not be gone through.
    assert_eq!(
        known([4, 5, 6, 16], &either, ""),
        [true, true, false, false]
    );
    // One state for each byte.
    let bytes = |count: usize| {
        let all = choice(vec![lit(&"a".repeat(count)), lit("")]);
        vec![ty("whole", vec![means(all, Meaning::Text)])]
    };
    assert_eq!(
        known([248, 249, 250, 251], &bytes, "a"),
        [true, true, false, false]
    );
    // One state for each time that a run is counted.
    let counted = |count: usize| {
        let all = choice(vec![run(LETTERS, count as u64, None), lit("")]);
        vec![ty("whole", vec![means(all, Meaning::Text)])]
    };
    assert_eq!(
        known([31, 32, 33, 34], &counted, "a"),
        [true, true, false, false]
    );
}

/// So it is of a structure, whether or not its constant is given, and where
/// there is nothing in a list.
#[test]
fn a_structure_is_written_at_once_by_its_names() {
    let named = |id: &str, attr| Attr {
        id: Some(id.into()),
        ..attr
    };
    let types = || {
        let word = means(run(LETTERS, 1, None), Meaning::Text);
        let kind = named("kind", lit("a"));
        let words = named("words", many(user("word", &[])));
        vec![
            ty("whole", vec![kind, words, lit(";")]),
            ty("word", vec![lit(","), word]),
        ]
    };
    let words = |all: &[&str]| {
        let all: Vec<Put> = all.iter().map(|one| Put::Str((*one).into())).collect();
        ("words", Put::List(all.into()))
    };
    let kind = |is: &str| ("kind", Put::Str(is.into()));
    let made = |all: &[(&str, Put)]| {
        let all = all.iter().map(|(name, is)| (name.to_string(), is.clone()));
        let (way, text) = both(types(), &Put::Map(all.collect()));
        (way, String::from_utf8(text.unwrap_or_default()).unwrap())
    };
    let at_once = |text: &str| ("at once", text.to_string());
    assert_eq!(made(&[]), at_once("a;"));
    assert_eq!(made(&[kind("a")]), at_once("a;"));
    assert_eq!(made(&[words(&[])]), at_once("a;"));
    assert_eq!(made(&[words(&["b", "c"]), kind("a")]), at_once("a,b,c;"));
    let refused = ("refused", String::new());
    assert_eq!(made(&[kind("b")]), refused);
    assert_eq!(made(&[kind("a"), ("other", words(&[]).1)]), refused);
}

/// What is written quickly up to a bound is written by the printer past it,
/// and is the same.
#[test]
fn a_text_past_a_bound_is_left_to_the_printer() {
    let word = || means(run(LETTERS, 1, None), Meaning::Text);
    let next = |at: usize| user(&format!("t{at}"), &[]);
    // `t0`, which leads to `last` after so many types.
    let chain = |count: usize, one: fn(Attr) -> Attr, last: Attr| -> Vec<Type> {
        let types = (0..count).map(|at| ty(&format!("t{at}"), vec![one(next(at + 1))]));
        types
            .chain([ty(&format!("t{count}"), vec![last])])
            .collect()
    };
    let after = |whole: Vec<Attr>, types: Vec<Type>| [vec![ty("whole", whole)], types].concat();
    let abc = || Put::Str("abc".into());
    let within =
        |count: usize, data: Put| (0..count).fold(data, |data, _| Put::List(vec![data].into()));
    // Lists in one another, with as many types between them, each a choice of
    // choices.
    let lists = |types: usize, choices: fn(Attr) -> Attr| {
        let list = means(user("list", &[]), Meaning::List);
        let mut all = chain(types, choices, choice(vec![list, word()]));
        all.push(ty("list", vec![lit("("), next(0), lit(")")]));
        after(vec![next(0)], all)
    };
    let nine = |one| (0..9).fold(one, |one, _| choice(vec![one]));
    // The value is 9, which only the second way can write. The first has a
    // digit for lower ones or one of `others`, which are not tried and start
    // with a minus, at a place where `line` must not be read.
    let is_nine = |line: Vec<Attr>, others: Vec<Attr>, types: Vec<Type>| -> Vec<Type> {
        let either = |one, other| choice(vec![one, other]);
        let not_line = What::Text(Text::Not(Box::new(user("line", &[]).what)));
        let number = |digits| means(run(digits, 1, None), Meaning::Number { base: 10 });
        let few = [others, vec![number(ByteSet::span(b'0', b'7'))]].concat();
        let is_none = means(lit("x"), Meaning::Is(Constant::Null));
        let all = vec![
            ty("whole", vec![either(user("one", &[]), user("two", &[]))]),
            ty("one", vec![user("start", &[]), choice(few)]),
            ty("start", vec![either(user("free", &[]), lit("#"))]),
            ty("free", vec![Attr::new(not_line)]),
            ty("two", vec![lit("<"), number(DIGITS)]),
            ty("line", line),
            ty("none", vec![lit("-"), is_none]),
        ];
        [all, types].concat()
    };
    let none = || user("none", &[]);
    let line = || vec![run(LETTERS, 1, None), lit("!")];
    let way = |bound: &str, count: usize| match bound {
        // Types and pieces of the description.
        "types" => {
            both(
                after(vec![next(0)], chain(count - 2, |one| one, word())),
                &abc(),
            )
            .0
        }
        "pieces" => {
            let pieces = [vec![lit("a"); count - 1], vec![word()]].concat();
            both(vec![ty("whole", pieces)], &abc()).0
        }
        // Types that are written inside one another, and choices with them.
        "lists of types" => both(lists(7, |one| one), &within(count, abc())).0,
        "lists of choices" => both(lists(7, nine), &within(count, abc())).0,
        // Choices in one another for one byte of a text.
        "choices of a byte" => {
            let text = means(many(choice(vec![next(0)])), Meaning::Text);
            let types = chain(
                count,
                |one| choice(vec![one]),
                choice(vec![stands("\\g", ">")]),
            );
            both(after(vec![text], types), &Put::Str(">".into())).0
        }
        // The same without an end: the first way to write a type is itself.
        "choices of itself" => {
            let text = means(many(choice(vec![next(0)])), Meaning::Text);
            let one = choice(vec![next(0), stands("\\g", ">")]);
            let types = after(vec![text], vec![ty("t0", vec![one])]);
            both(types, &Put::Str(">".repeat(count))).0
        }
        // Pieces that read a text, sixty-four for each of its bytes and for
        // sixteen more.
        "pieces of a text" => {
            let nothing = vec![lit(""); count - 2];
            let all = [nothing, vec![run(LETTERS, 1, None)]].concat();
            let text = means(user("all", &[]), Meaning::Text);
            both(after(vec![text], vec![ty("all", all)]), &abc()).0
        }
        // The same with types that are each the next one twice, and letters:
        // there is no end to where one stops and the next goes on.
        "types of a text" => {
            let twice = |at: usize| ty(&format!("t{at}"), vec![next(at + 1), next(at + 1)]);
            let last = ty(&format!("t{count}"), vec![run(LETTERS, 0, None)]);
            let types = (0..count).map(twice).chain([last]).collect();
            both(after(vec![means(next(0), Meaning::Text)], types), &abc()).0
        }
        // The longest run that is written where nothing says of what.
        "bytes of a run" => {
            let blank = run(ByteSet::of(b" "), count as u64, Some(count as u64));
            both(vec![ty("whole", vec![blank, word()])], &abc()).0
        }
        // An alternative that is not tried has to go with what is before it:
        // the bytes that are looked at once more to see it, the types and the
        // pieces that are gone through to know what it starts with, and the
        // pieces that a byte is looked at by.
        "bytes before" => {
            let mut types = is_nine(line(), vec![none()], vec![]);
            types[0].seq[0].means = Some(Meaning::List);
            types[1].seq.insert(1, word());
            types[4].seq.insert(1, word());
            types[4].seq.insert(2, lit(">"));
            let data = vec![Put::Str("a".repeat(count)), Put::Int(9)];
            both(types, &Put::List(data.into())).0
        }
        "types to a byte" => {
            let types = chain(count, |one| one, none());
            both(is_nine(line(), vec![next(0)], types), &Put::Int(9)).0
        }
        "pieces to a byte" => both(is_nine(line(), vec![none(); count], vec![]), &Put::Int(9)).0,
        "pieces of a byte" => {
            let not = Attr::new(What::Text(Text::Not(Box::new(lit("-").what))));
            let any = run(ByteSet::EMPTY.inverted(), 1, None);
            let one = |at: usize| ty(&format!("t{at}"), vec![not.clone(), any.clone()]);
            let line = vec![choice((0..count).map(next).collect())];
            both(
                is_nine(line, vec![none()], (0..count).map(one).collect()),
                &Put::Int(9),
            )
            .0
        }
        bound => panic!("no such bound: {bound}"),
    };
    table(
        "
        types => 999 => at once
        => 1000 => at once
        => 1001 => in turn
        pieces => 8191 => at once
        => 8192 => at once
        => 8193 => in turn
        lists of types => 201 => at once
        => 202 => at once
        => 203 => in turn
        => 226 => in turn
        => 227 => refused
        lists of choices => 107 => at once
        => 108 => at once
        => 109 => in turn
        => 111 => in turn
        => 112 => refused
        choices of a byte => 29 => at once
        => 30 => at once
        => 31 => in turn
        choices of itself => 1 => refused
        pieces of a text => 1214 => at once
        => 1215 => at once
        => 1216 => in turn
        types of a text => 7 => at once
        => 8 => at once
        => 9 => in turn
        => 60 => refused
        bytes of a run => 4095 => at once
        => 4096 => at once
        => 4097 => refused
        bytes before => 62 => at once
        => 63 => at once
        => 64 => in turn
        types to a byte => 59 => at once
        => 60 => at once
        => 61 => in turn
        pieces to a byte => 4997 => at once
        => 4998 => at once
        => 4999 => in turn
        pieces of a byte => 165 => at once
        => 166 => at once
        => 167 => in turn
        ",
        |cells| way(cells[0], cells[1].parse().unwrap()).to_string(),
    );
}

#[test]
fn a_number_has_the_digits_that_are_read() {
    table(
        "
        digits => 12 => at once: 12
        => -12 => refused
        three digits at least => 123 => at once: 123
        => 12 => refused
        digits by two => 1234 => at once: 1234
        => 123 => refused
        digits of eight => 64 => at once: 100
        ",
        |cells| written(cells[0], &Put::Int(cells[1].parse().unwrap())),
    );
}

/// The digits that come after others have to be those of the number alone:
/// what was written for a way of writing it that did not do is gone.
#[test]
fn a_number_is_written_in_each_of_its_ways_from_where_it_starts() {
    table(
        "
        digits after digits => +5 => at once: +5
        => -5 => at once: -5
        => 5 => refused
        digits after digits of a choice => +5 => in turn: +5
        digits after digits or a mark => +5 => in turn: +5
        digits by two => 0123 => at once: 0123
        ",
        |cells| written(cells[0], &Put::Word(cells[1].into())),
    );
}

/// Where one way goes against what was before, the next one may do.
#[test]
fn a_way_that_goes_against_what_was_before_leaves_the_others() {
    let expected = "at once: (~)";
    assert_eq!(written("nothing after digits", &Put::Null), expected);
}

#[test]
fn a_list_has_what_is_read_between_its_elements() {
    table(
        r"
        a comma between => a b => at once: (a,b)
        => a => at once: (a)
        a comma or a space between => a b => at once: (a b)
        a comma or nothing between => a b => refused
        deeper => a b => at once: :\n  a\n  b\n
        by an odd number => a b => at once: :\n a\n b\n
        by six => a b => refused
        ",
        |cells| {
            let words = cells[1].split(' ').map(|word| Put::Str(word.into()));
            written(cells[0], &Put::List(words.collect()))
        },
    );
}

#[test]
fn each_type_has_steps_of_its_own() {
    let types = vec![ty("one", vec![lit("1")]), ty("two", vec![lit("2")])];
    let library = Library::alone(Type {
        types,
        ..ty("whole", vec![user("one", &[]), user("two", &[])])
    });
    let types = Types::new(&library);
    let written = |name: &str| {
        let ty = types.tree.find_type(types.tree.roots()[0], &[name.into()]);
        let of = Of::Type(Frame::new(ty.expect("one of the types")));
        let straight = types.straight(&of, false).expect("a short description");
        straight.write(&types, &of, None)
    };
    let expected = [&b"1"[..], b"2"].map(|bytes| Some(bytes.to_vec()));
    assert_eq!(["one", "two"].map(written), expected);
}
