//! Where the values of a column are and are not, as it is written.
//!
//! The format says it by levels: for each value, null and empty list, how
//! many of what may be missing or repeated is there. Here they stand by depth:
//! those of the rows, then those of the elements of the lists that hold one
//! another. Columns that are in one group have to say the same of it, which
//! is settled here too.

use std::borrow::Cow;
use std::ops::Range;

use super::encode::start;
use super::field::Group;
use super::schema::Leaf;
use super::thrift::bad;
use super::values::Values;
use super::{Column, Error};

/// Set in the level of what is missing when nothing says which of the groups
/// that hold it is there: the level is then the least that it may be.
const UNSURE: u8 = 0x80;

/// The places of one depth: the rows, or the elements of the lists that are
/// just above.
#[derive(Clone, Debug, PartialEq)]
pub struct Depth {
    /// The levels of what is missing start here.
    pub least: u8,
    /// The level of what is there.
    pub all: u8,
    pub levels: Vec<u8>,
    /// Where the elements of each list end. Nothing for the values, which
    /// are the last depth.
    pub ends: Vec<usize>,
}

/// Where the values of a column are.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape(pub Vec<Depth>);

/// The levels of a column, in the order that they are written.
pub struct Levels<'a> {
    /// Nothing for a column that is in no list.
    pub repeats: Vec<u8>,
    /// Nothing for a column that is there in every row.
    pub defined: Cow<'a, [u8]>,
    /// Where each row starts among them: nothing for a column that is in no
    /// list, where each row has one.
    pub rows: Vec<usize>,
}

/// How many places have this level.
pub fn count(levels: &[u8], level: u8) -> usize {
    levels.iter().map(|one| usize::from(*one == level)).sum()
}

impl Shape {
    /// That of a column of no row.
    pub fn none(leaf: &Leaf) -> Shape {
        let depth = |(least, all): (u32, u32)| Depth {
            least: least as u8,
            all: all as u8,
            levels: Vec::new(),
            ends: Vec::new(),
        };
        Shape(leaf.depths().map(depth).collect())
    }

    /// That of a column that has been read, or that somebody made: it is
    /// checked, and so are the values.
    pub fn of(leaf: &Leaf, column: &Column, rows: usize) -> Result<Shape, Error> {
        let mut shape = Shape::none(leaf);
        let differ = |what: String, wanted: String| {
            Err(bad(format!("{what}, and the schema says {wanted}")))
        };
        let (values, wanted) = (column.values.name(), leaf.none()?);
        if values != wanted.name() {
            return differ(format!("values of {values}"), wanted.name().into());
        }
        let (lists, wanted) = (column.lists.len(), leaf.lists.len());
        if lists != wanted {
            return differ(format!("it is in {lists} lists"), format!("{wanted}"));
        }
        let (levels, wanted) = (column.reached.len(), shape.0.len());
        if levels != 0 && levels != wanted {
            return differ(format!("levels at {levels} depths"), format!("{wanted}"));
        }
        let mut places = rows;
        for (at, depth) in shape.0.iter_mut().enumerate() {
            let list = column.lists.get(at);
            let present = match list {
                Some(list) => Some(&list.present),
                None => column.present.as_ref(),
            };
            let mut there = vec![present.map_or(column.values.len(), Vec::len)];
            there.extend(list.map(|list| list.ends.len()));
            if let Some(there) = there.into_iter().find(|there| *there != places) {
                let what = if at == 0 { "rows" } else { "elements" };
                return Err(bad(format!("{there} {what}, where there are {places}")));
            }
            let reached = column.reached.get(at).filter(|levels| !levels.is_empty());
            depth.levels = depth.said(present, reached, places)?;
            if let Some(list) = list {
                let mut before = 0;
                for (at, (level, end)) in depth.levels.iter().zip(&list.ends).enumerate() {
                    let why = match *level == depth.all {
                        true if *end < before => "ends before it starts",
                        false if *end != before => "is not there, and has elements",
                        _ => {
                            before = *end;
                            continue;
                        }
                    };
                    let ends = format!("from {before} to {end}");
                    return Err(bad(format!("list {at}, {ends}, {why}")));
                }
                places = before;
                depth.ends.clone_from(&list.ends);
            }
        }
        let (values, there) = (column.values.len(), shape.there());
        if values != there {
            return Err(bad(format!(
                "{values} values, and it says that {there} are there"
            )));
        }
        fits(&column.values, leaf)?;
        Ok(shape)
    }

    pub fn rows(&self) -> usize {
        self.0[0].levels.len()
    }

