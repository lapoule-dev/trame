//! A line of the manifest may name a part of a file: what such a line may
//! say, and how the parts of one file are fetched. Nothing comes from the
//! network: the files and the repository they come from are made by the
//! tests, and what `git` was asked is read in the trace that it keeps.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_cli::corpus::manifest::{Entry, HEADER, Part, parse};
use trame_cli::corpus::store;
use trame_core::hash::Hash;
use trame_testing::directory::Directory;

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";

/// A line that says of these bytes that they are at this path.
fn line(kind: &str, path: &str, bytes: &[u8]) -> String {
    let (size, hash) = (bytes.len(), Hash::of(bytes));
    format!("{kind}\thttps://example.org/captures\t{COMMIT}\t{path}\tunstated\t{size}\t{hash}")
}

/// What a manifest of these lines is.
fn manifest(lines: &[String]) -> Result<Vec<Entry>, (usize, String)> {
    let text = format!("{HEADER}\n{}\n", lines.join("\n"));
    parse(text.as_bytes()).map_err(|error| (error.line, error.why))
}

/// Why the path of the second line of a manifest is refused: the first line
/// is a good one.
fn refused(path: &str, bytes: &[u8]) -> String {
    let lines = [line("t", "good", b"good"), line("t", path, bytes)];
    let (at, why) = manifest(&lines).expect_err(path);
    assert_eq!(at, 3, "{path:?}: {why}");
    why
}

#[test]
fn a_line_may_name_a_part_of_a_file() {
    let lines = [
        line("network/packet", "tests/some.pcap#1234+56", &[7; 56]),
        line("network/packet", "tests/some.pcap", b"the whole capture"),
        line("network/packet", "tests/other.pcap#0+3", b"abc"),
    ];
    let entries = manifest(&lines).unwrap();
    assert_eq!(entries.len(), 3);
    // The path is kept as it is written: it names the line.
    assert_eq!(entries[0].path, "tests/some.pcap#1234+56");
    assert_eq!((entries[0].size, entries[0].hash), (56, Hash::of(&[7; 56])));
    let part = |offset, count| Some(Part { offset, count });
    assert_eq!(entries[0].within(), Ok(("tests/some.pcap", part(1234, 56))));
    assert_eq!(entries[1].within(), Ok(("tests/some.pcap", None)));
    assert_eq!(entries[2].within(), Ok(("tests/other.pcap", part(0, 3))));
}

#[test]
fn a_number_sign_starts_a_part_or_is_an_error_with_its_line() {
    // Each would be the name of a file, were it read as it comes.
    let not_parts = [
        "a#",
        "a#1",
        "a#1+",
        "a#+2",
        "a#+",
        "a#b",
        "a#1+2x",
        "a#1+2+3",
        "a#1+2 ",
        "a# 1+2",
        "a#-1+2",
        "a#+1+2",
        "a#1++2",
        "a#0x1+2",
        "a#1.0+2",
        "a#1+2#",
        "a#b#1+2",
        "a#1+2#3+2",
        "a#1+2/b",
        "a#b/c",
        "a#١+2",
    ];
    for path in not_parts {
        let why = refused(path, b"ab");
        assert!(why.contains("not a part of a file"), "{path:?}: {why}");
        assert!(why.contains(&format!("{path:?}")), "{path:?}: {why}");
    }
    // A part is a part of a file that the repository may hold.
    for path in ["#1+2", "a/#1+2", "../a#1+2", "/a#1+2", "a/./b#1+2"] {
        let why = refused(path, b"ab");
        assert!(
            why.contains("not a path in a repository"),
            "{path:?}: {why}"
        );
    }
}

#[test]
fn numbers_of_a_part_that_overflow_are_errors() {
    // The largest that are numbers, and what comes after them.
    let (most, past) = ("18446744073709551615", "18446744073709551616");
    let one = [line("t", &format!("a#{}+1", u64::MAX - 1), b"a")];
    assert_eq!(manifest(&one).unwrap().len(), 1);
    let none = [line("t", &format!("a#{most}+0"), b"")];
    assert_eq!(manifest(&none).unwrap().len(), 1);

    for path in [format!("a#{past}+1"), format!("a#0+{past}")] {
        let why = refused(&path, b"a");
        assert!(why.contains("not a part of a file"), "{path:?}: {why}");
    }
    // Each is a number, and where the part ends is not.
    let why = refused(&format!("a#{most}+1"), b"a");
    assert!(why.contains("ends past any size"), "{why}");
    let why = refused(&format!("a#2+{most}"), b"a");
    assert!(why.contains("ends past any size"), "{why}");
}

