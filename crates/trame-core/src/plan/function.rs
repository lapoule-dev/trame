//! Functions that decode bytes and stand outside the plan: those a
//! description names in `process`, written in Rust by whoever uses this
//! library.
//!
//! A plan holds the name of such a function and what it is handed
//! ([`Decoder::Function`](super::Decoder::Function)), never the function:
//! two plans that name the same one are the same plan, wherever they run.
//! The function itself is given to the engine that runs the plan, by name,
//! in [`Functions`]. Both engines call it here.
//!
//! It is called as Kaitai says of one: it is made from its arguments, then
//! asked for the bytes it decodes to.
//!
//! ```
//! use trame_core::plan::{Arg, Function, Functions};
//!
//! /// Adds a number to every byte.
//! struct Shift(u8);
//!
//! impl Function for Shift {
//!     fn decode(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
//!         Ok(bytes.iter().map(|byte| byte.wrapping_add(self.0)).collect())
//!     }
//! }
//!
//! let functions = Functions::new()
//!     .with("shift", |args| match args {
//!         [Arg::Int(by)] => Ok(Box::new(Shift(*by as u8))),
//!         _ => Err("it takes one number".into()),
//!     })
//!     // One that keeps nothing may be a closure.
//!     .with("reversed", |_| {
//!         Ok(Box::new(|bytes: &[u8]| Ok(bytes.iter().rev().copied().collect())))
//!     });
//! assert!(functions.has("shift") && functions.has("reversed"));
//! ```
//!
//! To write a file with other values, a function says the way back too
//! ([`Function::encode`]), or two closures do ([`BothWays`]):
//!
//! ```
//! use trame_core::plan::{BothWays, Functions};
//!
//! let reversed = |bytes: &[u8]| Ok(bytes.iter().rev().copied().collect());
//! let functions = Functions::new()
//!     .with("reversed", move |_| Ok(Box::new(BothWays(reversed, reversed))));
//! ```
//!
//! What a function does while it works is its own: how long it takes and
//! what it allocates are not bounded by the run, which counts the bytes it
//! reads and those it gives. It runs on the stack of the run, which may be
//! deep: one that needs much of it takes a thread of its own.

use super::nodes::{Sort, is_own};
use super::reader::TypeMaker;
use super::run::Recorded;
use super::stream::bytes_at;
use super::{Decoder, Num, Op, Plan, RUN_STEP};
use serde::{Deserialize, Serialize};
use std::any::Any;
use std::collections::BTreeMap;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use crate::contents::Contents;
use crate::encoding::utf8;

/// The most arguments a function is handed.
pub const MAX_ARGS: usize = 16;

/// A function that decodes bytes, made from its arguments. A closure from
/// bytes to bytes is one.
pub trait Function {
    /// The bytes that these decode to, or why they do not decode: then they
    /// do not match, and that is the reason told.
    fn decode(&self, bytes: &[u8]) -> Result<Vec<u8>, String>;

    /// Bytes that decode to these, or why there are none: what a file is
    /// written with. Nothing for a function with no way back: what it decodes
    /// is then not written with other values. The file is read again, so
    /// bytes that decode to others are found out.
    fn encode(&self, bytes: &[u8]) -> Option<Result<Vec<u8>, String>> {
        let _ = bytes;
        None
    }
}

/// Two closures from bytes to bytes: one that decodes, then one that encodes.
#[derive(Clone, Copy, Debug)]
pub struct BothWays<D, E>(pub D, pub E);

impl<D, E> Function for BothWays<D, E>
where
    D: Fn(&[u8]) -> Result<Vec<u8>, String>,
    E: Fn(&[u8]) -> Result<Vec<u8>, String>,
{
    fn decode(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        self.0(bytes)
    }

    fn encode(&self, bytes: &[u8]) -> Option<Result<Vec<u8>, String>> {
        Some(self.1(bytes))
    }
}

impl<F: Fn(&[u8]) -> Result<Vec<u8>, String>> Function for F {
    fn decode(&self, bytes: &[u8]) -> Result<Vec<u8>, String> {
        self(bytes)
    }
}

