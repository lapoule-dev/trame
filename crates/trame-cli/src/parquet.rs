//! A selective reader of Parquet, which is what `trame parse --format parquet`
//! runs, and a writer.
//!
//! The metadata of a Parquet file are structures of Thrift. The parser that
//! trame makes from `thrift_compact.ksy`, compiled, reads them: the footer,
//! then the header of each page. The rest is written here: it finds there the
//! chunks that are selected, reads them and no other, decompresses their pages
//! with `trame-codec`, and gives each column as one array of its type.
//!
//! Read: every encoding of values, pages of both versions, no compression,
//! Snappy, gzip, LZ4 and Zstandard, every physical type, with nulls and
//! lists. Refused by name: Brotli and LZO, levels written before 2013
//! (BIT_PACKED), encryption, and a chunk kept in another file.
//!
//! Written, from columns as they are read ([`write()`]): the same encodings,
//! pages and codecs, with statistics, checksums and the page index. A file that
//! is there is written with other values and other rows ([`change()`]), which
//! texts may give ([`Edits`]). What is written is read again before it is given.
//! Not written: Bloom filters.

mod change;
mod chunk;
mod dictionary;
mod encode;
mod field;
mod found;
mod given;
mod meaning;
mod moves;
mod order;
mod pages;
mod rows;
mod schema;
mod shape;
mod source;
mod thrift;
mod told;
mod tree;
mod values;
mod write;

use std::borrow::Cow;
use std::fmt;

use trame_core::contents::Json;
use trame_core::model::Library;

use crate::{Event, Kind};

pub use change::{Added, Changes, Set, change};
pub use field::{Field, Logical, Physical, Schema, Unit};
pub use given::{Edits, from_lines};
pub use pages::{Codec, Dictionaries, Encoding, Pages};
pub use rows::Cell;
pub use source::Source;
pub use values::{Value, Values};
pub use write::{File, Settings, write};

use schema::Leaf;
use thrift::{Fields, bad, int, list};

/// The name of the format.
pub const NAME: &str = "parquet";

/// The name, in a pack of formats, of what its metadata are written in: a
/// structure of the compact protocol of Thrift.
pub const METADATA: &str = "parquet/thrift_compact";

/// The description of [`METADATA`].
pub fn metadata() -> Library {
    let description = trame_ksy::import::import(include_str!("parquet/thrift_compact.ksy"));
    Library::alone(description.expect("the description beside this file"))
}

/// The most values a chunk may hold.
const MOST_VALUES: usize = 1 << 26;

/// What to extract. What is not said selects all of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// The path of a column in the schema, joined by dots, or that of a group:
    /// it selects every column in it.
    pub column: Option<String>,
    /// The number of a column among those of the schema, from 0.
    pub index: Option<usize>,
    /// The number of a row group, from 0.
    pub row_group: Option<usize>,
}

/// The values of one column in one row group.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub index: usize,
    pub name: String,
    /// The lists that its values are in, the outermost first: none for a
    /// column that has one value in each row.
    pub lists: Vec<List>,
    /// For each row, or each element of the innermost lists, whether it has a
    /// value. Nothing when the schema says that every one has.
    pub present: Option<Vec<bool>>,
    /// The values that are there.
    pub values: Values,
    /// How far down each of them is there, where groups that may be missing
    /// hold one another: of a value that is not there, the level says which
    /// one is missing. One list of levels for each of `lists`, then one for
    /// the values, empty where what is missing has one level only. Nothing at
    /// all when each of them is so.
    pub reached: Vec<Vec<u8>>,
}

/// Lists that are at the same depth: one for each row, or for each element of
/// those that hold them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct List {
    /// For each, whether it is there: it may be null, or what holds it may
    /// be.
    pub present: Vec<bool>,
    /// For each, where its elements end among those of all.
    pub ends: Vec<usize>,
}

impl Column {
    /// A column that is in no list, from which rows have a value when some may
    /// not, and from the values that are there.
    pub fn new(index: usize, name: &str, present: Option<Vec<bool>>, values: Values) -> Column {
        Column {
            index,
            name: name.into(),
            lists: Vec::new(),
            present,
            values,
            reached: Vec::new(),
        }
    }

