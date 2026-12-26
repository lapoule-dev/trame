//! The manifest of the corpus: which files it holds, and where each comes
//! from.
//!
//! A text of tab-separated values, one file a line, after a line that names
//! the columns ([`HEADER`]). A line that starts with `#` is a comment. Any
//! other line that does not name a file is an error that gives its number.
//!
//! A line may name a part of a file in place of a whole file: a packet in
//! a capture. Its path is then the path of the file, `#`, the offset of the
//! first byte of the part, `+`, and the count of its bytes, both in decimal:
//! `tests/some.pcap#1234+56`. Its size and its hash are those of the part.
//! So the path of a whole file cannot hold `#`: what follows the first `#`
//! of a path is a part or an error, never the rest of a file name. Several
//! lines may take different parts of one file.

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
    /// Where it is in that commit: the path of a file, and after it, when
    /// the entry is a part of that file, `#`, its offset, `+`, its count
    /// ([`Entry::within`]).
    pub path: String,
    /// Its licence as the source states it: an SPDX identifier or
    /// expression, or `unstated`.
    pub licence: String,
    /// In bytes.
    pub size: u64,
    /// Of its content.
    pub hash: Hash,
}

/// A run of bytes of a file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Part {
    /// Where its first byte is, counted from the start of the file.
    pub offset: u64,
    /// How many bytes it has.
    pub count: u64,
}

impl Entry {
    /// The path of the file that holds the entry, and where the entry is in
    /// that file when it is not the whole of it. An error for an entry that
    /// no manifest may hold: one whose path is not a part after `#`, or
    /// whose part has not its size.
    pub fn within(&self) -> Result<(&str, Option<Part>), String> {
        let (file, part) = within(&self.path)?;
        sized(part, self.size)?;
        Ok((file, part))
    }
}

/// The size of a line is that of its part.
fn sized(part: Option<Part>, size: u64) -> Result<(), String> {
    match part {
        Some(part) if part.count != size => Err(format!(
            "the part has {} bytes, and the size says {size}",
            part.count
        )),
        _ => Ok(()),
    }
}

/// What a path of a manifest names: a file, and a part of it or the whole.
fn within(path: &str) -> Result<(&str, Option<Part>), String> {
    let Some((file, part)) = path.split_once('#') else {
        return Ok((path, None));
    };
    let numbers = part.split_once('+').and_then(|(offset, count)| {
        let (offset, count) = (number(offset)?, number(count)?);
        Some(Part { offset, count })
    });
    let Some(part) = numbers else {
        return Err(format!(
            "not a part of a file: {path:?}: after `#` come the offset of its \
             first byte, `+` and the count of its bytes, in decimal"
        ));
    };
    // Where it ends is a number too.
    if part.offset.checked_add(part.count).is_none() {
        return Err(format!(
            "not a part of a file: {path:?}: it ends past any size"
        ));
    }
    Ok((file, Some(part)))
}

/// A number written with decimal digits and nothing else.
fn number(text: &str) -> Option<u64> {
    match text.bytes().all(|byte| byte.is_ascii_digit()) {
        true => text.parse().ok(),
        false => None,
    }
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
    let (file, part) = within(path)?;
    if !below(file) {
        return Err(format!("not a path in a repository: {path:?}"));
    }
    let spdx = |byte: u8| byte.is_ascii_alphanumeric() || b".-+() ".contains(&byte);
    if licence.trim().is_empty() || !licence.bytes().all(spdx) {
        return Err(format!("not a licence identifier: {licence:?}"));
    }
    let size = number(size).ok_or("not a size in bytes")?;
    sized(part, size)?;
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
