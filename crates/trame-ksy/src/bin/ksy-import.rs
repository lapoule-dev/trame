//! Imports every `.ksy` file under a directory into the model and prints
//! what was imported and what was refused, in Markdown.
//!
//! ```sh
//! cargo run -p trame-ksy --bin ksy-import -- <directory> [where it came from]
//! ```

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use trame_ksy::import::{ImportError, import};
use trame_ksy::{coverage, gallery};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(root) = args.next().map(PathBuf::from) else {
        eprintln!("usage: ksy-import <directory> [where it came from]");
        return ExitCode::from(2);
    };
    let files = match gallery::ksy_files(&root) {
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
                gallery::name(&root, path),
                source.and_then(|src| import(&src)),
            )
        })
        .collect();
    let source = gallery::source(&root, args.next());
    print!("{}", coverage::render(&outcomes, &source));
    ExitCode::SUCCESS
}