#[test]
fn the_size_of_a_line_is_that_of_its_part() {
    let why = refused("a#10+5", b"six by");
    assert_eq!(why, "the part has 5 bytes, and the size says 6");
    let why = refused("a#10+7", b"six by");
    assert_eq!(why, "the part has 7 bytes, and the size says 6");
}

#[test]
fn lines_take_different_parts_of_one_file_and_the_same_part_once() {
    let (one, two) = (line("t", "a#0+3", b"abc"), line("t", "a#3+3", b"def"));
    assert_eq!(manifest(&[one.clone(), two.clone()]).unwrap().len(), 2);
    // The same part for another type, as the same file may be.
    let other = line("u", "a#0+3", b"abc");
    assert_eq!(manifest(&[one.clone(), other]).unwrap().len(), 2);

    // The error that the same file twice is.
    let whole = line("t", "a", b"abcdef");
    let (at, of_a_file) = manifest(&[whole.clone(), two.clone(), whole]).unwrap_err();
    assert_eq!(at, 4);
    let twice = manifest(&[one.clone(), two, one]).unwrap_err();
    assert_eq!(twice, (4, of_a_file));
}

#[test]
fn the_manifests_of_the_repository_are_read() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let mut read = 0;
    for file in fs::read_dir(corpus).unwrap() {
        let file = file.unwrap().path();
        if file.extension().is_none_or(|extension| extension != "tsv") {
            continue;
        }
        let entries = parse(&fs::read(&file).unwrap());
        let entries = entries.unwrap_or_else(|error| panic!("{}: {error}", file.display()));
        for entry in &entries {
            // A path with no `#` is a whole file, as it was.
            let (path, part) = entry.within().unwrap();
            assert_eq!(part.is_some(), entry.path.contains('#'), "{}", entry.path);
            assert!(entry.path.starts_with(path), "{}", entry.path);
        }
        read += entries.len();
    }
    assert!(read > 0);
}

fn git(repository: &Path, args: &[&str]) -> String {
    let ran = Command::new("git")
        .current_dir(repository)
        .args(["-c", "user.name=test", "-c", "user.email=test@invalid"])
        .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(ran.status.success(), "git {args:?}: {ran:?}");
    String::from_utf8(ran.stdout).unwrap().trim().into()
}

/// A capture of the tests: 200 bytes that are all different.
fn capture(first: u8) -> Vec<u8> {
    (0..200).map(|at| first.wrapping_add(at)).collect()
}

/// A repository with the captures `captures/one` and `captures/two` in a
/// commit, a store, and a manifest that a test writes.
struct Fixture {
    directory: Directory,
    commit: String,
    one: Vec<u8>,
    two: Vec<u8>,
}

/// A line of the manifest of a fixture: the path as it is written, and the
/// bytes that it is said to be.
type Named = (String, Vec<u8>);

/// This part of a capture, said as it is.
fn part(file: &str, content: &[u8], offset: usize, count: usize) -> Named {
    let bytes = content[offset..offset + count].to_vec();
    (format!("captures/{file}#{offset}+{count}"), bytes)
}

struct Run {
    code: Option<i32>,
    out: String,
    err: String,
}

impl Fixture {
    fn new() -> Fixture {
        let directory = Directory::of("");
        let repository = directory.join("repository");
        let (one, two) = (capture(0), capture(50));
        fs::create_dir_all(repository.join("captures")).unwrap();
        git(&repository, &["init", "--quiet"]);
        fs::write(repository.join("captures/one"), &one).unwrap();
        fs::write(repository.join("captures/two"), &two).unwrap();
        git(&repository, &["add", "captures"]);
        git(&repository, &["commit", "--quiet", "-m", "captures"]);
        let commit = git(&repository, &["rev-parse", "HEAD"]);
        Fixture {
            directory,
            commit,
            one,
            two,
        }
    }

    fn store(&self) -> PathBuf {
        self.directory.join("store")
    }

