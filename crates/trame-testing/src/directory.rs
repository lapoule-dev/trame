//! Directories of files that a test writes.

use std::fs;
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// How many were made by this process: each has a name of its own.
static MADE: AtomicUsize = AtomicUsize::new(0);

/// A directory for one test, which goes with all it holds when it is dropped.
pub struct Directory(PathBuf);

impl Directory {
    /// One with these files, each being a line `== a/path` and its text.
    pub fn of(files: &str) -> Self {
        let made = MADE.fetch_add(1, Ordering::Relaxed);
        let name = format!("trame-test-{}-{made}", std::process::id());
        let path = std::env::temp_dir().join(name);
        fs::create_dir_all(&path).unwrap();
        let dir = Self(fs::canonicalize(path).unwrap());
        for file in format!("\n{files}").split("\n== ").skip(1) {
            let (name, text) = file.split_once('\n').expect("a line with a path");
            dir.write(name, format!("{text}\n"));
        }
        dir
    }

    /// Writes a file in it.
    pub fn write(&self, name: &str, text: impl AsRef<[u8]>) {
        let path = self.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

impl Deref for Directory {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for Directory {
    fn as_ref(&self) -> &Path {
        self
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        // What is left behind is in the directory of what is temporary.
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_directory_holds_the_files_of_its_text_and_goes() {
    let dir = Directory::of("== a.txt\none == 1\n== b/c.txt\n");
    let read = |name: &str| fs::read_to_string(dir.join(name)).unwrap();
    assert_eq!(
        (read("a.txt"), read("b/c.txt")),
        ("one == 1\n".into(), "\n".into())
    );
    let path = dir.to_path_buf();
    drop(dir);
    assert!(!path.exists());
}
