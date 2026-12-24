//! The `suite` command and its judge, on descriptions, specifications and
//! bytes written for these tests, laid out as Kaitai Struct's test suite
//! is, and on that suite itself when its submodule is there.

mod computed;
mod encodings;
mod functions;
mod imports;
mod judge;
mod opaque;
mod params;
mod report;
mod values;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use trame_bench::suite::data::Data;
use trame_bench::suite::{Engines, Judged, Row, Verdict, read, read_from};
use trame_core::expr;
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_ksy::yaml;

/// A suite in a directory of its own, removed at the end.
struct Suite(PathBuf);

impl Suite {
    fn new() -> Suite {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("trame-suite-{}-{next}", std::process::id());
        let suite = Suite(std::env::temp_dir().join(name));
        let _ = fs::remove_dir_all(&suite.0);
        for dir in ["formats", "spec/ks", "src"] {
            fs::create_dir_all(suite.0.join(dir)).unwrap();
        }
        suite
    }

    fn write(&self, path: &str, content: impl AsRef<[u8]>) -> &Suite {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        self
    }

    /// A description, bytes, and what is said of them after `data`.
    fn add(&self, name: &str, description: &str, bytes: &[u8], said: &str) -> &Suite {
        let ksy = format!("meta:\n  id: {name}\n{description}");
        self.write(&format!("formats/{name}.ksy"), ksy)
            .write(&format!("src/{name}.bin"), bytes)
            .write(
                &format!("spec/ks/{name}.kst"),
                format!("id: {name}\ndata: {name}.bin\n{said}"),
            )
    }

    fn rows(&self) -> Vec<Row> {
        read(&self.0).unwrap()
    }

    /// The only row.
    fn row(&self) -> Row {
        let [row] = <[Row; 1]>::try_from(self.rows()).unwrap();
        row
    }
}

impl Drop for Suite {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn asserts(asserts: &[(&str, &str)]) -> String {
    let quoted = |text: &str| format!("'{}'", text.replace('\'', "''"));
    let one = |(actual, expected): &(&str, &str)| {
        let (actual, expected) = (quoted(actual), quoted(expected));
        format!("  - actual: {actual}\n    expected: {expected}\n")
    };
    format!("asserts:\n{}", asserts.iter().map(one).collect::<String>())
}

/// The row of a description named `t` with these asserts.
fn row_of(description: &str, bytes: &[u8], said: &[(&str, &str)]) -> Row {
    let suite = Suite::new();
    let row = suite.add("t", description, bytes, &asserts(said)).row();
    assert_eq!(row.asserts.len(), said.len(), "{row:?}");
    row
}

/// What judging these asserts gives.
fn judged(description: &str, bytes: &[u8], said: &[(&str, &str)]) -> Vec<Judged> {
    row_of(description, bytes, said).asserts
}

/// Checks that every assert holds, and by whom.
fn all_hold(judged: &[Judged], engines: &Engines) {
    for one in judged {
        assert_eq!(one.verdict, Verdict::Holds, "{one:?}");
        assert_eq!(one.engines, *engines, "{one:?}");
    }
}

/// What was found where an assert does not hold.
fn found(one: &Judged) -> &str {
    match &one.verdict {
        Verdict::Fails(found) => found,
        other => panic!("{other:?} for {} == {}", one.actual, one.expected),
    }
}

/// Why an assert is not judged.
fn form(one: &Judged) -> &str {
    match &one.verdict {
        Verdict::NotJudged(form) => form,
        other => panic!("{other:?} for {} == {}", one.actual, one.expected),
    }
}

/// What the engines could not say of an assert.
fn refused(one: &Judged) -> Vec<&str> {
    match &one.engines {
        Engines::Refuse(names) if !names.is_empty() => names.iter().map(String::as_str).collect(),
        other => panic!("{other:?} for {} == {}", one.actual, one.expected),
    }
}

/// The data of a file with this JSON, asked for one value.
fn over(description: &str, json: &str, asked: &str) -> String {
    let library = Library::alone(import(&format!("meta:\n  id: t\n{description}")).unwrap());
    let read = yaml::load(json).unwrap();
    let data = Data::new(&library, &read, &[]);
    match data.eval(&expr::parse(asked).unwrap()) {
        Ok(value) => data.show(&value),
        Err(error) => error.to_string(),
    }
}

const BYTE: &str = "seq:\n  - {id: x, type: u1}\n";

/// A computed value that the evaluator works out and no engine does: the
/// length of a string joined from one piece more than a plan joins.
fn joined() -> String {
    let digits = "{x}".repeat(65);
    format!("{BYTE}instances:\n  many: {{value: 'f\"{digits}\".length'}}\n")
}

/// The rows of Kaitai's own suite, when its submodule is there, read with
/// its gallery beside it for the one description that imports from there.
fn kaitai() -> Option<&'static [Row]> {
    static ROWS: OnceLock<Option<Vec<Row>>> = OnceLock::new();
    let rows = ROWS.get_or_init(|| {
        let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
        if !suite.join("spec/ks").is_dir() {
            return None;
        }
        let gallery = suite.join("../formats");
        let there = gallery.join("common").is_dir();
        let dirs: Vec<PathBuf> = there.then_some(gallery).into_iter().collect();
        Some(read_from(&suite, &dirs).unwrap())
    });
    if rows.is_none() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
    }
    rows.as_deref()
}
