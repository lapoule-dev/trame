//! A battery written to a directory: for each format its truth, its notes,
//! its files in a store with their manifests, what is known of each byte,
//! and its wrong files; and the files of no format.
//!
//! ```text
//! OUT/<battery>/
//!   formats.tsv          the formats written, one a line
//!   set-aside.tsv        the formats that are not, each with the reason
//!   store/               every file, as the store of the corpus holds one
//!   <format>/truth.bin   the truth, as the model stores a library
//!   <format>/truth.txt   the same in lines, for people
//!   <format>/notes.txt   family, level, seed, what is rare, what says what
//!   <format>/seen.tsv    the manifest of the files that a search may see
//!   <format>/held.tsv    the manifest of the files that are held
//!   <format>/wrong.tsv   the manifest of the files that are almost of it
//!   <format>/labels.tsv  what is known of each byte of each file
//!   none/<sort>.tsv      the manifests of the files of no format
//!   control/<sort>.tsv   the manifest of the control: text in containers
//! ```
//!
//! The same call writes the same bytes: nothing of the time, of the
//! machine or of the directory is written.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::num::NonZero;
use std::path::{Path, PathBuf};

use trame_cli::corpus::manifest::{self, Entry as Line};
use trame_cli::corpus::store;
use trame_core::hash::Hash;
use trame_core::model;

use super::format::{Format, HELD, Made, SEEN};
use super::labels;
use super::none;
use super::table::{Battery, Entry};
use super::wrong::{Sort, Wrong};

/// Where the files of a manifest come from, and under what licence: they
/// are drawn, and are the project's own.
pub const SOURCE: &str = "generated";
pub const LICENCE: &str = "MIT";

/// How many wrong files a format has at most.
pub const WRONG: usize = 100;

/// The directory of a battery under the one that is written to.
pub fn root(out: &Path, battery: Battery) -> PathBuf {
    out.join(battery.name())
}

/// The store of a battery.
pub fn store_of(out: &Path, battery: Battery) -> PathBuf {
    root(out, battery).join("store")
}

/// The type of the files of a format in the manifests.
pub fn kind(format: &str) -> String {
    format!("battery/{format}")
}

fn line(kind: &str, seed: u64, path: String, bytes: &[u8]) -> Line {
    Line {
        kind: kind.into(),
        source: SOURCE.into(),
        // What a commit is to a file that was fetched, a seed is to one
        // that was drawn.
        commit: format!("{seed:040x}"),
        path,
        licence: LICENCE.into(),
        size: bytes.len() as u64,
        hash: Hash::of(bytes),
    }
}

/// A manifest of these lines, as the corpus reads one.
pub fn manifest_of(lines: &[Line]) -> String {
    let mut text = format!("{}\n", manifest::HEADER);
    for one in lines {
        let Line {
            kind,
            source,
            commit,
            path,
            licence,
            size,
            hash,
        } = one;
        let _ = writeln!(
            text,
            "{kind}\t{source}\t{commit}\t{path}\t{licence}\t{size}\t{hash}"
        );
    }
    text
}

fn put(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let told = |error: std::io::Error| format!("{}: {error}", path.display());
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(told)?;
    }
    fs::write(path, bytes).map_err(told)
}

/// Puts files in the store and gives their manifest.
fn stored(store: &Path, lines: Vec<(Line, &[u8])>) -> Result<String, String> {
    for (line, bytes) in &lines {
        put(&store::place(store, line), bytes)?;
    }
    let lines: Vec<Line> = lines.into_iter().map(|(line, _)| line).collect();
    Ok(manifest_of(&lines))
}

/// What was written of a format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Told {
    pub name: String,
    pub family: &'static str,
    pub level: u8,
    pub seed: u64,
    pub by_writer: bool,
    /// The sizes of its files: the least, the median and the most.
    pub sizes: (usize, usize, usize),
    /// How many of its files are between 100 bytes and 8 KiB.
    pub usual: usize,
    /// Its wrong files, by the sort of their change.
    pub wrong: BTreeMap<&'static str, usize>,
    pub rare: Vec<String>,
    pub notes: Vec<String>,
}

