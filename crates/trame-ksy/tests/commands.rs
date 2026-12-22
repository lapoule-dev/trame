//! The commands of this crate, run as a user runs them.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// A directory of its own for a test, with these files.
fn directory(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trame-ksy-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for (name, text) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

fn run(command: &str, args: &[&str]) -> (Option<i32>, String, String) {
    let Output {
        status,
        stdout,
        stderr,
    } = Command::new(command).args(args).output().unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (status.code(), text(stdout), text(stderr))
}

const GOOD: &str = "meta:\n  id: good\nseq:\n  - id: a\n    type: u1\n";
const BAD: &str = "meta:\n  id: bad\nseq:\n  - id: a\n    sise: 1\n";

#[test]
fn ksy_import_reports_on_every_description_of_a_directory() {
    let command = env!("CARGO_BIN_EXE_ksy-import");
    let dir = directory("import", &[("b/good.ksy", GOOD), ("a/bad.ksy", BAD)]);
    let (code, out, err) = run(command, &[dir.to_str().unwrap(), "somewhere"]);
    let expected = "\
# Descriptions imported into the model

- Source: somewhere
- Descriptions read: 2
- Imported: 1 (50.0 %)
- Refused: 1

## What was imported

| | Count |
|---|---:|
| Types | 1 |
| Fields read in order | 1 |
| Instances | 0 |
| Parameters | 0 |
| Enums | 0 |
| Values of enums | 0 |

## Refused, by construct

| Construct | Descriptions |
|---|---:|
| `unknown key/attribute: sise` | 1 |

## Refused descriptions

| Description | Line | Construct | Why |
|---|---:|---|---|
| `a/bad.ksy` | 5 | `unknown key/attribute: sise` | not known |
";
    assert_eq!((code, out.as_str(), err.as_str()), (Some(0), expected, ""));

    // A file that is not text is a description that was refused.
    fs::write(dir.join("b/good.ksy"), [0xff, 0xfe]).unwrap();
    let (code, out, _) = run(command, &[dir.to_str().unwrap()]);
    assert_eq!(code, Some(0));
    assert!(
        out.contains("- Imported: 0 (0.0 %)\n- Refused: 2\n"),
        "{out}"
    );
    assert!(
        out.contains("| `b/good.ksy` | 0 | `file/not readable` | "),
        "{out}"
    );
    assert!(!out.contains("Source:"));

    let (code, out, err) = run(command, &[]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.starts_with("usage: ksy-import "), "{err}");
    let missing = dir.join("missing");
    let (code, out, err) = run(command, &[missing.to_str().unwrap()]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(err.starts_with(missing.to_str().unwrap()), "{err}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ksy_scan_counts_the_constructs_of_a_directory() {
    let command = env!("CARGO_BIN_EXE_ksy-scan");
    let dir = directory("scan", &[("good.ksy", GOOD), ("sub/bad.ksy", BAD)]);
    let (code, out, err) = run(command, &[dir.to_str().unwrap(), "somewhere"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert!(out.contains("- Source: somewhere\n"), "{out}");
    assert!(out.contains("- Descriptions read: 2\n"), "{out}");
    assert!(out.contains("| `seq` | 2 | 100.0 % | 2 |"), "{out}");
    assert!(out.contains("`attribute: sise`"), "{out}");

    let (code, out, err) = run(command, &[]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.starts_with("usage: ksy-scan "), "{err}");
    let missing = dir.join("missing");
    let (code, out, err) = run(command, &[missing.to_str().unwrap()]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(err.starts_with(missing.to_str().unwrap()), "{err}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ksy_lower_reports_on_every_description_of_a_directory() {
    let command = env!("CARGO_BIN_EXE_ksy-lower");
    let user = "meta:\n  id: user\n  imports:\n    - /b/good\nseq:\n  - id: a\n    type: good\n";
    let files = [
        ("b/good.ksy", GOOD),
        ("a/bad.ksy", BAD),
        ("a/user.ksy", user),
    ];
    let dir = directory("lower", &files);
    let (code, out, err) = run(command, &[dir.to_str().unwrap(), "somewhere"]);
    let expected = "\
# Descriptions lowered to plans

- Source: somewhere
- Descriptions read: 3
- Lowered: 2 (66.7 %)
- Lowered with nothing left unread: 2 (66.7 %)
- Refused: 0
- Not read: 1

## Descriptions

| Description | Rules | Fields | Instances unread | In the way |
|---|---:|---:|---:|---|
| `a/bad.ksy` | | | | not read: unknown key/attribute: sise: not known |
| `a/user.ksy` | 2 | 2 | 0 | |
| `b/good.ksy` | 1 | 1 | 0 | |
";
    assert_eq!((code, out.as_str(), err.as_str()), (Some(0), expected, ""));

    let (code, out, err) = run(command, &[]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.starts_with("usage: ksy-lower "), "{err}");
    let missing = dir.join("missing");
    let (code, out, err) = run(command, &[missing.to_str().unwrap()]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(err.starts_with(missing.to_str().unwrap()), "{err}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ksy_store_says_whether_every_description_comes_back_the_same() {
    let command = env!("CARGO_BIN_EXE_ksy-store");
    let user = "meta:\n  id: user\n  imports:\n    - /b/good\nseq:\n  - id: a\n    type: good\n";
    let dir = directory("store", &[("b/good.ksy", GOOD), ("a/user.ksy", user)]);
    let (code, out, err) = run(command, &[dir.to_str().unwrap(), "somewhere"]);
    // 130 bytes for the one that stands alone, 270 for the other with it.
    let expected = "\
# Descriptions stored and read back

- Source: somewhere
- Descriptions: 2
- Stored and read back the same, hashes included: 2
- Not the same: 0
- Not read: 0
- Bytes stored: 400
- Types hashed: 3
- Distinct hashes: 2

A description is stored with those it imports, so their bytes and their
types are counted once for each description that imports them.
";
    assert_eq!((code, out.as_str(), err.as_str()), (Some(0), expected, ""));

    // One description that is not read fails the whole.
    fs::write(dir.join("a/bad.ksy"), BAD).unwrap();
    let (code, out, err) = run(command, &[dir.to_str().unwrap()]);
    assert_eq!((code, err.as_str()), (Some(1), ""));
    assert!(out.contains("\n- Descriptions: 3\n"), "{out}");
    assert!(out.contains("\n- Not read: 1\n"), "{out}");
    let row = "\n## Not the same\n\n| Description | Why |\n|---|---|\n\
        | `a/bad.ksy` | not read: unknown key/attribute: sise: not known |\n";
    assert!(out.ends_with(row), "{out}");

    let (code, out, err) = run(command, &[]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.starts_with("usage: ksy-store "), "{err}");
    let missing = dir.join("missing");
    let (code, out, err) = run(command, &[missing.to_str().unwrap()]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(err.starts_with(missing.to_str().unwrap()), "{err}");
    fs::remove_dir_all(&dir).unwrap();
}
