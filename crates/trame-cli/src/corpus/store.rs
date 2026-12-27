//! The store: a directory outside git that holds the files of the corpus,
//! each at `<store>/<type>/<hash>`, and in `<store>/.clones` what has been
//! fetched of their sources. A part of a file that a line of the manifest
//! names is held as a file is: the store has its bytes, not those of the
//! file it was taken from.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_core::hash::Hash;

use super::manifest::Entry;

/// Where the store holds a file.
pub fn place(store: &Path, entry: &Entry) -> PathBuf {
    store.join(&entry.kind).join(entry.hash.to_string())
}

/// How a file of the store stands against its line of the manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Right,
    Missing,
    /// There, with another size or another content.
    Differs,
}

/// Looks at one file of the store.
pub fn state(store: &Path, entry: &Entry) -> io::Result<State> {
    let place = place(store, entry);
    let held = match fs::metadata(&place) {
        Ok(held) => held,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(State::Missing),
        Err(error) => return Err(error),
    };
    // The size first: a file of another size is not read.
    let right =
        held.is_file() && held.len() == entry.size && Hash::of(&fs::read(&place)?) == entry.hash;
    Ok(match right {
        true => State::Right,
        false => State::Differs,
    })
}

/// Why a file could not be fetched.
#[derive(Debug)]
pub enum Error {
    /// The store, or `git` itself, could not be used.
    Io(io::Error),
    /// What `git` said.
    Git(String),
    /// The source does not hold what the manifest says.
    Source(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(error) => error.fmt(f),
            Error::Git(said) => write!(f, "git: {said}"),
            Error::Source(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Error {
        Error::Io(error)
    }
}

impl Error {
    /// The same error again, for another entry that the same step failed.
    fn again(&self) -> Error {
        match self {
            Error::Io(error) => Error::Io(io::Error::new(error.kind(), error.to_string())),
            Error::Git(said) => Error::Git(said.clone()),
            Error::Source(why) => Error::Source(why.clone()),
        }
    }
}

/// Puts in the store what it does not hold of these entries, as the results
/// are asked for: one for each entry, in their order, that says whether the
/// entry had to be fetched. One that is already there and right is left as
/// it is.
///
/// A file is read from its source once, when the turn of the first entry in
/// it comes, for all the entries in it: the parts that many lines take of
/// one capture cost one reading, and one file is held in memory at a time.
pub fn fetch<'e>(
    store: &'e Path,
    entries: &'e [Entry],
) -> impl Iterator<Item = Result<bool, Error>> + 'e {
    // For the first entry in a file, all the entries in it, itself first.
    let mut together: Vec<Vec<usize>> = vec![Vec::new(); entries.len()];
    let mut firsts: HashMap<(&str, &str, &str), usize> = HashMap::new();
    // What is known of an entry before its turn.
    let mut known: Vec<Option<Result<bool, Error>>> = Vec::new();
    for (at, entry) in entries.iter().enumerate() {
        known.push(match entry.within() {
            Ok((file, _)) => {
                let file = (&*entry.source, &*entry.commit, file);
                together[*firsts.entry(file).or_insert(at)].push(at);
                None
            }
            Err(why) => Some(Err(Error::Source(why))),
        });
    }
    (0..entries.len()).map(move |at| {
        let together = std::mem::take(&mut together[at]);
        let in_it: Vec<&Entry> = together.iter().map(|&at| &entries[at]).collect();
        for (&at, fetched) in together.iter().zip(file(store, &in_it)) {
            known[at] = Some(fetched);
        }
        let never = || Err(Error::Source("in no file that was read".into()));
        known[at].take().unwrap_or_else(never)
    })
}

