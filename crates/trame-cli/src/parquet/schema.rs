//! The columns of a file, from its schema.

use crate::Item;

use super::Error;
use super::thrift::{Fields, bad, list, text};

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
}

impl Leaf {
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
                let converted = matches!(element.number(6)?, Some(0 | 4 | 19));
                let logical = match element.get(10) {
                    Some(union) => Fields::of(union)?.first(),
                    None => None,
                };
                leaves.push(Leaf {
                    name,
                    physical,
                    width: element.number(2)?.unwrap_or(0),
                    defined,
                    lists,
                    text: physical == 6 && (converted || matches!(logical, Some(1 | 4 | 12))),
                });
            }
        }
    }
    if elements.next().is_some() {
        return Err(wrong());
    }
    Ok(leaves)
}
