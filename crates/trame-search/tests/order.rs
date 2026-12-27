//! The order that the moves of a candidate are verified in: that of the
//! value that the candidate of each is estimated to have, and not that of
//! the bits that each is estimated to gain.

mod common;

use std::num::NonZero;

use common::{Random, record, slices};
use trame_search::moves::Kind;
use trame_search::{Found, Limits, Node, expected_saving_bits, predicted_read, search};

/// Files of four bytes that are the same in every file, then records of
/// two tags, the bodies of one being bytes of two values, then one record
/// of a last tag, then six bytes that are the same in every file, then
/// bytes of any value.
///
/// The records save many bits and claim once. The four bytes are a
/// signature: they save few bits and risk nothing. The six bytes are not
/// at an end of the file: they save more bits than the four, and are a
/// claim that a file never seen may break.
fn files(count: usize) -> Vec<Vec<u8>> {
    let mut random = Random::new(101);
    let file = |random: &mut Random| {
        let mut file = b"\x7f\x10\x5a\xc3".to_vec();
        for _ in 0..16 + random.below(8) {
            let len = 90 + random.below(60);
            match random.below(2) {
                0 => file.extend(record(0xa0, &random.among(&[0, 1], len))),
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
const SIGNATURE: &str = "null/f0: starts with the 4 bytes 7f 10 5a c3";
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

/// `data_bits + description_bits` of a candidate.
fn sum(node: &Node) -> f64 {
    let bits = |name: &str| node.score[name].as_f64().unwrap();
    bits("data_bits") + bits("description_bits")
}

/// The value that a candidate was to have by the estimate of its move,
/// worked out here from what the tree says: the share of new files that
/// its claims give, times what the candidate it was made from saves, plus
/// the estimate.
fn estimated(found: &Found, node: &Node, seen: usize) -> f64 {
    let parent = &found.nodes[node.parent.unwrap()];
    let share = predicted_read(&node.claims, seen);
    expected_saving_bits(
        share,
        sum(&found.nodes[0]),
        sum(parent) - node.estimate_bits,
    )
}

/// The candidate made by the move of these words from this one.
fn child<'a>(found: &'a Found, parent: usize, words: &str) -> Option<&'a Node> {
    let of_parent = |node: &&Node| node.parent == Some(parent) && node.words == words;
    found.nodes.iter().find(of_parent)
}

#[test]
fn the_moves_of_a_candidate_are_verified_by_the_value_estimated_for_each() {
    let seen = files(48);
    let found = searched(&seen, 24, 6, 1);
    // What each candidate was estimated to be worth is the rule of the
    // value on the estimate of its move.
    for node in found.nodes.iter().skip(1) {
        let expected = estimated(&found, node, seen.len());
        let apart = (node.estimated_saving_bits - expected).abs();
        assert!(apart < 1e-6 * expected.abs().max(1.0), "{}", node.words);
    }
    // The candidates made from one are verified in that order, the
    // greatest first.
    let mut pairs = 0;
    for parent in &found.nodes {
        let made = |node: &&Node| node.parent == Some(parent.id);
        let made: Vec<&Node> = found.nodes.iter().filter(made).collect();
        for pair in made.windows(2) {
            assert!(pair[0].order < pair[1].order);
            assert!(
                pair[0].estimated_saving_bits >= pair[1].estimated_saving_bits,
                "{} before {}",
                pair[0].words,
                pair[1].words
            );
            pairs += 1;
        }
    }
    assert!(pairs >= 10, "{pairs}");
    // That is not the order of the bits that the moves gain. Once the
    // records and the bodies of one tag are said, the six bytes inside
    // are the move that gains the most bits, and the signature gains
    // fewer.
    let records = child(&found, 0, RECORDS).expect("the records");
    let bodies = child(&found, records.id, BODIES).expect("the bodies");
    let moves = common::proposed(&bodies.library, &seen).moves;
    let inside = &moves[0];
    assert_eq!(
        (inside.words.as_str(), inside.claims),
        (INSIDE, Some(Kind::Prefix))
    );
    let signature = child(&found, bodies.id, SIGNATURE).expect("the signature");
    assert!(signature.estimate_bits < inside.estimate);
    // The candidate of the six bytes would be worth less than the one it
    // is made from: a claim of all the files seen, 1 - 49 / 2500 of the
    // new files are read, and what is saved is more than fifty times
    // what the move gains.
    let share = bodies.predicted_read * (1.0 - 49.0 / 2500.0);
    let saved = sum(&found.nodes[0]) - sum(bodies);
    let worth = share * (saved + inside.estimate);
    assert!(worth < bodies.expected_saving_bits);
    assert!(saved > 50.0 * inside.estimate);
    // So the signature, which risks nothing, is verified first of the
    // moves of that candidate, and the six bytes are not among the six
    // that are: moves that claim nothing and gain little are before them.
    let made = |node: &&Node| node.parent == Some(bodies.id);
    let made: Vec<&Node> = found.nodes.iter().filter(made).collect();
    assert_eq!(made.len(), 6);
    assert_eq!(made[0].words, SIGNATURE);
    assert!(signature.expected_saving_bits > bodies.expected_saving_bits);
    assert!(made.iter().all(|node| node.words != INSIDE));
    assert!(made.iter().all(|node| node.estimate_bits < inside.estimate));
    let kinds = |node: &Node| {
        node.claims
            .iter()
            .map(|one| one.kind)
            .collect::<Vec<Kind>>()
    };
    assert_eq!(kinds(signature), [Kind::Chain, Kind::Signature]);
    // Where what is saved is small, the same claim is worth its risk, and
    // is verified before the signature: made from the records alone.
    let early = child(&found, records.id, SIGNATURE).expect("the signature");
    let claim = child(&found, records.id, INSIDE).expect("the bytes inside");
    assert!(claim.order < early.order);
    assert!(claim.expected_saving_bits > early.expected_saving_bits);
    assert_eq!(kinds(claim), [Kind::Chain, Kind::Prefix]);
}

#[test]
fn a_signature_is_in_the_best_candidate_where_the_greatest_estimate_left_it_out() {
    let seen = files(48);
    // One move of each candidate is verified, and three in all: enough
    // for the records, the bodies of one tag, and one move more.
    let found = searched(&seen, 3, 1, 1);
    let words: Vec<&str> = found.nodes.iter().map(|node| node.words.as_str()).collect();
    assert_eq!(words[1..], [RECORDS, BODIES, SIGNATURE]);
    let best = &found.kept[0];
    assert_eq!(best.id, 3);
    assert!(best.claims.iter().any(|one| one.kind == Kind::Signature));
    assert!(best.outline.starts_with("f0: signature 7f 10 5a c3\n"));
    // The move of the greatest estimate there is the six bytes inside:
    // verified first, it would have taken the place of the signature.
    let bodies = &found.nodes[2];
    let moves = common::proposed(&bodies.library, &seen).moves;
    assert_eq!(moves[0].words, INSIDE);
    let signature = moves.iter().find(|one| one.words == SIGNATURE).unwrap();
    assert!(moves[0].estimate > signature.estimate);
    assert_eq!(found.nodes[3].estimate_bits, signature.estimate);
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
        // What is proposed is a move: none is refused by the shapes, and
        // those that are withheld are not among them.
        let by_move =
            |of: fn(&trame_search::Tried) -> u64| -> u64 { ledger.by_move.values().map(of).sum() };
        assert_eq!(by_move(|tried| tried.proposed), ledger.proposed);
        assert_eq!(by_move(|tried| tried.verified), ledger.verified);
        assert_eq!(by_move(|tried| tried.withheld), ledger.withheld);
        assert_eq!((by_move(|tried| tried.refused), ledger.refused), (0, 0));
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
        ("max_bits_row", 8),
        ("max_cases", 64),
        ("max_constant", 1024),
        ("max_cut", 8),
        ("max_depth", 8),
        ("max_records", 65536),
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
        "before", "bits", "cases", "constant", "cut", "depth", "records", "sized", "stops",
        "switched", "values",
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
