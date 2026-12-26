//! What is said of the instances that could not be worked out, and going
//! through those of a file.

use std::fmt;
use std::rc::Rc;

use super::names::Member;
use super::quick::{Numbers, Quick, Scratch};
use super::{At, Evaluated, Handle, Held, Holding, Source, Spans, Values, unsupported};
use crate::expr::{EvalError, Value};
use crate::found::Found;
use crate::lower::stands_for;
use crate::model::InstanceBody;

/// A field, by its name in the structure that has it, and for an instance
/// read at a position its place among those of the type.
pub(crate) type Named<'n> = (&'n str, Option<usize>);

/// A computed instance that is not in the data of a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Uncomputed {
    /// Where it would be in the data, as [`crate::lower::LeftOut::path`]
    /// says it.
    pub path: String,
    /// The instance, as `type/instance`.
    pub name: String,
    pub why: EvalError,
    /// In how many other structures of the file the same instance is not
    /// there for the same reason. Those that a value of the file is the
    /// reason of are told one by one, and this is 0 for them.
    pub others: usize,
}

impl fmt::Display for Uncomputed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Uncomputed { path, name, .. } = self;
        write!(f, "{path} ({name}): ")?;
        match &self.why {
            EvalError::TooDeep => f.write_str("it is computed from itself")?,
            EvalError::Invalid(what) => write!(f, "it cannot be worked out: {what}")?,
            why if of_the_file(why) => write!(f, "it cannot be worked out: {why}")?,
            EvalError::Unsupported(what) => write!(f, "not known how to work it out: {what}")?,
            EvalError::NotYet(what) => write!(f, "it is not known yet: {what}")?,
            why => write!(f, "not known how to work it out: {why}")?,
        }
        match self.others {
            0 => Ok(()),
            1 => f.write_str(", and so is 1 other"),
            others => write!(f, ", and so are {others} others"),
        }
    }
}

/// Whether a value of the file is why something cannot be worked out:
/// another file may do.
pub(crate) fn of_the_file(why: &EvalError) -> bool {
    matches!(
        why,
        EvalError::Overflow
            | EvalError::DivisionByZero
            | EvalError::IndexOutOfRange { .. }
            | EvalError::Invalid(_)
    )
}

/// What a file computes takes more steps than there are for it
/// ([`super::most_work`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TooMuch {
    pub steps: u64,
}

impl fmt::Display for TooMuch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let TooMuch { steps } = self;
        write!(f, "what is computed from it takes more than {steps} steps")
    }
}

impl std::error::Error for TooMuch {}

/// The most characters that are kept of what is told of a value.
const TOLD: usize = 120;

/// An error with no more than so much of the value it is about, which may
/// be as long as the file.
pub(crate) fn brief(why: EvalError) -> EvalError {
    match why {
        EvalError::Invalid(what) => EvalError::Invalid(match what.char_indices().nth(TOLD) {
            Some((end, _)) => format!("{}...", &what[..end]),
            None => what,
        }),
        why => why,
    }
}

