//! A unit compiled by one process is taken up by another.
//!
//! The processes are this test binary, run again for one test only, the
//! `child`, with the directory of the store in its environment.

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};
use trame_core::plan::{Plan, known, run};
use trame_jit::{Counts, Units};

/// Tells the child which directory to use.
const DIR: &str = "TRAME_JIT_TEST_STORE";

/// The longest a child may take, on a busy machine.
const PATIENCE: Duration = Duration::from_secs(120);

/// A directory that is removed at the end of the test, passed or not.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let name = format!("trame-jit-{name}-{}", std::process::id());
        let dir = Dir(std::env::temp_dir().join(name));
        let _ = std::fs::remove_dir_all(&dir.0);
        dir
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Each known plan with a real file it matches.
fn plans() -> Vec<(Plan, Vec<u8>)> {
    let read = |name: &str| {
        let path = format!("{}/../../{name}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
    };
    let sample = |name: &str| read(&format!("crates/trame-core/tests/data/{name}"));
    vec![
        (known::png(), sample("tiny.png")),
        (known::riff(), sample("tiny.wav")),
        (known::jpeg(), sample("tiny.jpg")),
        (known::base64(), sample("tiny.png.b64")),
        (known::json(), sample("sample.json")),
        (known::yaml(), sample("sample.yaml")),
        (known::ascii_lines(), read("LICENSE")),
        (known::zip(), sample("tiny.zip")),
    ]
}

/// What the other processes do: make the program of every known plan,
/// through the store, read a file with each, and say what was compiled.
/// Run by itself it has no directory, and does nothing.
#[test]
fn child() {
    let Some(dir) = std::env::var_os(DIR) else {
        return;
    };
    let units = Units::with_store(dir).unwrap();
    for (plan, file) in plans() {
        let parsed = units.compile(&plan).unwrap().run(&file);
        assert_eq!(parsed, run(&plan, &file));
        let parsed = parsed.unwrap().expect("its own file matches");
        assert_eq!(parsed.end, file.len());
        assert!(!parsed.spans.is_empty());
    }
    println!("\n{:?}", units.counts());
}

fn start(dir: &Path) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child", "--nocapture"])
        .env(DIR, dir)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

/// Waits for a child, and gives what it printed.
fn printed(mut child: Child) -> String {
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > PATIENCE {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("a child did not end");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

/// How many units the known plans are.
fn distinct() -> u64 {
    let units = Units::new();
    for (plan, _) in plans() {
        units.compile(&plan).unwrap();
    }
    units.len() as u64
}

#[test]
fn a_unit_compiled_by_one_process_is_taken_up_by_another() {
    let dir = Dir::new("two-processes");
    let mut expected = Counts {
        compiled: distinct(),
        ..Counts::default()
    };
    let first = printed(start(&dir.0));
    assert!(first.contains(&format!("{expected:?}")), "{first}");
    (expected.taken, expected.compiled) = (expected.compiled, 0);
    let second = printed(start(&dir.0));
    assert!(second.contains(&format!("{expected:?}")), "{second}");
}

#[test]
fn processes_started_together_share_one_directory() {
    let dir = Dir::new("many-processes");
    let children: Vec<Child> = (0..4).map(|_| start(&dir.0)).collect();
    for child in children {
        let said = printed(child);
        assert!(said.contains("damaged: 0, unsaved: 0"), "{said}");
    }
    // One entry for each unit, whoever wrote it, and nothing else.
    let entries = std::fs::read_dir(&dir.0).unwrap().count() as u64;
    assert_eq!(entries, distinct());
}
