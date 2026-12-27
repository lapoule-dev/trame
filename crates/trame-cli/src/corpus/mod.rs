//! `trame corpus`: the files the manifest names, in a store outside git.
//!
//! ```sh
//! trame corpus fetch MANIFEST STORE
//! trame corpus check MANIFEST STORE
//! trame corpus list MANIFEST
//! trame corpus read [-I DIRECTORY]... MANIFEST STORE DESCRIPTIONS
//! trame corpus write [--elements] MANIFEST STORE DESCRIPTIONS SEED COUNT
//! trame corpus make MANIFEST STORE DESCRIPTIONS
//! trame corpus each MANIFEST STORE DESCRIPTIONS
//! trame corpus relations MANIFEST STORE DESCRIPTIONS
//! trame corpus times MANIFEST STORE DESCRIPTIONS MILLISECONDS
//! ```
//!
//! `fetch` puts in the store the files it does not hold, or holds wrong,
//! from their source repositories, with the `git` command. `check` says
//! which files are missing or differ. `list` gives the types and how many
//! files each has. A line of the manifest may name a part of a file
//! ([`manifest`]): the store holds the part as it holds a file, and `fetch`
//! reads a file once for all the lines that take a part of it.
//!
//! `read` reads every file the manifest names with the description of its
//! type, the file of that name under DESCRIPTIONS, with the reference engine
//! and with compiled code, and writes a report in Markdown (see
//! [`read`]). A type that has no description there and that
//! the model knows as text is read with the structure of the model. A
//! directory given with `-I` is one where an import that starts with `/`
//! is looked for before DESCRIPTIONS, as for the commands of `trame-ksy`
//! and for `suite` ([`args`]).
//!
//! `write` writes each file back with no change, then with COUNT changes drawn
//! at random from SEED, one at a time, and says what that gave
//! ([`written`]). With `--elements`, first, a change takes an
//! element out of a list, or puts a copy of one in it
//! ([`swapped`]). It ends with 1 when something is wrong.
//!
//! `make` makes each file again from its values alone, and says which have the
//! bytes that they had ([`made`]). It ends with 1 when one was
//! not made, or has other bytes than those that no value says.
//!
//! `each` reads each file element by element, in pieces, when the format can
//! be read so ([`each`]). It ends with 1 when the elements are
//! not those of the whole file.
//!
//! `relations` holds each line of `formats/relations.tsv` to the files of its
//! format, and says how many fields are what it says
//! ([`relations`]). It ends with 1 when no file holds a line, or
//! when something could not be looked at.
//!
//! `times` reads each file and makes it again, each for so many milliseconds,
//! and gives the best times ([`times`]).
//!
//! They write to standard output, and what failed to standard error. They
//! end with 0 when all went well (for `check`, every file is there and
//! right; for `read`, both engines read every file and agree, whether or not
//! it matches its description), with 1 when a file did not, and with 2 when
//! nothing was run: arguments that make no command, a manifest that cannot
//! be read, or for `read` a DESCRIPTIONS that is not a directory or a
//! directory given with `-I` that cannot be listed.

pub mod args;
pub mod each;
pub mod made;
pub mod manifest;
pub mod read;
pub mod relations;
pub mod store;
pub mod swapped;
pub mod times;
pub mod written;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use manifest::Entry;
use store::State;
use trame_ksy::gallery;
use trame_ksy::relations::table;

const USAGE: &str = "\
usage: trame corpus fetch MANIFEST STORE
       trame corpus check MANIFEST STORE
       trame corpus list MANIFEST
       trame corpus read [-I DIRECTORY]... MANIFEST STORE DESCRIPTIONS
       trame corpus write [--elements] MANIFEST STORE DESCRIPTIONS SEED COUNT
       trame corpus make MANIFEST STORE DESCRIPTIONS
       trame corpus each MANIFEST STORE DESCRIPTIONS
       trame corpus relations MANIFEST STORE DESCRIPTIONS
       trame corpus times MANIFEST STORE DESCRIPTIONS MILLISECONDS

fetch   puts in STORE the files MANIFEST names that it does not hold
check   says which files are missing from STORE or differ
list    the types of MANIFEST with their number of files
read    reads each file of STORE with the description of its type, found
        under DESCRIPTIONS, with both engines, and reports in Markdown;
        text that the model knows needs no description; an import that
        starts with / is looked for in each DIRECTORY, then in DESCRIPTIONS
write   writes each file back with no change, then with COUNT changes drawn
        from SEED, and reports in Markdown; with --elements, elements of
        lists go, come and are copied, in place of other values
make    makes each file again from its values alone, and reports in Markdown
each    reads each file element by element, as it would come from a network,
        when its format can be read so, and reports in Markdown
relations
        holds each line of formats/relations.tsv to the files of its format,
        and reports in Markdown