/// The most lists that hold one another, in an argument of a function.
pub const MAX_LISTS: u8 = 16;

/// An argument handed to a function.
#[derive(Clone, Debug, PartialEq)]
pub enum Arg<'a> {
    /// A number: signed, 64 bits wide, as those of a plan are.
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(&'a str),
    Bytes(&'a [u8]),
    /// An array: its elements in their order, all of one sort. The run
    /// takes a step for each, so there are as many as it has steps left at
    /// most; [`MAX_LISTS`] lists hold one another at most.
    List(Vec<Arg<'a>>),
    /// A stream: all its bytes, those that were read included, and where it
    /// stands among them, counted from the first (`_io.pos`). It is where it
    /// stands when the function is called: for one of `process`, after the
    /// bytes that are to be decoded. The function moves nothing: what it
    /// reads there is read again by whoever comes next.
    Stream {
        bytes: &'a [u8],
        pos: u64,
    },
    /// A structure, as its data: [`Contents::to_json`] of it is what the
    /// data of the file has in its place.
    ///
    /// It is what was read when the function is called. A structure that was
    /// read to its end has its instances, the computed ones too, but for
    /// those that cannot be read or worked out, as in the data of a file. One
    /// that is still being read (`_parent`, `_root`) has what was read of it
    /// before: neither the field that the function is for, nor the structure
    /// that this field is in, nor an instance that is read later. None of
    /// its own computed instances is there, as what they name may not be
    /// read yet. A function asks for nothing: Kaitai hands an object, and
    /// reads an instance when it is asked of it.
    ///
    /// Putting it together takes steps of the run, more of them the more it
    /// holds: a function that is handed all that was read, for each element
    /// of a long array, ends the run.
    Tree(Contents<'a>),
}

/// An argument of a function as a plan says it: numbers are worked out where
/// the decoder stands; strings and bytes are constants of the plan, or stand
/// somewhere in the run, where a list does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Given {
    Int(Num),
    /// False for zero, true for any other number.
    Bool(Num),
    /// The 64 bits of a float of eight bytes.
    Float(Num),
    /// One of these strings: see [`one_of`].
    Str {
        on: Num,
        of: Vec<String>,
    },
    /// One of these runs of bytes: see [`one_of`].
    Bytes {
        on: Num,
        of: Vec<Vec<u8>>,
    },
    /// What stands in the run, in the input or in a stream: bytes or a
    /// string of `len` bytes from the address `at`, or a list of `len`
    /// elements whose last record is at that address ([`Held`]). The
    /// decoder fails when that does not stand there.
    Held {
        of: Held,
        at: Num,
        len: Num,
    },
}

impl Given {
    /// The numbers it works out: one, or two.
    pub fn nums(&self) -> impl Iterator<Item = &Num> {
        let (first, second) = match self {
            Given::Int(value) | Given::Bool(value) | Given::Float(value) => (value, None),
            Given::Str { on, .. } | Given::Bytes { on, .. } => (on, None),
            Given::Held { at, len, .. } => (at, Some(len)),
        };
        [first].into_iter().chain(second)
    }

    /// The same, to put others in their place.
    pub(crate) fn nums_mut(&mut self) -> impl Iterator<Item = &mut Num> {
        let (first, second) = match self {
            Given::Int(value) | Given::Bool(value) | Given::Float(value) => (value, None),
            Given::Str { on, .. } | Given::Bytes { on, .. } => (on, None),
            Given::Held { at, len, .. } => (at, Some(len)),
        };
        [first].into_iter().chain(second)
    }

    /// What is handed, each number worked out by `num`. The plan is checked:
    /// there is a constant to choose.
    pub(super) fn worked_out(&self, num: impl Fn(&Num) -> i64) -> Handed<'_> {
        let known = match self {
            Given::Int(value) => Arg::Int(num(value)),
            Given::Bool(value) => Arg::Bool(num(value) != 0),
            Given::Float(value) => Arg::Float(f64::from_bits(num(value) as u64)),
            Given::Str { on, of } => Arg::Str(&of[one_of(num(on), of.len())]),
            Given::Bytes { on, of } => Arg::Bytes(&of[one_of(num(on), of.len())]),
            Given::Held { of, at, len } => {
                let (of, at, len) = (*of, num(at), num(len));
                return Handed::Held { of, at, len };
            }
        };
        Handed::Known(known)
    }
}

/// What stands at an address, for a function: a string, which is text in
/// UTF-8, bytes, or a list.
///
/// A list is a chain of records, one for each element, which the plan makes
/// ([`Op::Make`]) in the order of the elements. A record is three numbers of
/// eight bytes ([`Piece::Word`](super::Piece::Word)): the address of the
/// record before it, which is not looked at in the first one, then two that
/// say what the element is. A number, a condition and a float are the first
/// of the two; a string, bytes and a list are both, as in [`Given::Held`].
///
/// A stream is such a record too, in a list or by itself: the address of its
/// first byte, how many bytes it has, and where it stands among them. The
/// first number that says it is the address of that record, and the second
/// is not looked at.
///
/// A structure is one more than its place ([`Num::Found`]), or 0 when it was
/// not read, and then 0. An element of a list of structures may be said by
/// the list instead: the address of a record of it, then how many elements
/// there are from the one that is meant to that record, both included.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Held {
    /// How many lists hold one another there: none for a string or bytes,
    /// [`MAX_LISTS`] at most.
    pub lists: u8,
    /// What is in the innermost of them, or what is there without one.
    pub each: Each,
}

