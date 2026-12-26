//! `battery`: generated formats with their truth, and the measure of a
//! search on them.
//!
//! ```sh
//! battery list [--battery development|sealed] [--only NAME] [--files N]
//! battery write OUT [--battery development|sealed] [--only NAME]
//! ```
//!
//! `list` prints the table of the formats. With `--files N` it draws the
//! first N files of each and tells their sizes, and how many are faults:
//! files that the writer does not make, or that the truth does not read to
//! the last byte and write again the same.
//!
//! `write` writes a battery under `OUT`: for each format its truth, its
//! notes, its files in a store with their manifests, what is known of each
//! byte and its wrong files, and the files of no format. The same call
//! writes the same bytes.
//!
//! The sealed battery is drawn and written only when it is asked for by
//! name, and a line of the output then says that it was opened.

#![forbid(unsafe_code)]

use std::path::Path;
use std::process::ExitCode;

use trame_bench::battery::table::{Battery, Entry};
use trame_bench::battery::written;
use trame_cli::batch;

const USAGE: &str = "usage: battery list [--battery development|sealed] [--only NAME] [--files N]
       battery write OUT [--battery development|sealed] [--only NAME]";

/// What a command line asks for.
#[derive(Debug, Default)]
struct Asked {
    command: String,
    out: Option<String>,
    battery: Option<Battery>,
    only: Option<String>,
    files: usize,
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
    if battery == Battery::Sealed {
        lines.push("The sealed battery was opened.\n".to_string());
    }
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

fn run(args: &[String]) -> Result<String, String> {
    let asked = asked(args)?;
    let battery = asked.battery.unwrap_or(Battery::Development);
    let only = asked.only.as_deref();
    match (asked.command.as_str(), &asked.out) {
        ("list", None) => Ok(list(battery, only, asked.files)),
        ("write", Some(out)) => {
            let written = written::write(Path::new(out), battery, only, batch::cores())?;
            Ok(written.told(battery))
        }
        _ => Err(USAGE.to_string()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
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
