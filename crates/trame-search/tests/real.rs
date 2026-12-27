//! The search on real bytes: files of the corpus, when a test is told where
//! its store is.

use std::fs;
use std::num::NonZero;
use std::path::{Path, PathBuf};

use trame_cli::corpus::{manifest, store};
use trame_score::Files;
use trame_score::set::Set;
use trame_search::moves::proposals;
use trame_search::views::{Sums, leaves};
use trame_search::{
    Kind, Limits, Proposal, Signed, expected_saving_bits, outline, outline_with, predicted_read,
    search,
};

/// The store of the corpus, when a test is told where it is.
fn the_store() -> Option<PathBuf> {
    let place = std::env::var_os("TRAME_CORPUS_STORE").map(PathBuf::from);
    if place.is_none() {
        eprintln!("skipped: no store of the corpus (set TRAME_CORPUS_STORE to its directory)");
    }
    place
}

/// The files of one type of the manifest of this repository, when a test
/// is told where the store of the corpus is.
fn corpus(kind: &str) -> Option<Vec<Vec<u8>>> {
    let place = the_store()?;
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/manifest.tsv");
    let entries = manifest::parse(&fs::read(manifest).unwrap()).unwrap();
    let of_kind = entries.iter().filter(|entry| entry.kind == kind);
    let files: Vec<Vec<u8>> = of_kind
        .map(|entry| fs::read(store::place(&place, entry)).unwrap())
        .collect();
    assert!(!files.is_empty(), "the manifest names no {kind}");
    Some(files)
}

#[test]
fn a_search_of_real_files_ends_with_candidates_that_read_them() {
    let Some(files) = corpus("text/c") else {
        return;
    };
    let files: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    let (seen, held) = files.split_at(files.len() - 1);
    let limits = Limits {
        budget: 30,
        threads: NonZero::new(2).unwrap(),
        ..Limits::default()
    };
    let found = search(seen, held, &limits).unwrap();
    assert_eq!(found.nodes.len(), 1 + found.ledger.possible as usize);
    let null = found.null.data_bits + found.null.description_bits;
    for kept in &found.kept {
        // What is kept is possible: the scorer says so again.
        let library = &found.nodes[kept.id].library;
        let again = trame_score::score(library, &Files { seen, held }).unwrap();
        assert_eq!(again, kept.score);
        assert_eq!(kept.score.held.files, 1);
        let paid: u64 = kept.spans.iter().map(|span| span.1 - span.0).sum();
        assert_eq!(paid, seen[0].len() as u64);
    }
    let best = &found.kept[0].score;
    assert!(best.data_bits + best.description_bits <= null);
}

#[test]
fn what_real_files_all_start_with_is_found_as_their_signature() {
    let Some(place) = the_store() else {
        return;
    };
    // The first twenty files of a set of one format, and a search that
    // verifies two candidates.
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/jpeg.tsv");
    let set = Set::read(&manifest, Some(20), &place).unwrap();
    let seen = set.bytes();
    let threads = NonZero::new(2).unwrap();
    let limits = Limits {
        budget: 2,
        threads,
        ..Limits::default()
    };
    let found = search(&seen, &[], &limits).unwrap();
    let best = &found.nodes[found.kept[0].id];
    // A search takes first the moves whose candidate is estimated to be
    // worth most. From the start, where nothing is saved yet, a constant
    // of a few bytes is worth the few bits that it gains: with two
    // candidates verified, the best does not say it. It is among the
    // moves that the search proposes on that candidate: one prefix that
    // is a signature, which the twenty files show.
    let none = |claim: &trame_search::Claim| claim.kind != Kind::Signature;
    assert!(best.claims.iter().all(none), "{:?}", best.claims);
    let leaves = leaves(&best.library, &seen, threads).unwrap();
    let proposed = proposals(&best.library, &leaves, &Sums::of(&seen), threads).unwrap();
    let signatures: Vec<&Proposal> = proposed
        .moves
        .iter()
        .filter(|one| one.claims == Some(Kind::Signature) && one.kind == Kind::Prefix)
        .collect();
    let [signature] = signatures[..] else {
        panic!("{} signatures at the start", signatures.len());
    };
    assert_eq!(signature.files, 20);
    assert!(signature.estimate > 0.0);
    // Its bytes are those that every file starts with: two at least.
    let (_, hex) = signature.words.split_once(" bytes ").unwrap();
    let bytes: Vec<u8> = hex
        .split(' ')
        .map(|byte| u8::from_str_radix(byte, 16).unwrap())
        .collect();
    assert!(bytes.len() >= 2, "{}", signature.words);
    assert!(signature.words.contains(": starts with the "));
    assert!(seen.iter().all(|file| file.starts_with(&bytes)));
    // The search knows nothing of them. This test does: these files are
    // JPEG files, which start with the marker of the start of an image.
    assert_eq!(bytes[..2], [0xff, 0xd8]);
    // The candidate that says it is possible, and its outline calls it a
    // signature.
    let files = Files {
        seen: &seen,
        held: &[],
    };
    let score = trame_score::score(&signature.library, &files).unwrap();
    let signed = Signed {
        start: true,
        end: false,
    };
    let said = outline_with(&signature.library, &[], signed);
    assert!(said.contains(&format!(": signature {hex}\n")), "{said}");
    assert!(!outline(&signature.library).contains("signature"));
    // It is worth more than the best candidate, which it was made from:
    // its risk is not counted. As a claim like another it would be worth
    // less, and be left behind, for all that the candidate saves would be
    // at risk for a few bytes.
    let (null, sum) = (found.nodes[0].sum, score.data_bits + score.description_bits);
    let value = |kind: Kind| {
        let mut claims = best.claims.clone();
        claims.push(trame_search::Claim {
            kind,
            words: signature.words.clone(),
            files: signature.files,
        });
        expected_saving_bits(predicted_read(&claims, 20), null, sum)
    };
    assert!(sum < best.sum);
    assert!(value(Kind::Signature) > best.expected_saving_bits);
    assert!(value(Kind::Prefix) < best.expected_saving_bits);
}
