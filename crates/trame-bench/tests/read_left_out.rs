//! Instances left out of the files of a corpus: counted for each file,
//! compared between the runs, and told apart in the report.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_bench::manifest::HEADER;
use trame_bench::read::{DATA_LIMIT, Data, Left, Outcome, Row, Told, render};
use trame_cli::{LeftOut, Missing};
use trame_core::hash::Hash;

/// A byte that says where another is, which nothing asks for, and one
/// that says how many bytes follow, read from where a third byte says.
const FAR: &str = "\
meta:
  id: far
seq:
  - id: at
    type: u1
  - id: asked_at
    type: u1
  - id: body
    size: asked
instances:
  far:
    pos: at
    type: u1
  asked:
    pos: asked_at
    type: u1
";

/// Boxes to the end of the file, each with a byte somewhere.
const BOXES: &str = "\
meta:
  id: boxes
seq:
  - id: boxes
    type: box
    repeat: eos
types:
  box:
    seq:
      - id: at
        type: u1
    instances:
      far:
        pos: at
        type: u1
";

/// A byte, and a letter after it that nothing asks for.
const LETTER: &str = "\
meta:
  id: letter
seq:
  - id: a
    type: u1
instances:
  letter:
    pos: 1
    contents: Z
";

/// A manifest of these files, each with its type and its path, the store
/// that holds them, and the descriptions above: the three places.
fn fixture(name: &str, files: &[(&str, &str, &[u8])]) -> [PathBuf; 3] {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&directory);
    let manifest = directory.join("manifest.tsv");
    let store = directory.join("store");
    let descriptions = directory.join("descriptions");
    fs::create_dir_all(descriptions.join("t")).unwrap();
    fs::write(descriptions.join("t/far.ksy"), FAR).unwrap();
    fs::write(descriptions.join("t/boxes.ksy"), BOXES).unwrap();
    fs::write(descriptions.join("t/letter.ksy"), LETTER).unwrap();
    let mut text = format!("{HEADER}\n");
    let commit = "0".repeat(40);
    for (kind, path, content) in files {
        let hash = Hash::of(content);
        let size = content.len();
        text += &format!("{kind}\tnowhere\t{commit}\t{path}\tunstated\t{size}\t{hash}\n");
        fs::create_dir_all(store.join(kind)).unwrap();
        fs::write(store.join(kind).join(hash.to_string()), content).unwrap();
    }
    fs::write(&manifest, text).unwrap();
    [manifest, store, descriptions]
}

fn has_line(report: &str, line: &str) {
    assert!(
        report.lines().any(|one| one == line),
        "missing {line:?} in:\n{report}"
    );
}

#[test]
fn the_corpus_read_counts_what_each_file_is_without() {
    // Too large for its data to be written: only checking says what it is
    // without.
    let large = vec![0; DATA_LIMIT as usize + 1];
    let files: [(&str, &str, &[u8]); 8] = [
        // Read to its end, with every instance.
        ("t/far.ksy", "whole", &[0, 1, 5]),
        // The same, without the instance that nothing asks for.
        ("t/far.ksy", "whole-left", &[9, 1, 5]),
        // Read in part, with and without it.
        ("t/far.ksy", "part", &[0, 1, 5, 7]),
        ("t/far.ksy", "part-left", &[9, 1, 5, 7]),
        // The instance that the sequence asks for is not there.
        ("t/far.ksy", "none", &[0, 9, 0]),
        // Three boxes of four are without theirs.
        ("t/boxes.ksy", "boxes", &[9, 4, 8, 0]),
        ("t/boxes.ksy", "boxes-whole", &[1, 0]),
        ("t/letter.ksy", "large-left", &large),
    ];
    let [manifest, store, descriptions] = fixture("read-left-out", &files);
    let mut corpus = Command::new(env!("CARGO_BIN_EXE_corpus"));
    corpus
        .arg("read")
        .arg(&manifest)
        .arg(&store)
        .arg(&descriptions);
    let output = corpus.output().unwrap();
    let out = String::from_utf8(output.stdout).unwrap();
    let err = String::from_utf8(output.stderr).unwrap();
    // A file with instances left out is read: it is no failure.
    assert_eq!((output.status.code(), err.as_str()), (Some(0), ""), "{out}");
    for line in [
        "| Read whole | 4 | 4 |",
        "| Read in part | 3 | 3 |",
        "| Does not match | 1 | 1 |",
        "- Engines agree: 8 of 8 files both ran on",
        "- Read whole by both: 2 with no instance left out, 2 with instances left out",
        "- Read in part by both: 1 with no instance left out, 2 with instances left out",
        "- Instances left out: 6 in 4 files; not told in 0 files; the runs differ in 0 files",
        "- Data: 6 same, 0 differ, 0 not written, 1 over 1 MiB",
        // The tables of types and of files say what they said.
        "| `t/far.ksy` | 5 | 2 | 2 | 1 | 0 | 0 | 0 | 2 | 12 of 14 |",
        "| `t/far.ksy` | `whole-left` | 3 | whole | whole | yes | same | 3 |",
        "| `t/far.ksy` | `none` | 3 | no match | no match | yes | - | - |",
    ] {
        has_line(&out, line);
    }
    let section = "\
## Instances left out

The files that match with instances left out of their data, and how many, or why that
is not told.

| Type | File | Reference | Compiled | Left out |
|---|---|---|---|---:|
| `t/far.ksy` | `whole-left` | whole | whole | 1 |
| `t/far.ksy` | `part-left` | part: 3 | part: 3 | 1 |
| `t/boxes.ksy` | `boxes` | whole | whole | 3 |
| `t/letter.ksy` | `large-left` | part: 1 | part: 1 | 1 |

## Where files that do not match stopped
";
    assert!(out.contains(section), "{out}");
    let why = "asked is read at byte 9, past the end of the file at byte 3";
    assert!(out.contains(why), "{out}");
}

