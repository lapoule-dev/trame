//! The battery written to a directory, and the command.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::num::NonZero;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

use trame_bench::battery::families::{self, Family};
use trame_bench::battery::format::{Format, HELD, SEEN};
use trame_bench::battery::none;
use trame_bench::battery::piece::Piece;
use trame_bench::battery::say::{named, to_end};
use trame_bench::battery::table::{Battery, DEVELOPMENT, Entry};
use trame_bench::battery::written::{self, kind, root, store_of};
use trame_cli::corpus::manifest;
use trame_core::model::{self, What};
use trame_core::write::Put;
use trame_score::set::Set;
use trame_testing::tag;

/// An empty directory of a test, removed at the end.
pub struct Scratch(pub PathBuf);

impl Scratch {
    pub fn new() -> Scratch {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("battery-{}-{next}", std::process::id());
        let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        Scratch(directory)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn threads(count: usize) -> NonZero<usize> {
    NonZero::new(count).unwrap()
}

/// Every file under a directory, by its path from there.
pub fn tree(directory: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut left = vec![directory.to_path_buf()];
    while let Some(next) = left.pop() {
        for entry in fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                left.push(path);
                continue;
            }
            let name = path.strip_prefix(directory).unwrap();
            files.insert(name.to_str().unwrap().to_string(), fs::read(&path).unwrap());
        }
    }
    files
}

#[tag(slow)]
#[test]
fn a_format_is_written_the_same_twice_on_any_number_of_threads() {
    let (one, other) = (Scratch::new(), Scratch::new());
    let only = Some("counted_1_141");
    let first = written::write(&one.0, Battery::Development, only, threads(1)).unwrap();
    let second = written::write(&other.0, Battery::Development, only, threads(3)).unwrap();
    assert_eq!(first, second);
    let written = tree(&one.0);
    assert_eq!(written, tree(&other.0));
    // Again in the same place: nothing changes.
    let again = written::write(&one.0, Battery::Development, only, threads(2)).unwrap();
    assert_eq!((again, tree(&one.0)), (first.clone(), written.clone()));
    // What is there: the lists, what is said of the format, and its files
    // in the store, with no file of no format.
    let about = |name: &str| format!("development/counted_1_141/{name}");
    let names = [
        "held.tsv",
        "labels.tsv",
        "notes.txt",
        "seen.tsv",
        "truth.bin",
        "truth.txt",
        "wrong.tsv",
    ];
    for name in names {
        assert!(written.contains_key(&about(name)), "{name}");
    }
    assert!(written.contains_key("development/formats.tsv"));
    assert_eq!(written["development/set-aside.tsv"], b"format\treason\n");
    let stored = written.keys().filter(|path| path.contains("/store/"));
    let wrong: usize = first.formats[0].wrong.values().sum();
    assert_eq!(stored.count(), SEEN + HELD + wrong);
    assert!(!written.keys().any(|path| path.contains("none")));
    assert_eq!((first.formats.len(), first.none), (1, 0));
    assert!(wrong > 0 && wrong <= written::WRONG);
    // Nothing of where it was written is in what was written.
    let place = one.0.to_str().unwrap();
    for (name, bytes) in &written {
        let text = String::from_utf8_lossy(bytes);
        assert!(!text.contains(place), "{name}");
    }
}

