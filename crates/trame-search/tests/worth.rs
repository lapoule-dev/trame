//! What a search proposes is worth saying, and what it claims is counted:
//! a chain is proposed only when its walking shows more than the
//! description grows by to say it, and a number put where no size is said
//! claims the width.

mod common;

use common::{ONE, Random, holds, proposed, record, slices};
use serde_json::json;
use trame_core::model::Library;
use trame_score::{Files, description_bits, score};
use trame_search::moves::{Kind, Proposal};
use trame_search::{Limits, outline, predicted_read, search, start};

/// The move of these words on a description, when it is proposed.
fn the_move_on(library: &Library, files: &[Vec<u8>], words: &str) -> Option<Proposal> {
    let moves = proposed(library, files).moves.into_iter();
    moves.into_iter().find(|one| one.words == words)
}

/// The move of these words on the null, when it is proposed.
fn the_move(files: &[Vec<u8>], words: &str) -> Option<Proposal> {
    the_move_on(&start(), files, words)
}

/// How many of the files never seen a description reads, and the writer
/// makes again, when it is possible on the files seen.
fn read(library: &Library, seen: &[Vec<u8>], held: &[Vec<u8>]) -> usize {
    let (seen, held) = (slices(seen), slices(held));
    let files = Files {
        seen: &seen,
        held: &held,
    };
    score(library, &files).expect("possible").held.possible
}

/// Files of two records of a tag of one byte, a length of one byte and as
/// many bytes, the second of the tag 0, then sixty bytes: of any value, or
/// three in four of them worth 0.
fn two_records(seed: u64, files: usize, zeros: bool) -> Vec<Vec<u8>> {
    let mut random = Random::new(seed);
    let record = |tag: u8, len: usize, random: &mut Random| {
        [&[tag, len as u8][..], &random.bytes(len)].concat()
    };
    let file = |random: &mut Random| {
        let lens = (4 + random.below(8), 3 + random.below(4));
        let rest = match zeros {
            true => random.among(&[0, 0, 0, 1], 60),
            false => random.bytes(60),
        };
        let records = [record(7, lens.0, random), record(0, lens.1, random)];
        [records.concat(), rest].concat()
    };
    (0..files).map(|_| file(&mut random)).collect()
}

#[test]
fn a_walk_that_stops_on_a_value_that_is_everywhere_shows_no_chain() {
    let words = "null/f0: records of a tag of one byte, a length u1 and length bytes, \
                 until the tag 0x0";
    // The tag 0 is rare among the bytes: that every file has a record of
    // it after one other is no accident.
    let rare = two_records(1, 60, false);
    let chain = the_move(&rare, words).expect("a chain");
    holds(&start(), &chain, &rare);
    // More than half of the bytes are worth 0: a walk of two records over
    // any bytes is as likely as not to stop on one. The same walks show
    // nothing, however many files there are.
    assert_eq!(the_move(&two_records(1, 60, true), words), None);
    assert_eq!(the_move(&two_records(1, 600, true), words), None);
}

#[test]
fn a_chain_is_proposed_when_its_walking_is_worth_more_than_saying_it() {
    // Each file is four records, 36 bytes in all, to its end: a walk over
    // bytes that have no records lands there with 4 chances in 36.
    let files = |count: usize| {
        let mut random = Random::new(2);
        let lens = [5, 7, 6, 6];
        let file = |file: usize, random: &mut Random| {
            let records = (0..4).map(|at| record(0xa0, &random.bytes(lens[(file + at) % 4])));
            records.collect::<Vec<_>>().concat()
        };
        (0..count)
            .map(|at| file(at, &mut random))
            .collect::<Vec<_>>()
    };
    let words = "null/f0: records of a tag of one byte, a length u2be and length - 2 bytes, \
                 to the end";
    let chain = the_move(&files(100), words).expect("a chain");
    // The bits that the description grows by to say the chain, and the
    // fewest files whose walks are worth more: each shows log2(36 / 4).
    let grown = description_bits(&chain.library) - description_bits(&start());
    let each = 9.0f64.log2();
    let fewest = (grown / each).floor() as usize + 1;
    assert!(fewest > 10 && fewest < 100, "{fewest}");
    assert_eq!(the_move(&files(fewest - 1), words), None);
    let chain = the_move(&files(fewest), words).expect("a chain");
    holds(&start(), &chain, &files(fewest));
}

const MAGIC: &str = "null/f0: starts with the 5 bytes 4d 41 47 49 43";

/// Files that are `MAGIC` and two bytes, of three values.
fn two_after(seed: u64, files: usize) -> Vec<Vec<u8>> {
    let mut random = Random::new(seed);
    let lasts: [&[u8]; 3] = [b"\x01\x02", b"\x02\x01", b"\x12\x34"];
    let file = |random: &mut Random| [b"MAGIC", lasts[random.below(3)]].concat();
    (0..files).map(|_| file(&mut random)).collect()
}

