//! The formats that a program knows without being given their description.
//!
//! A pack of formats is one block of bytes, made ahead of time from a
//! directory of descriptions ([`make`]). It holds for each what a parser
//! starts from, the lowering already done ([`lowered`]), and, for all of
//! them together, the machine code of their units ([`trame_jit::pack`]): two
//! formats that have a rule in common have its code once. The program that
//! carries a pack reads a file at once: it lowers nothing and compiles
//! nothing.
//!
//! `trame` carries the pack that `TRAME_FORMATS` names when it is built, an
//! absolute path ([`Formats::carried`]). Without it no format is known, and
//! the rest is as it was.
//!
//! ```sh
//! cargo xtask formats kaitai/formats /tmp/formats
//! TRAME_FORMATS=/tmp/formats cargo build --release -p trame-cli
//! ```
//!
//! The first line of a pack is its version. Then come the length of the
//! index, its hash and the index itself: the name, the licence and the
//! source of each format, and where the rest of it is, and where the texts of
//! the licences are ([`licences`]). Reading one format
//! reads the index and that, and nothing of the others. What is damaged is
//! found by its hash, or, for the code of a unit, is compiled again. **The
//! code is run, and nothing checks what it does**: a pack is trusted as the
//! program that carries it.
//!
//! [`lowered`]: trame_core::lower::stored

pub mod licences;
pub mod make;
#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use std::fmt;
use std::sync::OnceLock;

use trame_core::hash::Hash;
use trame_core::lower::{Lowered, stored};
use trame_core::model::{Library, store};
use trame_jit::Units;

use licences::Licences;

use crate::{Engine, Error, Functions, Parser, batch};

/// The first line of a pack: another way of writing one has another line.
const VERSION: &[u8] = b"trame formats 3\n";

/// How many bytes a length and a hash take.
const WORD: usize = 8;
const HASH: usize = 32;

/// What the program was built with.
const CARRIED: Option<&[u8]> = include!(concat!(env!("OUT_DIR"), "/formats.rs"));

/// A format of a pack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Format {
    /// The path of its description without `.ksy`: `image/png`.
    pub name: String,
    /// The licence that its description states, and those of the
    /// descriptions that it imports.
    pub licence: String,
    /// Where its description is.
    pub source: String,
    held: Slice,
}

/// Bytes of a pack, counted from the end of the index. What is in them holds a
/// hash of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Slice {
    at: u64,
    len: u64,
}

/// Bytes that are no pack of formats, or that are damaged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damaged;

impl fmt::Display for Damaged {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the formats that this program carries are damaged, or of another version")
    }
}

impl std::error::Error for Damaged {}

/// The index of a pack.
#[derive(Serialize, Deserialize)]
struct Index {
    /// In the order of their names.
    formats: Vec<Format>,
    /// A hash, then what it is of: [`Licences`].
    licences: Slice,
    /// Where the code of the units starts, after the index. It goes to the
    /// end.
    units: u64,
}

/// A pack of formats.
pub struct Formats {
    list: Vec<Format>,
    licences: Slice,
    /// What comes after the index.
    held: &'static [u8],
    /// The code of the units.
    units: &'static [u8],
}

impl Formats {
    /// The formats that this program carries: none when it was built without
    /// them.
    pub fn carried() -> Result<&'static Formats, Damaged> {
        static FORMATS: OnceLock<Result<Formats, Damaged>> = OnceLock::new();
        let read = || match CARRIED {
            Some(bytes) => Formats::of(bytes),
            None => Ok(Formats {
                list: Vec::new(),
                licences: Slice { at: 0, len: 0 },
                held: &[],
                units: &[],
            }),
        };
        FORMATS.get_or_init(read).as_ref().map_err(|why| *why)
    }

    /// The formats of a pack. It reads the index only.
    pub fn of(bytes: &'static [u8]) -> Result<Formats, Damaged> {
        let read = || {
            let rest = bytes.strip_prefix(VERSION)?;
            let (len, rest) = rest.split_first_chunk::<WORD>()?;
            let (hash, rest) = rest.split_first_chunk::<HASH>()?;
            let len = usize::try_from(u64::from_le_bytes(*len)).ok()?;
            let (index, held) = rest.split_at_checked(len)?;
            let index: Index = match Hash::of(index).bytes() == hash {
                true => postcard::from_bytes(index).ok()?,
                false => return None,
            };
            Some(Formats {
                units: held.get(usize::try_from(index.units).ok()?..)?,
                list: index.formats,
                licences: index.licences,
                held,
            })
        };
        read().ok_or(Damaged)
    }

    /// Each format, in the order of their names.
    pub fn list(&self) -> &[Format] {
        &self.list
    }

    /// The texts of the licences that the formats are under, and what their
    /// descriptions say of a copyright.
    pub fn licences(&self) -> Result<Licences, Damaged> {
        if self.list.is_empty() {
            return Ok(Licences::default());
        }
        let read = || {
            let (hash, text) = self.slice(self.licences)?.split_first_chunk::<HASH>()?;
            let right = Hash::of(text).bytes() == hash;
            right.then(|| postcard::from_bytes(text).ok())?
        };
        read().ok_or(Damaged)
    }

    /// The parser of the format of this name, run by this engine. Compiled
    /// code is taken from the pack where the processor has what it was made
    /// for, and compiled here where it has not.
    pub fn parser(&self, name: &str, engine: Engine) -> Result<Parser, Error> {
        let found = (self.list).binary_search_by_key(&name, |format| &format.name);
        let format = match found {
            Ok(at) => &self.list[at],
            Err(_) => return Err(Error::NotKnown(name.into())),
        };
        let (held, library) = self.held(format.held).ok_or(Error::Carried(Damaged))?;
        let units = Units::new().side_by_side(batch::cores());
        let units = units.with_pack(self.units);
        let parser = Parser::start(held, Vec::new(), engine, &Functions::new(), units)?;
        Ok(Parser {
            stored: Some(library),
            ..parser
        })
    }

    fn slice(&self, slice: Slice) -> Option<&'static [u8]> {
        let (at, len) = (
            usize::try_from(slice.at).ok()?,
            usize::try_from(slice.len).ok()?,
        );
        self.held.get(at..at.checked_add(len)?)
    }

    /// What a parser of a format starts from, and the bytes of its library:
    /// they are read at once only when something is computed with it.
    fn held(&self, slice: Slice) -> Option<((Library, Lowered), &'static [u8])> {
        let bytes = self.slice(slice)?;
        let (len, rest) = bytes.split_first_chunk::<WORD>()?;
        let len = usize::try_from(u64::from_le_bytes(*len)).ok()?;
        let (lowered, rest) = rest.split_at_checked(len)?;
        let (computes, bytes) = rest.split_first()?;
        let library = match computes {
            0 => Library {
                roots: Vec::new(),
                imports: Vec::new(),
            },
            _ => store::parse(bytes).ok()?,
        };
        Some(((library, stored::parse(lowered).ok()?), bytes))
    }
}

impl Parser {
    /// The parser of a format that this program carries ([`Formats`]), by its
    /// name: `image/png`. It always runs compiled code, from the first file.
    pub fn known(name: &str) -> Result<Parser, Error> {
        Parser::known_with(name, Engine::Compiled)
    }

    /// The same, with another engine.
    pub fn known_with(name: &str, engine: Engine) -> Result<Parser, Error> {
        let formats = Formats::carried().map_err(Error::Carried)?;
        formats.parser(name, engine)
    }
}
