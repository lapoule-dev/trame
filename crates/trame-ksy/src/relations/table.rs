//! The relations of formats whose descriptions say nothing of them, and are
//! not ours to change: those of Kaitai's gallery. Each is a line of
//! `formats/relations.tsv`, which says what the key
//! [`-relation`](super) of a field would.
//!
//! A line that does not fit the description it is about is an error: a
//! checksum that nothing states any more would be left wrong without a word.

use std::path::{Path, PathBuf};

use trame_core::model::tree::Tree;
use trame_core::model::{Attr, InstanceBody, Library, Relation, Type};

use super::{faults, relation};
use crate::import::ImportError;
use crate::load::LoadError;
use crate::yaml;

/// The lines of the table, one for each field, and where they are.
const TABLE: &str = include_str!("../../../../formats/relations.tsv");
const NAME: &str = "formats/relations.tsv";

/// A relation that is known of a field of a format.
#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    /// The format: the path of its description, without `.ksy`.
    pub format: String,
    /// The type that reads the field, by its way from the first one, as
    /// `a::b`: empty for the first one itself.
    pub ty: String,
    pub field: String,
    pub relation: Relation,
    /// Its line in the table.
    pub line: usize,
}

impl Known {
    /// The field, as `chunk.crc`.
    pub fn at(&self) -> String {
        match self.ty.is_empty() {
            true => self.field.clone(),
            false => format!("{}.{}", self.ty, self.field),
        }
    }
}

fn wrong(line: usize, msg: String) -> LoadError {
    let construct = "relation/table".into();
    LoadError {
        file: NAME.into(),
        error: ImportError {
            line,
            construct,
            msg,
        },
    }
}

/// The relations of the table.
pub fn known() -> Result<Vec<Known>, LoadError> {
    parse(TABLE)
}

/// Those of a text like the table: a line has the format, the type, the
/// field, the relation and where the format says so, with a tab between
/// them. One that starts with `#` says nothing.
pub fn parse(text: &str) -> Result<Vec<Known>, LoadError> {
    let lines = text.lines().zip(1..);
    let lines = lines.filter(|(line, _)| !line.is_empty() && !line.starts_with('#'));
    lines
        .map(|(said, line)| {
            let cells: Vec<&str> = said.split('\t').collect();
            let &[format, ty, field, said, _] = &cells[..] else {
                return Err(wrong(line, format!("{} cells, and not 5", cells.len())));
            };
            let read = yaml::load(said).map_err(|error| wrong(line, error.to_string()))?;
            let relation = relation(&read).map_err(|error| wrong(line, error.to_string()))?;
            Ok(Known {
                format: format.into(),
                ty: ty.into(),
                field: field.into(),
                relation,
                line,
            })
        })
        .collect()
}

/// The formats that these descriptions are: the path of each in the first of
/// these directories that has it, without `.ksy`.
pub fn formats<D: AsRef<Path>>(files: &[PathBuf], dirs: &[D]) -> Vec<Option<String>> {
    // The files are named by a path with no link.
    let dirs = dirs.iter().map(|dir| dir.as_ref().canonicalize());
    let dirs: Vec<PathBuf> = dirs.filter_map(Result::ok).collect();
    let format = |file: &PathBuf| {
        let inside = dirs.iter().find_map(|dir| file.strip_prefix(dir).ok())?;
        let inside = inside.with_extension("");
        let steps: Option<Vec<&str>> = inside.iter().map(|step| step.to_str()).collect();
        Some(steps?.join("/"))
    };
    files.iter().map(format).collect()
}

/// Gives its fields the relations that are known of them: the description at
/// each place of the library is that format. It says how many were.
pub fn give(
    library: &mut Library,
    formats: &[Option<String>],
    known: &[Known],
) -> Result<usize, LoadError> {
    let mut given = 0;
    for (root, format) in library.roots.iter_mut().zip(formats) {
        let of = known
            .iter()
            .filter(|one| Some(&one.format) == format.as_ref());
        for one in of {
            let wrong = |why: &str| wrong(one.line, format!("{}: {}: {why}", one.format, one.at()));
            let ty = (one.ty.split("::").filter(|name| !name.is_empty()))
                .try_fold(&mut *root, |ty: &mut Type, name| {
                    ty.types.iter_mut().find(|inner| inner.id == name)
                });
            let attr = ty.and_then(|ty| field(ty, &one.field));
            let attr = attr.ok_or_else(|| wrong("the description has no such field"))?;
            if attr.relation.is_some() {
                return Err(wrong("the description says its relation"));
            }
            attr.relation = Some(one.relation.clone());
            given += 1;
        }
    }
    if given > 0 {
        let tree = Tree::new(library);
        if let Some(fault) = faults(&tree).next() {
            let of = formats
                .get(fault.file)
                .cloned()
                .flatten()
                .unwrap_or_default();
            return Err(wrong(0, format!("{of}: {}: {}", fault.path(), fault.said)));
        }
    }
    Ok(given)
}

/// The field of a type that has this name, one of an instance that is read
/// too.
fn field<'t>(ty: &'t mut Type, name: &str) -> Option<&'t mut Attr> {
    let mut fields = ty.seq.iter_mut();
    if let Some(field) = fields.find(|field| field.id.as_deref() == Some(name)) {
        return Some(field);
    }
    let instance = ty.instances.iter_mut().find(|one| one.id == name)?;
    match &mut instance.body {
        InstanceBody::Read { attr, .. } => Some(attr),
        InstanceBody::Value { .. } => None,
    }
}
