//! A command run as its user runs it, in a directory of files.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command};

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
    let ran = Command::new(program).args(args).current_dir(dir).output();
    let ran = ran.unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (ran.status.code(), text(ran.stdout), text(ran.stderr))
}
