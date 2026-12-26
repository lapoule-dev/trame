//! Whether a description means something: all that is wrong in it, and in
//! what it imports, each thing by its place.
//!
//! [`check_from`] reads a description as [`load_from`] does, and looks at
//! three things, the next when nothing is wrong with the one before:
//!
//! 1. the text of each file: keys and the values they are given;
//! 2. what the importer refuses, and what is imported and is not there;
//! 3. what the names and the expressions mean, over all the files
//!    ([`trame_core::typing`]), and what the relations of the fields are
//!    stated of ([`crate::relations`]).
//!
//! A thing may be wrong and refuse nothing: it is a warning. The name of an
//! encoding that nobody else writes so is one.
//!
//! A type that no file defines is an error, but in a description that sets
//! `ks-opaque-types`, which says that some are defined elsewhere.

use std::fmt;
use std::path::{Path, PathBuf};

use trame_core::model::tree::Tree;
use trame_core::model::{Library, Type};
use trame_core::typing::{self, Kind, Scope, Typing, Wrong};

use crate::import::{ImportError, import_read};
use crate::load::{LoadError, walk};
use crate::relations;
use crate::shape::{Shape, Shown, Step, look, path};
use crate::yaml::{self, Yaml, YamlError};

/// Something wrong in a description.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    /// The file it is in, or the name of the description when it was read
    /// from none.
    pub file: PathBuf,
    /// The line, starting at 1; 0 when it is not known.
    pub line: usize,
    /// The column, starting at 1, where the text could not be read as a
    /// tree; 0 elsewhere.
    pub column: usize,
    /// The way of keys to it, as `/types/header/seq/0/if`: nothing where the
    /// text could not be read as a tree.
    pub at: Option<String>,
    /// Whether it refuses nothing.
    pub warning: bool,
    pub said: String,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: ", self.file.display())?;
        match (self.line, self.column) {
            (0, _) => {}
            (line, 0) => write!(f, "line {line}: ")?,
            (line, column) => write!(f, "line {line}, column {column}: ")?,
        }
        if let Some(at) = &self.at {
            write!(f, "{at}: ")?;
        }
        let warning = if self.warning { "warning: " } else { "" };
        write!(f, "{warning}{}", self.said)
    }
}

/// A description with what it imports, in which nothing is wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct Checked {
    pub library: Library,
    /// The files it was read from, in the order of its roots.
    pub files: Vec<PathBuf>,
    pub warnings: Vec<Fault>,
    /// The licence that each description of the library states
    /// (`meta/license`), in the order of its roots.
    pub licences: Vec<Option<String>>,
    /// What they say of a copyright, each thing once: the comments and the
    /// documentation that have one, as they are written.
    pub notices: Vec<String>,
}

/// Why a description is refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// It was not read: a file or an import is not there, or something is
    /// said that trame does not take in.
    Load {
        error: LoadError,
        /// The way of keys to the import, when one is why.
        at: Option<String>,
    },
    /// What it says means nothing.
    Faults {
        /// Everything wrong that was found, at least one thing.
        faults: Vec<Fault>,
        /// What the importer says of the first file it does not take in.
        load: Option<LoadError>,
    },
}

/// How the constructs of a report name a description with faults.
const FAULTS: &str = "description/faults";

impl From<Refused> for LoadError {
    /// All the faults in one, for a report that has one line for each
    /// description.
    fn from(refused: Refused) -> LoadError {
        let (faults, load) = match refused {
            Refused::Load { error, .. } => return error,
            Refused::Faults { faults, load } => (faults, load),
        };
        load.unwrap_or_else(|| LoadError {
            file: faults
                .first()
                .map_or_else(PathBuf::new, |one| one.file.clone()),
            error: in_one(&faults),
        })
    }
}

fn in_one(faults: &[Fault]) -> ImportError {
    let said = faults.iter().map(|one| match &one.at {
        Some(at) => format!("{at}: {}", one.said),
        None => one.said.clone(),
    });
    ImportError {
        line: faults.first().map_or(0, |one| one.line),
        construct: FAULTS.into(),
        msg: said.collect::<Vec<_>>().join("; "),
    }
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::Load { error, .. } => write!(f, "{error}"),
            Refused::Faults { faults, .. } => {
                let lines: Vec<String> = faults.iter().map(Fault::to_string).collect();
                write!(f, "{}", lines.join("\n"))
            }
        }
    }
}

impl std::error::Error for Refused {}

/// The text of a description that was read.
struct Read {
    file: PathBuf,
    doc: Yaml,
    /// Its comments that speak of a copyright.
    comments: Vec<String>,
}