times   reads each file and makes it again, each for so long, and reports the
        best times of each type in Markdown
";

enum Command {
    Fetch(PathBuf),
    Check(PathBuf),
    List,
    Read {
        store: PathBuf,
        descriptions: PathBuf,
        /// The directories given with `-I`.
        dirs: Vec<PathBuf>,
    },
    Make {
        store: PathBuf,
        descriptions: PathBuf,
    },
    Each {
        store: PathBuf,
        descriptions: PathBuf,
    },
    Write {
        store: PathBuf,
        descriptions: PathBuf,
        seed: u64,
        count: usize,
        elements: bool,
    },
    Relations {
        store: PathBuf,
        descriptions: PathBuf,
    },
    Times {
        store: PathBuf,
        descriptions: PathBuf,
        long: Duration,
    },
}

fn args(given: &[OsString]) -> Option<(Command, &Path)> {
    let (dirs, others) = args::given(given)?;
    let (command, rest) = others.split_first()?;
    let (command, manifest) = match (command.to_str()?, rest) {
        ("read", [manifest, store, descriptions]) => {
            let (store, descriptions) = (store.into(), descriptions.into());
            let command = Command::Read {
                store,
                descriptions,
                dirs,
            };
            (command, manifest)
        }
        // No other command reads a description.
        _ if !dirs.is_empty() => return None,
        ("write", [given @ .., manifest, store, descriptions, seed, count]) => {
            let elements = match given {
                [] => false,
                [option] if option.to_str() == Some("--elements") => true,
                _ => return None,
            };
            let command = Command::Write {
                store: store.into(),
                descriptions: descriptions.into(),
                seed: seed.to_str()?.parse().ok()?,
                count: count.to_str()?.parse().ok()?,
                elements,
            };
            (command, manifest)
        }
        ("make", [manifest, store, descriptions]) => {
            let command = Command::Make {
                store: store.into(),
                descriptions: descriptions.into(),
            };
            (command, manifest)
        }
        ("each", [manifest, store, descriptions]) => {
            let command = Command::Each {
                store: store.into(),
                descriptions: descriptions.into(),
            };
            (command, manifest)
        }
        ("relations", [manifest, store, descriptions]) => {
            let (store, descriptions) = (store.into(), descriptions.into());
            let command = Command::Relations {
                store,
                descriptions,
            };
            (command, manifest)
        }
        ("times", [manifest, store, descriptions, long]) => {
            let command = Command::Times {
                store: store.into(),
                descriptions: descriptions.into(),
                long: Duration::from_millis(long.to_str()?.parse().ok()?),
            };
            (command, manifest)
        }
        ("fetch", [manifest, store]) => (Command::Fetch(store.into()), manifest),
        ("check", [manifest, store]) => (Command::Check(store.into()), manifest),
        ("list", [manifest]) => (Command::List, manifest),
        _ => return None,
    };
    // The argument itself, which outlives the list made of the others.
    let manifest: &OsString = manifest;
    Some((command, Path::new(manifest)))
}

/// What is told of one file, or nothing, and whether the file went well.
type Told = (Option<String>, bool);

/// How a file is named: in the store, and where it comes from.
fn names(entry: &Entry) -> (String, String) {
    let name = format!("{}/{}", entry.kind, entry.hash);
    (name, format!("{} of {}", entry.path, entry.source))
}

/// What failed of one file, to standard error.
fn failed(entry: &Entry, why: &dyn std::fmt::Display) -> Told {
    let (name, from) = names(entry);
    eprintln!("trame corpus: {name} ({from}): {why}");
    (None, false)
}

/// The line of one file that `fetch` looked at, from what the fetch gave.
fn fetched(entry: &Entry, fetched: Result<bool, store::Error>) -> Told {
    match fetched {
        Ok(true) => (Some(format!("fetched {}", names(entry).0)), true),
        Ok(false) => (None, true),
        Err(error) => failed(entry, &error),
    }
}

/// The line of one file that `check` looks at.
fn checked(store: &Path, entry: &Entry) -> Told {
    let (name, from) = names(entry);
    match store::state(store, entry) {
        Ok(State::Right) => (None, true),
        Ok(State::Missing) => (Some(format!("missing {name} ({from})")), false),
        Ok(State::Differs) => (Some(format!("differs {name} ({from})")), false),
        Err(error) => failed(entry, &error),
    }
}

/// Writes the report of `read`; says whether every file passed.
fn report(
    manifest: &Path,
    entries: &[Entry],
    store: &Path,
    descriptions: &Path,
    dirs: &[PathBuf],
    out: &mut impl Write,
) -> io::Result<bool> {
    let mut failed = |why: &str| eprintln!("trame corpus: {why}");
    let rows = read::read_from(entries, store, descriptions, dirs, &mut failed);
    // The name only: the report holds no path of this machine.
    let name = manifest.file_name().unwrap_or_default();
    let mut source = vec![format!("Manifest: `{}`", name.display())];
    source.extend(gallery::source(descriptions, None));
    source.extend(read::of_the_model(entries, descriptions));
    out.write_all(read::render(&rows, &source).as_bytes())?;
    out.flush()?;
    Ok(rows.iter().all(read::Row::passed))
}

