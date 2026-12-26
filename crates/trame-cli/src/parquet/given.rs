//! Changes given as texts, and files made of the lines that `trame parse`
//! prints.

use std::fmt;

use serde::de::{Deserialize, Deserializer, MapAccess, Visitor};
use serde_json::value::RawValue;

use super::change::{Added, Changes, Set, change};
use super::field::Schema;
use super::rows::{Cell, Held};
use super::schema::Leaf;
use super::thrift::bad;
use super::values::Values;
use super::write::{File, Settings, write};
use super::{Error, RowGroup, footer};

/// Changes to a file, as the command is given them.
///
/// The path of a value is `[3].price`: the row, whose number is that of the
/// file as it is, from 0 or from the end when it is below 0, then the name of
/// the column, then `[N]` for its place in each list. Or that of the value in
/// the data that `trame parse` prints:
/// `row_groups[0].columns[2].values[3]`.
pub struct Edits<'f> {
    file: &'f [u8],
    schema: Schema,
    /// How many rows each row group has.
    groups: Vec<usize>,
    changes: Changes,
    told: Vec<String>,
}

/// `[1][-2]`: the numbers.
fn numbers(mut text: &str) -> Option<Vec<i64>> {
    let mut numbers = Vec::new();
    while !text.is_empty() {
        let (number, rest) = text.strip_prefix('[')?.split_once(']')?;
        numbers.push(number.parse().ok()?);
        text = rest;
    }
    Some(numbers)
}

/// The numbers after a name, and what is after them: `values[3][0]`.
fn after<'t>(text: &'t str, name: &str) -> Option<(i64, &'t str)> {
    let rest = text.strip_prefix(name)?;
    let (number, rest) = rest.strip_prefix('[')?.split_once(']')?;
    Some((number.parse().ok()?, rest))
}

/// One of so many things, from the end when it is below 0.
fn one_of(number: i64, count: usize) -> Option<usize> {
    let from_end = |back: u64| count.checked_sub(usize::try_from(back).ok()?);
    let at = match usize::try_from(number) {
        Ok(at) => Some(at),
        Err(_) => from_end(number.unsigned_abs()),
    };
    at.filter(|at| *at < count)
}

/// How a row is named.
const ROW: &str = "a row is given by its number, as [3]";

/// The number of a row, `[3]`: nothing for the place after the last, `[]`.
fn row_of(path: &str) -> Result<Option<i64>, Error> {
    if path == "[]" {
        return Ok(None);
    }
    match numbers(path).as_deref() {
        Some([row]) => Ok(Some(*row)),
        _ => Err(bad(format!("{path}: {ROW}"))),
    }
}

/// The names of an object with what each has, in the order they are there.
struct RowOf<'t>(Vec<(String, &'t RawValue)>);

impl<'t> Deserialize<'t> for RowOf<'t> {
    fn deserialize<D: Deserializer<'t>>(from: D) -> Result<Self, D::Error> {
        struct Names;
        impl<'t> Visitor<'t> for Names {
            type Value = RowOf<'t>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object with the names of the columns")
            }

            fn visit_map<M: MapAccess<'t>>(self, mut map: M) -> Result<RowOf<'t>, M::Error> {
                let mut all = Vec::new();
                while let Some(one) = map.next_entry()? {
                    all.push(one);
                }
                Ok(RowOf(all))
            }
        }
        from.deserialize_map(Names)
    }
}

