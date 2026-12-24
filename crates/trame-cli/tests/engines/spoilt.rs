//! Whatever is described and whatever is read, a parser ends and does not
//! panic: what it cannot do is an error that every engine gives.

use std::cell::Cell;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread;
use std::time::Duration;

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_testing::descriptions::{description, file};
use trame_testing::drawn::{Choices, drawn};
use trame_testing::tag;

/// What takes the place of a word: what is of no sort that is wanted there,
/// leads back to itself, or is too much.
const ODD: &[&str] = &[
    "",
    "0xffffffffffffffff",
    "-1",
    "99999999999999999999999999999999999999999",
    "1e999",
    "_parent",
    "_root",
    "_index",
    "_io",
    "_",
    "t",
    "eos",
    "'",
    "\"",
    "{",
    "]",
    "é",
];

/// Has some words of a description stand where others were, or gone.
fn spoil(source: &str, places: &[(usize, usize)]) -> String {
    let mut words: Vec<&str> = Vec::new();
    let mut start = 0;
    let in_word = |one: char| one.is_alphanumeric() || one == '_';
    for (at, one) in source.char_indices() {
        let before = source[..at].chars().next_back();
        if at > start && !(in_word(one) && before.is_some_and(in_word)) {
            words.push(&source[start..at]);
            start = at;
        }
    }
    words.push(&source[start..]);
    // Another word that starts alike is another number, name or type: it is
    // a description more often than not.
    let has_digit = |at: &usize| words[*at].contains(|one: char| one.is_ascii_digit());
    let said: Vec<usize> = (0..words.len()).filter(has_digit).collect();
    for &(at, by) in places {
        let (place, any, by) = (said[at % said.len()], at % words.len(), by / 8);
        let start = |at: usize| words[at].chars().next().filter(|one| !one.is_ascii_digit());
        let alike = said.iter().filter(|at| start(**at) == start(place));
        let alike: Vec<usize> = alike.copied().collect();
        match by % 8 {
            0 => words[any] = ODD[by % ODD.len()],
            1 => words[place] = ODD[by % ODD.len()],
            _ => words[place] = words[alike[by % alike.len()]],
        }
    }
    words.concat()
}

/// What the engines say of these bytes, the same: whether they are read, or
/// nothing for a description that is refused.
fn engines_say(source: &str, input: &[u8]) -> Option<bool> {
    let library = Library::alone(import(source).ok()?);
    let read = |engine| {
        let parser = Parser::new(&library, engine).map_err(|why| why.to_string())?;
        let data = parser.data(input);
        let matched = matches!(data, Ok(Some(_)));
        let said = (data, parser.fields(input), parser.check(input));
        Ok::<_, String>((matched, format!("{said:?}")))
    };
    let [first, others @ ..] = Engine::ALL.map(read);
    for other in others {
        assert_eq!(other, first);
    }
    first.ok().map(|(matched, _)| matched)
}

/// As long as one may take, on a busy machine.
const LIMIT: Duration = Duration::from_secs(120);

#[tag(drawn, slow)]
#[test]
fn what_is_not_a_description_any_more_is_refused_or_ends() {
    let [refused, unmatched, matched] = [(); 3].map(|()| Cell::new(0));
    drawn(700, 700, |choices: &mut Choices| {
        let input = file(choices, 40);
        let places: Vec<_> = (0..1 + choices.below(3))
            .map(|_| (choices.below(1 << 20), choices.below(1 << 20)))
            .collect();
        let source = spoil(&description(choices), &places);
        let (over, wait) = channel();
        let of = (source.clone(), input.clone());
        thread::spawn(move || over.send(engines_say(&of.0, &of.1)));
        let seen = match wait.recv_timeout(LIMIT) {
            Ok(None) => &refused,
            Ok(Some(false)) => &unmatched,
            Ok(Some(true)) => &matched,
            Err(RecvTimeoutError::Timeout) => panic!("no end on {input:?}\n{source}"),
            Err(RecvTimeoutError::Disconnected) => panic!("a panic on {input:?}\n{source}"),
        };
        seen.set(seen.get() + 1);
    });
    // All three are met often: it is worth it.
    let seen = [refused, unmatched, matched].map(Cell::into_inner);
    assert!(seen.iter().all(|times| *times > 50), "{seen:?}");
}
