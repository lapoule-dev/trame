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

/// A value, and those that it holds.
struct Node<'p> {
    value: &'p Put,
    kids: Kids,
}

/// Where the places of the values that one holds are.
#[derive(Clone)]
enum Kids {
    /// Among [`Given::kids`].
    Listed(Range<usize>),
    /// These, one after the other: those of numbers that are kept together
    /// ([`Put::List`]), counted from the first of all such.
    Numbers(Range<At>),
}

/// The places of the values that one holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Places<'g> {
    Listed(&'g [At]),
    Numbers(Range<At>),
}

impl Places<'_> {
    pub fn len(&self) -> usize {
        match self {
            Places::Listed(all) => all.len(),
            Places::Numbers(all) => all.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn get(&self, index: usize) -> Option<At> {
        match self {
            Places::Listed(all) => all.get(index).copied(),
            Places::Numbers(all) => all.clone().nth(index),
        }
    }

    /// Whether one is among them: they are in order.
    pub fn has(&self, at: At) -> bool {
        match self {
            Places::Listed(all) => all.binary_search(&at).is_ok(),
            Places::Numbers(all) => all.contains(&at),
        }
    }

    pub fn iter(&self) -> impl ExactSizeIterator<Item = At> + '_ {
        (0..self.len()).map(|index| self.get(index).expect("one of them"))
    }
}

/// The lists of numbers that are kept together, each with the places of its
/// numbers: these come after those of all the other values.
#[derive(Clone, Debug, Default)]
pub(super) struct Together {
    /// In the order of their places, and of those of their numbers.
    lists: Vec<(At, Range<At>)>,
    /// The first place that is that of such a number, once all are known.
    first: At,
    count: At,
}

impl Together {
    /// The list of a number, and which it is there.
    fn number(&self, at: At) -> Option<(At, usize)> {
        let after = self.lists.partition_point(|(_, all)| all.end <= at);
        let (list, all) = self.lists.get(after)?;
        let nth = at.checked_sub(all.start)?;
        Some((*list, nth as usize))
    }

    /// The place that a value has when every number is walked to where it
    /// is, which is the same however the lists are kept.
    pub fn walked(&self, at: At) -> At {
        // How many numbers of lists come before one that is no such number.
        let before = |at: At| {
            let lists = self.lists.partition_point(|(list, _)| *list < at);
            let last = lists.checked_sub(1).map(|last| &self.lists[last].1);
            last.map_or(0, |all| all.end - self.first)
        };
        match self.number(at) {
            Some((list, nth)) => list + before(list) + 1 + nth as At,
            None => at + before(at),
        }
    }

    /// The place that a value has here, from [`Together::walked`].
    fn placed(&self, walked: At) -> At {
        let start = |(list, all): &(At, Range<At>)| list + (all.start - self.first);
        let after = self.lists.partition_point(|one| start(one) < walked);
        let Some(last) = after.checked_sub(1).map(|last| &self.lists[last]) else {
            return walked;
        };
        let nth = walked - start(last) - 1;
        match nth < last.1.end - last.1.start {
            true => last.1.start + nth,
            false => walked - (last.1.end - self.first),
        }
    }
}

