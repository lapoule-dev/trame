//! What a search proposes is worth saying: a chain is proposed only when
//! its walking shows more than the description grows by to say it.

mod common;

use common::{Random, holds, proposed, record};
use trame_score::description_bits;
use trame_search::moves::Proposal;
use trame_search::start;

/// The move of these words on the null, when it is proposed.
fn the_move(files: &[Vec<u8>], words: &str) -> Option<Proposal> {
    let moves = proposed(&start(), files).moves.into_iter();
    moves.into_iter().find(|one| one.words == words)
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
