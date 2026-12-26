//! The corpus: its manifest, the command `trame corpus`, and what is told of the
//! files that both engines read. Nothing comes from the network: the files,
//! their store and the repositories they come from are made by the tests.

mod fetch;
mod given;
mod imports;
mod left_out;
mod manifest;
mod read;
mod relations;
mod text;
mod times;
mod write;

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use trame_cli::corpus::manifest::HEADER;
use trame_cli::corpus::read::{Data, Left, Outcome, Row};
use trame_core::hash::Hash;

/// An empty directory of a test, removed at the end.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Scratch {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("corpus-{}-{next}", std::process::id());
        let directory = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        Scratch(directory)
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn at(&self, path: &str) -> String {
        self.0.join(path).to_str().unwrap().to_string()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// A line of a manifest: a file of this type, at this path.
fn named(kind: &str, path: &str, content: &[u8]) -> String {
    let (commit, size, hash) = ("0".repeat(40), content.len(), Hash::of(content));
    format!("{kind}\tnowhere\t{commit}\t{path}\tunstated\t{size}\t{hash}\n")
}

/// `manifest.tsv` with these files, each with its type and its path, the
/// `store` that holds them, and `descriptions`, empty until a test
/// describes a type.
fn fixture(files: &[(&str, &str, &[u8])]) -> Scratch {
    let fixture = Scratch::new();
    fs::create_dir(fixture.0.join("descriptions")).unwrap();
    let mut text = format!("{HEADER}\n");
    for (kind, path, content) in files {
        text += &named(kind, path, content);
        fixture.write(&held(kind, content), content);
    }
    fixture.write("manifest.tsv", text);
    fixture
}

/// Where the store holds a file.
fn held(kind: &str, content: &[u8]) -> String {
    format!("store/{kind}/{}", Hash::of(content))
}

struct Run {
    code: Option<i32>,
    out: String,
    err: String,
}

impl Run {
    fn has(&self, line: &str) {
        has_line(&self.out, line);
    }
}

/// What the command gives.
fn corpus(args: impl IntoIterator<Item = impl AsRef<OsStr>>) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_trame"))
        .arg("corpus")
        .args(args)
        .output();
    let output = output.unwrap();
    Run {
        code: output.status.code(),
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
    }
}

impl Scratch {
    fn describe(&self, name: &str, description: &str) {
        self.write(&format!("descriptions/{name}"), description);
    }

    fn read_args(&self) -> [String; 4] {
        let [manifest, store, descriptions] =
            ["manifest.tsv", "store", "descriptions"].map(|path| self.at(path));
        ["read".to_string(), manifest, store, descriptions]
    }

    /// What `corpus read` gives.
    fn read(&self) -> Run {
        corpus(self.read_args())
    }
}

fn has_line(report: &str, line: &str) {
    assert!(
        report.lines().any(|one| one == line),
        "missing {line:?} in:\n{report}"
    );
}

/// A row made by hand: a file of four bytes, of which nothing was left out.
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
