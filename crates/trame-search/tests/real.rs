//! The search on real bytes: files of the corpus, when a test is told where
//! its store is.

use std::fs;
use std::num::NonZero;
use std::path::{Path, PathBuf};

use trame_cli::corpus::{manifest, store};
use trame_score::Files;
use trame_score::set::Set;
use trame_search::claim::{Shown, Support};
use trame_search::{Code, Kind, Limits, Signed, outline, outline_with, search, value};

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
    // verifies the three best moves of the start for each code.
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/jpeg.tsv");
    let set = Set::read(&manifest, Some(20), &place).unwrap();
    let seen = set.bytes();
    let threads = NonZero::new(2).unwrap();
    let limits = Limits {
        budget: 6,
        threads,
        ..Limits::default()
    };
    let found = search(&seen, &[], &limits).unwrap();
    // From the start, one of the moves that are verified for the structure
    // is a prefix that is a signature, which the twenty files show.
    let prefix = found.nodes.iter().find(|one| one.kind == "prefix");
    let first = prefix.expect("what the files start with");
    assert_eq!(
        (first.verified_for, first.parent),
        (Some(Code::Structure), Some(0))
    );
    let [signature] = &first.claims[..] else {
        panic!("{:?}", first.claims);
    };
    assert_eq!((signature.kind, signature.files), (Kind::Signature, 20));
    assert!(first.estimated.structure > 0.0 && first.estimated.compression > 0.0);
    // Its bytes are those that every file starts with: two at least.
    let (_, hex) = first.words.split_once(" bytes ").unwrap();
    let bytes: Vec<u8> = hex
        .split(' ')
        .map(|byte| u8::from_str_radix(byte, 16).unwrap())
        .collect();
    assert!(bytes.len() >= 2, "{}", first.words);
    assert!(first.words.contains(": starts with the "));
    assert!(seen.iter().all(|file| file.starts_with(&bytes)));
    // The search knows nothing of them. This test does: these files are
    // JPEG files, which start with the marker of the start of an image.
    assert_eq!(bytes[..2], [0xff, 0xd8]);
    // The outline of the candidate calls it a signature.
    let signed = Signed {
        start: true,
        end: false,
    };
    let said = outline_with(&first.library, &[], &[], signed);
    assert!(said.contains(&format!(": signature {hex}\n")), "{said}");
    assert!(!outline(&first.library).contains("signature"));
    // It determines the bits of these bytes in each file, and its risk is
    // not counted: as a claim like another it would be worth less.
    let determined = first.score["structure"]["determined_bits"].as_f64();
    assert_eq!(determined, Some((8 * bytes.len() * 20) as f64));
    assert_eq!(first.predicted_read, 1.0);
    let support = Support {
        seen: 20,
        files: 20,
        views: 20,
    };
    let plain = value(Shown::Always.share(support), first.gains);
    assert!(plain < first.value_bits);
}
