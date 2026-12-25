//! The columns of a file, from its schema.

use crate::Item;

use super::Error;
use super::thrift::{Fields, bad, list, text};
use super::values::Values;

/// The most groups that hold one another.
const MOST_DEPTH: usize = 64;

/// A column: a leaf of the schema.
pub struct Leaf {
    /// The names that lead to it, joined by dots.
    pub name: String,
    pub physical: i64,
    /// The length of a `FIXED_LEN_BYTE_ARRAY`.
    pub width: i64,
    /// The level of a value that is there.
    pub defined: u32,
    /// The lists that hold it, the outermost first: for each, the level of
    /// an element that is there.
    pub lists: Vec<u32>,
    pub text: bool,
    pub said: Annotation,
}

/// What the schema says that the values of a column mean.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Annotation {
    /// The number of the LogicalType, and whether it has a sign when it is
    /// that of whole numbers.
    pub logical: Option<(i64, bool)>,
    /// The ConvertedType, which the other took the place of.
    pub converted: Option<i64>,
    pub limit: Option<Limit>,
}

/// What values a column can have, among those of its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    /// Whole numbers from the first one to the second.
    Between(i64, i64),
    /// Whole numbers of so many digits at most.
    Digits(u32),
    /// Nothing but nulls.
    Nothing,
}

impl Annotation {
    /// That of a column, from its element of the schema. What says nothing
    /// that is known is passed over: the values are read all the same.
    fn of(element: &Fields) -> Result<Annotation, Error> {
        let union = match element.get(10) {
            Some(union) => Some(Fields::of(union)?),
            None => None,
        };
        let logical = union.as_ref().and_then(Fields::first);
        let says = union.as_ref().zip(logical);
        let says = says.and_then(|(union, number)| union.structure(number).ok());
        let signed = says.as_ref().and_then(|says| says.flag(2)) == Some(true);
        let int = |id| says.as_ref().and_then(|says| says.number(id).ok()?);
        let converted = element.number(6)?;
        let whole = |bits: i64, signed: bool| match (bits, signed) {
            (8 | 16, false) => Some(Limit::Between(0, (1 << bits) - 1)),
            (8 | 16, true) => Some(Limit::Between(-1 << (bits - 1), (1 << (bits - 1)) - 1)),
            _ => None,
        };
        let digits = |count: Option<i64>| u32::try_from(count?).ok().map(Limit::Digits);
        // The parts of a day: thousands of a second, or thousands of these.
        let day = |unit: u32| Some(Limit::Between(0, 86_400_000 * 1000i64.pow(unit) - 1));
        let limit = match (logical, converted) {
            (Some(5), _) => digits(int(2)),
            (Some(7), _) => {
                let unit = says
                    .as_ref()
                    .and_then(|says| says.structure(2).ok()?.first());
                match unit {
                    Some(unit @ 1..=3) => day(unit as u32 - 1),
                    _ => None,
                }
            }
            (Some(10), _) => {
                // On one byte, which is no number like the others.
                let bits = says.as_ref().and_then(|says| says.get(1)?.as_int());
                bits.and_then(|bits| whole(i64::try_from(bits).ok()?, signed))
            }
            (Some(11), _) => Some(Limit::Nothing),
            (None, Some(5)) => digits(element.number(8)?),
            (None, Some(unit @ (7 | 8))) => day(unit as u32 - 7),
            (None, Some(bits @ 11..=14)) => whole(8 << (bits - 11), false),
            (None, Some(bits @ 15..=18)) => whole(8 << (bits - 15), true),
            _ => None,
        };
        Ok(Annotation {
            logical: logical.map(|number| (number, number == 10 && signed)),
            converted,
            limit,
        })
    }
}

impl Leaf {
    /// The levels of what is missing and of what is there, for each list that
    /// holds the values, then for the values: from the first one up to the
    /// second, which is that of what is there.
    pub fn depths(&self) -> impl Iterator<Item = (u32, u32)> {
        let from = [0].into_iter().chain(self.lists.iter().copied());
        // A list that is there has this level when it is empty.
        let to = self.lists.iter().map(|start| start - 1);
        from.zip(to.chain([self.defined]))
    }

    /// No value yet, of its type.
    pub fn none(&self) -> Result<Values, Error> {
        let values = Values::none(self.physical)?;
        match self.text {
            true => values.into_text(),
            false => Ok(values),
        }
    }

    /// The length of each value, when the schema gives it.
    pub fn width(&self) -> Result<Option<usize>, Error> {
        if self.physical != 7 {
            return Ok(None);
        }
        let width = usize::try_from(self.width).ok().filter(|width| *width > 0);
        width.map(Some).ok_or_else(|| bad("bytes of no length"))
    }
}

/// The leaves, in their order: that of the chunks of a row group. The schema
/// is a list, where a group says how many of those after it are its own.
pub fn leaves(schema: Item) -> Result<Vec<Leaf>, Error> {
    let wrong = || bad("a schema that is no tree");
    let mut elements = list(schema)?;
    let root = Fields::of(elements.next().ok_or_else(wrong)?)?;
    let mut leaves = Vec::new();
    // For each group that is open: how many are still to come, the path, the
    // level and the lists that hold it.
    let children = root.number(5)?.unwrap_or(0);
    let mut open = vec![(children, String::new(), 0, Vec::new())];
    while let Some(group) = open.last_mut() {
        if group.0 <= 0 {
            open.pop();
            continue;
        }
        group.0 -= 1;
        let (path, defined, mut lists) = (group.1.clone(), group.2, group.3.clone());
        let element = Fields::of(elements.next().ok_or_else(wrong)?)?;
        let name = text(element.need(4)?)?;
        let name = match open.len() {
            1 => name.to_string(),
            _ => format!("{path}.{name}"),
        };
        // 0 required, 1 optional, 2 repeated.
        let repetition = element.number(3)?.unwrap_or(0);
        let defined = defined + u32::from(repetition != 0);
        if repetition == 2 {
            lists.push(defined);
        }
        match element.number(5)?.filter(|children| *children > 0) {
            Some(children) if open.len() < MOST_DEPTH => {
                open.push((children, name, defined, lists));
            }
            Some(_) => return Err(bad("refused: a schema too deep")),
            None => {
                let physical = element.integer(1)?;
                // ConvertedType UTF8, ENUM, JSON, or LogicalType STRING,
                // ENUM, JSON.
                let said = Annotation::of(&element)?;
                let is_text = matches!(said.converted, Some(0 | 4 | 19))
                    || matches!(said.logical, Some((1 | 4 | 12, _)));
                leaves.push(Leaf {
                    name,
                    physical,
                    width: element.number(2)?.unwrap_or(0),
                    defined,
                    lists,
                    text: physical == 6 && is_text,
                    said,
                });
            }
        }
    }
    if elements.next().is_some() {
        return Err(wrong());
    }
    Ok(leaves)
}
