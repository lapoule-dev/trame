//! What a search proposes is worth saying, and what it claims is counted:
//! a claim is proposed only when it determines more than the description
//! grows by to say it, a number put where no size is said
//! claims the width, and a claim that gains less than it risks is left
//! behind. What every file shows and a candidate does not claim is told.
//! What every file starts with, or ends with, is taken as its signature.

mod common;

use common::{ONE, Random, gains, holds, proposed, record, slices};
use serde_json::json;
use trame_core::model::Library;
use trame_score::{Files, score};
use trame_search::claim::{Shown, Support};
use trame_search::moves::{Kind, Proposal};
use trame_search::{
    Always, Limits, Signed, outline, outline_with, predicted_read, search, start, value,
};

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

const RECORDS: &str = "null/f0: records of a tag of one byte, a length u2be and length - 2 \
                       bytes, to the end";

/// Files of so many records of a tag of one byte, a length of two bytes that
/// counts itself, and bytes of any value: eleven bytes a record or so.
fn of_records(seed: u64, files: usize, records: usize) -> Vec<Vec<u8>> {
    let mut random = Random::new(seed);
    let one = |random: &mut Random| {
        let len = 4 + random.below(9);
        record(0xa0 + random.below(3) as u8, &random.bytes(len))
    };
    let file = |random: &mut Random| (0..records).flat_map(|_| one(random)).collect();
    (0..files).map(|_| file(&mut random)).collect()
}

/// How many chains are proposed on the null, and how many are withheld.
fn chains(files: &[Vec<u8>]) -> (u64, u64) {
    let proposed = proposed(&start(), files);
    let of = |counts: &std::collections::BTreeMap<Kind, u64>| {
        counts.get(&Kind::Chain).copied().unwrap_or(0)
    };
    (of(&proposed.drafted), of(&proposed.withheld))
}

#[test]
fn bytes_without_order_show_no_chain_whatever_they_are_worth() {
    let any = |random: &mut Random, len: usize| random.bytes(len);
    let letters = |random: &mut Random, len: usize| random.among(b"etaoin shrdlu", len);
    let zeros = |random: &mut Random, len: usize| random.among(&[0, 0, 0, 1], len);
    let draw: [fn(&mut Random, usize) -> Vec<u8>; 3] = [any, letters, zeros];
    let mut random = Random::new(1);
    let mut files = |draw: fn(&mut Random, usize) -> Vec<u8>, count: usize, len: usize| {
        let file = |random: &mut Random| {
            let len = len + random.below(len / 4);
            draw(random, len)
        };
        (0..count).map(|_| file(&mut random)).collect::<Vec<_>>()
    };
    for draw in draw {
        for (count, len) in [(2, 75), (60, 75), (600, 75), (60, 700)] {
            assert_eq!(chains(&files(draw, count, len)).0, 0);
        }
    }
    // Bytes that are all worth 0 or 1 walk as records everywhere, and each
    // is a size that fits. By the scorer alone, which takes any value of a
    // length for as likely, a hundred of these files show a chain. By the
    // bytes that are there, no number of files does.
    let shown = chains(&files(zeros, 600, 75));
    assert!(shown.0 == 0 && shown.1 > 0, "{shown:?}");
}

#[test]
fn the_evidence_of_a_chain_grows_with_the_records_of_a_file_and_with_the_files() {
    let evidence = |files: usize, records: usize| {
        let files = of_records(2, files, records);
        let chain = the_move(&files, RECORDS)?;
        holds(&start(), &chain, &files);
        Some((10.0 * chain.adds.structure).round() / 10.0)
    };
    // Twenty-four files of six records, of twelve, and of twenty-four.
    assert_eq!(evidence(24, 6), Some(1528.0));
    assert_eq!(evidence(24, 12), Some(2868.3));
    assert_eq!(evidence(24, 24), Some(5289.9));
    // Twice the files of six records.
    assert_eq!(evidence(48, 6), Some(3143.3));
    // One file: what its records determine is not more than the bits that
    // say the chain.
    assert_eq!(evidence(1, 6), None);
    assert_eq!(evidence(1, 2), None);
}

