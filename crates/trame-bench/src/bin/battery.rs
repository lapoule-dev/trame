//! `battery`: generated formats with their truth, and the measure of a
//! search on them.
//!
//! ```sh
//! battery list [--only NAME] [--files N]
//! battery write OUT [--battery development|sealed] [--only NAME]
//! battery run OUT [--battery development|sealed] [--only NAME]
//!     [--seen 1,5,20,200] [--budget N] [--jobs J] [--table]
//! battery neighbours OUT [--battery development|sealed] [--only NAME]
//!     [--seen 5,20,200] [--jobs J] [--limit SECONDS] [--table]
//! battery chance OUT [--only NAME] [--seen 5,20,200] [--budget N] [--jobs J]
//!     [--limit SECONDS] [--table]
//! battery table < DOCUMENT
//! ```
//!
//! `list` prints the table of the formats of the battery that is worked
//! on. With `--files N` it draws the first N files of each and tells their
//! sizes, and how many are faults: files that the writer does not make, or
//! that the truth refuses: it does not read one to the last byte and write
//! it again the same, or states of it something that does not hold.
//!
//! `write` writes a battery under `OUT`: for each format its truth, its
//! notes, its files in a store with their manifests, what is known of each
//! byte and its wrong files, the files of no format and those of the
//! control. The same call writes the same bytes.
//!
//! `run` reads a battery that was written under `OUT`, runs the search on
//! the first files seen of each format, for each count that is asked, and
//! measures its best candidate with the truth beside it: the held files
//! read, the bits saved of the null description, the boundaries against
//! those of the truth, the wrong files refused; then, on the files of no
//! format, whether the search finds nothing: it sees the first files of a
//! sort, and what its best candidate saves on the others is false
//! structure. A control beside them, text in its containers, is where
//! structure is expected. It prints one JSON document,
//! or with `--table` the same as a table for people. `table` makes that
//! table from a document on its standard input. Neither says anything of
//! the time or of the machine.
//!
//! `neighbours` runs no search: it makes descriptions that are each one
//! change away from the truth of a format, keeps those that read every file
//! seen, and tells how often the scorer has the truth above them, by the
//! kind of the change and by each of its figures. It prints a document and
//! a table as `run` does, and `table` reads its document too. A format is
//! measured during `--limit` seconds at most, over all the counts of files
//! seen: one that reaches it is not measured, is named as such, and makes
//! the command fail.
//!
//! `chance` tries what the evidence promises: it puts bytes that chance made
//! in the files seen, and scores the truth, the best candidate of the search
//! and the neighbours of the truth on them. An evidence that the bound of
//! the scorer does not allow is named, and makes the command fail. The
//! sealed battery is not opened for it.
//!
//! A search that fails, that panics or that the clock stopped, a truth that
//! refuses a file of its format, or a best candidate that the scorer gives
//! no score, is told in the document with why, and nothing is counted in
//! its place: the other runs are done, each is named on standard error, and
//! the command ends with a failure. A truth that the scorer has no price
//! for is none: its files and its fields are measured, its bits are not,
//! and it is named, in the document and on standard error, with what has no
//! price. A count of files seen is given once.
//!
//! The sealed battery is written and measured only when it is asked for by
//! name, and the output then says that it was opened. It is not listed.
//! Writing it tells counts; measuring it gives the means over all its
//! formats and nothing of any one: no line of a format, no candidate, no
//! name, and one format of it cannot be asked for.

#![forbid(unsafe_code)]

use std::io::Read;
use std::num::NonZero;
use std::path::Path;
use std::process::ExitCode;
use std::time::Duration;

use serde::Serialize;
use trame_bench::battery::run::{self, Document};
use trame_bench::battery::table::{Battery, Entry};
use trame_bench::battery::written;
use trame_bench::battery::{chance, neighbours};
use trame_cli::batch;

const USAGE: &str = "usage: battery list [--only NAME] [--files N]
       battery write OUT [--battery development|sealed] [--only NAME]
       battery run OUT [--battery development|sealed] [--only NAME] [--seen 1,5,20,200] [--budget N] [--jobs J] [--table]
       battery neighbours OUT [--battery development|sealed] [--only NAME] [--seen 5,20,200] [--jobs J] [--limit SECONDS] [--table]
       battery chance OUT [--only NAME] [--seen 5,20,200] [--budget N] [--jobs J] [--limit SECONDS] [--table]
       battery table < DOCUMENT";

/// Why the sealed battery is not listed.
const SEALED_LIST: &str = "the sealed battery is not listed: its formats are told to nobody, and it is measured only by its means";

/// How many files a search sees when nothing says it.
const SEEN: [usize; 4] = [1, 5, 20, 200];

/// The same for the neighbours of the truths: on one file, there is little
/// that a truth can be told from.
const NEAR_SEEN: [usize; 3] = [5, 20, 200];