/// What each element of a list is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Each {
    Int,
    /// False for zero, true for any other number.
    Bool,
    /// The 64 bits of a float of eight bytes.
    Float,
    Str,
    Bytes,
    Stream,
    Tree,
}

impl Each {
    /// All of them. What is written of a plan says the place of one here: a
    /// new one goes last.
    pub const ALL: [Each; 7] = [
        Each::Int,
        Each::Bool,
        Each::Float,
        Each::Str,
        Each::Bytes,
        Each::Stream,
        Each::Tree,
    ];
}

/// An argument with its numbers worked out, as an engine hands it on.
#[derive(Clone, Debug, PartialEq)]
pub enum Handed<'a> {
    Known(Arg<'a>),
    /// [`Given::Held`]: it is looked for where the function is called.
    Held {
        of: Held,
        at: i64,
        len: i64,
    },
}

/// Why something that a function was to be handed is not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unhanded {
    /// It is not bytes of the run, nor a list that the run made, nor a
    /// structure that it read.
    Nowhere,
    /// The bytes are not text in UTF-8.
    NotText,
    /// The structure holds what has no value, as a text that its encoding
    /// does not read.
    NoValue,
    /// What the structure computes from the rest of the file, which is not
    /// known where the function is called.
    NotYet {
        /// Which it is, and why.
        what: String,
        /// Whether the file may need what the function is called for: it is
        /// no instance that nothing asks for.
        needed: bool,
    },
}

/// A run as it is where a function is called.
#[derive(Clone, Copy, Debug)]
pub struct SoFar<'a> {
    pub input: &'a [u8],
    /// The fields and the streams there are. A field that is still being
    /// read says so ([`Span::is_open`](super::Span::is_open)).
    pub found: Recorded<'a>,
    /// How many levels of [`MAX_DEPTH`](super::MAX_DEPTH) the run is not in.
    pub levels: usize,
    /// The first field that is read in what the function gives, when one is:
    /// index into [`Plan::fields`].
    pub called_for: Option<u32>,
}

/// What gives the data of a structure while a file is read, for the
/// functions that are handed one ([`Arg::Tree`]). A plan does not say what
/// its fields are worth: whoever lowered it does
/// ([`Shown`](crate::contents::Shown)).
pub trait Trees: Send + Sync {
    /// The data of the structure at a place ([`Num::Found`]), or why there
    /// is none. What it takes is taken from the `steps` that are left:
    /// nothing is given when they are too few.
    fn tree<'a>(
        &'a self,
        run: SoFar<'a>,
        at: u32,
        steps: &mut u64,
    ) -> Option<Result<Contents<'a>, Unhanded>>;

    /// What a field of the plan is in the tree of a syntax, for what a plan
    /// asks of such a tree ([`nodes`](super::nodes)). Nothing for a field
    /// that is no value of one, and for all of them when nothing is known
    /// of trees.
    fn sort(&self, field: u32) -> Option<Sort> {
        let _ = field;
        None
    }

    /// What the leaf of such a tree at a place of the run is worth, as the
    /// data of the file has it, or why it is worth nothing. What it takes is
    /// taken from the `steps` that are left: nothing is given when they are
    /// too few.
    fn worth<'a>(
        &'a self,
        run: SoFar<'a>,
        at: usize,
        steps: &mut u64,
    ) -> Option<Result<Contents<'a>, String>> {
        let _ = (run, at, steps);
        Some(Err("nothing tells what a tree holds".into()))
    }
}

