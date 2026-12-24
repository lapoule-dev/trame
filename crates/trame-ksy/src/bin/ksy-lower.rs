//! Lowers every `.ksy` file under a directory to a plan and prints what was
//! lowered and what stood in the way, in Markdown. The directory is also
//! where imports that start with `/` are read from, after the directories
//! given with `-I`, in the order they are given ([`trame_ksy::args`]).
//! One that means nothing somewhere is told among those that are not read
//! ([`trame_ksy::check`]).
//! It has no value to give to the parameters of a first type: a description
//! whose first type has some is told apart from those that are refused.
//!
//! ```sh
//! cargo run -p trame-ksy --bin ksy-lower -- [-I <directory>]... <directory> [where it came from]
//! ```

use std::process::ExitCode;

use trame_core::lower::lower;
use trame_ksy::args::{Given, usage};
use trame_ksy::check::check_from;
use trame_ksy::load::LoadError;
use trame_ksy::{coverage, gallery};

fn main() -> ExitCode {
    let Some(given) = Given::read(std::env::args().skip(1)) else {
        eprintln!("{}", usage("ksy-lower"));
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
            let checked = check_from(path, &given.dirs).map_err(LoadError::from);
            let outcome = checked.map(|checked| lower(&checked.library));
            (gallery::name(root, path), outcome)
        })
        .collect();
    let source = gallery::source(root, given.origin.clone());
    print!("{}", coverage::lowering(&outcomes, &source));
    ExitCode::SUCCESS
}
