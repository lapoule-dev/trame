//! The values that a file is made from, as expressions look at them.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::make::join;
use super::{Left, Put, leaf};
use crate::computed::{At, FIRST, Held, Source, Spans};
use crate::expr::{EvalError, Value};
use crate::found::Found;
use crate::lower::reads_float;
use crate::model::What;

/// How deep the values that a file is made from may hold others.
pub const DEEPEST: usize = 256;

/// A value, and those that it holds: their places are among
/// [`Given::kids`].
struct Node<'p> {
    value: &'p Put,
    kids: Range<usize>,
}

/// Every value of a tree, each by its place in a walk from its root.
pub struct Given<'p> {
    nodes: Vec<Node<'p>>,
    kids: Vec<At>,
    /// The numbers that were given by a name, once it is known of which
    /// enum.
    named: RefCell<HashMap<At, i128>>,
    /// The stream that each structure is written in, where each stands, and
    /// how long it is when that is said.
    streams: RefCell<HashMap<At, usize>>,
    stands: RefCell<Vec<(usize, Option<usize>)>>,
    /// The instances with no position that are not written, each by its
    /// structure and its place among the instances there.
    waiting: RefCell<HashSet<(At, usize)>>,
    /// Those that were asked for, in the order in which they were.
    asked: RefCell<Vec<(At, usize)>>,
}

impl<'p> Given<'p> {
    /// Nothing when values nest too deep, or are too many.
    pub fn new(root: &'p Put) -> Option<Given<'p>> {
        let mut all = Given {
            nodes: Vec::new(),
            kids: Vec::new(),
            named: RefCell::default(),
            streams: RefCell::default(),
            stands: RefCell::default(),
            waiting: RefCell::default(),
            asked: RefCell::default(),
        };
        all.add(root, DEEPEST)?;
        Some(all)
    }

    fn add(&mut self, value: &'p Put, deep: usize) -> Option<At> {
        let deep = deep.checked_sub(1)?;
        // The highest places are for what is not there.
        let at = At::try_from(self.nodes.len()).ok()?;
        let at = Some(at).filter(|at| *at < At::MAX / 2)?;
        self.nodes.push(Node { value, kids: 0..0 });
        let kids: Option<Vec<At>> = match value {
            Put::List(items) => items.iter().map(|one| self.add(one, deep)).collect(),
            Put::Map(items) => items.iter().map(|(_, one)| self.add(one, deep)).collect(),
            _ => return Some(at),
        };
        let kids = kids?;
        let start = self.kids.len();
        self.kids.extend(kids);
        self.nodes[at as usize].kids = start..self.kids.len();
        Some(at)
    }

    /// How many values there are.
    pub fn how_many(&self) -> usize {
        self.nodes.len()
    }

    /// The value at a place: nothing where none was given.
    pub fn get(&self, at: At) -> Option<&'p Put> {
        let node = self.nodes.get(at as usize)?;
        Some(node.value).filter(|value| **value != Put::Null)
    }

    /// The places of the values that one holds.
    pub fn held(&self, at: At) -> &[At] {
        let node = self.nodes.get(at as usize);
        node.map_or(&[], |node| &self.kids[node.kids.clone()])
    }

    /// The places that lead to a value, each among those that the one before
    /// holds.
    pub fn steps(&self, at: At) -> Vec<usize> {
        let (mut steps, mut here) = (Vec::new(), FIRST);
        while here != at {
            // A value comes before those that it holds, and they before the
            // next one.
            let step = self.held(here).partition_point(|kid| *kid <= at);
            let Some(step) = step.checked_sub(1) else {
                break;
            };
            steps.push(step);
            here = self.held(here)[step];
        }
        steps
    }

    /// The names that lead to it.
    pub fn path(&self, at: At) -> String {
        let (mut path, mut here) = (String::new(), FIRST);
        for step in self.steps(at) {
            let name = match self.nodes[here as usize].value {
                Put::Map(items) => items[step].0.clone(),
                _ => format!("[{step}]"),
            };
            path = join(&path, &name);
            here = self.held(here)[step];
        }
        path
    }

    /// What stands with each value, by the place of the value.
    pub fn beside<'l>(&self, left: &'l Left) -> HashMap<At, &'l Left> {
        let mut all = HashMap::new();
        let mut next = vec![(FIRST, left)];
        while let Some((at, left)) = next.pop() {
            all.insert(at, left);
            let held = self.held(at);
            let inside = left.inside.iter();
            next.extend(inside.filter_map(|(step, left)| Some((*held.get(*step)?, left))));
        }
        all
    }

    /// What a structure is given under a name.
    pub fn under(&self, at: At, name: &str) -> Option<At> {
        let Some(Put::Map(items)) = self.get(at) else {
            return None;
        };
        let place = items.iter().position(|(one, _)| one == name)?;
        Some(self.held(at)[place]).filter(|at| self.get(*at).is_some())
    }

    /// Adds a stream, and says how long it is when that is known.
    pub fn add_stream(&self, long: Option<usize>) {
        self.stands.borrow_mut().push((0, long));
    }

    /// How many bytes of a stream are left from a place on, when that is
    /// known.
    pub fn left(&self, stream: usize, at: usize) -> Option<usize> {
        self.stands.borrow()[stream].1?.checked_sub(at)
    }

    /// Says where a stream stands, and gives where it stood.
    pub fn stand(&self, stream: usize, at: usize) -> usize {
        std::mem::replace(&mut self.stands.borrow_mut()[stream].0, at)
    }

    /// Says in which stream a structure is written.
    pub fn is_in(&self, structure: At, stream: usize) {
        self.streams.borrow_mut().insert(structure, stream);
    }

    pub fn stream_of(&self, structure: At) -> Option<usize> {
        self.streams.borrow().get(&structure).copied()
    }

    /// Says that an instance is written where it is first asked for.
    pub fn waits(&self, structure: At, instance: usize) {
        self.waiting.borrow_mut().insert((structure, instance));
    }

    /// Whether one is still to be asked for.
    pub fn is_waiting(&self, structure: At, instance: usize) -> bool {
        self.waiting.borrow().contains(&(structure, instance))
    }

    /// Whether some are.
    pub fn has_waiting(&self) -> bool {
        !self.waiting.borrow().is_empty()
    }

    /// Says that one is written now: whether it was not yet.
    pub fn is_written(&self, structure: At, instance: usize) -> bool {
        self.waiting.borrow_mut().remove(&(structure, instance))
    }

    /// Those that were asked for since this was last looked at.
    pub fn asked(&self) -> Vec<(At, usize)> {
        std::mem::take(&mut self.asked.borrow_mut())
    }

    /// Says which number a name is.
    pub fn is_named(&self, at: At, number: i128) {
        self.named.borrow_mut().insert(at, number);
    }
}

