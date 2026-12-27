//! A move claims only what the files show: a relation needs something that
//! varies, a constant needs two views, and a field cut out refuses no file.
//! A candidate tells what it claims, and the share of new files that it is
//! expected to read.

mod common;

use common::{ONE, Random, holds, proposed, record, recorded, slices};
use serde_json::json;
use trame_core::model::Library;
use trame_score::{Files, score};
use trame_search::moves::{Kind, Proposal};
use trame_search::views::leaves;
use trame_search::{Claim, Limits, outline, predicted_read, search, start};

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
    let same = of_bodies(1, 40, |_, _| 6);
    assert_eq!(proposed(&start(), &same).drafted.get(&Kind::Chain), None);
    // One record of one file has a byte more: the length is 8 or 9.
    let other = of_bodies(1, 40, |file, at| 6 + usize::from((file, at) == (4, 2)));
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
    let files: Vec<Vec<u8>> = (0..64).map(|_| file(&mut random)).collect();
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
    let one = vec![
        [
            &b"MAGIC"[..],
            &Random::new(3).bytes(40),
            b"THE END OF A FILE.",
        ]
        .concat(),
    ];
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
        [&Random::new(5).bytes(30)[..], b"THE END OF A FILE."].concat(),
    ];
    assert_eq!(constants(&two), (None, Some(1)));
    let suffix = the_move(
        &two,
        "null/f0: ends with the 18 bytes 54 48 45 20 45 4e 44 20 4f 46 20 41 20 46 49 4c 45 2e",
    );
    holds(&start(), &suffix.expect("a suffix"), &two);
    // Four bytes that two files end with are 64 bits, and take more to say:
    // the claim is withheld. Four files show it.
    let ended = |files: u64| -> Vec<Vec<u8>> {
        let file = |seed| [&Random::new(seed).bytes(30)[..], b"END."].concat();
        (0..files).map(file).collect()
    };
    let withheld = |files: &[Vec<u8>]| {
        let withheld = proposed(&start(), files).withheld;
        withheld.get(&Kind::Suffix).copied()
    };
    assert_eq!(constants(&ended(2)), (None, None));
    assert_eq!(withheld(&ended(2)), Some(1));
    assert_eq!(constants(&ended(4)), (None, Some(1)));
    assert_eq!(withheld(&ended(4)), None);
}

#[test]
fn two_views_in_one_file_show_a_constant() {
    // Files of four records, whose bodies all start with the same two
    // bytes. Many of them show the records.
    let mut random = Random::new(6);
    let file = |random: &mut Random| {
        let bodies = [9, 14, 11, 9].map(|len| [&b"ID"[..], &random.bytes(len)].concat());
        let tags = [0xa0, 0xa1, 0xa0, 0xa2];
        let records = [0, 1, 2, 3].map(|at| record(tags[at], &bodies[at]));
        records.concat()
    };
    let many: Vec<Vec<u8>> = (0..32).map(|_| file(&mut random)).collect();
    let chain = the_move(&many, TO_THE_END).expect("a chain");
    // In one file alone, the body is seen four times.
    let one = vec![file(&mut random)];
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
    let seen = long_bodies(&mut random, 32);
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
    let seen = recorded(&mut Random::new(10), 48, false);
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

/// Thirty-two files seen and two never seen. Each starts with `MAGIC` and
/// goes on with records to its end. Sixteen of the thirty-two have three
/// records of the tag 0xb0, whose bodies all start with `IDENT:` and go on
/// with bytes of four values.
fn claimed() -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
    let mut random = Random::new(13);
    let file = |number: usize, random: &mut Random| {
        let mut file = b"MAGIC".to_vec();
        for at in 0..6 {
            let len = 20 + random.below(12);
            let (tag, body) = match number.is_multiple_of(2) && at % 2 == 1 {
                true => (0xb0, random.among(b"\x00\x01\x02\x03", len)),
                false => (0xa0 + ((number + at) % 3) as u8, random.bytes(len)),
            };
            let ident: &[u8] = if tag == 0xb0 { b"IDENT:" } else { b"" };
            file.extend(record(tag, &[ident, &body].concat()));
        }
        file
    };
    let seen = (0..32).map(|number| file(number, &mut random)).collect();
    let held = [32, 33].map(|number| file(number, &mut random));
    (seen, held.to_vec())
}