/// What was written of a battery.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Written {
    pub formats: Vec<Told>,
    /// The formats that are not written, each with the reason: a file of
    /// it is a fault, or it cannot be drawn.
    pub set_aside: Vec<(String, String)>,
    /// How many files of no format were written.
    pub none: usize,
    /// How many files of the control: text in its containers.
    pub control: usize,
}

/// The notes of a format, in lines.
fn notes(format: &Format, battery: Battery, files: &[Made], wrong: &[Wrong]) -> String {
    let mut text = String::new();
    let mut say = |name: &str, value: String| {
        let _ = writeln!(text, "{name}: {value}");
    };
    say("format", format.name.clone());
    say("battery", battery.name().into());
    say("family", format.family.name().into());
    say("level", format.level.to_string());
    say("seed", format!("{:#x}", format.seed));
    say("made of", format.notes.join("; "));
    say(
        "written by the writer alone",
        match format.by_writer {
            true => "yes".into(),
            false => format!(
                "no: the battery encodes the bytes of {}",
                format.coded.join(", ")
            ),
        },
    );
    if !format.again.is_empty() {
        say(
            "read again in sequence, and not given to the writer",
            format.again.join(", "),
        );
    }
    let rare = |from: usize, to: usize| {
        let all: Vec<String> = (from..to.min(files.len()))
            .filter(|index| format.is_rare(*index))
            .map(|index| (index - from).to_string())
            .collect();
        all.join(", ")
    };
    if !format.rare.is_empty() {
        say(
            "rare, in about 1 file of 100 and none of the first 20",
            format.rare.join("; "),
        );
        say("files seen that have it", rare(0, SEEN));
        say("files held that have it", rare(SEEN, SEEN + HELD));
    }
    say(
        "files",
        format!(
            "{} seen, {} held",
            SEEN.min(files.len()),
            files.len().saturating_sub(SEEN)
        ),
    );
    let mut sorts = String::new();
    for sort in Sort::ALL {
        let count = wrong.iter().filter(|one| one.sort == sort).count();
        let _ = write!(sorts, " {} {count}", sort.name());
    }
    say("wrong files", format!("{}:{sorts}", wrong.len()));
    let _ = writeln!(text, "what says what:");
    for (says, field, of) in &format.relations {
        let _ = writeln!(text, "  {field} says the {} of {of}", says.name());
    }
    let _ = writeln!(text, "what a field is for:");
    for (field, role) in &format.roles {
        let _ = writeln!(text, "  {field}: {}", role.name());
    }
    text
}

