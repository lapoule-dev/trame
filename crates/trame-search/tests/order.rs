//! The order that the moves of a candidate are verified in: one in two is
//! the best by what the moves add under each of the two codes, and each
//! list is in the order of the value that the candidate of each move is
//! estimated to have, not in that of the bits that each adds.

mod common;

use std::num::NonZero;

use common::{Random, record, slices};
use trame_search::moves::{Kind, Proposal};
use trame_search::{Code, Found, Gains, Limits, Node, predicted_read, search, value};

/// Files of four bytes that are the same in every file, then records of
/// two tags, the bodies of one being bytes of two values, then one record
/// of a last tag, then six bytes that are the same in every file, then
/// bytes of any value.
///
/// The records save many bits by what the coder learns, determine a part of
/// each of their lengths, and claim once. The four bytes are a signature:
/// they add few bits and risk nothing. The six bytes are not at an end of
/// the file: they add more bits than the four, under both codes, and are a
/// claim that a file never seen may break. The two values of the bodies are
/// too great to be lengths there.
fn files(count: usize) -> Vec<Vec<u8>> {
    let mut random = Random::new(101);
    let file = |random: &mut Random| {
        let mut file = b"\x7f\x10\x5a\xc3".to_vec();
        for _ in 0..16 + random.below(8) {
            let len = 90 + random.below(60);
            match random.below(2) {
                0 => file.extend(record(0xa0, &random.among(&[0xf0, 0xf1], len))),
                _ => file.extend(record(0xa1, &random.bytes(len))),
            }
        }
        file.extend(record(0xee, &random.bytes(6)));
        file.extend(b"\x31\x41\x59\x26\x53\x58");
        let more = 8 + random.below(12);
        file.extend(random.bytes(more));
        file
    };
    (0..count).map(|_| file(&mut random)).collect()
}

const RECORDS: &str = "null/f0: after 4 bytes, records of a tag of one byte, a length u2be and \
                       length - 2 bytes, until the tag 0xee";
const BODIES: &str = "null::t1/f2: the bodies of the tag 0xa0 apart";
const TAGS: &str = "null::t1/tag: one of 160, 161, 238";
const SIGNATURE: &str = "null/f0: always the 4 bytes 7f 10 5a c3";
const INSIDE: &str = "null/f2: starts with the 6 bytes 31 41 59 26 53 58";

fn searched(seen: &[Vec<u8>], budget: usize, each: usize, threads: usize) -> Found {
    let limits = Limits {
        budget,
        each,
        threads: NonZero::new(threads).unwrap(),
        ..Limits::default()
    };
    search(&slices(seen), &[], &limits).unwrap()
}

/// What a candidate was to gain by the estimate of its move, under these
/// codes, and nothing more under the other: what the one it was made from
/// gains, and what the move was estimated to add.
fn estimated(found: &Found, node: &Node, codes: &[Code]) -> Gains {
    let parent = &found.nodes[node.parent.unwrap()];
    let of = |code: Code| {
        let adds = codes.contains(&code);
        let adds = if adds {
            node.estimated.under(code)
        } else {
            0.0
        };
        parent.gains.under(code) + adds
    };
    Gains {
        structure: of(Code::Structure),
        compression: of(Code::Compression),
    }
}

/// The candidate made by the move of these words from this one.
fn child<'a>(found: &'a Found, parent: usize, words: &str) -> Option<&'a Node> {
    let of_parent = |node: &&Node| node.parent == Some(parent) && node.words == words;
    found.nodes.iter().find(of_parent)
}

