//! The gallery of Kaitai Struct lowered whole: no description leaves an
//! instance unread, and those that took the most to get there. Nothing is
//! checked without the submodule.

use std::path::{Path, PathBuf};

use trame_core::lower::{NEEDS_VALUES, lower, lower_counted};
use trame_core::model::Library;
use trame_ksy::gallery::{ksy_files, name};
use trame_ksy::load::load;

/// The gallery, when its submodule is there.
fn gallery() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/formats");
    if !root.join("common").is_dir() {
        eprintln!(
            "skipped: no gallery of Kaitai Struct (git submodule update --init kaitai/formats)"
        );
        return None;
    }
    Some(root)
}

fn library(root: &Path, description: &str) -> Library {
    load(&root.join(description), root).unwrap_or_else(|error| panic!("{error}"))
}

#[test]
fn no_description_of_the_gallery_leaves_an_instance_unread() {
    let Some(root) = gallery() else { return };
    let (mut whole, mut given) = (0, 0);
    for path in ksy_files(&root).unwrap() {
        let name = name(&root, &path);
        match lower(&library(&root, &name)) {
            Ok(lowered) => {
                assert_eq!(lowered.unread, [""; 0], "{name}: {:?}", lowered.why_unread);
                whole += 1;
            }
            // Nothing gives its first type what it takes.
            Err(refused) => {
                let mut why = refused.iter().map(|refused| refused.construct.as_str());
                assert!(why.all(|why| why == NEEDS_VALUES), "{name}: {refused:?}");
                given += 1;
            }
        }
    }
    assert!(whole > 100 && given < 10, "{whole} whole, {given} given");
}

#[test]
fn an_executable_is_lowered_whole_in_a_few_tries() {
    let Some(root) = gallery() else { return };
    let (lowered, steps) = lower_counted(&library(&root, "executable/elf.ksy"));
    let lowered = lowered.unwrap();
    assert_eq!(lowered.unread, [""; 0], "{:?}", lowered.why_unread);
    // Each instance refused costs as many tries as it takes to find it
    // among the others: it was 445629 steps with five of them.
    assert!(steps < 100_000, "{steps}");
}
