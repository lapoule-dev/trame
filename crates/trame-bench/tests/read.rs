//! `corpus read` against a manifest, a store and descriptions the test
//! makes. What needs two engines that differ, which no description gives,
//! is tried on rows made by hand.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use trame_bench::manifest::HEADER;
use trame_bench::read::{DATA_LIMIT, Data, Left, NotRun, Outcome, Row, given, render};
use trame_cli::Failed;
use trame_core::hash::Hash;
use trame_core::plan;

/// A magic, then a byte.
const PAIR: &str = "\
meta:
  id: pair
seq:
  - id: magic
    contents: [0x41]
  - id: n
    type: u1
";

/// The same, with an instance the parser leaves unread: a plan does not say
/// what decodes it.
const FAR: &str = "\
meta:
  id: far
seq:
  - id: n
    type: u1
instances:
  far:
    pos: 0
    size: 1
    process: my_own_cipher([])
";

const REFUSED: &str = "\
meta:
  id: refused
seq:
  - id: a
    size: 1
    process: my_own_cipher([])
  - id: b
    size: 1
    process: my_own_cipher([])
";

/// A structure inside itself: a long file goes deeper than a run does.
const DEEP: &str = "\
meta:
  id: deep
seq:
  - id: more
    type: u1
  - id: inner
    type: deep
    if: more == 1
";

const ALL: &str = "\
meta:
  id: all
seq:
  - id: all
    size-eos: true
";

const BROKEN: &str = "meta:\n  id: broken\nfoo: 1\n";

/// An empty directory of the test.
fn scratch(name: &str) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    directory
}

/// How the store holds a file of the manifest.
#[derive(Clone, Copy)]
enum Held {
    Right,
    Not,
    Changed,
}

struct Fixture {
    manifest: PathBuf,
    store: PathBuf,
    descriptions: PathBuf,
}

/// A manifest of these files, each with its type and its path, the store
/// that holds them, and every description above.
fn fixture(name: &str, files: &[(&str, &str, &[u8], Held)]) -> Fixture {
    let directory = scratch(name);
    let fixture = Fixture {
        manifest: directory.join("manifest.tsv"),
        store: directory.join("store"),
        descriptions: directory.join("descriptions"),
    };
    fs::create_dir_all(fixture.descriptions.join("t")).unwrap();
    for (name, description) in [
        ("pair", PAIR),
        ("far", FAR),
        ("refused", REFUSED),
        ("deep", DEEP),
        ("all", ALL),
        ("broken", BROKEN),
    ] {
        fs::write(
            fixture.descriptions.join(format!("t/{name}.ksy")),
            description,
        )
        .unwrap();
    }
    let mut text = format!("{HEADER}\n");
    let commit = "0".repeat(40);
    for (kind, path, content, held) in files {
        let hash = Hash::of(content);
        let size = content.len();
        text += &format!("{kind}\tnowhere\t{commit}\t{path}\tunstated\t{size}\t{hash}\n");
        let directory = fixture.store.join(kind);
        fs::create_dir_all(&directory).unwrap();
        let place = directory.join(hash.to_string());
        match held {
            Held::Right => fs::write(place, content).unwrap(),
            Held::Changed => fs::write(place, vec![b'?'; size]).unwrap(),
            Held::Not => {}
        }
    }
    fs::write(&fixture.manifest, text).unwrap();
    fixture
}

struct Run {
    code: Option<i32>,
    out: String,
    err: String,
}

fn run(command: &mut Command) -> Run {
    let Output {
        status,
        stdout,
        stderr,
    } = command.output().unwrap();
    Run {
        code: status.code(),
        out: String::from_utf8(stdout).unwrap(),
        err: String::from_utf8(stderr).unwrap(),
    }
}

impl Fixture {
    fn read(&self) -> Run {
        let mut corpus = Command::new(env!("CARGO_BIN_EXE_corpus"));
        corpus.arg("read").arg(&self.manifest);
        run(corpus.arg(&self.store).arg(&self.descriptions))
    }
}

fn has_line(report: &str, line: &str) {
    assert!(
        report.lines().any(|one| one == line),
        "missing {line:?} in:\n{report}"
    );
}

