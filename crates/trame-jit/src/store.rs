//! Compiled units on disk: what one process compiled, another takes up.
//!
//! A store is a directory with one file per unit, an entry. An entry holds
//! the machine code of the unit and its tables. The code of a unit names
//! nothing outside itself (see `emit`), so there is nothing to resolve when
//! it is placed again: it is copied into memory and called.
//!
//! **Whoever can write to the directory can run code in this process.** The
//! code of an entry runs with the rights of the process and nothing checks
//! what it does. The directory is trusted as the program itself is: give it
//! the same rights as the program. Nothing here defends against an entry
//! made to harm.
//!
//! Damage is another matter, and is found. An entry that is cut short,
//! whose checksum is wrong, that was written another way, or that was made
//! by another code generator, for another machine or for another unit, is
//! left aside: the unit is compiled and its entry written again.
//!
//! The name of an entry is the hash of everything its code depends on: the
//! key of the unit and what made the code ([`Maker`]).
//!
//! Several processes may use one directory at once. An entry is written
//! under a name of its own, then renamed: a reader sees a whole entry or
//! none. Two processes that compile the same unit write the same entry, and
//! the last one stays. Nothing waits for the disk: an entry that a loss of
//! power cut short is damage like any other. Nothing is ever removed, not
//! even what a process that was killed left under a temporary name.

use crate::emit;
use cranelift_codegen::isa::TargetIsa;
use std::collections::hash_map::RandomState;
use std::fs::{self, File};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use trame_core::hash::Hash;

/// The first line of an entry: another way of writing one has another line.
const VERSION: &[u8] = b"trame machine code 1\n";

/// How many bytes a hash takes.
const HASH: usize = 32;

/// What the code of a unit depends on besides the unit.
#[derive(Clone)]
pub(crate) struct Maker {
    /// The version of Cranelift.
    pub cranelift: String,
    /// The kind of machine.
    pub target: String,
    /// What its processor can do, as the compiler was told.
    pub features: String,
    /// The settings of the compiler.
    pub settings: String,
    /// The version of what generated code reads besides its arguments.
    pub layout: u32,
    /// The version of the code generated for a unit.
    pub code: u32,
    /// The same of a unit that writes, with what it reads.
    pub writing: u32,
}

impl Maker {
    /// This program, generating code for `machine`.
    pub fn new(machine: &dyn TargetIsa) -> Maker {
        let features: Vec<String> = (machine.isa_flags().iter())
            .map(|value| value.to_string())
            .collect();
        Maker {
            cranelift: cranelift_codegen::VERSION.to_string(),
            target: format!("{} {}", machine.name(), machine.triple()),
            features: features.join("\n"),
            settings: machine.flags().to_string(),
            layout: emit::LAYOUT,
            code: emit::CODE,
            writing: crate::write::CODE,
        }
    }

    /// The hash of all of it. Whatever has a length is preceded by it.
    pub fn hash(&self) -> Hash {
        let mut writing = Vec::new();
        for text in [
            &self.cranelift,
            &self.target,
            &self.features,
            &self.settings,
        ] {
            chunk(&mut writing, text.as_bytes());
        }
        writing.extend_from_slice(&self.layout.to_le_bytes());
        writing.extend_from_slice(&self.code.to_le_bytes());
        writing.extend_from_slice(&self.writing.to_le_bytes());
        Hash::of(&writing)
    }
}

/// The machine code of a unit, wherever it is placed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Loose {
    /// The address of the code is a multiple of this.
    pub align: u32,
    pub code: Vec<u8>,
    /// See `Code::tables`.
    pub tables: Vec<u8>,
}

/// The name of the entry of the unit `key`, whose code was made by the
/// [`Maker`] of this hash.
pub(crate) fn entry_name(maker: &Hash, key: &Hash) -> Hash {
    Hash::of(&[&maker.bytes()[..], key.bytes()].concat())
}

/// Adds a length and that many bytes.
pub(crate) fn chunk(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    out.extend_from_slice(bytes);
}