/// Reads a description and everything it imports, as
/// [`load_from`](crate::load::load_from) does, and says all that is wrong.
pub fn check_from<D: AsRef<Path>>(file: &Path, dirs: &[D]) -> Result<Checked, Refused> {
    let mut files: Vec<Read> = Vec::new();
    let mut no_tree = None;
    let loaded = walk(file, dirs, |file, source| {
        let doc = yaml::load(source).inspect_err(|error| no_tree = Some(not_read(file, error)))?;
        let ty = import_read(&doc);
        let file = file.into();
        let comments = comments(source);
        files.push(Read {
            file,
            doc,
            comments,
        });
        ty
    });
    let shapes: Vec<Shape> = files.iter().map(|read| look(&read.doc)).collect();
    let mut faults: Vec<Fault> = files
        .iter()
        .zip(&shapes)
        .flat_map(|(read, shape)| slips(&read.file, shape))
        .collect();
    faults.extend(no_tree);
    if !faults.is_empty() {
        let load = loaded.err();
        return Err(Refused::Faults { faults, load });
    }
    let library = loaded.map_err(|error| {
        let read = files.iter().find(|read| read.file == error.file);
        let at = read.and_then(|read| place_of_import(&read.doc, &error.error.msg));
        Refused::Load { error, at }
    })?;
    let (warnings, faults): (Vec<_>, Vec<_>) = meant(&library, &files, &shapes)
        .into_iter()
        .partition(|fault| fault.warning);
    match faults.is_empty() {
        true => Ok(Checked {
            library,
            warnings,
            licences: files.iter().map(|read| licence(&read.doc)).collect(),
            notices: notices(&files),
            files: files.into_iter().map(|read| read.file).collect(),
        }),
        false => Err(Refused::Faults { faults, load: None }),
    }
}

fn licence(doc: &Yaml) -> Option<String> {
    let stated = doc.get("meta")?.get("license")?.text()?;
    Some(stated.trim().to_string()).filter(|stated| !stated.is_empty())
}

/// Whether a text says whose a copyright is: `Copyright (c) 2004 ...`.
fn has_notice(text: &str) -> bool {
    let text = text.to_lowercase();
    text.match_indices("copyright").any(|(at, word)| {
        let rest = text[at + word.len()..].trim_start();
        let dated = rest.starts_with(|one: char| one.is_ascii_digit());
        dated || rest.starts_with("(c)") || rest.starts_with('©')
    })
}

/// The comments of a text that say whose a copyright is. One comment is as
/// many lines that hold nothing else, one after the other.
fn comments(source: &str) -> Vec<String> {
    let lines: Vec<Option<&str>> = (source.lines())
        .map(|line| line.trim_start().strip_prefix('#'))
        .collect();
    let all = lines.split(Option::is_none);
    let all = all.map(|one| one.iter().flatten().map(|line| line.trim()));
    let all = all.map(|one| one.collect::<Vec<_>>().join("\n"));
    all.filter(|one| has_notice(one)).collect()
}

/// The comments and the documentation that say whose a copyright is.
fn notices(files: &[Read]) -> Vec<String> {
    let mut found = Vec::new();
    for read in files {
        let mut all = read.comments.clone();
        let mut left = vec![&read.doc];
        while let Some(part) = left.pop() {
            let doc = part.get("doc").and_then(Yaml::text);
            all.extend(doc.filter(|doc| has_notice(doc)).map(String::from));
            left.extend(part.items().iter().rev());
            left.extend(part.pairs().iter().rev().map(|(_, value)| value));
        }
        for one in all {
            if !found.contains(&one) {
                found.push(one);
            }
        }
    }
    found
}

/// Imports one description, and says what is wrong in it: what those it
/// imports may give it is not looked at.
pub fn check_alone(source: &str) -> Result<Type, ImportError> {
    let doc = yaml::load(source)?;
    let ty = import_read(&doc)?;
    let library = Library::alone(ty.clone());
    let read = [Read {
        file: PathBuf::new(),
        doc,
        comments: Vec::new(),
    }];
    let shape = [look(&read[0].doc)];
    let mut faults: Vec<Fault> = slips(&read[0].file, &shape[0]).collect();
    if faults.is_empty() {
        faults = meant(&library, &read, &shape);
        faults.retain(|fault| !fault.warning);
    }
    match faults.is_empty() {
        true => Ok(ty),
        false => Err(in_one(&faults)),
    }
}

