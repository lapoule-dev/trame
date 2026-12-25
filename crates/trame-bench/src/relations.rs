//! The relations that are known of formats and that their descriptions do not
//! say ([`trame_ksy::relations::table`]), held to the files of a corpus, and
//! what that gave as a Markdown report.
//!
//! Each line of the table is held alone to every file whose description is
//! that format, or imports it. A line that no file holds is not to be there:
//! nothing says that it is right.
//!
//! The same corpus and the same descriptions give the same report.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::fs;
use std::ops::ControlFlow;
use std::path::Path;

use trame_cli::{Engine, Parser, batch};
use trame_ksy::check::check_from;
use trame_ksy::relations::table::{self, Known};

use crate::manifest::Entry;
use crate::store;

/// What the files say of a line of the table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// The files in which the relation is stated.
    pub files: usize,
    /// Those that the description does not read: `corpus read` says why.
    pub not_read: usize,
    /// The fields that are what it says.
    pub held: usize,
    /// Those that are not: the file, then what is told of it.
    pub unheld: Vec<String>,
    /// Why the line, or a file, could not be looked at.
    pub failed: Vec<String>,
}

/// Holds every line to the files of a type.
fn of_a_type(
    known: &[Known],
    entries: &[&Entry],
    store: &Path,
    descriptions: &Path,
    kind: &str,
) -> Vec<(usize, Tally)> {
    let dirs = [descriptions];
    let Ok(checked) = check_from(&descriptions.join(kind), &dirs) else {
        return Vec::new();
    };
    let formats = table::formats(&checked.files, &dirs);
    let mut all = Vec::new();
    for (at, one) in known.iter().enumerate() {
        if !formats.iter().flatten().any(|format| *format == one.format) {
            continue;
        }
        let mut tally = Tally::default();
        let mut library = checked.library.clone();
        let given = table::give(&mut library, &formats, std::slice::from_ref(one));
        let parser = match given {
            Err(error) => Err(error.to_string()),
            Ok(_) => Parser::new(&library, Engine::Compiled).map_err(|error| error.to_string()),
        };
        match parser {
            Err(why) => tally.failed.push(format!("{kind}: {why}")),
            Ok(parser) => {
                for entry in entries {
                    let name = &entry.path;
                    match hold(&parser, &store::place(store, entry), &mut tally, name) {
                        Ok(()) => {}
                        Err(why) => tally.failed.push(format!("{name}: {why}")),
                    }
                }
            }
        }
        all.push((at, tally));
    }
    all
}

fn hold(parser: &Parser, file: &Path, tally: &mut Tally, name: &str) -> Result<(), String> {
    let input = fs::read(file).map_err(|error| error.to_string())?;
    let Ok(Some(parsed)) = parser.fields(&input) else {
        tally.not_read += 1;
        return Ok(());
    };
    let relations = parser.relations(&input, &parsed);
    let relations = relations.map_err(|error| error.to_string())?;
    let told = relations.unheld.iter().map(|one| format!("{name}: {one}"));
    tally.files += usize::from(relations.held + relations.unheld.len() > 0);
    tally.held += relations.held;
    tally.unheld.extend(told);
    Ok(())
}

/// What the files of a corpus say of each line of the table. The types are
/// read side by side.
pub fn corpus(known: &[Known], entries: &[Entry], store: &Path, descriptions: &Path) -> Vec<Tally> {
    let mut types: BTreeMap<&str, Vec<&Entry>> = BTreeMap::new();
    for entry in entries {
        types.entry(&entry.kind).or_default().push(entry);
    }
    let types: Vec<(&str, Vec<&Entry>)> = types.into_iter().collect();
    let of = |at: usize| of_a_type(known, &types[at].1, store, descriptions, types[at].0);
    let mut all = vec![Tally::default(); known.len()];
    batch::in_order(types.len(), batch::cores(), of, |_, tallies| {
        for (at, tally) in tallies {
            all[at].files += tally.files;
            all[at].not_read += tally.not_read;
            all[at].held += tally.held;
            all[at].unheld.extend(tally.unheld);
            all[at].failed.extend(tally.failed);
        }
        ControlFlow::Continue(())
    });
    all
}

/// The report.
pub fn render(known: &[Known], all: &[Tally]) -> String {
    let mut text = String::from(
        "| Format | Field | Files | Not read | Fields that hold | That do not |\n\
         |---|---|---:|---:|---:|---:|\n",
    );
    for (one, tally) in known.iter().zip(all) {
        let (format, at, files) = (&one.format, one.at(), tally.files);
        let (not_read, held, unheld) = (tally.not_read, tally.held, tally.unheld.len());
        let _ = writeln!(
            text,
            "| {format} | {at} | {files} | {not_read} | {held} | {unheld} |"
        );
    }
    let formats: BTreeSet<&str> = known.iter().map(|one| &one.format[..]).collect();
    let none = all.iter().filter(|tally| tally.held == 0).count();
    let _ = writeln!(
        text,
        "\n{} lines, of {} formats; held by no file: {none}",
        known.len(),
        formats.len()
    );
    let unheld: Vec<&String> = all.iter().flat_map(|one| &one.unheld).collect();
    let failed: Vec<&String> = all.iter().flat_map(|one| &one.failed).collect();
    for (title, of) in [("Does not hold", unheld), ("Not looked at", failed)] {
        let _ = writeln!(text, "\n{title}: {}", of.len());
        for one in of.iter().take(TOLD) {
            let _ = writeln!(text, "- {one}");
        }
        if of.len() > TOLD {
            let _ = writeln!(text, "- and {} more", of.len() - TOLD);
        }
    }
    text
}

/// How many are told of each.
const TOLD: usize = 40;