#[test]
fn the_moves_of_a_candidate_are_verified_half_for_each_code_in_the_order_of_the_value() {
    let seen = files(8);
    let found = searched(&seen, 24, 6, 1);
    // What each candidate was estimated to be worth is the rule of the
    // value on the estimate of its move.
    for node in found.nodes.iter().skip(1) {
        let share = predicted_read(&node.claims);
        let expected = value(share, estimated(&found, node, &Code::ALL));
        let apart = (node.estimated_value_bits - expected).abs();
        assert!(apart < 1e-6 * expected.abs().max(1.0), "{}", node.words);
    }
    // The candidates made from one were taken from two lists: those of one
    // list in the order of the value by what its code adds, the greatest
    // first.
    let mut pairs = 0;
    for parent in &found.nodes {
        for code in Code::ALL {
            let made =
                |node: &&Node| node.parent == Some(parent.id) && node.verified_for == Some(code);
            let made: Vec<&Node> = found.nodes.iter().filter(made).collect();
            let by_code = |node: &Node| {
                let share = predicted_read(&node.claims);
                value(share, estimated(&found, node, &[code]))
            };
            for pair in made.windows(2) {
                assert!(pair[0].order < pair[1].order);
                let [first, second] = [by_code(pair[0]), by_code(pair[1])];
                assert!(first >= second, "{code:?}: {}", pair[1].words);
                pairs += 1;
            }
            assert!(made.iter().all(|node| node.estimated.under(code) > 0.0));
        }
    }
    assert!(pairs >= 10, "{pairs}");
    // The first in turn is the structure. On the candidate that says the
    // records and the bodies of one tag, the two lists are taken from in
    // turn.
    let records = child(&found, 0, RECORDS).expect("the records");
    let bodies = child(&found, records.id, BODIES).expect("the bodies");
    let made = |node: &&Node| node.parent == Some(bodies.id);
    let made: Vec<&Node> = found.nodes.iter().filter(made).collect();
    let codes: Vec<Option<Code>> = made.iter().map(|node| node.verified_for).collect();
    let (structure, compression) = (Some(Code::Structure), Some(Code::Compression));
    assert_eq!(codes[..4], [structure, compression, structure, compression]);
    // The signature is verified before the six bytes inside, though it adds
    // fewer bits, under both codes: it risks nothing. Eight files show the
    // six bytes: 1 in 100 of the new files is expected to break them, and
    // what the candidate saves is more than a hundred times what they add
    // over the signature.
    let signature = child(&found, bodies.id, SIGNATURE).expect("the signature");
    let inside = child(&found, bodies.id, INSIDE).expect("the bytes inside");
    for code in Code::ALL {
        assert!(signature.estimated.under(code) < inside.estimated.under(code));
    }
    let saved = bodies.gains.mean();
    let over = inside.estimated.structure - signature.estimated.structure;
    assert!(saved > 100.0 * over / 2.0);
    let kinds = |node: &Node| {
        let claims = node.claims.iter().map(|one| one.kind);
        claims.collect::<Vec<Kind>>()
    };
    assert_eq!(kinds(signature), [Kind::Chain, Kind::Signature]);
    assert_eq!(kinds(inside), [Kind::Chain, Kind::Prefix]);
    // Both are worth making, and the best candidate says both.
    assert!(signature.value_bits > bodies.value_bits);
    assert!(inside.value_bits > bodies.value_bits);
    let best = &found.kept[0].outline;
    assert!(
        best.starts_with("f0: signature 7f 10 5a c3 (8 files, 8 views)\n"),
        "{best}"
    );
    assert!(
        best.contains("f2: constant 31 41 59 26 53 58 (8 files, 8 views)\n"),
        "{best}"
    );
    // Where what is saved is small, the claim is worth its risk before the
    // signature: made from the records alone. So it is where many files
    // show it: 1 new file in 2500 is expected to break what 48 show.
    let claim_is_first = |found: &Found, from: usize| {
        let early = child(found, from, SIGNATURE).expect("the signature");
        let claim = child(found, from, INSIDE).expect("the bytes inside");
        claim.order < early.order
    };
    assert!(claim_is_first(&found, records.id));
    assert!(!claim_is_first(&found, bodies.id));
    let many = searched(&files(48), 24, 6, 1);
    let records = child(&many, 0, RECORDS).expect("the records");
    let bodies = child(&many, records.id, BODIES).expect("the bodies");
    assert!(claim_is_first(&many, records.id) && claim_is_first(&many, bodies.id));
    // The ledger tells how many were taken from each list.
    let of = |code: Code| {
        found
            .nodes
            .iter()
            .filter(|one| one.verified_for == Some(code))
            .count()
    };
    for code in Code::ALL {
        assert_eq!(found.ledger.verified_for[&code], of(code) as u64);
        assert!(of(code) >= 6);
    }
    let said = serde_json::json!(found.ledger);
    assert_eq!(
        said["verified_for"]["structure"].as_u64(),
        Some(of(Code::Structure) as u64)
    );
}