fn unsupported<T>(what: &str) -> Result<T, EvalError> {
    Err(EvalError::Unsupported(what.into()))
}

const NOT: &str = "a value that is not what the description says";

impl Source for Given<'_> {
    fn member(&self, at: At, name: &str, instance: Option<usize>) -> Result<Option<At>, EvalError> {
        if let Some(instance) = instance.filter(|one| self.is_waiting(at, *one)) {
            self.asked.borrow_mut().push((at, instance));
        }
        match self.under(at, name) {
            None => Err(EvalError::UnknownName(name.into())),
            found => Ok(found),
        }
    }

    fn count(&self, array: At) -> usize {
        self.held(array).len()
    }

    fn element(&self, array: At, index: usize) -> Option<At> {
        self.held(array).get(index).copied()
    }

    /// The description says, whose choices are followed.
    fn held(&self, _: At) -> Option<Held> {
        None
    }

    fn value(&self, at: At, what: &What) -> Result<Option<Value>, EvalError> {
        let Some(value) = self.get(at) else {
            return unsupported(NOT);
        };
        Ok(Some(match what {
            What::User { .. } | What::Composite { .. } => match value {
                Put::Map(_) => return Ok(None),
                _ => return unsupported(NOT),
            },
            What::Magic(_) | What::Bytes | What::Opaque => match leaf::as_bytes(value) {
                Some(bytes) => Value::Bytes(bytes),
                None => return unsupported(NOT),
            },
            What::Str { .. } => match value {
                Put::Str(text) | Put::Said(text) | Put::Word(text) => Value::Str(text.clone()),
                // It is no text of its encoding, and so none that it is
                // compared with.
                value => match leaf::undecoded(value) {
                    Some(bytes) => Value::Str(String::from_utf8_lossy(&bytes).into_owned()),
                    None => return unsupported(NOT),
                },
            },
            What::Number(_) if reads_float(what) => match leaf::as_float(value) {
                Some(value) => Value::Float(value),
                None => return unsupported(NOT),
            },
            // One bit is true or false.
            What::Bits { width: 1, .. } => match leaf::as_int(value) {
                Some(number) => Value::Bool(number == 1),
                None => return unsupported(NOT),
            },
            What::Number(_) | What::Bits { .. } => match value {
                Put::Bool(truth) => Value::Bool(*truth),
                value => {
                    let named = || self.named.borrow().get(&at).copied();
                    match leaf::as_int(value).or_else(named) {
                        Some(number) => Value::Int(number),
                        None => return unsupported(NOT),
                    }
                }
            },
            What::Switch(_) | What::TypeParam(_) | What::Text(_) => {
                return unsupported("what has no value of its own");
            }
        }))
    }

    /// Nothing but structures is handed out as a place.
    fn whole(&self, _: At) -> Result<Value, EvalError> {
        unsupported(NOT)
    }

    fn bytes(&self, _: At) -> Option<&[u8]> {
        None
    }

    fn found(&self, _: At) -> Option<Found> {
        None
    }

    fn label(&self, _: At) -> Option<Option<&str>> {
        None
    }

    fn spans(&self) -> Option<&Spans<'_>> {
        None
    }

    fn knows_streams(&self) -> bool {
        true
    }

    fn stream(&self, owner: At, name: &str) -> Option<Value> {
        let (at, long) = self.stands.borrow()[self.stream_of(owner)?];
        match name {
            "pos" => Some(Value::Int(at as i128)),
            "size" => long.map(|long| Value::Int(long as i128)),
            "eof" => long.map(|long| Value::Bool(at >= long)),
            _ => None,
        }
    }

    fn computed(&self, structure: At, name: &str) -> Option<Value> {
        let at = self.under(structure, name)?;
        match self.get(at)? {
            Put::Bool(truth) => Some(Value::Bool(*truth)),
            Put::Float(number) => Some(Value::Float(*number)),
            Put::Bytes(bytes) => Some(Value::Bytes(bytes.clone())),
            value => match (value.written(), leaf::as_int(value)) {
                (Some("true"), _) => Some(Value::Bool(true)),
                (Some("false"), _) => Some(Value::Bool(false)),
                (_, Some(number)) => Some(Value::Int(number)),
                _ => value.as_text().map(|text| Value::Str(text.into())),
            },
        }
    }
}
