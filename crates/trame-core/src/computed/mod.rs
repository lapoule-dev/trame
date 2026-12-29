//! What a description computes from what was read: its instances that have a
//! `value`, and the parameters that its types are handed.
//!
//! A plan works out the numbers it needs to read a file and gives none of
//! them. Once the file is read, [`Values`] works out the others, from the
//! model and from what was found, with the evaluator of [`crate::expr`]. An
//! engine has no part in it: two engines that found the same fields give the
//! same values.
//!
//! What was found is a [`Source`]: the fields of a run ([`Spans`]), or the
//! data written from them. A structure, an array, bytes and text are handed
//! out as places in the source and not copied: an expression that asks for
//! the size of an array of a million elements, or for one of them, does not
//! make them all.
//!
//! # What a value is
//!
//! Names mean what they mean to the lowering ([`crate::lower`]). Kaitai
//! works an instance out when it is first asked for, and once. Here too,
//! except that all of them are asked for once the file is read. That
//! changes nothing of a value but where it stands in its stream, and how
//! many elements the arrays around it have: `_io.pos` and `_io.eof` depend
//! on when they are asked, and `streams` says which are known; `growing`
//! says it of the size and of the last element of an array.
//!
//! An instance whose `if` does not hold is nothing ([`Values::is_nothing`]),
//! as is one that names a field that was not read. What needs the value of
//! such a field cannot be worked out. Of the instance, Kaitai knows that it
//! is nothing: it is equal to another that is and to no value, and it is a
//! condition that does not hold.
//!
//! An integer is a float where Kaitai has the type of one: when the other
//! side of its `?:` is a float, in a parameter that is one, and in a field
//! that chooses between numbers one of which is a float. Halves are then
//! kept: `(c ? 3 : 2.5) / 2` is 1.5 whatever `c` is.
//!
//! # How far it goes
//!
//! Expressions come from files. One may ask for a power of its size, name
//! itself, or stand at the end of a chain as long as the file:
//!
//! - a value that an expression names is worked out once and kept;
//! - each step is counted, and each byte and each element that is handed
//!   out: past [`most_work`] nothing more is worked out
//!   ([`Values::gave_up`]);
//! - expressions in progress nest [`DEPTH`] deep at most, all together. A
//!   value that would go deeper is put aside, with those that wait for it,
//!   and worked out from the start: a chain of any length takes no more
//!   stack than that;
//! - lists in lists nest [`MAX_DEPTH`] deep at most when they are written or
//!   compared, whatever the chain of instances that made them;
//! - a value that waits for itself is an error
//!   ([`EvalError::TooDeep`]).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use crate::expr::{self, EvalError, Expr, MAX_DEPTH, Value};
use crate::found::Found;
use crate::lower::{OfTypes, reads_float};
use crate::model::tree::Tree;
use crate::model::{
    Attr, Endian, Enum, InstanceBody, Library, Param, Path, Switch, Type, ValueType, What,
};

mod about;
mod fits;
mod growing;
mod joined;
mod layers;
mod loose;
mod names;
mod places;
mod quick;
mod ready;
mod related;
mod spans;
mod still;
mod streams;
mod told;
mod truths;
mod turned;
mod uses;
mod written;

pub use names::Known;
pub(crate) use names::{Member, Table, name_of};
pub(crate) use quick::{Computes, Number, Quick, Scratch, computes};
pub(crate) use ready::{Looked, Sought};
pub(crate) use related::{Related, Worked, Worth};
pub use spans::Spans;
pub(crate) use spans::same;
pub(crate) use told::{Needs, Seen, brief, of_the_file};
pub use told::{TooMuch, Uncomputed};
pub(crate) use truths::{Of, Truth};
pub use turned::Among;
pub(crate) use turned::{
    ALL, Becomes, HeldBits, Leaf, Numbers, Read, Reads, Short, Turned, Unturned,
};
pub(crate) use written::{Slot, is_name};

use about::MayAsk;
pub use about::Works;
use places::{AtPlaces, Places};
use streams::Stand;

/// How deep the expressions in progress nest, all together. An expression
/// nests [`MAX_DEPTH`] deep at most: one always fits.
pub const DEPTH: usize = MAX_DEPTH + 32;

/// The most steps that working out what a file computes may take, over an
/// input of `len` bytes in which `fields` fields were found.
///
/// A step is a part of an expression, a byte or an element that is handed
/// out, or a byte that is written. Four million are for any file, however
/// short, and a file adds 256 for each byte and each field: of the files of
/// the corpus, the one that takes the most takes 50.
pub fn most_work(len: usize, fields: usize) -> u64 {
    let each = (len as u64).saturating_add(fields as u64);
    FREE.saturating_add(EACH.saturating_mul(each))
}

/// How many steps of what is computed are one step of a run: as many as
/// there are for one where a file is read by itself.
pub const STEPS_IN_ONE: u64 = 16;

const FREE: u64 = 1 << 22;
const EACH: u64 = 256;

/// A place in a source: a structure, an array, or a value. [`FIRST`] is the
/// structure that the first type of the description read.
pub type At = u32;

pub const FIRST: At = 0;

/// What a source says of a place by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    /// A structure, and its type when the source knows it.
    Structure(Option<usize>),
    /// What a function read of a type that the description does not define:
    /// [`Source::found`] gives it.
    Opaque,
    /// A value.
    Value,
}

/// What was read, as values are worked out from it.
pub trait Source {
    /// What a structure holds under a name: a field of its sequence, or an
    /// instance read at a position, with its place among the instances of
    /// its type. Nothing when it was not read.
    fn member(
        &self,
        structure: At,
        name: &str,
        instance: Option<usize>,
    ) -> Result<Option<At>, EvalError>;

    /// How many elements an array has.
    fn count(&self, array: At) -> usize;

    fn element(&self, array: At, index: usize) -> Option<At>;

    /// What is at a place that is no array. `None`: only the description
    /// says, whose choices are then followed.
    fn held(&self, at: At) -> Option<Held>;