/// Why a function is not called with what it is to be handed.
pub(super) enum Not {
    /// No step is left.
    Steps,
    /// The argument at this place is not there.
    There(usize, Unhanded),
    /// It is a structure, and nothing was given that tells the data of one.
    Told,
}

/// The same for one of them, whichever it is.
enum NotOne {
    Steps,
    There(Unhanded),
    Told,
}

impl From<Unhanded> for NotOne {
    fn from(why: Unhanded) -> NotOne {
        NotOne::There(why)
    }
}

/// How many numbers a record is, and how many bytes they are.
const WORDS: usize = 3;
pub(super) const RECORD: usize = WORDS * size_of::<i64>();

/// The numbers of a record, from its bytes.
pub(super) fn numbers(record: &[u8]) -> [i64; WORDS] {
    let mut words = [0; WORDS];
    for (word, bytes) in words.iter_mut().zip(record.as_chunks().0) {
        *word = i64::from_le_bytes(*bytes);
    }
    words
}

/// What a function is handed where a run calls it, or the place of the
/// argument that is not there. A step is taken for each element of a list
/// that is gone over, and one for each [`RUN_STEP`] whole bytes of a string;
/// [`Trees`] says what a structure takes.
pub(super) fn handed<'a>(
    run: SoFar<'a>,
    functions: &'a Functions,
    args: &[Handed<'a>],
    left: &mut u64,
) -> Result<Vec<Arg<'a>>, Not> {
    let call = Call {
        run,
        trees: functions.trees.as_deref(),
    };
    let mut found = Vec::with_capacity(args.len());
    for (place, arg) in args.iter().enumerate() {
        found.push(match arg {
            Handed::Known(known) => known.clone(),
            Handed::Held { of, at, len } => {
                let one = call.held(*of, [*at, *len], left);
                one.map_err(|not| match not {
                    NotOne::Steps => Not::Steps,
                    NotOne::There(why) => Not::There(place, why),
                    NotOne::Told => Not::Told,
                })?
            }
        });
    }
    Ok(found)
}

/// What the run answers itself is handed ([`nodes`](super::nodes)): a text
/// that stands in the run is looked for as for any other function, so that a
/// key is what it is whether the plan writes it or the file does. The rest is
/// as it was: a structure is told there by its place.
pub(super) fn with_texts<'a>(
    run: SoFar<'a>,
    functions: &'a Functions,
    args: &[Handed<'a>],
    left: &mut u64,
) -> Result<Vec<Handed<'a>>, Not> {
    let text = Held {
        lists: 0,
        each: Each::Str,
    };
    let mut found = Vec::with_capacity(args.len());
    for (place, arg) in args.iter().enumerate() {
        if !matches!(arg, Handed::Held { of, .. } if *of == text) {
            found.push(arg.clone());
            continue;
        }
        let one = handed(run, functions, std::slice::from_ref(arg), left);
        let one = one.map_err(|not| match not {
            Not::There(_, why) => Not::There(place, why),
            not => not,
        })?;
        found.extend(one.into_iter().map(Handed::Known));
    }
    Ok(found)
}

/// Takes steps, when there are as many left.
fn take(left: &mut u64, steps: u64) -> Result<(), NotOne> {
    *left = left.checked_sub(steps).ok_or(NotOne::Steps)?;
    Ok(())
}

/// Where a function is called, as what it is handed is looked for.
struct Call<'a> {
    run: SoFar<'a>,
    trees: Option<&'a dyn Trees>,
}

