//! What a search proposes is worth saying, and what it claims is counted:
//! a chain is proposed only when its walking shows more than the
//! description grows by to say it, a number put where no size is said
//! claims the width, and a claim that gains less than it risks is left
//! behind. What every file shows and a candidate does not claim is told.
//! What every file starts with, or ends with, is taken as its signature.

mod common;

use common::{ONE, Random, holds, proposed, record, slices};
use serde_json::json;
use trame_core::model::Library;
use trame_score::{Files, description_bits, score};
use trame_search::moves::{Kind, Proposal};
use trame_search::{Always, Limits, Signed, outline, outline_with, predicted_read, search, start};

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
        (Kind::Number, Some(Kind::Number), 30)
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
    assert_eq!((number.kind, number.claims), (Kind::Number, None));
    let held = [&b"MAGIC\x01\x02"[..], b"MAGIC\x01\x02\x03", b"M", b""].map(<[u8]>::to_vec);
    assert_eq!(read(&cut.library, &seen, &held), 4);
    assert_eq!(read(&number.library, &seen, &held), 4);
    // Of the other moves, a constant and a chain are claims, and a cut is
    // not. A constant at an end of the file is a signature.
    let prefix = the_move(&seen, MAGIC).expect("a prefix");
    assert_eq!(
        (prefix.kind, prefix.claims),
        (Kind::Prefix, Some(Kind::Signature))
    );
    assert_eq!(cut.claims, None);
    let ended: Vec<Vec<u8>> = seen
        .iter()
        .map(|file| [&file[5..], b"END."].concat())
        .collect();
    let suffix = the_move(&ended, "null/f0: ends with the 4 bytes 45 4e 44 2e");
    let suffix = suffix.expect("a suffix");
    assert_eq!(
        (suffix.kind, suffix.claims),
        (Kind::Suffix, Some(Kind::Signature))
    );
    let chain = "null/f0: records of a tag of one byte, a length u1 and length bytes, \
                 until the tag 0x0";
    let chain = the_move(&two_records(1, 60, false), chain).expect("a chain");
    assert_eq!(chain.claims, Some(Kind::Chain));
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
    let claims = [(Kind::Signature, MAGIC, 30), (Kind::Number, words, 30)];
    assert_eq!(told, claims);
    // Two claims that the thirty files show. The first is a signature,
    // which is not counted: 1 - 31 / (32 * 32) for the number alone.
    let each = 1.0 - 31.0 / 1024.0;
    assert!((number.predicted_read - each).abs() < 1e-12);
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

#[test]
fn a_claim_that_gains_less_than_it_risks_is_left_behind() {
    // Files that start with five times eight bytes of two values, then a
    // byte that is always the same, and go on with any bytes.
    let mut random = Random::new(7);
    let file = |random: &mut Random| {
        let pairs: [&[u8]; 5] = [&[0, 1], &[2, 3], &[4, 5], &[6, 7], &[8, 9]];
        let twos = pairs.map(|pair| random.among(pair, 8)).concat();
        [&twos[..], &[0x55], &random.bytes(30)].concat()
    };
    let seen: Vec<Vec<u8>> = (0..48).map(|_| file(&mut random)).collect();
    let limits = Limits {
        budget: 100,
        threads: ONE,
        ..Limits::default()
    };
    let found = search(&slices(&seen), &[], &limits).unwrap();
    // The best candidate cuts the forty bytes and the one after them, and
    // claims nothing: the byte that is always the same is a number.
    let best = &found.nodes[found.kept[0].id];
    let lines = [
        "f0: bytes [8], when there is room",
        "f1: bytes [8], when there is room",
        "f2: bytes [8], when there is room",
        "f3: bytes [8], when there is room",
        "f4: bytes [8], when there is room",
        "f5: u1, when there is room",
        "f6: bytes [to the end]",
        "",
    ];
    assert_eq!(found.kept[0].outline, lines.join("\n"));
    assert_eq!((best.claims.len(), best.predicted_read), (0, 1.0));
    // The candidate of the least sum says that byte as a constant. It
    // saves more bits on the files seen, and fewer than it risks: a new
    // file with another byte there is refused, and all that the cuts save
    // is lost with it.
    let least = found
        .nodes
        .iter()
        .min_by(|one, other| one.sum.total_cmp(&other.sum));
    let least = least.unwrap();
    let constant = found.kept[0]
        .outline
        .replace("u1, when there is room", "constant 55");
    assert_eq!(outline(&least.library), constant);
    let claims: Vec<&str> = least
        .claims
        .iter()
        .map(|claim| claim.words.as_str())
        .collect();
    assert_eq!(claims, ["null/f5: starts with the 1 bytes 55"]);
    assert!(least.sum < best.sum);
    assert!(least.expected_saving_bits < best.expected_saving_bits);
    // 1 - 49 / (50 * 50) of what it saves.
    let saved = found.nodes[0].sum - least.sum;
    assert!((least.expected_saving_bits - saved * (1.0 - 49.0 / 2500.0)).abs() < 1e-6);
    // It is kept all the same, after the best.
    assert!(found.kept.iter().skip(1).any(|kept| kept.id == least.id));
}