    /// The value at a place, read as the description says. A number is
    /// given as it is, whatever its enum. `None`: the place is handed out
    /// instead of a value, which [`Source::whole`] gives.
    fn value(&self, at: At, what: &What) -> Result<Option<Value>, EvalError>;

    /// The value at a place that was handed out.
    fn whole(&self, at: At) -> Result<Value, EvalError>;

    /// The bytes at a place that was handed out, when it holds bytes.
    fn bytes(&self, at: At) -> Option<&[u8]>;

    /// What was found at a place that holds a type which the description
    /// does not define.
    fn found(&self, at: At) -> Option<Found>;

    /// The name that the source gives to the number at a place: `None` when
    /// it gives no names, and the name or its absence otherwise.
    fn label(&self, at: At) -> Option<Option<&str>>;

    /// The fields of a run, for what only those say: where a structure is
    /// in its stream.
    fn spans(&self) -> Option<&Spans<'_>>;

    /// Whether anything is known of the streams that structures are in.
    fn knows_streams(&self) -> bool {
        self.spans().is_some()
    }

    /// What the stream of a structure says of itself under a name, where no
    /// run says it.
    fn stream(&self, _owner: At, _name: &str) -> Option<Value> {
        None
    }

    /// What a computed instance of a structure is worth, for one that
    /// cannot be worked out.
    fn computed(&self, _structure: At, _name: &str) -> Option<Value> {
        None
    }
}

/// The handle of what was not read: a field whose `if` did not hold, a
/// choice that took no case.
const NOTHING: u64 = u64::MAX;

/// The handle of an instance whose `if` did not hold, or whose choice took no
/// case. That is a value in Kaitai, which can be compared.
const NONE: u64 = NOTHING - 1;

/// What a handle is of, in its high half. The low one is a place.
const STRUCTURE: u64 = 0;
const ARRAY: u64 = 1;
const LEAF: u64 = 2;
/// The stream that the structure at the place is read in.
const STREAM: u64 = 3;
/// An array that was worked out, by its place among those that are kept: a
/// table that every structure looks into is not copied for each.
const KEPT: u64 = 4;
/// A part of what was found of a type that the description does not define,
/// by its place among those that were handed out.
const LOOSE: u64 = 5;
// Six is what is measured for a relation (`names`).

fn handle(kind: u64, at: At) -> Value {
    Value::Obj(kind << 32 | u64::from(at))
}

/// What a handle is of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Handle {
    Nothing,
    Structure(At),
    Array(At),
    Leaf(At),
    Stream(At),
    Kept(At),
    Loose(At),
}

impl Handle {
    fn of(handle: u64) -> Handle {
        let at = handle as At;
        match handle >> 32 {
            STRUCTURE => Handle::Structure(at),
            ARRAY => Handle::Array(at),
            LEAF => Handle::Leaf(at),
            STREAM => Handle::Stream(at),
            KEPT => Handle::Kept(at),
            LOOSE => Handle::Loose(at),
            _ => Handle::Nothing,
        }
    }
}

type Evaluated = Result<Value, EvalError>;

fn unsupported<T>(what: impl Into<String>) -> Result<T, EvalError> {
    Err(EvalError::Unsupported(what.into()))
}

fn invalid<T>(what: impl Into<String>) -> Result<T, EvalError> {
    Err(EvalError::Invalid(what.into()))
}

/// What holds a structure.
#[derive(Clone, Copy)]
struct Holding<'a> {
    /// The structure whose field it is.
    by: At,
    attr: &'a Attr,
    /// The place of that field: in the sequence, or after it for an
    /// instance.
    place: usize,
    /// Its number, in an array.
    index: Option<usize>,
}

/// A structure that was found.
#[derive(Clone, Copy)]
struct Structure<'a> {
    ty: usize,
    /// Nothing for the first one.
    held: Option<Holding<'a>>,
    /// The handle of its `_root`.
    root: u64,
}

/// Where an expression stands: in a structure, and for a repeated field at
/// an element.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    within: At,
    /// The place of the field whose key it is, where it is one that says
    /// how an element is read.
    field: Option<usize>,
    index: Option<usize>,
    /// Whether that element was read by then: its array has it.
    added: bool,
    when: When,
}

/// When an expression is worked out, for where its stream then is.
#[derive(Clone, Copy)]
enum When {
    /// Once the stream was read up to there.
    Read(Stand),
    /// Once the element at [`Place::index`] was read, which `_` is: the stream
    /// stands there, when that is known.
    Ended(Option<Stand>),
    /// When this instance of the structure is first asked for.
    Asked(usize),
    /// It is not known.
    Unknown,
}

/// What is worked out once and kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Item {
    /// The instance at this place of the type of a structure.
    Value(At, usize),
    /// A parameter of a structure.
    Param(At, usize),
    /// The case that a choice took, for what is at a place.
    Case(At),
    /// What the key `parent` says is above a structure.
    Parent(At),
    /// The stream that the key `io` names, for the structure read in it.
    Io(At),
    /// Where the stream of a structure was when an instance of it was first
    /// asked for.
    Position(At, usize),
    /// Where the stream of a structure stands once that is read.
    Rest(At),
}

enum State {
    /// It is being worked out, or waits for what it needs. The number is
    /// how many things were looked for when it was begun: what looks for
    /// one more works it out again.
    Begun(usize),
    Done(Evaluated),
}

/// Why what is being worked out is left as it is, to be taken up again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// An expression would nest too deep.
    Deep,
    /// So this is to be worked out first.
    First(Item),
    /// What is looked for was asked for ([`Values::position`]).
    Asked(Item),
    /// It may have been, by an instance that is read: that does not show.
    Hidden(Item),
}

/// The types that a field may read, each with what reads it.
type Choices<'a> = Vec<(usize, &'a What)>;