impl<'f> Edits<'f> {
    /// None yet, for this file.
    pub fn new(file: &'f [u8]) -> Result<Edits<'f>, Error> {
        let rows = |group: &super::tree::Struct| {
            let rows = group.int(3).and_then(|rows| usize::try_from(rows).ok());
            rows.ok_or_else(|| bad("a row group without its number of rows"))
        };
        Ok(Edits {
            file,
            schema: Schema::of(file)?,
            groups: footer(file)?.list(4).map(rows).collect::<Result<_, _>>()?,
            changes: Changes::default(),
            told: Vec::new(),
        })
    }

    /// Gives the value that this path leads to another one.
    ///
    /// It is written as for a parameter of a description: a number, `true` or
    /// `false`, bytes in hexadecimal, and a text as it is. When the path ends
    /// with a colon, it is JSON, as `trame parse` prints it: that gives
    /// nothing (`null`), and lists.
    pub fn set(&mut self, path: &str, to: &str) -> Result<(), Error> {
        let (at, is_json) = match path.strip_suffix(':') {
            Some(path) => (path, true),
            None => (path, false),
        };
        let mut rounded = Rounded::default();
        let of_path = |why: String| bad(format!("{at}{why}"));
        let (row, column, within) = self.place(at).map_err(|why| of_path(format!(": {why}")))?;
        let leaf = &self.schema.leaves[column];
        let lists = leaf.lists.len().saturating_sub(within.len());
        let to = match is_json {
            true => json(leaf, lists, to, &mut rounded),
            false if lists > 0 => Err(format!(": a list is given as {at}:=[]")),
            false if to == "null" && !leaf.text => Err(format!(": null is given as {at}:=null")),
            false => plain(leaf, to, &mut rounded).map_err(|why| format!(": {why}")),
        };
        self.changes.set.push(Set {
            row,
            column,
            at: within,
            to: to.map_err(of_path)?,
        });
        self.told.extend(rounded.told(at));
        Ok(())
    }

    /// The row, the column and the place in its lists that a path leads to.
    fn place(&self, path: &str) -> Result<(usize, usize, Vec<usize>), String> {
        let rows: usize = self.groups.iter().sum();
        let (row, column, within) = match after(path, "") {
            Some((row, rest)) => {
                let at = one_of(row, rows);
                let row = at.ok_or_else(|| format!("no row {row}: the file has {rows}"))?;
                let name = rest.strip_prefix('.').unwrap_or(rest);
                let (column, within) = self.named(name)?;
                (row, column, within)
            }
            None => self.printed(path)?,
        };
        let within = within.into_iter().map(|at| {
            let from_0 = || format!("[{at}]: an element is given by its number, from 0");
            usize::try_from(at).map_err(|_| from_0())
        });
        Ok((row, column, within.collect::<Result<_, String>>()?))
    }

    /// The column that a name and its places in lists lead to.
    fn named(&self, name: &str) -> Result<(usize, Vec<i64>), String> {
        let leads = |(column, leaf): (usize, &Leaf)| {
            let within = numbers(name.strip_prefix(&leaf.name[..])?)?;
            Some((column, within))
        };
        let mut all = self.schema.leaves.iter().enumerate().filter_map(leads);
        match (all.next(), all.next()) {
            (Some(one), None) => Ok(one),
            (Some((one, _)), Some((other, _))) => Err(format!(
                "it leads to the columns {one} and {other}: \
                 row_groups[G].columns[C].values[R] leads to one"
            )),
            _ => {
                let mut said = "no such column: the file has".to_string();
                for (index, name) in self.schema.columns().enumerate() {
                    said += &format!("\n  {index}: {name}");
                }
                Err(said)
            }
        }
    }

    /// Where a value is that this path leads to in what `trame parse` prints.
    fn printed(&self, path: &str) -> Result<(usize, usize, Vec<i64>), String> {
        let found = || {
            let (group, rest) = after(path, "row_groups")?;
            let (column, rest) = after(rest, ".columns")?;
            let (row, rest) = after(rest, ".values")?;
            Some((group, column, row, numbers(rest)?))
        };
        let found = found().ok_or("a path is [ROW].COLUMN, and [N] in each list");
        let (group, column, row, within) = found?;
        let none = |what: &str, at: i64, count: usize| format!("no {what} {at}: there are {count}");
        let (groups, columns) = (self.groups.len(), self.schema.leaves.len());
        let group = one_of(group, groups).ok_or_else(|| none("row group", group, groups))?;
        let column = one_of(column, columns).ok_or_else(|| none("column", column, columns))?;
        let rows = self.groups[group];
        let row = one_of(row, rows).ok_or_else(|| none("row in it", row, rows))?;
        let before: usize = self.groups[..group].iter().sum();
        Ok((before + row, column, within))
    }

    /// Removes a row.
    pub fn remove(&mut self, row: i64) -> Result<(), Error> {
        let rows = self.groups.iter().sum();
        let at = one_of(row, rows);
        let at = at.ok_or_else(|| bad(format!("no row {row}: the file has {rows}")))?;
        self.changes.removed.push(at);
        Ok(())
    }

    /// Removes the row that a path leads to: `[3]`.
    pub fn remove_at(&mut self, path: &str) -> Result<(), Error> {
        match row_of(path)? {
            Some(row) => self.remove(row),
            None => Err(bad(format!("{path}: {ROW}"))),
        }
    }

    /// Adds a row before the one that a path leads to, `[3]`, or after the
    /// last, `[]`. It is a JSON object with the value of each column by its
    /// name, `null` for none: `{"price":12.5,"tags":["a","b"]}`.
    pub fn add_at(&mut self, path: &str, row: &str) -> Result<(), Error> {
        let said = |why: String| bad(format!("{path}: {why}"));
        let count: usize = self.groups.iter().sum();
        let before = match row_of(path)? {
            None => count,
            Some(row) if usize::try_from(row) == Ok(count) => count,
            Some(row) => {
                let at = one_of(row, count);
                at.ok_or_else(|| said(format!("no row {row}: the file has {count}")))?
            }
        };
        let row: RowOf = serde_json::from_str(row).map_err(|error| {
            let error = error.to_string();
            let why = error
                .split(" at line ")
                .next()
                .unwrap_or(&error)
                .to_string();
            said(why)
        })?;
        let mut given: Vec<Option<&RawValue>> = vec![None; self.schema.leaves.len()];
        for (name, value) in row.0 {
            let mut all = self.schema.leaves.iter().zip(&mut given);
            let of = all.by_ref().find(|(leaf, _)| leaf.name == name);
            let Some((_, place)) = of else {
                return Err(said(format!("no such column: {name}")));
            };
            if all.any(|(leaf, _)| leaf.name == name) {
                return Err(said(format!("several columns are named {name}")));
            }
            if place.replace(value).is_some() {
                return Err(said(format!("{name} is given twice")));
            }
        }
        let mut cells = Vec::new();
        let mut told = Vec::new();
        for (leaf, value) in self.schema.leaves.iter().zip(given) {
            let name = &leaf.name;
            let value = value.ok_or_else(|| {
                said(format!(
                    "{name} is not given: null says that it has no value"
                ))
            })?;
            let mut rounded = Rounded::default();
            let cell = json(leaf, leaf.lists.len(), value.get(), &mut rounded);
            cells.push(cell.map_err(|why| said(format!("{name}{why}")))?);
            told.extend(rounded.told(&format!("{path}.{name}")));
        }
        let rows = vec![cells];
        self.changes.added.push(Added { before, rows });
        self.told.extend(told);
        Ok(())
    }

    /// Adds the rows of the lines that `trame parse` prints of files that
    /// have the same columns, before a row of this one, or at its end.
    pub fn add(&mut self, before: Option<i64>, lines: &str) -> Result<(), Error> {
        let count: usize = self.groups.iter().sum();
        let at = match before {
            None => Some(count),
            Some(row) => one_of(row, count),
        };
        let no_row = || {
            bad(format!(
                "no row {}: the file has {count}",
                before.unwrap_or(0)
            ))
        };
        let before = at.ok_or_else(no_row)?;
        let mut rounded = vec![Rounded::default(); self.schema.leaves.len()];
        let mut rows = Vec::new();
        for (_, _, columns) in printed(&self.schema, lines, &mut rounded)? {
            let mut columns: Vec<_> = columns.into_iter().map(Vec::into_iter).collect();
            while let Some(row) = columns.iter_mut().map(Iterator::next).collect() {
                rows.push(row);
            }
        }
        self.changes.added.push(Added { before, rows });
        self.tell(rounded);
        Ok(())
    }

    fn tell(&mut self, rounded: Vec<Rounded>) {
        let all = rounded.into_iter().zip(self.schema.columns());
        self.told
            .extend(all.filter_map(|(rounded, name)| rounded.told(name)));
    }

    /// The file with these changes ([`change`]).
    pub fn write(mut self) -> Result<File, Error> {
        let mut file = change(self.file, &self.changes)?;
        self.told.append(&mut file.told);
        file.told = self.told;
        Ok(file)
    }
}

/// Writes a file of what `trame parse` prints, one line or several for each, with the schema of
/// another file and in the way that this one is written: each row group of
/// the lines is one of it.
pub fn from_lines(like: &[u8], lines: &str) -> Result<File, Error> {
    let schema = Schema::of(like)?;
    let (settings, mut told) = Settings::of(like)?;
    let mut rounded = vec![Rounded::default(); schema.leaves.len()];
    let mut groups = Vec::new();
    for (line, said, columns) in printed(&schema, lines, &mut rounded)? {
        let index = groups.len();
        if said != index {
            told.push(format!(
                "line {line}: its row group {said} is the row group {index}"
            ));
        }
        let columns = schema.leaves.iter().zip(columns).enumerate();
        let columns = columns.map(|(at, (leaf, cells))| {
            let mut held = Held::none(leaf)?;
            for (row, cell) in cells.into_iter().enumerate() {
                let place = held.place(leaf, 0, cell);
                held.push(place.map_err(|why| {
                    let name = &leaf.name;
                    bad(format!("line {line}: row group {said}: {name}[{row}]{why}"))
                })?);
            }
            Ok(held.column(at, &leaf.name))
        });
        let columns = columns.collect::<Result<_, Error>>()?;
        groups.push(RowGroup { index, columns });
    }
    let all = rounded.into_iter().zip(schema.columns());
    told.extend(all.filter_map(|(rounded, name)| rounded.told(name)));
    let mut file = write(&schema, &groups, &settings)?;
    told.append(&mut file.told);
    file.told = told;
    Ok(file)
}

/// Numbers that a type has no room for as they are given: how many, and the
/// first one with what it is.
#[derive(Clone, Default)]
struct Rounded {
    count: usize,
    first: String,
}

impl Rounded {
    fn told(self, at: &str) -> Option<String> {
        let more = match self.count {
            0 => return None,
            1 => String::new(),
            2 => ", and another one is".into(),
            count => format!(", and {} others are", count - 1),
        };
        Some(format!("{at}: {}{more}", self.first))
    }
}

/// The digits of a decimal number without the zeros around them, and where
/// its point is.
fn digits(text: &str) -> Option<(String, i64)> {
    let text = text.strip_prefix(['-', '+']).unwrap_or(text);
    let (number, power) = match text.split_once(['e', 'E']) {
        Some((number, power)) => (number, power.parse().ok()?),
        None => (text, 0i64),
    };
    let (whole, part) = number.split_once('.').unwrap_or((number, ""));
    let digits = [whole, part].concat();
    let least = digits.trim_start_matches('0');
    if least.is_empty() {
        return Some((String::new(), 0));
    }
    let zeros = digits.len() - least.len();
    let point = power.checked_add((whole.len() as i64).checked_sub(zeros as i64)?)?;
    Some((least.trim_end_matches('0').into(), point))
}

/// A number of the type of a column, from its digits.
fn number(leaf: &Leaf, text: &str, rounded: &mut Rounded) -> Result<Cell, String> {
    let whole = match text.strip_prefix("0x") {
        Some(digits) if !digits.starts_with(['+', '-']) => i128::from_str_radix(digits, 16).ok(),
        _ => text.parse::<i128>().ok(),
    };
    let does_not_fit = |name: &str| format!("{text} does not fit in {name}");
    let values = leaf.none().map_err(|error| error.to_string())?;
    let name = values.name();
    let of_float = || {
        // As a whole number, `-0` has no sign.
        let text = match whole {
            Some(whole) if text.starts_with("0x") => whole.to_string(),
            _ => text.to_string(),
        };
        // The names that Rust reads in any case have other letters.
        let is_number = text.chars().all(|c| "+-.0123456789eE".contains(c));
        let is_name = matches!(&text[..], "NaN" | "Infinity" | "-Infinity");
        let is_finite = is_number && !is_name;
        (is_number || is_name).then_some((text, is_finite))
    };
    let mut kept = |given: &str, held: String, is_finite: bool| {
        let sign = |text: &str| text.starts_with('-');
        if is_finite && (digits(given), sign(given)) != (digits(&held), sign(&held)) {
            rounded.count += 1;
            if rounded.count == 1 {
                rounded.first = format!("{given} is rounded to {held}, which {name} has room for");
            }
        }
    };
    let asked = |what: &str| Err(format!("{what} is asked for, and {text} is given"));
    match values {
        Values::Int32(_) => match whole.map(i32::try_from) {
            Some(whole) => whole.map(Cell::Int32).map_err(|_| does_not_fit(name)),
            None => asked("a whole number"),
        },
        Values::Int64(_) => match whole.map(i64::try_from) {
            Some(whole) => whole.map(Cell::Int64).map_err(|_| does_not_fit(name)),
            None => asked("a whole number"),
        },
        Values::Float(_) => match of_float().map(|(of, is)| (of.parse(), of, is)) {
            Some((Ok(value), _, true)) if f32::is_infinite(value) => Err(does_not_fit(name)),
            Some((Ok(value), given, is_finite)) => {
                kept(&given, format!("{value:?}"), is_finite);
                Ok(Cell::Float(value))
            }
            _ => asked("a number"),
        },
        Values::Double(_) => match of_float().map(|(of, is)| (of.parse(), of, is)) {
            Some((Ok(value), _, true)) if f64::is_infinite(value) => Err(does_not_fit(name)),
            Some((Ok(value), given, is_finite)) => {
                kept(&given, format!("{value:?}"), is_finite);
                Ok(Cell::Double(value))
            }
            _ => asked("a number"),
        },
        Values::Boolean(_) => asked("true or false"),
        Values::Text { .. } => asked("a text"),
        Values::Int96(_) | Values::Bytes { .. } => asked("bytes in hexadecimal"),
    }
}

/// Bytes, two digits for each.
fn hexadecimal(leaf: &Leaf, text: &str) -> Result<Cell, String> {
    let mut bytes = Vec::new();
    let hex = trame_codec::Codec::Hex;
    trame_codec::decode(hex, text.as_bytes(), text.len(), &mut bytes)
        .map_err(|_| "bytes are written in hexadecimal")?;
    if leaf.physical != 3 {
        return Ok(Cell::Bytes(bytes));
    }
    let count = bytes.len();
    let twelve = bytes.try_into().map(Cell::Int96);
    twelve.map_err(|_| format!("12 bytes are asked for, and {count} are given"))
}

/// A value from a text that is no JSON.
fn plain(leaf: &Leaf, text: &str, rounded: &mut Rounded) -> Result<Cell, String> {
    match (leaf.physical, text) {
        (0, "true") => Ok(Cell::Boolean(true)),
        (0, "false") => Ok(Cell::Boolean(false)),
        (3 | 6 | 7, _) if !leaf.text => hexadecimal(leaf, text),
        _ if leaf.text => Ok(Cell::Text(text.into())),
        _ => number(leaf, text, rounded),
    }
}

/// A value from JSON, in so many lists: no more than the schema has. Or why
/// there is none, after its place in the lists.
fn json(leaf: &Leaf, lists: usize, text: &str, rounded: &mut Rounded) -> Result<Cell, String> {
    let text = text.trim_matches([' ', '\t', '\n', '\r']);
    if lists == 0 || !text.starts_with('[') {
        return single(leaf, lists, text, rounded).map_err(|why| format!(": {why}"));
    }
    let all: Vec<&RawValue> =
        serde_json::from_str(text).map_err(|error| format!(": not JSON: {error}"))?;
    let cells = all.into_iter().enumerate().map(|(at, one)| {
        let cell = json(leaf, lists - 1, one.get(), rounded);
        cell.map_err(|why| format!("[{at}]{why}"))
    });
    Ok(Cell::List(cells.collect::<Result<_, String>>()?))
}

/// The same for what is no list.
fn single(leaf: &Leaf, lists: usize, text: &str, rounded: &mut Rounded) -> Result<Cell, String> {
    let not = |error: serde_json::Error| format!("not JSON: {error}");
    match text.as_bytes().first() {
        Some(b'"') => {
            let text: String = serde_json::from_str(text).map_err(not)?;
            match (leaf.physical, &text[..]) {
                _ if lists > 0 => Err("a list is asked for, and a text is given".into()),
                _ if leaf.text => Ok(Cell::Text(text)),
                (3 | 6 | 7, _) => hexadecimal(leaf, &text),
                (4 | 5, "NaN" | "Infinity" | "-Infinity") => number(leaf, &text, rounded),
                _ => number(leaf, "a text", rounded),
            }
        }
        _ => {
            // Whatever is left has no string in it, or is refused.
            let one: &RawValue = serde_json::from_str(text).map_err(not)?;
            match one.get() {
                "null" => Ok(Cell::Null),
                _ if lists > 0 => Err(format!("a list is asked for, and {text} is given")),
                "true" if leaf.physical == 0 => Ok(Cell::Boolean(true)),
                "false" if leaf.physical == 0 => Ok(Cell::Boolean(false)),
                text if text.starts_with(['[', '{']) => {
                    Err("a value is asked for, and what holds others is given".into())
                }
                text => number(leaf, text, rounded),
            }
        }
    }
}

/// A line that `trame parse` prints: these names, each there once, and no
/// other.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Line<'t> {
    #[serde(borrow)]
    row_groups: Vec<GroupOfLine<'t>>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct GroupOfLine<'t> {
    index: usize,
    #[serde(borrow)]
    columns: Vec<ColumnOfLine<'t>>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ColumnOfLine<'t> {
    index: usize,
    name: String,
    #[serde(borrow)]
    values: Vec<&'t RawValue>,
}

/// A row group that was printed: the number of its line, its own, and the
/// values of each column.
type Printed = (usize, usize, Vec<Vec<Cell>>);

/// The row groups that these lines have, from the first one on. They have
/// all the columns of the schema, each with as many rows.
fn printed(schema: &Schema, lines: &str, rounded: &mut [Rounded]) -> Result<Vec<Printed>, Error> {
    let mut all = Vec::new();
    // One may take several lines, as what `jq` prints does.
    let mut given = serde_json::Deserializer::from_str(lines).into_iter::<Line>();
    loop {
        let from = &lines[given.byte_offset()..];
        let blank = from.len() - from.trim_start().len();
        let line = 1 + newlines(&lines[..given.byte_offset() + blank]);
        let Some(read) = given.next() else {
            break;
        };
        let read = read.map_err(|error| {
            let said = error.to_string();
            let why = said.split(" at line ").next().unwrap_or(&said);
            let (line, column) = (error.line(), error.column());
            bad(format!("line {line}, column {column}: {why}"))
        })?;
        for group in read.row_groups {
            let index = group.index;
            let columns = columns_of(schema, group.columns, rounded)
                .map_err(|why| bad(format!("line {line}: row group {index}: {why}")))?;
            all.push((line, index, columns));
        }
    }
    Ok(all)
}

fn newlines(text: &str) -> usize {
    text.bytes().filter(|byte| *byte == b'\n').count()
}

fn columns_of(
    schema: &Schema,
    columns: Vec<ColumnOfLine>,
    rounded: &mut [Rounded],
) -> Result<Vec<Vec<Cell>>, String> {
    let (are, wanted) = (columns.len(), schema.leaves.len());
    if are != wanted {
        return Err(format!("{are} columns, and the schema has {wanted}"));
    }
    let mut all: Vec<Vec<Cell>> = Vec::new();
    for ((nth, column), leaf) in columns.into_iter().enumerate().zip(&schema.leaves) {
        let ColumnOfLine {
            index,
            name,
            values,
        } = column;
        if (index, &name) != (nth, &leaf.name) {
            let wanted = &leaf.name;
            return Err(format!(
                "column {index}, {name}, where the schema has {nth}, {wanted}"
            ));
        }
        let cells = values.into_iter().enumerate().map(|(row, value)| {
            let cell = json(leaf, leaf.lists.len(), value.get(), &mut rounded[nth]);
            cell.map_err(|why| format!("{name}[{row}]{why}"))
        });
        let cells = cells.collect::<Result<Vec<Cell>, String>>()?;
        if let Some(first) = all.first().filter(|first| first.len() != cells.len()) {
            let (rows, wanted) = (cells.len(), first.len());
            return Err(format!("{name}: {rows} rows, where there are {wanted}"));
        }
        all.push(cells);
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::super::{Column, Field, List, Logical, Pages, Physical, Selection, extract};
    use super::*;

    fn schema() -> Schema {
        let field = Field::column;
        Schema::new(&[
            field("yes", Physical::Boolean).optional(),
            field("int", Physical::Int32).optional(),
            field("long", Physical::Int64).optional(),
            field("date", Physical::Int96).optional(),
            field("float", Physical::Float).optional(),
            field("double", Physical::Double).optional(),
            field("bytes", Physical::Bytes).optional(),
            field("three", Physical::Fixed(3)).optional(),
            field("text", Physical::Bytes)
                .means(Logical::String)
                .optional(),
            Field::list("l", field("element", Physical::Int32).optional()).optional(),
        ])
        .unwrap()
    }

    /// Two row groups of two rows, of nulls but for the lists.
    fn file() -> Vec<u8> {
        let schema = schema();
        let group = |index| {
            let columns = schema.leaves.iter().enumerate().map(|(at, leaf)| {
                let present = Some(vec![false; 2]);
                let mut one = Column::new(at, &leaf.name, present, leaf.none().unwrap());
                if !leaf.lists.is_empty() {
                    one.lists = vec![List {
                        present: vec![true; 2],
                        ends: vec![0, 2],
                    }];
                }
                one
            });
            let columns = columns.collect();
            RowGroup { index, columns }
        };
        let settings = Settings {
            pages: Pages {
                statistics: false,
                index: false,
                ..Pages::default()
            },
            ..Settings::default()
        };
        write(&schema, &[group(0), group(1)], &settings)
            .unwrap()
            .bytes
    }

    /// The rows of a column, as they are printed.
    fn printed_of(file: &[u8], column: &str) -> String {
        let selection = Selection {
            column: Some(column.into()),
            ..Selection::default()
        };
        let line = super::super::to_json(&extract(file, &selection).unwrap());
        let values = line.split("\"values\":").skip(1);
        let values = values.map(|rest| rest.split("}").next().unwrap());
        values.collect::<Vec<_>>().join(" ")
    }

    /// What a value becomes when it is set, and what is told: or why not.
    fn set(path: &str, to: &str) -> String {
        let file = file();
        let mut edits = Edits::new(&file).unwrap();
        let made = edits.set(path, to).and_then(|()| edits.write());
        let made = match made {
            Ok(made) => made,
            Err(error) => return error.0,
        };
        let column = path.trim_end_matches(':').split_once("].").unwrap().1;
        let column = column.split('[').next().unwrap();
        [vec![printed_of(&made.bytes, column)], made.told]
            .concat()
            .join("; ")
    }

    #[test]
    fn a_text_gives_a_value_of_the_type_of_its_column() {
        const DATE: &str = "000102030405060708090a0b";
        let date = format!("[\"{DATE}\",null] [null,null]");
        let one = |value: &str| format!("[null,{value}] [null,null]");
        let long = "[1].double: 0.12345678901234567890 is rounded to 0.12345678901234568, \
                    which DOUBLE has room for";
        let large = "[1].float: 16777217 is rounded to 16777216.0, which FLOAT has room for";
        for (path, to, made) in [
            ("[1].yes", "true", one("true")),
            ("[-3].yes:", "false", one("false")),
            ("[1].int", "-5", one("-5")),
            ("[1].int", "0x1f", one("31")),
            ("[1].int:", " 7 ", one("7")),
            (
                "[2].long",
                "9007199254740993",
                "[null,null] [9007199254740993,null]".into(),
            ),
            ("[0].date", DATE, date),
            ("[1].float", "0.1", one("0.1")),
            ("[1].float", "16777217", one("16777216") + "; " + large),
            ("[1].double", "0x10", one("16")),
            ("[1].double", "-0", one("-0")),
            ("[1].float:", "-0", one("-0")),
            ("[1].float:", "-0.0", one("-0")),
            ("[1].double:", "-2.50e1", one("-25")),
            ("[1].double:", "\"NaN\"", one("\"NaN\"")),
            ("[1].double", "-Infinity", one("\"-Infinity\"")),
            (
                "[1].double",
                "0.12345678901234567890",
                one("0.12345678901234568") + "; " + long,
            ),
            ("[1].bytes", "", one("\"\"")),
            ("[1].bytes:", "\"beef\"", one("\"beef\"")),
            ("[1].three", "00ff01", one("\"00ff01\"")),
            ("[1].text", "null", one("\"null\"")),
            ("[1].text", "\"a", one("\"\\\"a\"")),
            ("[1].text:", "\"\\u00e9\"", one("\"\u{e9}\"")),
            ("[1].text:", "null", one("null")),
            (
                "[0].l.list.element:",
                "[1,null]",
                "[[1,null],[null,null]] [[],[null,null]]".into(),
            ),
            (
                "[1].l.list.element[1]",
                "3",
                "[[],[null,3]] [[],[null,null]]".into(),
            ),
            (
                "[3].l.list.element:",
                "null",
                "[[],[null,null]] [[],null]".into(),
            ),
        ] {
            assert_eq!(set(path, to), made, "{path}={to}");
        }
    }

    #[test]
    fn a_text_that_gives_no_value_is_refused() {
        for (path, to, why) in [
            (
                "[1].yes",
                "1",
                "[1].yes: true or false is asked for, and 1 is given",
            ),
            (
                "[1].int",
                "2147483648",
                "[1].int: 2147483648 does not fit in INT32",
            ),
            (
                "[1].int",
                "0x+1",
                "[1].int: a whole number is asked for, and 0x+1 is given",
            ),
            (
                "[1].int",
                "",
                "[1].int: a whole number is asked for, and  is given",
            ),
            (
                "[1].int:",
                "1.0",
                "[1].int: a whole number is asked for, and 1.0 is given",
            ),
            (
                "[1].int:",
                "\"1\"",
                "[1].int: a whole number is asked for, and a text is given",
            ),
            ("[1].int", "null", "[1].int: null is given as [1].int:=null"),
            (
                "[1].long",
                "9223372036854775808",
                "[1].long: 9223372036854775808 does not fit in INT64",
            ),
            (
                "[1].double",
                "1e999",
                "[1].double: 1e999 does not fit in DOUBLE",
            ),
            ("[1].float", "1e39", "[1].float: 1e39 does not fit in FLOAT"),
            (
                "[1].double",
                "-nan",
                "[1].double: a number is asked for, and -nan is given",
            ),
            (
                "[1].double",
                "nan",
                "[1].double: a number is asked for, and nan is given",
            ),
            (
                "[1].double:",
                "{}",
                "[1].double: a value is asked for, and what holds others is given",
            ),
            (
                "[1].double:",
                "[1]",
                "[1].double: a value is asked for, and what holds others is given",
            ),
            (
                "[1].double:",
                "1 2",
                "[1].double: not JSON: trailing characters at line 1 column 3",
            ),
            (
                "[1].bytes",
                "0",
                "[1].bytes: bytes are written in hexadecimal",
            ),
            (
                "[1].bytes:",
                "7",
                "[1].bytes: bytes in hexadecimal is asked for, and 7 is given",
            ),
            (
                "[1].date",
                "00",
                "[1].date: 12 bytes are asked for, and 1 are given",
            ),
            (
                "[1].three",
                "00",
                "row group 0: [1].three: 1 bytes are given, and the schema says 3",
            ),
            (
                "[1].text:",
                "7",
                "[1].text: a text is asked for, and 7 is given",
            ),
            (
                "[1].l.list.element",
                "3",
                "[1].l.list.element: a list is given as [1].l.list.element:=[]",
            ),
            (
                "[1].l.list.element:",
                "3",
                "[1].l.list.element: a list is asked for, and 3 is given",
            ),
            (
                "[1].l.list.element:",
                "[1,\"a\"]",
                "[1].l.list.element[1]: a whole number is asked for, and a text is given",
            ),
            (
                "[1].l.list.element[2]",
                "3",
                "row group 0: [1].l.list.element[2]: the list has 2 elements",
            ),
            (
                "[1].l.list.element[-1]",
                "3",
                "[1].l.list.element[-1]: [-1]: an element is given by its number, from 0",
            ),
            ("[4].int", "3", "[4].int: no row 4: the file has 4"),
            ("[-5].int", "3", "[-5].int: no row -5: the file has 4"),
            (
                "int[3]",
                "3",
                "int[3]: a path is [ROW].COLUMN, and [N] in each list",
            ),
        ] {
            assert_eq!(set(path, to), why, "{path}={to}");
        }
        let error = set("[1].l", "3");
        assert!(
            error.starts_with("[1].l: no such column: the file has\n  0: yes\n"),
            "{error}"
        );
        // Lists that hold one another further than the schema says.
        let deep = ["[".repeat(100_000), "]".repeat(100_000)].concat();
        let error = "[1].l.list.element[0]: a value is asked for, and what holds others is given";
        assert_eq!(set("[1].l.list.element:", &deep), error);
    }

    #[test]
    fn a_path_is_that_of_the_data_that_is_printed_too() {
        let of = |path: &str| {
            let place = Edits::new(&file()).unwrap().place(path);
            place.map_err(|why| why.lines().next().unwrap().to_string())
        };
        for (path, row, column, at) in [
            ("row_groups[1].columns[2].values[1]", 3, 2, &[][..]),
            ("row_groups[-1].columns[-1].values[-2][0]", 2, 9, &[0]),
            ("[3].l.list.element[1]", 3, 9, &[1]),
        ] {
            assert_eq!(of(path), Ok((row, column, at.to_vec())), "{path}");
        }
        for (path, why) in [
            (
                "row_groups[2].columns[0].values[0]",
                "no row group 2: there are 2",
            ),
            (
                "row_groups[0].columns[10].values[0]",
                "no column 10: there are 10",
            ),
            (
                "row_groups[0].columns[0].values[2]",
                "no row in it 2: there are 2",
            ),
        ] {
            assert_eq!(of(path).unwrap_err(), why);
        }
        // Names that are the start of one another, and one that is there twice.
        let named = |fields: &[Field], name: &str| {
            let schema = Schema::new(fields).unwrap();
            let edits = Edits {
                file: &[],
                schema,
                groups: vec![1],
                changes: Changes::default(),
                told: Vec::new(),
            };
            edits.named(name)
        };
        let one = |name: &str| Field::column(name, Physical::Int32);
        let of = [one("a"), one("a.b")];
        assert_eq!(named(&of, "a.b"), Ok((1, vec![])));
        assert_eq!(named(&of, "a[0]"), Ok((0, vec![0])));
        let twice = "it leads to the columns 0 and 1: row_groups[G].columns[C].values[R] leads \
                     to one";
        let of = [one("a.b"), Field::group("a", vec![one("b")])];
        assert_eq!(named(&of, "a.b"), Err(twice.into()));
        assert_eq!(named(&[one("a"), one("a[0]")], "a[0]"), Err(twice.into()));
    }

    /// Rows are added and removed, and a file is made again, from the lines
    /// that are printed.
    #[test]
    fn lines_that_are_printed_give_rows_and_files() {
        let line = |file: &[u8]| {
            super::super::to_json(&extract(file, &Selection::default()).unwrap()) + "\n"
        };
        let first = file();
        let mut edits = Edits::new(&first).unwrap();
        edits.set("[0].text", "Troyes").unwrap();
        edits.set("[1].double", "0.25").unwrap();
        edits.set("[0].l.list.element:", "[1,null]").unwrap();
        let other = edits.write().unwrap().bytes;
        let mut edits = Edits::new(&first).unwrap();
        edits.add(Some(-1), &line(&other)).unwrap();
        edits.add(None, "").unwrap();
        edits.remove(0).unwrap();
        edits.remove(-1).unwrap();
        assert_eq!(edits.remove(4).unwrap_err().0, "no row 4: the file has 4");
        let made = edits.write().unwrap();
        assert_eq!(made.told, [""; 0]);
        let text = "[null] [null,\"Troyes\",null,null,null]";
        assert_eq!(printed_of(&made.bytes, "text"), text);
        let lists = "[[null,null]] [[],[1,null],[null,null],[],[null,null]]";
        assert_eq!(printed_of(&made.bytes, "l"), lists);

        // A line for each file, whose row groups come one after the other.
        let made = from_lines(&first, &line(&other)).unwrap();
        assert_eq!(line(&made.bytes), line(&other));
        let unsaid = "row group 0 and another one: ";
        let told = made.told.iter().find(|line| line.starts_with(unsaid));
        assert_eq!(told, None, "{:?}", made.told);
        let made = from_lines(&first, &line(&other).repeat(2)).unwrap();
        assert_eq!(
            made.told,
            [
                "line 2: its row group 0 is the row group 2",
                "line 2: its row group 1 is the row group 3",
            ]
        );
        assert_eq!(line(&made.bytes).matches("Troyes").count(), 2);
    }

    /// One row, by the names of the columns, in any order.
    #[test]
    fn a_row_is_given_by_the_names_of_its_columns() {
        let first = file();
        let mut edits = Edits::new(&first).unwrap();
        let mut names: Vec<String> = edits.schema.columns().map(String::from).collect();
        names.reverse();
        let row = |of: &dyn Fn(&str) -> &'static str| {
            let all = names.iter().map(|name| format!("\"{name}\":{}", of(name)));
            format!("{{{}}}", all.collect::<Vec<_>>().join(","))
        };
        let new = row(&|name| match name {
            "float" => "16777217",
            "text" => "\"Troyes\"",
            "l.list.element" => "[1,null]",
            _ => "null",
        });
        edits.add_at("[-1]", &new).unwrap();
        edits.add_at("[4]", &row(&|_| "null")).unwrap();
        edits.remove_at("[-1]").unwrap();
        let made = edits.write().unwrap();
        let told = "[-1].float: 16777217 is rounded to 16777216.0, which FLOAT has room for";
        assert_eq!(made.told, [told]);
        let of = |column: &str| printed_of(&made.bytes, column);
        assert_eq!(of("text"), "[null,null] [null,\"Troyes\",null]");
        assert_eq!(of("float"), "[null,null] [null,16777216,null]");
        assert_eq!(of("l"), "[[],[null,null]] [[],[1,null],null]");
    }

    #[test]
    fn columns_of_one_name_take_no_row() {
        let one = |name: &str| Field::column(name, Physical::Int32);
        let schema = Schema::new(&[one("a.b"), Field::group("a", vec![one("b")])]).unwrap();
        let file = write(&schema, &[], &Settings::default()).unwrap().bytes;
        let mut edits = Edits::new(&file).unwrap();
        let refused = edits.add_at("[]", r#"{"a.b":1}"#).unwrap_err();
        assert_eq!(refused.0, "[]: several columns are named a.b");
    }

    #[test]
    fn lines_that_are_no_data_of_the_file_are_refused() {
        let like = {
            let fields = [
                Field::column("a", Physical::Double),
                Field::column("b", Physical::Int32),
            ];
            let schema = Schema::new(&fields).unwrap();
            write(&schema, &[], &Settings::default()).unwrap().bytes
        };
        let columns = |a: &str, b: &str| {
            format!(
                "{{\"row_groups\":[{{\"index\":0,\"columns\":[{{\"index\":0,\"name\":\"a\",\
                 \"values\":{a}}},{{\"index\":1,\"name\":\"b\",\"values\":{b}}}]}}]}}"
            )
        };
        let made = from_lines(
            &like,
            &columns(
                "[1,0.10000000000000000001,0.3000000000000000001]",
                "[2,3,4]",
            ),
        );
        let rounded = "a: 0.10000000000000000001 is rounded to 0.1, which DOUBLE has room for, \
                       and another one is";
        assert_eq!(made.unwrap().told, [rounded]);
        let ok = columns("[1]", "[2]");
        for (lines, why) in [
            (
                "null".into(),
                "line 1, column 4: invalid type: null, expected struct Line",
            ),
            (
                format!("{ok}\n{{}}"),
                "line 2, column 2: missing field `row_groups`",
            ),
            (
                ok.replacen("\"index\"", "\"at\"", 1),
                "line 1, column 20: unknown field `at`, expected `index` or `columns`",
            ),
            (
                ok.replacen("\"index\":0", "\"index\":0,\"index\":0", 1),
                "line 1, column 33: duplicate field `index`",
            ),
            (
                ok.replacen("\"name\":\"a\"", "\"name\":\"b\"", 1),
                "line 1: row group 0: column 0, b, where the schema has 0, a",
            ),
            (
                ok.replacen(",{\"index\":1,\"name\":\"b\",\"values\":[2]}", "", 1),
                "line 1: row group 0: 1 columns, and the schema has 2",
            ),
            (
                columns("[1]", "[2,3]"),
                "line 1: row group 0: b: 2 rows, where there are 1",
            ),
            (
                columns("[1]", "[null]"),
                "line 1: row group 0: b[0]: null is given, and the schema says that something is \
                 there",
            ),
            (
                columns("[1,true]", "[1,2]"),
                "line 1: row group 0: a[1]: a number is asked for, and true is given",
            ),
            (
                ok.replacen("\"index\":1", "\"index\":-1", 1),
                "line 1, column 84: invalid value: integer `-1`, expected usize",
            ),
        ] {
            assert_eq!(from_lines(&like, &lines).unwrap_err().0, why);
        }
    }
}
