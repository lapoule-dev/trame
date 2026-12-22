//! Prints the construct census of every `.ksy` file under a directory.
//!
//! ```sh
//! cargo run -p trame-ksy --bin ksy-scan -- <directory> [where it came from]
//! ```

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use trame_ksy::report::render;
use trame_ksy::scan::Census;

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(root) = args.next().map(PathBuf::from) else {
        eprintln!("usage: ksy-scan <directory> [where it came from]");
        return ExitCode::from(2);
    };
    let origin = args.next();

    let mut files = match ksy_files(&root) {
        Ok(files) => files,
        Err(e) => {
            eprintln!("{}: {e}", root.display());
            return ExitCode::FAILURE;
        }
    };
    // The order of a directory listing differs between machines.
    files.sort();

    let mut census = Census::default();
    for path in &files {
        let name = path.strip_prefix(&root).unwrap_or(path);
        let name = name
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        match fs::read_to_string(path) {
            Ok(src) => census.add(&name, &src),
            Err(e) => census.unreadable.push((name, e.to_string())),
        }
    }

    let mut source = Vec::new();
    if let Some(origin) = origin {
        source.push(format!("Source: {origin}"));
    }
    if let Some(revision) = git_revision(&root) {
        source.push(format!("Revision: `{revision}`"));
    }
    print!("{}", render(&census, &source));
    ExitCode::SUCCESS
}

/// Every `.ksy` file under `root`. Hidden entries and symbolic links are
/// skipped.
fn ksy_files(root: &Path) -> std::io::Result<Vec<PathBuf>> {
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
    Ok(found)
}

/// The commit checked out in `root`, when it is a git work tree.
fn git_revision(root: &Path) -> Option<String> {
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