/// The values of a file: what was read, and what the description computes
/// from it.
pub struct Values<'a, S> {
    tree: Tree<'a>,
    known: Arc<Known>,
    source: S,
    /// Instances the parser leaves out, as `type/instance`.
    unread: &'a [String],

    /// What is found out as it is asked for.
    structures: RefCell<AtPlaces<Structure<'a>>>,
    holdings: RefCell<Places<At, Holding<'a>>>,
    items: RefCell<Places<Item, State>>,
    /// The arrays that were worked out.
    kept: RefCell<Vec<Rc<Value>>>,
    /// What was found of the types that nothing defines, by the field that
    /// holds each, the parts of it that were handed out, and the place of
    /// each of these, by its field and where it is there.
    founds: RefCell<Places<At, Rc<Found>>>,
    loose: RefCell<Vec<loose::Loose>>,
    loose_at: RefCell<HashMap<(At, usize), At>>,
    names: RefCell<Vec<Option<Arc<names::Table>>>>,
    enums: RefCell<names::Enums<'a>>,
    /// The types that each field may read, by its type and its place there.
    choices: RefCell<Places<(usize, usize), Rc<Choices<'a>>>>,
    /// The keys of the choices whose keys name nothing, by the address of
    /// each choice.
    keys: RefCell<Places<usize, Rc<Vec<Option<Value>>>>>,
    /// How deep and how long expressions are, by the address of each.
    measures: RefCell<Places<usize, (usize, usize)>>,
    library: &'a Library,
    /// What may ask for the instances whose first asking was looked for.
    may_ask: RefCell<HashMap<&'a str, Arc<MayAsk>>>,
    /// What may be asked for while an array is read, by the type that has the
    /// array and the place of its field there.
    asked_with: RefCell<Places<(usize, usize), growing::Asked>>,
    /// The structures that are still being read, once one was asked for.
    still: RefCell<Option<Vec<still::Still>>>,

    /// How deep the expressions in progress nest.
    depth: Cell<usize>,
    /// How many steps may still be taken.
    left: Cell<u64>,
    gave_up: Cell<bool>,
    stop: Cell<Option<Stop>>,
    /// The instances whose first asking is looked for.
    looked_for: RefCell<Vec<Item>>,
    computed: Cell<bool>,
}

/// The attribute at a place of a type: in its sequence, or after it for an
/// instance that is read.
fn attr_at(ty: &Type, place: usize) -> Option<&Attr> {
    ty.seq.get(place).or_else(|| {
        let instance = ty.instances.get(place - ty.seq.len())?;
        match &instance.body {
            InstanceBody::Read { attr, .. } => Some(attr),
            InstanceBody::Value { .. } => None,
        }
    })
}