/// A file that is no tree of keys.
fn not_read(file: &Path, error: &YamlError) -> Fault {
    // Nothing is there to point at in a file that holds nothing.
    let is_empty = error.line == 0;
    Fault {
        file: file.into(),
        line: error.line,
        column: error.column,
        at: is_empty.then(|| path(&[])),
        warning: false,
        said: match is_empty {
            true => "a mapping is wanted, and nothing is there".into(),
            false => error.msg.clone(),
        },
    }
}

fn slips<'s>(file: &'s Path, shape: &'s Shape) -> impl Iterator<Item = Fault> + 's {
    shape.slips.iter().map(|slip| Fault {
        file: file.into(),
        line: slip.line,
        column: slip.column,
        at: slip.at.clone(),
        warning: false,
        said: slip.said.clone(),
    })
}

/// Where a description writes an import.
fn place_of_import(doc: &Yaml, written: &str) -> Option<String> {
    let imports = doc.get("meta")?.get("imports")?;
    let mut steps = vec![Step::Key("meta"), Step::Key("imports")];
    // One alone is not in a list.
    if imports.word() != Some(written) {
        let mut items = imports.items().iter();
        steps.push(Step::Item(
            items.position(|one| one.word() == Some(written))?,
        ));
    }
    Some(path(&steps))
}

/// What is wrong with what a library means, by its place in the files that
/// it was read from.
fn meant(library: &Library, files: &[Read], shapes: &[Shape]) -> Vec<Fault> {
    let typing = Typing::of(library);
    let mut faults = Vec::new();
    for fault in typing.faults() {
        let Some(read) = files.get(fault.file) else {
            continue;
        };
        let (at, line) = place(&read.doc, &fault.at);
        faults.push(Fault {
            file: read.file.clone(),
            line,
            column: 0,
            at: Some(at),
            warning: fault.is_warning(),
            said: fault.wrong.to_string(),
        });
    }
    faults.extend(relations::faults(&Tree::new(library)).filter_map(|fault| {
        let read = files.get(fault.file)?;
        let (at, line) = place(&read.doc, &fault.at);
        Some(Fault {
            file: read.file.clone(),
            line,
            column: 0,
            at: Some(at),
            warning: false,
            said: fault.said,
        })
    }));
    for (index, (read, shape)) in files.iter().zip(shapes).enumerate() {
        let wrong = |shown| Some((shown, not_shown(&typing, index, shown)?));
        faults.extend(shape.shown.iter().filter_map(wrong).map(|(shown, wrong)| {
            let mut at = shown.ty.clone();
            at.push(Step::Key("to-string"));
            Fault {
                file: read.file.clone(),
                line: shown.line,
                column: 0,
                at: Some(path(&at)),
                warning: false,
                said: wrong.to_string(),
            }
        }));
    }
    faults
}

/// The way of keys to a place of the model, as far as the text has it, and
/// the line there. The model says more than the text where one is written
/// for a longer way to say the same: `valid: 1` for `valid: {eq: 1}`.
fn place(doc: &Yaml, steps: &[typing::Step]) -> (String, usize) {
    let (mut node, mut line, mut at) = (doc, doc.line(), Vec::new());
    for step in steps {
        let entry = match step {
            typing::Step::Key(key) => node
                .pairs()
                .iter()
                .find(|(name, _)| name.text() == Some(key)),
            typing::Step::Name(key) => {
                let named = |(name, _): &&(Yaml, Yaml)| name.word() == Some(key);
                node.pairs().iter().find(named)
            }
            typing::Step::Entry(index, _) => node.pairs().get(*index),
            typing::Step::Item(index) => {
                let Some(item) = node.items().get(*index) else {
                    break;
                };
                (node, line) = (item, item.line().max(line));
                at.push(Step::Item(*index));
                continue;
            }
        };
        let Some((key, value)) = entry else {
            break;
        };
        (node, line) = (value, key.line());
        at.push(Step::Key(key.word().unwrap_or_default()));
    }
    (path(&at), line)
}

/// What is wrong with what a type shows of itself.
fn not_shown(typing: &Typing, file: usize, shown: &Shown) -> Option<Wrong> {
    let nodes = typing.tree().nodes();
    let mut ty = *typing.tree().roots().get(file)?;
    // The way to a type is `types` and a name, any number of times.
    for step in shown.ty.iter().skip(1).step_by(2) {
        let Step::Key(name) = step else {
            return None;
        };
        let mut children = nodes[ty].children.iter();
        ty = *children.find(|&&child| nodes[child].ty.id == *name)?;
    }
    match typing.kind(&Scope::of(ty), &shown.expr) {
        Ok(Kind::Str | Kind::Unknown) => None,
        Ok(kind) => Some(Wrong::Wanted {
            wanted: "a string",
            is: typing.said(&kind),
        }),
        Err(wrong) => Some(wrong),
    }
}