impl<'a> Call<'a> {
    /// So many bytes from an address.
    fn there(&self, at: i64, len: i64) -> Result<&'a [u8], Unhanded> {
        // A number below zero is an address past every stream, and no bytes
        // end before they start: both are nowhere.
        let SoFar { input, found, .. } = self.run;
        let end = at.wrapping_add(len) as u64;
        bytes_at(input, found.streams, at as u64, end).ok_or(Unhanded::Nowhere)
    }

    /// The numbers of the record at an address.
    fn record(&self, at: i64) -> Result<[i64; WORDS], Unhanded> {
        Ok(numbers(self.there(at, RECORD as i64)?))
    }

    /// What two numbers say. It goes as deep as lists hold one another:
    /// [`MAX_LISTS`] for a checked plan.
    fn held(&self, of: Held, [at, len]: [i64; 2], left: &mut u64) -> Result<Arg<'a>, NotOne> {
        let Some(inside) = of.lists.checked_sub(1) else {
            return Ok(match of.each {
                Each::Int => Arg::Int(at),
                Each::Bool => Arg::Bool(at != 0),
                Each::Float => Arg::Float(f64::from_bits(at as u64)),
                Each::Bytes => Arg::Bytes(self.there(at, len)?),
                Each::Str => {
                    let bytes = self.there(at, len)?;
                    take(left, bytes.len() as u64 / RUN_STEP)?;
                    Arg::Str(utf8(bytes).ok_or(Unhanded::NotText)?)
                }
                Each::Stream => {
                    let [start, size, pos] = self.record(at)?;
                    let bytes = self.there(start, size)?;
                    let pos = pos as u64;
                    Arg::Stream { bytes, pos }
                }
                Each::Tree => Arg::Tree(self.tree([at, len], left)?),
            });
        };
        let len = u64::try_from(len).map_err(|_| Unhanded::Nowhere)?;
        let of = Held {
            lists: inside,
            ..of
        };
        // From the last record to the first.
        let (mut items, mut last) = (Vec::new(), at);
        for _ in 0..len {
            take(left, 1)?;
            let [before, one, more] = self.record(last)?;
            items.push(self.held(of, [one, more], left)?);
            last = before;
        }
        items.reverse();
        Ok(Arg::List(items))
    }

    fn tree(&self, [mut at, mut len]: [i64; 2], left: &mut u64) -> Result<Contents<'a>, NotOne> {
        // An element of a list, which may be one of another. Each record
        // that is gone over takes a step.
        while len != 0 {
            take(left, 1)?;
            let [before, one, more] = self.record(at)?;
            (at, len) = match len {
                1 => (one, more),
                _ => (before, len - 1),
            };
        }
        let place = at.checked_sub(1).and_then(|at| u32::try_from(at).ok());
        let place = place.ok_or(Unhanded::Nowhere)?;
        let trees = self.trees.ok_or(NotOne::Told)?;
        let tree = trees.tree(self.run, place, left).ok_or(NotOne::Steps)?;
        Ok(tree?)
    }
}

/// The place, among `count` constants, of the one that a number chooses:
/// the number itself, counted from zero, and the last for a number that is
/// no place.
pub fn one_of(value: i64, count: usize) -> usize {
    let last = count.saturating_sub(1);
    usize::try_from(value).map_or(last, |place| place.min(last))
}

/// What makes a function from its arguments, or says why it cannot.
type Maker = dyn Fn(&[Arg<'_>]) -> Result<Box<dyn Function>, String> + Send + Sync;

/// Functions by their names, given to an engine that runs a plan: those
/// that decode, and those that read a type ([`Reader`](super::Reader)). A
/// copy shares the functions.
#[derive(Clone, Default)]
pub struct Functions {
    makers: BTreeMap<String, Arc<Maker>>,
    pub(super) types: BTreeMap<String, Arc<TypeMaker>>,
    trees: Option<Arc<dyn Trees>>,
}

impl fmt::Debug for Functions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let types = self.types.keys().map(|name| format!("type {name}"));
        let names = self.makers.keys().cloned();
        f.debug_set().entries(names.chain(types)).finish()
    }
}