/// Puts in the store what it does not hold of the entries in one file, and
/// says of each whether it had to be fetched. Nothing is asked of the source
/// when the store holds them all.
fn file(store: &Path, entries: &[&Entry]) -> Vec<Result<bool, Error>> {
    let absent = |entry: &&Entry| Ok(state(store, entry)? != State::Right);
    let mut fetched: Vec<Result<bool, Error>> = entries.iter().map(absent).collect();
    let wanted = |at: &usize| matches!(fetched[*at], Ok(true));
    let wanted: Vec<usize> = (0..entries.len()).filter(wanted).collect();
    if wanted.is_empty() {
        return fetched;
    }
    let absent: Vec<&Entry> = wanted.iter().map(|&at| entries[at]).collect();
    match take(store, &absent) {
        Ok(taken) => {
            for (&at, taken) in wanted.iter().zip(taken) {
                fetched[at] = taken.map(|()| true);
            }
        }
        Err(error) => {
            for &at in &wanted {
                fetched[at] = Err(error.again());
            }
        }
    }
    fetched
}

/// Reads one file from its source, once, and puts in the store these
/// entries, which are all in it. An entry that the file does not hold as
/// the manifest says has an error of its own; a file that cannot be read is
/// one error for all.
fn take(store: &Path, entries: &[&Entry]) -> Result<Vec<Result<(), Error>>, Error> {
    let Some(first) = entries.first() else {
        return Ok(Vec::new());
    };
    let (file, _) = first.within().map_err(Error::Source)?;
    let clone = store
        .join(".clones")
        .join(Hash::of(first.source.as_bytes()).to_string());
    ensure_commit(&clone, first)?;

    let blob = format!("{}:{file}", first.commit);
    let said = git(&clone, &["cat-file", "-s", &blob])?;
    let said = String::from_utf8_lossy(&said);
    let not_a_size = |_| Error::Git(format!("not a size: {:?}", said.trim()));
    let size: u64 = said.trim().parse().map_err(not_a_size)?;
    // Before the content is read: a whole file is not larger than the
    // manifest says, and a part is in its file.
    let ranges: Vec<_> = entries.iter().map(|entry| range(entry, size)).collect();
    if ranges.iter().all(Result::is_err) {
        return Ok(ranges.into_iter().map(|range| range.map(drop)).collect());
    }
    let content = git(&clone, &["cat-file", "blob", &blob])?;
    let put = |(entry, range): (&&Entry, Result<Range<u64>, Error>)| {
        let range = range?;
        let bytes = cut(&content, &range).ok_or_else(|| {
            let (given, end) = (content.len(), range.end);
            Error::Source(format!(
                "the source gave {given} bytes of {file}, of which {end} are needed"
            ))
        })?;
        let hash = Hash::of(bytes);
        if hash != entry.hash {
            return Err(Error::Source(format!(
                "the source holds the content {hash}, the manifest says {}",
                entry.hash
            )));
        }
        let place = place(store, entry);
        let part = place.with_extension("part");
        fs::create_dir_all(store.join(&entry.kind))?;
        fs::write(&part, bytes)?;
        fs::rename(&part, &place)?;
        Ok(())
    };
    Ok(entries.iter().zip(ranges).map(put).collect())
}

/// The largest file that is read for the parts that lines take of it. A whole
/// file is held to the size that its line says; the file of a part has no
/// line of its own, so this bounds it.
const MOST_READ: u64 = 1 << 28;

/// Where an entry is in its file, which has this size in the source: the
/// whole of a file of the size the manifest says, or a part that does not
/// go past the end.
fn range(entry: &Entry, size: u64) -> Result<Range<u64>, Error> {
    let (file, part) = entry.within().map_err(Error::Source)?;
    let Some(part) = part else {
        return match size == entry.size {
            true => Ok(0..size),
            false => Err(Error::Source(format!(
                "the source holds {size} bytes, the manifest says {}",
                entry.size
            ))),
        };
    };
    // The file is read whole for its parts, and nothing in the manifest says
    // how large it is.
    if size > MOST_READ {
        return Err(Error::Source(format!(
            "{file} has {size} bytes in the source: a part is taken of a file of {MOST_READ} bytes at most"
        )));
    }
    match part.offset.checked_add(part.count) {
        Some(end) if end <= size => Ok(part.offset..end),
        _ => Err(Error::Source(format!(
            "the part {}+{} goes past the end of {file}, of which the source holds {size} bytes",
            part.offset, part.count
        ))),
    }
}