/// Every value of a tree, each by its place in a walk from its root: but for
/// numbers that are kept together, which come after all the others.
pub struct Given<'p> {
    nodes: Vec<Node<'p>>,
    kids: Vec<At>,
    together: Together,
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
            together: Together::default(),
            named: RefCell::default(),
            streams: RefCell::default(),
            stands: RefCell::default(),
            waiting: RefCell::default(),
            asked: RefCell::default(),
        };
        all.add(root, DEEPEST)?;
        // The highest places are for what is not there.
        let first = At::try_from(all.nodes.len()).ok()?;
        let last = first.checked_add(all.together.count)?;
        all.together.first = first;
        for (list, places) in &mut all.together.lists {
            *places = places.start + first..places.end + first;
            all.nodes[*list as usize].kids = Kids::Numbers(places.clone());
        }
        (last < At::MAX / 2).then_some(all)
    }

    fn add(&mut self, value: &'p Put, deep: usize) -> Option<At> {
        let deep = deep.checked_sub(1)?;
        let at = At::try_from(self.nodes.len()).ok()?;
        let kids = Kids::Listed(0..0);
        self.nodes.push(Node { value, kids });
        let kids: Option<Vec<At>> = match value {
            Put::List(items) if items.is_numbers() => {
                // They are one level down.
                Some(deep).filter(|deep| *deep > 0 || items.is_empty())?;
                let count = At::try_from(items.len()).ok()?;
                let start = self.together.count;
                let end = start.checked_add(count)?;
                self.together.count = end;
                self.together.lists.push((at, start..end));
                return Some(at);
            }
            Put::List(items) => items.iter().map(|one| self.add(one, deep)).collect(),
            Put::Map(items) => items.iter().map(|(_, one)| self.add(one, deep)).collect(),
            _ => return Some(at),
        };
        let kids = kids?;
        let start = self.kids.len();
        self.kids.extend(kids);
        self.nodes[at as usize].kids = Kids::Listed(start..self.kids.len());
        Some(at)
    }

    /// How many values there are.
    pub fn how_many(&self) -> usize {
        self.alone() + self.together.count as usize
    }

    /// How many there are but for the numbers that are kept together, whose
    /// places come after those of all these.
    pub fn alone(&self) -> usize {
        self.nodes.len()
    }

    /// The value at a place: nothing where none was given.
    pub fn get(&self, at: At) -> Option<&'p Put> {
        let value = match self.nodes.get(at as usize) {
            Some(node) => node.value,
            None => {
                let (list, nth) = self.together.number(at)?;
                match self.nodes[list as usize].value {
                    Put::List(items) => items.get(nth)?,
                    _ => return None,
                }
            }
        };
        Some(value).filter(|value| !matches!(value, Put::Null))
    }

    pub(super) fn together(&self) -> &Together {
        &self.together
    }

    /// The places of values, from [`Together::walked`] of others that are the
    /// same and may be kept in another way.
    pub(super) fn placed(&self, walked: &HashSet<At>) -> HashSet<At> {
        walked.iter().map(|at| self.together.placed(*at)).collect()
    }

    /// The places of the values that one holds.
    pub fn held(&self, at: At) -> Places<'_> {
        match self.nodes.get(at as usize).map(|node| &node.kids) {
            None => Places::Listed(&[]),
            Some(Kids::Listed(all)) => Places::Listed(&self.kids[all.clone()]),
            Some(Kids::Numbers(all)) => Places::Numbers(all.clone()),
        }
    }

    /// The places of those that a structure or a list holds that are not
    /// numbers kept together.
    fn listed(&self, at: At) -> &[At] {
        match self.held(at) {
            Places::Listed(all) => all,
            Places::Numbers(_) => &[],
        }
    }

    /// The places that lead to a value, each among those that the one before
    /// holds.
    pub fn steps(&self, at: At) -> Vec<usize> {
        let number = self.together.number(at);
        let (at, last) = number.map_or((at, None), |(list, nth)| (list, Some(nth)));
        let (mut steps, mut here) = (Vec::new(), FIRST);
        while here != at {
            // A value comes before those that it holds, and they before the
            // next one.
            let held = self.listed(here);
            let step = held.partition_point(|kid| *kid <= at);
            let Some(step) = step.checked_sub(1) else {
                break;
            };
            steps.push(step);
            here = held[step];
        }
        steps.extend(last);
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
            here = self.held(here).get(step).expect("a step to one of them");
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
            next.extend(inside.filter_map(|(step, left)| Some((held.get(*step)?, left))));
        }
        all
    }

    /// What a structure is given under a name.
    pub fn under(&self, at: At, name: &str) -> Option<At> {
        let Some(Put::Map(items)) = self.get(at) else {
            return None;
        };
        let place = items.iter().position(|(one, _)| one == name)?;
        self.held(at)
            .get(place)
            .filter(|at| self.get(*at).is_some())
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
        self.held(array).get(index)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contents::Column;
    use crate::prim::Prim;
    use crate::write::List;
    use trame_testing::drawn::{Choices, drawn};
    use trame_testing::tag;

    /// Values that hold others, and the same with each list of numbers given
    /// one by one.
    fn both(c: &mut Choices, deep: usize) -> [Put; 2] {
        let of = |all: Vec<[Put; 2]>| {
            let (some, others): (Vec<_>, Vec<_>) = all.into_iter().map(Into::into).unzip();
            [some, others]
        };
        match c.below(if deep == 0 { 2 } else { 4 }) {
            0 => [Put::Int(1), Put::Int(1)],
            1 => {
                let bytes = c.bytes(3);
                let list = List::of_numbers(Column::new(Prim::U8, &bytes));
                let alone = list.iter().cloned().collect();
                [Put::List(list), Put::List(alone)]
            }
            many => {
                let all = (0..c.below(4)).map(|_| both(c, deep - 1)).collect();
                of(all).map(|all| match many {
                    2 => Put::List(all.into()),
                    _ => {
                        let named = all.into_iter().enumerate();
                        Put::Map(named.map(|(nth, one)| (format!("f{nth}"), one)).collect())
                    }
                })
            }
        }
    }

    /// Wherever the numbers that are kept together are, each value is found
    /// at its place, and told in the same words.
    #[tag(drawn)]
    #[test]
    fn a_value_has_one_place_however_its_list_is_kept() {
        drawn(300, 40, |c| {
            let [together, alone] = both(c, 3);
            let what = format!("{alone:?}");
            let (one, two) = (Given::new(&together).unwrap(), Given::new(&alone).unwrap());
            assert_eq!(one.how_many(), two.how_many(), "{what}");
            let mut walked: Vec<At> = Vec::new();
            for at in 0..one.how_many() as At {
                let there = one.together.walked(at);
                walked.push(there);
                assert_eq!(one.together.placed(there), at, "{what}: {at}");
                assert_eq!(one.get(at), two.get(there), "{what}: {at}");
                assert_eq!(one.path(at), two.path(there), "{what}: {at}");
                assert_eq!(one.steps(at), two.steps(there), "{what}: {at}");
                let held: Vec<At> = one
                    .held(at)
                    .iter()
                    .map(|at| one.together.walked(at))
                    .collect();
                assert_eq!(
                    held,
                    two.held(there).iter().collect::<Vec<_>>(),
                    "{what}: {at}"
                );
                assert!(
                    one.held(at).iter().all(|kid| one.held(at).has(kid)),
                    "{what}: {at}"
                );
            }
            walked.sort_unstable();
            assert!(walked.iter().copied().eq(0..two.how_many() as At), "{what}");
        });
    }
}