#[test]
fn a_length_that_any_value_fits_shows_no_chain() {
    // Records of a tag, a length of one byte and as many bytes, up to one of
    // the tag 0xee, then more bytes than a length of one byte may say.
    // Any value of a length fits, in every record of every file.
    let one = |tag: u8, random: &mut Random| {
        let len = 5 + random.below(200);
        [&[tag, len as u8][..], &random.bytes(len)].concat()
    };
    let files = |rest: usize, random: &mut Random| {
        let file = |random: &mut Random| {
            let tags = [0xa0, 0xa1, 0xa0, 0xee];
            let records = tags.map(|tag| one(tag, random)).concat();
            [records, random.bytes(rest)].concat()
        };
        (0..200).map(|_| file(random)).collect::<Vec<_>>()
    };
    let words = "null/f0: records of a tag of one byte, a length u1 and length bytes, until the \
                 tag 0xee";
    let mut random = Random::new(3);
    assert_eq!(the_move(&files(255, &mut random), words), None);
    assert!(chains(&files(255, &mut random)).1 > 0);
    // With nothing after them, a little is known of the lengths near the
    // end of each file, and the two hundred files show it.
    assert!(the_move(&files(0, &mut random), words).is_some());
}

#[test]
fn a_length_that_most_values_fit_shows_no_chain_however_rare_they_are_there() {
    // One file of thirty records of a tag, a length of two bytes and some
    // thousand letters. Letters read as a length are too long, so that a
    // place where one fits is rare: against the bytes of the file, the thirty
    // lengths surprise by more than it takes to say the chain. Against any
    // value they do not, and the scorer would find the chain worth less
    // than nothing: the gate takes the least of the two.
    let mut random = Random::new(5);
    let one = |at: usize| {
        let body = random.among(b"etaoin shrdlu", 985 + at);
        record(0xa0 + (at % 3) as u8, &body)
    };
    let file = (0..30).flat_map(one).collect::<Vec<u8>>();
    let (drafted, withheld) = chains(&[file]);
    assert!(drafted == 0 && withheld > 0, "{drafted} and {withheld}");
}

const MAGIC: &str = "null/f0: starts with the 5 bytes 4d 41 47 49 43";

/// Files that are `MAGIC` and two bytes, of three values.
fn two_after(seed: u64, files: usize) -> Vec<Vec<u8>> {
    let mut random = Random::new(seed);
    let lasts: [&[u8]; 3] = [b"\x01\x02", b"\x02\x01", b"\x12\x34"];
    let file = |random: &mut Random| [b"MAGIC", lasts[random.below(3)]].concat();
    (0..files).map(|_| file(&mut random)).collect()
}