/// Takes `len` bytes off the front of `rest`.
pub(crate) fn take<'a>(rest: &mut &'a [u8], len: usize) -> Option<&'a [u8]> {
    let (taken, after) = rest.split_at_checked(len)?;
    *rest = after;
    Some(taken)
}

/// Takes what [`chunk`] wrote off the front of `rest`.
pub(crate) fn take_chunk<'a>(rest: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = u64::from_le_bytes(take(rest, 8)?.try_into().ok()?);
    take(rest, usize::try_from(len).ok()?)
}

impl Loose {
    /// The entry `name`: the version line, the name, the alignment, the
    /// code and the tables, each after its length, then the hash of all
    /// that comes before it.
    pub fn write(&self, name: &Hash) -> Vec<u8> {
        let mut out = VERSION.to_vec();
        out.extend_from_slice(name.bytes());
        out.extend_from_slice(&self.align.to_le_bytes());
        chunk(&mut out, &self.code);
        chunk(&mut out, &self.tables);
        let checksum = Hash::of(&out);
        out.extend_from_slice(checksum.bytes());
        out
    }

    /// Reads the entry `name` back. `None` when it is anything else than
    /// what [`Loose::write`] wrote under that name.
    pub fn read(entry: &[u8], name: &Hash) -> Option<Loose> {
        let (content, checksum) = entry.split_at_checked(entry.len().checked_sub(HASH)?)?;
        if Hash::of(content).bytes() != checksum {
            return None;
        }
        let mut rest = content.strip_prefix(VERSION)?;
        if take(&mut rest, HASH)? != name.bytes() {
            return None;
        }
        let align = u32::from_le_bytes(take(&mut rest, 4)?.try_into().ok()?);
        let code = take_chunk(&mut rest)?.to_vec();
        let tables = take_chunk(&mut rest)?.to_vec();
        rest.is_empty().then_some(Loose {
            align,
            code,
            tables,
        })
    }
}

/// What a store has for a unit.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Found {
    Code(Loose),
    /// An entry that cannot be used.
    Damaged,
    Nothing,
}

/// A directory of entries.
pub(crate) struct Store {
    dir: PathBuf,
    maker: Hash,
}

impl Store {
    /// Opens a store, making the directory when it is not there.
    pub fn open(dir: &Path, maker: &Maker) -> io::Result<Store> {
        fs::create_dir_all(dir)?;
        Ok(Store {
            dir: dir.to_path_buf(),
            maker: maker.hash(),
        })
    }

    /// The name of the entry of the unit `key`.
    pub fn name(&self, key: &Hash) -> Hash {
        entry_name(&self.maker, key)
    }

    pub fn path(&self, key: &Hash) -> PathBuf {
        self.dir.join(self.name(key).to_string())
    }

    /// Whether there is an entry for the unit `key`, damaged or not.
    pub fn has(&self, key: &Hash) -> bool {
        self.path(key).is_file()
    }

    pub fn get(&self, key: &Hash) -> Found {
        match fs::read(self.path(key)) {
            Ok(entry) => match Loose::read(&entry, &self.name(key)) {
                Some(loose) => Found::Code(loose),
                None => Found::Damaged,
            },
            Err(error) if error.kind() == ErrorKind::NotFound => Found::Nothing,
            Err(_) => Found::Damaged,
        }
    }

    /// Writes the entry of the unit `key`, in place of the one there is.
    pub fn put(&self, key: &Hash, loose: &Loose) -> io::Result<()> {
        // A process number is not enough: machines that share a directory
        // may have the same. Two writers never write to one file: the
        // second to choose a name that is taken gives up.
        let draw = RandomState::new().build_hasher().finish();
        let own = format!(
            "{}.{:x}.{draw:016x}.tmp",
            self.name(key),
            std::process::id()
        );
        let own = self.dir.join(own);
        let mut file = File::create_new(&own)?;
        let written = file.write_all(&loose.write(&self.name(key)));
        // Closed first: some systems do not rename a file that is open.
        drop(file);
        let kept = written.and_then(|()| fs::rename(&own, self.path(key)));
        if kept.is_err() {
            let _ = fs::remove_file(&own);
        }
        kept
    }
}
