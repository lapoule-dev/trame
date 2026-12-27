//! The whole search: on files that were made with a structure it finds it,
//! on random bytes it keeps the null alone, and it always says what stopped
//! it.

mod common;

use std::num::NonZero;
use std::time::Duration;

use common::{ONE, Random, recorded, slices};
use serde_json::{Value, json};
use trame_search::{Found, Limits, Stopped, search};

/// Files that start and end with four bytes that are always the same, with
/// records between them ([`recorded`]).
fn sample(seed: u64, files: usize) -> Vec<Vec<u8>> {
    let files = recorded(&mut Random::new(seed), files, true);
    let whole = |file: Vec<u8>| [b"HDR!", &file[..], b"END."].concat();
    files.into_iter().map(whole).collect()
}

fn limits(budget: usize) -> Limits {
    Limits {
        budget,
        threads: ONE,
        ..Limits::default()
    }
}

fn searched(seen: &[Vec<u8>], held: &[Vec<u8>], limits: &Limits) -> Found {
    search(&slices(seen), &slices(held), limits).unwrap()
}

fn bits(score: &Value, name: &str) -> f64 {
    score[name].as_f64().unwrap()
}

#[test]
fn the_structure_that_files_were_made_with_is_found() {
    let (seen, held) = (sample(1, 48), sample(2, 9));
    let found = searched(&seen, &held, &limits(60));
    let best = &found.kept[0];
    for line in [
        ": structure, repeated until _.tag == 0xee\n  tag: u1\n  length: u2be\n",
        "    0xa0:\n",
        // What every file starts with and ends with is its signature.
        "f0: signature 48 44 52 21\n",
        ": signature 45 4e 44 2e\n",
    ] {
        assert!(best.outline.contains(line), "{line:?} in\n{}", best.outline);
    }
    // It reads the files that it did not see, in fewer bits than the null.
    let (held, null) = (&best.score.held, &found.null.held);
    assert_eq!((held.files, held.possible), (9, 9));
    assert!(
        held.bits < 0.9 * null.bits,
        "{} of {}",
        held.bits,
        null.bits
    );
    let sum = |score: &Value| bits(score, "data_bits") + bits(score, "description_bits");
    assert!(sum(&found.nodes[best.id].score) < 0.9 * sum(&found.nodes[0].score));
    // What pays the bytes of the first file covers each of them once.
    let paid: u64 = best.spans.iter().map(|span| span.1 - span.0).sum();
    assert_eq!(paid, seen[0].len() as u64);
    assert!(best.spans.iter().any(|span| span.3 == "constant"));
}

#[test]
fn every_candidate_gains_what_its_move_was_estimated_to_gain() {
    let found = searched(&sample(3, 48), &[], &limits(40));
    assert!(found.nodes.len() > 10, "{}", found.nodes.len());
    let sum = |id: usize| {
        let score = &found.nodes[id].score;
        bits(score, "data_bits") + bits(score, "description_bits")
    };
    for node in &found.nodes[1..] {
        let gained = sum(node.parent.unwrap()) - sum(node.id);
        let apart = (gained - node.estimate_bits).abs();
        assert!(
            apart < 1e-6 * gained.abs().max(1.0),
            "{}: {gained}",
            node.words
        );
        assert!(node.order > found.nodes[node.id - 1].order);
    }
    // No two candidates are the same description: what was found again
    // by another way was not verified again.
    let mut hashes: Vec<_> = found.nodes.iter().map(|node| node.library.hash()).collect();
    hashes.sort();
    hashes.dedup();
    assert_eq!(hashes.len(), found.nodes.len());
    assert!(found.ledger.seen_before > 0);
    // Every candidate that was verified is in the ledger, kept or not.
    let ledger = &found.ledger;
    assert_eq!(ledger.possible as usize, found.nodes.len() - 1);
    assert_eq!(ledger.verified, ledger.possible + ledger.impossible);
    let by_move = ledger.by_move.values();
    assert_eq!(
        by_move.map(|tried| tried.verified).sum::<u64>(),
        ledger.verified
    );
    assert_eq!(
        ledger.why_impossible.values().sum::<u64>(),
        ledger.impossible
    );
}

#[test]
fn a_score_of_the_tree_has_neither_fields_nor_files_kept_out() {
    let held = sample(5, 2);
    let found = searched(&sample(4, 6), &held, &limits(6));
    for node in &found.nodes {
        let score = node.score.as_object().unwrap();
        assert!(!score.contains_key("fields") && !score.contains_key("held"));
        assert!(score.contains_key("data_bits") && score.contains_key("explained_bytes"));
    }
    assert_eq!(found.null.held.files, 2);
    for kept in &found.kept {
        assert_eq!(kept.score.held.files, 2);
        assert!(!kept.score.fields.is_empty());
    }
}

