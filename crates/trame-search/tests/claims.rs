//! A move claims only what the files show: a relation needs something that
//! varies, a constant needs two views, and a field cut out refuses no file.

mod common;

use common::{ONE, Random, holds, proposed, record, recorded, slices};
use trame_core::model::Library;
use trame_score::{Files, score};
use trame_search::moves::{Kind, Proposal};
use trame_search::views::leaves;
use trame_search::{outline, start};

/// The move of these words on a description, when it is proposed.
fn the_move_on(library: &Library, files: &[Vec<u8>], words: &str) -> Option<Proposal> {
    let moves = proposed(library, files).moves.into_iter();
    moves.into_iter().find(|one| one.words == words)
}

/// The move of these words on the null, when it is proposed.
fn the_move(files: &[Vec<u8>], words: &str) -> Option<Proposal> {
    the_move_on(&start(), files, words)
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

/// Bytes that start with three of two values, then so many of any value:
/// the three are worth cutting apart.
fn headed(random: &mut Random, len: usize) -> Vec<u8> {
    [random.among(b"\x00\x01", 3), random.bytes(len)].concat()
}

/// How many of the files never seen a description reads, and the writer
/// makes again, when it is possible on the files seen.
fn read(library: &Library, seen: &[Vec<u8>], held: &[Vec<u8>]) -> usize {
    let (seen, held) = (slices(seen), slices(held));
    let files = Files {
        seen: &seen,
        held: &held,
    };
    let score = score(library, &files).expect("possible on the files seen");
    assert_eq!(score.held.files, held.len());
    score.held.possible
}

#[test]
fn a_field_cut_out_refuses_no_file_that_is_shorter_than_the_cut() {
    // Every file seen is long.
    let mut random = Random::new(7);
    let seen: Vec<Vec<u8>> = (0..40).map(|_| headed(&mut random, 30)).collect();
    let cut = the_move(&seen, "null/f0: its first 3 bytes apart").expect("a cut");
    assert_eq!(
        outline(&cut.library),
        "f0: bytes [3], when there is room\nf1: bytes [to the end]\n"
    );
    // It is possible, and gains what it said: the files seen cost as much
    // as if the field were always there, and the description says more.
    holds(&start(), &cut, &seen);
    // Files never seen of no byte, of two, of three and of many: each is
    // read and made again.
    let held = [vec![], vec![1, 0], vec![1, 0, 1], headed(&mut random, 9)];
    assert_eq!(read(&cut.library, &seen, &held), 4);
}

/// Files of records whose bodies start as [`headed`] says, each of twelve
/// bytes at least.
fn long_bodies(random: &mut Random, files: usize) -> Vec<Vec<u8>> {
    let file = |random: &mut Random| {
        let tags = [0xa0, 0xa1, 0xa0, 0xa2];
        let body = |random: &mut Random| {
            let len = 9 + random.below(9);
            headed(random, len)
        };
        let records = tags.map(|tag| record(tag, &body(random)));
        records.concat()
    };
    (0..files).map(|_| file(random)).collect()
}

#[test]
fn a_field_cut_out_of_a_body_refuses_no_body_that_is_shorter() {
    let mut random = Random::new(8);
    let seen = long_bodies(&mut random, 12);
    let chain = the_move(&seen, TO_THE_END).expect("a chain");
    let words = "null::t0/f2: its first 3 bytes apart";
    let cut = the_move_on(&chain.library, &seen, words).expect("a cut");
    let lines = [
        "f0: structure, repeated to the end",
        "  tag: u1",
        "  length: u2be",
        "  f2: structure [length - 2]",
        "    f0: bytes [3], when there is room",
        "    f1: bytes [to the end]",
        "",
    ];
    assert_eq!(outline(&cut.library), lines.join("\n"));
    holds(&chain.library, &cut, &seen);
    // Files never seen with a body of two bytes, and with one of none,
    // among bodies that are long.
    let short = |body: &[u8], random: &mut Random| {
        let long = headed(random, 12);
        [record(0xa0, &long), record(0xa1, body), record(0xa2, &long)].concat()
    };
    let held = [short(&[1, 0], &mut random), short(&[], &mut random)];
    assert_eq!(read(&cut.library, &seen, &held), 2);
    // The chain alone reads them too: the cut took nothing away.
    assert_eq!(read(&chain.library, &seen, &held), 2);
}

#[test]
fn a_number_put_on_a_field_cut_out_is_there_when_there_is_room() {
    // Files that start with two bytes of three values.
    let mut random = Random::new(9);
    let heads: [&[u8]; 3] = [b"\x01\x02", b"\x02\x01", b"\x12\x34"];
    let file = |random: &mut Random| [heads[random.below(3)], &random.bytes(30)].concat();
    let seen: Vec<Vec<u8>> = (0..40).map(|_| file(&mut random)).collect();
    let cut = the_move(&seen, "null/f0: its first 2 bytes apart").expect("a cut");
    let number = the_move_on(&cut.library, &seen, "null/f0: a number, u2be");
    let number = number.expect("a number");
    assert_eq!(
        outline(&number.library),
        "f0: u2be, when there is room\nf1: bytes [to the end]\n"
    );
    holds(&cut.library, &number, &seen);
    // A file of one byte has no number, and is read.
    let held = [vec![0x12], vec![0x12, 0x34], vec![]];
    assert_eq!(read(&number.library, &seen, &held), 3);
}

#[test]
fn a_cut_inside_bytes_of_a_fixed_size_has_no_condition() {
    // Two bytes come before the records: a chain says so, and it is a
    // claim. What is cut inside them is always there.
    let seen = recorded(&mut Random::new(10), 14, false);
    let words = "null/f0: after 2 bytes, records of a tag of one byte, a length u2be and \
                 length - 2 bytes, until the tag 0xee";
    let chain = the_move(&seen, words).expect("a chain");
    assert!(outline(&chain.library).starts_with("f0: bytes [2]\nf1: structure"));
    let cut = the_move_on(&chain.library, &seen, "null/f0: its first 1 bytes apart");
    let cut = cut.expect("a cut");
    let lines = "f0: bytes [1]\nf1: bytes [1]\nf2: structure, repeated until";
    assert!(
        outline(&cut.library).starts_with(lines),
        "{}",
        outline(&cut.library)
    );
    holds(&chain.library, &cut, &seen);
    // Nor has a number put on one of them.
    let number = the_move_on(&cut.library, &seen, "null/f0: a number, u1");
    let number = number.expect("a number");
    let lines = "f0: u1\nf1: bytes [1]\nf2: structure, repeated until";
    assert!(
        outline(&number.library).starts_with(lines),
        "{}",
        outline(&number.library)
    );
    holds(&cut.library, &number, &seen);
}

#[test]
fn what_is_made_of_a_field_cut_out_keeps_its_condition_but_a_constant() {
    // Files that start with one byte that is always the same, then three
    // of two values.
    let mut random = Random::new(11);
    let file = |random: &mut Random| [&[7][..], &headed(random, 30)].concat();
    let seen: Vec<Vec<u8>> = (0..30).map(|_| file(&mut random)).collect();
    let on = |library: &Library, words: &str| {
        the_move_on(library, &seen, words).unwrap_or_else(|| panic!("no move {words}"))
    };
    let four = on(&start(), "null/f0: its first 4 bytes apart");
    // A cut inside it: each part is there when there is room for it.
    let inside = on(&four.library, "null/f0: its first 1 bytes apart");
    let lines = [
        "f0: bytes [1], when there is room",
        "f1: bytes [3], when there is room",
        "f2: bytes [to the end]",
        "",
    ];
    assert_eq!(outline(&inside.library), lines.join("\n"));
    holds(&four.library, &inside, &seen);
    // It is the description that two cuts of the bytes to the end give.
    let one = on(&start(), "null/f0: its first 1 bytes apart");
    let then = on(&one.library, "null/f1: its first 3 bytes apart");
    assert_eq!(inside.library, then.library);
    // A constant is a claim: it has no condition. What is left has one.
    let prefix = on(&four.library, "null/f0: starts with the 1 bytes 07");
    let lines = [
        "f0: constant 07",
        "f1: bytes [3], when there is room",
        "f2: bytes [to the end]",
        "",
    ];
    assert_eq!(outline(&prefix.library), lines.join("\n"));
    holds(&four.library, &prefix, &seen);
    // A file of two bytes that starts as the others is read by each; one
    // of no byte is read but where a constant is said.
    let held = [vec![7, 1], vec![]];
    assert_eq!(read(&four.library, &seen, &held), 2);
    assert_eq!(read(&inside.library, &seen, &held), 2);
    assert_eq!(read(&prefix.library, &seen, &held), 1);
}

#[test]
fn a_field_that_is_absent_has_no_view() {
    let mut random = Random::new(12);
    let mut files: Vec<Vec<u8>> = (0..10).map(|_| headed(&mut random, 30)).collect();
    let cut = the_move(&files, "null/f0: its first 3 bytes apart").expect("a cut");
    // One file more, of two bytes: the field cut out is not in it.
    files.push(vec![0, 1]);
    let found = leaves(&cut.library, &slices(&files), ONE).unwrap();
    let [apart, rest] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!((apart.path.as_str(), apart.room), ("null/f0", true));
    assert_eq!((rest.path.as_str(), rest.room), ("null/f1", false));
    assert_eq!((apart.views.len(), rest.views.len()), (10, 11));
    assert!(apart.views.iter().all(|view| view.bytes.len() == 3));
    assert_eq!(rest.views[10].bytes, [0, 1]);
}