impl<'a> Values<'a, Spans<'a>> {
    /// Says what the structure at a place is: what this field of the
    /// structure at `by` holds, or its element of this number. What holds it
    /// is said before it is. Gives whether it computes something, or nothing
    /// when that is known not to be and it was not said what it is: it is
    /// `always` when what it holds needs it.
    pub(crate) fn enter(
        &self,
        at: At,
        by: At,
        named: Named,
        index: Option<usize>,
        always: bool,
    ) -> Result<Option<bool>, EvalError> {
        let Some(held) = self.holding(by, named, index) else {
            return unsupported("structure whose type is not known");
        };
        let said = match self.source.held(at) {
            Some(Held::Structure(ty)) => ty,
            _ => None,
        };
        if !always && !self.may_compute(said, held) {
            return Ok(None);
        }
        self.settle(|| self.open(at, held, said))?;
        Ok(Some(self.known.computes(self.structure(at).ty)))
    }

    /// What is held by this field of the structure at `by`.
    fn holding(
        &self,
        by: At,
        (name, instance): Named,
        index: Option<usize>,
    ) -> Option<Holding<'a>> {
        if let Some(names) = stands_for(name) {
            return self.stood_for(by, &names);
        }
        let ty = self.structure(by).ty;
        let after = self.ty(ty).seq.len();
        let unnamed = || name.strip_prefix("_unnamed")?.parse::<usize>().ok();
        let place = match (instance, self.table(ty).get(name)) {
            (Some(instance), _) => after + instance,
            (None, Some(Member::Field(place))) if place < after => place,
            _ => unnamed()?,
        };
        Some(Holding {
            by,
            attr: self.attr_at(ty, place)?,
            place,
            index,
        })
    }

    /// What is held by the field that these names lead to from the structure
    /// at `by`, which are those of structures around it but for the last.
    fn stood_for(&self, mut by: At, names: &[&str]) -> Option<Holding<'a>> {
        let (name, above) = names.split_last()?;
        for name in above {
            let around = match *name {
                "_root" => Value::Obj(self.structure(by).root),
                _ => self.parent(by).ok()?,
            };
            by = match around {
                Value::Obj(around) => match Handle::of(around) {
                    Handle::Structure(at) => at,
                    _ => return None,
                },
                _ => return None,
            };
        }
        let ty = self.structure(by).ty;
        let Some(Member::Field(place)) = self.table(ty).get(name) else {
            return None;
        };
        Some(Holding {
            by,
            attr: self.attr_at(ty, place)?,
            place,
            index: None,
        })
    }

    /// Every computed instance that what this field holds may have, for
    /// when its type is not known: where it would be, and its name.
    pub(crate) fn may_have(
        &self,
        by: At,
        named: Named,
        index: Option<usize>,
    ) -> Vec<(String, String)> {
        let (Some(held), Ok(mut path)) = (self.holding(by, named, index), self.path(by)) else {
            return Vec::new();
        };
        let index = index.map(|index| index.to_string());
        for name in [Some(named.0), index.as_deref()].into_iter().flatten() {
            path.push_str(if path.is_empty() { "" } else { "/" });
            path.push_str(name);
        }
        let mut types: Vec<usize> = self.choices(held).iter().map(|(ty, _)| *ty).collect();
        types.sort_unstable();
        types.dedup();
        let mut found = Vec::new();
        for ty in types {
            for one in &self.ty(ty).instances {
                if matches!(one.body, InstanceBody::Value { .. }) {
                    let id = &one.id;
                    found.push((
                        format!("{path}/{id}"),
                        format!("{}/{id}", self.tree.path(ty)),
                    ));
                }
            }
        }
        found
    }

    /// What the structure at a place needs to be said for what it computes,
    /// without a word of what holds it.
    #[inline]
    pub(crate) fn needs(&self, at: At) -> Needs {
        match self.source.type_of(at) {
            Some(ty) if !self.known.computes(ty) => Needs::Nothing,
            Some(ty) if self.numbers(ty).is_some_and(|numbers| numbers.alone) => Needs::Itself(ty),
            _ => Needs::Around,
        }
    }

    /// The type of a structure that was entered.
    pub(crate) fn type_of(&self, at: At) -> usize {
        self.structure(at).ty
    }

    fn numbers(&self, ty: usize) -> Option<&Numbers> {
        let numbers = self.known.numbers(ty, || Numbers::of(self, ty));
        (!numbers.is_empty() && !self.known.by_name()).then_some(numbers)
    }

    pub(crate) fn known(&self) -> &super::Known {
        &self.known
    }

    /// Whether each value is worked out by the evaluator, whatever else says
    /// what it is.
    pub(crate) fn only_by_name(&self) -> bool {
        self.known.by_name()
    }

    /// The instances of a type, by their places, nothing being known of them.
    pub(crate) fn unknown(&self, ty: usize, to: &mut Vec<Quick>) {
        to.clear();
        to.resize(self.ty(ty).instances.len(), Quick::Unknown);
    }

    /// What the instances of a structure of this type are worth, by their
    /// places among those of the type, as far as that is quickly known.
    pub(crate) fn quickly(&self, at: At, ty: usize, scratch: &mut Scratch, to: &mut Vec<Quick>) {
        self.unknown(ty, to);
        if let Some(numbers) = self.numbers(ty)
            && self.spend(numbers.steps).is_ok()
        {
            numbers.run(self, at, scratch, to);
        }
    }

    /// The name of an instance of a type.
    pub(crate) fn name_in(&self, ty: usize, index: usize) -> &'a str {
        &self.ty(ty).instances[index].id
    }

    /// The name of an instance of a structure that was entered.
    pub(crate) fn name_of(&self, at: At, index: usize) -> &'a str {
        self.name_in(self.structure(at).ty, index)
    }

    /// The same, after that of its type: `type/instance`.
    pub(crate) fn full_name(&self, at: At, index: usize) -> String {
        let ty = self.tree.path(self.structure(at).ty);
        format!("{ty}/{}", self.name_of(at, index))
    }

    /// The value of a computed instance, places as they are handed out.
    pub(crate) fn computed_at(&self, at: At, index: usize) -> Evaluated {
        let named = self.known.names(self.name_of(at, index));
        self.settle(|| match named {
            true => self.instance(at, index),
            // Nothing else asks for it: it is not kept.
            false => self.compute(at, index),
        })
    }

    /// The way in the data to a structure that a value is, as
    /// [`crate::lower::LeftOut::path`] says it: the first structure is at
    /// no name.
    pub(crate) fn path(&self, at: At) -> Result<String, EvalError> {
        match self.structure(at).held {
            Some(held) => self.path_held(held),
            None => Ok(String::new()),
        }
    }

    /// The same for what a field holds.
    fn path_held(&self, held: Holding<'a>) -> Result<String, EvalError> {
        let mut names = Vec::new();
        let mut left = Some(held);
        while let Some(held) = left {
            self.spend(1)?;
            names.extend(held.index.map(|index| index.to_string()));
            let by = self.structure(held.by);
            names.push(super::names::name_of(self.ty(by.ty), held.place).into_owned());
            left = by.held;
        }
        names.reverse();
        Ok(names.join("/"))
    }

    /// The same for a computed instance.
    pub(crate) fn path_of(&self, at: At, index: usize) -> Result<String, EvalError> {
        let mut path = self.path(at)?;
        path.push_str(if path.is_empty() { "" } else { "/" });
        path.push_str(self.name_of(at, index));
        Ok(path)
    }

    /// Takes the steps of so many bytes that are written.
    pub(crate) fn wrote(&self, bytes: usize) -> Result<(), EvalError> {
        self.spend(bytes)
    }

    /// What a value that was handed out is.
    pub(crate) fn seen(&self, object: u64) -> Result<Seen, EvalError> {
        Ok(match Handle::of(object) {
            Handle::Nothing => Seen::Nothing,
            Handle::Structure(at) => Seen::Structure(self.path(at)?),
            Handle::Array(at) => Seen::Array(self.count(at)?),
            Handle::Leaf(at) => Seen::Field(at),
            Handle::Kept(at) => Seen::Kept(self.kept(at)),
            Handle::Loose(at) => self.loose_seen(at, |held| self.path_held(held))?,
            Handle::Stream(_) => return unsupported("a stream as a value"),
        })
    }

    /// An element of an array that was handed out.
    pub(crate) fn nth(&self, object: u64, index: usize) -> Evaluated {
        match Handle::of(object) {
            Handle::Array(at) => self.settle(|| self.element_of(at, index)),
            _ => Ok(Value::Obj(object)),
        }
    }
}

/// What a structure needs to be said for what it computes.
#[derive(Clone, Copy)]
pub(crate) enum Needs {
    /// It computes nothing.
    Nothing,
    /// It is of this type, and its own fields say it all.
    Itself(usize),
    /// What holds it, and what it is there.
    Around,
}

/// What a handle is, for what writes it.
pub(crate) enum Seen {
    Nothing,
    /// A structure, by the way to it.
    Structure(String),
    /// An array of so many elements.
    Array(usize),
    /// The field at this place, as it was read.
    Field(At),
    /// An array that was worked out.
    Kept(Rc<Value>),
    /// The value at this place of what a function found.
    Found(Rc<Found>, usize),
}
