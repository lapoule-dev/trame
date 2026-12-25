//! The files of the corpus read with the description of their type, by the
//! reference engine and by compiled code, and what that gave as a Markdown
//! report.
//!
//! The description of a type is the file of that name in a directory of
//! descriptions, which is also where its imports that start with `/` are
//! read from. A description is lowered and compiled once per type, when the
//! first file of the type is there to be read.
//!
//! Other directories may be given, where those imports are looked for
//! first ([`read_from`]): they are those a command takes with `-I`.
//!
//! A type that has no description there may be one that the model knows as
//! text ([`text`]): its files are then read with the structure the model
//! holds for that syntax, lowered and compiled as a description is, and
//! they stand in the same tables and counts as the others.
//!
//! For a file that does not match, the report says where the reference
//! engine stopped and why ([`Parser::explain`]); for one that matches, how
//! many of its bytes are given to a field ([`given`]), and how many
//! instances were left out of it ([`Left`]): those that cannot be read in
//! the file and that nothing asks for. A file read to its end with
//! instances left out is counted apart from one read with none.
//!
//! The report holds no time, no date and no absolute path: the same corpus
//! and descriptions give the same bytes.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};

use trame_cli::{Does, Engine, Error, Failed, LeftOut, NotGiven, Parser};
use trame_core::lower::NEEDS_VALUES;
use trame_core::model::{Library, known};
use trame_core::plan;
use trame_ksy::check::Refused;

use crate::manifest::Entry;
use crate::store::{self, State};

/// The largest file whose data is written out with both engines and
/// compared.
pub const DATA_LIMIT: u64 = 1 << 20;

/// What `check` gave for one file with one engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The description reads every byte.
    Whole,
    /// The description reads this many bytes, fewer than the file holds.
    Part(usize),
    /// The file is not what the description says.
    NoMatch,
    /// The engine stopped before it could tell.
    GaveUp(String),
    NotRun(NotRun),
}

impl Outcome {
    /// What the engine said about a file of `size` bytes.
    pub fn of(checked: Result<Option<usize>, plan::Error>, size: u64) -> Outcome {
        match checked {
            Ok(Some(read)) if read as u64 == size => Outcome::Whole,
            Ok(Some(read)) => Outcome::Part(read),
            Ok(None) => Outcome::NoMatch,
            Err(error) => Outcome::GaveUp(error.to_string()),
        }
    }

    /// Whether the engine ran to an answer, or to giving up.
    fn ran(&self) -> bool {
        !matches!(self, Outcome::NotRun(_))
    }

    /// Whether the engine told what the file is to the description.
    fn answered(&self) -> bool {
        matches!(self, Outcome::Whole | Outcome::Part(_) | Outcome::NoMatch)
    }

    fn matches(&self) -> bool {
        matches!(self, Outcome::Whole | Outcome::Part(_))
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Outcome::Whole => f.write_str("whole"),
            Outcome::Part(read) => write!(f, "part: {read}"),
            Outcome::NoMatch => f.write_str("no match"),
            Outcome::GaveUp(why) => write!(f, "gave up: {why}"),
            Outcome::NotRun(why) => write!(f, "not run: {why}"),
        }
    }
}

/// Why an engine was not run on a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotRun {
    /// The store does not hold the file.
    Missing,
    /// The store holds something else than the manifest says.
    Differs,
    /// The file of the store could not be read.
    Unreadable(String),
    NoDescription,
    /// The description, or one it imports, could not be read.
    BadDescription(String),
    /// What the lowering cannot say yet, each construct once.
    Refused(Vec<String>),
    NotCompiled(String),
}

impl fmt::Display for NotRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NotRun::Missing => f.write_str("file missing from the store"),
            NotRun::Differs => f.write_str("file differs from the manifest"),
            NotRun::Unreadable(why) => write!(f, "file not readable: {why}"),
            NotRun::NoDescription => f.write_str("description missing"),
            NotRun::BadDescription(why) => write!(f, "description unreadable: {why}"),
            NotRun::Refused(constructs) => {
                write!(f, "description refused: {}", constructs.join(", "))
            }
            NotRun::NotCompiled(why) => write!(f, "not compiled: {why}"),
        }
    }
}

