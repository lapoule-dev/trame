//! Says in Markdown what the types of every `.ksy` file under a directory
//! depend on: the types and enums they name, the names that name nothing,
//! which of them can be read alone and which refer to each other. The
//! directory is also where imports that start with `/` are read from. It
//! fails unless every description was read and every name names something.
//!
//! ```sh
//! cargo run -p trame-ksy --bin ksy-deps -- <directory> [where it came from]
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use trame_ksy::load::load;
use trame_ksy::{deps, gallery};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(root) = args.next().map(PathBuf::from) else {
        eprintln!("usage: ksy-deps <directory> [where it came from]");
        return ExitCode::from(2);
    };
    let files = match gallery::ksy_files(&root) {
        Ok(files) => files,
        Err(e) => {
            eprintln!("{}: {e}", root.display());
            return ExitCode::FAILURE;
        }
    };
    let outcomes: Vec<_> = files
        .iter()
        .map(|path| {
            let outcome = load(path, &root).map(|library| deps::measure(&library));
            (gallery::name(&root, path), outcome)
        })
        .collect();
    let source = gallery::source(&root, args.next());
    let (report, whole) = deps::render(&outcomes, &source);
    print!("{report}");
    match whole {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}