/// Files that both engines read, whatever they say of them.
const READ: [(&str, &str, &[u8], Held); 4] = [
    ("t/pair.ksy", "a/whole", b"A\x01", Held::Right),
    ("t/far.ksy", "a|far", b"\x07\x08", Held::Right),
    ("t/pair.ksy", "a/part", b"A\x01zz", Held::Right),
    ("t/pair.ksy", "a/none", b"B\x01", Held::Right),
];

#[test]
fn every_file_read_by_both_engines_is_a_success_and_a_report() {
    let ran = fixture("read-all", &READ).read();
    assert_eq!((ran.code, &*ran.err), (Some(0), ""), "{}", ran.out);
    let start = "\
# The corpus read by both engines

- Manifest: `manifest.tsv`
- Files named: 4
- Types: 2

Each file is checked by both engines.";
    assert!(ran.out.starts_with(start), "{}", ran.out);
    let end = "\
## Totals

| | Reference | Compiled |
|---|---:|---:|
| Read whole | 1 | 1 |
| Read in part | 2 | 2 |
| Does not match | 1 | 1 |
| Gave up | 0 | 0 |
| Not run: file missing or differing | 0 | 0 |
| Not run: description missing or unreadable | 0 | 0 |
| Not run: description refused | 0 | 0 |
| Not run: not compiled | 0 | 0 |

- Engines agree: 4 of 4 files both ran on
- Read whole by both: 1 with no instance left out, 0 with instances left out
- Read in part by both: 2 with no instance left out, 0 with instances left out
- Instances left out: 0 in 0 files; not told in 0 files; the runs differ in 0 files
- Data: 3 same, 0 differ, 0 not written, 0 over 1 MiB
- Explained whole: 1 of 3 files that match and are at most 1 MiB
- Bytes given to a field, in those files: 5 of 8

## Types

| Type | Files | Whole | In part | No match | Not read | Disagree | Unread | Explained | Bytes given |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `t/pair.ksy` | 3 | 1 | 1 | 1 | 0 | 0 | 0 | 1 | 4 of 6 |
| `t/far.ksy` | 1 | 0 | 1 | 0 | 0 | 0 | 1 | 0 | 1 of 2 |

## Files

| Type | File | Size | Reference | Compiled | Agree | Data | Given |
|---|---|---:|---|---|---|---|---:|
| `t/pair.ksy` | `a/whole` | 2 | whole | whole | yes | same | 2 |
| `t/far.ksy` | `a\\|far` | 2 | part: 1 | part: 1 | yes | same | 1 |
| `t/pair.ksy` | `a/part` | 4 | part: 2 | part: 2 | yes | same | 2 |
| `t/pair.ksy` | `a/none` | 2 | no match | no match | yes | - | - |

## Instances left out

The files that match with instances left out of their data, and how many, or why that
is not told.

| Type | File | Reference | Compiled | Left out |
|---|---|---|---|---:|

## Where files that do not match stopped

The furthest byte the reference engine reached, the field being read there
as a path from the first type, an element of a repeated field by its number,
and why it could not go on.

| Type | File | Where and why |
|---|---|---|
| `t/pair.ksy` | `a/none` | at byte 0, in magic: expected the bytes 41 (\"A\"), found 42 (\"B\") |
";
    assert!(ran.out.ends_with(end), "{}", ran.out);
}

#[test]
fn two_runs_give_the_same_bytes_wherever_the_files_are() {
    let files = [
        READ[0],
        READ[1],
        ("t/broken.ksy", "b", b"x", Held::Right),
        ("t/none.ksy", "n", b"x", Held::Right),
    ];
    let here = fixture("read-here", &files);
    let there = fixture("read-there", &files);
    let first = here.read();
    assert_eq!(first.out, here.read().out);
    assert_eq!(first.out, there.read().out);
    assert!(
        !first.out.contains(env!("CARGO_TARGET_TMPDIR")),
        "{}",
        first.out
    );
}

#[test]
fn a_revision_of_the_descriptions_is_named() {
    let fixture = fixture("read-revision", &READ[..1]);
    fs::create_dir_all(fixture.descriptions.join(".git")).unwrap();
    fs::write(fixture.descriptions.join(".git/HEAD"), "abc123\n").unwrap();
    has_line(&fixture.read().out, "- Revision: `abc123`");
}

#[test]
fn a_file_the_store_does_not_hold_right_is_not_read() {
    let fixture = fixture(
        "read-store",
        &[
            ("t/pair.ksy", "gone", b"A\x01", Held::Not),
            ("t/pair.ksy", "changed", b"A\x02", Held::Changed),
            ("t/pair.ksy", "there", b"A\x03", Held::Right),
        ],
    );
    let ran = fixture.read();
    assert_eq!(ran.code, Some(1), "{}", ran.err);
    for line in [
        "| Read whole | 1 | 1 |",
        "| Not run: file missing or differing | 2 | 2 |",
        "- Engines agree: 1 of 1 files both ran on",
        "| `t/pair.ksy` | 3 | 1 | 0 | 0 | 2 | 0 | 0 | 1 | 2 of 2 |",
        "| `t/pair.ksy` | `gone` | 2 | not run: file missing from the store | \
         not run: file missing from the store | - | - | - |",
        "| `t/pair.ksy` | `changed` | 2 | not run: file differs from the manifest | \
         not run: file differs from the manifest | - | - | - |",
    ] {
        has_line(&ran.out, line);
    }
    let gone = format!(
        "corpus: t/pair.ksy/{} (gone of nowhere): file missing from the store",
        Hash::of(b"A\x01")
    );
    has_line(&ran.err, &gone);
    assert!(ran.err.contains("(changed of nowhere): file differs"));
    assert_eq!(ran.err.lines().count(), 2, "{}", ran.err);
}

#[test]
fn a_type_with_no_parser_says_why_once() {
    let fixture = fixture(
        "read-refused",
        &[
            ("t/refused.ksy", "r1", b"ab", Held::Right),
            ("t/refused.ksy", "r2", b"cd", Held::Right),
            ("t/none.ksy", "n", b"x", Held::Right),
            ("t/broken.ksy", "b", b"x", Held::Right),
        ],
    );
    let ran = fixture.read();
    assert_eq!(ran.code, Some(1), "{}", ran.err);
    let refused = "not run: description refused: process/argument that is an empty list";
    let broken = "not run: description unreadable: t/broken.ksy: line 3: \
                  unknown key/type: foo: not known";
    for line in [
        "| Not run: description missing or unreadable | 2 | 2 |".to_string(),
        "| Not run: description refused | 2 | 2 |".to_string(),
        "- Engines agree: 0 of 0 files both ran on".to_string(),
        "| `t/refused.ksy` | 2 | 0 | 0 | 0 | 2 | 0 | - | - | - |".to_string(),
        format!("| `t/refused.ksy` | `r1` | 2 | {refused} | {refused} | - | - | - |"),
        "| `t/none.ksy` | `n` | 1 | not run: description missing | \
         not run: description missing | - | - | - |"
            .to_string(),
        format!("| `t/broken.ksy` | `b` | 1 | {broken} | {broken} | - | - | - |"),
    ] {
        has_line(&ran.out, &line);
    }
    // Once for each type, however many files it has.
    assert_eq!(ran.err.lines().count(), 3, "{}", ran.err);
    has_line(
        &ran.err,
        "corpus: t/refused.ksy: description refused: process/argument that is an empty list",
    );
}

#[test]
fn an_engine_that_gives_up_has_not_read_the_file() {
    let long = [1; 5000];
    let fixture = fixture(
        "read-deep",
        &[("t/deep.ksy", "long", &long[..], Held::Right)],
    );
    let ran = fixture.read();
    assert_eq!(ran.code, Some(1), "{}", ran.out);
    let why = format!("gave up: {}", plan::Error::TooDeep);
    has_line(&ran.out, "| Gave up | 1 | 1 |");
    has_line(
        &ran.out,
        "| `t/deep.ksy` | 1 | 0 | 0 | 0 | 1 | 0 | 0 | - | - |",
    );
    has_line(
        &ran.out,
        &format!("| `t/deep.ksy` | `long` | 5000 | {why} | {why} | yes | - | - |"),
    );
    assert!(ran.err.contains(&format!("reference {why}")), "{}", ran.err);
}

#[test]
fn data_is_compared_up_to_one_mebibyte() {
    let most = vec![0; DATA_LIMIT as usize];
    let more = vec![0; DATA_LIMIT as usize + 1];
    let fixture = fixture(
        "read-large",
        &[
            ("t/all.ksy", "most", &most[..], Held::Right),
            ("t/all.ksy", "more", &more[..], Held::Right),
        ],
    );
    let ran = fixture.read();
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    has_line(
        &ran.out,
        "| `t/all.ksy` | `most` | 1048576 | whole | whole | yes | same | 1048576 |",
    );
    has_line(
        &ran.out,
        "| `t/all.ksy` | `more` | 1048577 | whole | whole | yes | over 1 MiB | - |",
    );
    has_line(
        &ran.out,
        "- Data: 1 same, 0 differ, 0 not written, 1 over 1 MiB",
    );
}

#[test]
fn nothing_is_run_on_bad_arguments() {
    let fixture = fixture("read-bad", &READ[..1]);
    let no_descriptions = Fixture {
        descriptions: fixture.manifest.clone(),
        ..fixture
    };
    let ran = no_descriptions.read();
    assert_eq!((ran.code, &*ran.out), (Some(2), ""));
    assert!(ran.err.contains("not a directory"), "{}", ran.err);

    fs::write(&no_descriptions.manifest, "rubbish\n").unwrap();
    let ran = no_descriptions.read();
    assert_eq!((ran.code, &*ran.out), (Some(2), ""));
    assert!(ran.err.contains("line 1"), "{}", ran.err);

    let mut short = Command::new(env!("CARGO_BIN_EXE_corpus"));
    let ran = run(short.arg("read").arg(&no_descriptions.manifest));
    assert_eq!(ran.code, Some(2));
    assert!(ran.err.starts_with("usage:"), "{}", ran.err);
}

fn row(reference: Outcome, compiled: Outcome, data: Data) -> Row {
    Row {
        kind: "t".into(),
        path: "f".into(),
        size: 4,
        reference,
        compiled,
        data,
        left_out: Left::NotTold,
        unread: Some(0),
        why: None,
        given: None,
    }
}

#[test]
fn an_answer_is_told_by_the_bytes_read() {
    assert_eq!(Outcome::of(Ok(Some(4)), 4), Outcome::Whole);
    assert_eq!(Outcome::of(Ok(Some(3)), 4), Outcome::Part(3));
    assert_eq!(Outcome::of(Ok(None), 4), Outcome::NoMatch);
    let gave_up = Outcome::GaveUp(plan::Error::TooDeep.to_string());
    assert_eq!(Outcome::of(Err(plan::Error::TooDeep), 4), gave_up);
}

#[test]
fn data_that_is_not_the_same_differs() {
    let one = Ok(Some((1, "{}".to_string())));
    let other = Ok(Some((1, "[]".to_string())));
    let further = Ok(Some((2, "{}".to_string())));
    let failed = Err(Failed::Run(plan::Error::TooDeep));
    assert_eq!(Data::compare(&one, &one), Data::Same);
    for not_one in [&other, &further, &Ok(None), &failed] {
        assert_eq!(Data::compare(&one, not_one), Data::Differs);
    }
    assert_eq!(
        Data::compare(&Ok(None), &Ok(None)),
        Data::NotGiven("no match".into())
    );
    assert_eq!(
        Data::compare(&failed, &failed),
        Data::NotGiven(plan::Error::TooDeep.to_string())
    );
}

#[test]
fn engines_that_differ_are_counted_and_fail() {
    let whole = || Outcome::Whole;
    let not_compiled = Outcome::NotRun(NotRun::NotCompiled("why".into()));
    let rows = [
        row(whole(), Outcome::Part(3), Data::Differs),
        row(Outcome::NoMatch, whole(), Data::Same),
        row(whole(), whole(), Data::Differs),
        row(whole(), not_compiled.clone(), Data::NotAsked),
        row(not_compiled, whole(), Data::NotAsked),
        row(whole(), whole(), Data::NotGiven("why".into())),
    ];
    assert!(rows.iter().all(|row| !row.passed()), "{rows:?}");
    assert!(row(whole(), whole(), Data::Same).passed());

    let report = render(&rows, &[]);
    for line in [
        "- Engines agree: 2 of 4 files both ran on",
        "- Data: 1 same, 2 differ, 1 not written, 0 over 1 MiB",
        "| Not run: not compiled | 1 | 1 |",
        "| `t` | 6 | 1 | 0 | 0 | 2 | 3 | 0 | - | - |",
        "| `t` | `f` | 4 | whole | part: 3 | no | differs | - |",
        "| `t` | `f` | 4 | whole | not run: not compiled: why | - | - | - |",
        "| `t` | `f` | 4 | whole | whole | yes | none: why | - |",
    ] {
        has_line(&report, line);
    }
}

#[test]
fn what_the_fields_cover_and_why_a_file_stopped_are_told() {
    let covered = |given, size| Row {
        size,
        given,
        ..row(Outcome::Whole, Outcome::Whole, Data::Same)
    };
    let stopped = Row {
        why: Some("at byte 2, in a|b: a check does not hold".into()),
        ..row(Outcome::NoMatch, Outcome::NoMatch, Data::NotAsked)
    };
    let rows = [
        covered(Some(4), 4),
        covered(Some(3), 4),
        covered(None, 100),
        stopped,
        Row {
            kind: "u".into(),
            ..covered(Some(7), 7)
        },
    ];
    let report = render(&rows, &[]);
    for line in [
        "- Explained whole: 2 of 3 files that match and are at most 1 MiB",
        "- Bytes given to a field, in those files: 14 of 15",
        "| `t` | 4 | 3 | 0 | 1 | 0 | 0 | 0 | 1 | 7 of 8 |",
        "| `u` | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 7 of 7 |",
        "| `t` | `f` | 4 | whole | whole | yes | same | 3 |",
        "| `t` | `f` | 100 | whole | whole | yes | same | - |",
        "| `t` | `f` | at byte 2, in a\\|b: a check does not hold |",
    ] {
        has_line(&report, line);
    }
}

/// Bytes read twice, bytes read elsewhere and bytes no field has.
const OVERLAPPING: &str = "\
meta:
  id: overlapping
seq:
  - id: inner
    type: pair
  - id: skipped
    size: 0
instances:
  again:
    pos: 1
    size: 2
  last:
    pos: _io.size - 1
    type: u1
types:
  pair:
    seq:
      - id: a
        type: u1
      - id: b
        type: u1
";

/// The bytes a reference run of a description gives to a field.
fn counted(description: &str, input: &[u8]) -> u64 {
    let library = trame_core::model::Library {
        roots: vec![trame_ksy::import::import(description).unwrap()],
        imports: vec![Vec::new()],
    };
    let parser = trame_cli::Parser::new(&library, trame_cli::Engine::Reference).unwrap();
    given(&parser.fields(input).unwrap().unwrap())
}

#[test]
fn a_byte_that_only_a_structure_covers_is_given_to_no_field() {
    let padded = "\
meta:
  id: padded
seq:
  - id: inner
    type: one
    size: 3
types:
  one:
    seq:
      - id: a
        type: u1
";
    assert_eq!(counted(padded, b"abc"), 1);
}

#[test]
fn a_byte_given_to_two_fields_counts_once() {
    let count = |input: &[u8]| counted(OVERLAPPING, input);
    // Bytes 0 and 1 in the structure, 1 and 2 again, and the last.
    assert_eq!(count(b"abcdef"), 4);
    assert_eq!(count(b"abc"), 3);
}

#[test]
fn a_file_read_elsewhere_to_the_last_byte_is_explained_whole() {
    let fixture = fixture(
        "read-given",
        &[("t/overlapping.ksy", "o", b"abcd", Held::Right)],
    );
    fs::write(fixture.descriptions.join("t/overlapping.ksy"), OVERLAPPING).unwrap();
    let ran = fixture.read();
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    has_line(
        &ran.out,
        "| `t/overlapping.ksy` | `o` | 4 | part: 2 | part: 2 | yes | same | 4 |",
    );
    has_line(
        &ran.out,
        "- Explained whole: 1 of 1 files that match and are at most 1 MiB",
    );
}