/// How the data of a file stands between the two engines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Data {
    /// Not asked for: neither engine says the file matches.
    NotAsked,
    /// The file is larger than [`DATA_LIMIT`].
    TooLarge,
    Same,
    Differs,
    /// Both engines say the same, and it is not data.
    NotGiven(String),
}

/// What `parse` gave with one engine.
pub type Parsed = Result<Option<(usize, String)>, Failed>;

impl Data {
    pub fn compare(reference: &Parsed, compiled: &Parsed) -> Data {
        if reference != compiled {
            return Data::Differs;
        }
        match reference {
            Ok(Some(_)) => Data::Same,
            Ok(None) => Data::NotGiven("no match".into()),
            Err(error) => Data::NotGiven(error.to_string()),
        }
    }
}

impl fmt::Display for Data {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Data::NotAsked => f.write_str("-"),
            Data::TooLarge => f.write_str("over 1 MiB"),
            Data::Same => f.write_str("same"),
            Data::Differs => f.write_str("differs"),
            Data::NotGiven(why) => write!(f, "none: {why}"),
        }
    }
}

/// The instances left out of a file, between the two engines.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Left {
    /// Not asked: the engines do not both say that the file matches.
    NotTold,
    /// Every run of the file leaves out the same instances: this many.
    Same(usize),
    /// Two runs do not leave out the same.
    Differs,
    /// No run could tell: the file was checked by the plan that records
    /// nothing, the engine having given up on the one that does.
    NotKnown(String),
}

/// What one run of a file that matches left out, or why it does not tell.
pub type Told = Result<Vec<LeftOut>, String>;

impl Left {
    /// What the runs of a file that matches left out: the two engines
    /// checking, and writing the data when they did. Those that tell must
    /// tell the same.
    pub fn compare(runs: &[Told]) -> Left {
        let mut told = runs.iter().flatten();
        match (told.next(), runs.first()) {
            (Some(first), _) if told.all(|run| run == first) => Left::Same(first.len()),
            (Some(_), _) => Left::Differs,
            (None, Some(Err(why))) => Left::NotKnown(why.clone()),
            (None, _) => Left::NotTold,
        }
    }

    /// Whether instances were left out, the same by every run.
    fn some(&self) -> bool {
        matches!(self, Left::Same(1..))
    }
}

impl fmt::Display for Left {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Left::NotTold => f.write_str("-"),
            Left::Same(count) => write!(f, "{count}"),
            Left::Differs => f.write_str("differs"),
            Left::NotKnown(why) => write!(f, "not told: {why}"),
        }
    }
}

/// What reading one file of the manifest gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub kind: String,
    /// Where the file is in its source.
    pub path: String,
    pub size: u64,
    pub reference: Outcome,
    pub compiled: Outcome,
    pub data: Data,
    /// The instances left out of this file. Not those the parser of the
    /// type reads in no file: see `unread`.
    pub left_out: Left,
    /// How many instances the parser of the type leaves unread, when there
    /// is a parser.
    pub unread: Option<usize>,
    /// For a file that does not match, where the reference engine stopped
    /// and why.
    pub why: Option<String>,
    /// For a file that matches and is at most [`DATA_LIMIT`], how many of
    /// its bytes are given to a field.
    pub given: Option<u64>,
}

/// How many bytes are given to a field: those covered by at least one field
/// that holds no other, each counted once, wherever it was read. Bytes that
/// a run decoded are given when a field is found in what they decode to and
/// every byte of that is given: none of them alone is the byte of a field.
pub fn given(parsed: &plan::Parsed) -> u64 {
    given_where(parsed, |_| false)
}