#[test]
fn a_claim_is_verified_though_as_many_moves_as_are_verified_gain_more() {
    // Files that start with eight bytes of two values, go on with forty of
    // any value, and end with a byte that is always the same.
    let mut random = Random::new(103);
    let file =
        |random: &mut Random| [&random.among(&[0, 1], 8)[..], &random.bytes(40), &[0x55]].concat();
    let seen: Vec<Vec<u8>> = (0..48).map(|_| file(&mut random)).collect();
    let moves = common::proposed(&trame_search::start(), &seen).moves;
    let claim = moves.iter().find(|one| one.kind == Kind::Suffix);
    let claim = claim.expect("the last byte");
    assert!(claim.adds.structure > 0.0);
    // Three moves, that say no structure, gain more bits by what the coder
    // learns: in one list in that order the claim would not be among the
    // three that are verified.
    let more = |one: &&Proposal| one.adds.compression > claim.adds.compression;
    let more: Vec<&Proposal> = moves.iter().filter(more).collect();
    assert!(more.len() >= 3 && more.iter().all(|one| one.adds.structure < 0.0));
    let found = searched(&seen, 3, 3, 1);
    let claim = child(&found, 0, &claim.words).expect("it is verified");
    assert_eq!(claim.verified_for, Some(Code::Structure));
}

#[test]
fn each_code_has_its_turn_when_one_move_of_each_candidate_is_verified() {
    let seen = files(48);
    // One move of each candidate is verified, and four in all: the first
    // for the structure, the next for the compression, and so on. The first
    // determines a part of each length. On what is found then, the claims
    // that many views show are worth more than the signature, though a file
    // may break them: the tags of all the records, then the six bytes that
    // are the same in forty-eight files.
    let found = searched(&seen, 4, 1, 1);
    let said = |node: &Node| (node.verified_for, node.parent, node.words.clone());
    let said: Vec<_> = found.nodes[1..].iter().map(said).collect();
    let (structure, compression) = (Some(Code::Structure), Some(Code::Compression));
    let bodies = BODIES.to_string();
    let expected = [
        (structure, Some(0), RECORDS.to_string()),
        (compression, Some(1), bodies),
        (structure, Some(2), TAGS.to_string()),
        (compression, Some(3), INSIDE.to_string()),
    ];
    assert_eq!(said, expected);
    assert_eq!(found.kept[0].id, 4);
}

#[test]
fn the_order_is_the_same_on_every_run_and_on_any_number_of_threads() {
    let seen = files(48);
    let order = |found: &Found| {
        let said = |node: &Node| (node.parent, node.order, node.words.clone());
        found.nodes.iter().map(said).collect::<Vec<_>>()
    };
    let once = searched(&seen, 9, 6, 1);
    assert_eq!(order(&once), order(&searched(&seen, 9, 6, 1)));
    let on_three = searched(&seen, 9, 6, 3);
    assert_eq!(order(&once), order(&on_three));
    assert_eq!(once.nodes, on_three.nodes);
}