#[tag(slow)]
#[test]
fn what_is_written_is_read_as_it_is_by_who_scores_and_who_searches() {
    let scratch = Scratch::new();
    let battery = Battery::Development;
    let name = "checked_1_1b1";
    written::write(&scratch.0, battery, Some(name), threads(2)).unwrap();
    let format = families::format(Family::Checked, 1, 0x1b1).unwrap();
    let files = format.files(SEEN + HELD, threads(2));
    let files: Vec<Vec<u8>> = files.into_iter().map(|file| file.unwrap().bytes).collect();
    let (here, store) = (
        root(&scratch.0, battery).join(name),
        store_of(&scratch.0, battery),
    );
    // The files seen and held, in their order.
    let seen = Set::read(&here.join("seen.tsv"), None, &store).unwrap();
    let held = Set::read(&here.join("held.tsv"), None, &store).unwrap();
    assert_eq!(seen.files, files[..SEEN]);
    assert_eq!(held.files, files[SEEN..]);
    assert_eq!(seen.names[7], "seen/007");
    assert_eq!(held.names[99], "held/099");
    // The sets of 1, 5 and 20 are the first lines.
    let five = Set::read(&here.join("seen.tsv"), Some(5), &store).unwrap();
    assert_eq!(five.files, files[..5]);
    // A line says what the file is, and where it comes from.
    let lines = manifest::parse(&fs::read(here.join("seen.tsv")).unwrap()).unwrap();
    assert_eq!(lines.len(), SEEN);
    assert_eq!(lines[0].kind, kind(name));
    assert_eq!(lines[0].commit, format!("{:040x}", 0x1b1));
    assert_eq!(
        (lines[0].source.as_str(), lines[0].licence.as_str()),
        ("generated", "MIT")
    );
    // The truth is the description of the format, and it refuses every
    // wrong file.
    let truth = model::store::parse(&fs::read(here.join("truth.bin")).unwrap()).unwrap();
    assert_eq!(truth, format.truth);
    let outline = fs::read_to_string(here.join("truth.txt")).unwrap();
    assert_eq!(outline, trame_search::outline(&truth));
    let wrong = Set::read(&here.join("wrong.tsv"), None, &store).unwrap();
    assert!(!wrong.files.is_empty());
    for (file, path) in wrong.files.iter().zip(&wrong.names) {
        assert!(format.refuses(file), "{path}");
        assert!(
            path.starts_with("wrong/") && path.contains("-of-held-"),
            "{path}"
        );
    }
    // The labels: each file by its place and its hash, then its bytes from
    // the first to the last.
    let labels = fs::read_to_string(here.join("labels.tsv")).unwrap();
    let mut places = Vec::new();
    let (mut at, mut size) = (0, 0);
    for line in labels.lines() {
        if let Some(place) = line.strip_prefix("# ") {
            assert_eq!(at, size, "{place}");
            let (place, _) = place.split_once('\t').unwrap();
            size = files[places.len()].len();
            places.push(place.to_string());
            at = 0;
            continue;
        }
        let cells: Vec<&str> = line.split('\t').collect();
        assert_eq!(cells.len(), 5, "{line}");
        assert_eq!(cells[0].parse::<usize>().unwrap(), at, "{line}");
        at = cells[1].parse().unwrap();
    }
    assert_eq!(at, size);
    assert_eq!(places.len(), SEEN + HELD);
    assert_eq!(
        (places[0].as_str(), places[SEEN].as_str()),
        ("seen/000", "held/000")
    );
    // The notes say what the format is and what is known of it.
    let notes = fs::read_to_string(here.join("notes.txt")).unwrap();
    for part in [
        "family: checked\n",
        "level: 1\n",
        "seed: 0x1b1\n",
        "says the checksum of",
    ] {
        assert!(notes.contains(part), "{part}: {notes}");
    }
    assert!(notes.contains(": checksum\n"), "{notes}");
}

#[test]
fn the_files_of_no_format_are_written_with_their_manifests() {
    let scratch = Scratch::new();
    let root = scratch.0.join("battery");
    assert_eq!(
        written::none_files(&root, Battery::Development),
        Ok((none::FILES, none::CONTROL))
    );
    // The control is not among the files of no format.
    assert!(root.join("none/packed.tsv").exists());
    assert!(root.join("control/containers.tsv").exists());
    assert!(!root.join("none/containers.tsv").exists());
    for sort in none::Sort::ALL {
        let manifest = written::none_manifest(&root, sort);
        let set = Set::read(&manifest, None, &root.join("store")).unwrap();
        assert_eq!(set.files, none::files(Battery::Development.seed(), sort));
        assert_eq!(set.names[1], format!("{}/001", sort.name()));
    }
    // Those of the other battery are others.
    let sealed = none::files(Battery::Sealed.seed(), none::Sort::Uniform);
    assert_ne!(
        sealed,
        none::files(Battery::Development.seed(), none::Sort::Uniform)
    );
}

