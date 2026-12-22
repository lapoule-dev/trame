//! Lowers every `.ksy` file under a directory to a plan and prints what was
//! lowered and what stood in the way, in Markdown. The directory is also
//! where imports that start with `/` are read from.
//!
//! ```sh
//! cargo run -p trame-ksy --bin ksy-lower -- <directory> [where it came from]
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use trame_core::lower::lower;
use trame_ksy::load::load;
use trame_ksy::{coverage, gallery};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(root) = args.next().map(PathBuf::from) else {
        eprintln!("usage: ksy-lower <directory> [where it came from]");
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
            let outcome = load(path, &root).map(|library| lower(&library));
            (gallery::name(&root, path), outcome)
        })
        .collect();
    let source = gallery::source(&root, args.next());
    print!("{}", coverage::lowering(&outcomes, &source));
    ExitCode::SUCCESS
}
