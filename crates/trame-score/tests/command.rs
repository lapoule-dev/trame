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
    // One that says something for which the scorer has no rule.
    let unruled = "meta: {id: unruled}\nseq:\n  - {id: magic, contents: AB}\n  \
                   - {id: name, size: 2, process: rol(1)}\n";
    files.push(("unruled.ksy".into(), unruled.as_bytes().to_vec()));
    // One that says two things of the bytes: a number that has to be a
    // constant, then a constant.
    let said = "meta: {id: said}\nseq:\n  - {id: a, type: u1, valid: {eq: 65}}\n  \
                - {id: b, contents: B}\n  - {id: rest, size-eos: true}\n";
    files.push(("said.ksy".into(), said.as_bytes().to_vec()));
    // One that reads the second file alone, and one that reads none.
    for (name, contents) in [("second", "other"), ("none", "zzz")] {
        let description =
            format!("meta: {{id: {name}}}\nseq:\n  - {{id: magic, contents: {contents}}}\n");
        files.push((format!("{name}.ksy"), description.into_bytes()));
    }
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
    // What paid the bytes of the first file: all of them, as bytes.
    assert_eq!(report["spans_of"], 0);
    let spans = report["spans"].as_array().unwrap();
    assert_eq!(spans.len(), 1, "{out}");
    assert_eq!(
        spans[0].as_array().unwrap()[..4],
        serde_json::json!([0, 4, "null/bytes", "bytes"])
            .as_array()
            .unwrap()[..]
    );
}

#[test]
fn the_leaves_of_the_first_file_that_is_read_are_printed() {
    let args = ["marked.ksy", "files.tsv", "3", "held.tsv", "store"];
    let (_, out, _) = printed("leaves", &args);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["spans_of"], 0, "{out}");
    let expected = serde_json::json!([
        [0, 2, "marked/magic", "constant", 0.0],
        [2, 3, "marked/n", "u1", 8.0],
        [3, 4, "marked/rest", "bytes", 8.0]
    ]);
    assert_eq!(report["spans"], expected, "{out}");
    // The first file seen is not read: the leaves are those of the second.
    let args = ["second.ksy", "files.tsv", "3", "held.tsv", "store"];
    let (_, out, _) = printed("leaves-second", &args);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["score"]["files"], 1, "{out}");
    assert_eq!(report["spans_of"], 1, "{out}");
    let expected = serde_json::json!([[0, 5, "second/magic", "constant", 0.0]]);
    assert_eq!(report["spans"], expected, "{out}");
    // No file is read: there are no leaves, and no file that they are of.
    let args = ["none.ksy", "files.tsv", "3", "held.tsv", "store"];
    let (code, out, _) = printed("leaves-none", &args);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(
        (code, &report["score"]["files"]),
        (Some(0), &0.into()),
        "{out}"
    );
    assert_eq!(report["spans_of"], Value::Null);
    assert_eq!(report["spans"], serde_json::json!([]));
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
    assert_eq!(not_read[0]["gave_up"], false);
    // Nothing of what the file holds is printed.
    assert!(!why.contains("6f 74") && !why.contains("found"), "{why}");
}

#[test]
fn what_a_description_says_is_printed_with_its_support_the_most_evidence_first() {
    let args = ["said.ksy", "files.tsv", "3", "held.tsv", "store"];
    let (code, out, err) = printed("said", &args);
    assert_eq!((code, err.as_str()), (Some(0), ""), "{out}");
    let report: Value = serde_json::from_str(&out).unwrap();
    let score = &report["score"];
    // Two files seen are read. The constant is said second, and comes
    // first: a byte in each file, said in a byte. The number costs more to
    // say than two files show: the value 65 is 13 bits and its sign, after
    // four that say it is a whole number and six of the `valid`.
    // Two files of three are read: how many of four numbers, and which of
    // three sets.
    let which = score["structure"]["which_bits"].as_f64().unwrap();
    assert!((which - 12f64.log2()).abs() < 1e-9, "{out}");
    let expected = serde_json::json!([
        {
            "path": "said/b", "what": "contents", "files": 2, "views": 2,
            "determined_bits": 16.0, "view_bits": 8.0, "stated_bits": 8.0,
            "evidence_bits": 8.0 - which,
        },
        {
            "path": "said/a", "what": "valid", "files": 2, "views": 2,
            "determined_bits": 16.0, "view_bits": 8.0, "stated_bits": 24.0,
            "evidence_bits": -8.0 - which,
        },
    ]);
    // Against the background of the files, what the two determine is all
    // that is determined, and the regret of the files stands apart.
    let mut constructions = score["constructions"].clone();
    let each = constructions.as_array_mut().unwrap().iter_mut();
    let each = each.map(|one| one.as_object_mut().unwrap().remove("background_bits"));
    let each: Vec<f64> = each.map(|bits| bits.unwrap().as_f64().unwrap()).collect();
    let of = |name: &str| score["structure"]["background"][name].as_f64().unwrap();
    assert!(each.iter().all(|bits| (1.0..16.0).contains(bits)), "{out}");
    let determined = of("determined_bits");
    assert!(
        (each.iter().sum::<f64>() - determined).abs() < 1e-9,
        "{out}"
    );
    let described = score["description_bits"].as_f64().unwrap();
    let evidence = determined - of("regret_bits") - described - which;
    assert!((of("evidence_bits") - evidence).abs() < 1e-9, "{out}");
    assert_eq!(constructions, expected, "{out}");
    // The whole: 32 bits determined, less the bits of the description and
    // those that say which files it reads.
    let structure = &score["structure"];
    assert_eq!(structure["determined_bits"], 32.0);
    let described = score["description_bits"].as_f64().unwrap();
    let evidence = structure["evidence_bits"].as_f64().unwrap();
    assert!(
        (evidence - (32.0 - described - which)).abs() < 1e-9,
        "{out}"
    );
    // Of the two files kept out, one is read: 16 bits, less those of one of
    // three numbers and of one of two files.
    let held = &score["held"]["structure"];
    assert_eq!(held["determined_bits"], 16.0);
    let evidence = held["evidence_bits"].as_f64().unwrap();
    assert!((evidence - (16.0 - 6f64.log2())).abs() < 1e-9, "{out}");
    // The null says nothing.
    let args = ["--null", "files.tsv", "3", "held.tsv", "store"];
    let (_, out, _) = printed("said-null", &args);
    let report: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(report["score"]["constructions"], serde_json::json!([]));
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

#[test]
fn a_description_that_says_something_without_a_rule_makes_the_command_fail() {
    let args = ["unruled.ksy", "files.tsv", "3", "held.tsv", "store"];
    let (code, out, err) = printed("unruled", &args);
    // It is no trouble with the arguments, and nothing is printed.
    assert_eq!((code, out.as_str()), (Some(1), ""), "{err}");
    assert_eq!(
        err.trim_end(),
        "the scorer has no rule for `process: rol`, in unruled/name"
    );
}
