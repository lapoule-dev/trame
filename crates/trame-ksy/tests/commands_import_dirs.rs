//! The option of the commands of this crate that says where an import
//! that starts with `/` is looked for: `-I <directory>`, once for each.
//! Every description here is written for this file.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const IMPORT: &str = env!("CARGO_BIN_EXE_ksy-import");
const SCAN: &str = env!("CARGO_BIN_EXE_ksy-scan");
const STORE: &str = env!("CARGO_BIN_EXE_ksy-store");
const DEPS: &str = env!("CARGO_BIN_EXE_ksy-deps");
const LOWER: &str = env!("CARGO_BIN_EXE_ksy-lower");

/// The commands with their names: first the three that read a description
/// with what it imports, then the two that read each description alone.
const COMMANDS: [(&str, &str); 5] = [
    ("ksy-store", STORE),
    ("ksy-deps", DEPS),
    ("ksy-lower", LOWER),
    ("ksy-import", IMPORT),
    ("ksy-scan", SCAN),
];

/// Imports a description that its own directory does not have.
const MAIN: &str = "\
meta:
  id: main
  imports:
    - /common/shared
seq:
  - id: a
    type: shared
";

/// One type with one field.
const SMALL: &str = "\
meta:
  id: shared
seq:
  - id: a
    type: u1
";

/// Two types and three fields.
const LARGE: &str = "\
meta:
  id: shared
seq:
  - id: a
    type: u1
  - id: b
    type: inner
types:
  inner:
    seq:
      - id: c
        type: u1
";

/// A directory of its own for a test, with these files.
fn directory(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trame-ksy-dirs-{}-{test}", std::process::id()));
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

/// What a command prints when it ends well.
fn printed(command: &str, args: &[&str]) -> String {
    let (code, out, err) = run(command, args);
    assert_eq!((code, err.as_str()), (Some(0), ""), "{args:?}\n{out}");
    out
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// A line of a report that starts this way: what follows on it.
fn line<'a>(report: &'a str, start: &str) -> &'a str {
    let found = report.lines().find_map(|line| line.strip_prefix(start));
    found.unwrap_or_else(|| panic!("no line starts with {start:?} in\n{report}"))
}

/// `formats` asks for a description that `small` and `large` both have.
fn three(test: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
    let files = [
        ("formats/main.ksy", MAIN),
        ("small/common/shared.ksy", SMALL),
        ("large/common/shared.ksy", LARGE),
    ];
    let dir = directory(test, &files);
    let at = |name: &str| dir.join(name);
    (at("formats"), at("small"), at("large"), dir)
}

