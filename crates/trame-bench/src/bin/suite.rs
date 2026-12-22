//! `suite`: the test suite of Kaitai Struct, read by trame and judged.
//!
//! ```sh
//! cargo run -p trame-bench --bin suite -- [-I <directory>]... <directory of the suite> [where it came from]
//! ```
//!
//! The directory is the suite, a submodule of this repository
//! (`kaitai/tests`), of which three directories are used: `formats` for the
//! descriptions, `spec/ks` for the specifications, `src` for the files of
//! bytes. A directory given with `-I` is one where an import that starts
//! with `/` is looked for before those of the suite, as for the commands of
//! `trame-ksy`: the gallery, from which one description of the suite
//! imports. A report in Markdown goes to standard
//! output (see [`trame_bench::suite`]). The same suite gives the same bytes.
//!
//! It ends with 0 when nothing trame read is contradicted: a construct that
//! is refused and an assert that cannot be judged do not count, they are
//! work left to do. It ends with 1 when an assert fails, when the engines
//! disagree or give up, when bytes that have a value expected do not match,
//! when an error is expected and none comes, or when a specification cannot
//! be read. It ends with 2 when nothing was run.

#![forbid(unsafe_code)]

use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use trame_bench::suite::{Row, read_from, render};
use trame_ksy::gallery;

const USAGE: &str =
    "usage: suite [-I <directory>]... <directory of the suite> [where it came from]";

/// The directories given with `-I`, then the other arguments; nothing when
/// `-I` is the last of them.
fn given(args: impl IntoIterator<Item = String>) -> Option<(Vec<PathBuf>, Vec<String>)> {
    let mut args = args.into_iter();
    let (mut dirs, mut others) = (Vec::new(), Vec::new());
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-I" => dirs.push(PathBuf::from(args.next()?)),
            _ => others.push(arg),
        }
    }
    Some((dirs, others))
}

fn main() -> ExitCode {
    let (dirs, root, origin) = match given(std::env::args().skip(1)) {
        Some((dirs, others)) if matches!(others.len(), 1 | 2) => {
            let mut others = others.into_iter();
            let root = PathBuf::from(others.next().unwrap_or_default());
            (dirs, root, others.next())
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if let Some((dir, error)) = (dirs.iter()).find_map(|dir| Some((dir, fs::read_dir(dir).err()?)))
    {
        eprintln!("suite: {}: {error}", dir.display());
        return ExitCode::from(2);
    }
    let rows = match read_from(&root, &dirs) {
        Ok(rows) => rows,
        Err(error) => {
            eprintln!("suite: {}: {error}", root.display());
            return ExitCode::from(2);
        }
    };
    let report = render(&rows, &gallery::source(&root, origin));
    let written = io::stdout().write_all(report.as_bytes());
    match written.is_ok() && rows.iter().all(Row::stands) {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}
