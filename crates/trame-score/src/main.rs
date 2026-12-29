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
//! It prints one JSON document to standard output, and ends with 0. The
//! score tells each thing that the description says of the bytes of a
//! field, with its support and its evidence, the most evidence first
//! ([`trame_score::Construction`]). With
//! the score comes what paid the bytes of the first file seen that the
//! description reads ([`trame_score::leaves`]): where each leaf is, its
//! field, what it is and its bits, and no byte of the file. What is
//! wrong with its arguments goes to standard error, and it ends with 2.
//!
//! A description that says something for which the scorer has no rule
//! ([`trame_score::Unscored`]) has no score: what has none, and the field
//! where it stands, go to standard error, nothing is printed, and it ends
//! with 1. It ends with 3, and as much, when the scorer finds itself wrong
//! about something that the description says ([`trame_score::Lack::Fault`]).

#![forbid(unsafe_code)]

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use serde::Serialize;
use trame_cli::corpus::args::given;
use trame_cli::{Engine, Parser};
use trame_score::set::Set;
use trame_score::{Files, Lack, Leaf, Partial, Score, Unscored};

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
    /// Whether the engine gave up on it: it may be one that the
    /// description reads.
    gave_up: bool,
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
    /// The place, among the files seen, of the first that the description
    /// reads: nothing when it reads none.
    spans_of: Option<usize>,
    /// What paid the bytes of that file: `[start, end, path, what, bits]`
    /// for each leaf, in the order of the walk, then for each run of bytes
    /// that no leaf paid.
    spans: Vec<(u64, u64, String, String, f64)>,
    seconds: f64,
}

/// Why the command prints no score.
enum Stop {
    /// What is wrong with its arguments.
    Arguments(String),
    /// What the description says that the scorer has no rule for.
    Unscored(Unscored),
}

impl From<String> for Stop {
    fn from(why: String) -> Stop {
        Stop::Arguments(why)
    }
}

fn run(dirs: Vec<PathBuf>, others: &[String]) -> Result<Report, Stop> {
    let [description, seen, count, held, store] = others else {
        return Err(USAGE.to_string().into());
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
    let null = trame_score::null();
    let parser = match is_null {
        true => None,
        false => {
            let description = Path::new(description);
            let mut dirs = dirs;
            dirs.push(match description.parent() {
                Some(parent) if parent != Path::new("") => parent.to_path_buf(),
                _ => PathBuf::from("."),
            });
            let parser = Parser::load_from(description, &dirs, Engine::Reference);
            Some(parser.map_err(|error| format!("{}: {error}", description.display()))?)
        }
    };
    let partial = match &parser {
        None => trame_score::score_where_read(&null, &files),
        Some(parser) => trame_score::score_parser(parser, &files),
    };
    let Partial { score, not_read } = partial.map_err(Stop::Unscored)?;
    // The first file seen that is read, with what paid its bytes.
    let leaves = |file: usize| match &parser {
        None => trame_score::leaves(&null, seen_bytes[file]),
        Some(parser) => trame_score::leaves_parser(parser, seen_bytes[file]),
    };
    let first = (0..seen_bytes.len()).find_map(|file| Some((file, leaves(file).ok()?)));
    let (spans_of, spans) = first.unzip();
    let span = |leaf: Leaf| (leaf.start, leaf.end, leaf.path, leaf.what, leaf.bits);
    let spans: Vec<Leaf> = spans.unwrap_or_default();
    let spans = spans.into_iter().map(span).collect();
    let not_read = not_read.into_iter().map(|one| NotRead {
        file: one.file,
        name: one.file.and_then(|file| seen.names.get(file).cloned()),
        gave_up: one.gave_up(),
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
        spans_of,
        spans,
        seconds: begun.elapsed().as_secs_f64(),
    })
}

fn main() -> ExitCode {
    let report = match given(std::env::args().skip(1)) {
        Some((dirs, others)) => run(dirs, &others),
        None => Err(USAGE.to_string().into()),
    };
    let report = match report {
        Ok(report) => report,
        Err(Stop::Arguments(why)) => {
            eprintln!("{why}");
            return ExitCode::from(2);
        }
        Err(Stop::Unscored(why)) => {
            eprintln!("{why}");
            return match why.lack {
                Lack::Rule => ExitCode::FAILURE,
                Lack::Fault => ExitCode::from(3),
            };
        }
    };
    let text = serde_json::to_string_pretty(&report).expect("numbers and texts");
    match writeln!(io::stdout(), "{text}") {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