    fn text(&self, lines: &[Named]) -> String {
        let mut text = format!("{HEADER}\n");
        for (path, bytes) in lines {
            text += &format!(
                "network/packet\t{}\t{}\t{path}\tunstated\t{}\t{}\n",
                self.directory.join("repository").display(),
                self.commit,
                bytes.len(),
                Hash::of(bytes),
            );
        }
        text
    }

    fn write(&self, lines: &[Named]) {
        fs::write(self.directory.join("manifest.tsv"), self.text(lines)).unwrap();
    }

    fn place(&self, bytes: &[u8]) -> PathBuf {
        let name = Hash::of(bytes).to_string();
        self.store().join("network/packet").join(name)
    }

    /// `trame corpus fetch` or `check`, with a new trace of what `git` is
    /// asked.
    fn corpus(&self, command: &str) -> Run {
        let trace = self.directory.join("trace");
        let _ = fs::remove_file(&trace);
        let output = Command::new(env!("CARGO_BIN_EXE_trame"))
            .args(["corpus", command])
            .arg(self.directory.join("manifest.tsv"))
            .arg(self.store())
            .env("GIT_TRACE", &trace)
            .output()
            .unwrap();
        Run {
            code: output.status.code(),
            out: String::from_utf8(output.stdout).unwrap(),
            err: String::from_utf8(output.stderr).unwrap(),
        }
    }

    /// What the last command asked of `git`, one command a line.
    fn asked(&self) -> Vec<String> {
        let trace = fs::read_to_string(self.directory.join("trace")).unwrap_or_default();
        let asked = trace.lines().filter_map(|line| {
            let (_, asked) = line.split_once("trace: built-in: git ")?;
            Some(asked.to_string())
        });
        asked.collect()
    }

    /// How many times the last command read the content of a capture.
    fn readings(&self, file: &str) -> usize {
        let reading = format!("cat-file blob {}:captures/{file}", self.commit);
        let all = self.asked();
        all.iter().filter(|asked| **asked == reading).count()
    }

    /// How many times it looked at a capture at all, its size included.
    fn looks(&self, file: &str) -> usize {
        let of = format!("{}:captures/{file}", self.commit);
        let all = self.asked();
        all.iter().filter(|asked| asked.ends_with(&of)).count()
    }
}

fn fetched(bytes: &[u8]) -> String {
    format!("fetched network/packet/{}\n", Hash::of(bytes))
}

#[test]
fn the_parts_of_one_file_are_fetched_with_one_reading_of_it() {
    let fixture = Fixture::new();
    // Not one after the other: a line of another file is between them.
    let lines = [
        part("one", &fixture.one, 10, 20),
        part("two", &fixture.two, 0, 5),
        part("one", &fixture.one, 150, 50),
        part("one", &fixture.one, 15, 20),
    ];
    fixture.write(&lines);
    let ran = fixture.corpus("fetch");
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    // Each line in its turn.
    let told: String = lines.iter().map(|(_, bytes)| fetched(bytes)).collect();
    assert_eq!(ran.out, told + "4 of 4 files right\n");
    // The store holds the part, not the file.
    for (path, bytes) in &lines {
        assert_eq!(fs::read(fixture.place(bytes)).unwrap(), *bytes, "{path}");
    }
    assert_eq!(fixture.one[150..], lines[2].1[..]);
    assert_eq!((fixture.readings("one"), fixture.readings("two")), (1, 1));
    // Nor is its size asked for each line.
    assert_eq!((fixture.looks("one"), fixture.looks("two")), (2, 2));

    let checked = fixture.corpus("check");
    assert_eq!(
        (checked.code, &*checked.out),
        (Some(0), "4 of 4 files right\n")
    );
    assert_eq!(fixture.asked(), [""; 0]);
}

