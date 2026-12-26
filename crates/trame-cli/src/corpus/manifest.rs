//! The manifest of the corpus: which files it holds, and where each comes
//! from.
//!
//! A text of tab-separated values, one file a line, after a line that names
//! the columns ([`HEADER`]). A line that starts with `#` is a comment. Any
//! other line that does not name a file is an error that gives its number.

use std::collections::HashSet;
use std::fmt;

use trame_core::hash::Hash;

/// The first line of a manifest, comments aside.
pub const HEADER: &str = "type\tsource\tcommit\tpath\tlicence\tsize\tblake3";

/// One file of the corpus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// What the file is: for a format of the Kaitai gallery, the path of
    /// its description there.
    pub kind: String,
    /// The repository the file comes from.
    pub source: String,
    /// The full id of the commit it is read at.
    pub commit: String,
    /// Where it is in that commit.
    pub path: String,
    /// Its licence as the source states it: an SPDX identifier or
    /// expression, or `unstated`.
    pub licence: String,
    /// In bytes.
    pub size: u64,
    /// Of its content.
    pub hash: Hash,
}

/// Why a text is not a manifest.
#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    /// Counted from 1.
    pub line: usize,
    pub why: String,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.why)
    }
}

impl std::error::Error for Error {}

/// The files a manifest names, in its order.
pub fn parse(text: &[u8]) -> Result<Vec<Entry>, Error> {
    let mut entries = Vec::new();
    let mut named = HashSet::new();
    let mut header = false;
    let mut number = 0;
    for line in text.split_inclusive(|&byte| byte == b'\n') {
        number += 1;
        let bad = |why: String| Error { line: number, why };
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        if line.starts_with(b"#") {
            continue;
        }
        let line = std::str::from_utf8(line).map_err(|_| bad("not UTF-8".into()))?;
        if !header {
            if line != HEADER {
                return Err(bad(format!("not the header line: {HEADER:?}")));
            }
            header = true;
            continue;
        }
        let entry = entry(line).map_err(bad)?;
        if !named.insert((entry.kind.clone(), entry.hash)) {
            return Err(bad("this content is already listed for this type".into()));
        }
        entries.push(entry);
    }
    if !header {
        return Err(Error {
            line: number + 1,
            why: format!("no header line: {HEADER:?}"),
        });
    }
    Ok(entries)
}

fn entry(line: &str) -> Result<Entry, String> {
    let fields: Vec<&str> = line.split('\t').collect();
    let [kind, source, commit, path, licence, size, hash] = fields[..] else {
        return Err(format!("{} fields where 7 are expected", fields.len()));
    };
    if !below(kind) || kind.split('/').any(|part| part.starts_with('.')) {
        return Err(format!("not a file type: {kind:?}"));
    }
    // `-` would be read by git as an option, `::` as a program to run.
    if source.is_empty() || source.starts_with('-') || source.contains("::") {
        return Err(format!("not a source repository: {source:?}"));
    }
    if !matches!(commit.len(), 40 | 64) || !commit.bytes().all(hex) {
        return Err(format!("not a full commit id: {commit:?}"));
    }
    if !below(path) {
        return Err(format!("not a path in a repository: {path:?}"));
    }
    let spdx = |byte: u8| byte.is_ascii_alphanumeric() || b".-+() ".contains(&byte);
    if licence.trim().is_empty() || !licence.bytes().all(spdx) {
        return Err(format!("not a licence identifier: {licence:?}"));
    }
    let size = match size.bytes().all(|byte| byte.is_ascii_digit()) {
        true => size.parse().ok(),
        false => None,
    };
    let size = size.ok_or("not a size in bytes")?;
    let hash = digest(hash).ok_or_else(|| format!("not a BLAKE3 hash: {hash:?}"))?;
    Ok(Entry {
        kind: kind.into(),
        source: source.into(),
        commit: commit.into(),
        path: path.into(),
        licence: licence.into(),
        size,
        hash,
    })
}

/// A relative path that stays below where it starts.
fn below(path: &str) -> bool {
    path.split('/')
        .all(|part| !matches!(part, "" | "." | "..") && !part.contains('\0'))
}

/// A digit of a hash or of a commit id, as they are written here.
fn hex(byte: u8) -> bool {
    matches!(byte, b'0'..=b'9' | b'a'..=b'f')
}

/// The hash written as 64 hexadecimal digits.
fn digest(text: &str) -> Option<Hash> {
    if text.len() != 64 || !text.bytes().all(hex) {
        return None;
    }
    let mut bytes = [0; 32];
    for (at, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * at..2 * at + 2], 16).ok()?;
    }
    Some(Hash::from_bytes(bytes))
}