impl<'a, S: Source> Values<'a, S> {
    /// The values of what was read with the first description of a library,
    /// worked out in this many steps at most. `known` is of the same
    /// library, and `unread` what the parser leaves out of every file.
    pub fn new(
        library: &'a Library,
        known: Arc<Known>,
        source: S,
        unread: &'a [String],
        steps: u64,
    ) -> Values<'a, S> {
        let tree = known.about().tree(library);
        let first = Structure {
            ty: 0,
            held: None,
            root: u64::from(FIRST),
        };
        let mut structures = AtPlaces::new();
        structures.insert(FIRST, first);
        Values {
            names: RefCell::new(vec![None; tree.nodes().len()]),
            tree,
            known,
            source,
            unread,
            structures: RefCell::new(structures),
            holdings: RefCell::default(),
            items: RefCell::default(),
            kept: RefCell::default(),
            founds: RefCell::default(),
            loose: RefCell::default(),
            loose_at: RefCell::default(),
            enums: RefCell::default(),
            choices: RefCell::default(),
            keys: RefCell::default(),
            measures: RefCell::default(),
            library,
            may_ask: RefCell::default(),
            asked_with: RefCell::default(),
            still: RefCell::default(),
            depth: Cell::new(0),
            left: Cell::new(steps),
            gave_up: Cell::new(false),
            stop: Cell::new(None),
            looked_for: RefCell::default(),
            computed: Cell::new(false),
        }
    }

    pub fn source(&self) -> &S {
        &self.source
    }

    /// The value of an expression over the first structure, by someone who
    /// looks at the data: it says `null` of what was not read, and names
    /// any description of the library by its name.
    pub fn eval(&self, expr: &Expr) -> Evaluated {
        self.computed.set(false);
        self.settle(|| {
            let at = Place {
                within: FIRST,
                field: None,
                index: None,
                added: false,
                when: When::Unknown,
            };
            let value = expr::eval(expr, &names::Scope::said(self, at))?;
            self.given(value)
        })
    }

    /// Whether the last value of [`Values::eval`] needed something that is
    /// not read.
    pub fn computed(&self) -> bool {
        self.computed.get()
    }

    /// Whether the steps ran out: every value from then on is an error.
    pub fn gave_up(&self) -> bool {
        self.gave_up.get()
    }

    /// How many steps may still be taken.
    pub(crate) fn left(&self) -> u64 {
        self.left.get()
    }

    /// Whether a value is that of what was not read.
    pub fn is_nothing(value: &Value) -> bool {
        matches!(value, Value::Obj(NOTHING | NONE))
    }

    /// Takes steps, or says that none is left.
    fn spend(&self, steps: usize) -> Result<(), EvalError> {
        match self.left.get().checked_sub(steps as u64) {
            Some(left) if !self.gave_up.get() => {
                self.left.set(left);
                Ok(())
            }
            _ => {
                self.gave_up.set(true);
                unsupported("more work than there is for this file")
            }
        }
    }

    /// Works something out from no depth: first, one after the other, what
    /// was put aside because it would have nested too deep.
    fn settle<T>(&self, work: impl Fn() -> Result<T, EvalError>) -> Result<T, EvalError> {
        let mut waiting: Vec<Item> = Vec::new();
        loop {
            let done = match waiting.last() {
                Some(&item) => {
                    self.items.borrow_mut().remove(&item);
                    let _ = self.redo(item);
                    None
                }
                None => Some(work()),
            };
            match (self.stop.take(), done) {
                (Some(Stop::First(item)), _) => {
                    // What waits for it is begun: it cannot ask for that.
                    let begun = waiting.last().map(|&waits| (waits, State::Begun(0)));
                    self.items.borrow_mut().extend(begun);
                    waiting.push(item);
                }
                (_, Some(done)) => return done,
                (_, None) => _ = waiting.pop(),
            }
        }
    }

    /// Works an item out, whoever asks for it, and keeps it: what waits for
    /// it would come as deep again.
    fn redo(&self, item: Item) -> Evaluated {
        match item {
            Item::Value(at, index) => self.instance(at, index),
            Item::Param(at, index) => self.param(at, index),
            Item::Case(at) => {
                let held = self.holdings.borrow()[&at];
                self.case(at, held).map(|_| Value::Bool(true))
            }
            Item::Parent(at) => self.parent(at),
            Item::Io(at) => self.beside(item, || self.named_stream(at)),
            Item::Position(at, index) => self.beside(item, || self.position(at, index)),
            Item::Rest(at) => self.beside(item, || self.rest(at)),
        }
    }

    /// What an item is, worked out when it is not known yet.
    fn once(&self, item: Item, work: impl FnOnce() -> Evaluated) -> Evaluated {
        let level = {
            let looked_for = self.looked_for.borrow();
            if looked_for.contains(&item) {
                self.stop.set(Some(Stop::Asked(item)));
                return Err(EvalError::TooDeep);
            }
            looked_for.len()
        };
        let mut begun = None;
        let known = match self.items.borrow().get(&item) {
            // What it asked for then is not seen again.
            Some(State::Done(_)) if level > 0 && self.hides(item) => {
                return Err(EvalError::TooDeep);
            }
            Some(State::Done(value)) => Some(value.clone()),
            Some(State::Begun(before)) if *before < level => {
                begun = Some(*before);
                None
            }
            // It needs itself.
            Some(State::Begun(_)) => Some(Err(EvalError::TooDeep)),
            None => None,
        };
        if let Some(known) = known {
            if let Ok(value) = &known {
                self.spend(weight(value))?;
            }
            return known;
        }
        self.items.borrow_mut().insert(item, State::Begun(level));
        let value = work().map(|value| self.keep(value));
        let stop = self.stop.take();
        let done = match (begun, &stop) {
            // It is still being worked out, by what asked first.
            (Some(before), _) => Some(State::Begun(before)),
            (None, Some(_)) => None,
            (None, None) => Some(State::Done(value.clone())),
        };
        let mut items = self.items.borrow_mut();
        match done {
            Some(done) => _ = items.insert(item, done),
            None => _ = items.remove(&item),
        }
        let Some(stop) = stop else {
            return value;
        };
        self.stop.set(Some(match stop {
            Stop::Deep => Stop::First(item),
            stop => stop,
        }));
        Err(EvalError::TooDeep)
    }

    /// Whether an item may have asked, through an instance that is read, for
    /// what is looked for. What is being worked out is then left.
    fn hides(&self, item: Item) -> bool {
        let Item::Value(at, index) = item else {
            return false;
        };
        self.may_hide(&self.ty(self.structure(at).ty).instances[index].id)
    }

    /// The same of what has a name.
    fn may_hide(&self, name: &str) -> bool {
        let looked_for = self.looked_for.borrow();
        let by = looked_for.iter().find(|item| {
            let &&Item::Value(at, index) = item else {
                return false;
            };
            let naming = self.naming(&self.ty(self.structure(at).ty).instances[index].id);
            naming.get(name).is_some_and(|through| *through)
        });
        if let Some(&by) = by {
            self.stop.set(Some(Stop::Hidden(by)));
        }
        by.is_some()
    }

    /// A value to be kept: an array is handed out from its place, and so is
    /// one that is an element of it. What is kept nests no deeper so,
    /// however long the chain of the instances that made it.
    fn keep(&self, value: Value) -> Value {
        let Value::Array(items) = value else {
            return value;
        };
        let items = items.into_iter().map(|item| self.keep(item)).collect();
        let mut kept = self.kept.borrow_mut();
        kept.push(Rc::new(Value::Array(items)));
        handle(KEPT, kept.len() as At - 1)
    }

    /// A copy of a part of what is kept.
    fn copy(&self, value: &Value) -> Evaluated {
        self.spend(weight(value))?;
        Ok(value.clone())
    }

    fn kept(&self, at: At) -> Rc<Value> {
        Rc::clone(&self.kept.borrow()[at as usize])
    }

    /// The same, for what says how something was read: it does not make a
    /// value a computed one.
    fn beside(&self, item: Item, work: impl FnOnce() -> Evaluated) -> Evaluated {
        let computed = self.computed.get();
        let value = self.once(item, work);
        self.computed.set(computed);
        value
    }

    /// The value of an expression of the description, at a place.
    fn work_out(&self, expr: &'a Expr, at: Place) -> Evaluated {
        self.work_out_in(expr, &names::Scope::new(self, at))
    }

    /// The same, where its names mean this.
    fn work_out_in(&self, expr: &'a Expr, scope: &names::Scope<'_, 'a, S>) -> Evaluated {
        let address = std::ptr::from_ref(expr) as usize;
        let mut measures = self.measures.borrow_mut();
        let (deep, steps) = *measures.entry(address).or_insert_with(|| measure(expr));
        drop(measures);
        if deep > MAX_DEPTH {
            return unsupported(format!("expression nested more than {MAX_DEPTH} deep"));
        }
        self.spend(steps)?;
        let depth = self.depth.get();
        if depth + deep > DEPTH {
            self.stop.set(Some(Stop::Deep));
            return Err(EvalError::TooDeep);
        }
        self.depth.set(depth + deep);
        let value = expr::eval(expr, scope);
        self.depth.set(depth);
        value
    }

    fn holds(&self, cond: &'a Expr, at: Place) -> Result<bool, EvalError> {
        let value = self.work_out(cond, at)?;
        if value == Value::Obj(NONE) {
            return Ok(false);
        }
        match self.whole(value)? {
            Value::Bool(holds) => Ok(holds),
            other => unsupported(format!("a condition that is {}", other.kind())),
        }
    }

    /// The members of a type, by their names.
    fn table(&self, ty: usize) -> Arc<names::Table> {
        let mut names = self.names.borrow_mut();
        let new = || {
            let path = self.tree.path(ty);
            names::Table::new(self.ty(ty), &path, self.unread)
        };
        let known = || self.known.about().table(ty, self.unread, new);
        Arc::clone(names[ty].get_or_insert_with(|| known().unwrap_or_else(|| Arc::new(new()))))
    }

    /// What is known of the types of the library before anything is read.
    fn sizes(&self) -> &OfTypes {
        self.known.about().sizes(self.library)
    }

    /// The size of a type, in bits.
    fn size_of_type(&self, ty: usize) -> Option<u64> {
        let other = || self.known.about().other_sizes(self.library).of_type(ty);
        self.sizes().of_type(ty).unwrap_or_else(other)
    }

    /// That of what an expression names, from the type that writes it.
    fn size_named(&self, from: usize, named: &Expr) -> Option<u64> {
        let other = || {
            let sizes = self.known.about().other_sizes(self.library);
            sizes.of(from, None, named)
        };
        self.sizes().of_named(from, named).unwrap_or_else(other)
    }

    /// That of what `sizeof<name>` names there.
    fn size_of_name(&self, from: usize, name: &str) -> Option<u64> {
        let other = || {
            let sizes = self.known.about().other_sizes(self.library);
            sizes.of_name(from, name)
        };
        self.sizes().of_name(from, name).unwrap_or_else(other)
    }

    /// The names of the instances that may ask for one of this name, and
    /// whether each is one that is read or may ask through one that is.
    fn naming(&self, name: &'a str) -> Arc<MayAsk> {
        let mut known = self.may_ask.borrow_mut();
        let new = || self.known.about().may_ask(&self.tree, name);
        Arc::clone(known.entry(name).or_insert_with(new))
    }

    fn structure(&self, at: At) -> Structure<'a> {
        *self
            .structures
            .borrow()
            .get(at)
            .expect("a structure that was opened")
    }

    fn ty(&self, ty: usize) -> &'a Type {
        self.tree.nodes()[ty].ty
    }

    /// The attribute at a place of a type: in its sequence, or after it for
    /// an instance that is read.
    fn attr_at(&self, ty: usize, place: usize) -> Option<&'a Attr> {
        attr_at(self.ty(ty), place)
    }

    /// A member of a structure: a parameter, a field or an instance.
    fn member_of(&self, at: At, name: &str) -> Evaluated {
        self.spend(1)?;
        match name {
            "_parent" => return self.parent(at),
            "_root" => return Ok(Value::Obj(self.structure(at).root)),
            _ => {}
        }
        let ty = self.structure(at).ty;
        match self.table(ty).get(name) {
            Some(Member::Param(index)) => {
                self.computed.set(true);
                self.param(at, index)
            }
            Some(Member::Value(index)) => {
                self.computed.set(true);
                self.instance(at, index)
            }
            Some(Member::Field(place)) => self.field(at, ty, place),
            Some(Member::Unread) => unsupported("instance that the parser leaves unread"),
            None => unsupported(format!("name that the description does not say: {name}")),
        }
    }

    /// The parameter of a structure at this place among those of its type.
    fn param(&self, at: At, index: usize) -> Evaluated {
        self.once(Item::Param(at, index), || {
            let none = "parameter that is given no value";
            let one = self.structure(at);
            let Some(held) = one.held else {
                // Nothing holds the first structure: its values are given.
                return match self.known.given_for(index) {
                    Some(value) => {
                        self.handed(&self.ty(one.ty).params[index], one.ty, value.clone())
                    }
                    None => unsupported(none),
                };
            };
            let Some(arg) = self.args(at, one.ty, held)?.get(index) else {
                return unsupported(none);
            };
            let by = self.ty(self.structure(held.by).ty);
            let instance = held.place.checked_sub(by.seq.len());
            let instance = instance.map(|index| by.instances[index].id.as_str());
            if self.known.is_later(instance, arg) {
                return unsupported(
                    "parameter made of an instance that may not have been there yet",
                );
            }
            let from = Place {
                within: held.by,
                field: Some(held.place),
                index: held.index,
                added: false,
                when: self.when_called(at, held),
            };
            let value = self.work_out(arg, from)?;
            self.handed(&self.ty(one.ty).params[index], one.ty, value)
        })
    }

    /// The value a parameter is given.
    fn handed(&self, param: &Param, ty: usize, value: Value) -> Evaluated {
        let value = self.of_enum(param.enum_name.as_ref(), ty, value)?;
        let value = match (&param.ty, value) {
            (Some(ValueType::Bytes), Value::Obj(list)) => match Handle::of(list) {
                Handle::Kept(_) => self.given(Value::Obj(list))?,
                _ => Value::Obj(list),
            },
            (_, value) => value,
        };
        match (&param.ty, value) {
            // A list written out is one of numbers until something says
            // that it is bytes, and the other way round.
            (Some(ValueType::Bytes), list @ Value::Array(_)) => names::bytes(list),
            (Some(ValueType::Array(_)), Value::Bytes(bytes)) => Ok(names::numbers(&bytes)),
            (Some(ValueType::Bits(1)), Value::Int(bit @ (0 | 1))) => Ok(Value::Bool(bit == 1)),
            (Some(ValueType::Number(number)), Value::Int(whole)) if names::is_float(*number) => {
                Ok(Value::Float(whole as f64))
            }
            (_, value) => Ok(value),
        }
    }

    /// The computed instance of a structure at this place among those of
    /// its type.
    fn instance(&self, at: At, index: usize) -> Evaluated {
        self.once(Item::Value(at, index), || {
            self.compute(at, index).or_else(|why| {
                // It may be put aside, to be worked out later.
                let known = || {
                    let ty = self.ty(self.structure(at).ty);
                    self.source.computed(at, &ty.instances[index].id)
                };
                let is_put_aside = self.stop.get().is_some();
                known().filter(|_| !is_put_aside).ok_or(why)
            })
        })
    }

    /// The same, not kept: for one that no expression names.
    fn compute(&self, at: At, index: usize) -> Evaluated {
        let ty = self.structure(at).ty;
        let Some(InstanceBody::Value {
            value,
            enum_name,
            cond,
            ..
        }) = self.ty(ty).instances.get(index).map(|one| &one.body)
        else {
            return unsupported("instance that is not computed");
        };
        if self.known.is_so_far(ty, index) {
            return unsupported("array that was being read when asked");
        }
        let place = Place {
            within: at,
            field: None,
            index: None,
            added: false,
            when: When::Asked(index),
        };
        let id = &self.ty(ty).instances[index].id;
        let mut parts = [Some(value), cond.as_ref()].into_iter().flatten();
        if parts.any(|part| self.known.is_later(Some(id), part)) {
            return unsupported("instance made of one that may not have been there yet");
        }
        if let Some(cond) = cond
            && !self.holds(cond, place)?
        {
            return self.left_out(at, index, cond);
        }
        let value = self.work_out(value, place)?;
        self.of_enum(enum_name.as_ref(), ty, value)
    }

    /// What is above a structure.
    fn parent(&self, at: At) -> Evaluated {
        let one = self.structure(at);
        let Some(held) = one.held else {
            return Ok(Value::Obj(NOTHING));
        };
        // A structure of another description knows nothing of this one.
        if self.foreign(one.ty, held.by) && !self.is_given(at, held) {
            return Ok(Value::Obj(NOTHING));
        }
        match &held.attr.parent {
            None => Ok(handle(STRUCTURE, held.by)),
            Some(Expr::Bool(false)) => Ok(Value::Obj(NOTHING)),
            Some(parent) => self.beside(Item::Parent(at), || {
                let from = Place {
                    within: held.by,
                    field: Some(held.place),
                    index: held.index,
                    added: false,
                    when: When::Unknown,
                };
                self.work_out(parent, from)
            }),
        }
    }

    /// Whether a type is of another description than a structure.
    fn foreign(&self, ty: usize, by: At) -> bool {
        let nodes = self.tree.nodes();
        nodes[ty].file != nodes[self.structure(by).ty].file
    }

    /// The field of a structure at a place of its type, or the instance
    /// that is read: nothing when it was not read.
    fn field(&self, at: At, ty: usize, place: usize) -> Evaluated {
        let Some(attr) = self.attr_at(ty, place) else {
            return unsupported("instance that is not read");
        };
        let after = self.ty(ty).seq.len();
        let instance = place.checked_sub(after);
        let name = names::name_of(self.ty(ty), place);
        if instance.is_some() && self.may_hide(&name) {
            return Err(EvalError::TooDeep);
        }
        let Some(found) = self.found_in(at, place)? else {
            // An instance that could not be read is an error.
            return Ok(Value::Obj(instance.map_or(NOTHING, |_| NONE)));
        };
        let held = Holding {
            by: at,
            attr,
            place,
            index: None,
        };
        if attr.repeat.is_some() {
            self.holdings.borrow_mut().insert(found, held);
            return Ok(handle(ARRAY, found));
        }
        self.one(found, held)
    }

    /// The element of an array that was handed out.
    fn element_of(&self, array: At, index: usize) -> Evaluated {
        let held = self.holdings.borrow()[&array];
        let Some(found) = self.source.element(array, index) else {
            return unsupported("element that is not there");
        };
        let index = Some(index);
        self.one(found, Holding { index, ..held })
    }

    /// What is at a place: a structure, or one value of a field.
    fn one(&self, at: At, held: Holding<'a>) -> Evaluated {
        let from = self.structure(held.by).ty;
        let what = match self.source.held(at) {
            Some(Held::Structure(ty)) => {
                self.open(at, held, ty)?;
                return Ok(handle(STRUCTURE, at));
            }
            Some(Held::Opaque) => return self.opaque(at, held),
            Some(Held::Value) => &held.attr.what,
            None => match self.case(at, held)?.map(|what| self.said_by(held.by, what)) {
                Some(Some((by, what @ (What::User { .. } | What::Composite { .. })))) => {
                    let Some(ty) = self.reads(self.structure(by).ty, what) else {
                        let name = match what {
                            What::User { path, .. } => path.join("::"),
                            _ => "a composite".into(),
                        };
                        return unsupported(format!("type that is not found: {name}"));
                    };
                    if self.tree.opaque(ty).is_some() {
                        return self.opaque(at, held);
                    }
                    self.source.value(at, what)?;
                    self.open(at, held, Some(ty))?;
                    return Ok(handle(STRUCTURE, at));
                }
                Some(Some((_, what))) => what,
                Some(None) => return unsupported("type that nothing gives"),
                // Without a case, what is kept is the bytes.
                None => &What::Bytes,
            },
        };
        let Some(value) = self.source.value(at, what)? else {
            return Ok(handle(LEAF, at));
        };
        if let Value::Int(whole) = value
            && reads_float(&held.attr.what)
        {
            return Ok(Value::Float(whole as f64));
        }
        let value = self.of_enum(held.attr.enum_name.as_ref(), from, value)?;
        // Where the source gives names, it gives the one of the enum.
        let number = match &value {
            Value::Int(number) | Value::Enum { value: number, .. } => Some(*number),
            _ => None,
        };
        if let (Some(number), Some(name)) = (number, self.source.label(at))
            && name != self.label(&value)
        {
            return invalid(format!("name in the data: {name:?} for {number}"));
        }
        Ok(value)
    }

    /// The type of what a field or a case reads, when it is a structure.
    fn reads(&self, from: usize, what: &What) -> Option<usize> {
        match what {
            What::User { path, .. } => self.tree.find_type(from, path),
            What::Composite { hash, .. } => {
                let hashes = self.known.about().hashes(&self.tree);
                hashes.root(&self.tree, *hash)
            }
            _ => None,
        }
    }

    /// The types that a field may read, each with what reads it.
    fn choices(&self, held: Holding<'a>) -> Rc<Choices<'a>> {
        let from = self.structure(held.by).ty;
        if let Some(known) = self.choices.borrow().get(&(from, held.place)) {
            return Rc::clone(known);
        }
        // What a type parameter is goes by the structure, and is not kept.
        let is_given = Cell::new(false);
        let typed = |what: &'a What| {
            is_given.set(is_given.get() || matches!(what, What::TypeParam(_)));
            let (by, what) = self.said_by(held.by, what)?;
            Some((self.reads(self.structure(by).ty, what)?, what))
        };
        let found: Rc<Choices> = Rc::new(match &held.attr.what {
            What::Switch(choice) => {
                let cases = choice.cases.iter();
                cases.filter_map(|(_, what)| typed(what)).collect()
            }
            what => typed(what).into_iter().collect(),
        });
        if !is_given.get() {
            let kept = Rc::clone(&found);
            self.choices.borrow_mut().insert((from, held.place), kept);
        }
        found
    }

    /// Whether a structure may compute something: its type when it is told,
    /// or else any that its field reads.
    fn may_compute(&self, ty: Option<usize>, held: Holding<'a>) -> bool {
        let choices = self.choices(held);
        let one = ty.filter(|ty| choices.iter().any(|(read, _)| read == ty));
        match one {
            Some(ty) => self.known.computes(ty),
            None if choices.is_empty() => true,
            None => choices.iter().any(|&(read, _)| self.known.computes(read)),
        }
    }

    /// Keeps what a structure is, the first time that it is come to. `ty`
    /// is its type, when the source knows it.
    fn open(&self, at: At, held: Holding<'a>, ty: Option<usize>) -> Result<(), EvalError> {
        if self.structures.borrow().get(at).is_some() {
            return Ok(());
        }
        let choices = self.choices(held);
        let told = ty.filter(|ty| choices.iter().any(|(read, _)| read == ty));
        let alone = || {
            let (first, rest) = choices.split_first()?;
            rest.iter().all(|one| one.0 == first.0).then_some(first.0)
        };
        let ty = match told.or_else(alone) {
            Some(ty) => ty,
            None => {
                self.case(at, held)?;
                let said = self.said_at(at, held);
                match said.and_then(|(by, what)| self.reads(self.structure(by).ty, what)) {
                    Some(ty) => ty,
                    None => return unsupported("structure whose type is not known"),
                }
            }
        };
        // One that a composite is given has the root of who gives it.
        let by = match self.foreign(ty, held.by) {
            true => (self.said_at(at, held)).map_or(held.by, |(by, _)| by),
            false => held.by,
        };
        let root = match (self.foreign(ty, by), self.tree.nodes()[ty].parent) {
            (false, _) => self.structure(by).root,
            (true, None) => u64::from(at),
            (true, Some(_)) => NOTHING,
        };
        let one = Structure {
            ty,
            held: Some(held),
            root,
        };
        self.structures.borrow_mut().insert(at, one);
        Ok(())
    }

    /// What the parameters of a structure of this type are given.
    fn args(&self, at: At, ty: usize, held: Holding<'a>) -> Result<&'a [Expr], EvalError> {
        let choices = self.choices(held);
        let mut read = choices.iter().filter(|(read, _)| *read == ty);
        let what = match (read.next(), read.next()) {
            (Some((_, what)), None) => Some(*what),
            _ => {
                self.case(at, held)?;
                self.said_at(at, held).map(|(_, what)| what)
            }
        };
        Ok(match what {
            Some(What::User { args, .. } | What::Composite { args, .. }) => args,
            _ => &[],
        })
    }

    /// What was read at a place: what its field says, or the case that its
    /// choice took. Nothing when it took none.
    fn case(&self, at: At, held: Holding<'a>) -> Result<Option<&'a What>, EvalError> {
        let What::Switch(choice) = &held.attr.what else {
            return Ok(Some(&held.attr.what));
        };
        self.holdings.borrow_mut().insert(at, held);
        let taken = self.beside(Item::Case(at), || {
            let from = Place {
                within: held.by,
                field: Some(held.place),
                index: held.index,
                added: false,
                when: self.when_chosen(at, held),
            };
            let taken = self.taken(choice, from)?;
            Ok(taken.map_or(Value::Bool(false), |taken| Value::Int(taken as i128)))
        })?;
        Ok(match taken {
            Value::Int(taken) => Some(&choice.cases[taken as usize].1),
            _ => None,
        })
    }

    /// The place of the case a choice takes: the first whose key is the
    /// value, or the one with no key. A key is worked out only when none
    /// before it is the value.
    fn taken(&self, choice: &'a Switch<What>, at: Place) -> Result<Option<usize>, EvalError> {
        let on = self.given(self.work_out(&choice.on, at)?)?;
        let known = self.keys(choice, at)?;
        for (place, (key, _)) in choice.cases.iter().enumerate() {
            self.spend(1)?;
            let is = match (key, &known) {
                (None, _) => false,
                (Some(key), None) => {
                    let key = self.given(self.work_out(key, at)?)?;
                    expr::equal("==", &on, &key)?
                }
                (Some(_), Some(known)) => match &known[place] {
                    Some(key) => expr::equal("==", &on, key)?,
                    None => false,
                },
            };
            if is {
                return Ok(Some(place));
            }
        }
        Ok(choice.cases.iter().position(|(key, _)| key.is_none()))
    }

    /// The keys of a choice that name nothing, worked out once. Nothing
    /// when one of them names something.
    fn keys(
        &self,
        choice: &'a Switch<What>,
        at: Place,
    ) -> Result<Option<Rc<Vec<Option<Value>>>>, EvalError> {
        let address = std::ptr::from_ref(choice) as usize;
        if let Some(known) = self.keys.borrow().get(&address) {
            return Ok(Some(Rc::clone(known)));
        }
        let keys = choice.cases.iter().map(|(key, _)| key);
        if keys.clone().flatten().any(names_something) {
            return Ok(None);
        }
        let value = |key: &'a Option<Expr>| {
            let value = key.as_ref().map(|key| self.work_out(key, at));
            value.map(|value| self.given(value?)).transpose()
        };
        let values = Rc::new(keys.map(value).collect::<Result<Vec<_>, _>>()?);
        self.keys.borrow_mut().insert(address, Rc::clone(&values));
        Ok(Some(values))
    }

    /// A number as a value of the enum it is said to be of.
    fn of_enum(&self, name: Option<&Path>, ty: usize, value: Value) -> Evaluated {
        let (Some(name), Value::Int(number)) = (name, &value) else {
            return Ok(value);
        };
        let Some(found) = self.tree.find_enum(ty, name) else {
            return unsupported(format!("enum that is not found: {}", name.join("::")));
        };
        Ok(Value::Enum {
            ty: self.enum_name(found),
            value: *number,
        })
    }

    /// The name of an enum from its root, which no other enum has.
    fn enum_name(&self, found: &'a Enum) -> String {
        self.enums.borrow_mut().name(&self.tree, found)
    }

    /// The name an enum gives a value, when it gives one.
    pub fn label(&self, value: &Value) -> Option<&'a str> {
        let Value::Enum { ty, value } = value else {
            return None;
        };
        let named = |(number, name): &'a (i128, String)| (number == value).then_some(name.as_str());
        let found = self.enums.borrow_mut().named(&self.tree, ty)?;
        found.values.iter().find_map(named)
    }

    /// A value, as an expression would write it.
    pub fn show(&self, value: &Value) -> String {
        let list = |items: Vec<String>| format!("[{}]", items.join(", "));
        match value {
            Value::Int(value) => value.to_string(),
            Value::Float(value) => format!("{value:?}"),
            Value::Bool(value) => value.to_string(),
            Value::Str(text) => Expr::Str(text.clone()).to_string(),
            Value::Bytes(bytes) => {
                let bytes = bytes.iter().map(|byte| format!("0x{byte:02x}"));
                format!("bytes {}", list(bytes.collect()))
            }
            Value::Array(items) => list(items.iter().map(|item| self.show(item)).collect()),
            Value::Enum { ty, value: number } => match self.label(value) {
                Some(label) => format!("{ty}::{label}"),
                None => format!("{number}, which {ty} does not name"),
            },
            Value::Obj(object) => match Handle::of(*object) {
                Handle::Nothing => "null".into(),
                Handle::Structure(at) => {
                    let ty = self.structure(at).ty;
                    format!("a structure of type {}", self.tree.path(ty))
                }
                Handle::Array(_) | Handle::Kept(_) => "an array".into(),
                Handle::Leaf(_) => "a value".into(),
                Handle::Loose(at) => self.loose_shown(at).into(),
                Handle::Stream(_) => "a stream".into(),
            },
        }
    }

    /// The value itself, when a place was handed out for it: what was not
    /// read has none.
    fn whole(&self, value: Value) -> Evaluated {
        match value {
            Value::Obj(NOTHING | NONE) => invalid("value of what was not read"),
            value => self.given(value),
        }
    }

    /// The same, where nothing is a value: elements that are structures
    /// stay so.
    fn given(&self, value: Value) -> Evaluated {
        self.given_within(value, 0)
    }

    /// The same, in so many lists: they nest [`MAX_DEPTH`] deep at most.
    fn given_within(&self, value: Value, lists: usize) -> Evaluated {
        let object = match value {
            Value::Obj(object) => object,
            Value::Array(items) => {
                let whole = |item: &Value| !matches!(item, Value::Obj(_) | Value::Array(_));
                if items.iter().all(whole) {
                    return Ok(Value::Array(items));
                }
                deeper(lists)?;
                let items = items.into_iter();
                let given = items.map(|item| self.given_within(item, lists + 1));
                return Ok(Value::Array(given.collect::<Result<_, _>>()?));
            }
            value => return Ok(value),
        };
        match Handle::of(object) {
            Handle::Leaf(at) => {
                let value = self.source.whole(at)?;
                self.spend(weight(&value))?;
                Ok(value)
            }
            Handle::Array(at) => {
                let count = self.count_once_more(at)?;
                let element = |index| self.given_within(self.element_of(at, index)?, lists + 1);
                Ok(Value::Array(
                    (0..count).map(element).collect::<Result<_, _>>()?,
                ))
            }
            Handle::Kept(at) => {
                let value = self.kept(at);
                self.spend(weight(&value))?;
                self.given_within((*value).clone(), lists)
            }
            Handle::Loose(at) => self.loose_value(at, lists),
            Handle::Nothing | Handle::Structure(_) | Handle::Stream(_) => Ok(value),
        }
    }
}

