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
use super::{Decoder, Num, Op, Plan};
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

/// An argument handed to a function.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arg<'a> {
    /// A number: signed, 64 bits wide, as those of a plan are.
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(&'a str),
    Bytes(&'a [u8]),
}

/// An argument of a function as a plan says it: numbers are worked out where
/// the decoder stands, strings and bytes are constants of the plan.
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
}

impl Given {
    /// The number it works out.
    pub fn num(&self) -> &Num {
        match self {
            Given::Int(value) | Given::Bool(value) | Given::Float(value) => value,
            Given::Str { on, .. } | Given::Bytes { on, .. } => on,
        }
    }

    /// The same, to put another in its place.
    pub(crate) fn num_mut(&mut self) -> &mut Num {
        match self {
            Given::Int(value) | Given::Bool(value) | Given::Float(value) => value,
            Given::Str { on, .. } | Given::Bytes { on, .. } => on,
        }
    }

    /// What is handed once that number is worked out. The plan is checked:
    /// there is a constant to choose.
    pub fn arg(&self, value: i64) -> Arg<'_> {
        match self {
            Given::Int(_) => Arg::Int(value),
            Given::Bool(_) => Arg::Bool(value != 0),
            Given::Float(_) => Arg::Float(f64::from_bits(value as u64)),
            Given::Str { of, .. } => Arg::Str(&of[one_of(value, of.len())]),
            Given::Bytes { of, .. } => Arg::Bytes(&of[one_of(value, of.len())]),
        }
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
