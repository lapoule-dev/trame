//! Stores every `.ksy` file under a directory in trame's own form, reads it
//! back, and says in Markdown whether each came back the same, with the
//! same hashes. The directory is also where imports that start with `/` are
//! read from. It fails unless every description came back the same.
//!
//! ```sh
//! cargo run -p trame-ksy --bin ksy-store -- <directory> [where it came from]
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use trame_ksy::load::load;
use trame_ksy::{gallery, stored};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(root) = args.next().map(PathBuf::from) else {
        eprintln!("usage: ksy-store <directory> [where it came from]");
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
            let outcome = load(path, &root).map(|library| stored::keep(&library));
            (gallery::name(&root, path), outcome)
        })
        .collect();
    let source = gallery::source(&root, args.next());
    let (report, same) = stored::render(&outcomes, &source);
    print!("{report}");
    match same {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}
