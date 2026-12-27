//! The command, run as its user runs it, on a store that the test makes.

mod common;

use std::path::Path;

use common::{Random, recorded};
use serde_json::{Value, json};
use trame_core::hash::Hash;
use trame_testing::command::{directory, run};

const SEARCH: &str = env!("CARGO_BIN_EXE_trame-search");

/// A manifest of this name that names these files, and the store that
/// holds them.
fn store(manifest: &str, files: &[Vec<u8>]) -> Vec<(String, Vec<u8>)> {
    let mut text = String::from("type\tsource\tcommit\tpath\tlicence\tsize\tblake3\n");
    let mut all = Vec::new();
    for (number, bytes) in files.iter().enumerate() {
        let hash = Hash::of(bytes);
        let commit = "0".repeat(40);
        let size = bytes.len();
        text += &format!(
            "kind\thttps://example.org/files\t{commit}\t{manifest}-{number}\tMIT\t{size}\t{hash}\n"
        );
        all.push((format!("store/kind/{hash}"), bytes.clone()));
    }
    all.push((manifest.to_string(), text.into_bytes()));
    all
}

/// What the command prints for these arguments, in a directory with fifty
/// files of records to see and two kept out.
fn printed(test: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let mut random = Random::new(1);
    let mut files = store("seen.tsv", &recorded(&mut random, 50, true));
    files.extend(store("held.tsv", &recorded(&mut random, 2, true)));
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, bytes)| (&**name, &**bytes))
        .collect();
    let dir = directory(test, &files);
    let ran = run(SEARCH, Path::new(&dir), args);
    std::fs::remove_dir_all(dir).unwrap();
    ran
}

#[test]
fn a_search_prints_its_tree_and_what_it_keeps() {
    let args = ["seen.tsv", "48", "held.tsv", "store", "--budget", "8"];
    let (code, out, err) = printed("search", &args);
    assert_eq!((code, err.as_str()), (Some(0), ""), "{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["seen"]["files"], json!(48));
    assert_eq!(report["held"]["files"], json!(2));
    assert_eq!(report["stopped"], json!("budget"));
    assert_eq!(report["ledger"]["verified"], json!(8));
    assert_eq!(report["bounds"]["budget"], json!(8));
    let nodes = report["nodes"].as_array().unwrap();
    assert_eq!(nodes[0]["kind"], json!("start"));
    assert_eq!(nodes[0]["parent"], Value::Null);
    assert_eq!(nodes[1]["parent"], json!(0));
    assert!(nodes[1]["move"].as_str().unwrap().starts_with("null/f0: "));
    // The start claims nothing, and reads every new file.
    assert_eq!(nodes[0]["claims"], json!([]));
    assert_eq!(nodes[0]["predicted_read"], json!(1.0));
    let kept = report["kept"].as_array().unwrap();
    assert!(
        kept[0]["outline"]
            .as_str()
            .unwrap()
            .contains("repeated until")
    );
    assert_eq!(kept[0]["score"]["held"]["files"], json!(2));
    // The best has records: it claims them of the files seen.
    let claims = kept[0]["claims"].as_array().unwrap();
    assert!(claims.iter().any(|claim| claim["kind"] == json!("chain")));
    assert!(claims.iter().all(|claim| claim["files"] == json!(48)));
    // Each tells its field, what it says, what shows it, what it determines
    // of a file and its share.
    let mut names = [
        "kind",
        "field",
        "move",
        "files",
        "views",
        "determined_bits_a_file",
        "share",
    ];
    names.sort_unstable();
    for claim in claims {
        let told: Vec<&String> = claim.as_object().unwrap().keys().collect();
        assert_eq!(told, names);
        assert!(claim["field"].as_str().unwrap().starts_with("null"));
        let share = claim["share"].as_f64().unwrap();
        assert!(share > 0.9 && share <= 1.0, "{claim}");
    }
    let predicted = kept[0]["predicted_read"].as_f64().unwrap();
    assert!(predicted > 0.0 && predicted < 1.0, "{predicted}");
    assert!(kept[0]["spans"][0].as_array().unwrap().len() == 5);
    assert!(report["front"].as_array().unwrap().contains(&kept[0]["id"]));
    assert!(report["seconds"].as_f64().unwrap() >= 0.0);
}

#[test]
fn what_is_wrong_with_the_arguments_is_said_and_nothing_is_printed() {
    let usage = "usage: trame-search SEEN.tsv COUNT HELD.tsv STORE [--budget N] [--minutes M]\n";
    for args in [
        &["seen.tsv", "4", "held.tsv"][..],
        &["seen.tsv", "four", "held.tsv", "store"],
        &["seen.tsv", "4", "held.tsv", "store", "--budget", "many"],
        &["seen.tsv", "4", "held.tsv", "store", "--minutes"],
        &["seen.tsv", "4", "held.tsv", "store", "--other", "1"],
    ] {
        let (code, out, err) = printed("usage", args);
        assert_eq!((code, out.as_str(), err.as_str()), (Some(2), "", usage));
    }
    // More files than the manifest names.
    let (code, out, err) = printed("many", &["seen.tsv", "51", "held.tsv", "store"]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(
        err.ends_with("seen.tsv: 50 files, and 51 are asked for\n"),
        "{err}"
    );
}

#[test]
fn no_time_stops_the_command_at_the_start() {
    let args = ["seen.tsv", "5", "held.tsv", "store", "--minutes", "0"];
    let (code, out, _) = printed("time", &args);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!((code, &report["stopped"]), (Some(0), &json!("time")));
    assert_eq!(report["nodes"].as_array().unwrap().len(), 1);
}