#[test]
fn a_format_with_a_fault_is_set_aside_by_name_and_nothing_of_it_is_written() {
    let scratch = Scratch::new();
    let root = scratch.0.join("battery");
    // Every file is the same: all but the first are faults.
    let mut piece = Piece::of(vec![to_end(named("all", What::Bytes))], |_| {
        Ok(vec![("all".into(), Put::Bytes(b"always".to_vec()))])
    });
    piece.to_end = true;
    let format = Format::of("made_up".into(), (Family::Plain, 1, 9), piece).unwrap();
    let told = written::one(&root, Battery::Development, &format, threads(2));
    let why = told.unwrap_err();
    assert!(
        why.starts_with("299 files are faults; file 1: the same file"),
        "{why}"
    );
    assert!(!root.exists());
    // A format that cannot be drawn is set aside as well, and the others
    // are written.
    let entries = [
        Entry {
            family: Family::Plain,
            level: 9,
            seed: 1,
        },
        DEVELOPMENT[0],
    ];
    let battery = Battery::Development;
    let written = written::write_entries(&scratch.0, battery, &entries, None, threads(2));
    let written = written.unwrap();
    let aside = [(
        "plain_9_1".to_string(),
        "level 9: it is 1, 2 or 3".to_string(),
    )];
    assert_eq!(written.set_aside, aside);
    assert_eq!(written.formats.len(), 1);
    assert_eq!(written.none, none::FILES);
    assert_eq!(written.control, none::CONTROL);
    let aside = fs::read_to_string(scratch.0.join("development/set-aside.tsv")).unwrap();
    assert_eq!(
        aside,
        "format\treason\nplain_9_1\tlevel 9: it is 1, 2 or 3\n"
    );
    assert!(
        written
            .told(battery)
            .contains("Set aside: plain_9_1: level 9")
    );
    let formats = fs::read_to_string(scratch.0.join("development/formats.tsv")).unwrap();
    let lines: Vec<&str> = formats.lines().collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0], written::FORMATS);
    assert!(
        lines[1].starts_with("plain_1_101\tplain\t1\t0x101\twriter\t200\t100\t"),
        "{}",
        lines[1]
    );
    // A format that the battery does not have is an error.
    let none = written::write(&scratch.0, battery, Some("nothing_1_1"), threads(1));
    assert_eq!(
        none.unwrap_err(),
        "nothing_1_1: no such format in the battery"
    );
}

/// What the command says, on its two outputs, and how it ends.
pub fn battery(args: &[&str]) -> (String, String, Option<i32>) {
    let ran = Command::new(env!("CARGO_BIN_EXE_battery"))
        .args(args)
        .output();
    let ran = ran.unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).to_string();
    (text(&ran.stdout), text(&ran.stderr), ran.status.code())
}

/// The same, with what the command reads on its standard input.
pub fn battery_reading(args: &[&str], input: &str) -> (String, String, Option<i32>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_battery"));
    let child = child
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = child.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(input.as_bytes()).unwrap();
    drop(stdin);
    let ran = child.wait_with_output().unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).to_string();
    (text(&ran.stdout), text(&ran.stderr), ran.status.code())
}

#[test]
fn the_command_lists_the_formats_of_the_battery() {
    let (out, error, code) = battery(&["list"]);
    assert_eq!((error.as_str(), code), ("", Some(0)));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 2 + DEVELOPMENT.len());
    assert!(
        lines[2].starts_with("| plain_1_101 | plain | 1 | 0x101 | 0 |"),
        "{}",
        lines[2]
    );
    assert!(!out.contains("sealed"));
    // One format, with its first files.
    let (out, _, code) = battery(&["list", "--only", "sized_1_131", "--files", "7"]);
    assert_eq!(code, Some(0));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines.len(), 3);
    assert!(
        lines[2].starts_with("| sized_1_131 | sized | 1 | 0x131 | 7 |"),
        "{}",
        lines[2]
    );
    assert!(lines[2].contains("| 0 |"), "no fault: {}", lines[2]);
}

#[test]
fn the_command_writes_a_format_the_same_twice() {
    let (one, other) = (Scratch::new(), Scratch::new());
    let write = |out: &Path| battery(&["write", out.to_str().unwrap(), "--only", "plain_1_101"]);
    let (first, error, code) = write(&one.0);
    assert_eq!((error.as_str(), code), ("", Some(0)));
    assert!(first.contains("Formats: 1 written, 0 set aside"), "{first}");
    assert!(
        first.contains("| plain_1_101 | plain | 1 | 0x101 | writer |"),
        "{first}"
    );
    assert_eq!(write(&other.0).0, first);
    assert_eq!(tree(&one.0), tree(&other.0));
    assert!(!first.contains(one.0.to_str().unwrap()));
}

#[test]
fn the_command_refuses_what_it_does_not_know() {
    let refused = |args: &[&str], why: &str| {
        let (out, error, code) = battery(args);
        assert_eq!((out.as_str(), code), ("", Some(2)), "{args:?}");
        assert!(error.contains(why), "{args:?}: {error}");
        assert!(error.contains("usage: battery list"), "{args:?}: {error}");
    };
    refused(&[], "no command");
    refused(&["nothing"], "usage");
    refused(&["write"], "usage");
    refused(&["list", "there"], "usage");
    refused(&["list", "--battery", "other"], "other: no such battery");
    refused(&["list", "--files", "many"], "--files: not a number");
    refused(&["list", "--files"], "--files: a value is missing");
    refused(&["list", "--loud"], "--loud: no such option");
    refused(&["write", "a", "b"], "b: one argument too many");
    let scratch = Scratch::new();
    let out = scratch.0.to_str().unwrap();
    refused(
        &["write", out, "--only", "nothing_1_1"],
        "nothing_1_1: no such format",
    );
}
