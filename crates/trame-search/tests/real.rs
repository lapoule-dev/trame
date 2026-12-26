//! The search on real bytes: files of the corpus, when a test is told where
//! its store is.

use std::fs;
use std::num::NonZero;
use std::path::{Path, PathBuf};

use trame_cli::corpus::{manifest, store};
use trame_score::Files;
use trame_search::{Limits, search};

/// The files of one type of the manifest of this repository, when a test
/// is told where the store of the corpus is.
fn corpus(kind: &str) -> Option<Vec<Vec<u8>>> {
    let Some(place) = std::env::var_os("TRAME_CORPUS_STORE").map(PathBuf::from) else {
        eprintln!("skipped: no store of the corpus (set TRAME_CORPUS_STORE to its directory)");
        return None;
    };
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
