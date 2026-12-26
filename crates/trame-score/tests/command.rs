//! The command, run as its user runs it, on a store that the test makes.

use std::path::Path;

use serde_json::Value;
use trame_core::hash::Hash;
use trame_testing::command::{directory, run};

const SCORE: &str = env!("CARGO_BIN_EXE_trame-score");

/// A manifest that names these files, and the store that holds them.
fn store(files: &[(&str, &[u8])]) -> Vec<(String, Vec<u8>)> {
    let mut manifest = String::from("type\tsource\tcommit\tpath\tlicence\tsize\tblake3\n");
    let mut all = Vec::new();
    for (name, bytes) in files {
        let hash = Hash::of(bytes);
        let commit = "0".repeat(40);
        let size = bytes.len();
        manifest +=
            &format!("kind\thttps://example.org/files\t{commit}\t{name}\tMIT\t{size}\t{hash}\n");
        all.push((format!("store/kind/{hash}"), bytes.to_vec()));
    }
    all.push(("files.tsv".into(), manifest.into_bytes()));
    all
}

/// What the command prints for these arguments, in a directory with three
/// files seen and two kept out.
fn printed(test: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let seen: [(&str, &[u8]); 3] = [("one", b"AB\x01x"), ("two", b"other"), ("three", b"AB\x02")];
    let held: [(&str, &[u8]); 2] = [("four", b"AB\x01"), ("five", b"no")];
    let mut files = store(&seen);
    let held = store(&held)
        .into_iter()
        .map(|(name, bytes)| match name.as_str() {
            "files.tsv" => ("held.tsv".to_string(), bytes),
            _ => (name, bytes),
        });
    files.extend(held);
    let description = "meta: {id: marked}\nseq:\n  - {id: magic, contents: AB}\n  \
                       - {id: n, type: u1}\n  - {id: rest, size-eos: true}\n";
    files.push(("marked.ksy".into(), description.as_bytes().to_vec()));
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, bytes)| (&**name, &**bytes))
        .collect();
    let dir = directory(test, &files);
    let ran = run(SCORE, Path::new(&dir), args);
    std::fs::remove_dir_all(dir).unwrap();
    ran
}

#[test]
fn the_null_is_scored_on_the_first_files_of_a_manifest() {
    let args = ["--null", "files.tsv", "2", "held.tsv", "store"];
    let (code, out, err) = printed("null", &args);
    assert_eq!((code, err.as_str()), (Some(0), ""), "{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["description"], Value::Null);
    assert_eq!(report["seen"], serde_json::json!({"files": 2, "bytes": 9}));
    assert_eq!(report["held"], serde_json::json!({"files": 2, "bytes": 5}));
    let score = &report["score"];
    assert_eq!(score["files"], 2);
    assert_eq!(score["data_bits"], score["null_bits"]);
    assert_eq!(score["held"]["possible"], 2);
    assert_eq!(report["not_read"], serde_json::json!([]));
}

#[test]
fn a_description_is_scored_where_it_reads_and_the_other_files_are_named() {
    let args = ["marked.ksy", "files.tsv", "3", "held.tsv", "store"];
    let (code, out, err) = printed("description", &args);
    assert_eq!((code, err.as_str()), (Some(0), ""), "{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["description"], "marked.ksy");
    let score = &report["score"];
    assert_eq!(
        (&score["files"], &score["bytes"]),
        (&2.into(), &7.into()),
        "{out}"
    );
    assert_eq!(score["explained_bytes"], 6);
    assert_eq!(score["held"]["files"], 2);
    assert_eq!(score["held"]["possible"], 1);
    let not_read = report["not_read"].as_array().unwrap();
    assert_eq!(not_read.len(), 1, "{out}");
    assert_eq!(
        (&not_read[0]["file"], &not_read[0]["name"]),
        (&1.into(), &"two".into())
    );
    let why = not_read[0]["why"].as_str().unwrap();
    assert!(why.starts_with("not read: at byte 0, in magic: "), "{why}");
    // Nothing of what the file holds is printed.
    assert!(!why.contains("6f 74") && !why.contains("found"), "{why}");
}

#[test]
fn what_is_wrong_with_the_arguments_is_told_and_nothing_is_printed() {
    let cases: [(&[&str], &str); 5] = [
        (
            &["--null", "files.tsv", "2", "held.tsv"],
            "usage: trame-score",
        ),
        (
            &["--null", "files.tsv", "two", "held.tsv", "store"],
            "usage: trame-score",
        ),
        (
            &["--null", "files.tsv", "4", "held.tsv", "store"],
            "3 files, and 4 are asked for",
        ),
        (
            &["--null", "missing.tsv", "1", "held.tsv", "store"],
            "missing.tsv: ",
        ),
        (
            &["missing.ksy", "files.tsv", "1", "held.tsv", "store"],
            "missing.ksy: ",
        ),
    ];
    for (index, (args, told)) in cases.into_iter().enumerate() {
        let (code, out, err) = printed(&format!("wrong-{index}"), args);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{args:?}: {err}");
        assert!(err.contains(told), "{args:?}: {err}");
    }
}
