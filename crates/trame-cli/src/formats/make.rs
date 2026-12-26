//! Makes a pack of formats from directories of descriptions.
//!
//! A format is in it when its description gives a parser by itself: it
//! lowers, its first type takes no parameter, and it names no function and
//! no type to be given. The syntaxes that the model knows are in it too:
//! `json`, `yaml` and `lines`.
//!
//! A description is left out for its licence, or for that of one that it
//! imports, when none is stated and when it is one of the GNU licences: a
//! program that carries it would be under its terms. The texts of the others
//! are put in the pack, with what the descriptions say of a copyright.
//!
//! A format has the relations that `formats/relations.tsv` says of its
//! fields, a checksum among others, beside those that its description does.
//! One that they do not fit is left out.
//!
//! The same descriptions, from the same place, give the same bytes.

use std::ops::ControlFlow;
use std::path::{Path, PathBuf};

use trame_core::contents::Shown;
use trame_core::hash::Hash;
use trame_core::lower::{Lowered, lower, stored};
use trame_core::model::{Library, known, store};
use trame_core::plan::Functions;
use trame_core::write::writing::Writing;
use trame_jit::pack::Packing;
use trame_ksy::check::check_from;
use trame_ksy::relations::table;

use super::licences::{self, Licences};
use super::{Format, HASH, Index, Slice, VERSION};
use crate::{Error, batch, not_given, parquet, plans};

/// How the licences start that are left out.
const GNU: [&str; 4] = ["GPL", "LGPL", "AGPL", "GFDL"];

/// A directory of descriptions.
#[derive(Clone, Debug)]
pub struct Directory {
    pub path: PathBuf,
    /// Where it is for whoever has the pack and not the directory: what
    /// stands before the path of a description, up to its last `/`. It may be
    /// empty.
    pub source: String,
}

/// A format to put in a pack.
#[derive(Clone, Debug)]
pub struct Source {
    pub name: String,
    /// An expression of SPDX.
    pub licence: String,
    /// What its description says of a copyright, and those it imports do.
    pub notices: Vec<String>,
    /// Where its description is.
    pub source: String,
    /// The description, with what it imports: nothing is wrong in it.
    pub library: Library,
}

/// The names of what is not in a pack, and why.
pub type LeftOut = Vec<(String, String)>;

/// A pack that was made.
#[derive(Clone, Debug)]
pub struct Made {
    pub bytes: Vec<u8>,
    pub left_out: LeftOut,
}

/// The pack of every description in these directories, of the syntaxes, and
/// of what the metadata of Parquet are written in.
///
/// It is an error when a directory cannot be read, and when two formats have
/// one name.
pub fn make(from: &[Directory]) -> Result<Made, String> {
    let (mut sources, mut left_out) = read(from)?;
    // The program reads that format by itself, further than a description
    // that gives the footer as bytes.
    sources.retain(|one| {
        one.name != parquet::NAME || {
            let why = "trame reads this format without a description";
            left_out.push((one.name.clone(), why.into()));
            false
        }
    });
    sources.extend(syntaxes());
    sources.push(ours(parquet::METADATA, parquet::metadata()));
    let made = pack(sources)?;
    left_out.extend(made.left_out);
    left_out.sort();
    Ok(Made { left_out, ..made })
}

/// The descriptions in these directories: every file whose name ends in
/// `.ksy`, however deep, under the name that its path is without that. An
/// import that starts with `/` is looked for in each of them. With those that
/// are left out for their licence, or because something is wrong in them.
pub fn read(from: &[Directory]) -> Result<(Vec<Source>, LeftOut), String> {
    let dirs: Vec<&Path> = from.iter().map(|of| of.path.as_path()).collect();
    let (mut sources, mut left_out) = (Vec::new(), Vec::new());
    let known = table::known().map_err(|error| error.to_string())?;
    for of in from {
        for file in files(&of.path)? {
            let name = name(&of.path, &file);
            let checked = check_from(&file, &dirs).map_err(|error| error.to_string());
            let checked = checked.and_then(|mut checked| {
                let formats = table::formats(&checked.files, &dirs);
                let given = table::give(&mut checked.library, &formats, &known);
                given.map_err(|error| error.to_string()).map(|_| checked)
            });
            let taken = checked.and_then(|of| Ok((licence(&of.licences)?, of)));
            match taken {
                Ok((licence, checked)) => sources.push(Source {
                    source: format!("{}{name}.ksy", of.source),
                    name,
                    licence,
                    notices: checked.notices,
                    library: checked.library,
                }),
                Err(why) => left_out.push((name, why)),
            }
        }
    }
    Ok((sources, left_out))
}

/// The licence of this repository: its third line says whose it is.
const OURS: &str = include_str!("../../../../LICENSE");

/// The syntaxes that the model knows, which are of this repository.
pub fn syntaxes() -> [Source; 3] {
    let each = [
        ("json", known::json()),
        ("yaml", known::yaml()),
        ("lines", known::lines()),
    ];
    each.map(|(name, library)| ours(name, library))
}

/// A format of this repository.
fn ours(name: &str, library: Library) -> Source {
    Source {
        name: name.into(),
        licence: env!("CARGO_PKG_LICENSE").into(),
        notices: vec![OURS.lines().nth(2).unwrap_or_default().into()],
        source: env!("CARGO_PKG_REPOSITORY").into(),
        library,
    }
}

