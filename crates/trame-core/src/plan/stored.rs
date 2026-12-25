//! How what nests in a plan is written and read back: as `serde` derives it,
//! and no deeper than a plan that runs.
//!
//! The derived reading calls itself for each level, and what is read may be
//! anything: it stops at [`MAX_NESTING`], where the check of a plan does.

use super::{MAX_NESTING, Num, Op};
use serde::de::{Deserializer, Error};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use std::cell::Cell;

thread_local! {
    /// How many operations and numbers are being read, each in the one
    /// before.
    static DEPTH: Cell<usize> = const { Cell::new(0) };
}

fn deeper<T, E: Error>(read: impl FnOnce() -> Result<T, E>) -> Result<T, E> {
    let depth = DEPTH.get();
    if depth == MAX_NESTING {
        return Err(E::custom("nested too deep"));
    }
    DEPTH.set(depth + 1);
    let read = read();
    DEPTH.set(depth);
    read
}

// `Op::serialize` and those like it are what is derived: `remote = "Self"`.

impl Serialize for Op {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        Op::serialize(self, to)
    }
}

impl<'de> Deserialize<'de> for Op {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Op, D::Error> {
        deeper(|| Op::deserialize(from))
    }
}

impl Serialize for Num {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        Num::serialize(self, to)
    }
}

impl<'de> Deserialize<'de> for Num {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Num, D::Error> {
        deeper(|| Num::deserialize(from))
    }
}

/// A codec, which its crate does not know how to write: its place among all
/// of them, as generated code says it.
pub(super) mod codec {
    use crate::plan::Codec;
    use serde::de::{Deserializer, Error};
    use serde::ser::Serializer;
    use serde::{Deserialize, Serialize};

    pub fn serialize<S: Serializer>(codec: &Codec, to: S) -> Result<S::Ok, S::Error> {
        (*codec as u8).serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<Codec, D::Error> {
        let place = u8::deserialize(from)?;
        let codec = Codec::ALL.get(usize::from(place)).copied();
        codec.ok_or_else(|| D::Error::custom("no such codec"))
    }
}
