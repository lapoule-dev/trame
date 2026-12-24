//! What holds of every description, on descriptions and bytes drawn at
//! random.

use std::cell::Cell;

use trame_cli::{Engine, Parser};
use trame_testing::descriptions::{Drawing, Sort, description};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::lowering::library;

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
        assert!(read * 4 > all * 3 && matched * 2 > all, "{self:?}");
    }
}

fn more(count: &Cell<usize>) {
    count.set(count.get() + 1);
}

/// Bytes for a description that was drawn.
fn input(choices: &mut Choices) -> Vec<u8> {
    choices.bytes(40)
}

#[test]
fn every_engine_reads_the_same() {
    let seen = Seen::default();
    drawn(400, 700, |choices| {
        let source = description(choices);
        let inputs = [(); 4].map(|()| input(choices));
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

/// A plan works out what decides of the bytes, and the data what an
/// instance gives: of the same expression, both say the same.
#[test]
fn a_plan_decides_what_the_data_says() {
    let seen = Seen::default();
    drawn(400, 400, |choices| {
        let mut drawing = Drawing::default();
        drawing.fields(choices);
        // Where the stream is does not change between the two: past the bits
        // of a byte that was begun.
        drawing.then("whole", "size: 0");
        let said = drawing.expr(choices, Sort::Flag, 3);
        drawing.then("there", &format!("size: 0, if: '{said}'"));
        drawing.instance("said", &format!("value: '{said}'"));
        let source = drawing.written();
        let input = input(choices);
        more(&seen.all);
        let Some(parsers) = parsers(&source) else {
            return;
        };
        more(&seen.read);
        for parser in parsers {
            let Ok(Some(data)) = parser.data(&input) else {
                continue;
            };
            // What cannot be worked out has no value in the data.
            let said = match data.uncomputed.is_empty() {
                true => data.json.contains("\"said\":true"),
                false => continue,
            };
            let there = data.json.contains("\"there\":");
            assert_eq!(there, said, "{input:?}\n{source}{}", data.json);
            more(&seen.matched);
        }
    });
    seen.enough();
}