/// Writes all the lines of a command; says whether every file went well.
fn run(command: &Command, entries: &[Entry], out: &mut impl Write) -> io::Result<bool> {
    if let Command::List = command {
        let mut types: BTreeMap<&str, usize> = BTreeMap::new();
        for entry in entries {
            *types.entry(&entry.kind).or_default() += 1;
        }
        for (kind, files) in types {
            writeln!(out, "{kind}\t{files}")?;
        }
        return Ok(true);
    }
    let told: Box<dyn Iterator<Item = Told>> = match command {
        Command::Fetch(store) => {
            let all = entries.iter().zip(store::fetch(store, entries));
            Box::new(all.map(|(entry, given)| fetched(entry, given)))
        }
        Command::Check(store) => Box::new(entries.iter().map(|entry| checked(store, entry))),
        // Not of one file at a time: see `report`.
        Command::List
        | Command::Read { .. }
        | Command::Make { .. }
        | Command::Each { .. }
        | Command::Write { .. }
        | Command::Relations { .. }
        | Command::Times { .. } => Box::new(entries.iter().map(|_| (None, true))),
    };
    let mut right = 0;
    for (line, went) in told {
        right += usize::from(went);
        if let Some(line) = line {
            writeln!(out, "{line}")?;
        }
    }
    writeln!(out, "{right} of {} files right", entries.len())?;
    Ok(right == entries.len())
}

/// Runs the command with these arguments, those after `trame corpus`.
pub fn command(given: &[OsString]) -> ExitCode {
    let Some((command, manifest)) = args(given) else {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    };
    let entries = fs::read(manifest)
        .map_err(|error| error.to_string())
        .and_then(|text| manifest::parse(&text).map_err(|error| error.to_string()));
    let entries = match entries {
        Ok(entries) => entries,
        Err(error) => {
            eprintln!("trame corpus: {}: {error}", manifest.display());
            return ExitCode::from(2);
        }
    };
    let out = &mut io::stdout().lock();
    let ran = match &command {
        Command::Read {
            store,
            descriptions,
            dirs,
        } => {
            if !descriptions.is_dir() {
                eprintln!("trame corpus: {}: not a directory", descriptions.display());
                return ExitCode::from(2);
            }
            let not_listed = |dir| Some((dir, fs::read_dir(dir).err()?));
            if let Some((dir, error)) = dirs.iter().find_map(not_listed) {
                eprintln!("trame corpus: {}: {error}", dir.display());
                return ExitCode::from(2);
            }
            report(manifest, &entries, store, descriptions, dirs, out)
        }
        Command::Make {
            store,
            descriptions,
        } => {
            let all = made::corpus(&entries, store, descriptions);
            let is_right =
                |tally: &made::Tally| tally.not_whole.is_empty() && tally.other.is_empty();
            let right = all.values().all(is_right);
            let told = out.write_all(made::render(&all).as_bytes());
            told.map(|()| right)
        }
        Command::Each {
            store,
            descriptions,
        } => {
            let all = each::corpus(&entries, store, descriptions);
            let right = all.values().all(|tally| tally.other.is_empty());
            let told = out.write_all(each::render(&all).as_bytes());
            told.map(|()| right)
        }
        Command::Write {
            store,
            descriptions,
            seed,
            count,
            elements,
        } => {
            let drawn = (*seed, *count);
            let all = written::corpus(&entries, store, descriptions, drawn, *elements);
            let right = all.values().all(|tally| tally.wrong.is_empty());
            let told = out.write_all(written::render(&all).as_bytes());
            told.map(|()| right)
        }
        Command::Times {
            store,
            descriptions,
            long,
        } => {
            let all = times::corpus(&entries, store, descriptions, *long);
            let told = out.write_all(times::render(&all).as_bytes());
            told.map(|()| true)
        }
        Command::Relations {
            store,
            descriptions,
        } => {
            let known = match table::known() {
                Ok(known) => known,
                Err(error) => {
                    eprintln!("trame corpus: {error}");
                    return ExitCode::from(2);
                }
            };
            let all = relations::corpus(&known, &entries, store, descriptions);
            let right = all.iter().all(|one| one.held > 0 && one.failed.is_empty());
            let told = out.write_all(relations::render(&known, &all).as_bytes());
            told.map(|()| right)
        }
        _ => run(&command, &entries, out),
    };
    match ran {
        Ok(true) => ExitCode::SUCCESS,
        _ => ExitCode::FAILURE,
    }
}
