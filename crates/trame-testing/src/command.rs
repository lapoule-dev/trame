//! A command run as its user runs it, in a directory of files.

use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Stdio};

/// A directory of these files, for the test of this name alone.
pub fn directory(test: &str, files: &[(&str, impl AsRef<[u8]>)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trame-{}-{test}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (name, content) in files {
        let path = dir.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    fs::canonicalize(dir).unwrap()
}

/// The exit code, standard output and standard error of a run in a
/// directory.
pub fn run(program: &str, dir: &Path, args: &[impl AsRef<OsStr>]) -> (Option<i32>, String, String) {
    let (code, out, err) = run_bytes(program, dir, args);
    (code, String::from_utf8(out).unwrap(), err)
}

/// The same for one that prints bytes.
pub fn run_bytes(
    program: &str,
    dir: &Path,
    args: &[impl AsRef<OsStr>],
) -> (Option<i32>, Vec<u8>, String) {
    run_with(program, dir, args, b"")
}

/// The same for one that is given a standard input.
pub fn run_with(
    program: &str,
    dir: &Path,
    args: &[impl AsRef<OsStr>],
    input: &[u8],
) -> (Option<i32>, Vec<u8>, String) {
    let mut command = Command::new(program);
    command.args(args).current_dir(dir).stdin(Stdio::piped());
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let ran = std::thread::scope(|scope| {
        // One that reads nothing may be gone already.
        scope.spawn(move || stdin.write_all(input).ok());
        child.wait_with_output().unwrap()
    });
    let told = String::from_utf8(ran.stderr).unwrap();
    (ran.status.code(), ran.stdout, told)
}