    /// The value of each row, nulls in their place. Of a column in lists, that
    /// of each element of the innermost ones.
    pub fn items(&self) -> impl Iterator<Item = Value<'_>> {
        let rows = self.present.as_ref().map_or(self.values.len(), Vec::len);
        let mut next = 0;
        (0..rows).map(move |row| {
            if self.present.as_ref().is_some_and(|present| !present[row]) {
                return Value::Null;
            }
            next += 1;
            self.values.get(next - 1).unwrap_or(Value::Null)
        })
    }
}

/// What is selected of one row group.
#[derive(Clone, Debug, PartialEq)]
pub struct RowGroup {
    pub index: usize,
    pub columns: Vec<Column>,
}

/// Why nothing is extracted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// The values selected of a Parquet file, by row group. Of the file, the
/// footer and the chunks selected are read.
pub fn extract(
    file: &(impl Source + ?Sized),
    selection: &Selection,
) -> Result<Vec<RowGroup>, Error> {
    let (_, bytes) = last(file)?;
    thrift::structure(&bytes, |meta, _| read(file, &meta, selection))
}

/// The bytes of the footer of a file, and where they start.
fn last(file: &(impl Source + ?Sized)) -> Result<(i64, Cow<'_, [u8]>), Error> {
    let none = || bad("not a Parquet file: no PAR1 at both ends");
    let size = i64::try_from(file.size()?).map_err(|_| none())?;
    if size < 12 {
        return Err(none());
    }
    let end = file.at(size - 8, 8)?;
    if end.ends_with(b"PARE") {
        return Err(bad("refused: an encrypted footer (PARE)"));
    }
    if !end.ends_with(b"PAR1") || *file.at(0, 4)? != *b"PAR1" {
        return Err(none());
    }
    let length = end.iter().take(4).rev();
    let length = length.fold(0, |all, byte| all << 8 | i64::from(*byte));
    let start = size - 8 - length;
    Ok((start, file.at(start, length)?))
}

/// The footer of a file, with everything that it says.
fn footer(file: &(impl Source + ?Sized)) -> Result<tree::Struct, Error> {
    let (_, bytes) = last(file)?;
    thrift::structure(&bytes, |footer, _| tree::Struct::of(&footer))
}

/// The row groups that are selected, from the metadata of the file.
fn read(
    file: &(impl Source + ?Sized),
    meta: &Fields,
    selection: &Selection,
) -> Result<Vec<RowGroup>, Error> {
    if meta.has(8) {
        return Err(bad("refused: an encrypted file"));
    }
    let leaves = schema::leaves(meta.need(2)?)?;
    let wanted = wanted(&leaves, selection)?;
    let there = list(meta.need(4)?)?.len();
    if let Some(group) = selection.row_group.filter(|group| *group >= there) {
        return Err(bad(format!("no row group {group}: the file has {there}")));
    }
    let is_wanted = |group| selection.row_group.is_none_or(|wanted| wanted == group);
    let is_one = |_, column: usize| wanted.contains(&column);
    groups(file, meta, &leaves, is_wanted, is_one)
}

/// Every row group of a file, with those of its columns that are chosen by
/// the numbers of both.
fn chosen(
    file: &(impl Source + ?Sized),
    is_one: impl Fn(usize, usize) -> bool,
) -> Result<Vec<RowGroup>, Error> {
    let (_, bytes) = last(file)?;
    thrift::structure(&bytes, |meta, _| {
        let leaves = schema::leaves(meta.need(2)?)?;
        groups(file, &meta, &leaves, |_| true, is_one)
    })
}

fn groups(
    file: &(impl Source + ?Sized),
    meta: &Fields,
    leaves: &[Leaf],
    is_wanted: impl Fn(usize) -> bool,
    is_one: impl Fn(usize, usize) -> bool,
) -> Result<Vec<RowGroup>, Error> {
    let groups = list(meta.need(4)?)?.enumerate();
    let groups = groups.filter(|(at, _)| is_wanted(*at));
    let groups = groups.map(|(index, group)| {
        let group = Fields::of(group)?;
        let chunks = list(group.need(1)?)?;
        if chunks.len() != leaves.len() {
            return Err(bad("a row group without a chunk for each column"));
        }
        let rows = usize::try_from(int(group.need(3)?)?).ok();
        let rows = rows.filter(|rows| *rows <= MOST_VALUES);
        let rows = rows.ok_or_else(|| bad("refused: a row group of too many rows"))?;
        let columns = chunks.enumerate().filter(|(at, _)| is_one(index, *at));
        let columns = columns.map(|(column, chunk)| {
            let leaf = &leaves[column];
            let read = Fields::of(chunk).and_then(|chunk| chunk::read(file, &chunk, leaf, rows));
            let (lists, present, values, reached) = read.map_err(|error| {
                let at = format!("column {}, row group {index}", leaf.name);
                bad(format!("{at}: {error}"))
            })?;
            Ok(Column {
                index: column,
                name: leaf.name.clone(),
                lists,
                present,
                values,
                reached,
            })
        });
        let columns = columns.collect::<Result<_, Error>>()?;
        Ok(RowGroup { index, columns })
    });
    groups.collect()
}