    pub fn last(&self) -> &Depth {
        self.0.last().expect("that of the values")
    }

    /// How many values are there.
    fn there(&self) -> usize {
        count(&self.last().levels, self.last().all)
    }

    /// The levels as they are written.
    pub fn levels(&self) -> Levels<'_> {
        if self.0.len() == 1 {
            let last = self.last();
            return Levels {
                repeats: Vec::new(),
                defined: Cow::Borrowed(if last.all > 0 { &last.levels } else { &[] }),
                rows: Vec::new(),
            };
        }
        let (mut repeats, mut defined) = (Vec::new(), Vec::new());
        let mut rows = Vec::with_capacity(self.rows());
        for row in 0..self.rows() {
            rows.push(defined.len());
            self.walk(0, row..row + 1, 0, (&mut repeats, &mut defined));
        }
        Levels {
            repeats,
            defined: Cow::Owned(defined),
            rows,
        }
    }

    /// Adds the levels of these places, the first of which starts an element
    /// where `repeat` lists go on. No deeper than the lists of a schema.
    fn walk(
        &self,
        at: usize,
        places: Range<usize>,
        mut repeat: u8,
        (repeats, defined): (&mut Vec<u8>, &mut Vec<u8>),
    ) {
        let depth = &self.0[at];
        for place in places {
            let level = depth.levels[place];
            let elements = match at + 1 < self.0.len() && level == depth.all {
                true => start(&depth.ends, place)..depth.ends[place],
                false => 0..0,
            };
            match elements.is_empty() {
                true => {
                    repeats.push(repeat);
                    defined.push(level);
                }
                false => self.walk(at + 1, elements, repeat, (repeats, defined)),
            }
            repeat = at as u8;
        }
    }
}

impl Depth {
    /// The levels of these places, from which of them are there and from
    /// the levels that somebody knows.
    fn said(
        &self,
        present: Option<&Vec<bool>>,
        reached: Option<&Vec<u8>>,
        places: usize,
    ) -> Result<Vec<u8>, Error> {
        let Some(present) = present else {
            return Ok(vec![self.all; places]);
        };
        if let Some(at) = present
            .iter()
            .position(|there| !there && self.all == self.least)
        {
            let why = "nothing is there, and the schema says that something is";
            return Err(bad(format!("place {at}: {why}")));
        }
        let missing = self.missing();
        let Some(reached) = reached else {
            let level = |there: &bool| if *there { self.all } else { missing };
            return Ok(present.iter().map(level).collect());
        };
        if reached.len() != places {
            let levels = reached.len();
            return Err(bad(format!("{levels} levels, where there are {places}")));
        }
        let differs = |(there, level): (&bool, &u8)| {
            *there != (*level == self.all) || !(self.least..=self.all).contains(level)
        };
        match present.iter().zip(reached).position(differs) {
            None => Ok(reached.clone()),
            Some(at) => {
                let (level, all) = (reached[at], self.all);
                let there = if present[at] { "there" } else { "missing" };
                Err(bad(format!(
                    "place {at} is {there}, and its level is {level} of {all}"
                )))
            }
        }
    }

    /// The level of what is missing when nothing says more of it.
    pub fn missing(&self) -> u8 {
        match self.all - self.least {
            1 => self.least,
            _ => self.least | UNSURE,
        }
    }
}

/// Whether these values are ones that the column can have.
fn fits(values: &Values, leaf: &Leaf) -> Result<(), Error> {
    let (ends, all, text) = match values {
        Values::Bytes { ends, all } => (ends, all.len(), None),
        Values::Text { ends, all } => (ends, all.len(), Some(all)),
        _ => return Ok(()),
    };
    let width = leaf.width()?;
    let mut before = 0;
    for (at, end) in ends.iter().enumerate() {
        let length = end.checked_sub(before).filter(|_| *end <= all);
        let Some(length) = length else {
            let place = format!("from {before} to {end} of {all} bytes");
            return Err(bad(format!("value {at} is {place}")));
        };
        if let Some(width) = width.filter(|width| *width != length) {
            let why = format!("has {length} bytes, and the schema says {width}");
            return Err(bad(format!("value {at} {why}")));
        }
        if text.is_some_and(|text| !text.is_char_boundary(*end)) {
            return Err(bad(format!("value {at} ends within a character")));
        }
        before = *end;
    }
    match before == all {
        true => Ok(()),
        false => {
            let count = all - before;
            Err(bad(format!("{count} bytes that are in no value")))
        }
    }
}