/// These bytes of a content, when it has them all.
fn cut<'c>(content: &'c [u8], range: &Range<u64>) -> Option<&'c [u8]> {
    let (start, end) = (range.start.try_into().ok()?, range.end.try_into().ok()?);
    content.get::<Range<usize>>(start..end)
}

/// Makes the clone of a source hold the commit of an entry.
fn ensure_commit(clone: &Path, entry: &Entry) -> Result<(), Error> {
    if !clone.join("HEAD").exists() {
        fs::create_dir_all(clone)?;
        git(clone, &["init", "--quiet", "--bare"])?;
    }
    // Set again each time: a run that stopped half way leaves it unset.
    git(clone, &["config", "remote.origin.url", &entry.source])?;
    let commit = format!("{}^{{commit}}", entry.commit);
    if git(clone, &["cat-file", "-e", &commit]).is_ok() {
        return Ok(());
    }
    // One commit, and its files only when they are asked for.
    git(
        clone,
        &[
            "fetch",
            "--quiet",
            "--no-tags",
            "--depth=1",
            "--filter=blob:none",
            "origin",
            &entry.commit,
        ],
    )?;
    Ok(())
}

/// Runs `git` on a clone and gives what it wrote.
fn git(clone: &Path, args: &[&str]) -> Result<Vec<u8>, Error> {
    let ran = Command::new("git")
        .arg("--git-dir")
        .arg(clone)
        // A transfer that stalls ends; nothing waits for an answer.
        .args([
            "-c",
            "http.lowSpeedLimit=1000",
            "-c",
            "http.lowSpeedTime=60",
        ])
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_ALLOW_PROTOCOL", "https:ssh:file")
        .output()?;
    if !ran.status.success() {
        let said = String::from_utf8_lossy(&ran.stderr);
        return Err(Error::Git(match said.trim() {
            "" => ran.status.to_string(),
            said => said.into(),
        }));
    }
    Ok(ran.stdout)
}

#[cfg(test)]
mod tests {
    use super::{Entry, Error, MOST_READ, cut, range};
    use trame_core::hash::Hash;

    #[test]
    fn a_part_is_taken_of_a_file_of_a_bounded_size() {
        let bytes = b"abcd";
        let entry = Entry {
            kind: "some/type".into(),
            source: "https://example.org/some.git".into(),
            commit: "0".repeat(40),
            path: "captures/one#2+4".into(),
            licence: "MIT".into(),
            size: 4,
            hash: Hash::of(bytes),
        };
        assert_eq!(range(&entry, MOST_READ).ok(), Some(2..6));
        let Err(Error::Source(why)) = range(&entry, MOST_READ + 1) else {
            panic!("a file past the bound is read for a part");
        };
        assert_eq!(
            why,
            "captures/one has 268435457 bytes in the source: a part is taken of a file of \
             268435456 bytes at most"
        );
        // A whole file is held to its line, whatever the bound.
        let whole = Entry {
            path: "captures/one".into(),
            size: MOST_READ + 1,
            ..entry
        };
        assert_eq!(range(&whole, MOST_READ + 1).ok(), Some(0..MOST_READ + 1));
    }

    #[test]
    fn bytes_that_a_content_has_not_are_not_cut() {
        let content = b"abcdef";
        assert_eq!(cut(content, &(2..4)), Some(&b"cd"[..]));
        assert_eq!(cut(content, &(0..6)), Some(&content[..]));
        assert_eq!(cut(content, &(6..6)), Some(&b""[..]));
        // Past what the source gave, and past what a machine holds.
        assert_eq!(cut(content, &(4..7)), None);
        assert_eq!(cut(content, &(7..7)), None);
        assert_eq!(cut(content, &(u64::MAX - 1..u64::MAX)), None);
    }
}
