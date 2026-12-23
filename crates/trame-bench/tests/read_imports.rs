//! `corpus read` with `-I`: directories where an import that starts with
//! `/` is looked for before the directory of the descriptions, given as the
//! commands of `trame-ksy` and `suite` take them.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_bench::args::given;
use trame_bench::manifest::{self, HEADER};
use trame_core::hash::Hash;
use trame_ksy::load::load;

/// Reads `inner`, which is in no directory until a test writes it, then a
/// byte.
const OUTER: &str = "\
meta:
  id: outer
  imports:
    - /common/inner
seq:
  - id: head
    type: inner
  - id: n
    type: u1
";

/// A description `inner` that reads this one byte.
fn inner(magic: u8) -> String {
    format!("meta:\n  id: inner\nseq:\n  - id: magic\n    contents: [{magic}]\n")
}

/// A manifest of three files of the type `t/outer.ksy`, which start with
/// `A`, `B` and `C`, the store that holds them, the directory of
/// descriptions, and beside it the directories a test fills.
struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Fixture {
        let fixture =
            Fixture(Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("imports-{name}")));
        let _ = fs::remove_dir_all(&fixture.0);
        fixture.write("descriptions/t/outer.ksy", OUTER);
        let mut text = format!("{HEADER}\n");
        let commit = "0".repeat(40);
        for (path, content) in [("a", b"A\x01"), ("b", b"B\x01"), ("c", b"C\x01")] {
            let hash = Hash::of(content);
            text += &format!("t/outer.ksy\tnowhere\t{commit}\t{path}\tunstated\t2\t{hash}\n");
            fixture.write(&format!("store/t/outer.ksy/{hash}"), content);
        }
        fixture.write("manifest.tsv", text);
        fixture
    }

    fn at(&self, path: &str) -> String {
        self.0.join(path).to_str().unwrap().to_string()
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// `read`, with these directories given with `-I` before the others.
    fn read(&self, dirs: &[&str]) -> Run {
        let mut args = Vec::new();
        for dir in dirs {
            args.extend(["-I".to_string(), self.at(dir)]);
        }
        args.extend(self.read_args());
        run(&args)
    }

    /// The arguments of `read` without the option.
    fn read_args(&self) -> [String; 4] {
        let at = |path| self.at(path);
        [
            "read".into(),
            at("manifest.tsv"),
            at("store"),
            at("descriptions"),
        ]
    }
}

struct Run {
    code: Option<i32>,
    out: String,
    err: String,
}

fn run(args: &[String]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_corpus"))
        .args(args)
        .output();
    let output = output.unwrap();
    Run {
        code: output.status.code(),
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
    }
}

/// What the report says of the three files, in their order.
fn answers(report: &str) -> Vec<&str> {
    let rows = report.lines().filter_map(|line| {
        let mut cells = line.split(" | ");
        let file = (cells.next()? == "| `t/outer.ksy`").then(|| cells.next())??;
        ["`a`", "`b`", "`c`"]
            .contains(&file)
            .then(|| cells.nth(1))?
    });
    // Each file is in two tables that start so: the first is the one read.
    rows.take(3).collect()
}

#[test]
fn an_import_is_found_in_a_directory_given_with_the_option() {
    let fixture = Fixture::new("found");
    fixture.write("lib/common/inner.ksy", inner(b'A'));
    // Without the option the description is not read: nothing has `inner`.
    let ran = fixture.read(&[]);
    assert_eq!(ran.code, Some(1), "{}", ran.out);
    let why = "not run: description unreadable: t/outer.ksy: line 0: import/not found: \
               /common/inner";
    assert_eq!(answers(&ran.out), [why; 3], "{}", ran.out);
    // With it, it is read as any other.
    let ran = fixture.read(&["lib"]);
    assert_eq!((ran.code, &*ran.err), (Some(0), ""), "{}", ran.out);
    assert_eq!(answers(&ran.out), ["whole", "no match", "no match"]);
    assert!(
        ran.out
            .contains("- Engines agree: 3 of 3 files both ran on")
    );
    assert!(
        ran.out
            .contains("| `t/outer.ksy` | `a` | 2 | whole | whole | yes | same | 2 |")
    );
    // No place of this machine is in the report.
    assert!(
        !ran.out.contains(env!("CARGO_TARGET_TMPDIR")),
        "{}",
        ran.out
    );
}

