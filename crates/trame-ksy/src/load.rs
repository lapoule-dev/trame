//! A description read from a file, with the descriptions it imports.
//!
//! An import is written as a path without its `.ksy`: from the directory of
//! the description that writes it, or, when it starts with `/`, from one of
//! the directories given for those, the first that has it. Nothing is read
//! outside those directories.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use trame_core::model::{Library, Type};

use crate::import::{ImportError, import};

/// How many descriptions one description may bring in, itself included.
pub const MAX_FILES: usize = 256;

/// A description that could not be read, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadError {
    pub file: PathBuf,
    pub error: ImportError,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.file.display(), self.error)
    }
}

impl std::error::Error for LoadError {}

/// Reads a description and everything it imports, directly or not. `root`
/// is the directory that imports starting with `/` are read from, and the
/// one no import may leave.
pub fn load(file: &Path, root: &Path) -> Result<Library, LoadError> {
    load_from(file, &[root])
}

/// Reads a description and everything it imports, directly or not, with
/// several directories for the imports that start with `/`: each is looked
/// in, in the order given, and the first that has the description gives
/// it. No import may leave them: whatever is imported, by a path that
/// starts with `/` or not, is in one of them.
pub fn load_from<D: AsRef<Path>>(file: &Path, dirs: &[D]) -> Result<Library, LoadError> {
    walk(file, dirs, |_, source| import(source))
}

/// The same, with how the text of each file is imported: [`crate::check`]
/// looks at it on the way.
pub(crate) fn walk<D: AsRef<Path>>(
    file: &Path,
    dirs: &[D],
    mut import: impl FnMut(&Path, &str) -> Result<Type, ImportError>,
) -> Result<Library, LoadError> {
    let failed = |file: &Path, construct: &str, msg: String| LoadError {
        file: file.to_path_buf(),
        error: ImportError {
            line: 0,
            construct: construct.into(),
            msg,
        },
    };
    let unreadable =
        |file: &Path, error: std::io::Error| failed(file, "file/not readable", error.to_string());
    let mut roots = Vec::new();
    for dir in dirs {
        let dir = dir.as_ref();
        roots.push(fs::canonicalize(dir).map_err(|error| unreadable(dir, error))?);
    }
    let first = fs::canonicalize(file).map_err(|error| unreadable(file, error))?;

    let mut files = vec![first.clone()];
    let mut known = HashMap::from([(first, 0)]);
    let mut library = Library::default();
    // Descriptions are read in the order they are found: `files` grows
    // while it is walked.
    while let Some(file) = files.get(library.roots.len()).cloned() {
        let source = fs::read_to_string(&file).map_err(|error| unreadable(&file, error))?;
        let ty = import(&file, &source).map_err(|error| LoadError {
            file: file.clone(),
            error,
        })?;
        let mut imports = Vec::new();
        for written in &ty.imports {
            let found = match written.strip_prefix('/') {
                Some(rest) => roots.iter().find_map(|root| described(root.join(rest))),
                None => described(file.with_file_name(written)),
            };
            let path = found.ok_or_else(|| failed(&file, "import/not found", written.clone()))?;
            if !roots.iter().any(|root| path.starts_with(root)) {
                return Err(failed(
                    &file,
                    "import/outside the directory",
                    written.clone(),
                ));
            }
            let next = files.len();
            let index = *known.entry(path.clone()).or_insert(next);
            if index == next {
                if next == MAX_FILES {
                    let msg = format!("more than {MAX_FILES} descriptions");
                    return Err(failed(&file, "import/too many", msg));
                }
                files.push(path);
            }
            imports.push(index);
        }
        library.roots.push(ty);
        library.imports.push(imports);
    }
    Ok(library)
}

