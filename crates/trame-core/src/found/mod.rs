//! What a function found where a description names a type that it does not
//! define: a value of the data, made in Rust.
//!
//! The plan does not read such a type: whoever runs the plan gives a
//! function that does ([`Reader`](crate::plan::Reader)), and what it found
//! is a [`Found`]. It is a value as any other of the data: a structure with
//! its members, a list, text, bytes, a number. [`crate::json`] writes it with
//! the rules of a field, and an expression asks for its members by their
//! names.
//!
//! ```
//! use trame_core::found::{Found, Kind};
//!
//! let found = Found::structure([
//!     ("size", Found::int(3)),
//!     ("tags", Found::list([Found::text("a"), Found::bytes(b"\x0f")])),
//! ]);
//! assert_eq!(found.to_string(), r#"{"size":3,"tags":["a","0f"]}"#);
//! let size = found.root().member("size").unwrap();
//! assert_eq!(size.kind(), Kind::Int(3));
//! ```
//!
//! # How it is kept
//!
//! A value is one run of bytes, however much it holds: a run of a plan keeps
//! what was found in one of its streams, where it counts for what it takes.
//! [`Found::write`] gives these bytes and [`Item::of`] reads them again, and
//! refuses any that nothing wrote.
//!
//! First come the names, each once however many structures have a member of
//! that name, then the value. A value is a byte that says what it is, then
//! what it holds: a whole number takes as many bytes as it needs, and a list
//! or a structure says how many it takes, so that it can be passed over.
//!
//! Nothing here calls itself, however deep a value nests. A run takes one
//! that nests [`MAX_NESTED`] deep at most.

mod build;
mod read;

use std::fmt;

use crate::contents;
use crate::plan::MAX_DEPTH;

pub(crate) use build::{Builder, size_of_chunk, size_of_int};
pub use read::{Event, Events, Held, Item, Kind};

/// How many lists and structures may be inside one another in what a run
/// takes: as many as a run may put inside one another itself.
pub const MAX_NESTED: usize = MAX_DEPTH;

/// The byte that says what a value is.
mod tag {
    pub const NULL: u8 = 0;
    pub const FALSE: u8 = 1;
    pub const TRUE: u8 = 2;
    pub const INT: u8 = 3;
    pub const FLOAT: u8 = 4;
    pub const SINGLE: u8 = 5;
    pub const TEXT: u8 = 6;
    pub const BYTES: u8 = 7;
    pub const LIST: u8 = 8;
    pub const STRUCTURE: u8 = 9;
    pub const NAMED: u8 = 10;
    pub const UNDECODED: u8 = 11;
    pub const PATH: u8 = 12;
}

/// A value that was found. Two are equal when they are written the same:
/// a whole number is not a float, and floats are the same when their bits
/// are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The names of members and of numbers, end to end, each after its
    /// length.
    names: Vec<u8>,
    /// The value.
    value: Vec<u8>,
    /// How many lists and structures are inside one another in it.
    nested: usize,
}

impl Found {
    fn one(write: impl FnOnce(&mut Builder)) -> Found {
        let mut builder = Builder::default();
        write(&mut builder);
        builder.finish()
    }

    /// Nothing, where something could be.
    pub fn null() -> Found {
        Found::one(Builder::null)
    }

    pub fn bool(value: bool) -> Found {
        Found::one(|one| one.bool(value))
    }

    /// A whole number. Those of a file are within 64 bits, with a sign or
    /// without.
    pub fn int(value: impl Into<i128>) -> Found {
        Found::one(|one| one.int(value.into()))
    }

    pub fn float(value: f64) -> Found {
        Found::one(|one| one.float(value))
    }

    /// A float of four bytes: it is written with the digits of four.
    pub fn single(value: f32) -> Found {
        Found::one(|one| one.single(value))
    }

    pub fn text(value: &str) -> Found {
        Found::one(|one| one.text(value))
    }

    pub fn bytes(value: &[u8]) -> Found {
        Found::one(|one| one.bytes(value))
    }

    /// A number that has a name, as a value of an enum has.
    pub fn named(name: &str, value: impl Into<i128>) -> Found {
        Found::one(|one| one.named(name, value.into()))
    }

    /// Text that is not decoded: the encoding it is said to be in, and its
    /// bytes.
    pub fn undecoded(encoding: Option<&str>, bytes: &[u8]) -> Found {
        Found::one(|one| one.undecoded(encoding, bytes))
    }

    /// Another structure of what was found, by the way to it from the first:
    /// the names and the places in lists that lead there, joined by `/`. The
    /// data says so what an instance is that is computed as a structure.
    pub fn path(path: &str) -> Found {
        Found::one(|one| one.path(path))
    }

    /// These, in this order.
    pub fn list(items: impl IntoIterator<Item = Found>) -> Found {
        Found::one(|all| {
            all.list();
            items.into_iter().for_each(|item| all.found(item.root()));
            all.close();
        })
    }

    /// A structure with these members, in this order. Of two of one name,
    /// both are written and the first is the one a name asks for.
    pub fn structure<'n>(members: impl IntoIterator<Item = (&'n str, Found)>) -> Found {
        Found::one(|all| {
            all.structure();
            for (name, value) in members {
                all.key(name);
                all.found(value.root());
            }
            all.close();
        })
    }

    pub fn root(&self) -> Item<'_> {
        Item::new(&self.names, &self.value)
    }

    /// How many lists and structures are inside one another in it, itself
    /// included.
    pub fn nested(&self) -> usize {
        self.nested
    }

    /// How many bytes [`Found::write`] gives.
    pub fn size(&self) -> usize {
        size_of::<u64>() + self.names.len() + self.value.len()
    }

    /// The value that these bytes are: a copy of what [`Item::of`] gives.
    pub fn read(bytes: &[u8]) -> Option<Found> {
        let item = Item::of(bytes)?;
        Some(Found::one(|one| one.found(item)))
    }

    /// Where a part of it is in it, and the part that is there.
    pub(crate) fn place(&self, item: Item) -> usize {
        item.address() - self.value.as_ptr() as usize
    }

    pub(crate) fn part(&self, place: usize) -> Item<'_> {
        Item::new(&self.names, &self.value[place..])
    }

    /// The bytes it is, after those of `out`: see [`Item::of`].
    pub fn write(&self, out: &mut Vec<u8>) {
        out.reserve(self.size());
        out.extend_from_slice(&(self.names.len() as u64).to_le_bytes());
        out.extend_from_slice(&self.names);
        out.extend_from_slice(&self.value);
    }
}

/// As JSON, on one line.
impl fmt::Display for Found {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut all = contents::Builder::default();
        all.found(self.root(), "");
        fmt::Display::fmt(&all.finish(), f)
    }
}