#[test]
fn the_directories_of_the_option_come_first_in_the_order_given() {
    let fixture = Fixture::new("order");
    fixture.write("lib/common/inner.ksy", inner(b'A'));
    fixture.write("other/common/inner.ksy", inner(b'B'));
    let whole = |dirs: &[&str]| {
        let ran = fixture.read(dirs);
        assert_eq!(ran.code, Some(0), "{dirs:?}: {}", ran.err);
        let answers = answers(&ran.out);
        let whole = answers.iter().position(|answer| *answer == "whole");
        assert_eq!(
            answers
                .iter()
                .filter(|answer| **answer == "no match")
                .count(),
            2
        );
        ["a", "b", "c"][whole.expect("one file is read whole")]
    };
    assert_eq!(whole(&["lib", "other"]), "a");
    assert_eq!(whole(&["other", "lib"]), "b");
    assert_eq!(whole(&["other"]), "b");
    // The directory of the descriptions is looked in last.
    fixture.write("descriptions/common/inner.ksy", inner(b'C'));
    assert_eq!(whole(&[]), "c");
    assert_eq!(whole(&["lib"]), "a");
    assert_eq!(whole(&["other", "lib"]), "b");
    // A directory that has no such description changes nothing.
    fixture.write("empty/none.ksy", inner(b'A'));
    assert_eq!(whole(&["empty"]), "c");
    assert_eq!(whole(&["empty", "lib"]), "a");
}

#[test]
fn the_option_is_given_anywhere_among_the_arguments() {
    let fixture = Fixture::new("anywhere");
    fixture.write("lib/common/inner.ksy", inner(b'A'));
    let first = fixture.read(&["lib"]);
    assert_eq!(first.code, Some(0), "{}", first.err);
    let option = ["-I".to_string(), fixture.at("lib")];
    for place in 1..=4 {
        let mut args = fixture.read_args().to_vec();
        args.splice(place..place, option.clone());
        let ran = run(&args);
        assert_eq!((ran.code, &ran.out), (Some(0), &first.out), "{args:?}");
    }
    // Text that the model knows is read with no description, and no import.
    let hash = Hash::of(b"one\n");
    fixture.write(&format!("store/text/plain/{hash}"), "one\n");
    let commit = "0".repeat(40);
    let line = format!("text/plain\tnowhere\t{commit}\tone\tunstated\t4\t{hash}\n");
    let manifest = fs::read_to_string(fixture.at("manifest.tsv")).unwrap();
    fixture.write("manifest.tsv", manifest + &line);
    let ran = fixture.read(&["lib"]);
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    assert!(
        ran.out
            .contains("| `text/plain` | `one` | 4 | whole | whole | yes | same | 3 |")
    );
}

#[test]
fn nothing_is_run_when_the_option_is_not_what_the_command_takes() {
    let fixture = Fixture::new("bad");
    fixture.write("lib/common/inner.ksy", inner(b'A'));
    let (manifest, store, lib) = (
        fixture.at("manifest.tsv"),
        fixture.at("store"),
        fixture.at("lib"),
    );
    let nothing = |args: &[&str]| {
        let args: Vec<String> = args.iter().map(|arg| arg.to_string()).collect();
        let ran = run(&args);
        assert_eq!((ran.code, &*ran.out), (Some(2), ""), "{args:?}");
        ran.err
    };
    let read = fixture.read_args();
    let read: Vec<&str> = read.iter().map(String::as_str).collect();
    // No directory after it.
    let usage = nothing(&[&read[..], &["-I"]].concat());
    assert!(usage.starts_with("usage:"), "{usage}");
    assert!(usage.contains("corpus read [-I DIRECTORY]... MANIFEST STORE DESCRIPTIONS"));
    // A directory that cannot be listed: none, and a file.
    for not_listed in [fixture.at("nowhere"), manifest.clone()] {
        let said = nothing(&[&["-I", &lib, "-I", &not_listed], &read[..]].concat());
        assert!(
            said.starts_with(&format!("corpus: {not_listed}: ")),
            "{said}"
        );
        assert_eq!(said.lines().count(), 1, "{said}");
    }
    // The other commands read no description.
    for args in [
        &["list", "-I", &lib, &manifest][..],
        &["-I", &lib, "check", &manifest, &store],
        &["fetch", &manifest, &store, "-I", &lib],
    ] {
        assert!(nothing(args).starts_with("usage:"), "{args:?}");
    }
    // Without it they are what they were.
    let listed = run(&["list".to_string(), manifest]);
    assert_eq!((listed.code, &*listed.out), (Some(0), "t/outer.ksy\t3\n"));
}