/// Whether there may be a list in so many others.
pub(crate) fn deeper(lists: usize) -> Result<(), EvalError> {
    match lists < MAX_DEPTH {
        true => Ok(()),
        false => unsupported(format!("lists nested more than {MAX_DEPTH} deep")),
    }
}

/// How many steps handing a value out takes: its bytes, or its elements.
fn weight(value: &Value) -> usize {
    match value {
        Value::Str(text) => text.len(),
        Value::Bytes(bytes) => bytes.len(),
        Value::Array(items) => items.iter().map(|item| 1 + weight(item)).sum(),
        _ => 0,
    }
}

/// How deep an expression nests, and how many steps its own parts take: one
/// for each, and one for each byte of its text. Past the depth that is
/// walked, the first is only known to be more.
fn measure(expr: &Expr) -> (usize, usize) {
    fn walk(expr: &Expr, depth: usize, steps: &mut usize) -> usize {
        *steps += match expr {
            Expr::Str(text) => 1 + text.len(),
            _ => 1,
        };
        if depth > MAX_DEPTH {
            return depth;
        }
        let deeper = |part| walk(part, depth + 1, steps);
        expr.parts().into_iter().map(deeper).max().unwrap_or(depth)
    }
    let mut steps = 0;
    let deep = walk(expr, 1, &mut steps);
    (deep, steps)
}

/// Whether an expression names something: its value may then change.
fn names_something(expr: &Expr) -> bool {
    matches!(expr, Expr::Name(_)) || expr.parts().into_iter().any(names_something)
}
