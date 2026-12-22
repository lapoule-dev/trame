//! A directory of `.ksy` descriptions, as the commands of this crate read
//! one.

use std::fs;
use std::path::{Path, PathBuf};

/// Every `.ksy` file under `root`, sorted: the order of a directory listing
/// differs between machines. Hidden entries and symbolic links are skipped.
pub fn ksy_files(root: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    let mut pending = vec![root.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if kind.is_dir() {
                pending.push(path);
            } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "ksy") {
                found.push(path);
            }
        }
    }
    found.sort();
    Ok(found)
}

/// The name of a file of `root` in a report: its path from `root`, with `/`
/// on every system.
pub fn name(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    let parts: Vec<_> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy())
        .collect();
    parts.join("/")
}

/// The commit checked out in `root`, when it is a git work tree.
pub fn git_revision(root: &Path) -> Option<String> {
    let git = root.join(".git");
    let head = fs::read_to_string(git.join("HEAD")).ok()?;
    let head = head.trim();
    let Some(reference) = head.strip_prefix("ref: ") else {
        return Some(head.to_string());
    };
    if let Ok(commit) = fs::read_to_string(git.join(reference)) {
        return Some(commit.trim().to_string());
    }
    let packed = fs::read_to_string(git.join("packed-refs")).ok()?;
    packed.lines().find_map(|line| {
        line.strip_suffix(reference)
            .map(|commit| commit.trim().to_string())
    })
}

/// The lines that say where a directory of descriptions came from.
pub fn source(root: &Path, origin: Option<String>) -> Vec<String> {
    let origin = origin.map(|origin| format!("Source: {origin}"));
    let revision = git_revision(root).map(|revision| format!("Revision: `{revision}`"));
    origin.into_iter().chain(revision).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of its own for a test, emptied first.
    fn fresh(test: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("trame-ksy-{}-{test}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, text: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    #[test]
    fn the_descriptions_of_a_directory_are_found_sorted() {
        let root = fresh("files");
        for file in ["b.ksy", "sub/a.ksy", "sub/deep/c.ksy", "a.ksy"] {
            write(&root.join(file), "");
        }
        // Not descriptions, hidden, or reached through a link.
        for file in [
            "notes.txt",
            "ksy",
            "sub/x.ksy.bak",
            ".hidden/d.ksy",
            ".e.ksy",
        ] {
            write(&root.join(file), "");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(root.join("a.ksy"), root.join("link.ksy")).unwrap();
            std::os::unix::fs::symlink(root.join("sub"), root.join("linked")).unwrap();
        }
        let found = ksy_files(&root).unwrap();
        let names: Vec<String> = found.iter().map(|path| name(&root, path)).collect();
        assert_eq!(names, ["a.ksy", "b.ksy", "sub/a.ksy", "sub/deep/c.ksy"]);
        assert!(found.iter().all(|path| path.starts_with(&root)));
        // A file that is not under the root keeps its whole path.
        assert_eq!(name(&root.join("sub"), &root.join("a.ksy")), {
            let whole = root.join("a.ksy");
            let parts: Vec<_> = whole
                .components()
                .map(|part| part.as_os_str().to_string_lossy())
                .collect();
            parts.join("/")
        });
        assert!(ksy_files(&root.join("missing")).is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_revision_of_a_work_tree_is_read_from_its_git_directory() {
        let root = fresh("revision");
        assert_eq!(git_revision(&root), None);
        assert_eq!(source(&root, None), Vec::<String>::new());
        assert_eq!(source(&root, Some("there".into())), ["Source: there"]);

        // A branch whose commit is in a file of its own.
        write(&root.join(".git/HEAD"), "ref: refs/heads/main\n");
        write(&root.join(".git/refs/heads/main"), "abc123\n");
        assert_eq!(git_revision(&root).as_deref(), Some("abc123"));
        assert_eq!(
            source(&root, Some("there".into())),
            ["Source: there", "Revision: `abc123`"]
        );
        assert_eq!(source(&root, None), ["Revision: `abc123`"]);
        // A branch whose commit is packed with others.
        fs::remove_file(root.join(".git/refs/heads/main")).unwrap();
        assert_eq!(git_revision(&root), None);
        let packed = "# pack-refs\n111 refs/heads/other\n222 refs/heads/main\n";
        write(&root.join(".git/packed-refs"), packed);
        assert_eq!(git_revision(&root).as_deref(), Some("222"));
        // A commit checked out by itself.
        write(&root.join(".git/HEAD"), "def456\n");
        assert_eq!(git_revision(&root).as_deref(), Some("def456"));
        fs::remove_dir_all(&root).unwrap();
    }
}