/// As [`given`], with the fields that are one value whatever they hold: a
/// text that has escapes in it is given all its bytes.
pub fn given_where(parsed: &plan::Parsed, one_value: impl Fn(u32) -> bool) -> u64 {
    let mut leaves = Vec::new();
    let mut spans = parsed.spans.iter();
    while let Some(span) = spans.next() {
        if span.inside == 0 {
            leaves.push((span.start, span.end));
        } else if one_value(span.field) {
            leaves.push((span.start, span.end));
            spans.nth(span.inside as usize - 1);
        }
    }
    leaves.sort_unstable();
    // The bytes of the file come before every stream, and a stream after
    // the one its bytes were decoded from: the last one first.
    let streams = &parsed.streams;
    let file = streams.first().map_or(leaves.len(), |first| {
        leaves.partition_point(|&(start, _)| start < first.start)
    });
    let mut decoded = vec![Vec::new(); streams.len()];
    let mut read = leaves[..file].to_vec();
    for (index, stream) in streams.iter().enumerate().rev() {
        let end = stream.start + stream.bytes.len() as u64;
        let from = leaves.partition_point(|&(start, _)| start < stream.start);
        let to = leaves.partition_point(|&(start, _)| start <= end);
        let mut found = std::mem::take(&mut decoded[index]);
        found.extend_from_slice(&leaves[from..to]);
        if found.is_empty() || covered(found) != end - stream.start {
            continue;
        }
        let whole = (stream.read.start, stream.read.end);
        let holder = streams.partition_point(|other| other.start <= whole.0);
        match holder.checked_sub(1) {
            Some(holder) => decoded[holder].push(whole),
            None => read.push(whole),
        }
    }
    covered(read)
}

/// How many places these ranges cover, each counted once.
fn covered(mut ranges: Vec<(u64, u64)>) -> u64 {
    ranges.sort_unstable();
    let (mut count, mut reached) = (0, 0);
    for (start, end) in ranges {
        count += end.saturating_sub(start.max(reached));
        reached = reached.max(end);
    }
    count
}

impl Row {
    /// Whether the two engines gave the same, when both ran.
    pub fn agree(&self) -> Option<bool> {
        (self.reference.ran() && self.compiled.ran()).then(|| self.reference == self.compiled)
    }

    /// Whether the engines gave two answers somewhere.
    fn disagree(&self) -> bool {
        self.agree() == Some(false) || self.data == Data::Differs || self.left_out == Left::Differs
    }

    /// Whether both engines read the file and agree on it. A file that does
    /// not match the description is read.
    pub fn passed(&self) -> bool {
        self.reference.answered()
            && self.compiled.answered()
            && !self.disagree()
            && !matches!(self.data, Data::NotGiven(_))
    }
}

/// The structure that the model holds for a type of text, with its name
/// there ([`known::all`]): JSON, the block style of YAML, and lines of
/// printable ASCII for plain text. Nothing for any other type, of text or
/// not: the model has no structure for it.
pub fn text(kind: &str) -> Option<(&'static str, Library)> {
    Some(match kind {
        "text/json" => ("json", known::json()),
        "text/plain" => ("lines", known::lines()),
        "text/yaml" => ("yaml", known::yaml()),
        _ => return None,
    })
}

/// Whether a type has a description: the file of its name.
fn described(descriptions: &Path, kind: &str) -> bool {
    descriptions.join(kind).is_file()
}

/// The line of the report that names the types read with a structure of
/// the model, in the order the manifest first names them: those that have
/// no description and that the model knows as text. Nothing when there is
/// none.
pub fn of_the_model(entries: &[Entry], descriptions: &Path) -> Option<String> {
    let mut seen = BTreeSet::new();
    let kinds = entries.iter().map(|entry| entry.kind.as_str());
    let kinds = kinds.filter(|kind| seen.insert(*kind) && !described(descriptions, kind));
    let named = kinds.filter_map(|kind| Some(format!("`{kind}` (`{}`)", text(kind)?.0)));
    let named: Vec<String> = named.collect();
    (!named.is_empty()).then(|| {
        let named = named.join(", ");
        format!("Types with no description, read with a structure of the model: {named}")
    })
}

/// The parser of a type with one engine. A description says what its type
/// is; without one, the model does for the text it knows. What a
/// description imports with a path that starts with `/` is looked for in
/// `dirs`, in their order, then in the directory of the descriptions.
fn parser(
    descriptions: &Path,
    dirs: &[PathBuf],
    kind: &str,
    engine: Engine,
) -> Result<Parser, NotRun> {
    let file = descriptions.join(kind);
    let parser = match described(descriptions, kind) {
        true => {
            let mut from: Vec<&Path> = dirs.iter().map(PathBuf::as_path).collect();
            from.push(descriptions);
            Parser::load_format(&file, &from, engine)
        }
        false => match text(kind) {
            Some((_, library)) => Parser::new(&library, engine),
            None => return Err(NotRun::NoDescription),
        },
    };
    parser.map_err(|error| refusal(descriptions, error))
}