#[test]
fn every_move_that_is_proposed_is_counted_once_more_in_the_ledger() {
    let seen = files(48);
    // A search that stops while it expands a candidate, one that stops
    // between two, and one that verifies one move of each candidate.
    for (budget, each) in [(8, 6), (6, 6), (3, 1), (0, 6)] {
        let found = searched(&seen, budget, each, 1);
        let ledger = &found.ledger;
        let after = [
            ledger.verified,
            ledger.no_gain,
            ledger.seen_before,
            ledger.beyond_the_best,
            ledger.at_the_stop,
        ];
        assert_eq!(ledger.proposed, after.iter().sum::<u64>(), "{ledger:?}");
        assert_eq!(ledger.verified, budget as u64);
        assert_eq!(ledger.verified, ledger.possible + ledger.impossible);
        assert_eq!(ledger.verified, ledger.verified_for.values().sum::<u64>());
        // What is proposed is a move: those that are withheld are not among
        // them, nor those that the shapes refuse, which are to cut bits out
        // of a tag or of a length that a chain names.
        let by_move =
            |of: fn(&trame_search::Tried) -> u64| -> u64 { ledger.by_move.values().map(of).sum() };
        assert_eq!(by_move(|tried| tried.proposed), ledger.proposed);
        assert_eq!(by_move(|tried| tried.verified), ledger.verified);
        assert_eq!(by_move(|tried| tried.withheld), ledger.withheld);
        assert_eq!(by_move(|tried| tried.refused), ledger.refused);
        assert_eq!(ledger.refused > 0, ledger.expanded > 1);
        let of_bits = ledger.by_move.get("bits").map_or(0, |tried| tried.refused);
        assert_eq!(of_bits, ledger.refused);
        assert_eq!(ledger.not_expanded, 0);
        assert!(ledger.why_not_expanded.is_empty());
        // Each candidate that is kept has its leaves: what the files show
        // is told of each.
        assert!(ledger.kept_not_told.is_empty());
        assert!(ledger.kept_not_scored.is_empty() && ledger.kept_no_spans.is_empty());
        assert!(found.kept.iter().all(|kept| !kept.spans.is_empty()));
    }
    // The moves that gain nothing, those beyond the best, and those left
    // when the budget ends are all there in one of these searches.
    let ledger = searched(&seen, 8, 6, 1).ledger;
    assert!(
        ledger.no_gain > 0 && ledger.beyond_the_best > 0,
        "{ledger:?}"
    );
    assert!(ledger.at_the_stop > 0, "{ledger:?}");
    // A search that expands nothing proposes nothing.
    assert_eq!(searched(&seen, 0, 6, 1).ledger.proposed, 0);
    let said = serde_json::json!(ledger);
    let names = [
        "no_gain",
        "at_the_stop",
        "refused",
        "why_not_expanded",
        "kept_not_told",
        "kept_not_scored",
        "kept_no_spans",
    ];
    for name in names {
        assert!(!said[name].is_null(), "{name}");
    }
    assert_eq!(said["by_move"]["cut"]["refused"].as_u64(), Some(0));
}

#[test]
fn the_bounds_of_the_moves_are_told_by_name_each_with_the_times_it_was_reached() {
    let found = searched(&files(48), 3, 6, 1);
    let said = serde_json::json!(found.bounds);
    let names = |of: &serde_json::Value| -> Vec<String> {
        let mut names: Vec<String> = of.as_object().unwrap().keys().cloned().collect();
        names.sort();
        names
    };
    // The bounds, each by its name, with those of the search itself.
    let bounds = [
        ("budget", 3),
        ("cases_at_once", 16),
        ("each", 6),
        ("front_not_kept", 0),
        ("max_before", 16),
        ("max_ahead", 64),
        ("max_bits_row", 8),
        ("max_cases", 64),
        ("max_constant", 1024),
        ("max_cut", 8),
        ("max_depth", 8),
        ("max_listed", 64),
        ("max_records", 65536),
        ("max_row", 128),
        ("rows_looked", 65536),
        ("rows_tried", 8),
        ("seconds", 1200),
        ("sized_at_once", 4),
        ("stops", 6),
        ("switches_at_once", 3),
    ];
    let mut expected: Vec<String> = bounds.iter().map(|(name, _)| name.to_string()).collect();
    expected.push("reached".into());
    expected.sort();
    assert_eq!(names(&said), expected);
    for (name, most) in bounds {
        assert_eq!(said[name].as_u64(), Some(most), "{name}");
    }
    // How many times each was reached: the count of each is there, those
    // that were never reached too.
    let counts = [
        "ahead", "before", "bits", "cases", "constant", "cut", "depth", "listed", "looked",
        "records", "row", "sized", "stops", "switched", "tried", "values",
    ];
    assert_eq!(names(&said["reached"]), counts);
    for count in counts {
        let times = said["reached"][count].as_u64();
        assert_eq!(times, Some(found.bounds.reached.of(count)), "{count}");
    }
    assert_eq!(found.bounds.reached.of("constant"), 0);
    assert!(found.bounds.reached.of("cut") >= 1);
    assert_eq!(found.bounds.reached.of("no such count"), 0);
    // Files that start with more bytes that are the same than a constant
    // may have: the bound is reached, and its count says so.
    let mut random = Random::new(107);
    let long = |random: &mut Random| [vec![0x55; 1100], random.bytes(24)].concat();
    let long: Vec<Vec<u8>> = (0..4).map(|_| long(&mut random)).collect();
    let found = searched(&long, 1, 6, 1);
    let said = serde_json::json!(found.bounds);
    assert!(found.bounds.reached.of("constant") >= 1);
    let times = said["reached"]["constant"].as_u64();
    assert_eq!(times, Some(found.bounds.reached.of("constant")));
    assert_eq!(names(&said["reached"]), counts);
}
