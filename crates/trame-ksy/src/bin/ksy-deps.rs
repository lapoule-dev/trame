//! Says in Markdown what the types of every `.ksy` file under a directory
//! depend on: the types and enums they name, the names that name nothing,
//! which of them can be read alone and which refer to each other. The
//! directory is also where imports that start with `/` are read from,
//! after the directories given with `-I`, in the order they are given
//! ([`trame_ksy::args`]). It fails unless every description was read and
//! every name names something.
//!
//! ```sh
//! cargo run -p trame-ksy --bin ksy-deps -- [-I <directory>]... <directory> [where it came from]
//! ```

use std::process::ExitCode;

use trame_ksy::args::{Given, usage};
use trame_ksy::load::load_from;
use trame_ksy::{deps, gallery};

fn main() -> ExitCode {
    let Some(given) = Given::read(std::env::args().skip(1)) else {
        eprintln!("{}", usage("ksy-deps"));
        return ExitCode::from(2);
    };
    if let Some(error) = given.not_listed() {
        eprintln!("{error}");
        return ExitCode::FAILURE;
    }
    let root = &given.root;
    let files = match gallery::ksy_files(root) {
        Ok(files) => files,
        Err(e) => {
            eprintln!("{}: {e}", root.display());
            return ExitCode::FAILURE;
        }
    };
    let outcomes: Vec<_> = files
        .iter()
        .map(|path| {
            let outcome = load_from(path, &given.dirs).map(|library| deps::measure(&library));
            (gallery::name(root, path), outcome)
        })
        .collect();
    let source = gallery::source(root, given.origin.clone());
    let (report, whole) = deps::render(&outcomes, &source);
    print!("{report}");
    match whole {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}