#[test]
fn ksy_lower_finds_an_import_in_the_directories_of_the_option() {
    let (formats, small, large, dir) = three("lower");
    let (formats, small, large) = (text(&formats), text(&small), text(&large));
    let row = |args: &[&str]| line(&printed(LOWER, args), "| `main.ksy` | ").to_string();

    // Without the option, as before: the directory read is the only one.
    let alone = printed(LOWER, &[formats, "somewhere"]);
    let expected = "\
# Descriptions lowered to plans

- Source: somewhere
- Descriptions read: 1
- Lowered: 0 (0.0 %)
- Lowered with nothing left unread: 0 (0.0 %)
- Refused: 0
- Not read: 1

## Descriptions

| Description | Rules | Fields | Instances unread | In the way |
|---|---:|---:|---:|---|
| `main.ksy` | | | | not read: import/not found: /common/shared |
";
    assert_eq!(alone, expected);

    // With it: the rules and the fields of what was found.
    let found = printed(LOWER, &["-I", small, formats, "somewhere"]);
    let expected = "\
# Descriptions lowered to plans

- Source: somewhere
- Descriptions read: 1
- Lowered: 1 (100.0 %)
- Lowered with nothing left unread: 1 (100.0 %)
- Refused: 0
- Not read: 0

## Descriptions

| Description | Rules | Fields | Instances unread | In the way |
|---|---:|---:|---:|---|
| `main.ksy` | 2 | 2 | 0 | |
";
    assert_eq!(found, expected);
    // The option before, between or after the other arguments.
    assert_eq!(printed(LOWER, &[formats, "-I", small, "somewhere"]), found);
    assert_eq!(printed(LOWER, &[formats, "somewhere", "-I", small]), found);

    // The first directory given that has it.
    assert_eq!(row(&["-I", large, formats]), "3 | 4 | 0 | |");
    assert_eq!(row(&["-I", small, "-I", large, formats]), "2 | 2 | 0 | |");
    assert_eq!(row(&["-I", large, "-I", small, formats]), "3 | 4 | 0 | |");
    assert_eq!(row(&["-I", large, formats, "-I", small]), "3 | 4 | 0 | |");
    // One that does not have it is passed over.
    assert_eq!(row(&["-I", formats, "-I", large, formats]), "3 | 4 | 0 | |");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ksy_store_finds_an_import_in_the_directories_of_the_option() {
    let (formats, small, large, dir) = three("store");
    let (formats, small, large) = (text(&formats), text(&small), text(&large));

    // Without the option, as before: it fails, with the import it lacks.
    let (code, alone, err) = run(STORE, &[formats, "somewhere"]);
    assert_eq!((code, err.as_str()), (Some(1), ""));
    assert_eq!(line(&alone, "- Not read: "), "1");
    let why = "| `main.ksy` | not read: import/not found: /common/shared |\n";
    assert!(alone.ends_with(why), "{alone}");

    let found = printed(STORE, &["-I", small, formats, "somewhere"]);
    let expected = "\
# Descriptions stored and read back

- Source: somewhere
- Descriptions: 1
- Stored and read back the same, hashes included: 1
- Not the same: 0
- Not read: 0
- Bytes stored: 303
- Types hashed: 2
- Distinct hashes: 2

A description is stored with those it imports, so their bytes and their
types are counted once for each description that imports them.
";
    assert_eq!(found, expected);
    assert_eq!(printed(STORE, &[formats, "-I", small, "somewhere"]), found);
    assert_eq!(printed(STORE, &[formats, "somewhere", "-I", small]), found);

    // The first directory given that has it: more types when it is `large`.
    let types = |args: &[&str]| line(&printed(STORE, args), "- Types hashed: ").to_string();
    assert_eq!(types(&["-I", large, formats]), "3");
    assert_eq!(types(&["-I", small, "-I", large, formats]), "2");
    assert_eq!(types(&["-I", large, "-I", small, formats]), "3");
    assert_eq!(types(&["-I", large, formats, "-I", small]), "3");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn ksy_deps_finds_an_import_in_the_directories_of_the_option() {
    let (formats, small, large, dir) = three("deps");
    let (formats, small, large) = (text(&formats), text(&small), text(&large));

    // Without the option, as before: it fails, with the import it lacks.
    let (code, alone, err) = run(DEPS, &[formats, "somewhere"]);
    assert_eq!((code, err.as_str()), (Some(1), ""));
    assert_eq!(line(&alone, "- Read: "), "0");
    let why = "| `main.ksy` | import/not found: /common/shared |\n";
    assert!(alone.ends_with(why), "{alone}");

    let found = printed(DEPS, &["-I", small, formats, "somewhere"]);
    assert_eq!(line(&found, "- Source: "), "somewhere");
    assert_eq!(line(&found, "- Descriptions: "), "1");
    assert_eq!(line(&found, "- Read: "), "1");
    assert_eq!(line(&found, "- Names that name nothing: "), "0");
    assert!(!found.contains("## Not read"), "{found}");
    assert_eq!(printed(DEPS, &[formats, "-I", small, "somewhere"]), found);
    assert_eq!(printed(DEPS, &[formats, "somewhere", "-I", small]), found);

    // The first directory given that has it: one type more when it is
    // `large`.
    let looked_at = |args: &[&str]| {
        let report = printed(DEPS, args);
        line(&report, "description imports, ").to_string()
    };
    let (two, three) = (
        "2 types were looked at. A type can be read alone",
        "3 types",
    );
    assert_eq!(looked_at(&["-I", small, formats]), two);
    assert!(looked_at(&["-I", large, formats]).starts_with(three));
    assert_eq!(looked_at(&["-I", small, "-I", large, formats]), two);
    assert!(looked_at(&["-I", large, "-I", small, formats]).starts_with(three));
    assert!(looked_at(&["-I", large, formats, "-I", small]).starts_with(three));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_directories_of_the_option_come_before_the_one_that_is_read() {
    let files = [
        ("formats/main.ksy", MAIN),
        ("formats/common/shared.ksy", SMALL),
        ("large/common/shared.ksy", LARGE),
        ("empty/unrelated.ksy", SMALL),
    ];
    let dir = directory("before", &files);
    let (formats, large, empty) = (dir.join("formats"), dir.join("large"), dir.join("empty"));
    let (formats, large, empty) = (text(&formats), text(&large), text(&empty));
    let row = |args: &[&str]| line(&printed(LOWER, args), "| `main.ksy` | ").to_string();
    // Its own directory has it: that is where it is found without the
    // option, and with one that does not have it.
    assert_eq!(row(&[formats]), "2 | 2 | 0 | |");
    assert_eq!(row(&["-I", empty, formats]), "2 | 2 | 0 | |");
    // A directory of the option that has it comes first, wherever it is
    // written.
    assert_eq!(row(&["-I", large, formats]), "3 | 4 | 0 | |");
    assert_eq!(row(&[formats, "-I", large]), "3 | 4 | 0 | |");
    let types = |args: &[&str]| line(&printed(STORE, args), "- Types hashed: ").to_string();
    // `main` with `shared`, and `shared` alone.
    assert_eq!(types(&[formats]), "3");
    assert_eq!(types(&[formats, "-I", large]), "4");

    // The descriptions of the option's directories are not in the report.
    let report = printed(LOWER, &["-I", large, "-I", empty, formats]);
    assert_eq!(line(&report, "- Descriptions read: "), "2");
    assert!(report.contains("| `common/shared.ksy` | 1 | 1 | 0 | |\n"));
    assert!(!report.contains("unrelated"), "{report}");
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_option_changes_nothing_for_a_command_that_reads_each_description_alone() {
    let (formats, small, large, dir) = three("alone");
    let (formats, small, large) = (text(&formats), text(&small), text(&large));
    for command in [IMPORT, SCAN] {
        let alone = printed(command, &[formats, "somewhere"]);
        assert!(alone.contains("- Source: somewhere\n"), "{alone}");
        assert!(alone.contains("- Descriptions read: 1\n"), "{alone}");
        for args in [
            vec!["-I", small, formats, "somewhere"],
            vec![formats, "-I", large, "somewhere", "-I", small],
            vec![formats, "somewhere", "-I", formats],
        ] {
            assert_eq!(printed(command, &args), alone, "{args:?}");
        }
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_option_without_its_directory_is_the_usage_of_every_command() {
    let (formats, small, _, dir) = three("usage");
    let (formats, small) = (text(&formats), text(&small));
    for (name, command) in COMMANDS {
        let usage = format!("usage: {name} [-I <directory>]... <directory> [where it came from]\n");
        for args in [
            vec![formats, "-I"],
            vec!["-I"],
            vec![formats, "somewhere", "-I", small, "-I"],
            // The directory of the option, and none to read.
            vec!["-I", formats],
            vec![],
        ] {
            let (code, out, err) = run(command, &args);
            assert_eq!((code, out.as_str()), (Some(2), ""), "{name} {args:?}");
            assert_eq!(err, usage, "{name} {args:?}");
        }
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_directory_of_the_option_that_cannot_be_listed_fails_every_command() {
    let (formats, small, _, dir) = three("missing");
    let missing = dir.join("missing");
    let file = dir.join("formats/main.ksy");
    let (formats, small) = (text(&formats), text(&small));
    for (name, command) in COMMANDS {
        for not_listed in [text(&missing), text(&file)] {
            for args in [
                vec!["-I", not_listed, formats],
                vec![formats, "-I", small, "-I", not_listed],
            ] {
                let (code, out, err) = run(command, &args);
                assert_eq!((code, out.as_str()), (Some(1), ""), "{name} {args:?}");
                let start = format!("{not_listed}: ");
                assert!(err.starts_with(&start), "{name} {args:?}: {err}");
                assert_eq!(err.lines().count(), 1, "{err}");
            }
        }
        // The directory that is read is still named when it is the one.
        let (code, out, err) = run(command, &["-I", small, text(&missing)]);
        assert_eq!((code, out.as_str()), (Some(1), ""), "{name}");
        assert!(err.starts_with(text(&missing)), "{name}: {err}");
    }
    fs::remove_dir_all(&dir).unwrap();
}
