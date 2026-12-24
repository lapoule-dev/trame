//! The steps that lowering the descriptions of Kaitai takes, counted.
//!
//! Measures, not checks: each prints how many steps the lowering of every
//! description of a directory takes
//! ([`lower_counted`](trame_core::lower::lower_counted)), the heaviest
//! first, against the bound of a lowering. The directories are the
//! submodules of the repository, and the descriptions are found and read
//! as `ksy-lower` finds and reads them.
//!
//! ```sh
//! cargo test --release -p trame-ksy --test lower work_steps:: -- --ignored --nocapture
//! ```

use std::path::{Path, PathBuf};

use trame_core::lower::{MAX_WORK, lower_counted};
use trame_ksy::gallery::{ksy_files, name};
use trame_ksy::load::load_from;

/// How many of the heaviest descriptions are named.
const NAMED: usize = 8;

/// Prints the steps of the descriptions under `root`, a directory of the
/// repository. An import that starts with `/` is looked for in `first`,
/// then in `root`.
fn counted(root: &str, first: &[&str]) {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let root = repository.join(root);
    let Ok(files) = ksy_files(&root) else {
        println!("skipped: {} is not there", root.display());
        return;
    };
    let mut dirs: Vec<PathBuf> = first.iter().map(|dir| repository.join(dir)).collect();
    dirs.push(root.clone());
    let mut steps: Vec<(usize, String)> = files
        .iter()
        .filter_map(|path| {
            let library = load_from(path, &dirs).ok()?;
            Some((lower_counted(&library).1, name(&root, path)))
        })
        .collect();
    steps.sort_by(|a, b| b.cmp(a));
    let all: usize = steps.iter().map(|(count, _)| count).sum();
    println!(
        "{} descriptions read of {}, {all} steps in all; one lowering may take {MAX_WORK}",
        steps.len(),
        files.len()
    );
    for (count, name) in steps.iter().take(NAMED) {
        println!("{count} {name}");
    }
}

#[test]
#[ignore = "a measure: it prints counts and checks nothing"]
fn steps_of_the_gallery() {
    counted("kaitai/formats", &[]);
}

#[test]
#[ignore = "a measure: it prints counts and checks nothing"]
fn steps_of_the_tests_of_kaitai() {
    counted(
        "kaitai/tests/formats",
        &["kaitai/tests/formats/ks_path", "kaitai/formats"],
    );
}
