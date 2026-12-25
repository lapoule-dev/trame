//! The stored form of what the lowering gives: a parser starts from it, and
//! lowers nothing.
//!
//! The first line is the version. Then comes the [`Lowered`] as `serde` and
//! `postcard` write it, then the hash of all that is before it. Bytes that
//! are cut short, or that are not those that were written, are refused.
//!
//! What says how each type is written is its declaration: the order of the
//! fields of a structure, and that of the choices of an `enum`. Changing one
//! of those makes what is stored mean something else, and takes a new
//! version line. A test holds the hash of what is written, to say so.
//!
//! Nothing here says that the plan can run: an engine checks a plan that was
//! read as it checks any other, before it runs it. What nests in it is
//! bounded by [`MAX_NESTING`](crate::plan::MAX_NESTING) as it is read. A plan
//! that nests deeper is one that no engine runs, and it is written and not
//! read.

use super::{Lowered, Reading};
use crate::hash::Hash;
use std::fmt;

const VERSION: &[u8] = b"trame lowered 1\n";

/// How many bytes the hash at the end takes.
const HASH: usize = 32;

/// Why bytes are not a stored lowering.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// They do not start as this version does.
    Version,
    /// They were cut short or changed since they were written.
    Damaged,
    /// They say nothing that a lowering gives.
    Content,
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Refused::Version => "not a stored lowering of this version",
            Refused::Damaged => "a stored lowering that is damaged",
            Refused::Content => "a stored lowering that says nothing",
        })
    }
}

impl std::error::Error for Refused {}

/// The stored form of what the lowering gave.
pub fn to_bytes(lowered: &Lowered) -> Vec<u8> {
    let mut out = postcard::to_extend(lowered, VERSION.to_vec())
        .expect("a list takes any number of bytes, and all has a known length");
    let checksum = Hash::of(&out);
    out.extend_from_slice(checksum.bytes());
    out
}

/// What the lowering gave, from what [`to_bytes`] wrote.
pub fn parse(bytes: &[u8]) -> Result<Lowered, Refused> {
    if !bytes.starts_with(VERSION) {
        return Err(Refused::Version);
    }
    let (content, checksum) = (bytes.len().checked_sub(HASH))
        .and_then(|len| bytes.split_at_checked(len))
        .ok_or(Refused::Damaged)?;
    if Hash::of(content).bytes() != checksum {
        return Err(Refused::Damaged);
    }
    let content = content.strip_prefix(VERSION).ok_or(Refused::Damaged)?;
    match postcard::take_from_bytes(content) {
        Ok((lowered, [])) if fits(&lowered) => Ok(lowered),
        _ => Err(Refused::Content),
    }
}

/// Whether what names a field or an enum by its place names one that is
/// there.
fn fits(lowered: &Lowered) -> bool {
    let fields = lowered.plan.fields.len();
    let field = |at: u32| (at as usize) < fields;
    let each = |of: &super::Field| {
        let named = of.names.is_none_or(|names| names < lowered.enums.len());
        let held = match of.reading {
            Reading::Column { each, .. } => field(each),
            _ => true,
        };
        named && held
    };
    lowered.fields.len() == fields
        && lowered.fields.iter().all(each)
        && lowered.gathered.keys().flatten().all(|&at| field(at))
}