#[test]
fn a_candidate_tells_its_claims_and_the_share_of_new_files_it_is_expected_to_read() {
    let (seen, held) = claimed();
    let limits = Limits {
        budget: 40,
        threads: ONE,
        ..Limits::default()
    };
    let found = search(&slices(&seen), &slices(&held), &limits).unwrap();
    // The null claims nothing: every new file is read.
    let start = &found.nodes[0];
    assert_eq!((start.claims.len(), start.predicted_read), (0, 1.0));
    // A candidate has the claims of the one it was made from, and one more
    // when its move is a claim: here every move but a cut, a case, a number
    // on bytes of a fixed size and bits on one. The files that count
    // are the thirty-two seen, not the two that are kept out. The claim
    // is of the kind of the move, but for a constant at the first byte of
    // every file, which is a signature.
    let mut claiming = 0;
    for node in &found.nodes[1..] {
        let parent = &found.nodes[node.parent.unwrap()];
        let claims = ["prefix", "suffix", "chain", "constant", "oneof", "within"];
        let own = claims.contains(&node.kind);
        let (before, last) = node.claims.split_at(node.claims.len() - usize::from(own));
        // The field of a claim takes another name when a move puts fields
        // before it: the rest is as it was.
        let same = |claim: &Claim| (claim.kind, claim.words.clone(), claim.share);
        let [before, of_parent] = [before, &parent.claims].map(|of| of.iter().map(same));
        assert!(before.eq(of_parent), "{}", node.words);
        for claim in last {
            let at_the_start = ["null/f0: starts with", "null/f0: always the"];
            let at_the_start = at_the_start.iter().any(|at| node.words.starts_with(at));
            let kind = match at_the_start {
                true => "signature",
                false => node.kind,
            };
            assert_eq!((claim.kind.name(), &claim.words), (kind, &node.words));
            claiming += 1;
        }
        assert_eq!(node.predicted_read, predicted_read(&node.claims));
    }
    assert!(
        claiming > 10 && claiming < found.nodes.len() - 10,
        "{claiming}"
    );
    // One way: the records of every file, the bodies of the tag 0xb0
    // apart, what these bodies start with, and the start of every file.
    let made = |from: usize, words: &str| {
        let is = |node: &&trame_search::Node| node.parent == Some(from) && node.words == words;
        let node = found.nodes.iter().find(is);
        node.unwrap_or_else(|| panic!("no move {words}")).id
    };
    let magic = "null/f0: always the 5 bytes 4d 41 47 49 43";
    let records = "null/f0: after 5 bytes, records of a tag of one byte, a length u2be and \
                   length - 2 bytes, to the end";
    let ident = "null::t1::t2_176/f0: starts with the 6 bytes 49 44 45 4e 54 3a";
    let chain = made(0, records);
    let case = made(chain, "null::t1/f2: the bodies of the tag 0xb0 apart");
    let last = &found.nodes[made(made(case, ident), magic)];
    // The files seen all start with the constant, which is their
    // signature, and have the records. Sixteen of them have bodies of the
    // tag 0xb0, three each: the files count, not the views. The case is no
    // claim.
    let claims = &last.claims;
    let told: Vec<(Kind, &str, &str, usize, usize)> = claims
        .iter()
        .map(|one| (one.kind, &*one.field, &*one.words, one.files, one.views))
        .collect();
    let expected = [
        (Kind::Chain, "null/f1", records, 32, 32),
        (Kind::Prefix, "null::t1::t2_176/f0", ident, 16, 48),
        (Kind::Signature, "null/f0", magic, 32, 32),
    ];
    assert_eq!(told, expected);
    assert_eq!(found.nodes[case].claims, found.nodes[chain].claims);
    // With 32 files seen, a claim that all show holds in a new file with
    // 1 - 1 / (34 * 34) = 1155 / 1156. One that sixteen have the place of
    // is there with (16 + 1) / (32 + 2), and is broken then with
    // 1 / (18 * 18): it holds with 647 / 648. The signature is not counted.
    let all = 1155.0 / 1156.0;
    assert!((last.predicted_read - all * 647.0 / 648.0).abs() < 1e-12);
    assert!((found.nodes[chain].predicted_read - all).abs() < 1e-12);
    // What is kept tells the same, and so does what is printed.
    let printed = json!(found);
    for (at, kept) in found.kept.iter().enumerate() {
        let node = &found.nodes[kept.id];
        assert_eq!(kept.claims, node.claims);
        assert_eq!(kept.predicted_read, node.predicted_read);
        assert_eq!(printed["kept"][at]["claims"], json!(node.claims));
        assert_eq!(
            printed["kept"][at]["predicted_read"],
            json!(node.predicted_read)
        );
    }
    let best = &found.kept[0];
    // The best makes the same claims, and one of the tags of the records.
    assert_eq!(best.score.held.possible, 2);
    let mut kinds: Vec<&str> = best.claims.iter().map(|one| one.kind.name()).collect();
    kinds.sort_unstable();
    assert_eq!(kinds, ["chain", "oneof", "prefix", "signature"]);
    // Three bodies of six bytes in each of the files that have them.
    let second = json!({
        "kind": "prefix",
        "field": "null::t1::t2_176/f0",
        "move": ident,
        "files": 16,
        "views": 48,
        "determined_bits_a_file": 144.0,
        "share": claims[1].share,
    });
    assert_eq!(printed["nodes"][last.id]["claims"][1], second);
    assert_eq!(printed["nodes"][0]["claims"], json!([]));
    assert_eq!(printed["nodes"][0]["predicted_read"], json!(1.0));
}