/// The kind of a move, and of its claim with the files and the views that
/// show it.
fn told(of: &Proposal) -> (Kind, Option<(Kind, usize, usize)>) {
    let claim = of.claim.as_ref();
    (of.kind, claim.map(|one| (one.kind, one.files, one.views)))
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
    assert_eq!(told(&number), (Kind::Number, Some((Kind::Number, 30, 30))));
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
    assert_eq!(told(&number), (Kind::Number, None));
    let held = [&b"MAGIC\x01\x02"[..], b"MAGIC\x01\x02\x03", b"M", b""].map(<[u8]>::to_vec);
    assert_eq!(read(&cut.library, &seen, &held), 4);
    assert_eq!(read(&number.library, &seen, &held), 4);
    // Of the other moves, a constant and a chain are claims, and a cut is
    // not. A constant at an end of the file is a signature.
    let prefix = the_move(&seen, MAGIC).expect("a prefix");
    assert_eq!(
        (prefix.kind, prefix.claims()),
        (Kind::Prefix, Some(Kind::Signature))
    );
    assert_eq!(cut.claims(), None);
    let ended: Vec<Vec<u8>> = seen
        .iter()
        .map(|file| [&file[5..], b"END."].concat())
        .collect();
    let suffix = the_move(&ended, "null/f0: ends with the 4 bytes 45 4e 44 2e");
    let suffix = suffix.expect("a suffix");
    assert_eq!(
        (suffix.kind, suffix.claims()),
        (Kind::Suffix, Some(Kind::Signature))
    );
    let chain = the_move(&of_records(1, 24, 6), RECORDS).expect("a chain");
    assert_eq!(chain.claims(), Some(Kind::Chain));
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
    // which is not counted: 1 - 1 / (32 * 32) for the number alone.
    let each = 1.0 - 1.0 / 1024.0;
    assert!((number.predicted_read - each).abs() < 1e-12);
    assert_eq!(number.predicted_read, predicted_read(&number.claims));
    let printed = json!(found);
    let second = json!({
        "kind": "number",
        "field": "null/f1",
        "move": words,
        "files": 30,
        "views": 30,
        "determined_bits_a_file": 0.0,
        "share": each,
    });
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
fn a_claim_that_many_files_obey_is_made() {
    // Files that start with five times eight bytes of two values, then
    // three bytes that are always the same, and go on with any bytes.
    let mut random = Random::new(7);
    let file = |random: &mut Random| {
        let pairs: [&[u8]; 5] = [&[0, 1], &[2, 3], &[4, 5], &[6, 7], &[8, 9]];
        let twos = pairs.map(|pair| random.among(pair, 8)).concat();
        [&twos[..], &[0x55, 0x66, 0x77], &random.bytes(30)].concat()
    };
    let seen: Vec<Vec<u8>> = (0..48).map(|_| file(&mut random)).collect();
    let found = searched(&seen, &[], 100);
    // The best candidate says these bytes as a constant. They are three
    // bytes of seventy-three, and all that the cuts save is lost on a file
    // that breaks them; forty-eight files obey, and each counts for their
    // twenty-four bits.
    let best = &found.nodes[found.kept[0].id];
    let said = &found.kept[0].outline;
    assert!(
        said.contains("f5: constant 55 66 77 (48 files, 48 views)\n"),
        "{said}"
    );
    let words = "null/f5: starts with the 3 bytes 55 66 77";
    assert_eq!(claims_of(best), [(Kind::Prefix, words, 48)]);
    let made = |node: &&trame_search::Node| node.words == words;
    let made = found.nodes.iter().find(made).expect("the claim");
    let parent = &found.nodes[made.parent.unwrap()];
    let added = made.gains.structure - parent.gains.structure;
    let described = |node: &trame_search::Node| node.score["description_bits"].as_f64();
    let grown = described(made).unwrap() - described(parent).unwrap();
    assert!((added - (24.0 * 48.0 - grown)).abs() < 1e-6, "{added}");
    assert!(made.value_bits > parent.value_bits);
}

#[test]
fn a_claim_that_one_file_alone_supports_is_never_worth_more_than_not_making_it() {
    // Files that start with so many bytes, the same in each, then bytes of
    // any value. The description that says these bytes is found on sixty
    // files, where it is worth making, then judged on one of them: it pays
    // what it determines there.
    let mut random = Random::new(31);
    let null = start();
    let worth = |library: &Library, files: &[Vec<u8>], claimed: bool| {
        // As a claim like another, and not as a signature.
        let support = Support {
            seen: files.len(),
            files: files.len(),
            views: files.len(),
        };
        let share = if claimed {
            Shown::Always.share(support)
        } else {
            1.0
        };
        value(share, gains(library, files))
    };
    for len in [1usize, 2, 4, 9, 40, 300] {
        for same in [random.bytes(len), vec![0; len]] {
            let files = (0..60).map(|_| [&same[..], &random.bytes(50)].concat());
            let files: Vec<Vec<u8>> = files.collect();
            let moves = proposed(&null, &files).moves;
            let claim = moves.iter().find(|one| one.kind == Kind::Prefix);
            let claim = &claim.expect("the claim").library;
            assert!(worth(claim, &files, true) > worth(&null, &files, false));
            for file in files.chunks(1).take(3) {
                let (with, without) = (worth(claim, file, true), worth(&null, file, false));
                assert!(with < without, "{len}: {with}, and {without} without");
            }
            // Nor is it proposed there.
            let moves = proposed(&null, &files[..1]).moves;
            assert!(moves.iter().all(|one| one.claim.is_none()));
        }
    }
    // A number that is the size of its stream takes about 16 bits to say,
    // whatever its width: on one file it may pay. It is not proposed on
    // one, where any number is the size less something.
    let sized = (0..60u16).map(|at| {
        let more = random.bytes(10 + usize::from(at));
        [&(12 + at).to_be_bytes()[..], &more].concat()
    });
    let sized: Vec<Vec<u8>> = sized.collect();
    let cut = proposed(&null, &sized).moves;
    let cut = cut
        .iter()
        .find(|one| one.words == "null/f0: its first 2 bytes apart");
    let cut = &cut.expect("the cut").library;
    let whole = |files: &[Vec<u8>]| {
        let moves = proposed(cut, files).moves;
        moves.iter().filter(|one| one.kind == Kind::Whole).count()
    };
    assert_eq!(
        (whole(&sized), whole(&sized[..2]), whole(&sized[..1])),
        (1, 1, 0)
    );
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
        outline_with(library, &[], &null.always, Signed::default())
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
        "f0: signature 48 44 52 21 (6 files, 6 views)\n\
         f1: bytes [to the end], always ends with 45 4e 44 2e\n"
    );
    assert_eq!(prefix.score.held.possible, 1);
}

