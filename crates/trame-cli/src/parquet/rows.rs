//! Rows of columns, one after the other: those of a file, kept or changed,
//! and others among them.

use std::ops::Range;

use super::encode::start;
use super::meaning;
use super::schema::Leaf;
use super::shape::{Depth, Shape, count};
use super::values::{Value, Values};
use super::{Column, Error};

/// A value of its own, or a list of them: what a row has in one column.
#[derive(Clone, Debug, PartialEq)]
pub enum Cell {
    Null,
    Boolean(bool),
    Int32(i32),
    Int64(i64),
    Int96([u8; 12]),
    Float(f32),
    Double(f64),
    Bytes(Vec<u8>),
    Text(String),
    /// For a column in lists: a list for each of those that hold one another.
    List(Vec<Cell>),
}

impl Cell {
    /// What it is, as [`Values::name`] says it.
    pub fn name(&self) -> &'static str {
        match self {
            Cell::Null => "null",
            Cell::Boolean(_) => "BOOLEAN",
            Cell::Int32(_) => "INT32",
            Cell::Int64(_) => "INT64",
            Cell::Int96(_) => "INT96",
            Cell::Float(_) => "FLOAT",
            Cell::Double(_) => "DOUBLE",
            Cell::Bytes(_) => "bytes",
            Cell::Text(_) => "text",
            Cell::List(_) => "a list",
        }
    }
}

impl From<Value<'_>> for Cell {
    fn from(value: Value) -> Cell {
        match value {
            Value::Null => Cell::Null,
            Value::Boolean(value) => Cell::Boolean(value),
            Value::Int32(value) => Cell::Int32(value),
            Value::Int64(value) => Cell::Int64(value),
            Value::Int96(value) => Cell::Int96(*value),
            Value::Float(value) => Cell::Float(value),
            Value::Double(value) => Cell::Double(value),
            Value::Bytes(value) => Cell::Bytes(value.to_vec()),
            Value::Text(value) => Cell::Text(value.into()),
        }
    }
}

/// What stands in one place, a row or an element of a list.
#[derive(Clone, Debug)]
pub enum Place {
    /// Nothing, and its level.
    Missing(u8),
    There(Cell),
    List(Vec<Place>),
}

/// A column that is being made: where its values are, and those.
#[derive(Clone, Debug)]
pub struct Held {
    pub shape: Shape,
    pub values: Values,
}

impl Held {
    /// A column of no row.
    pub fn none(leaf: &Leaf) -> Result<Held, Error> {
        Ok(Held {
            shape: Shape::none(leaf),
            values: leaf.none()?,
        })
    }

    /// The same column as the reader gives it, but for the levels of what is
    /// missing.
    pub fn column(self, index: usize, name: &str) -> Column {
        let present = |depth: &Depth| depth.levels.iter().map(|one| *one == depth.all).collect();
        let (values, lists) = self.shape.0.split_last().expect("that of the values");
        let present_of = (values.all > values.least).then(|| present(values));
        let mut column = Column::new(index, name, present_of, self.values);
        let lists = lists.iter().map(|depth| super::List {
            present: present(depth),
            ends: depth.ends.clone(),
        });
        column.lists = lists.collect();
        column
    }

    /// Adds what stands in one row of its own.
    pub fn push(&mut self, place: Place) {
        self.push_at(0, place);
    }

    fn push_at(&mut self, at: usize, place: Place) {
        let is_list = at + 1 < self.shape.0.len();
        let all = self.shape.0[at].all;
        self.shape.0[at].levels.push(match place {
            Place::Missing(level) => level,
            _ => all,
        });
        match place {
            Place::Missing(_) => {}
            Place::There(cell) => self.values.push(cell),
            Place::List(places) => {
                for place in places {
                    self.push_at(at + 1, place);
                }
            }
        }
        if is_list {
            let end = self.shape.0[at + 1].levels.len();
            self.shape.0[at].ends.push(end);
        }
    }

    /// What holds the values of a cell in a row of this column, or in an
    /// element of its lists, `at` of them down. Or why it cannot be there,
    /// after the place in the cell that it is about.
    pub fn place(&self, leaf: &Leaf, at: usize, cell: Cell) -> Result<Place, String> {
        let depth = &self.shape.0[at];
        let is_list = at + 1 < self.shape.0.len();
        let cell = match (cell, is_list) {
            (Cell::Null, _) if depth.all == depth.least => {
                return Err(": null is given, and the schema says that something is there".into());
            }
            (Cell::Null, _) => return Ok(Place::Missing(depth.missing())),
            (Cell::List(cells), true) => {
                let cells = cells.into_iter().enumerate().map(|(nth, cell)| {
                    let place = self.place(leaf, at + 1, cell);
                    place.map_err(|why| format!("[{nth}]{why}"))
                });
                return Ok(Place::List(cells.collect::<Result<_, String>>()?));
            }
            (cell, _) => cell,
        };
        if is_list || !self.values.takes(&cell) {
            let wanted = if is_list {
                "a list"
            } else {
                self.values.name()
            };
            let given = cell.name();
            return Err(format!(": {given} is given, and the schema says {wanted}"));
        }
        let width = leaf.width().map_err(|error| format!(": {error}"))?;
        if let (Some(width), Cell::Bytes(bytes)) = (width, &cell)
            && bytes.len() != width
        {
            let given = bytes.len();
            return Err(format!(
                ": {given} bytes are given, and the schema says {width}"
            ));
        }
        if leaf.said.limit.is_some() {
            // It is looked at as a column of its own.
            let mut one = leaf.none().map_err(|error| format!(": {error}"))?;
            one.push(cell.clone());
            if let Some((_, why)) = meaning::refused(leaf, &one) {
                return Err(format!(": {why}"));
            }
        }
        Ok(Place::There(cell))
    }

