//! The whole search: on files that were made with a structure it finds it,
//! on random bytes it keeps the null alone, and it always says what stopped
//! it.

mod common;

use std::num::NonZero;
use std::time::Duration;

use common::{ONE, Random, recorded, slices};
use serde_json::{Value, json};
use trame_search::{Code, Found, Gains, Limits, Stopped, search};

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
        ": structure, repeated until _.tag == 0xee (48 files, 48 views)\n  tag: u1, one of ",
        "  length: u2be\n",
        "    0xa0:\n",
        // What every file starts with and ends with is its signature.
        "f0: signature 48 44 52 21 (48 files, 48 views)\n",
        ": signature 45 4e 44 2e (48 files, 48 views)\n",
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
fn every_candidate_adds_what_its_move_was_estimated_to_add_under_both_codes() {
    let found = searched(&sample(3, 48), &[], &limits(40));
    assert!(found.nodes.len() > 10, "{}", found.nodes.len());
    for node in &found.nodes[1..] {
        // What it gains is what its score says, under each code.
        let null = bits(&node.score, "null_bits");
        let sum = bits(&node.score, "data_bits") + bits(&node.score, "description_bits");
        assert_eq!(node.gains.compression, null - sum);
        let evidence = bits(&node.score["structure"], "evidence_bits");
        assert_eq!(node.gains.structure, evidence);
        for code in Code::ALL {
            let parent = &found.nodes[node.parent.unwrap()];
            let added = node.gains.under(code) - parent.gains.under(code);
            let apart = (added - node.estimated.under(code)).abs();
            assert!(
                apart < 1e-6 * added.abs().max(1.0),
                "{code:?}, {}: {added}",
                node.words
            );
        }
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
    // Files of five times six bytes of two values, each time with a byte
    // after them that is always the same, then thirty bytes of any value.
    // Candidates that claim more or fewer of the five bytes, and cut more
    // or less, are each the best at something: the front has more than are
    // kept along it.
    let mut random = Random::new(7);
    let file = |random: &mut Random| {
        let twos = [0, 2, 4, 6, 8].map(|low| {
            let twos = random.among(&[low, low + 1], 6);
            [&twos[..], &[0x50 + low]].concat()
        });
        [&twos.concat()[..], &random.bytes(30)].concat()
    };
    let mut files: Vec<Vec<u8>> = (0..15).map(|_| file(&mut random)).collect();
    let held = files.split_off(12);
    let found = searched(&files, &held, &limits(100));
    let of = |id: usize| {
        let node = &found.nodes[id];
        let Gains {
            structure,
            compression,
        } = node.gains;
        [structure, compression, node.predicted_read]
    };
    // It is over the three criteria: no other is as good on all the three,
    // and better on one.
    let beats = |one: usize, other: usize| {
        let mut both = of(one).into_iter().zip(of(other));
        both.all(|(one, other)| one >= other) && of(one) != of(other)
    };
    let ids = 0..found.nodes.len();
    for id in ids.clone() {
        let beaten = ids.clone().any(|other| beats(other, id));
        assert_eq!(found.front.contains(&id), !beaten, "{id}");
    }
    // The value of a candidate is half the bits that it saves under the two
    // codes, times the share of new files that it is expected to read.
    let value = |id: usize| found.nodes[id].value_bits;
    for node in &found.nodes {
        let mean = (node.gains.structure + node.gains.compression) / 2.0;
        let share = if mean > 0.0 { node.predicted_read } else { 1.0 };
        assert!(
            (value(node.id) - share * mean).abs() < 1e-6,
            "{}",
            node.words
        );
    }
    // The eight of the greatest value are kept, the greatest first.
    let mut best: Vec<usize> = ids.clone().collect();
    best.sort_by(|one, other| value(*other).total_cmp(&value(*one)).then(one.cmp(other)));
    let kept: Vec<usize> = found.kept.iter().map(|kept| kept.id).collect();
    let first = trame_search::KEPT_BEST;
    assert_eq!(kept[..first], best[..first]);
    for kept in &found.kept {
        assert_eq!(kept.value_bits, value(kept.id));
        assert_eq!(kept.gains, found.nodes[kept.id].gains);
        // What it determines of a file kept out, over those that it reads.
        let held = &kept.score.held;
        assert_eq!(held.possible, 3);
        let determined = held.structure.determined_bits / 3.0;
        assert_eq!(kept.held_determined_bits_a_file, Some(determined));
    }
    // Three are named: the best by the value, by the structure and by the
    // compression, each times the share. All three are kept.
    let most = |worth: &dyn Fn(&trame_search::Node) -> f64| {
        let mut most = found.nodes.iter();
        let first = most.next().unwrap();
        most.fold(first, |most, node| match worth(node) > worth(most) {
            true => node,
            false => most,
        })
        .id
    };
    let named = found.best;
    assert_eq!(named.value, kept[0]);
    assert_eq!(
        named.structure,
        most(&|node| node.predicted_read * node.gains.structure)
    );
    assert_eq!(
        named.compression,
        most(&|node| node.predicted_read * node.gains.compression)
    );
    for named in [named.value, named.structure, named.compression] {
        assert!(kept.contains(&named), "{named}");
    }
    let said = serde_json::json!(found);
    assert_eq!(said["best"]["structure"], named.structure);
    for one in [&said["kept"][0], &said["nodes"][0]] {
        for name in [
            "structure_bits",
            "compression_bits",
            "predicted_read",
            "value_bits",
        ] {
            assert!(one[name].is_f64(), "{name}");
        }
    }
    assert!(said["kept"][0]["held_determined_bits_a_file"].is_f64());
    // Then candidates of the front, from the first to the last along it.
    let named = [named.structure, named.compression];
    let others = kept[first..].iter().filter(|id| named.contains(id)).count();
    let along = &kept[first + others..];
    assert!(along.iter().all(|id| found.front.contains(id)), "{along:?}");
    assert_eq!(kept.len(), trame_search::KEPT_MOST);
    let described = |id: &usize| bits(&found.nodes[*id].score, "description_bits");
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
    let value = |id: usize| found.nodes[id].value_bits;
    assert_eq!(found.nodes.len(), 5);
    let parent = |id: usize| found.nodes[id].parent;
    assert_eq!((parent(1), parent(2)), (Some(0), Some(0)));
    assert!(value(1) != value(2));
    let best = if value(1) > value(2) { 1 } else { 2 };
    assert_eq!((parent(3), parent(4)), (Some(best), Some(best)));
    // The best move of a candidate for each code is verified.
    let codes = |id: usize| found.nodes[id].verified_for;
    let both = [Some(Code::Structure), Some(Code::Compression)];
    assert_eq!([codes(1), codes(2)], both);
    assert_eq!([codes(3), codes(4)], both);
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