/// Makes the columns of a row group say the same of the groups that hold
/// them: a group that may be missing is so where nothing in it is there and
/// nothing says that it is, which is told. `columns` has every column of a
/// group, or none. Two that say different things of it are an error, unless
/// `yields`: the levels are then those of a file, and yield to other values.
pub fn settle(
    groups: &[Group],
    leaves: &[Leaf],
    columns: &mut [Option<&mut Shape>],
    yields: bool,
    tell: &mut dyn FnMut(String),
) -> Result<(), Error> {
    for group in groups {
        let within = &mut columns[group.leaves.clone()];
        let mut within: Vec<(&str, &mut Depth)> = (within.iter_mut())
            .zip(&leaves[group.leaves.clone()])
            .filter_map(|(shape, leaf)| {
                let depth = shape.as_mut()?.0.get_mut(group.depth)?;
                Some((&leaf.name[..], depth))
            })
            .collect();
        let Some(((name, first), others)) = within.split_first_mut() else {
            continue;
        };
        let differ = |other: &str, one: usize, of_other: usize, what: String| {
            let of = &group.name;
            Err(bad(format!(
                "{name} and {other} are both in {of}, and have {one} and {of_other} {what}"
            )))
        };
        for (other, depth) in others.iter() {
            let counts = (first.levels.len(), depth.levels.len());
            if counts.0 != counts.1 {
                return differ(other, counts.0, counts.1, "places".into());
            }
            let mut ends = first.ends.iter().zip(&depth.ends).enumerate();
            let differs = ends.find(|(_, (one, other))| group.repeated && one != other);
            if let Some((at, (one, of_other))) = differs {
                let before = start(&first.ends, at);
                let (one, of_other) = (one - before, of_other - before);
                return differ(other, one, of_other, format!("elements in list {at}"));
            }
        }
        let sure = |depth: &Depth| depth.levels.iter().all(|level| level & UNSURE == 0);
        if group.repeated || (others.is_empty() && sure(first)) {
            continue;
        }
        let unsaid = settle_one(group, &mut within, yields)?;
        if unsaid > 0 {
            let of = &group.name;
            tell(format!(
                "{of}: nothing says whether it is there in {unsaid} places where nothing in it \
                 is: it is null"
            ));
        }
    }
    let depths = columns.iter_mut().flatten().flat_map(|shape| &mut shape.0);
    for level in depths.flat_map(|depth| &mut depth.levels) {
        *level &= !UNSURE;
    }
    Ok(())
}

/// The same for one group that may be missing. Gives in how many places
/// nothing says whether it is.
fn settle_one(
    group: &Group,
    within: &mut [(&str, &mut Depth)],
    yields: bool,
) -> Result<usize, Error> {
    let (level_of, mut unsaid) = (group.level, 0);
    for place in 0..within[0].1.levels.len() {
        // A column that has something there, one that has nothing though the
        // group cannot be without it, and those that say of the group that
        // it is there, or that it is not.
        let (mut there, mut without, mut said) = (None, None, [None; 2]);
        for (name, depth) in within.iter() {
            let level = depth.levels[place];
            if level == depth.all {
                there = Some(*name);
            } else if depth.all == level_of {
                without = Some(*name);
            } else if level & UNSURE == 0 {
                said[usize::from(level < level_of)] = Some(*name);
            }
        }
        let differ = |yes: &str, no: &str| {
            let (of, places) = (&group.name, ["row", "element"]);
            let of_what = places[usize::from(group.depth > 0)];
            Err(bad(format!(
                "{of} is there in {of_what} {place} by {yes}, and is not by {no}"
            )))
        };
        let [is, is_not] = said;
        let (by_value, by_level) = (there.zip(without), is.zip(is_not));
        let mixed = there.zip(is_not).or(is.zip(without));
        if let Some((yes, no)) = by_value.or(by_level).or(mixed.filter(|_| !yields)) {
            return differ(yes, no);
        }
        // Values come before levels, which yield to them.
        let present = match (there, without) {
            (Some(_), _) => true,
            (None, Some(_)) => false,
            (None, None) => is.is_some(),
        };
        unsaid += usize::from(there.or(without).or(is).or(is_not).is_none());
        for (_, depth) in within.iter_mut() {
            let level = &mut depth.levels[place];
            let (unsure, reached) = (*level & UNSURE, *level & !UNSURE);
            if reached != depth.all {
                *level = match present {
                    true => unsure | reached.max(level_of),
                    // Nothing further down is there.
                    false => reached.min(level_of - 1),
                };
            }
        }
    }
    Ok(unsaid)
}