/// A search that verifies so many candidates.
fn searched(seen: &[Vec<u8>], held: &[Vec<u8>], budget: usize) -> trame_search::Found {
    let limits = Limits {
        budget,
        threads: ONE,
        ..Limits::default()
    };
    search(&slices(seen), &slices(held), &limits).unwrap()
}

#[test]
fn what_every_file_shows_is_told_and_not_claimed() {
    // Files that start and end with bytes that are always the same.
    let mut random = Random::new(8);
    let file = |random: &mut Random| {
        let len = 20 + random.below(20);
        [&b"HDR!"[..], &random.bytes(len), b"END."].concat()
    };
    let seen: Vec<Vec<u8>> = (0..6).map(|_| file(&mut random)).collect();
    // Files never seen that start otherwise, and end otherwise.
    let held = [b"hdr!...END.".to_vec(), b"HDR!...end.".to_vec(), Vec::new()];
    // The start claims nothing, and says what the six files show.
    let found = searched(&seen, &held, 0);
    let [null] = &found.kept[..] else {
        panic!("{:?}", found.kept);
    };
    assert_eq!(
        null.outline,
        "f0: bytes [to the end], always starts with 48 44 52 21, always ends with 45 4e 44 2e\n"
    );
    let told = Always {
        path: "null/f0".into(),
        views: 6,
        files: 6,
        bytes: None,
        starts_with: Some("48 44 52 21".into()),
        ends_with: Some("45 4e 44 2e".into()),
    };
    assert_eq!(null.always, [told]);
    // It is what the outline of the description says with them.
    let library = &found.nodes[0].library;
    assert_eq!(
        null.outline,
        outline_with(library, &null.always, Signed::default())
    );
    assert_eq!(outline(library), "f0: bytes [to the end]\n");
    // It costs nothing and refuses no file: the score is that of the
    // start, which reads the three files never seen.
    assert_eq!((null.claims.len(), null.predicted_read), (0, 1.0));
    assert_eq!(null.score, found.null);
    assert_eq!(null.score.held.possible, 3);
    let printed = json!(found);
    let expected = json!([{
        "path": "null/f0",
        "views": 6,
        "files": 6,
        "bytes": null,
        "starts_with": "48 44 52 21",
        "ends_with": "45 4e 44 2e",
    }]);
    assert_eq!(printed["kept"][0]["always"], expected);
    // One file shows nothing that is always so.
    let one = searched(&seen[..1], &[], 0);
    assert_eq!(one.kept[0].outline, "f0: bytes [to the end]\n");
    assert_eq!(one.kept[0].always, []);
    // Files that are all the same bytes say them whole.
    let same = searched(&vec![b"HDR!".to_vec(); 3], &[], 0);
    assert_eq!(
        same.kept[0].outline,
        "f0: bytes [to the end], always 48 44 52 21\n"
    );
    // A candidate that claims the start, as a signature, says the end only.
    let found = searched(&seen, &held, 1);
    let prefix = &found.kept[0];
    let words = "null/f0: starts with the 4 bytes 48 44 52 21";
    assert_eq!(found.nodes[prefix.id].words, words);
    assert_eq!(
        prefix.outline,
        "f0: signature 48 44 52 21\nf1: bytes [to the end], always ends with 45 4e 44 2e\n"
    );
    assert_eq!(prefix.score.held.possible, 1);
}

