//! Functions that read a type and stand outside the plan: one that a
//! description names and does not define (`ks-opaque-types`), written in
//! Rust by whoever uses this library.
//!
//! They are given to an engine as those of `process` are, by name, in
//! [`Functions`], and a plan holds the name alone
//! ([`Decoder::Type`](super::Decoder::Type)). A [`Function`](super::Function)
//! takes all the bytes of a field and gives others. A [`Reader`] is shown
//! the bytes from where the type stands to the end of what it stands in, and
//! says how many of them it read and what it found there: what follows the
//! type is read after those.
//!
//! ```
//! use trame_core::found::Found;
//! use trame_core::plan::{Arg, Functions, Reader};
//!
//! /// Two numbers of one byte, this far apart in the file.
//! struct Point {
//!     apart: usize,
//! }
//!
//! impl Reader for Point {
//!     fn read(&self, bytes: &[u8]) -> Result<(usize, Found), String> {
//!         let (Some(x), Some(y)) = (bytes.first(), bytes.get(self.apart)) else {
//!             return Err(format!("{} bytes hold no point", bytes.len()));
//!         };
//!         let found = [("x", Found::int(*x)), ("y", Found::int(*y))];
//!         Ok((self.apart + 1, Found::structure(found)))
//!     }
//! }
//!
//! let functions = Functions::new()
//!     .with_type("point", |args| match *args {
//!         [Arg::Int(apart @ 1..=8)] => Ok(Box::new(Point { apart: apart as usize })),
//!         _ => Err("it takes a number from 1 to 8".into()),
//!     })
//!     // One that keeps nothing may be a closure.
//!     .with_type("nested::rest", |_| {
//!         Ok(Box::new(|bytes: &[u8]| Ok((bytes.len(), Found::bytes(bytes)))))
//!     });
//! assert!(functions.has_type("point") && functions.has_type("nested::rest"));
//! // Those of `process` are other functions.
//! assert!(!functions.has("point"));
//! ```

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use super::function::{Arg, Broken, Functions, guarded};
use crate::found::Found;

/// What reads a type, made from the arguments that the description gives it.
/// A closure from bytes to what it read is one.
pub trait Reader {
    /// How many of these bytes the type takes, from the first on, and what
    /// it holds. Or why they are not the type: then they do not match, and
    /// that is the reason told.
    ///
    /// The bytes go to the end of what the type stands in, which may be far
    /// past the end of the type. It may take none.
    fn read(&self, bytes: &[u8]) -> Result<(usize, Found), String>;

    /// The same, for what may take longer than reading so many bytes once
    /// does, or may nest deep: it is told what is left to the run, takes the
    /// steps it needs from there, and gives up when they are not enough.
    fn read_within(&self, bytes: &[u8], left: &mut Left) -> Result<(usize, Found), NotRead> {
        let _ = left;
        Ok(self.read(bytes)?)
    }

    /// How many steps making it from its arguments is worth, when that is
    /// more than keeping them. The arguments may come from the file, and
    /// nothing else counts how many there are.
    ///
    /// A run takes them each time it makes one, and keeps what it made: it
    /// reads with it again wherever the arguments are the same. It keeps
    /// [`MOST_MADE`] of them, of every type, then starts to keep them anew.
    fn making(&self) -> u64 {
        0
    }
}

impl<F: Fn(&[u8]) -> Result<(usize, Found), String>> Reader for F {
    fn read(&self, bytes: &[u8]) -> Result<(usize, Found), String> {
        self(bytes)
    }
}

/// What is left to a run where it asks for a type to be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Left {
    /// The steps it may still take. A reader takes those it needs from
    /// here. When none is left and it gave up, the run gives up for want of
    /// steps.
    pub steps: u64,
    /// How many levels of [`MAX_DEPTH`](super::MAX_DEPTH) the run is not
    /// in: it is on the same stack, and as many as it is in are taken there.
    pub levels: usize,
}

/// Why a [`Reader`] gives nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotRead {
    /// The bytes are not what it reads: there is no match.
    No(String),
    /// It stopped before it knew, which ends the run with an error.
    GaveUp(String),
}

impl From<String> for NotRead {
    fn from(why: String) -> NotRead {
        NotRead::No(why)
    }
}

/// What makes a reader from its arguments, or says why it cannot.
pub(super) type TypeMaker = dyn Fn(&[Arg<'_>]) -> Result<Box<dyn Reader>, String> + Send + Sync;

impl Functions {
    /// These, and one more that reads a type, by the name that descriptions
    /// give it: `hello_world`, or the whole path as it is written,
    /// `other::nested`. `make` is called with the arguments each time the
    /// type is to be read, and what it makes is asked once, unless making it
    /// takes steps ([`Reader::making`]). A type that is there already takes
    /// the new function.
    pub fn with_type(
        mut self,
        name: &str,
        make: impl Fn(&[Arg<'_>]) -> Result<Box<dyn Reader>, String> + Send + Sync + 'static,
    ) -> Functions {
        self.types.insert(name.into(), Arc::new(make));
        self
    }

    /// Whether there is a function that reads the type of that name.
    pub fn has_type(&self, name: &str) -> bool {
        self.types.contains_key(name)
    }

    /// What the function that reads the type of that name says of `bytes`.
    /// The one place that calls one, as `Functions::decode` is for the
    /// others.
    pub(super) fn read(
        &self,
        name: &str,
        args: &[Arg<'_>],
        bytes: &[u8],
        left: &mut Left,
        made: &mut Made,
    ) -> Result<Result<(usize, Found), NotRead>, Broken> {
        let Some(make) = self.types.get(name) else {
            return Err(Broken::TypeNotGiven(name.into()));
        };
        guarded(name, || {
            if let Some(reader) = made.of(name, args) {
                return reader.read_within(bytes, left);
            }
            let reader = make(args)?;
            let making = reader.making();
            if making == 0 {
                return reader.read_within(bytes, left);
            }
            let more = left.steps.checked_sub(making);
            left.steps = more.unwrap_or(0);
            more.ok_or_else(|| NotRead::GaveUp("no step is left to make it".into()))?;
            made.keep(name, args, reader).read_within(bytes, left)
        })
    }
}

/// How many readers that take steps to make a run keeps.
pub const MOST_MADE: usize = 256;

/// What a run made that takes steps to make ([`Reader::making`]): by the
/// name of the type, then by the arguments, as they are written.
#[derive(Default)]
pub(super) struct Made {
    kept: HashMap<String, HashMap<String, Box<dyn Reader>>>,
    count: usize,
}

impl fmt::Debug for Made {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} readers", self.count)
    }
}

impl Made {
    fn of(&self, name: &str, args: &[Arg<'_>]) -> Option<&dyn Reader> {
        let of = self.kept.get(name)?;
        of.get(&format!("{args:?}")).map(Box::as_ref)
    }

    /// Keeps one that is not there yet.
    fn keep(&mut self, name: &str, args: &[Arg<'_>], reader: Box<dyn Reader>) -> &dyn Reader {
        if self.count == MOST_MADE {
            *self = Made::default();
        }
        self.count += 1;
        let of = self.kept.entry(name.into()).or_default();
        let kept = of.entry(format!("{args:?}")).or_insert(reader);
        &**kept
    }
}