/// Whether a column is the one of this name, or is in the group of this name.
fn within(name: &str, column: &str) -> bool {
    let rest = column.strip_prefix(name);
    rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The numbers of the columns selected.
fn wanted(leaves: &[Leaf], selection: &Selection) -> Result<Vec<usize>, Error> {
    let selected = |(index, leaf): &(usize, &Leaf)| {
        selection.index.is_none_or(|wanted| wanted == *index)
            && selection
                .column
                .as_ref()
                .is_none_or(|name| within(name, &leaf.name))
    };
    let wanted: Vec<usize> = leaves
        .iter()
        .enumerate()
        .filter(selected)
        .map(|(index, _)| index)
        .collect();
    if wanted.is_empty() && !leaves.is_empty() {
        let mut said = "no such column: the file has".to_string();
        for (index, leaf) in leaves.iter().enumerate() {
            said.push_str(&format!("\n  {index}: {}", leaf.name));
        }
        return Err(bad(said));
    }
    Ok(wanted)
}

/// What is selected of a file as one line of JSON.
pub fn to_json(groups: &[RowGroup]) -> String {
    let mut json = Json::default();
    let tell = &mut json;
    tell.write(Event::Map);
    tell.write(Event::Key(Kind::Str("row_groups")));
    tell.write(Event::List);
    groups.iter().for_each(|group| write_group(group, tell));
    tell.write(Event::Close);
    tell.write(Event::Close);
    json.finish()
}

fn write_group(group: &RowGroup, tell: &mut Json) {
    let number = |n: usize| Event::Value(Kind::Int(n as i128));
    tell.write(Event::Map);
    tell.write(Event::Key(Kind::Str("index")));
    tell.write(number(group.index));
    tell.write(Event::Key(Kind::Str("columns")));
    tell.write(Event::List);
    for column in &group.columns {
        tell.write(Event::Map);
        tell.write(Event::Key(Kind::Str("index")));
        tell.write(number(column.index));
        tell.write(Event::Key(Kind::Str("name")));
        tell.write(Event::Value(Kind::Str(&column.name)));
        tell.write(Event::Key(Kind::Str("values")));
        let mut items = column.items();
        tell.write(Event::List);
        match column.lists.first() {
            None => items.for_each(|value| write_value(value, tell)),
            Some(rows) => write_lists(&column.lists, 0..rows.ends.len(), &mut items, tell),
        }
        tell.write(Event::Close);
        tell.write(Event::Close);
    }
    tell.write(Event::Close);
    tell.write(Event::Close);
}

/// These elements of the lists of `of`, which hold one another. No more than
/// the groups of a schema do: that is their bound.
fn write_lists<'a>(
    of: &[List],
    elements: std::ops::Range<usize>,
    items: &mut impl Iterator<Item = Value<'a>>,
    tell: &mut Json,
) {
    let Some((lists, inner)) = of.split_first() else {
        return items
            .take(elements.len())
            .for_each(|value| write_value(value, tell));
    };
    for at in elements {
        if !lists.present[at] {
            tell.write(Event::Value(Kind::Null));
            continue;
        }
        let start = at.checked_sub(1).map_or(0, |before| lists.ends[before]);
        tell.write(Event::List);
        write_lists(inner, start..lists.ends[at], items, tell);
        tell.write(Event::Close);
    }
}

fn write_value(value: Value, tell: &mut Json) {
    tell.write(Event::Value(match value {
        Value::Null => Kind::Null,
        Value::Boolean(value) => Kind::Bool(value),
        Value::Int32(value) => Kind::Int(value.into()),
        Value::Int64(value) => Kind::Int(value.into()),
        Value::Int96(value) => Kind::Bytes(value),
        Value::Float(value) => Kind::Single(value),
        Value::Double(value) => Kind::Float(value),
        Value::Bytes(value) => Kind::Bytes(value),
        Value::Text(value) => Kind::Str(value),
    }));
}
