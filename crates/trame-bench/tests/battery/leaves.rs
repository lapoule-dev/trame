//! What reads each byte of a file, and what a description reads: said by an
//! engine and by the writer, and never by what gives prices.

use std::num::NonZero;
use std::sync::atomic::{AtomicUsize, Ordering};

use trame_bench::battery::format::{
    Format, Made, Unread, accepted, found, parser, read, refused, refuses,
};
use trame_bench::battery::table::DEVELOPMENT;
use trame_cli::{Engine, Functions, Parser};
use trame_core::model::Library;
use trame_testing::lowering::library;
use trame_testing::tag;

fn files(format: &Format, count: usize) -> Vec<Made> {
    let files = format.files(count, NonZero::new(2).unwrap());
    files.into_iter().map(Result::unwrap).collect()
}

/// A leaf by its bytes, its field and what it is.
type Told = (u64, u64, String, String);

/// The leaves that the scorer puts a price on, or why the file is not
/// possible under the description: none when it has no price for what the
/// description says.
fn priced(parser: &Parser, file: &[u8]) -> Option<Result<Vec<Told>, String>> {
    let told = |leaf: trame_score::Leaf| (leaf.start, leaf.end, leaf.path, leaf.what);
    match trame_score::leaves_parser(parser, file) {
        Ok(leaves) => Some(Ok(leaves.into_iter().map(told).collect())),
        Err(why) => Some(Err(why.impossible()?.to_string())),
    }
}

/// The scorer walks the fields of a file too, to put a price on each: on
/// the files of every format that it has a price for its leaves are those
/// that the battery reads the fields from, so that the two speak of the
/// same fields.
#[tag(slow)]
#[test]
fn the_leaves_of_a_file_are_those_that_the_scorer_puts_a_price_on() {
    let (mut formats, mut leaves) = (0, 0);
    for entry in DEVELOPMENT {
        let format = entry.format().unwrap();
        let files = files(&format, 8);
        if priced(format.reader(), &files[0].bytes).is_none() {
            continue;
        }
        formats += 1;
        for file in files {
            let told: Vec<Told> = (file.leaves.iter())
                .map(|leaf| (leaf.start, leaf.end, leaf.path.clone(), leaf.what.clone()))
                .collect();
            // The first that is another, and not all of them.
            let priced = priced(format.reader(), &file.bytes).unwrap().unwrap();
            let other = told
                .iter()
                .zip(&priced)
                .find(|(told, priced)| told != priced);
            assert_eq!(other, None, "{}", format.name);
            assert_eq!(told.len(), priced.len(), "{}", format.name);
            leaves += told.len();
        }
    }
    assert!(formats >= 20, "{formats} formats");
    assert!(leaves > 5_000, "{leaves} leaves");
}

/// What reads a file asks nothing of the scorer, and says of the files of
/// each format, and of those that are almost of it, what the scorer says of
/// them where it has a price: whether they are possible under the truth.
/// What was left out of a file is refused here and not there.
#[tag(slow)]
#[test]
fn the_files_that_are_read_are_those_that_the_scorer_finds_possible() {
    let (mut read, mut not) = (0, 0);
    for entry in DEVELOPMENT {
        let format = entry.format().unwrap();
        let files = files(&format, 4);
        let wrong = format.wrong(&files, &format.tags(&files), 12);
        let wrong = wrong.iter().map(|one| &one.bytes[..]);
        for file in files.iter().map(|file| &file.bytes[..]).chain(wrong) {
            let found = found(format.reader(), file).err();
            let left_out = |why: &Unread| why.to_string().starts_with("left out: ");
            let ours = found.clone().filter(|why| !left_out(why));
            if let Some(theirs) = priced(format.reader(), file) {
                assert_eq!(ours.is_some(), theirs.is_err(), "{}: {ours:?}", format.name);
            }
            match found {
                None => read += 1,
                Some(_) => not += 1,
            }
        }
    }
    assert!(read > 200 && not > 200, "{read} read, {not} not");
}

/// Why the description refuses each file, one line for each.
fn refusals(library: &Library, files: &[&[u8]]) -> Vec<Option<String>> {
    let parser = parser(library).unwrap();
    files.iter().map(|file| refused(&parser, file)).collect()
}

#[test]
fn a_file_is_read_to_its_last_byte_with_nothing_left_out() {
    let source = "{meta: {id: t}, seq: [{id: a, type: u1}, {id: b, contents: x}], \
        instances: {c: {pos: a, contents: x}}}";
    let files: [&[u8]; 5] = [b"\x01x", b"\x01xy", b"\x01y", b"\x02x", b""];
    let why = [
        // Read whole: `c` reads again what `b` has.
        None,
        Some("2 bytes read of 3"),
        // What was found there is not told.
        Some("not read: at byte 1, in b: expected the bytes 78 (\"x\")"),
        // The engine goes on without what it cannot read at a position.
        Some("left out: c (t/c): the bytes at its position do not match"),
        Some("not read: at byte 0, in a: the end comes too soon: 1 byte wanted, 0 left"),
    ];
    let why = why.map(|why| Some(format!("it does not read it: {}", why?)));
    assert_eq!(refusals(&library(source), &files), why);
}

/// A description that reads a file and could not have written it does not
/// say what the file is: here with bytes that a function decodes to others
/// each time.
#[test]
fn a_file_that_is_not_made_again_is_not_read() {
    let source = "{meta: {id: t}, seq: [{id: a, size: 2, process: other, type: r}], \
        types: {r: {seq: [{id: n, type: u1}]}}}";
    let of = |by: usize| {
        let count = AtomicUsize::new(0);
        let functions = Functions::new().with("other", move |_| {
            let given = count.fetch_add(by, Ordering::Relaxed) as u8;
            Ok(Box::new(move |_: &[u8]| Ok(vec![given])))
        });
        Parser::new_with(&library(source), &[], Engine::Reference, &functions).unwrap()
    };
    assert_eq!(read(&of(0), b"ab").map(|leaves| leaves.len()), Ok(1));
    let why = "not made again: a.n: 0 is given, and 2 follows from the rest";
    assert_eq!(read(&of(1), b"ab"), Err(Unread::Refused(why.into())));
}

/// A description of which the engine gives up on some files: after a zero
/// it reads a type that holds itself, with no end.
pub fn endless() -> Library {
    library(
        "{meta: {id: t}, seq: [{id: a, type: u1}, {id: b, type: loops, if: a == 0}], \
        types: {loops: {seq: [{id: c, type: loops}]}}}",
    )
}

/// A file that the engine gives up on is neither read nor refused.
#[test]
fn a_file_that_is_given_up_on_is_not_refused() {
    let parser = parser(&endless()).unwrap();
    for gave_up in [found(&parser, b"\0").err(), accepted(&parser, b"\0").err()] {
        let Some(Unread::GaveUp(why)) = &gave_up else {
            panic!("{gave_up:?}");
        };
        let told = gave_up.as_ref().map(Unread::to_string);
        assert_eq!(told, Some(format!("the engine gave up: {why}")));
    }
    assert!(!refuses(&parser, b"\0") && refused(&parser, b"\0").is_none());
    assert!(accepted(&parser, b"\x01").is_ok());
    assert!(refuses(&parser, b"\x01\x01"));
}