impl Functions {
    /// None yet.
    pub const fn new() -> Functions {
        Functions {
            makers: BTreeMap::new(),
            types: BTreeMap::new(),
            trees: None,
        }
    }

    /// These, with what gives the data of the structures that they are
    /// handed, for one plan: [`Plan::hands_trees`] says whether it takes it.
    pub fn telling(mut self, trees: Arc<dyn Trees>) -> Functions {
        self.trees = Some(trees);
        self
    }

    /// These, and one more, by the name `process` gives it, dots included:
    /// `nested.deeply.custom_fx`. `make` is called with the arguments each
    /// time bytes are to be decoded, and what it makes is asked once. A
    /// name that is there already takes the new function.
    pub fn with(
        mut self,
        name: &str,
        make: impl Fn(&[Arg<'_>]) -> Result<Box<dyn Function>, String> + Send + Sync + 'static,
    ) -> Functions {
        self.makers.insert(name.into(), Arc::new(make));
        self
    }

    /// What tells the data of the structures, when something does.
    pub(super) fn trees(&self) -> Option<&dyn Trees> {
        self.trees.as_deref()
    }

    /// Whether there is a function of that name.
    pub fn has(&self, name: &str) -> bool {
        self.makers.contains_key(name)
    }

    /// The bytes that the function of that name makes of `bytes`, or why
    /// they do not decode. Nothing that a function does goes through what
    /// called it, a panic included.
    pub(crate) fn decode(
        &self,
        name: &str,
        args: &[Arg<'_>],
        bytes: &[u8],
    ) -> Result<Result<Vec<u8>, String>, Broken> {
        let Some(make) = self.makers.get(name) else {
            return Err(Broken::NotGiven(name.into()));
        };
        guarded(name, || make(args)?.decode(bytes))
    }

    /// The bytes that the function of that name makes these of, or why it
    /// makes them of none: nothing when it has no way back.
    pub(crate) fn encode(
        &self,
        name: &str,
        args: &[Arg<'_>],
        bytes: &[u8],
    ) -> Result<Option<Result<Vec<u8>, String>>, Broken> {
        let Some(make) = self.makers.get(name) else {
            return Err(Broken::NotGiven(name.into()));
        };
        guarded(name, || match make(args) {
            Ok(function) => function.encode(bytes),
            Err(why) => Some(Err(why)),
        })
    }
}

/// What a function gives, or that it panicked. What it made is dropped in
/// there too. What a panic left half done is its own: it is not asked again.
pub(super) fn guarded<T>(name: &str, called: impl FnOnce() -> T) -> Result<T, Broken> {
    catch_unwind(AssertUnwindSafe(called)).map_err(|said| Broken::Panicked {
        name: name.into(),
        said: words(said),
    })
}

/// What a panic said.
fn words(said: Box<dyn Any + Send>) -> String {
    let said = match said.downcast::<String>() {
        Ok(words) => return *words,
        Err(said) => said,
    };
    match said.downcast::<&'static str>() {
        Ok(words) => (*words).into(),
        Err(other) => {
            // It is dropped by code that is not known, which may panic too.
            std::mem::forget(other);
            "something that is not text".into()
        }
    }
}

/// A function that ended a run, which then says nothing of the bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Broken {
    /// The engine was given no function of that name.
    NotGiven(String),
    /// The engine was given nothing that reads the type of that name.
    TypeNotGiven(String),
    /// The function of that name, or what reads the type of that name, is
    /// handed a structure, and the engine was given nothing that gives the
    /// data of one ([`Functions::telling`]).
    NotTold(String),
    /// The function of that name, or what reads the type of that name, is
    /// handed a structure that computes something from the rest of the file.
    NotYet {
        name: String,
        what: String,
        /// As in [`Unhanded::NotYet`].
        needed: bool,
    },
    /// It panicked, saying this.
    Panicked { name: String, said: String },
    /// What reads the type of that name gave up, for this reason: it says
    /// nothing of the bytes.
    GaveUp { name: String, why: String },
}

impl Broken {
    /// Whether an instance that a file may do without is left out for this,
    /// and the run goes on ([`Bound::Reader`](super::Bound::Reader)).
    pub fn gave_up(&self) -> bool {
        matches!(
            self,
            Broken::GaveUp { .. } | Broken::NotYet { needed: false, .. }
        )
    }
}

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Broken::NotGiven(name) => write!(f, "no function `{name}` was given"),
            Broken::TypeNotGiven(name) => {
                write!(f, "nothing that reads the type `{name}` was given")
            }
            Broken::NotTold(name) => write!(
                f,
                "`{name}` is handed a structure, and nothing was given that tells its data"
            ),
            Broken::NotYet { name, what, .. } => {
                write!(
                    f,
                    "`{name}` is handed a structure that is not whole: {what}"
                )
            }
            Broken::GaveUp { name, why } => {
                write!(f, "reading the type `{name}` was given up: {why}")
            }
            Broken::Panicked { name, said } => write!(f, "the function `{name}` panicked: {said}"),
        }
    }
}