    /// Puts a cell in a place of a row, which `at` leads to through the lists
    /// that hold one another. Or why it cannot be, after that place.
    pub fn put(&self, leaf: &Leaf, row: &mut Place, at: &[usize], to: Cell) -> Result<(), String> {
        let (mut place, mut path) = (row, String::new());
        for (depth, nth) in at.iter().enumerate() {
            let is_list = depth + 1 < self.shape.0.len();
            let is_null = matches!(place, Place::Missing(_));
            let Place::List(places) = place else {
                let why = match (is_list, is_null) {
                    (true, true) => "it is null, and has no element",
                    _ => "it is no list",
                };
                return Err(format!("{path}: {why}"));
            };
            path += &format!("[{nth}]");
            let count = places.len();
            let element = places.get_mut(*nth);
            place = element.ok_or_else(|| format!("{path}: the list has {count} elements"))?;
        }
        let to = self.place(leaf, at.len(), to);
        *place = to.map_err(|why| path + &why)?;
        Ok(())
    }
}

/// Goes through the rows of a column, from the first to the last.
pub struct Rows<'a> {
    of: &'a Held,
    /// How many places of the values were passed, and how many of those that
    /// are there.
    passed: usize,
    there: usize,
}

impl<'a> Rows<'a> {
    pub fn of(of: &'a Held) -> Rows<'a> {
        Rows {
            of,
            passed: 0,
            there: 0,
        }
    }

    /// The values that are there in these places, none of which was passed.
    fn values(&mut self, places: &Range<usize>) -> Range<usize> {
        let last = self.of.shape.last();
        let from = self.there + count(&last.levels[self.passed..places.start], last.all);
        self.there = from + count(&last.levels[places.clone()], last.all);
        self.passed = places.end;
        from..self.there
    }

    /// Adds these rows to another column of the same schema.
    pub fn copy(&mut self, mut places: Range<usize>, to: &mut Held) {
        let lists = self.of.shape.0.len() - 1;
        for (at, from) in self.of.shape.0.iter().enumerate() {
            let to = &mut to.shape.0[at];
            to.levels.extend_from_slice(&from.levels[places.clone()]);
            if at < lists {
                let within = start(&from.ends, places.start)..start(&from.ends, places.end);
                let held = to.ends.last().copied().unwrap_or(0);
                let ends = from.ends[places].iter();
                to.ends.extend(ends.map(|end| end - within.start + held));
                places = within;
            }
        }
        let values = self.values(&places);
        to.values.copy(&self.of.values, values);
    }

    /// What a row holds.
    pub fn row(&mut self, row: usize) -> Place {
        self.within(0, row)
    }

    fn within(&mut self, at: usize, place: usize) -> Place {
        let depth = &self.of.shape.0[at];
        let level = depth.levels[place];
        let is_list = at + 1 < self.of.shape.0.len();
        if is_list && level == depth.all {
            let places = start(&depth.ends, place)..depth.ends[place];
            return Place::List(places.map(|place| self.within(at + 1, place)).collect());
        }
        if !is_list {
            let values = self.values(&(place..place + 1));
            if let Some(value) = values.clone().next().and_then(|at| self.of.values.get(at)) {
                return Place::There(value.into());
            }
        }
        Place::Missing(level)
    }
}

impl Values {
    /// Whether a value is of this type.
    pub fn takes(&self, cell: &Cell) -> bool {
        matches!(
            (self, cell),
            (Values::Boolean(_), Cell::Boolean(_))
                | (Values::Int32(_), Cell::Int32(_))
                | (Values::Int64(_), Cell::Int64(_))
                | (Values::Int96(_), Cell::Int96(_))
                | (Values::Float(_), Cell::Float(_))
                | (Values::Double(_), Cell::Double(_))
                | (Values::Bytes { .. }, Cell::Bytes(_))
                | (Values::Text { .. }, Cell::Text(_))
        )
    }

    /// Adds a value of this type: any other is left out ([`Values::takes`]).
    pub fn push(&mut self, cell: Cell) {
        match (self, cell) {
            (Values::Boolean(all), Cell::Boolean(one)) => all.push(one),
            (Values::Int32(all), Cell::Int32(one)) => all.push(one),
            (Values::Int64(all), Cell::Int64(one)) => all.push(one),
            (Values::Int96(all), Cell::Int96(one)) => all.push(one),
            (Values::Float(all), Cell::Float(one)) => all.push(one),
            (Values::Double(all), Cell::Double(one)) => all.push(one),
            (Values::Bytes { ends, all }, Cell::Bytes(one)) => {
                all.extend(one);
                ends.push(all.len());
            }
            (Values::Text { ends, all }, Cell::Text(one)) => {
                all.push_str(&one);
                ends.push(all.len());
            }
            _ => {}
        }
    }
}