#[test]
fn what_the_store_holds_of_a_file_is_not_fetched_again() {
    let fixture = Fixture::new();
    let lines = [
        part("one", &fixture.one, 0, 8),
        part("one", &fixture.one, 8, 8),
        part("one", &fixture.one, 16, 8),
    ];
    fixture.write(&lines);
    assert_eq!(fixture.corpus("fetch").code, Some(0));

    // All there: nothing is asked of the source.
    let again = fixture.corpus("fetch");
    assert_eq!((again.code, &*again.out), (Some(0), "3 of 3 files right\n"));
    assert_eq!(fixture.asked(), [""; 0]);

    // One wrong and one gone: they are fetched, and the third is left.
    fs::write(fixture.place(&lines[0].1), b"wrong").unwrap();
    fs::remove_file(fixture.place(&lines[2].1)).unwrap();
    let differs = fixture.corpus("check");
    assert_eq!(differs.code, Some(1));
    let line = |what: &str, (path, bytes): &Named| {
        format!("{what} network/packet/{} ({path} of ", Hash::of(bytes))
    };
    let told: Vec<&str> = differs.out.lines().collect();
    assert_eq!(told.len(), 3, "{}", differs.out);
    assert!(
        told[0].starts_with(&line("differs", &lines[0])),
        "{}",
        told[0]
    );
    assert!(
        told[1].starts_with(&line("missing", &lines[2])),
        "{}",
        told[1]
    );
    assert_eq!(told[2], "1 of 3 files right");

    let ran = fixture.corpus("fetch");
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    let told = fetched(&lines[0].1) + &fetched(&lines[2].1);
    assert_eq!(ran.out, told + "3 of 3 files right\n");
    assert_eq!(fixture.readings("one"), 1);
    for (path, bytes) in &lines {
        assert_eq!(fs::read(fixture.place(bytes)).unwrap(), *bytes, "{path}");
    }
}

#[test]
fn a_part_past_the_end_of_its_file_is_an_error_and_not_a_short_part() {
    let fixture = Fixture::new();
    let said = |offset: usize, count: usize| -> Named {
        let path = format!("captures/one#{offset}+{count}");
        (path, vec![b'x'; count])
    };
    let lines = [
        // It starts in the file and ends after it; it starts at the end; it
        // starts after the end; it ends where no file does.
        said(198, 5),
        said(200, 1),
        said(4000, 2),
        (format!("captures/one#{}+0", u64::MAX), Vec::new()),
        // Up to the last byte, and no further.
        part("one", &fixture.one, 197, 3),
    ];
    fixture.write(&lines);
    let ran = fixture.corpus("fetch");
    assert_eq!(ran.code, Some(1), "{}", ran.err);
    assert_eq!(ran.out, fetched(&lines[4].1) + "1 of 5 files right\n");
    let told: Vec<&str> = ran.err.lines().collect();
    assert_eq!(told.len(), 4, "{}", ran.err);
    let parts = ["198+5", "200+1", "4000+2", "18446744073709551615+0"];
    for ((line, part), (path, _)) in told.iter().zip(parts).zip(&lines) {
        let why = format!(
            "): the part {part} goes past the end of captures/one, of which the source \
             holds 200 bytes"
        );
        assert!(line.ends_with(&why), "{line}");
        assert!(line.contains(&format!("({path} of ")), "{line}");
    }
    // What is in the file of a part that ends after it is not kept.
    let kept = fs::read_dir(fixture.store().join("network/packet")).unwrap();
    assert_eq!(kept.count(), 1);
    assert_eq!(
        fs::read(fixture.place(&lines[4].1)).unwrap(),
        [197, 198, 199]
    );
    assert_eq!(fixture.readings("one"), 1);
}

#[test]
fn a_file_that_holds_no_part_asked_of_it_is_not_read() {
    let fixture = Fixture::new();
    let lines = [
        ("captures/one#190+11".to_string(), vec![0; 11]),
        ("captures/one#201+0".to_string(), Vec::new()),
    ];
    fixture.write(&lines);
    let ran = fixture.corpus("fetch");
    assert_eq!((ran.code, &*ran.out), (Some(1), "0 of 2 files right\n"));
    assert_eq!(
        ran.err.matches("goes past the end").count(),
        2,
        "{}",
        ran.err
    );
    // Its size was asked, once, and not its content.
    assert_eq!((fixture.looks("one"), fixture.readings("one")), (1, 0));
    assert!(!fixture.store().join("network").exists());
}

