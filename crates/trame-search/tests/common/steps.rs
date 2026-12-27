//! What the tests of one move share: the moves of these words one after
//! the other, and bytes that have no structure. A test file has it as
//! `#[path = "common/steps.rs"] mod steps;`, beside `mod common;`.

#![allow(dead_code)]

use trame_core::model::Library;
use trame_score::{Files, score};
use trame_search::moves::{Kind, Proposal};
use trame_search::start;

use crate::common::{Random, holds, proposed, slices};

/// The move of these words on a description, when it is proposed.
pub fn the_move_on(library: &Library, files: &[Vec<u8>], words: &str) -> Option<Proposal> {
    let moves = proposed(library, files).moves.into_iter();
    moves.into_iter().find(|one| one.words == words)
}

/// The moves of these words, one after the other from the null: each is
/// proposed, gives a candidate that is possible, and gains what it was
/// estimated to gain.
#[track_caller]
pub fn the_moves(files: &[Vec<u8>], words: &[&str]) -> Proposal {
    let mut library = start();
    let mut last = None;
    for words in words {
        let Some(one) = the_move_on(&library, files, words) else {
            let moves = proposed(&library, files).moves.into_iter();
            let all: Vec<String> = moves.map(|one| one.words).collect();
            panic!("no move {words} among {all:#?}");
        };
        holds(&library, &one, files);
        library = one.library.clone();
        last = Some(one);
    }
    last.expect("a move")
}

/// The moves of one kind that are proposed on a description, each held to
/// the scorer: it is possible, and adds what it was estimated to add.
#[track_caller]
pub fn all_hold(library: &Library, files: &[Vec<u8>], kind: Kind) -> Vec<Proposal> {
    let moves = proposed(library, files).moves.into_iter();
    let moves: Vec<Proposal> = moves.filter(|one| one.kind == kind).collect();
    for one in &moves {
        holds(library, one, files);
    }
    moves
}

/// The words of the moves of one kind.
#[track_caller]
pub fn words(library: &Library, files: &[Vec<u8>], kind: Kind) -> Vec<String> {
    let moves = all_hold(library, files, kind).into_iter();
    moves.map(|one| one.words).collect()
}

/// How many of the files never seen a description reads.
#[track_caller]
pub fn read(library: &Library, seen: &[Vec<u8>], held: &[Vec<u8>]) -> usize {
    let (seen, held) = (slices(seen), slices(held));
    let files = Files {
        seen: &seen,
        held: &held,
    };
    score(library, &files).expect("possible").held.possible
}

/// How the bytes of a file are drawn, one by one.
type Draws = fn(&mut Random) -> u8;

/// A byte that is 0 but once in so many times.
fn mostly(random: &mut Random, one_in: usize) -> u8 {
    match random.below(one_in) {
        0 => random.below(256) as u8,
        _ => 0,
    }
}

/// Files of bytes that are drawn one by one, whatever the others are, each
/// set with what it is: of any value, mostly 0, 0 or 1, letters. The files
/// of a set have the lengths that `len` gives.
pub fn no_structure(
    seed: u64,
    files: usize,
    len: impl Fn(&mut Random) -> usize,
) -> Vec<(&'static str, Vec<Vec<u8>>)> {
    let mut random = Random::new(seed);
    let kinds: [(&str, Draws); 5] = [
        ("any value", |random| random.below(256) as u8),
        ("three in four are 0", |random| mostly(random, 4)),
        ("nineteen in twenty are 0", |random| mostly(random, 20)),
        ("0 or 1", |random| random.below(2) as u8),
        ("letters", |random| b"etaoinshrdlu"[random.below(12)]),
    ];
    let set = |(what, byte): (&'static str, Draws)| {
        let file = |random: &mut Random| {
            let len = len(random);
            (0..len).map(|_| byte(random)).collect::<Vec<u8>>()
        };
        (what, (0..files).map(|_| file(&mut random)).collect())
    };
    kinds.into_iter().map(set).collect()
}
