//! `suite`: the test suite of Kaitai Struct, read by trame and judged.
//!
//! ```sh
//! cargo run -p trame-bench --bin suite -- <directory of the suite> [where it came from]
//! ```
//!
//! The directory is the suite, a submodule of this repository
//! (`kaitai/tests`), of which three directories are used: `formats` for the
//! descriptions, `spec/ks` for the specifications, `src` for the files of
//! bytes. A report in Markdown goes to standard
//! output (see [`trame_bench::suite`]). The same suite gives the same bytes.
//!
//! It ends with 0 when nothing trame read is contradicted: a construct that
//! is refused and an assert that cannot be judged do not count, they are
//! work left to do. It ends with 1 when an assert fails, when the engines
//! disagree or give up, when bytes that have a value expected do not match,
//! when an error is expected and none comes, or when a specification cannot
//! be read. It ends with 2 when nothing was run.

#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use trame_bench::suite::{Row, read, render};
use trame_ksy::gallery;

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let (root, origin) = match (args.next(), args.next(), args.next()) {
        (Some(root), origin, None) => (PathBuf::from(root), origin),
        _ => {
            eprintln!("usage: suite <directory of the suite> [where it came from]");
            return ExitCode::from(2);
        }
    };
    let rows = match read(&root) {
        Ok(rows) => rows,
        Err(error) => {
            eprintln!("suite: {}: {error}", root.display());
            return ExitCode::from(2);
        }
    };
    let origin = origin.map(|origin| origin.to_string_lossy().into_owned());
    let report = render(&rows, &gallery::source(&root, origin));
    let written = io::stdout().write_all(report.as_bytes());
    match written.is_ok() && rows.iter().all(Row::stands) {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}