/// What a command line asks for.
#[derive(Debug, Default)]
struct Asked {
    command: String,
    out: Option<String>,
    battery: Option<Battery>,
    only: Option<String>,
    files: usize,
    seen: Option<Vec<usize>>,
    budget: Option<usize>,
    jobs: Option<NonZero<usize>>,
    limit: Option<Duration>,
    table: bool,
}

fn asked(args: &[String]) -> Result<Asked, String> {
    let mut asked = Asked::default();
    let mut rest = args.iter();
    let mut plain = Vec::new();
    while let Some(arg) = rest.next() {
        let mut value = |name: &str| {
            let value = rest.next().ok_or(format!("{name}: a value is missing"));
            value.cloned()
        };
        match arg.as_str() {
            "--battery" => {
                let name = value("--battery")?;
                let battery = Battery::named(&name);
                asked.battery = Some(battery.ok_or(format!("{name}: no such battery"))?);
            }
            "--only" => asked.only = Some(value("--only")?),
            "--files" => {
                let count = value("--files")?;
                let count = count.parse();
                asked.files = count.map_err(|_| "--files: not a number".to_string())?;
            }
            "--seen" => {
                let counts = value("--seen")?;
                let counts: Result<Vec<usize>, _> = counts.split(',').map(str::parse).collect();
                let counts = counts.map_err(|_| "--seen: not counts between commas".to_string())?;
                if counts.is_empty() || counts.contains(&0) {
                    return Err("--seen: a search sees a file at least".into());
                }
                if run::twice(&counts).is_some() {
                    return Err(format!("--seen: {}", run::TWICE));
                }
                asked.seen = Some(counts);
            }
            "--budget" => {
                let budget = value("--budget")?.parse();
                asked.budget = Some(budget.map_err(|_| "--budget: not a number".to_string())?);
            }
            "--jobs" => {
                let jobs = value("--jobs")?.parse();
                asked.jobs = Some(jobs.map_err(|_| "--jobs: not a number above zero".to_string())?);
            }
            "--limit" => {
                let seconds = value("--limit")?.parse();
                let seconds = seconds.map_err(|_| "--limit: not a number of seconds")?;
                asked.limit = Some(Duration::from_secs(seconds));
            }
            "--table" => asked.table = true,
            option if option.starts_with("--") => return Err(format!("{option}: no such option")),
            _ => plain.push(arg.clone()),
        }
    }
    let mut plain = plain.into_iter();
    asked.command = plain.next().ok_or("no command")?;
    asked.out = plain.next();
    match plain.next() {
        Some(more) => Err(format!("{more}: one argument too many")),
        None => Ok(asked),
    }
}

/// The table of the formats of a battery, with the sizes of the first
/// files of each when some are asked for.
fn list(battery: Battery, only: Option<&str>, files: usize) -> String {
    let entries: Vec<Entry> = battery.entries();
    let mut lines = Vec::new();
    lines.push(
        "| Format | Family | Level | Seed | Files | Bytes, least | median | most | Faults | Rare | Made of |"
            .to_string(),
    );
    lines.push("|---|---|---|---|---|---|---|---|---|---|---|".to_string());
    for entry in &entries {
        if only.is_some_and(|only| only != entry.name()) {
            continue;
        }
        let start = format!(
            "| {} | {} | {} | {:#x} |",
            entry.name(),
            entry.family.name(),
            entry.level,
            entry.seed
        );
        let format = match entry.format() {
            Ok(format) => format,
            Err(why) => {
                lines.push(format!("{start} | | | | {why} | | |"));
                continue;
            }
        };
        let made = format.files(files, batch::cores());
        let mut sizes: Vec<usize> = made.iter().flatten().map(|file| file.bytes.len()).collect();
        sizes.sort_unstable();
        let faults: Vec<String> = made
            .iter()
            .enumerate()
            .filter_map(|(index, one)| Some(format!("{index}: {}", one.as_ref().err()?)))
            .collect();
        let size = |at: usize| sizes.get(at).map_or_else(String::new, usize::to_string);
        lines.push(format!(
            "{start} {} | {} | {} | {} | {} | {} | {} |",
            sizes.len(),
            size(0),
            size(sizes.len() / 2),
            size(sizes.len().saturating_sub(1)),
            faults.len(),
            format.rare.join("; "),
            format.notes.join("; "),
        ));
        for fault in faults.iter().take(3) {
            lines.push(format!("fault: {fault}"));
        }
    }
    lines.join("\n") + "\n"
}

/// What a command prints, and what it says apart.
#[derive(Default)]
struct Told {
    text: String,
    /// What has no price, which is no failure.
    no_price: Vec<String>,
    /// What it could not measure, which makes the command fail.
    unmeasured: Vec<String>,
    /// What the scorer promises and does not hold, which does too.
    faults: Vec<String>,
}

impl Told {
    fn text(text: String) -> Told {
        Told {
            text,
            ..Told::default()
        }
    }

