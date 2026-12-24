//! Imports every `.ksy` file under a directory into the model and prints
//! what was imported and what was refused, in Markdown. Each description is
//! read alone: `-I` is taken as the other commands of this crate take it
//! ([`trame_ksy::args`]), and changes nothing here. One that is imported and
//! that means nothing somewhere is refused too ([`trame_ksy::check`]).
//!
//! ```sh
//! cargo run -p trame-ksy --bin ksy-import -- [-I <directory>]... <directory> [where it came from]
//! ```

use std::fs;
use std::process::ExitCode;

use trame_ksy::args::{Given, usage};
use trame_ksy::check::check_alone;
use trame_ksy::import::ImportError;
use trame_ksy::{coverage, gallery};

fn main() -> ExitCode {
    let Some(given) = Given::read(std::env::args().skip(1)) else {
        eprintln!("{}", usage("ksy-import"));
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
    let unreadable = |error: std::io::Error| ImportError {
        line: 0,
        construct: "file/not readable".into(),
        msg: error.to_string(),
    };
    let outcomes: Vec<_> = files
        .iter()
        .map(|path| {
            let source = fs::read_to_string(path).map_err(unreadable);
            (
                gallery::name(root, path),
                source.and_then(|src| check_alone(&src)),
            )
        })
        .collect();
    let source = gallery::source(root, given.origin.clone());
    print!("{}", coverage::render(&outcomes, &source));
    ExitCode::SUCCESS
}
