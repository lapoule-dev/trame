//! Which texts are written straight on, by what their descriptions look
//! like, and which are left to the printer: a description that nearly has a
//! shape that is known goes the general way, and gives the right bytes.

use trame_testing::tables::table;

use super::super::{Frame, Of, Printer, Types};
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
        "letters by a type" => looped(vec![run(LETTERS, 1, None)]),
        "letters, or this again" => looped(vec![run(LETTERS, 1, None), user("one", &[])]),
        "two ways to go on" => either(4),
        shape => panic!("no such shape: {shape}"),
    }
}

/// How a value is written, and as what. Both ways give the same.
fn written(shape: &str, data: &Put) -> String {
    let mut types = types(shape);
    let whole = types.remove(0);
    let library = Library::alone(Type { types, ..whole });
    let types = Types::new(&library);
    let of = || Of::Type(Frame::new(types.tree.roots()[0]));
    let straight = types.straight(&of(), true).expect("a short description");
    let straight = straight.write(&types, &of(), Some(data));
    let printed = Printer::new(&types, Some(data)).whole(of(), Some(data));
    match (straight, printed) {
        (None, Err(_)) => "refused".into(),
        (straight, printed) => {
            let printed = printed.unwrap();
            let way = match &straight {
                Some(_) => "at once",
                None => "in turn",
            };
            assert_eq!(straight.unwrap_or(printed.clone()), printed, "{shape}");
            format!("{way}: {}", printed.escape_ascii())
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

/// Each type has two ways to read nothing, and what each of them asks for is
/// counted once: all the ways of all the types would not be gone through.
#[test]
fn a_text_that_ends_in_too_many_ways_is_read_piece_by_piece() {
    let is_known = |count| {
        let mut types = either(count);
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
        let states = own.states(&straight.program).expect("a few states");
        states.end(b"").is_some()
    };
    assert_eq!([4, 12, 16].map(is_known), [true, false, false]);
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

/// A type that is twice the next one, sixty times over, and reads letters:
/// there is no end to where one stops and the next goes on.
#[test]
fn a_text_that_is_read_in_too_many_pieces_is_left_to_the_printer() {
    let next = |at: usize| user(&format!("t{at}"), &[]);
    let mut types: Vec<Type> = (0..60)
        .map(|at| ty(&format!("t{at}"), vec![next(at + 1), next(at + 1)]))
        .collect();
    types.push(ty("t60", vec![run(LETTERS, 0, None)]));
    let library = Library::alone(Type {
        types,
        ..ty("whole", vec![means(next(0), Meaning::Text)])
    });
    let types = Types::new(&library);
    let of = Of::Type(Frame::new(types.tree.roots()[0]));
    let straight = types.straight(&of, true).expect("a short description");
    let made = straight.write(&types, &of, Some(&Put::Str("abc".into())));
    assert_eq!(made, None);
}