#[test]
fn what_the_bodies_of_records_all_show_is_told() {
    // Files of four records, whose bodies all start with the same two
    // bytes: one candidate is verified, the records.
    let mut random = Random::new(9);
    let file = |random: &mut Random| {
        let bodies = [9, 14, 11, 9].map(|len| [&b"ID"[..], &random.bytes(len)].concat());
        let tags = [0xa0, 0xa1, 0xa0, 0xa2];
        let records = [0, 1, 2, 3].map(|at| record(tags[at], &bodies[at]));
        records.concat()
    };
    let seen: Vec<Vec<u8>> = (0..32).map(|_| file(&mut random)).collect();
    let found = searched(&seen, &[], 1);
    let chain = &found.kept[0];
    let lines = [
        "f0: structure, repeated to the end",
        "  tag: u1",
        "  length: u2be",
        "  f2: bytes [length - 2], always starts with 49 44",
        "",
    ];
    assert_eq!(chain.outline, lines.join("\n"));
    // The body is seen four times in each file.
    let [told] = &chain.always[..] else {
        panic!("{:?}", chain.always);
    };
    assert_eq!(
        (told.path.as_str(), told.views, told.files),
        ("null::t0/f2", 128, 32)
    );
    assert_eq!(told.starts_with.as_deref(), Some("49 44"));
    // The claims are those of the records alone.
    assert_eq!(chain.claims.len(), 1);
}

/// Files of five times eight bytes of two values, then thirty bytes of any
/// value, and two bytes that are always the same: before them all, or
/// between the forty and the thirty.
fn marked(files: usize, first: bool) -> Vec<Vec<u8>> {
    let mut random = Random::new(21);
    let file = |random: &mut Random| {
        let pairs: [&[u8]; 5] = [&[0, 1], &[2, 3], &[4, 5], &[6, 7], &[8, 9]];
        let twos = pairs.map(|pair| random.among(pair, 8)).concat();
        let any = random.bytes(30);
        match first {
            true => [b"SG", &twos[..], &any].concat(),
            false => [&twos[..], b"SG", &any].concat(),
        }
    };
    (0..files).map(|_| file(&mut random)).collect()
}

/// The claims of a candidate: the kind of each, its words and its files.
fn claims_of(node: &trame_search::Node) -> Vec<(Kind, &str, usize)> {
    let claims = node.claims.iter();
    claims
        .map(|claim| (claim.kind, claim.words.as_str(), claim.files))
        .collect()
}

/// The candidate of the least `data_bits + description_bits`, among those
/// of one claim at most: a move that claims more may save more, and is
/// expected to save less.
fn least(found: &trame_search::Found) -> &trame_search::Node {
    let by_sum =
        |one: &&trame_search::Node, other: &&trame_search::Node| one.sum.total_cmp(&other.sum);
    let few = found.nodes.iter().filter(|node| node.claims.len() <= 1);
    few.min_by(by_sum).unwrap()
}

#[test]
fn what_every_file_starts_with_is_claimed_as_its_signature() {
    // Forty-eight files that all start with the same two bytes.
    let seen = marked(48, true);
    let found = searched(&seen, &[], 100);
    let best = &found.nodes[found.kept[0].id];
    // The best candidate says them, as a signature, with the files that
    // show it. It is not counted in the share of new files read: the
    // candidate is expected to save all that it saves.
    let words = "null/f0: starts with the 2 bytes 53 47";
    assert_eq!(claims_of(best), [(Kind::Signature, words, 48)]);
    assert_eq!(best.predicted_read, 1.0);
    assert_eq!(best.expected_saving_bits, found.nodes[0].sum - best.sum);
    assert_eq!(best.id, least(&found).id);
    let said = &found.kept[0].outline;
    assert!(
        said.starts_with("f0: signature 53 47\nf1: bytes ["),
        "{said}"
    );
    assert!(!said.contains("constant"), "{said}");
    let printed = json!(found);
    let claim = json!({"kind": "signature", "move": words, "files": 48});
    assert_eq!(printed["kept"][0]["claims"], json!([claim]));
    // The move is a prefix as another, and its claim a signature.
    let is = |node: &&trame_search::Node| node.words == words;
    let signature = found.nodes.iter().find(is).expect("the signature");
    assert_eq!(signature.kind, "prefix");
    // It refuses a file that starts otherwise, as any constant does.
    let held = [&seen[0][..], b"sG and more"].map(<[u8]>::to_vec);
    assert_eq!(read(&best.library, &seen, &held), 1);
}