    fn run(document: &Document, text: String) -> Told {
        Told {
            text,
            no_price: document.no_price(),
            unmeasured: document.failures(),
            ..Told::default()
        }
    }

    fn near(document: &neighbours::Document, text: String) -> Told {
        Told {
            text,
            no_price: document.no_price(),
            unmeasured: document.failures(),
            ..Told::default()
        }
    }

    fn chance(document: &chance::Document, text: String) -> Told {
        Told {
            text,
            no_price: document.no_price(),
            unmeasured: document.failures(),
            faults: document.faults.clone(),
        }
    }
}

fn json(document: &impl Serialize) -> Result<String, String> {
    let text = serde_json::to_string_pretty(document).map_err(|error| error.to_string())?;
    Ok(text + "\n")
}

/// The table of a document, whichever command made it. Whatever a document
/// of the sealed battery holds, no format of it is told.
fn table(text: &str) -> serde_json::Result<Told> {
    let value: serde_json::Value = serde_json::from_str(text)?;
    if value.get("kinds").is_some() {
        let document: neighbours::Document = serde_json::from_value(value)?;
        let document = match document.sealed_opened {
            true => document.sealed(),
            false => document,
        };
        return Ok(Told::near(&document, document.table()));
    }
    if value.get("draws").is_some() {
        let document: chance::Document = serde_json::from_value(value)?;
        return Ok(Told::chance(&document, document.table()));
    }
    let document: Document = serde_json::from_value(value)?;
    let document = match document.sealed_opened {
        true => document.sealed(),
        false => document,
    };
    Ok(Told::run(&document, document.table()))
}

fn run(args: &[String]) -> Result<Told, String> {
    let asked = asked(args)?;
    let battery = asked.battery.unwrap_or(Battery::Development);
    let only = asked.only.as_deref();
    match (asked.command.as_str(), &asked.out) {
        ("list", None) if battery == Battery::Sealed => Err(SEALED_LIST.into()),
        ("list", None) => Ok(Told::text(list(battery, only, asked.files))),
        ("write", Some(out)) => {
            let written = written::write(Path::new(out), battery, only, batch::cores())?;
            Ok(Told::text(written.told(battery)))
        }
        ("run", Some(out)) => {
            let how = run::Asked {
                seen: asked.seen.unwrap_or_else(|| SEEN.to_vec()),
                budget: asked
                    .budget
                    .unwrap_or(trame_search::Limits::default().budget),
                jobs: asked.jobs.unwrap_or_else(batch::cores),
                only: asked.only.clone(),
            };
            let document = run::run(Path::new(out), battery, &how)?;
            let text = match asked.table {
                true => document.table(),
                false => json(&document)?,
            };
            Ok(Told::run(&document, text))
        }
        ("neighbours", Some(out)) => {
            let how = neighbours::Asked {
                seen: asked.seen.unwrap_or_else(|| NEAR_SEEN.to_vec()),
                jobs: asked.jobs.unwrap_or_else(batch::cores),
                limit: asked.limit.unwrap_or(neighbours::LIMIT),
                only: asked.only.clone(),
            };
            let document = neighbours::measure(Path::new(out), battery, &how)?;
            let text = match asked.table {
                true => document.table(),
                false => json(&document)?,
            };
            Ok(Told::near(&document, text))
        }
        ("chance", Some(out)) => {
            let how = chance::Asked {
                seen: asked.seen.unwrap_or_else(|| NEAR_SEEN.to_vec()),
                budget: asked
                    .budget
                    .unwrap_or(trame_search::Limits::default().budget),
                jobs: asked.jobs.unwrap_or_else(batch::cores),
                limit: asked.limit.unwrap_or(neighbours::LIMIT),
                only: asked.only.clone(),
            };
            let document = chance::measure(Path::new(out), battery, &how)?;
            let text = match asked.table {
                true => document.table(),
                false => json(&document)?,
            };
            Ok(Told::chance(&document, text))
        }
        ("table", None) => {
            let mut text = String::new();
            let read = std::io::stdin().read_to_string(&mut text);
            read.map_err(|error| format!("standard input: {error}"))?;
            table(&text).map_err(|error| format!("not a document: {error}"))
        }
        _ => Err(USAGE.to_string()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(told) => {
            print!("{}", told.text);
            for one in &told.no_price {
                eprintln!("no price: {one}");
            }
            for one in &told.unmeasured {
                eprintln!("not measured: {one}");
            }
            for one in &told.faults {
                eprintln!("above the bound: {one}");
            }
            match told.unmeasured.is_empty() && told.faults.is_empty() {
                true => ExitCode::SUCCESS,
                false => ExitCode::FAILURE,
            }
        }
        Err(error) => {
            eprintln!("{error}");
            if error != USAGE {
                eprintln!("{USAGE}");
            }
            ExitCode::from(2)
        }
    }
}
