//! A move claims only what the files show: a relation needs something that
//! varies, and a constant needs two views.

mod common;

use common::{Random, holds, proposed, record};
use trame_search::moves::{Kind, Proposal};
use trame_search::{outline, start};

/// The move of these words on the null, when it is proposed.
fn the_move(files: &[Vec<u8>], words: &str) -> Option<Proposal> {
    let moves = proposed(&start(), files).moves.into_iter();
    moves.into_iter().find(|one| one.words == words)
}

/// Files of four records each, whose bodies have so many bytes.
fn of_bodies(seed: u64, files: usize, len: impl Fn(usize, usize) -> usize) -> Vec<Vec<u8>> {
    let mut random = Random::new(seed);
    let tags = [0xa0, 0xa1, 0xa0, 0xa2];
    let file = |file: usize, random: &mut Random| {
        let records = (0..4).map(|at| record(tags[at], &random.bytes(len(file, at))));
        records.collect::<Vec<_>>().concat()
    };
    (0..files).map(|at| file(at, &mut random)).collect()
}

const TO_THE_END: &str =
    "null/f0: records of a tag of one byte, a length u2be and length - 2 bytes, to the end";

#[test]
fn a_chain_whose_length_never_varies_is_not_proposed() {
    // Every record of every file has six bytes: its length is always 8.
    // The walk lands on the end of each file, and shows no length.
    let same = of_bodies(1, 6, |_, _| 6);
    assert_eq!(proposed(&start(), &same).drafted.get(&Kind::Chain), None);
    // One record of one file has a byte more: the length is 8 or 9.
    let other = of_bodies(1, 6, |file, at| 6 + usize::from((file, at) == (4, 2)));
    let chain = the_move(&other, TO_THE_END).expect("a chain");
    holds(&start(), &chain, &other);
}

#[test]
fn the_lengths_that_count_are_those_of_the_records_that_a_chain_reads() {
    // Three records of six bytes, one of the tag 0xee, then two records of
    // which one is longer: the lengths vary to the end, and do not before
    // the tag 0xee.
    let mut random = Random::new(2);
    let file = |random: &mut Random| {
        let records = [
            (0xa0, 6),
            (0xa1, 6),
            (0xa0, 6),
            (0xee, 6),
            (0xa1, 10),
            (0xa2, 6),
        ];
        let records = records.map(|(tag, len)| record(tag, &random.bytes(len)));
        records.concat()
    };
    let files: Vec<Vec<u8>> = (0..6).map(|_| file(&mut random)).collect();
    let chain = the_move(&files, TO_THE_END).expect("a chain");
    holds(&start(), &chain, &files);
    let until = TO_THE_END.replace("to the end", "until the tag 0xee");
    assert_eq!(the_move(&files, &until), None);
    // Until a tag that comes after the longer record, they vary.
    let until = TO_THE_END.replace("to the end", "until the tag 0xa2");
    let chain = the_move(&files, &until).expect("a chain");
    holds(&start(), &chain, &files);
}

/// How many prefixes and how many suffixes are proposed for the null.
fn constants(files: &[Vec<u8>]) -> (Option<u64>, Option<u64>) {
    let drafted = proposed(&start(), files).drafted;
    let of = |kind: Kind| drafted.get(&kind).copied();
    (of(Kind::Prefix), of(Kind::Suffix))
}

#[test]
fn one_view_shows_no_constant() {
    // One file: nothing says that another starts or ends as it does.
    let one = vec![[&b"MAGIC"[..], &Random::new(3).bytes(40), b"END."].concat()];
    assert_eq!(constants(&one), (None, None));
    // A second file that starts the same: the start is proposed, and not
    // the end, which differs.
    let two = vec![
        one[0].clone(),
        [&b"MAGIC"[..], &Random::new(4).bytes(30)].concat(),
    ];
    assert_eq!(constants(&two), (Some(1), None));
    let prefix = the_move(&two, "null/f0: starts with the 5 bytes 4d 41 47 49 43");
    let prefix = prefix.expect("a prefix");
    assert_eq!(
        outline(&prefix.library),
        "f0: constant 4d 41 47 49 43\nf1: bytes [to the end]\n"
    );
    holds(&start(), &prefix, &two);
    // And one that ends the same: the end is proposed.
    let two = vec![
        one[0].clone(),
        [&Random::new(5).bytes(30)[..], b"END."].concat(),
    ];
    assert_eq!(constants(&two), (None, Some(1)));
    let suffix = the_move(&two, "null/f0: ends with the 4 bytes 45 4e 44 2e");
    holds(&start(), &suffix.expect("a suffix"), &two);
}

#[test]
fn two_views_in_one_file_show_a_constant() {
    // One file of four records, whose bodies all start with the same two
    // bytes: the body is seen four times.
    let mut random = Random::new(6);
    let bodies = [9, 14, 11, 9].map(|len| [&b"ID"[..], &random.bytes(len)].concat());
    let tags = [0xa0, 0xa1, 0xa0, 0xa2];
    let records = [0, 1, 2, 3].map(|at| record(tags[at], &bodies[at]));
    let one = vec![records.concat()];
    let chain = the_move(&one, TO_THE_END).expect("a chain");
    let moves = proposed(&chain.library, &one).moves;
    let words = "null::t0/f2: starts with the 2 bytes 49 44";
    let prefix = moves.iter().find(|one| one.words == words);
    holds(&chain.library, prefix.expect("a prefix"), &one);
}
