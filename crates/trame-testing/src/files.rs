//! The files that tests read.

use std::path::{Path, PathBuf};

/// A sample of the repository.
pub fn sample(name: &str) -> Vec<u8> {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../trame-core/tests/data");
    let path = data.join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// The suite of tests of Kaitai Struct, when its submodule is there.
pub fn kaitai() -> Option<PathBuf> {
    submodule("tests", "formats")
}

/// The gallery of Kaitai Struct, when its submodule is there.
pub fn gallery() -> Option<PathBuf> {
    submodule("formats", "common")
}

/// A submodule of Kaitai Struct, when it holds this directory.
fn submodule(name: &str, holds: &str) -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../kaitai")
        .join(name);
    let there = root.join(holds).is_dir();
    if !there {
        eprintln!("skipped: nothing in kaitai/{name} (git submodule update --init kaitai/{name})");
    }
    there.then_some(root)
}