#[test]
fn what_the_bodies_of_records_all_show_is_told() {
    // Files of four records, whose bodies all start with the same two
    // bytes: two candidates are verified, and the second is the records.
    let mut random = Random::new(9);
    let file = |random: &mut Random| {
        let bodies = [9, 14, 11, 9].map(|len| [&b"ID"[..], &random.bytes(len)].concat());
        let tags = [0xa0, 0xa1, 0xa0, 0xa2];
        let records = [0, 1, 2, 3].map(|at| record(tags[at], &bodies[at]));
        records.concat()
    };
    let seen: Vec<Vec<u8>> = (0..32).map(|_| file(&mut random)).collect();
    let found = searched(&seen, &[], 2);
    let chain = found
        .kept
        .iter()
        .find(|kept| found.nodes[kept.id].kind == "chain");
    let chain = chain.expect("the records");
    let lines = [
        "f0: structure, repeated to the end (32 files, 32 views)",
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

#[test]
fn what_every_file_starts_with_is_claimed_as_its_signature() {
    // Forty-eight files that all start with the same two bytes.
    let seen = marked(48, true);
    let found = searched(&seen, &[], 100);
    let best = &found.nodes[found.kept[0].id];
    // The best candidate says them, as a signature, with the files that
    // show it. It is not counted in the share of new files read, as its
    // other claims are: that the last two of the forty bytes are there, in
    // bits, and one of few values.
    let words = "null/f0: starts with the 2 bytes 53 47";
    let claims = claims_of(best);
    assert_eq!(claims[0], (Kind::Signature, words, 48));
    let kinds: Vec<Kind> = claims[1..].iter().map(|(kind, _, _)| *kind).collect();
    assert_eq!(kinds, [Kind::Bits, Kind::OneOf]);
    assert_eq!(best.predicted_read, predicted_read(&best.claims[1..]));
    // Alone, it reads every new file by what is expected.
    let alone = |node: &&trame_search::Node| node.parent == Some(0) && node.words == words;
    let alone = found.nodes.iter().find(alone).expect("the signature");
    assert_eq!(alone.predicted_read, 1.0);
    assert_eq!(alone.value_bits, alone.gains.mean());
    let said = &found.kept[0].outline;
    assert!(
        said.starts_with("f0: signature 53 47 (48 files, 48 views)\nf1: bytes ["),
        "{said}"
    );
    assert!(!said.contains("constant"), "{said}");
    let printed = json!(found);
    // It determines the sixteen bits of the two bytes in each file.
    let claim = json!({
        "kind": "signature",
        "field": "null/f0",
        "move": words,
        "files": 48,
        "views": 48,
        "determined_bits_a_file": 16.0,
        "share": 1.0,
    });
    assert_eq!(printed["kept"][0]["claims"][0], claim);
    // The move is a prefix as another, and its claim a signature.
    let is = |node: &&trame_search::Node| node.words == words;
    let signature = found.nodes.iter().find(is).expect("the signature");
    assert_eq!(signature.kind, "prefix");
    // It refuses a file that starts otherwise, as any constant does.
    let held = [&seen[0][..], b"sG and more"].map(<[u8]>::to_vec);
    assert_eq!(read(&best.library, &seen, &held), 1);
}

#[test]
fn the_same_bytes_inside_the_file_are_a_plain_claim_that_is_counted() {
    // The same files, with the two bytes after the forty: they are no
    // more at an end of the file. They are a claim like another: the best
    // candidate makes it, and is expected to read fewer new files for it.
    let seen = marked(48, false);
    let found = searched(&seen, &[], 100);
    let best = &found.nodes[found.kept[0].id];
    let words = "null/f5: starts with the 2 bytes 53 47";
    assert_eq!(claims_of(best), [(Kind::Prefix, words, 48)]);
    let said = &found.kept[0].outline;
    assert!(
        said.contains("f5: constant 53 47 (48 files, 48 views)\n"),
        "{said}"
    );
    assert!(!said.contains("signature"), "{said}");
    assert_eq!(best.predicted_read, predicted_read(&best.claims));
    assert!(best.predicted_read < 1.0);
    assert!((best.value_bits - best.predicted_read * best.gains.mean()).abs() < 1e-9);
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
    assert!(
        said.contains("f0: signature 48 44 52 21 (6 files, 6 views)\n"),
        "{said}"
    );
    assert!(
        said.ends_with(": signature 45 4e 44 2e (6 files, 6 views)\n"),
        "{said}"
    );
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
    let lines =
        "f0: bytes [_io.size - _io.pos - 4]\nf1: signature 45 4e 44 2e (6 files, 6 views)\n";
    assert_eq!(found.kept[0].outline, lines);
    // Files that only start with the same bytes: one signature, the first.
    let started: Vec<Vec<u8>> = seen
        .iter()
        .map(|file| file[..file.len() - 4].to_vec())
        .collect();
    let found = searched(&started, &[], 1);
    let lines = "f0: signature 48 44 52 21 (6 files, 6 views)\nf1: bytes [to the end]\n";
    assert_eq!(found.kept[0].outline, lines);
}

#[test]
fn one_file_shows_no_signature_and_an_inner_body_has_none() {
    // One file: nothing is always so, and no move claims anything.
    let seen = marked(1, true);
    let moves = proposed(&start(), &seen).moves;
    assert!(moves.iter().all(|one| one.claim.is_none()));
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
    seen.iter_mut()
        .for_each(|file| file.extend(b"THE END OF A FILE."));
    let moves = proposed(&start(), &seen).moves;
    let claim = |kind: Kind| {
        let mut moves = moves.iter().filter(|one| one.kind == kind);
        let (Some(one), None) = (moves.next(), moves.next()) else {
            panic!("one {kind:?}");
        };
        told(one).1
    };
    assert_eq!(claim(Kind::Prefix), Some((Kind::Signature, 2, 2)));
    assert_eq!(claim(Kind::Suffix), Some((Kind::Signature, 2, 2)));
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
        (ident.kind, ident.claims()),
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
    assert_eq!(told(&end), (Kind::Suffix, Some((Kind::Suffix, 64, 64))));
    let seen = marked(32, true);
    let cut = the_move(&seen, "null/f0: its first 1 bytes apart").expect("a cut");
    let after = the_move_on(&cut.library, &seen, "null/f1: starts with the 1 bytes 47");
    let after = after.expect("a prefix");
    assert_eq!(
        (after.kind, after.claims()),
        (Kind::Prefix, Some(Kind::Prefix))
    );
    // The first byte, cut apart, is still at the start of every file.
    let first = the_move_on(&cut.library, &seen, "null/f0: always the 1 bytes 53");
    let first = first.expect("a constant");
    assert_eq!(
        (first.kind, first.claims()),
        (Kind::Constant, Some(Kind::Signature))
    );
}