#[test]
fn a_number_put_where_no_size_is_said_claims_the_width() {
    let seen = two_after(3, 30);
    let magic = the_move(&seen, MAGIC).expect("a prefix");
    // What follows the constant goes to the end of the file, and has two
    // bytes in each file seen: nothing else says that it has two.
    let number = the_move_on(&magic.library, &seen, "null/f1: a number, u2be");
    let number = number.expect("a number");
    assert_eq!(
        outline(&number.library),
        "f0: constant 4d 41 47 49 43\nf1: u2be\n"
    );
    assert_eq!(
        (number.kind, number.claims, number.files),
        (Kind::Number, true, 30)
    );
    holds(&magic.library, &number, &seen);
    // Files never seen with two bytes there, with three and with one: the
    // constant alone reads the three, and the number the first only.
    let held = [&b"MAGIC\x01\x02"[..], b"MAGIC\x01\x02\x03", b"MAGIC\x01"].map(<[u8]>::to_vec);
    assert_eq!(read(&magic.library, &seen, &held), 3);
    assert_eq!(read(&number.library, &seen, &held), 1);
}

#[test]
fn a_number_put_on_bytes_of_a_fixed_size_claims_nothing() {
    // The first two bytes cut out are two bytes when they are there: a
    // number reads the same bytes, and refuses no file that the cut reads.
    let seen = two_after(4, 30);
    let cut = the_move(&seen, "null/f0: its first 2 bytes apart").expect("a cut");
    let number = the_move_on(&cut.library, &seen, "null/f0: a number, u2be");
    let number = number.expect("a number");
    assert_eq!((number.kind, number.claims), (Kind::Number, false));
    let held = [&b"MAGIC\x01\x02"[..], b"MAGIC\x01\x02\x03", b"M", b""].map(<[u8]>::to_vec);
    assert_eq!(read(&cut.library, &seen, &held), 4);
    assert_eq!(read(&number.library, &seen, &held), 4);
    // Of the other moves, a constant and a chain are claims, and a cut is
    // not.
    assert!(the_move(&seen, MAGIC).expect("a prefix").claims);
    assert!(!cut.claims);
    let ended: Vec<Vec<u8>> = seen
        .iter()
        .map(|file| [&file[5..], b"END."].concat())
        .collect();
    let suffix = the_move(&ended, "null/f0: ends with the 4 bytes 45 4e 44 2e");
    assert!(suffix.expect("a suffix").claims);
    let chain = "null/f0: records of a tag of one byte, a length u1 and length bytes, \
                 until the tag 0x0";
    assert!(
        the_move(&two_records(1, 60, false), chain)
            .expect("a chain")
            .claims
    );
}

#[test]
fn a_search_counts_a_number_that_claims_the_width_with_its_files() {
    let seen = two_after(5, 30);
    let limits = Limits {
        budget: 30,
        threads: ONE,
        ..Limits::default()
    };
    let found = search(&slices(&seen), &[], &limits).unwrap();
    let words = "null/f1: a number, u2be";
    let after_magic = |node: &&trame_search::Node| {
        let parent = node.parent.map(|parent| found.nodes[parent].words.as_str());
        node.words == words && parent == Some(MAGIC)
    };
    let number = found.nodes.iter().find(after_magic).expect("the number");
    let told: Vec<(Kind, &str, usize)> = number
        .claims
        .iter()
        .map(|claim| (claim.kind, claim.words.as_str(), claim.files))
        .collect();
    assert_eq!(told, [(Kind::Prefix, MAGIC, 30), (Kind::Number, words, 30)]);
    // Two claims that the thirty files show: 1 - 31 / (32 * 32) each.
    let each = 1.0 - 31.0 / 1024.0;
    assert!((number.predicted_read - each * each).abs() < 1e-12);
    assert_eq!(number.predicted_read, predicted_read(&number.claims, 30));
    let printed = json!(found);
    let second = json!({"kind": "number", "move": words, "files": 30});
    assert_eq!(printed["nodes"][number.id]["claims"][1], second);
    // Files that start with two bytes of three values and go on with any
    // bytes: the two are cut out, and the number put on them adds no claim.
    let mut random = Random::new(6);
    let heads: [&[u8]; 3] = [b"\x01\x02", b"\x02\x01", b"\x12\x34"];
    let file = |random: &mut Random| [heads[random.below(3)], &random.bytes(30)].concat();
    let seen: Vec<Vec<u8>> = (0..30).map(|_| file(&mut random)).collect();
    let found = search(&slices(&seen), &[], &limits).unwrap();
    let is = |node: &&trame_search::Node| node.words == "null/f0: a number, u2be";
    let number = found.nodes.iter().find(is).expect("the number");
    let parent = &found.nodes[number.parent.unwrap()];
    assert_eq!(parent.words, "null/f0: its first 2 bytes apart");
    assert_eq!((number.claims.len(), number.predicted_read), (0, 1.0));
}