/// The two parsers of a type, each or why it is not there.
pub struct Parsers {
    pub reference: Result<Parser, NotRun>,
    pub compiled: Result<Parser, NotRun>,
}

impl Parsers {
    /// Those of the type of this name, with the descriptions of a
    /// directory.
    pub fn new(descriptions: &Path, kind: &str) -> Parsers {
        Parsers::from(descriptions, &[], kind)
    }

    /// As [`Parsers::new`], with directories where an import that starts
    /// with `/` is looked for before the directory of the descriptions, in
    /// the order given.
    pub fn from(descriptions: &Path, dirs: &[PathBuf], kind: &str) -> Parsers {
        Parsers {
            reference: parser(descriptions, dirs, kind, Engine::Reference),
            compiled: parser(descriptions, dirs, kind, Engine::Compiled),
        }
    }
}

/// The functions that a parser was not given, each once, named as what
/// stands in the way of a description is.
pub(crate) fn not_given(missing: Vec<NotGiven>) -> Vec<String> {
    let name = |one: NotGiven| match one.does {
        Does::Decodes => format!("process/function that is not given: {}", one.function),
        Does::Reads => format!("type/not defined, nor given: {}", one.function),
    };
    let once: BTreeSet<String> = missing.into_iter().map(name).collect();
    once.into_iter().collect()
}

/// Why a description gives no parser, without the place of the directory.
/// A file of another directory is named without the directories it is in.
fn refusal(descriptions: &Path, error: Error) -> NotRun {
    match error {
        Error::Load(error) => {
            let root = fs::canonicalize(descriptions);
            let root = root.as_deref().unwrap_or(descriptions);
            let file = error.file.strip_prefix(root).unwrap_or_else(|_| {
                let name = error.file.file_name();
                Path::new(name.unwrap_or_default())
            });
            NotRun::BadDescription(format!("{}: {}", file.display(), error.error))
        }
        Error::Faults { faults, load } => {
            let all = Refused::Faults { faults, load };
            refusal(descriptions, Error::Load(all.into()))
        }
        Error::Refused(constructs) => {
            let constructs: BTreeSet<String> =
                constructs.into_iter().map(|one| one.construct).collect();
            NotRun::Refused(constructs.into_iter().collect())
        }
        // The manifest gives no value to the first type.
        Error::Params { .. } => NotRun::Refused(vec![NEEDS_VALUES.to_string()]),
        Error::Compile(error) => NotRun::NotCompiled(error.to_string()),
        // The corpus gives none: a type that needs one is not read.
        Error::NotGiven(missing) => NotRun::Refused(not_given(missing)),
        // Only what asks for a format by its name is told these.
        error @ (Error::NotKnown(_) | Error::Carried(_)) => {
            NotRun::BadDescription(error.to_string())
        }
    }
}

/// The bytes of a file of the store, once it is what the manifest says.
fn held(store: &Path, entry: &Entry) -> Result<Vec<u8>, NotRun> {
    let unreadable = |error: std::io::Error| NotRun::Unreadable(error.to_string());
    match store::state(store, entry).map_err(unreadable)? {
        State::Right => fs::read(store::place(store, entry)).map_err(unreadable),
        State::Missing => Err(NotRun::Missing),
        State::Differs => Err(NotRun::Differs),
    }
}

