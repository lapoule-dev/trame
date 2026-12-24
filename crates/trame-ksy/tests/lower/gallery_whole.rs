//! The gallery of Kaitai Struct lowered whole: no description leaves an
//! instance unread, and those that took the most to get there. Nothing is
//! checked without the submodule.

use trame_core::lower::{NEEDS_VALUES, lower, lower_counted};
use trame_ksy::gallery::{ksy_files, name};
use trame_ksy::load::load;
use trame_testing::files::gallery;
use trame_testing::inputs::together;

#[test]
fn no_description_of_the_gallery_leaves_an_instance_unread() {
    let Some(root) = gallery() else { return };
    let paths = ksy_files(&root).unwrap();
    let whole = together(&paths, |path| {
        let name = name(&root, path);
        match lower(&load(path, &root).unwrap()) {
            Ok(lowered) => assert_eq!(lowered.unread, [""; 0], "{name}: {:?}", lowered.why_unread),
            // Nothing gives its first type what it takes.
            Err(refused) => {
                let given = refused.iter().all(|one| one.construct == NEEDS_VALUES);
                assert!(given, "{name}: {refused:?}");
                return false;
            }
        }
        true
    });
    let given = whole.iter().filter(|whole| !**whole).count();
    let whole = whole.len() - given;
    assert!(whole > 100 && given < 10, "{whole} whole, {given} given");
}

#[test]
fn an_executable_is_lowered_whole_in_a_few_tries() {
    let Some(root) = gallery() else { return };
    let (lowered, steps) = lower_counted(&load(&root.join("executable/elf.ksy"), &root).unwrap());
    let lowered = lowered.unwrap();
    assert_eq!(lowered.unread, [""; 0], "{:?}", lowered.why_unread);
    // Each instance refused costs as many tries as it takes to find it among
    // the others: it was 445629 steps with five of them.
    assert!(steps < 100_000, "{steps}");
}
