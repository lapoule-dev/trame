//! What each value of a library is, and what is wrong with how it is used.
//!
//! [`faults`] looks at everything a library writes and says all that means
//! nothing: a condition that is a number, a field that is not there, a type
//! given three values where it takes two. It needs no file, knows nothing of
//! how a description is written nor of what an engine can read, and is the
//! same for a library that trame makes. What the enrichments of a library
//! say is checked by [`crate::model::check`], and not here.
//!
//! # What a value is
//!
//! [`Kind`] tells what a value is: a whole number, a boolean, a structure of
//! some type. Every expression has a kind, worked out from what it names.
//! [`Typing::kind`] gives it, or the first thing wrong in the expression.
//!
//! What cannot be told is [`Kind::Unknown`], and nothing is wrong with it:
//! what comes from a description that the library lacks, a type that nothing
//! defines where the description says that it may name some
//! ([`Type::opaque_types`](crate::model::Type::opaque_types)), what a
//! composite or a type parameter holds, and a value of which the fault is
//! told where it is written.
//!
//! # Names
//!
//! A name is that of a parameter, a field or an instance of the type that
//! writes the expression, and of no type around it. Beside them:
//!
//! - `_root` is the first type of the description;
//! - `_parent` is the type that reads this one, or what the use says its
//!   parent is. It is a structure of no known type when several types read
//!   this one, when none does, and for the first type of a description:
//!   another description that reads a type does not count as a reader;
//! - `_io` is the stream, `_index` the number of the element being read;
//! - `_` is the element just read, in what decides whether to read another
//!   (`repeat-until`) and in what the value must be (`valid`);
//! - `_on` is what a switch looks at, in its cases.
//!
//! # What bounds it
//!
//! A value may be worked out from others, each worked out from others still.
//! They are followed through [`MAX_LEVELS`] levels of expressions, and from
//! there by a list of those that wait for another, which has the length it
//! needs: a chain of values has no bound, and one of them is worked out
//! again only for each other that was too far from it. What is too deep by
//! itself, an expression or parents that are each named from the next, is
//! [`Wrong::TooDeep`]. The types themselves are never recursed over.

mod keys;
mod names;
mod sizes;
mod values;
mod wrong;

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};

use crate::expr;
use crate::lower::Sizes;
use crate::model::tree::Tree;
use crate::model::{Attr, Enum, Library};

pub use names::is_name;
use names::{Slot, State, Use, Worked};
pub use wrong::{Fault, Step, Wrong, path};

/// A member that no description can write: whether a field of the structure
/// itself has been read. It is what the lowering writes of a value that is
/// worked out elsewhere than where the structure that has it is named.
pub(crate) const IS_READ: &str = "?";

/// How many levels of expressions are gone through at once: those of an
/// expression, of the values it names, and so on. One takes four kilobytes
/// of stack at most in a debug build: half of what a thread has.
pub const MAX_LEVELS: usize = 4 * expr::MAX_DEPTH;

/// What a value is.
#[derive(Clone, Debug)]
pub enum Kind<'a> {
    /// A whole number.
    Int,
    Float,
    Bool,
    Str,
    Bytes,
    /// A list of whole numbers written out, none of which is said to be more
    /// than a byte holds: it is taken for bytes where bytes are wanted, and
    /// for a list elsewhere.
    Numbers,
    Enum(&'a Enum),
    /// A structure of the type at an index in the tree.
    Struct(usize),
    /// A structure of a type that is not known, or not one.
    AnyStruct,
    Stream,
    List(Box<Kind<'a>>),
    /// Something that is only handed on, or cast.
    Any,
    /// Not told: nothing is wrong with what is done to it.
    Unknown,
}

/// Where an expression stands: the type that writes it, and what the names
/// that only some places have are there.
#[derive(Clone, Debug)]
pub struct Scope<'a> {
    pub ty: usize,
    /// What `_` is.
    pub element: Option<Kind<'a>>,
    /// The field that reads what `_` is.
    pub read: Option<&'a Attr>,
    /// What `_on` is.
    pub on: Option<Kind<'a>>,
}

impl Scope<'_> {
    /// A place where only the type is known.
    pub fn of(ty: usize) -> Self {
        Scope {
            ty,
            element: None,
            read: None,
            on: None,
        }
    }
}

/// The kinds of the values of a library.
pub struct Typing<'a> {
    library: &'a Library,
    tree: Tree<'a>,
    /// Whether a description imports one that the library lacks.
    lacking: Vec<bool>,
    /// What each name of a type is.
    slots: Vec<HashMap<&'a str, Slot<'a>>>,
    /// The computed instances.
    worked: Vec<Worked<'a>>,
    kinds: RefCell<Vec<State<Kind<'a>>>>,
    /// The computed instance where the last thing worked out went too deep.
    reached: Cell<Option<usize>>,
    /// Where each type is read, in its own description.
    uses: Vec<Vec<Use<'a>>>,
    parents: RefCell<Vec<State<Kind<'a>>>>,
    /// Which types are always as long.
    fixed: Vec<bool>,
    /// What else has a size, once something asks.
    sizes: OnceCell<Sizes<'a>>,
    /// The names of the values of the enums that were looked into.
    labels: RefCell<HashMap<*const Enum, HashSet<&'a str>>>,
}

/// Everything wrong in a library, in the order it is written: each
/// description in turn, and in it each type before those nested in it. For
/// each expression only the first fault is told.
pub fn faults(library: &Library) -> Vec<Fault> {
    Typing::of(library).faults()
}
