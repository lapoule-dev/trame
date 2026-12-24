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
//! What a function does while it works is its own: how long it takes and
//! what it allocates are not bounded by the run, which counts the bytes it
//! reads and those it gives. It runs on the stack of the run, which may be
//! deep: one that needs much of it takes a thread of its own.

use super::reader::TypeMaker;
use super::stream::{Stream, bytes_at};
use super::{Decoder, Num, Op, Plan, RUN_STEP};
use std::any::Any;
use std::collections::BTreeMap;
use std::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

/// The most arguments a function is handed.
pub const MAX_ARGS: usize = 16;

/// A function that decodes bytes, made from its arguments. A closure from
/// bytes to bytes is one.
pub trait Function {
    /// The bytes that these decode to, or why they do not decode: then they
    /// do not match, and that is the reason told.
    fn decode(&self, bytes: &[u8]) -> Result<Vec<u8>, String>;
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
}

/// An argument of a function as a plan says it: numbers are worked out where
/// the decoder stands; strings and bytes are constants of the plan, or stand
/// somewhere in the run, where a list does.
#[derive(Clone, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    /// How many lists hold one another there: none for a string or bytes,
    /// [`MAX_LISTS`] at most.
    pub lists: u8,
    /// What is in the innermost of them, or what is there without one.
    pub each: Each,
}

/// What each element of a list is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Each {
    Int,
    /// False for zero, true for any other number.
    Bool,
    /// The 64 bits of a float of eight bytes.
    Float,
    Str,
    Bytes,
    Stream,
}

