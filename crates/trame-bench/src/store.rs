//! The store: a directory outside git that holds the files of the corpus,
//! each at `<store>/<type>/<hash>`, and in `<store>/.clones` what has been
//! fetched of their sources.

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_core::hash::Hash;

use crate::manifest::Entry;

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

/// Puts one file in the store. Says whether it had to be fetched: a file
/// already there and right is left as it is.
pub fn fetch(store: &Path, entry: &Entry) -> Result<bool, Error> {
    if state(store, entry)? == State::Right {
        return Ok(false);
    }
    let clone = store
        .join(".clones")
        .join(Hash::of(entry.source.as_bytes()).to_string());
    ensure_commit(&clone, entry)?;

    let blob = format!("{}:{}", entry.commit, entry.path);
    let size = git(&clone, &["cat-file", "-s", &blob])?;
    let size = String::from_utf8_lossy(&size);
    // Before the content is read: it is not larger than the manifest says.
    if size.trim().parse() != Ok(entry.size) {
        return Err(Error::Source(format!(
            "the source holds {} bytes, the manifest says {}",
            size.trim(),
            entry.size
        )));
    }
    let content = git(&clone, &["cat-file", "blob", &blob])?;
    let hash = Hash::of(&content);
    if hash != entry.hash {
        return Err(Error::Source(format!(
            "the source holds the content {hash}, the manifest says {}",
            entry.hash
        )));
    }

    let place = place(store, entry);
    let part = place.with_extension("part");
    fs::create_dir_all(store.join(&entry.kind))?;
    fs::write(&part, content)?;
    fs::rename(&part, &place)?;
    Ok(true)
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
