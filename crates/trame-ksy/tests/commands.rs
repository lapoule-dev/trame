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
