//! `battery`: generated formats with their truth, and the measure of a
//! search on them.
//!
//! ```sh
//! battery list [--files N]
//! ```
//!
//! `list` prints the table of the formats. With `--files N` it draws the
//! first N files of each and tells their sizes, and how many are faults:
//! files that the writer does not make, or that the truth does not read to
//! the last byte and write again the same.

#![forbid(unsafe_code)]

use std::process::ExitCode;

use trame_bench::battery::table::{DEVELOPMENT, Entry};
use trame_cli::batch;

const USAGE: &str = "usage: battery list [--only NAME] [--files N]";

fn list(entries: &[Entry], only: Option<&str>, files: usize) -> Result<String, String> {
    let mut lines = vec!["| Format | Family | Level | Files | Bytes, least | median | most | Faults | Rare | Made of |".to_string(), "|---|---|---|---|---|---|---|---|---|---|".to_string()];
    for entry in entries {
        if only.is_some_and(|only| only != entry.name()) {
            continue;
        }
        let format = match entry.format() {
            Ok(format) => format,
            Err(why) => {
                lines.push(format!("| {} | | | | | | | {why} | | |", entry.name()));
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
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            format.name,
            format.family.name(),
            format.level,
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
    Ok(lines.join("\n"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut rest = args.iter();
    let (mut only, mut files) = (None, 0);
    let mut command = None;
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--only" => only = rest.next().map(String::as_str),
            "--files" => files = rest.next().and_then(|n| n.parse().ok()).unwrap_or(0),
            _ if command.is_none() => command = Some(arg.as_str()),
            _ => command = Some(""),
        }
    }
    let written = match command {
        Some("list") => list(DEVELOPMENT, only, files),
        _ => Err(USAGE.to_string()),
    };
    match written {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(2)
        }
    }
}