#[test]
fn a_part_with_other_bytes_than_the_manifest_says_is_not_kept() {
    let fixture = Fixture::new();
    let lines = [
        part("one", &fixture.one, 0, 4),
        ("captures/one#4+4".to_string(), b"none".to_vec()),
        part("one", &fixture.one, 8, 4),
    ];
    fixture.write(&lines);
    let ran = fixture.corpus("fetch");
    assert_eq!(ran.code, Some(1), "{}", ran.err);
    let told = fetched(&lines[0].1) + &fetched(&lines[2].1);
    assert_eq!(ran.out, told + "2 of 3 files right\n");
    let held = format!(
        "(captures/one#4+4 of {}): the source holds the content {}, the manifest says {}\n",
        fixture.directory.join("repository").display(),
        Hash::of(&fixture.one[4..8]),
        Hash::of(b"none"),
    );
    assert!(ran.err.ends_with(&held), "{}", ran.err);
    assert_eq!(ran.err.lines().count(), 1, "{}", ran.err);
    assert!(!fixture.place(b"none").exists());
    assert!(!fixture.place(&fixture.one[4..8]).exists());
}

#[test]
fn a_file_that_the_source_has_not_fails_each_line_that_takes_of_it() {
    let fixture = Fixture::new();
    let lines = [
        ("captures/none#0+2".to_string(), b"no".to_vec()),
        part("two", &fixture.two, 3, 3),
        ("captures/none#2+2".to_string(), b"ne".to_vec()),
    ];
    fixture.write(&lines);
    let ran = fixture.corpus("fetch");
    assert_eq!(ran.code, Some(1), "{}", ran.err);
    assert_eq!(ran.out, fetched(&lines[1].1) + "1 of 3 files right\n");
    let told: Vec<&str> = ran.err.lines().collect();
    assert_eq!(told.len(), 2, "{}", ran.err);
    assert!(told[0].contains("(captures/none#0+2 of "), "{}", ran.err);
    assert!(told[1].contains("(captures/none#2+2 of "), "{}", ran.err);
    // The same of both, which `git` said once.
    let why = |line: &str| line.split_once("): git: ").unwrap().1.to_string();
    assert_eq!(why(told[0]), why(told[1]));
    assert_eq!(fixture.looks("none"), 1);
}

#[test]
fn a_whole_file_and_parts_of_it_are_one_reading() {
    let fixture = Fixture::new();
    let lines = [
        part("one", &fixture.one, 100, 100),
        ("captures/one".to_string(), fixture.one.clone()),
        // A whole file of another size than the manifest says.
        ("captures/two".to_string(), fixture.two[..199].to_vec()),
        part("two", &fixture.two, 0, 1),
    ];
    fixture.write(&lines);
    let ran = fixture.corpus("fetch");
    assert_eq!(ran.code, Some(1), "{}", ran.err);
    let told = fetched(&lines[0].1) + &fetched(&lines[1].1) + &fetched(&lines[3].1);
    assert_eq!(ran.out, told + "3 of 4 files right\n");
    let why = "): the source holds 200 bytes, the manifest says 199\n";
    assert!(ran.err.ends_with(why), "{}", ran.err);
    assert_eq!(fs::read(fixture.place(&fixture.one)).unwrap(), fixture.one);
    assert_eq!(fs::read(fixture.place(&lines[0].1)).unwrap(), lines[0].1);
    assert_eq!((fixture.readings("one"), fixture.readings("two")), (1, 1));
}

#[test]
fn an_entry_that_no_manifest_holds_is_an_error_of_the_fetch() {
    let fixture = Fixture::new();
    let good = part("one", &fixture.one, 0, 4);
    let text = fixture.text(std::slice::from_ref(&good));
    let good = parse(text.as_bytes()).unwrap().remove(0);
    // Made by hand: a path that is no part, a part of another size.
    let no_part = Entry {
        path: "captures/one#4".into(),
        ..good.clone()
    };
    let other_size = Entry {
        path: "captures/one#4+5".into(),
        ..good.clone()
    };
    let entries = [no_part, good.clone(), other_size];
    let store = fixture.store();
    let all: Vec<_> = store::fetch(&store, &entries).collect();
    let told = |at: usize| all[at].as_ref().unwrap_err().to_string();
    assert!(told(0).contains("not a part of a file"), "{}", told(0));
    assert!(matches!(all[1], Ok(true)), "{:?}", all[1]);
    assert_eq!(told(2), "the part has 5 bytes, and the size says 4");
    assert_eq!(fs::read(store::place(&store, &good)).unwrap(), [0, 1, 2, 3]);
}