#[test]
fn a_fault_in_a_directory_of_the_option_is_told_without_its_place() {
    let fixture = Fixture::new("fault");
    fixture.write("lib/common/inner.ksy", "meta:\n  id: inner\nfoo: 1\n");
    let ran = fixture.read(&["lib"]);
    assert_eq!(ran.code, Some(1), "{}", ran.out);
    let why = "not run: description unreadable: inner.ksy: line 3: unknown key/type: foo: \
               not known";
    assert_eq!(answers(&ran.out), [why; 3], "{}", ran.out);
    assert!(
        !ran.out.contains(env!("CARGO_TARGET_TMPDIR")),
        "{}",
        ran.out
    );
    // Once for the type, as for a fault in its own description.
    assert_eq!(ran.err.lines().count(), 1, "{}", ran.err);
}

#[test]
fn the_arguments_are_split_as_the_other_commands_split_them() {
    let split = |args: &[&str]| {
        let (dirs, others) = given(args.iter().copied())?;
        let dirs: Vec<String> = dirs.iter().map(|dir| dir.display().to_string()).collect();
        Some((dirs.join(" "), others.join(" ")))
    };
    let both = |dirs: &str, others: &str| Some((dirs.to_string(), others.to_string()));
    assert_eq!(split(&[]), both("", ""));
    assert_eq!(split(&["read", "m", "s", "d"]), both("", "read m s d"));
    for args in [
        ["-I", "one", "-I", "two", "read", "m"],
        ["read", "-I", "one", "m", "-I", "two"],
        ["read", "m", "-I", "one", "-I", "two"],
    ] {
        assert_eq!(split(&args), both("one two", "read m"), "{args:?}");
    }
    assert_eq!(
        split(&["-I", "two", "m", "-I", "one"]),
        both("two one", "m")
    );
    // What follows the option is a directory, whatever it looks like.
    assert_eq!(split(&["-I", "-I", "m", "-I", "a:b"]), both("-I a:b", "m"));
    // Another spelling is an argument like another.
    assert_eq!(split(&["-Ione", "m", "-i", "x"]), both("", "-Ione m -i x"));
    for last in [&["-I"][..], &["m", "-I"], &["-I", "one", "-I"]] {
        assert_eq!(split(last), None, "{last:?}");
    }
    // Arguments that are no text are taken as they are.
    let args = [
        OsString::from("-I"),
        OsString::from("one"),
        OsString::from("m"),
    ];
    let (dirs, others) = given(&args).unwrap();
    assert_eq!((dirs, others), (vec![PathBuf::from("one")], vec![&args[2]]));
}

#[test]
fn no_description_of_the_gallery_that_the_corpus_names_needs_the_option() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let gallery = root.join("kaitai/formats");
    if !gallery.join("common").is_dir() {
        eprintln!(
            "skipped: no gallery of Kaitai Struct (git submodule update --init kaitai/formats)"
        );
        return;
    }
    let entries = manifest::parse(&fs::read(root.join("corpus/manifest.tsv")).unwrap()).unwrap();
    let mut kinds: Vec<&str> = entries.iter().map(|entry| entry.kind.as_str()).collect();
    kinds.sort_unstable();
    kinds.dedup();
    let described = kinds.iter().filter(|kind| gallery.join(kind).is_file());
    let mut read = 0;
    for kind in described {
        // With the gallery alone: every import is found there.
        if let Err(error) = load(&gallery.join(kind), &gallery) {
            let construct = &error.error.construct;
            assert!(!construct.starts_with("import/"), "{kind}: {error}");
            assert!(!construct.starts_with("file/"), "{kind}: {error}");
        }
        read += 1;
    }
    // Every type of the manifest that is not text is a description there.
    let text = kinds
        .iter()
        .filter(|kind| kind.starts_with("text/"))
        .count();
    assert_eq!(read + text, kinds.len(), "{kinds:?}");
    assert!(read > 100, "{read}");
}
