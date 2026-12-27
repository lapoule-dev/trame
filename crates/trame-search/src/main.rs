//! `trame-search`: a first search of descriptions of the files of a
//! manifest.
//!
//! ```sh
//! trame-search SEEN.tsv COUNT HELD.tsv STORE [--budget N] [--minutes M]
//! ```
//!
//! The search sees the first COUNT files that SEEN names, read from STORE.
//! The files that HELD names are kept out: they are tried on the
//! candidates that are kept and on nothing else. It verifies N candidates
//! at most, 300 when nothing says it, and stops after M minutes, 20 when
//! nothing says it.
//!
//! It prints one JSON document to standard output, and ends with 0: the
//! sets, what stopped the search, its ledger, the score of the null, every
//! candidate, those of the front, and those that are kept, each with an
//! outline, its whole score and what paid the bytes of the first file seen.
//! Each candidate has its claims, among the moves that led to it: the
//! constants, the chains, the values that a field has to be one of or
//! between, the numbers put where no size was said, and what the moves that
//! look at what is around a leaf say of every file. A claim tells its kind,
//! its field, the move that made it, how many files and views show it, the
//! bits that it determines of a file, and the share of new files that is
//! expected to obey it. A constant at an end of every file seen is a
//! signature, whose share is 1. Each candidate has the share of new files
//! that it is expected to read, and its value, which the search orders by:
//! the bits that it is expected to save on a file never seen. A candidate
//! that is kept also says what the views of its leaves of plain bytes all
//! show in the files seen, which it does not claim. Nothing of the bytes of
//! a file is printed but the constants that the search found, the values
//! that it says a field has to be one of or between, and what every view of
//! a leaf starts with, ends with or is. What is wrong with its arguments
//! goes to standard error, and it ends with 2. So does what the scorer has
//! no rule for in a candidate: the search stops there, and nothing is
//! printed.

#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use serde::Serialize;
use trame_score::set::Set;
use trame_search::{Found, Limits, search};

const USAGE: &str = "usage: trame-search SEEN.tsv COUNT HELD.tsv STORE [--budget N] [--minutes M]";

/// How many files a set has, and their bytes.
#[derive(Serialize)]
struct Size {
    files: usize,
    bytes: u64,
}

/// What the command prints.
#[derive(Serialize)]
struct Report {
    seen: Size,
    held: Size,
    #[serde(flatten)]
    found: Found,
    seconds: f64,
}

/// The arguments: those that have no name, and the limits.
fn given(args: impl Iterator<Item = String>) -> Option<(Vec<String>, Limits)> {
    let (mut others, mut limits) = (Vec::new(), Limits::default());
    let mut args = args;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--budget" => limits.budget = args.next()?.parse().ok()?,
            "--minutes" => {
                let minutes: f64 = args.next()?.parse().ok()?;
                limits.time = Duration::try_from_secs_f64(minutes * 60.0).ok()?;
            }
            _ if arg.starts_with("--") => return None,
            _ => others.push(arg),
        }
    }
    Some((others, limits))
}

fn run(others: &[String], limits: &Limits) -> Result<Report, String> {
    let [seen, count, held, store] = others else {
        return Err(USAGE.into());
    };
    let count: usize = count.parse().map_err(|_| USAGE.to_string())?;
    let store = Path::new(store);
    let seen = Set::read(Path::new(seen), Some(count), store)?;
    let held = Set::read(Path::new(held), None, store)?;
    let begun = Instant::now();
    let found = search(&seen.bytes(), &held.bytes(), limits).map_err(|why| why.to_string())?;
    Ok(Report {
        seen: Size {
            files: seen.files.len(),
            bytes: seen.size(),
        },
        held: Size {
            files: held.files.len(),
            bytes: held.size(),
        },
        found,
        seconds: begun.elapsed().as_secs_f64(),
    })
}

fn main() -> ExitCode {
    let report = match given(std::env::args().skip(1)) {
        Some((others, limits)) => run(&others, &limits),
        None => Err(USAGE.into()),
    };
    let report = match report {
        Ok(report) => report,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::from(2);
        }
    };
    let text = serde_json::to_string_pretty(&report).expect("numbers and texts");
    match writeln!(io::stdout(), "{text}") {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