/// Reads one file with the parsers of its type.
fn row(parsers: &Parsers, entry: &Entry, input: &[u8]) -> Row {
    let size = input.len() as u64;
    // What each run of a file that matches left out.
    let mut left = Vec::new();
    let mut check = |parser: &Result<Parser, NotRun>| match parser {
        Ok(parser) => {
            let (checked, told) = match parser.check_told(input) {
                Ok(Some(checked)) => (Ok(Some(checked.end)), Some(checked.left_out)),
                Ok(None) => (Ok(None), None),
                Err(error) => (Err(error), None),
            };
            left.extend(told.map(|told| told.map_err(|error| error.to_string())));
            Outcome::of(checked, size)
        }
        Err(why) => Outcome::NotRun(why.clone()),
    };
    let reference = check(&parsers.reference);
    let compiled = check(&parsers.compiled);
    let data = match (&parsers.reference, &parsers.compiled) {
        (Ok(one), Ok(other)) if reference.matches() || compiled.matches() => {
            match size <= DATA_LIMIT {
                true => {
                    // Writing the data records every field, and checking
                    // few: both must leave out the same.
                    let mut parse = |parser: &Parser| {
                        let data = parser.data(input)?;
                        Ok(data.map(|data| {
                            left.push(Ok(data.left_out));
                            (data.end, data.json)
                        }))
                    };
                    Data::compare(&parse(one), &parse(other))
                }
                false => Data::TooLarge,
            }
        }
        _ => Data::NotAsked,
    };
    let left_out = match reference.matches() && compiled.matches() {
        true => Left::compare(&left),
        false => Left::NotTold,
    };
    let why = match &parsers.reference {
        Ok(parser) if reference == Outcome::NoMatch => Some(match parser.explain(input) {
            Ok(why) => why.map_or_else(|| "it matches".into(), |why| why.to_string()),
            Err(error) => format!("not told: {error}"),
        }),
        _ => None,
    };
    let given = match &parsers.reference {
        Ok(parser) if reference.matches() && size <= DATA_LIMIT => {
            let parsed = parser.fields(input).ok().flatten();
            parsed.map(|parsed| given_where(&parsed, |field| parser.is_one_text(field)))
        }
        _ => None,
    };
    let unread = parsers
        .reference
        .as_ref()
        .ok()
        .map(|one| one.unread().len());
    Row {
        kind: entry.kind.clone(),
        path: entry.path.clone(),
        size: entry.size,
        reference,
        compiled,
        data,
        left_out,
        unread,
        why,
        given,
    }
}

/// Reads every file the manifest names, in its order. `failed` is told of
/// each thing that keeps the whole from passing: a description once, a file
/// each time.
pub fn read(
    entries: &[Entry],
    store: &Path,
    descriptions: &Path,
    failed: &mut dyn FnMut(&str),
) -> Vec<Row> {
    read_from(entries, store, descriptions, &[], failed)
}

/// As [`read`], with directories where an import that starts with `/` is
/// looked for before the directory of the descriptions, in the order given.
pub fn read_from(
    entries: &[Entry],
    store: &Path,
    descriptions: &Path,
    dirs: &[PathBuf],
    failed: &mut dyn FnMut(&str),
) -> Vec<Row> {
    let mut types: HashMap<&str, Parsers> = HashMap::new();
    let mut rows = Vec::new();
    for entry in entries {
        let name = format!(
            "{}/{} ({} of {})",
            entry.kind, entry.hash, entry.path, entry.source
        );
        let input = match held(store, entry) {
            Ok(input) => input,
            Err(why) => {
                failed(&format!("{name}: {why}"));
                rows.push(Row {
                    kind: entry.kind.clone(),
                    path: entry.path.clone(),
                    size: entry.size,
                    reference: Outcome::NotRun(why.clone()),
                    compiled: Outcome::NotRun(why),
                    data: Data::NotAsked,
                    left_out: Left::NotTold,
                    unread: None,
                    why: None,
                    given: None,
                });
                continue;
            }
        };
        let parsers = types.entry(&entry.kind).or_insert_with(|| {
            let parsers = Parsers::from(descriptions, dirs, &entry.kind);
            let one = parsers.reference.as_ref().err();
            let other = parsers.compiled.as_ref().err();
            if let Some(why) = one.or(other) {
                failed(&format!("{}: {why}", entry.kind));
            }
            parsers
        });
        let row = row(parsers, entry, &input);
        // What stopped a parser was said with its type.
        if !row.passed() && row.reference.ran() && row.compiled.ran() {
            let (reference, compiled, data) = (&row.reference, &row.compiled, &row.data);
            let left = match row.left_out {
                Left::Differs => "; instances left out differ",
                _ => "",
            };
            failed(&format!(
                "{name}: reference {reference}; compiled {compiled}; data {data}{left}"
            ));
        }
        rows.push(row);
    }
    rows
}

/// Text for a table cell.
fn plain(text: &str) -> String {
    text.replace('|', "\\|").replace(['\n', '\r'], " ")
}