/// The pack of these formats, and why those that are not in it are not.
pub fn pack(mut sources: Vec<Source>) -> Result<Made, String> {
    sources.sort_by(|a, b| a.name.cmp(&b.name));
    if let Some(two) = sources.windows(2).find(|two| two[0].name == two[1].name) {
        return Err(format!("two formats have the name {}", two[0].name));
    }
    let packing = Packing::new().map_err(|error| error.to_string())?;
    let (mut formats, mut slices, mut left_out) = (Vec::new(), Vec::new(), Vec::new());
    let start = |at: usize| start(&sources[at].library, &packing);
    batch::in_order(sources.len(), batch::cores(), start, |at, started| {
        let of = &sources[at];
        match started {
            Ok(bytes) => {
                let held = Slice {
                    at: slices.len() as u64,
                    len: bytes.len() as u64,
                };
                slices.extend(bytes);
                formats.push(Format {
                    name: of.name.clone(),
                    licence: of.licence.clone(),
                    source: of.source.clone(),
                    held,
                });
            }
            Err(why) => left_out.push((of.name.clone(), why)),
        }
        ControlFlow::Continue(())
    });
    let kept = |of: &&Source| {
        let place = formats.binary_search_by_key(&&of.name, |format| &format.name);
        place.is_ok()
    };
    let licences = Licences::of(sources.iter().filter(kept));
    let text = postcard::to_allocvec(&licences).map_err(|error| error.to_string())?;
    let licences = Slice {
        at: slices.len() as u64,
        len: (HASH + text.len()) as u64,
    };
    slices.extend(Hash::of(&text).bytes());
    slices.extend(text);
    let units = slices.len() as u64;
    let index = Index {
        formats,
        licences,
        units,
    };
    let index = postcard::to_allocvec(&index).map_err(|error| error.to_string())?;
    let mut bytes = VERSION.to_vec();
    bytes.extend((index.len() as u64).to_le_bytes());
    bytes.extend(Hash::of(&index).bytes());
    bytes.extend(index);
    bytes.extend(slices);
    bytes.extend(packing.bytes());
    Ok(Made { bytes, left_out })
}

/// Lowers a format and puts its code in the pack. Gives what a parser of it
/// starts from, or why there is none.
fn start(library: &Library, packing: &Packing) -> Result<Vec<u8>, String> {
    let lowered = lower(library).map_err(|refused| Error::Refused(refused).to_string())?;
    let missing = not_given(&lowered.plan, &Functions::new());
    if !missing.is_empty() {
        return Err(Error::NotGiven(missing).to_string());
    }
    for plan in plans(&lowered) {
        packing.add(&plan).map_err(|error| error.to_string())?;
    }
    let writes = packing.add_writing(&Writing::of(library, &lowered));
    writes.map_err(|error| error.to_string())?;
    Ok(written(library, lowered))
}

/// What a parser starts from, as [`Formats`](super::Formats) reads it: what
/// was lowered, whether something is computed with the library, and the
/// library, which writing a file always needs.
fn written(library: &Library, lowered: Lowered) -> Vec<u8> {
    let start = stored::to_bytes(&lowered);
    let shown = Shown::new(library.clone().into(), lowered.into(), Vec::new());
    let mut bytes = (start.len() as u64).to_le_bytes().to_vec();
    bytes.extend(start);
    bytes.push(u8::from(shown.known().is_some()));
    bytes.extend(store::to_bytes(library));
    bytes
}

/// The licences of a description and of those that it imports, each once, as
/// one: `CC0-1.0 AND MIT`. Or why it is left out.
fn licence(stated: &[Option<String>]) -> Result<String, String> {
    let mut all: Vec<&str> = Vec::new();
    for one in stated {
        let one = one.as_deref().ok_or("no licence is stated")?;
        let words = one.split(|one: char| !one.is_ascii_alphanumeric());
        let mut words = words.map(str::to_ascii_uppercase);
        if words.any(|word| GNU.iter().any(|gnu| word.starts_with(gnu))) {
            return Err(format!("its licence: {one}"));
        }
        if licences::texts(one).is_none() {
            return Err(format!("its licence is not one of SPDX: {one}"));
        }
        if !all.contains(&one) {
            all.push(one);
        }
    }
    Ok(all.join(" AND "))
}

/// The descriptions under a directory. A link is not followed: it may lead
/// back.
fn files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let wrong = |error: std::io::Error| format!("{}: {error}", dir.display());
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(wrong)? {
        let entry = entry.map_err(wrong)?;
        let (path, kind) = (entry.path(), entry.file_type().map_err(wrong)?);
        if kind.is_dir() {
            found.extend(files(&path)?);
        } else if path.extension().is_some_and(|end| end == "ksy") {
            found.push(path);
        }
    }
    Ok(found)
}

/// The path of a description from its directory, without `.ksy`, with `/`
/// between its parts on any system.
fn name(dir: &Path, file: &Path) -> String {
    let path = file.strip_prefix(dir).unwrap_or(file).with_extension("");
    let parts = path.iter().map(|part| part.to_string_lossy());
    parts.collect::<Vec<_>>().join("/")
}