/// Writes one format under the directory of a battery, or says why it is
/// set aside and writes nothing of it: a file of it is a fault.
pub fn one(
    root: &Path,
    battery: Battery,
    format: &Format,
    threads: NonZero<usize>,
) -> Result<Told, String> {
    let made = format.files(SEEN + HELD, threads);
    let faults: Vec<String> = made
        .iter()
        .enumerate()
        .filter_map(|(index, one)| Some(format!("file {index}: {}", one.as_ref().err()?)))
        .collect();
    if let Some(first) = faults.first() {
        return Err(format!("{} files are faults; {first}", faults.len()));
    }
    let files: Vec<Made> = made.into_iter().flatten().collect();
    let tags = format.tags(&files);
    let wrong = format.wrong(&files[SEEN..], &tags, WRONG);
    let (store, kind) = (root.join("store"), kind(&format.name));
    let here = root.join(&format.name);
    let named = |from: usize, to: usize, set: &str| -> Vec<(Line, &[u8])> {
        let files = files[from..to].iter().enumerate();
        files
            .map(|(index, file)| {
                let path = format!("{set}/{index:03}");
                (line(&kind, format.seed, path, &file.bytes), &file.bytes[..])
            })
            .collect()
    };
    put(
        &here.join("seen.tsv"),
        stored(&store, named(0, SEEN, "seen"))?.as_bytes(),
    )?;
    put(
        &here.join("held.tsv"),
        stored(&store, named(SEEN, SEEN + HELD, "held"))?.as_bytes(),
    )?;
    let almost: Vec<(Line, &[u8])> = wrong
        .iter()
        .enumerate()
        .map(|(index, one)| {
            let path = format!(
                "wrong/{}/{index:03}-of-held-{:03}",
                one.sort.name(),
                one.from
            );
            (line(&kind, format.seed, path, &one.bytes), &one.bytes[..])
        })
        .collect();
    put(&here.join("wrong.tsv"), stored(&store, almost)?.as_bytes())?;
    put(
        &here.join("truth.bin"),
        &model::store::to_bytes(&format.truth),
    )?;
    put(
        &here.join("truth.txt"),
        trame_search::outline(&format.truth).as_bytes(),
    )?;
    put(
        &here.join("notes.txt"),
        notes(format, battery, &files, &wrong).as_bytes(),
    )?;
    let mut known = String::new();
    for (index, file) in files.iter().enumerate() {
        let (set, place) = match index < SEEN {
            true => ("seen", index),
            false => ("held", index - SEEN),
        };
        let _ = writeln!(known, "# {set}/{place:03}\t{}", Hash::of(&file.bytes));
        known.push_str(&labels::written(&format.labels(&file.bytes, &file.leaves)));
    }
    put(&here.join("labels.tsv"), known.as_bytes())?;
    let mut sizes: Vec<usize> = files.iter().map(|file| file.bytes.len()).collect();
    sizes.sort_unstable();
    let usual = sizes.iter().filter(|size| (100..=8 << 10).contains(*size));
    Ok(Told {
        name: format.name.clone(),
        family: format.family.name(),
        level: format.level,
        seed: format.seed,
        by_writer: format.by_writer,
        usual: usual.count(),
        sizes: (sizes[0], sizes[sizes.len() / 2], sizes[sizes.len() - 1]),
        wrong: Sort::ALL
            .into_iter()
            .map(|sort| {
                let of_sort = wrong.iter().filter(|one| one.sort == sort);
                (sort.name(), of_sort.count())
            })
            .collect(),
        rare: format.rare.clone(),
        notes: format.notes.clone(),
    })
}

/// The first line of the list of the formats written.
pub const FORMATS: &str = "format\tfamily\tlevel\tseed\twriter\tseen\theld\twrong";

/// Where the manifest of a sort of files of no format, or of the control,
/// is in a battery that was written.
pub fn none_manifest(root: &Path, sort: none::Sort) -> PathBuf {
    root.join(sort.place()).join(format!("{}.tsv", sort.name()))
}

/// Writes the files of no format of a battery in its store, and those of
/// the control, with their manifests, and gives how many each are.
pub fn none_files(root: &Path, battery: Battery) -> Result<(usize, usize), String> {
    let (mut none, mut control) = (0, 0);
    for sort in none::Sort::ALL {
        let files = none::files(battery.seed(), sort);
        let kind = format!("{}/{}", sort.place(), sort.name());
        let lines = files.iter().enumerate().map(|(index, file)| {
            let path = format!("{}/{index:03}", sort.name());
            (line(&kind, battery.seed(), path, file), &file[..])
        });
        let text = stored(&root.join("store"), lines.collect())?;
        put(&none_manifest(root, sort), text.as_bytes())?;
        match sort.is_control() {
            true => control += files.len(),
            false => none += files.len(),
        }
    }
    Ok((none, control))
}

/// Writes a battery under a directory: all of it, or one format alone when
/// one is named, and then no file of no format.
pub fn write(
    out: &Path,
    battery: Battery,
    only: Option<&str>,
    threads: NonZero<usize>,
) -> Result<Written, String> {
    write_entries(out, battery, &battery.entries(), only, threads)
}

