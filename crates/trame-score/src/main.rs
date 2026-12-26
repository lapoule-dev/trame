//! `trame-score`: the score of a description on the files of a manifest.
//!
//! ```sh
//! trame-score [-I DIRECTORY]... DESCRIPTION.ksy SEEN.tsv COUNT HELD.tsv STORE
//! trame-score --null SEEN.tsv COUNT HELD.tsv STORE
//! ```
//!
//! The description is scored on the first COUNT files that SEEN names, with
//! the files that HELD names kept out, all read from STORE. It is scored
//! over the files that it reads and that the writer makes again
//! ([`trame_score::score_parser`]): the others are told, each with why.
//! `--null` scores the null in its place. A directory given with `-I` is one
//! where an import that starts with `/` is looked for, before the directory
//! of the description.
//!
//! It prints one JSON document to standard output, and ends with 0. What is
//! wrong with its arguments goes to standard error, and it ends with 2.

#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use serde::Serialize;
use trame_cli::corpus::args::given;
use trame_cli::{Engine, Parser};
use trame_score::set::Set;
use trame_score::{Files, Partial, Score};

const USAGE: &str =
    "usage: trame-score [-I DIRECTORY]... DESCRIPTION.ksy SEEN.tsv COUNT HELD.tsv STORE
       trame-score --null SEEN.tsv COUNT HELD.tsv STORE";

/// How many files a set has, and their bytes.
#[derive(Serialize)]
struct Size {
    files: usize,
    bytes: u64,
}

/// A file that is not scored.
#[derive(Serialize)]
struct NotRead {
    /// Its place among the files seen.
    file: Option<usize>,
    /// Where it comes from.
    name: Option<String>,
    why: String,
}

/// What the command prints.
#[derive(Serialize)]
struct Report {
    /// The file of the description, or nothing for the null.
    description: Option<String>,
    seen: Size,
    held: Size,
    score: Score,
    not_read: Vec<NotRead>,
    seconds: f64,
}

fn run(dirs: Vec<PathBuf>, others: &[String]) -> Result<Report, String> {
    let [description, seen, count, held, store] = others else {
        return Err(USAGE.into());
    };
    let count: usize = count.parse().map_err(|_| USAGE.to_string())?;
    let store = Path::new(store);
    let seen = Set::read(Path::new(seen), Some(count), store)?;
    let held = Set::read(Path::new(held), None, store)?;
    let (seen_bytes, held_bytes) = (seen.bytes(), held.bytes());
    let files = Files {
        seen: &seen_bytes,
        held: &held_bytes,
    };
    let begun = Instant::now();
    let is_null = description == "--null";
    let Partial { score, not_read } = match is_null {
        true => trame_score::score_where_read(&trame_score::null(), &files),
        false => {
            let description = Path::new(description);
            let mut dirs = dirs;
            dirs.push(match description.parent() {
                Some(parent) if parent != Path::new("") => parent.to_path_buf(),
                _ => PathBuf::from("."),
            });
            let parser = Parser::load_from(description, &dirs, Engine::Reference);
            let parser = parser.map_err(|error| format!("{}: {error}", description.display()))?;
            trame_score::score_parser(&parser, &files)
        }
    };
    let not_read = not_read.into_iter().map(|one| NotRead {
        file: one.file,
        name: one.file.and_then(|file| seen.names.get(file).cloned()),
        why: one.why.to_string(),
    });
    Ok(Report {
        description: (!is_null).then(|| description.clone()),
        seen: Size {
            files: seen.files.len(),
            bytes: seen.size(),
        },
        held: Size {
            files: held.files.len(),
            bytes: held.size(),
        },
        score,
        not_read: not_read.collect(),
        seconds: begun.elapsed().as_secs_f64(),
    })
}

fn main() -> ExitCode {
    let report = match given(std::env::args().skip(1)) {
        Some((dirs, others)) => run(dirs, &others),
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