impl Each {
    /// All of them. What is written of a plan says the place of one here: a
    /// new one goes last.
    pub const ALL: [Each; 6] = [
        Each::Int,
        Each::Bool,
        Each::Float,
        Each::Str,
        Each::Bytes,
        Each::Stream,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unhanded {
    /// It is not bytes of the run, or not a list that the run made.
    Nowhere,
    /// The bytes are not text in UTF-8.
    NotText,
}

/// How many numbers a record is, and how many bytes they are.
const WORDS: usize = 3;
const RECORD: usize = WORDS * size_of::<i64>();

/// What a function is handed, in a run over `input` that has these streams,
/// or the place of the argument that is not there. A step is taken for each
/// element of a list, and one for each [`RUN_STEP`] whole bytes of a string:
/// nothing when there are fewer left.
pub(super) fn handed<'a>(
    input: &'a [u8],
    streams: &'a [Stream],
    args: &[Handed<'a>],
    left: &mut u64,
) -> Option<Result<Vec<Arg<'a>>, (usize, Unhanded)>> {
    let mut found = Vec::with_capacity(args.len());
    for (place, arg) in args.iter().enumerate() {
        let one = match arg {
            Handed::Known(known) => Ok(known.clone()),
            Handed::Held { of, at, len } => held(input, streams, *of, [*at, *len], left)?,
        };
        match one {
            Ok(one) => found.push(one),
            Err(why) => return Some(Err((place, why))),
        }
    }
    Some(Ok(found))
}

/// What stands at an address. It goes as deep as lists hold one another:
/// [`MAX_LISTS`] for a checked plan.
fn held<'a>(
    input: &'a [u8],
    streams: &'a [Stream],
    of: Held,
    [at, len]: [i64; 2],
    left: &mut u64,
) -> Option<Result<Arg<'a>, Unhanded>> {
    // A number below zero is an address past every stream, and no bytes end
    // before they start: both are nowhere.
    let there =
        |at: i64, len: i64| bytes_at(input, streams, at as u64, at.wrapping_add(len) as u64);
    let record = |at: i64| {
        let bytes = there(at, RECORD as i64)?;
        let mut words = [0; WORDS];
        for (word, bytes) in words.iter_mut().zip(bytes.as_chunks().0) {
            *word = i64::from_le_bytes(*bytes);
        }
        Some(words)
    };
    let Some(inside) = of.lists.checked_sub(1) else {
        let one = match (of.each, there(at, len)) {
            (Each::Int, _) => Ok(Arg::Int(at)),
            (Each::Bool, _) => Ok(Arg::Bool(at != 0)),
            (Each::Float, _) => Ok(Arg::Float(f64::from_bits(at as u64))),
            (Each::Str | Each::Bytes, None) => Err(Unhanded::Nowhere),
            (Each::Bytes, Some(bytes)) => Ok(Arg::Bytes(bytes)),
            (Each::Stream, _) => {
                let stream = record(at).and_then(|[start, size, pos]| {
                    let bytes = there(start, size)?;
                    let pos = pos as u64;
                    Some(Arg::Stream { bytes, pos })
                });
                stream.ok_or(Unhanded::Nowhere)
            }
            (Each::Str, Some(bytes)) => {
                *left = left.checked_sub(bytes.len() as u64 / RUN_STEP)?;
                let text = str::from_utf8(bytes);
                text.map(Arg::Str).map_err(|_| Unhanded::NotText)
            }
        };
        return Some(one);
    };
    let Ok(len) = u64::try_from(len) else {
        return Some(Err(Unhanded::Nowhere));
    };
    let of = Held {
        lists: inside,
        ..of
    };
    // From the last record to the first.
    let (mut items, mut last) = (Vec::new(), at);
    for _ in 0..len {
        *left = left.checked_sub(1)?;
        let Some([before, one, more]) = record(last) else {
            return Some(Err(Unhanded::Nowhere));
        };
        match held(input, streams, of, [one, more], left)? {
            Ok(item) => items.push(item),
            Err(why) => return Some(Err(why)),
        }
        last = before;
    }
    items.reverse();
    Some(Ok(Arg::List(items)))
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
        }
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

    /// Whether there is a function of that name.
    pub fn has(&self, name: &str) -> bool {
        self.makers.contains_key(name)
    }

    /// The bytes that the function of that name makes of `bytes`, or why
    /// they do not decode. The one place that calls a function: nothing it
    /// does goes through what called it, a panic included.
    pub(super) fn decode(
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
    /// It panicked, saying this.
    Panicked { name: String, said: String },
    /// What reads the type of that name gave up, for this reason: it says
    /// nothing of the bytes.
    GaveUp { name: String, why: String },
}

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Broken::NotGiven(name) => write!(f, "no function `{name}` was given"),
            Broken::TypeNotGiven(name) => {
                write!(f, "nothing that reads the type `{name}` was given")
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
            Decoder::Function { name, .. } => Some(name),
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
    fn first_field(&self) -> Option<u32> {
        match self {
            Op::Field { field, .. } => Some(*field),
            Op::Seq(items) | Op::Choice(items) => items.iter().find_map(Op::first_field),
            Op::Switch { cases, default, .. } => {
                let mut cases = cases.iter();
                let case = cases.find_map(|case| case.body.first_field());
                case.or_else(|| default.as_ref()?.first_field())
            }
            Op::Tried { ways, past } => (ways.iter().chain(&past[..])).find_map(Op::first_field),
            Op::Decode { body, .. }
            | Op::Many { body, .. }
            | Op::Times { body, .. }
            | Op::Sub { body, .. }
            | Op::At { body, .. }
            | Op::Open { body, .. }
            | Op::Ahead(body)
            | Op::Not(body)
            | Op::Also(body) => body.first_field(),
            _ => None,
        }
    }

    fn add_called<'a>(
        &'a self,
        names: Names<'a>,
        rule: usize,
        field: Option<u32>,
        found: &mut Vec<Called<'a>>,
    ) {
        match self {
            Op::Decode { decoder, body } => {
                if let Some(function) = names(decoder) {
                    let called = Called {
                        function,
                        rule,
                        field: body.first_field().or(field),
                    };
                    if !found.contains(&called) {
                        found.push(called);
                    }
                }
                body.add_called(names, rule, field, found);
            }
            Op::Field { field, body } => body.add_called(names, rule, Some(*field), found),
            Op::Seq(items) | Op::Choice(items) => {
                (items.iter()).for_each(|item| item.add_called(names, rule, field, found));
            }
            Op::Tried { ways, past } => {
                let items = ways.iter().chain(&past[..]);
                items.for_each(|item| item.add_called(names, rule, field, found));
            }
            Op::Switch { cases, default, .. } => {
                (cases.iter()).for_each(|case| case.body.add_called(names, rule, field, found));
                (default.iter()).for_each(|body| body.add_called(names, rule, field, found));
            }
            Op::Many { body, .. }
            | Op::Times { body, .. }
            | Op::Sub { body, .. }
            | Op::At { body, .. }
            | Op::Open { body, .. }
            | Op::Ahead(body)
            | Op::Not(body)
            | Op::Also(body) => body.add_called(names, rule, field, found),
            // Named one by one: an operation added later that holds others
            // must say so here.
            Op::Lit(_)
            | Op::Byte(_)
            | Op::Run { .. }
            | Op::Prim { .. }
            | Op::Skip(_)
            | Op::Call { .. }
            | Op::Let { .. }
            | Op::Make { .. }
            | Op::Again { .. }
            | Op::Check(_)
            | Op::End => {}
        }
    }
}