fn left(path: &str, why: Missing) -> LeftOut {
    LeftOut {
        path: path.into(),
        name: "t/far".into(),
        why,
    }
}

#[test]
fn runs_that_do_not_leave_out_the_same_differ() {
    let one = vec![
        left("a/far", Missing::Outside),
        left("b/far", Missing::NoMatch),
    ];
    let told = |left: &[LeftOut]| -> Told { Ok(left.to_vec()) };
    assert_eq!(Left::compare(&[]), Left::NotTold);
    assert_eq!(Left::compare(&[told(&[]), told(&[])]), Left::Same(0));
    assert_eq!(Left::compare(&vec![told(&one); 4]), Left::Same(2));
    assert_eq!(Left::compare(&[told(&one)]), Left::Same(2));
    // Fewer, in another order, at another place, for another reason.
    let turned: Vec<_> = one.iter().rev().cloned().collect();
    let elsewhere = vec![
        left("a/far", Missing::Outside),
        left("c/far", Missing::NoMatch),
    ];
    let otherwise = vec![
        left("a/far", Missing::Outside),
        left("b/far", Missing::Unplaced),
    ];
    for other in [Vec::new(), one[..1].to_vec(), turned, elsewhere, otherwise] {
        assert_eq!(Left::compare(&[told(&one), told(&other)]), Left::Differs);
        let last = [told(&one), told(&one), told(&one), told(&other)];
        assert_eq!(Left::compare(&last), Left::Differs);
    }
    // A run that gave up on what tells says nothing against the others,
    // and when none tells, the first says why.
    let deep = || -> Told { Err("too deep".into()) };
    let known = Left::NotKnown("too deep".into());
    assert_eq!(Left::compare(&[deep(), Err("other".into())]), known);
    assert_eq!(Left::compare(&[deep(), told(&one), deep()]), Left::Same(2));
    assert_eq!(
        Left::compare(&[deep(), told(&one), told(&[])]),
        Left::Differs
    );
    assert_eq!(Left::NotTold.to_string(), "-");
    assert_eq!(Left::Same(12).to_string(), "12");
    assert_eq!(Left::Differs.to_string(), "differs");
    assert_eq!(known.to_string(), "not told: too deep");
}

fn row(reference: Outcome, compiled: Outcome, left_out: Left) -> Row {
    Row {
        kind: "t".into(),
        path: "f".into(),
        size: 4,
        reference,
        compiled,
        data: Data::Same,
        left_out,
        unread: Some(0),
        why: None,
        given: None,
    }
}

#[test]
fn instances_left_out_are_told_apart_and_a_difference_fails() {
    let whole = || Outcome::Whole;
    let part = || Outcome::Part(3);
    let differs = row(whole(), whole(), Left::Differs);
    // The engines say the same of the end, and not of what was left out.
    assert_eq!(differs.agree(), Some(true));
    assert!(!differs.passed());
    assert!(row(whole(), whole(), Left::Same(3)).passed());
    assert!(row(whole(), whole(), Left::Same(0)).passed());
    // What is not told is no failure: the file is read as far as it was.
    let unknown = row(part(), part(), Left::NotKnown("too deep".into()));
    assert!(unknown.passed());
    let rows = [
        unknown,
        row(whole(), whole(), Left::Same(0)),
        row(whole(), whole(), Left::Same(0)),
        row(whole(), whole(), Left::Same(3)),
        row(part(), part(), Left::Same(0)),
        row(part(), part(), Left::Same(1)),
        row(part(), part(), Left::Same(40)),
        differs,
        // Not told where the engines do not both say that the file matches.
        row(whole(), Outcome::NoMatch, Left::NotTold),
        row(Outcome::NoMatch, Outcome::NoMatch, Left::NotTold),
    ];
    let report = render(&rows, &[]);
    for line in [
        "| Read whole | 5 | 4 |",
        "| Read in part | 4 | 4 |",
        "- Read whole by both: 2 with no instance left out, 1 with instances left out",
        "- Read in part by both: 1 with no instance left out, 2 with instances left out",
        "- Instances left out: 44 in 3 files; not told in 1 files; the runs differ in 1 files",
        // What differs is a disagreement of its type.
        "| `t` | 10 | 3 | 4 | 1 | 0 | 2 | 0 | - | - |",
        "| `t` | `f` | part: 3 | part: 3 | not told: too deep |",
        "| `t` | `f` | whole | whole | 3 |",
        "| `t` | `f` | part: 3 | part: 3 | 1 |",
        "| `t` | `f` | part: 3 | part: 3 | 40 |",
        "| `t` | `f` | whole | whole | differs |",
    ] {
        has_line(&report, line);
    }
    // A file with none is not in the table of those that have some.
    let listed = |line: &&str| line.starts_with("| `t` | `f` | ") && line.split('|').count() == 7;
    assert_eq!(report.lines().filter(listed).count(), 5, "{report}");
}