#[test]
fn the_same_bytes_inside_the_file_are_a_plain_claim_and_are_left_behind() {
    // The same files, with the two bytes after the forty: they are no
    // more at an end of the file. As a claim like another they gain less
    // than they risk, and the best candidate does not claim them.
    let seen = marked(48, false);
    let found = searched(&seen, &[], 100);
    let best = &found.nodes[found.kept[0].id];
    assert_eq!(claims_of(best), []);
    let said = &found.kept[0].outline;
    assert!(said.contains("f5: u2be, when there is room\n"), "{said}");
    assert!(
        !said.contains("signature") && !said.contains("constant"),
        "{said}"
    );
    // The candidate that says them saves more bits on the files seen,
    // and is expected to save fewer: its claim is counted with its risk.
    let least = least(&found);
    let words = "null/f5: starts with the 2 bytes 53 47";
    assert_eq!(claims_of(least), [(Kind::Prefix, words, 48)]);
    assert!(outline(&least.library).contains("f5: constant 53 47\n"));
    assert!(least.sum < best.sum);
    assert!(least.expected_saving_bits < best.expected_saving_bits);
    assert!((least.predicted_read - (1.0 - 49.0 / 2500.0)).abs() < 1e-12);
    // No candidate has a signature.
    let plain = |node: &trame_search::Node| {
        let mut claims = node.claims.iter();
        claims.all(|claim| claim.kind != Kind::Signature)
    };
    assert!(found.nodes.iter().all(plain));
}

#[test]
fn what_every_file_ends_with_is_claimed_as_its_signature() {
    // Files that start with four bytes that are always the same, and end
    // with four others.
    let mut random = Random::new(8);
    let file = |random: &mut Random| {
        let len = 20 + random.below(20);
        [&b"HDR!"[..], &random.bytes(len), b"END."].concat()
    };
    let seen: Vec<Vec<u8>> = (0..6).map(|_| file(&mut random)).collect();
    let found = searched(&seen, &[], 4);
    let best = &found.nodes[found.kept[0].id];
    // Both are signatures, whichever was said first: the second is said
    // of a leaf that the description reads once, at an end of the file.
    let claims = claims_of(best);
    let [(Kind::Signature, one, 6), (Kind::Signature, other, 6)] = claims[..] else {
        panic!("{claims:?}");
    };
    let (start, end) = match one.contains("starts") {
        true => (one, other),
        false => (other, one),
    };
    assert!(
        start.ends_with(": starts with the 4 bytes 48 44 52 21"),
        "{start}"
    );
    assert!(
        end.ends_with(": ends with the 4 bytes 45 4e 44 2e"),
        "{end}"
    );
    assert_eq!(best.predicted_read, 1.0);
    let said = &found.kept[0].outline;
    assert!(said.contains("f0: signature 48 44 52 21\n"), "{said}");
    assert!(said.ends_with(": signature 45 4e 44 2e\n"), "{said}");
    assert_eq!(said.matches("signature").count(), 2);
    assert!(!said.contains("constant"), "{said}");
    // It refuses the files that start otherwise, or end otherwise.
    let held = [&b"HDR!...END."[..], b"hdr!...END.", b"HDR!...end."].map(<[u8]>::to_vec);
    assert_eq!(read(&best.library, &seen, &held), 1);
    // Files that only end with the same bytes: one signature, the last
    // that is read.
    let ended: Vec<Vec<u8>> = seen.iter().map(|file| file[4..].to_vec()).collect();
    let found = searched(&ended, &[], 1);
    let best = &found.nodes[found.kept[0].id];
    let end = "null/f0: ends with the 4 bytes 45 4e 44 2e";
    assert_eq!(claims_of(best), [(Kind::Signature, end, 6)]);
    let lines = "f0: bytes [_io.size - _io.pos - 4]\nf1: signature 45 4e 44 2e\n";
    assert_eq!(found.kept[0].outline, lines);
    // Files that only start with the same bytes: one signature, the first.
    let started: Vec<Vec<u8>> = seen
        .iter()
        .map(|file| file[..file.len() - 4].to_vec())
        .collect();
    let found = searched(&started, &[], 1);
    let lines = "f0: signature 48 44 52 21\nf1: bytes [to the end]\n";
    assert_eq!(found.kept[0].outline, lines);
}

