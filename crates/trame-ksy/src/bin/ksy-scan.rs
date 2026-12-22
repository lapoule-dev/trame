//! Prints the construct census of every `.ksy` file under a directory.
//!
//! ```sh
//! cargo run -p trame-ksy --bin ksy-scan -- <directory> [where it came from]
//! ```

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use trame_ksy::gallery;
use trame_ksy::report::render;
use trame_ksy::scan::Census;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(root) = args.next().map(PathBuf::from) else {
        eprintln!("usage: ksy-scan <directory> [where it came from]");
        return ExitCode::from(2);
    };
    let files = match gallery::ksy_files(&root) {
        Ok(files) => files,
        Err(e) => {
            eprintln!("{}: {e}", root.display());
            return ExitCode::FAILURE;
        }
    };

    let mut census = Census::default();
    for path in &files {
        let name = gallery::name(&root, path);
        match fs::read_to_string(path) {
            Ok(src) => census.add(&name, &src),
            Err(e) => census.unreadable.push((name, e.to_string())),
        }
    }
    print!("{}", render(&census, &gallery::source(&root, args.next())));
    ExitCode::SUCCESS
}