/// Text for a table cell, as code.
fn code(text: &str) -> String {
    let text = plain(text);
    // A backtick inside needs a longer fence.
    if text.contains('`') {
        format!("`` {text} ``")
    } else {
        format!("`{text}`")
    }
}

/// A line of the table of totals: its title and what it counts.
type Total = (&'static str, fn(&Outcome) -> bool);

const TOTALS: [Total; 8] = [
    ("Read whole", |one| *one == Outcome::Whole),
    ("Read in part", |one| matches!(one, Outcome::Part(_))),
    ("Does not match", |one| *one == Outcome::NoMatch),
    ("Gave up", |one| matches!(one, Outcome::GaveUp(_))),
    ("Not run: file missing or differing", |one| {
        matches!(
            one,
            Outcome::NotRun(NotRun::Missing | NotRun::Differs | NotRun::Unreadable(_))
        )
    }),
    ("Not run: description missing or unreadable", |one| {
        matches!(
            one,
            Outcome::NotRun(NotRun::NoDescription | NotRun::BadDescription(_))
        )
    }),
    ("Not run: description refused", |one| {
        matches!(one, Outcome::NotRun(NotRun::Refused(_)))
    }),
    ("Not run: not compiled", |one| {
        matches!(one, Outcome::NotRun(NotRun::NotCompiled(_)))
    }),
];

const COLUMNS: &str = "\
Each file is checked by both engines. `whole`: the description reads every
byte. `part: N`: it reads N bytes, fewer than the file holds. `no match`: the
file is not what the description says. `gave up`: the engine stopped before
it could tell. `not run`: says why.

A type that has no description is read with the structure that the model
holds for it, when it is text that the model knows: the list above names
those types, when there are some. What is said of a description is then
said of that structure.

\"Agree\" says whether the two answers are the same. \"Data\" compares the
JSON the two engines write, for a file that matches and is at most 1 MiB:
`same`, `differs`, `none` with the reason when neither writes it, `-` when
there is nothing to compare.

In the table of types, a file on which the engines disagree counts under
\"Disagree\" only, and one they did not both read under \"Not read\".
\"Unread\" is the number of instances the parser of the type leaves out, `-`
when there is no parser.

An instance read at a position that cannot be read in a file, and that
nothing the file needs asks for, is left out of its data: the file matches
all the same. \"Instances left out\" lists the files where that happened,
with how many instances; a file that matches and is not there has none.
Checking and writing the data must leave out the same instances, with both
engines: `differs` when they do not, which counts as a disagreement. `not
told`: the engines gave up on the plan that says what was left out, and
checked the file with the one that does not, which is less deep. These are
not the instances of \"Unread\", which the parser reads in no file.

\"Given\" is how many bytes of a file are given to a field: those covered
by at least one field that holds no other, each counted once, wherever it
was read. Bytes that are decoded before they are read are given when every
byte they decode to is, and not at all otherwise. It is counted for a file
that matches and is at most 1 MiB, `-` otherwise. A file is explained whole
when every byte is given to a field, whatever `check` says of the end
reached. \"Bytes given\" is the sum over those files, of the sum of their
sizes.
";

/// The counts of one type.
#[derive(Default)]
struct Type<'a> {
    name: &'a str,
    /// Whole, in part, no match, not read, disagree.
    counts: [usize; 5],
    unread: Option<usize>,
    given: Given,
}

/// What the fields cover, over the files it was counted for.
#[derive(Clone, Copy, Default)]
struct Given {
    files: usize,
    whole: usize,
    bytes: u64,
    size: u64,
}

impl Given {
    fn add(&mut self, row: &Row) {
        if let Some(given) = row.given {
            self.files += 1;
            self.whole += usize::from(given == row.size);
            self.bytes += given;
            self.size += row.size;
        }
    }

    fn bytes_of_size(self) -> String {
        match self.files {
            0 => "-".into(),
            _ => format!("{} of {}", self.bytes, self.size),
        }
    }
}

impl Type<'_> {
    fn add(&mut self, row: &Row) {
        let at = match (row.disagree(), &row.reference, &row.compiled) {
            (true, ..) => 4,
            (false, Outcome::Whole, Outcome::Whole) => 0,
            (false, Outcome::Part(_), Outcome::Part(_)) => 1,
            (false, Outcome::NoMatch, Outcome::NoMatch) => 2,
            _ => 3,
        };
        self.counts[at] += 1;
        self.unread = self.unread.or(row.unread);
        self.given.add(row);
    }
}

