//! What holds of every description, on descriptions and bytes drawn at
//! random.

use std::cell::Cell;

use trame_cli::{Engine, Parser};
use trame_core::contents::Kind;
use trame_testing::descriptions::{Drawing, Sort, description, file};
use trame_testing::drawn::drawn;
use trame_testing::lowering::library;
use trame_testing::tag;

/// A parser for each engine, or nothing when a plan cannot say what is
/// described: every engine says so alike.
fn parsers(source: &str) -> Option<[Parser; 3]> {
    let library = library(source);
    let made = Engine::ALL.map(|engine| Parser::new(&library, engine));
    let refused = made.each_ref().map(|one| match one {
        Ok(_) => None,
        Err(why) => Some(why.to_string()),
    });
    assert!(
        refused.iter().all(|why| *why == refused[0]),
        "{refused:?}\n{source}"
    );
    if let Some(why) = &refused[0] {
        assert!(why.contains('/'), "refused by no name: {why}\n{source}");
        return None;
    }
    let [one, two, three] = made.map(Result::ok);
    Some([one?, two?, three?])
}

/// The reference engine with a description, or nothing when a plan cannot say
/// it: what one engine reads the others do.
fn parser(source: &str) -> Option<Parser> {
    Parser::new(&library(source), Engine::Reference).ok()
}

/// How many descriptions were drawn, how many of them a plan reads, and how
/// many inputs matched.
#[derive(Default, Debug)]
struct Seen {
    all: Cell<usize>,
    read: Cell<usize>,
    matched: Cell<usize>,
}

impl Seen {
    /// Whether what was drawn is worth it: most of it is read, and matches
    /// often enough.
    fn enough(&self) {
        let [all, read, matched] = [&self.all, &self.read, &self.matched].map(Cell::get);
        assert!(read * 10 > all * 9 && matched * 4 > all, "{self:?}");
    }
}

fn more(count: &Cell<usize>) {
    count.set(count.get() + 1);
}

#[tag(drawn, slow)]
#[test]
fn every_engine_reads_the_same() {
    let seen = Seen::default();
    drawn(300, 1500, |choices| {
        let inputs = [(); 4].map(|()| file(choices, 80));
        let source = description(choices);
        more(&seen.all);
        let Some([first, others @ ..]) = parsers(&source) else {
            return;
        };
        more(&seen.read);
        for input in inputs {
            let found = first.data(&input);
            let fields = first.fields(&input);
            let checked = first.check(&input);
            for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
                let what = || format!("{engine:?} on {input:?}\n{source}");
                assert_eq!(other.fields(&input), fields, "{}", what());
                assert_eq!(other.check(&input), checked, "{}", what());
                assert_eq!(
                    format!("{:?}", other.data(&input)),
                    format!("{found:?}"),
                    "{}",
                    what()
                );
            }
            // What is checked is what is read, up to the same byte.
            if let (Ok(found), Ok(checked)) = (found, checked) {
                let end = found.map(|data| data.end);
                assert_eq!(checked, end, "{input:?}\n{source}");
                seen.matched
                    .set(seen.matched.get() + usize::from(end.is_some()));
            }
        }
    });
    seen.enough();
}

/// The value of the instance `said`, as an expression that is only worth it
/// writes it, and a condition that holds of it alone. Nothing for what has
/// none, or for one that no expression writes.
fn holds_of(said: &str, value: Kind) -> Option<String> {
    Some(match value {
        Kind::Bool(true) => said.to_string(),
        Kind::Bool(false) => format!("(not {said})"),
        Kind::Int(value) => {
            let lowest = value.checked_sub(1)?;
            format!("({said} == {value} and {said} > {lowest} and {said}.to_s == \"{value}\")")
        }
        Kind::Float(value) if value.is_nan() => format!("({said} != {said})"),
        Kind::Float(value) if value.is_infinite() => {
            let side = if value > 0.0 { ">" } else { "<" };
            format!("({said} / 2.0 == {said} and {said} {side} 0.0)")
        }
        Kind::Float(value) => format!("({said} == {value:?} and {said} <= {value:?})"),
        Kind::Str(text)
            if !text.contains(|one: char| one.is_control() || "\"\\'".contains(one)) =>
        {
            let length = text.chars().count();
            format!("({said} == \"{text}\" and {said}.length == {length})")
        }
        Kind::Bytes(bytes) => {
            let length = bytes.len();
            format!("({said} == {bytes:?}.as<bytes> and {said}.length == {length})")
        }
        Kind::Named { name, .. } => format!("({said} == kinds::{name})"),
        _ => return None,
    })
}

/// A plan works out what decides of the bytes, and the data what an
/// instance gives: of the same expressions, both say the same.
#[tag(drawn, slow)]
#[test]
fn a_plan_takes_an_expression_for_what_the_data_says_it_is() {
    let seen = Seen::default();
    drawn(600, 900, |choices| {
        let input = file(choices, 80);
        let mut drawing = Drawing::new(choices);
        // Where the stream is does not change between the two: past the bits
        // of a byte that was begun.
        drawing.then("whole", "size: 0");
        let said = [0, 1, 2, 3].map(|at| {
            let sort = choices.pick(&Sort::ALL);
            let said = drawing.expr(choices, sort, 3);
            drawing.instance(&format!("said{at}"), &format!("value: '{said}'"));
            said
        });
        more(&seen.all);
        let Some(parser) = parser(&drawing.written()) else {
            return;
        };
        more(&seen.read);
        let Ok(Some(fields)) = parser.fields(&input) else {
            return;
        };
        // What cannot be worked out has no value in the data.
        let Ok(values) = parser.values(&input, &fields) else {
            return;
        };
        let mut asked = Vec::new();
        for (at, said) in said.iter().enumerate() {
            let value = values.contents.root().get(&format!("said{at}"));
            if let Some(holds) = value.and_then(|value| holds_of(said, value.kind())) {
                drawing.then(&format!("there{at}"), &format!("size: 0, if: '{holds}'"));
                asked.push(format!("\"there{at}\":"));
            }
        }
        let source = drawing.written();
        let Some(parser) = self::parser(&source) else {
            return;
        };
        let Ok(Some(data)) = parser.data(&input) else {
            return;
        };
        for there in asked {
            let found = data.json.contains(&there);
            assert!(found, "no {there} {input:?}\n{source}{}", data.json);
        }
        more(&seen.matched);
    });
    seen.enough();
}
