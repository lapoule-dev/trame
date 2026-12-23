//! Prints the construct census of every `.ksy` file under a directory.
//! Each description is read alone: `-I` is taken as the other commands of
//! this crate take it ([`trame_ksy::args`]), and changes nothing here.
//!
//! ```sh
//! cargo run -p trame-ksy --bin ksy-scan -- [-I <directory>]... <directory> [where it came from]
//! ```

use std::fs;
use std::process::ExitCode;

use trame_ksy::args::{Given, usage};
use trame_ksy::gallery;
use trame_ksy::report::render;
use trame_ksy::scan::Census;

fn main() -> ExitCode {
    let Some(given) = Given::read(std::env::args().skip(1)) else {
        eprintln!("{}", usage("ksy-scan"));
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

    let mut census = Census::default();
    for path in &files {
        let name = gallery::name(root, path);
        match fs::read_to_string(path) {
            Ok(src) => census.add(&name, &src),
            Err(e) => census.unreadable.push((name, e.to_string())),
        }
    }
    let source = gallery::source(root, given.origin.clone());
    print!("{}", render(&census, &source));
    ExitCode::SUCCESS
}