/// The description that a path without its `.ksy` names, when there is
/// one.
fn described(path: PathBuf) -> Option<PathBuf> {
    let mut path = path.into_os_string();
    path.push(".ksy");
    fs::canonicalize(&path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of its own for a test, with these descriptions: each is
    /// given its name and what it imports.
    fn directory(test: &str, files: &[(&str, &[&str])]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("trame-load-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (name, imports) in files {
            let path = dir.join(format!("{name}.ksy"));
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let id = Path::new(name).file_name().unwrap().to_str().unwrap();
            let mut text = format!("meta:\n  id: {id}\n");
            if !imports.is_empty() {
                text.push_str("  imports:\n");
            }
            for import in *imports {
                text.push_str(&format!("    - {import}\n"));
            }
            fs::write(path, text).unwrap();
        }
        dir
    }

    fn refused(file: &Path, root: &Path) -> (PathBuf, String, String) {
        let LoadError { file, error } = load(file, root).unwrap_err();
        assert_eq!(error.line, 0);
        (file, error.construct, error.msg)
    }

    #[test]
    fn a_description_is_read_with_what_it_imports() {
        let files: &[(&str, &[&str])] = &[
            ("formats/main", &["sibling", "/common/shared", "deep/below"]),
            ("formats/sibling", &["../common/shared", "main"]),
            ("formats/deep/below", &["../sibling"]),
            ("common/shared", &[]),
            ("common/unused", &[]),
        ];
        let dir = directory("imports", files);
        let library = load(&dir.join("formats/main.ksy"), &dir).unwrap();
        let ids: Vec<&str> = library.roots.iter().map(|ty| ty.id.as_str()).collect();
        // In the order they are found, each one once however it is reached.
        assert_eq!(ids, ["main", "sibling", "shared", "below"]);
        assert_eq!(
            library.imports,
            [vec![1, 2, 3], vec![2, 0], vec![], vec![1]]
        );

        // A description that imports nothing is a library of one.
        let alone = load(&dir.join("common/shared.ksy"), &dir).unwrap();
        assert_eq!(alone, Library::alone(alone.roots[0].clone()));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_cannot_be_read_is_refused_with_its_file() {
        let files: &[(&str, &[&str])] = &[
            ("in/lost", &["nowhere"]),
            ("in/out", &["../outside"]),
            ("in/far", &["/../outside"]),
            ("in/chain", &["broken"]),
            ("in/broken", &[]),
            ("outside", &[]),
        ];
        let dir = directory("refused", files);
        let root = dir.join("in");
        fs::write(root.join("broken.ksy"), "meta:\n  id: broken\nfoo: 1\n").unwrap();
        let canon = fs::canonicalize(&root).unwrap();
        let at = |name: &str| canon.join(name);
        let named = |file: &str, construct: &str, msg: &str| {
            (at(file), construct.to_string(), msg.to_string())
        };

        let lost = refused(&root.join("lost.ksy"), &root);
        assert_eq!(lost, named("lost.ksy", "import/not found", "nowhere"));
        let shown = load(&root.join("lost.ksy"), &root).unwrap_err().to_string();
        let expected = format!(
            "{}: line 0: import/not found: nowhere",
            at("lost.ksy").display()
        );
        assert_eq!(shown, expected);
        let out = refused(&root.join("out.ksy"), &root);
        assert_eq!(
            out,
            named("out.ksy", "import/outside the directory", "../outside")
        );
        let far = refused(&root.join("far.ksy"), &root);
        assert_eq!(
            far,
            named("far.ksy", "import/outside the directory", "/../outside")
        );
        // The same import is read when the directory is wide enough.
        assert_eq!(load(&root.join("out.ksy"), &dir).unwrap().roots.len(), 2);

        // A description that does not import is named, not the one that
        // asked for it.
        let LoadError { file, error } = load(&root.join("chain.ksy"), &root).unwrap_err();
        assert_eq!((file, error.line), (at("broken.ksy"), 3));
        assert_eq!(error.construct, "unknown key/type: foo");

        let missing = root.join("missing.ksy");
        let (file, construct, _) = refused(&missing, &root);
        assert_eq!((file, construct.as_str()), (missing, "file/not readable"));
        let (file, construct, _) = refused(&root.join("lost.ksy"), &dir.join("no"));
        assert_eq!(
            (file, construct.as_str()),
            (dir.join("no"), "file/not readable")
        );
        fs::write(root.join("bytes.ksy"), [0xff, 0xfe]).unwrap();
        let (file, construct, _) = refused(&root.join("bytes.ksy"), &root);
        assert_eq!(
            (file, construct.as_str()),
            (at("bytes.ksy"), "file/not readable")
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_description_brings_in_a_bounded_number_of_others() {
        // A chain: each description imports the next.
        let names: Vec<String> = (0..=MAX_FILES).map(|at| format!("d{at}")).collect();
        let nexts: Vec<[&str; 1]> = names[1..].iter().map(|next| [next.as_str()]).collect();
        let mut files: Vec<(&str, &[&str])> = Vec::new();
        for (name, next) in names.iter().zip(&nexts) {
            files.push((name, next));
        }
        files.push((&names[MAX_FILES], &[]));
        let dir = directory("bound", &files);
        let canon = fs::canonicalize(&dir).unwrap();

        // One description short of the bound is read whole.
        let library = load(&dir.join("d1.ksy"), &dir).unwrap();
        assert_eq!(library.roots.len(), MAX_FILES);
        let (file, construct, msg) = refused(&dir.join("d0.ksy"), &dir);
        assert_eq!(file, canon.join(format!("d{}.ksy", MAX_FILES - 1)));
        assert_eq!(construct, "import/too many");
        assert_eq!(msg, format!("more than {MAX_FILES} descriptions"));
        fs::remove_dir_all(&dir).unwrap();
    }
}
