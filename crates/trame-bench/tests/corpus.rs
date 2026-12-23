//! The command against a repository the test makes: nothing comes from the
//! network.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use trame_bench::manifest::HEADER;
use trame_core::hash::Hash;

const ONE: &[u8] = b"one file\n";
const TWO: &[u8] = b"\0another\r\n";

/// An empty directory of the test.
fn scratch(name: &str) -> PathBuf {
    let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    directory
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

/// A repository with two files in a commit that is not the latest, and the
/// manifest that names them there.
struct Fixture {
    manifest: PathBuf,
    store: PathBuf,
    repository: PathBuf,
    commit: String,
}

fn fixture(name: &str) -> Fixture {
    let directory = scratch(name);
    let repository = directory.join("repository");
    fs::create_dir_all(repository.join("files")).unwrap();
    git(&repository, &["init", "--quiet"]);
    fs::write(repository.join("files/one"), ONE).unwrap();
    fs::write(repository.join("files/two"), TWO).unwrap();
    git(&repository, &["add", "files"]);
    git(&repository, &["commit", "--quiet", "-m", "files"]);
    let commit = git(&repository, &["rev-parse", "HEAD"]);
    fs::write(repository.join("files/one"), b"changed since\n").unwrap();
    git(&repository, &["commit", "--quiet", "-am", "change"]);
    let fixture = Fixture {
        manifest: directory.join("manifest.tsv"),
        store: directory.join("store"),
        repository,
        commit,
    };
    fixture.write(&[("files/one", ONE), ("files/two", TWO)]);
    fixture
}

impl Fixture {
    fn write(&self, files: &[(&str, &[u8])]) {
        let mut text = format!("{HEADER}\n");
        for (path, content) in files {
            text += &format!(
                "text/test\t{}\t{}\t{path}\tunstated\t{}\t{}\n",
                self.repository.display(),
                self.commit,
                content.len(),
                Hash::of(content),
            );
        }
        fs::write(&self.manifest, text).unwrap();
    }

    fn place(&self, content: &[u8]) -> PathBuf {
        self.store
            .join("text/test")
            .join(Hash::of(content).to_string())
    }

    fn corpus(&self, command: &str) -> Run {
        let mut corpus = Command::new(env!("CARGO_BIN_EXE_corpus"));
        corpus.arg(command).arg(&self.manifest);
        if command != "list" {
            corpus.arg(&self.store);
        }
        run(&mut corpus)
    }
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

#[test]
fn fetch_copies_the_files_of_the_named_commit_once() {
    let fixture = fixture("fetch");
    let first = fixture.corpus("fetch");
    assert_eq!(first.code, Some(0), "{}", first.err);
    assert_eq!(first.out.matches("fetched text/test/").count(), 2);
    assert_eq!(fs::read(fixture.place(ONE)).unwrap(), ONE);
    assert_eq!(fs::read(fixture.place(TWO)).unwrap(), TWO);

    // What is there and right is not fetched again, source or no source.
    fs::remove_dir_all(&fixture.repository).unwrap();
    fs::remove_dir_all(fixture.store.join(".clones")).unwrap();
    let again = fixture.corpus("fetch");
    assert_eq!(again.code, Some(0), "{}", again.err);
    assert_eq!(again.out, "2 of 2 files right\n");
}

#[test]
fn fetch_replaces_a_wrong_file() {
    let fixture = fixture("replace");
    assert_eq!(fixture.corpus("fetch").code, Some(0));
    fs::write(fixture.place(ONE), b"wrong").unwrap();
    let again = fixture.corpus("fetch");
    assert_eq!(again.code, Some(0), "{}", again.err);
    assert_eq!(again.out.matches("fetched").count(), 1);
    assert_eq!(fs::read(fixture.place(ONE)).unwrap(), ONE);
}

#[test]
fn fetch_keeps_nothing_that_is_not_what_the_manifest_says() {
    let fixture = fixture("wrong");
    // Another size; the same size and another content; no such file.
    let other: &[u8] = b"ONE FILE\n";
    fixture.write(&[
        ("files/one", b"short"),
        ("files/one", other),
        ("files/none", b"none"),
        ("files/two", TWO),
    ]);
    let ran = fixture.corpus("fetch");
    assert_eq!(ran.code, Some(1));
    assert!(ran.err.contains("the source holds 9 bytes"), "{}", ran.err);
    assert!(
        ran.err.contains("the source holds the content"),
        "{}",
        ran.err
    );
    assert!(ran.err.contains("files/none"), "{}", ran.err);
    assert!(ran.out.ends_with("1 of 4 files right\n"), "{}", ran.out);
    for absent in [&b"short"[..], other, b"none"] {
        assert!(!fixture.place(absent).exists());
    }
}

#[test]
fn check_sees_a_missing_file_and_a_changed_one() {
    let fixture = fixture("check");
    assert_eq!(fixture.corpus("fetch").code, Some(0));
    let right = fixture.corpus("check");
    assert_eq!((right.code, &*right.out), (Some(0), "2 of 2 files right\n"));

    fs::remove_file(fixture.place(ONE)).unwrap();
    let missing = fixture.corpus("check");
    assert_eq!(missing.code, Some(1));
    let line = format!("missing text/test/{} (files/one of ", Hash::of(ONE));
    assert!(missing.out.starts_with(&line), "{}", missing.out);

    // Of the same size: only the content tells.
    fs::write(fixture.place(ONE), b"ONE FILE\n").unwrap();
    let changed = fixture.corpus("check");
    assert_eq!(changed.code, Some(1));
    assert!(changed.out.starts_with("differs "), "{}", changed.out);
    assert!(changed.out.ends_with("1 of 2 files right\n"));
}

#[test]
fn check_tells_a_store_it_cannot_look_into_from_a_missing_file() {
    let fixture = fixture("check-store");
    // A file stands where the files of the type would be: nothing can be
    // looked for under it.
    fs::create_dir_all(fixture.store.join("text")).unwrap();
    fs::write(fixture.store.join("text/test"), b"not a directory").unwrap();
    let ran = fixture.corpus("check");
    assert_eq!(ran.code, Some(1));
    assert_eq!(ran.out, "0 of 2 files right\n");
    let line = format!("corpus: text/test/{} (files/one of ", Hash::of(ONE));
    assert!(ran.err.starts_with(&line), "{}", ran.err);
    assert_eq!(ran.err.lines().count(), 2, "{}", ran.err);
}

#[test]
fn list_counts_the_files_of_each_type() {
    let fixture = fixture("list");
    let listed = fixture.corpus("list");
    assert_eq!((listed.code, &*listed.out), (Some(0), "text/test\t2\n"));
}

#[test]
fn nothing_is_run_on_a_bad_manifest_or_bad_arguments() {
    let fixture = fixture("bad");
    fs::write(&fixture.manifest, format!("{HEADER}\nrubbish\n")).unwrap();
    let ran = fixture.corpus("fetch");
    assert_eq!(ran.code, Some(2));
    assert!(ran.err.contains("line 2"), "{}", ran.err);
    assert_eq!(ran.out, "");
    assert!(!fixture.store.exists());

    let none = run(&mut Command::new(env!("CARGO_BIN_EXE_corpus")));
    assert_eq!(none.code, Some(2));
    assert!(none.err.starts_with("usage:"), "{}", none.err);
}
