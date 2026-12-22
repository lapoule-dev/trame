//! Stores every `.ksy` file under a directory in trame's own form, reads it
//! back, and says in Markdown whether each came back the same, with the
//! same hashes. The directory is also where imports that start with `/` are
//! read from, after the directories given with `-I`, in the order they are
//! given ([`trame_ksy::args`]). It fails unless every description came back
//! the same.
//!
//! ```sh
//! cargo run -p trame-ksy --bin ksy-store -- [-I <directory>]... <directory> [where it came from]
//! ```

use std::process::ExitCode;

use trame_ksy::args::{Given, usage};
use trame_ksy::load::load_from;
use trame_ksy::{gallery, stored};

fn main() -> ExitCode {
    let Some(given) = Given::read(std::env::args().skip(1)) else {
        eprintln!("{}", usage("ksy-store"));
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
            let outcome = load_from(path, &given.dirs).map(|library| stored::keep(&library));
            (gallery::name(root, path), outcome)
        })
        .collect();
    let source = gallery::source(root, given.origin.clone());
    let (report, same) = stored::render(&outcomes, &source);
    print!("{report}");
    match same {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}