#[test]
fn the_front_is_what_no_candidate_beats_and_what_is_kept_is_along_it() {
    // Files whose front has more candidates than are kept along it.
    let found = searched(&sample(5, 64), &[], &limits(100));
    let of = |id: usize| {
        let score = &found.nodes[id].score;
        (bits(score, "data_bits"), bits(score, "description_bits"))
    };
    let beats = |one: usize, other: usize| {
        let ((data, described), (other_data, other_described)) = (of(one), of(other));
        data <= other_data && described <= other_described && of(one) != of(other)
    };
    let ids = 0..found.nodes.len();
    for id in ids.clone() {
        let beaten = ids.clone().any(|other| beats(other, id));
        assert_eq!(found.front.contains(&id), !beaten, "{id}");
    }
    // The start is of the front: no description takes fewer bits.
    assert_eq!(found.front[0], 0);
    // The value of a candidate is the bits that it saves on the files
    // seen, times the share of new files that it is expected to read.
    let sum = |id: usize| of(id).0 + of(id).1;
    let value = |id: usize| found.nodes[id].expected_saving_bits;
    for node in &found.nodes {
        let saved = node.predicted_read * (sum(0) - sum(node.id));
        assert!((value(node.id) - saved).abs() < 1e-6, "{}", node.words);
    }
    // The eight of the greatest value are kept, the greatest first.
    let mut best: Vec<usize> = ids.collect();
    best.sort_by(|one, other| value(*other).total_cmp(&value(*one)).then(one.cmp(other)));
    let kept: Vec<usize> = found.kept.iter().map(|kept| kept.id).collect();
    let first = trame_search::KEPT_BEST;
    assert_eq!(kept[..first], best[..first]);
    for kept in &found.kept {
        assert_eq!(kept.expected_saving_bits, value(kept.id));
    }
    // Then candidates of the front, from the first to the last along it.
    let along = &kept[first..];
    assert!(along.iter().all(|id| found.front.contains(id)), "{along:?}");
    assert_eq!(kept.len(), trame_search::KEPT_MOST);
    assert_eq!(along[0], 0);
    // Two candidates of the front may cost the same: one that has the
    // cases of three tags of four, and one that has three others.
    let described = |id: &usize| of(*id).1;
    assert!(
        along
            .windows(2)
            .all(|pair| described(&pair[0]) <= described(&pair[1]))
    );
    assert!(described(&along[0]) < described(&along[along.len() - 1]));
    let not_kept = found.front.iter().filter(|id| !kept.contains(id)).count();
    assert!(not_kept > 0);
    assert_eq!(found.bounds.front_not_kept, not_kept);
}

#[test]
fn the_candidate_of_the_greatest_value_is_expanded_next() {
    let two = Limits {
        each: 2,
        ..limits(4)
    };
    let found = searched(&sample(12, 48), &[], &two);
    let value = |id: usize| found.nodes[id].expected_saving_bits;
    assert_eq!(found.nodes.len(), 5);
    let parent = |id: usize| found.nodes[id].parent;
    assert_eq!((parent(1), parent(2)), (Some(0), Some(0)));
    assert!(value(1) != value(2));
    let best = if value(1) > value(2) { 1 } else { 2 };
    assert_eq!((parent(3), parent(4)), (Some(best), Some(best)));
    // The best move of a candidate is verified first.
    assert!(found.nodes[1].estimate_bits >= found.nodes[2].estimate_bits);
    assert!(found.nodes[3].estimate_bits >= found.nodes[4].estimate_bits);
}

#[test]
fn random_bytes_leave_the_null_alone() {
    let mut random = Random::new(6);
    let files: Vec<Vec<u8>> = (0..5).map(|file| random.bytes(300 + 40 * file)).collect();
    let found = searched(&files, &files[..2], &limits(300));
    assert_eq!(found.stopped, Stopped::NothingLeft);
    assert_eq!((found.nodes.len(), &found.front), (1, &vec![0]));
    assert_eq!((found.ledger.verified, found.ledger.expanded), (0, 1));
    assert!(found.ledger.proposed > 0);
    let [null] = &found.kept[..] else {
        panic!("{:?}", found.kept);
    };
    assert_eq!(
        (null.id, null.outline.as_str()),
        (0, "f0: bytes [to the end]\n")
    );
    assert_eq!(null.score, found.null);
}

#[test]
fn no_file_leaves_the_null_alone() {
    let found = searched(&[], &[], &limits(300));
    assert_eq!(
        (found.stopped, found.nodes.len()),
        (Stopped::NothingLeft, 1)
    );
    assert_eq!(found.kept[0].spans, []);
}

#[test]
fn the_budget_stops_a_search_and_it_says_so() {
    let found = searched(&sample(7, 8), &[], &limits(3));
    assert_eq!(found.stopped, Stopped::Budget);
    assert_eq!(found.ledger.verified, 3);
    assert_eq!(json!(found.stopped), json!("budget"));
    assert_eq!(found.bounds.budget, 3);
}

#[test]
fn time_stops_a_search_and_it_says_so() {
    let none = Limits {
        time: Duration::ZERO,
        ..limits(300)
    };
    let found = searched(&sample(7, 8), &[], &none);
    assert_eq!((found.stopped, found.nodes.len()), (Stopped::Time, 1));
    assert_eq!(found.ledger.verified, 0);
    assert_eq!(json!(found.stopped), json!("time"));
}

#[test]
fn the_same_files_give_the_same_tree_on_any_number_of_threads() {
    let (seen, held) = (sample(8, 8), sample(9, 3));
    let alone = searched(&seen, &held, &limits(25));
    let three = Limits {
        threads: NonZero::new(3).unwrap(),
        ..limits(25)
    };
    let together = searched(&seen, &held, &three);
    assert_eq!(json!(alone), json!(together));
    assert_eq!(json!(alone), json!(searched(&seen, &held, &limits(25))));
}

#[test]
fn only_the_best_moves_of_a_candidate_are_verified() {
    let one = Limits {
        each: 1,
        ..limits(300)
    };
    let found = searched(&sample(10, 8), &[], &one);
    // Each candidate has one child at most.
    for node in &found.nodes {
        let children = found.nodes.iter().filter(|one| one.parent == Some(node.id));
        assert!(children.count() <= 1);
    }
    assert!(found.ledger.beyond_the_best > 0);
    assert_eq!(found.stopped, Stopped::NothingLeft);
}