#[test]
fn one_file_shows_no_signature_and_an_inner_body_has_none() {
    // One file: nothing is always so, and no move claims anything.
    let seen = marked(1, true);
    let moves = proposed(&start(), &seen).moves;
    assert!(moves.iter().all(|one| one.claims.is_none()));
    let found = searched(&seen, &[], 20);
    let none = |node: &trame_search::Node| node.claims.is_empty();
    assert!(found.nodes.iter().all(none));
    assert!(
        found
            .kept
            .iter()
            .all(|kept| !kept.outline.contains("signature"))
    );
    // Two files: what both start with and end with is a signature.
    let mut seen = marked(2, true);
    seen.iter_mut().for_each(|file| file.extend(b"END."));
    let moves = proposed(&start(), &seen).moves;
    let claim = |kind: Kind| {
        let mut moves = moves.iter().filter(|one| one.kind == kind);
        let (Some(one), None) = (moves.next(), moves.next()) else {
            panic!("one {kind:?}");
        };
        (one.claims, one.files)
    };
    assert_eq!(claim(Kind::Prefix), (Some(Kind::Signature), 2));
    assert_eq!(claim(Kind::Suffix), (Some(Kind::Signature), 2));
    // The bodies of records that all start with the same bytes: the bytes
    // are at the start of a body, not of the file, and are a plain claim.
    // So is what the rest of a file starts with after its first bytes.
    let mut random = Random::new(9);
    let file = |random: &mut Random| {
        let bodies = [9, 14, 11, 9].map(|len| [&b"ID"[..], &random.bytes(len)].concat());
        let records = [0xa0, 0xa1, 0xa0, 0xa2].iter().zip(&bodies);
        records
            .flat_map(|(tag, body)| record(*tag, body))
            .collect::<Vec<u8>>()
    };
    let seen: Vec<Vec<u8>> = (0..32).map(|_| file(&mut random)).collect();
    let records = "null/f0: records of a tag of one byte, a length u2be and length - 2 \
                   bytes, to the end";
    let chain = the_move(&seen, records).expect("the records");
    let ident = "null::t0/f2: starts with the 2 bytes 49 44";
    let ident = the_move_on(&chain.library, &seen, ident).expect("a prefix");
    assert_eq!(
        (ident.kind, ident.claims),
        (Kind::Prefix, Some(Kind::Prefix))
    );
    // Files of one record each, whose body ends with the same bytes: they
    // are at the last byte of every file seen, in a body that a file may
    // have many of. The claim is of every body, not of the end of a file.
    let mut random = Random::new(10);
    let file = |random: &mut Random| {
        let len = 20 + random.below(20);
        record(0xa0, &[&random.bytes(len)[..], b"ZZ"].concat())
    };
    let seen: Vec<Vec<u8>> = (0..64).map(|_| file(&mut random)).collect();
    let chain = the_move(&seen, records).expect("the records");
    let end = "null::t0/f2: ends with the 2 bytes 5a 5a";
    let end = the_move_on(&chain.library, &seen, end).expect("a suffix");
    assert_eq!(
        (end.kind, end.claims, end.files),
        (Kind::Suffix, Some(Kind::Suffix), 64)
    );
    let seen = marked(32, true);
    let cut = the_move(&seen, "null/f0: its first 1 bytes apart").expect("a cut");
    let after = the_move_on(&cut.library, &seen, "null/f1: starts with the 1 bytes 47");
    let after = after.expect("a prefix");
    assert_eq!(
        (after.kind, after.claims),
        (Kind::Prefix, Some(Kind::Prefix))
    );
    // The first byte, cut apart, is still at the start of every file.
    let first = the_move_on(&cut.library, &seen, "null/f0: starts with the 1 bytes 53");
    let first = first.expect("a prefix");
    assert_eq!(
        (first.kind, first.claims),
        (Kind::Prefix, Some(Kind::Signature))
    );
}
