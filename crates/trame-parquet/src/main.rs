//! `trame-parquet`: the values selected of a Parquet file, as JSON.
//!
//! ```sh
//! trame-parquet FILE [--column NAME] [--column-index N] [--row-group N]
//! ```
//!
//! One line for each row group, and nothing else on standard output. What is
//! not selected is not read.

#![forbid(unsafe_code)]

use std::io::Write;
use std::process::ExitCode;

use trame_parquet::{Selection, extract, to_json};

const USAGE: &str = "usage: trame-parquet FILE [--column NAME] [--column-index N] [--row-group N]";

/// The file and the selection, or nothing when the arguments say neither.
fn arguments(mut args: impl Iterator<Item = String>) -> Option<(String, Selection)> {
    let (mut file, mut selection) = (None, Selection::default());
    while let Some(arg) = args.next() {
        // Each is given once.
        match arg.as_str() {
            "--column" if selection.column.is_none() => selection.column = Some(args.next()?),
            "--column-index" if selection.index.is_none() => {
                selection.index = Some(args.next()?.parse().ok()?);
            }
            "--row-group" if selection.row_group.is_none() => {
                selection.row_group = Some(args.next()?.parse().ok()?);
            }
            other if file.is_none() && !other.starts_with("--") => file = Some(arg),
            _ => return None,
        }
    }
    Some((file?, selection))
}

fn main() -> ExitCode {
    let Some((path, selection)) = arguments(std::env::args().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let groups = std::fs::File::open(&path)
        .map_err(|error| error.to_string())
        .and_then(|file| extract(&file, &selection).map_err(|error| error.to_string()));
    let written = groups.and_then(|groups| {
        let mut out = std::io::stdout().lock();
        let mut write = |group| writeln!(out, "{}", to_json(group));
        let written = groups.iter().try_for_each(&mut write);
        written.map_err(|error| error.to_string())
    });
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("trame-parquet: {path}: {why}");
            ExitCode::FAILURE
        }
    }
}