/// [`write`], for formats that are given.
pub fn write_entries(
    out: &Path,
    battery: Battery,
    entries: &[Entry],
    only: Option<&str>,
    threads: NonZero<usize>,
) -> Result<Written, String> {
    let root = root(out, battery);
    if let Some(only) = only
        && !entries.iter().any(|entry| entry.name() == only)
    {
        return Err(format!("{only}: no such format in the battery"));
    }
    let mut written = Written::default();
    for entry in entries {
        if only.is_some_and(|only| only != entry.name()) {
            continue;
        }
        let format = entry.format().map_err(|why| why.to_string());
        match format.and_then(|format| one(&root, battery, &format, threads)) {
            Ok(told) => written.formats.push(told),
            Err(why) => written.set_aside.push((entry.name(), why)),
        }
    }
    let mut formats = format!("{FORMATS}\n");
    for told in &written.formats {
        let wrong: usize = told.wrong.values().sum();
        let writer = if told.by_writer {
            "writer"
        } else {
            "writer and battery"
        };
        let Told {
            name,
            family,
            level,
            seed,
            ..
        } = told;
        let _ = writeln!(
            formats,
            "{name}\t{family}\t{level}\t{seed:#x}\t{writer}\t{SEEN}\t{HELD}\t{wrong}"
        );
    }
    put(&root.join("formats.tsv"), formats.as_bytes())?;
    let mut aside = "format\treason\n".to_string();
    for (name, why) in &written.set_aside {
        let _ = writeln!(aside, "{name}\t{}", why.replace(['\t', '\n'], " "));
    }
    put(&root.join("set-aside.tsv"), aside.as_bytes())?;
    if only.is_none() {
        (written.none, written.control) = none_files(&root, battery)?;
    }
    Ok(written)
}

impl Written {
    /// What was written, in a few lines and a table of the formats.
    pub fn told(&self, battery: Battery) -> String {
        let mut text = String::new();
        if battery == Battery::Sealed {
            let _ = writeln!(text, "The sealed battery was opened.");
            let _ = writeln!(text);
        }
        let files = self.formats.len() * (SEEN + HELD);
        let wrong: usize = (self.formats.iter())
            .map(|told| told.wrong.values().sum::<usize>())
            .sum();
        let usual: usize = self.formats.iter().map(|told| told.usual).sum();
        let _ = writeln!(
            text,
            "Battery: {} (seed {:#x})",
            battery.name(),
            battery.seed()
        );
        let _ = writeln!(
            text,
            "Formats: {} written, {} set aside",
            self.formats.len(),
            self.set_aside.len()
        );
        let _ = writeln!(
            text,
            "Files of the formats: {files} ({SEEN} seen and {HELD} held each), every one possible; {usual} of them between 100 bytes and 8 KiB"
        );
        let _ = writeln!(text, "Wrong files: {wrong}");
        let _ = writeln!(text, "Files of no format: {}", self.none);
        let _ = writeln!(
            text,
            "Files of the control, text in its containers: {}",
            self.control
        );
        for (name, why) in &self.set_aside {
            let _ = writeln!(text, "Set aside: {name}: {why}");
        }
        if battery == Battery::Sealed {
            return text;
        }
        let _ = writeln!(text);
        let _ = writeln!(
            text,
            "| Format | Family | Level | Seed | Written by | Bytes, least | median | most | Wrong files | Rare | Made of |"
        );
        let _ = writeln!(text, "|---|---|---|---|---|---|---|---|---|---|---|");
        for told in &self.formats {
            let wrong: usize = told.wrong.values().sum();
            let _ = writeln!(
                text,
                "| {} | {} | {} | {:#x} | {} | {} | {} | {} | {wrong} | {} | {} |",
                told.name,
                told.family,
                told.level,
                told.seed,
                if told.by_writer {
                    "writer"
                } else {
                    "writer and battery"
                },
                told.sizes.0,
                told.sizes.1,
                told.sizes.2,
                told.rare.join("; "),
                told.notes.join("; "),
            );
        }
        text
    }
}