/// A place of a plan where a function is called.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Called<'a> {
    /// The name of the function, or of the type that it reads.
    pub function: &'a str,
    /// The rule that calls it: index into [`Plan::rules`].
    pub rule: usize,
    /// The first field of that rule that is read in the decoded bytes, or
    /// else the innermost one that holds the call, if one does: index into
    /// [`Plan::fields`].
    pub field: Option<u32>,
}

impl Plan {
    /// Where the plan calls functions that are not in it, in the order it
    /// is written: whoever is to run it knows before which it takes. A
    /// place that calls the same one twice comes once.
    ///
    /// Call it on checked plans only: it recurses as deep as they nest.
    pub fn functions(&self) -> Vec<Called<'_>> {
        self.called(|decoder| match decoder {
            // Those that a run answers itself are given by nobody.
            Decoder::Function { name, .. } if !is_own(name) => Some(name),
            _ => None,
        })
    }

    /// Likewise, where the plan reads types that are not in it: what is
    /// called there is what reads the type of that name.
    pub fn types(&self) -> Vec<Called<'_>> {
        self.called(|decoder| match decoder {
            Decoder::Type { name, .. } => Some(name),
            _ => None,
        })
    }

    /// Whether a function, or what reads a type, is handed a structure. Such
    /// a plan is run with all its fields, and with what gives the data that
    /// they are ([`Functions::telling`]).
    pub fn hands_trees(&self) -> bool {
        fn is_tree(arg: &Given) -> bool {
            matches!(arg, Given::Held { of, .. } if of.each == Each::Tree)
        }
        let handed = self.called(|decoder| match decoder {
            Decoder::Function { name, args } | Decoder::Type { name, args, .. } => {
                args.iter().any(is_tree).then_some(name)
            }
            _ => None,
        });
        !handed.is_empty()
    }

    fn called<'a>(&'a self, names: Names<'a>) -> Vec<Called<'a>> {
        let mut found = Vec::new();
        for (index, rule) in self.rules.iter().enumerate() {
            rule.body.add_called(names, index, None, &mut found);
        }
        found
    }
}

/// The name that a decoder calls, when it is of those that are looked for.
type Names<'a> = fn(&'a Decoder) -> Option<&'a str>;

impl Op {
    /// The first field that this operation is written with, in the rule
    /// that it is in.
    pub fn first_field(&self) -> Option<u32> {
        match self {
            Op::Field { field, .. } => Some(*field),
            _ => self.parts().find_map(Op::first_field),
        }
    }

    fn add_called<'a>(
        &'a self,
        names: Names<'a>,
        rule: usize,
        field: Option<u32>,
        found: &mut Vec<Called<'a>>,
    ) {
        if let Op::Decode { decoder, body } = self
            && let Some(function) = names(decoder)
        {
            let called = Called {
                function,
                rule,
                field: body.first_field().or(field),
            };
            if !found.contains(&called) {
                found.push(called);
            }
        }
        let field = match self {
            Op::Field { field, .. } => Some(*field),
            _ => field,
        };
        (self.parts()).for_each(|part| part.add_called(names, rule, field, found));
    }
}