/// The counts of each type, in the order the types first come.
fn types(rows: &[Row]) -> Vec<Type<'_>> {
    let mut places = HashMap::new();
    let mut types: Vec<Type> = Vec::new();
    for row in rows {
        let at = *places.entry(row.kind.as_str()).or_insert(types.len());
        if at == types.len() {
            types.push(Type {
                name: &row.kind,
                ..Type::default()
            });
        }
        types[at].add(row);
    }
    types
}

/// The report of these rows. `source` lines open it and say what was read
/// with what.
pub fn render(rows: &[Row], source: &[String]) -> String {
    let count = |of: &dyn Fn(&Row) -> bool| rows.iter().filter(|row| of(row)).count();
    let types = types(rows);
    let mut out = String::from("# The corpus read by both engines\n\n");
    let w = &mut out;
    for line in source {
        writeln!(w, "- {line}").unwrap();
    }
    writeln!(w, "- Files named: {}", rows.len()).unwrap();
    writeln!(w, "- Types: {}", types.len()).unwrap();
    writeln!(w, "\n{COLUMNS}").unwrap();

    writeln!(w, "## Totals\n").unwrap();
    writeln!(w, "| | Reference | Compiled |\n|---|---:|---:|").unwrap();
    for (what, is) in TOTALS {
        let reference = count(&|row| is(&row.reference));
        let compiled = count(&|row| is(&row.compiled));
        writeln!(w, "| {what} | {reference} | {compiled} |").unwrap();
    }
    let both = count(&|row| row.agree().is_some());
    let agree = count(&|row| row.agree() == Some(true));
    writeln!(w, "\n- Engines agree: {agree} of {both} files both ran on").unwrap();
    // A file read to its end is not all read when instances were left out.
    let apart = |outcome: fn(&Outcome) -> bool, some: bool| {
        count(&|row| {
            let told = matches!(row.left_out, Left::Same(_)) && row.left_out.some() == some;
            outcome(&row.reference) && outcome(&row.compiled) && told
        })
    };
    for (what, outcome) in [TOTALS[0], TOTALS[1]] {
        let (none, some) = (apart(outcome, false), apart(outcome, true));
        writeln!(
            w,
            "- {what} by both: {none} with no instance left out, {some} with instances left out"
        )
        .unwrap();
    }
    let unknown = count(&|row| matches!(row.left_out, Left::NotKnown(_)));
    let instances = |row: &Row| match row.left_out {
        Left::Same(count) => count,
        _ => 0,
    };
    let instances: usize = rows.iter().map(instances).sum();
    let files = count(&|row| row.left_out.some());
    let differ = count(&|row| row.left_out == Left::Differs);
    writeln!(
        w,
        "- Instances left out: {instances} in {files} files; not told in {unknown} files; \
         the runs differ in {differ} files"
    )
    .unwrap();
    let same = count(&|row| row.data == Data::Same);
    let differs = count(&|row| row.data == Data::Differs);
    let none = count(&|row| matches!(row.data, Data::NotGiven(_)));
    let large = count(&|row| row.data == Data::TooLarge);
    writeln!(
        w,
        "- Data: {same} same, {differs} differ, {none} not written, {large} over 1 MiB"
    )
    .unwrap();
    let mut given = Given::default();
    rows.iter().for_each(|row| given.add(row));
    let (whole, files) = (given.whole, given.files);
    writeln!(
        w,
        "- Explained whole: {whole} of {files} files that match and are at most 1 MiB"
    )
    .unwrap();
    let bytes = given.bytes_of_size();
    writeln!(w, "- Bytes given to a field, in those files: {bytes}").unwrap();

    writeln!(w, "\n## Types\n").unwrap();
    writeln!(
        w,
        "| Type | Files | Whole | In part | No match | Not read | Disagree | Unread \
         | Explained | Bytes given |"
    )
    .unwrap();
    writeln!(w, "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|").unwrap();
    for one in &types {
        let name = code(one.name);
        let files: usize = one.counts.iter().sum();
        let [whole, part, no, not, disagree] = one.counts;
        let unread = one.unread.map_or("-".into(), |unread| unread.to_string());
        let explained = match one.given.files {
            0 => "-".into(),
            _ => one.given.whole.to_string(),
        };
        let bytes = one.given.bytes_of_size();
        writeln!(
            w,
            "| {name} | {files} | {whole} | {part} | {no} | {not} | {disagree} | {unread} \
             | {explained} | {bytes} |"
        )
        .unwrap();
    }

    writeln!(w, "\n## Files\n").unwrap();
    writeln!(
        w,
        "| Type | File | Size | Reference | Compiled | Agree | Data | Given |"
    )
    .unwrap();
    writeln!(w, "|---|---|---:|---|---|---|---|---:|").unwrap();
    for row in rows {
        let agree = match row.agree() {
            Some(true) => "yes",
            Some(false) => "no",
            None => "-",
        };
        let given = row.given.map_or("-".into(), |given| given.to_string());
        writeln!(
            w,
            "| {} | {} | {} | {} | {} | {agree} | {} | {given} |",
            code(&row.kind),
            code(&row.path),
            row.size,
            plain(&row.reference.to_string()),
            plain(&row.compiled.to_string()),
            plain(&row.data.to_string()),
        )
        .unwrap();
    }

    writeln!(w, "\n## Instances left out\n").unwrap();
    writeln!(
        w,
        "The files that match with instances left out of their data, and how many, \
         or why that\nis not told.\n"
    )
    .unwrap();
    writeln!(
        w,
        "| Type | File | Reference | Compiled | Left out |\n|---|---|---|---|---:|"
    )
    .unwrap();
    for row in rows {
        if !matches!(row.left_out, Left::NotTold | Left::Same(0)) {
            let (kind, path) = (code(&row.kind), code(&row.path));
            let reference = plain(&row.reference.to_string());
            let compiled = plain(&row.compiled.to_string());
            let left = &row.left_out;
            writeln!(w, "| {kind} | {path} | {reference} | {compiled} | {left} |").unwrap();
        }
    }

    writeln!(w, "\n## Where files that do not match stopped\n").unwrap();
    writeln!(
        w,
        "The furthest byte the reference engine reached, the field being read \
         there\nas a path from the first type, an element of a repeated field by \
         its number,\nand why it could not go on.\n"
    )
    .unwrap();
    writeln!(w, "| Type | File | Where and why |\n|---|---|---|").unwrap();
    for row in rows {
        if let Some(why) = &row.why {
            let (kind, path) = (code(&row.kind), code(&row.path));
            writeln!(w, "| {kind} | {path} | {} |", plain(why)).unwrap();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use trame_core::hash::Hash;

    /// The parser of a description written here.
    fn parser(name: &str, text: &str, engine: Engine) -> Result<Parser, NotRun> {
        let dir = format!("trame-bench-row-{}-{name}", std::process::id());
        let dir = std::env::temp_dir().join(dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("it.ksy");
        fs::write(&file, text).unwrap();
        let parser = Parser::load(&file, &dir, engine).map_err(|error| refusal(&dir, error));
        fs::remove_dir_all(&dir).unwrap();
        parser
    }

    #[test]
    fn the_data_is_asked_for_when_either_engine_says_the_file_matches() {
        // No description makes the engines differ: here each has its own.
        let starts =
            |with: &str| format!("meta:\n  id: it\nseq:\n  - id: a\n    contents: {with}\n");
        let entry = Entry {
            kind: "it.ksy".into(),
            source: String::new(),
            commit: String::new(),
            path: "file".into(),
            licence: String::new(),
            size: 2,
            hash: Hash::of(b"ab"),
        };
        let data = |reference: &str, compiled: &str| {
            let name = format!("{reference}-{compiled}");
            let parsers = Parsers {
                reference: parser(&name, &starts(reference), Engine::Reference),
                compiled: parser(&name, &starts(compiled), Engine::Compiled),
            };
            row(&parsers, &entry, b"ab").data
        };
        assert_eq!(data("ab", "ab"), Data::Same);
        assert_eq!(data("ab", "cd"), Data::Differs);
        assert_eq!(data("cd", "ab"), Data::Differs);
        assert_eq!(data("cd", "cd"), Data::NotAsked);
    }
}
