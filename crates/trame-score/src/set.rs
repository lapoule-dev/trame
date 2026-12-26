//! The files of a set: the first of those that a manifest names, read from
//! the store of the corpus.

use std::fs;
use std::path::Path;

use trame_cli::corpus::{manifest, store};

/// Files, in the order of their manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Set {
    /// Where each comes from: its path in its source.
    pub names: Vec<String>,
    pub files: Vec<Vec<u8>>,
}

impl Set {
    /// The first `count` files of a manifest, or all of them, read from a
    /// store. A manifest that names fewer is an error, as a file that the
    /// store does not hold.
    pub fn read(manifest: &Path, count: Option<usize>, store: &Path) -> Result<Set, String> {
        let text =
            fs::read(manifest).map_err(|error| format!("{}: {error}", manifest.display()))?;
        let entries = manifest::parse(&text);
        let mut entries = entries.map_err(|error| format!("{}: {error}", manifest.display()))?;
        if let Some(count) = count {
            if entries.len() < count {
                let named = entries.len();
                return Err(format!(
                    "{}: {named} files, and {count} are asked for",
                    manifest.display()
                ));
            }
            entries.truncate(count);
        }
        let mut set = Set::default();
        for entry in &entries {
            let place = store::place(store, entry);
            let bytes =
                fs::read(&place).map_err(|error| format!("{}: {error}", place.display()))?;
            set.names.push(entry.path.clone());
            set.files.push(bytes);
        }
        Ok(set)
    }

    /// The bytes of each file.
    pub fn bytes(&self) -> Vec<&[u8]> {
        self.files.iter().map(Vec::as_slice).collect()
    }

    /// How many bytes the files have in all.
    pub fn size(&self) -> u64 {
        self.files.iter().map(|file| file.len() as u64).sum()
    }
}
