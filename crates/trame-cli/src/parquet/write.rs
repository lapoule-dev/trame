//! A file made of columns.

use super::field::Schema;
use super::meaning;
use super::order::Order;
use super::pages::{self, Older, Pages, Written};
use super::schema::Leaf;
use super::shape::{Shape, settle};
use super::thrift::bad;
use super::told::Told;
use super::tree::{BINARY, I32, I64, Struct, Tree};
use super::values::Values;
use super::{Column, Error, MOST_VALUES, RowGroup, Selection, extract};

/// What wrote a file, as its footer says it.
pub const WRITER: &str = concat!("trame version ", env!("CARGO_PKG_VERSION"));

pub const MAGIC: &[u8; 4] = b"PAR1";

/// How a file is written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    /// How each column is that `columns` does not name.
    pub pages: Pages,
    /// How others are, by the path of each.
    pub columns: Vec<(String, Pages)>,
    /// What the footer says beside the schema, as names and values.
    pub metadata: Vec<(String, Option<String>)>,
    /// Gives the file without having read it again. It is for measuring how
    /// long writing takes: a file that is to be kept is read again.
    pub unread: bool,
}

impl Settings {
    fn of_column(&self, name: &str) -> &Pages {
        let named = self.columns.iter().find(|(column, _)| column == name);
        named.map_or(&self.pages, |(_, pages)| pages)
    }
}

/// The orders of the columns, which the footer of a file names if it does.
pub fn orders(schema: &Schema, footer: Option<&Struct>) -> Vec<Option<Order>> {
    let named = footer.filter(|footer| footer.has(7));
    let mut named = named.map(|footer| footer.list(7));
    let orders = schema.leaves.iter().map(|leaf| {
        // A new file says of each that it is that of its type.
        let named = match (&mut named, footer) {
            (Some(named), _) => Some(named.next()?.first()?),
            (None, Some(_)) => None,
            (None, None) => Some(1),
        };
        Order::of(leaf.physical, leaf.said, leaf.width, named)
    });
    orders.collect()
}

/// Bytes that follow one another in a file, and where the first one stands.
#[derive(Default)]
pub struct Part {
    pub start: usize,
    pub bytes: Vec<u8>,
}

impl Part {
    /// Where what is added next stands.
    pub fn at(&self) -> usize {
        self.start + self.bytes.len()
    }
}

/// A column of a row group: what the footer says of it, and its page index,
/// which is written after all the row groups.
pub struct Placed {
    pub chunk: Struct,
    /// What the values of each page are between: a structure, as it is
    /// written.
    pub bounds: Option<Vec<u8>>,
    /// Where each page is.
    pub places: Option<Struct>,
    /// What was asked for and is not there.
    pub told: Vec<String>,
}

impl Placed {
    /// A column that was written, whose pages start at `start`. `chunk` is
    /// what was said of the one that it takes the place of.
    pub fn new(
        written: &Written,
        chunk: &Struct,
        start: usize,
        order: Option<&Order>,
        pages: &Pages,
        older: &Older,
    ) -> Placed {
        let meta = chunk.structure(3).cloned().unwrap_or_default();
        let meta = written.describe(meta, start, order, pages, older);
        let bounds = written.index(order).filter(|_| pages.index);
        Placed {
            chunk: chunk.clone().with_struct(3, meta),
            bounds: bounds.map(|bounds| bounds.bytes()),
            places: pages.index.then(|| written.offsets(start)),
            told: written.told.clone(),
        }
    }
}

/// Writes the columns of a new row group, whose shapes are settled.
pub fn columns(
    schema: &Schema,
    orders: &[Option<Order>],
    columns: &[(&Shape, &Values)],
    ways: &[&Pages],
    out: &mut Part,
) -> Result<Vec<Placed>, Error> {
    let columns = columns.iter().zip(&schema.leaves).enumerate();
    let columns = columns.map(|(at, ((shape, values), leaf))| {
        let (pages, older, order) = (ways[at], Older::default(), orders[at].as_ref());
        let written = pages::write(shape, values, leaf, order, pages, &older);
        let mut written = written.map_err(|error| bad(format!("{}: {error}", leaf.name)))?;
        let path = schema.paths[at].iter().cloned().map(Tree::Binary);
        let meta = Struct::default().with_int(1, leaf.physical);
        let meta = meta.with_list(3, BINARY, path.collect());
        // The first field is to say where metadata outside of the footer
        // are: there are none.
        let chunk = Struct::default().with_long(2, 0).with_struct(3, meta);
        let placed = Placed::new(&written, &chunk, out.at(), order, pages, &older);
        out.bytes.append(&mut written.bytes);
        Ok(placed)
    });
    columns.collect()
}

/// Adds the page index of all these columns, and says in each where it is:
/// what the pages are between, together, then where they are.
pub fn index(groups: &mut [Vec<Placed>], out: &mut Part) {
    let mut add = |chunk: &mut Struct, structure: &[u8], id: i64| {
        let at = out.at();
        out.bytes.extend(structure);
        chunk.set(id, I64, Tree::Int(at as i64));
        chunk.set(id + 1, I32, Tree::Int(structure.len() as i64));
    };
    for placed in groups.iter_mut().flatten() {
        if let Some(bounds) = &placed.bounds {
            add(&mut placed.chunk, bounds, 6);
        }
    }
    for placed in groups.iter_mut().flatten() {
        if let Some(places) = &placed.places {
            add(&mut placed.chunk, &places.bytes(), 4);
        }
    }
}

/// What the footer says of a new row group.
pub fn describe(columns: Vec<Placed>, start: usize, rows: usize) -> Struct {
    let size = |id| {
        let sizes = columns
            .iter()
            .filter_map(|one| one.chunk.structure(3)?.int(id));
        sizes.sum::<i64>()
    };
    let meta = Struct::default()
        .with_long(2, size(6))
        .with_long(3, rows as i64)
        .with_long(5, start as i64)
        .with_long(6, size(7));
    let chunks = columns.into_iter().map(|one| one.chunk).collect();
    meta.with_structs(1, chunks)
}

/// Adds the footer of a file and what comes after it.
pub fn close(footer: &Struct, out: &mut Vec<u8>) -> Result<(), Error> {
    let start = out.len();
    footer.write(out);
    let length = u32::try_from(out.len() - start);
    let length = length.map_err(|_| bad("refused: a footer of more than 4 GiB"))?;
    out.extend(length.to_le_bytes());
    out.extend(MAGIC);
    Ok(())
}

/// The shapes of the columns of a row group that somebody gives: they have
/// to be those of the schema, and to agree.
fn shapes(
    schema: &Schema,
    group: &RowGroup,
    tell: &mut dyn FnMut(String),
) -> Result<Vec<Shape>, Error> {
    if group.columns.len() != schema.leaves.len() {
        let (are, wanted) = (group.columns.len(), schema.leaves.len());
        return Err(bad(format!("{are} columns, and the schema has {wanted}")));
    }
    let rows = |column: &Column| match (column.lists.first(), &column.present) {
        (Some(rows), _) => rows.ends.len(),
        (None, Some(present)) => present.len(),
        (None, None) => column.values.len(),
    };
    let rows = group.columns.first().map_or(0, rows);
    if rows > MOST_VALUES {
        return Err(bad("refused: a row group of too many rows"));
    }
    let shapes = group.columns.iter().zip(&schema.leaves).enumerate();
    let shapes = shapes.map(|(at, (column, leaf))| {
        if (column.index, &column.name) != (at, &leaf.name) {
            let (index, name) = (column.index, &column.name);
            let why = format!(
                "column {index}, {name}, where the schema has {at}, {}",
                leaf.name
            );
            return Err(bad(why));
        }
        let shape = Shape::of(leaf, column, rows).and_then(|shape| {
            match meaning::refused(leaf, &column.values) {
                None => Ok(shape),
                Some((at, why)) => Err(bad(format!("value {at}: {why}"))),
            }
        });
        shape.map_err(|error| bad(format!("{}: {error}", leaf.name)))
    });
    let mut shapes = shapes.collect::<Result<Vec<Shape>, Error>>()?;
    let mut each: Vec<Option<&mut Shape>> = shapes.iter_mut().map(Some).collect();
    settle(&schema.groups, &schema.leaves, &mut each, false, tell)?;
    Ok(shapes)
}

/// What is written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub bytes: Vec<u8>,
    /// What it does not have though it was asked for, or what it was made of
    /// had it, and what was chosen where nothing said more: a line for each,
    /// for who asked.
    pub told: Vec<String>,
}

/// Writes a file that has these row groups. Each has every column of the
/// schema, in its order, as the reader gives them. What does not agree is
/// refused: a column of another type than the schema says, columns of
/// different lengths, whole numbers, times and decimals that the schema
/// leaves no room for. What a text or bytes hold is not looked at: JSON,
/// BSON, the names of an enum.
///
/// A group of columns that may be missing is so in the rows where nothing in
/// it is there, unless the columns say more ([`Column::reached`]): when they
/// do not, that is told.
///
/// The file is read again before it is given: it has these values.
///
/// ```
/// use trame_cli::parquet::*;
///
/// let schema = Schema::new(&[
///     Field::column("city", Physical::Bytes).means(Logical::String),
///     Field::column("price", Physical::Double).optional(),
/// ])?;
/// let columns = vec![
///     Column::new(0, "city", None, Values::text(["Lyon", "Troyes"])),
///     Column::new(1, "price", Some(vec![true, false]), Values::Double(vec![12.5])),
/// ];
/// let groups = [RowGroup { index: 0, columns }];
/// let file = write(&schema, &groups, &Settings::default())?;
/// assert_eq!(extract(&file.bytes[..], &Selection::default())?, groups);
/// assert!(file.told.is_empty());
/// # Ok::<(), Error>(())
/// ```
pub fn write(schema: &Schema, groups: &[RowGroup], settings: &Settings) -> Result<File, Error> {
    written(schema, groups, settings, |_| ())
}

/// The same. `fault` is what a test does to the bytes before they are read
/// again, as a writer that is wrong would.
fn written(
    schema: &Schema,
    groups: &[RowGroup],
    settings: &Settings,
    fault: impl FnOnce(&mut [u8]),
) -> Result<File, Error> {
    for (at, (name, _)) in settings.columns.iter().enumerate() {
        if !schema.columns().any(|column| column == name) {
            return Err(bad(format!("the schema has no column {name}")));
        }
        if settings.columns[..at]
            .iter()
            .any(|(other, _)| other == name)
        {
            return Err(bad(format!("{name}: it is said twice how it is written")));
        }
    }
    let ways = schema.columns().map(|name| settings.of_column(name));
    let ways: Vec<&Pages> = ways.collect();
    let mut told = Told::default();
    let orders = orders(schema, None);
    let mut out = Part {
        start: 0,
        bytes: MAGIC.to_vec(),
    };
    let (mut all, mut placed, mut starts) = (Vec::new(), Vec::new(), Vec::new());
    for (at, group) in groups.iter().enumerate() {
        let of_group = |error: Error| bad(format!("row group {at}: {error}"));
        if group.index != at {
            let why = format!("it is given as the row group {}", group.index);
            return Err(of_group(bad(why)));
        }
        let mut tell = |what: String| told.tell(Some(at), what);
        let shapes = shapes(schema, group, &mut tell).map_err(of_group)?;
        let values = group.columns.iter().map(|column| &column.values);
        let held: Vec<_> = shapes.iter().zip(values).collect();
        starts.push(out.at());
        let columns = columns(schema, &orders, &held, &ways, &mut out).map_err(of_group)?;
        for (column, name) in columns.iter().zip(schema.columns()) {
            for what in &column.told {
                tell(format!("{name}: {what}"));
            }
        }
        placed.push(columns);
        all.push(shapes);
    }
    index(&mut placed, &mut out);
    let rows = |shapes: &Vec<Shape>| shapes.first().map_or(0, Shape::rows);
    let metas = placed.into_iter().zip(starts).zip(&all);
    let metas = metas.map(|((columns, start), shapes)| describe(columns, start, rows(shapes)));
    let metas = metas.collect();
    let rows: usize = all.iter().map(rows).sum();
    let mut footer = Struct::default()
        // Everybody writes 1, whatever the version of the pages.
        .with_int(1, 1)
        .with_structs(2, schema.elements.clone())
        .with_long(3, rows as i64)
        .with_structs(4, metas)
        .with_bytes(6, WRITER);
    if !settings.metadata.is_empty() {
        let said = settings.metadata.iter().map(|(name, value)| {
            let one = Struct::default().with_bytes(1, &name[..]);
            match value {
                Some(value) => one.with_bytes(2, &value[..]),
                None => one,
            }
        });
        footer = footer.with_structs(5, said.collect());
    }
    // The order of each column is that of its type.
    let order = Struct::default().with_struct(1, Struct::default());
    let footer = footer.with_structs(7, vec![order; schema.leaves.len()]);
    let mut bytes = out.bytes;
    close(&footer, &mut bytes)?;
    fault(&mut bytes);
    match settings.unread {
        true => told.tell(
            None,
            "it was not read again: nothing says that it has its values",
        ),
        false => again(schema, &bytes, groups, &all)?,
    }
    Ok(File {
        bytes,
        told: told.lines(),
    })
}

/// Holds a file to have these row groups, whose shapes are these.
fn again(
    schema: &Schema,
    file: &[u8],
    groups: &[RowGroup],
    shapes: &[Vec<Shape>],
) -> Result<(), Error> {
    let read = extract(file, &Selection::default())?;
    if read.len() != groups.len() {
        return Err(other("row groups"));
    }
    for ((read, group), shapes) in read.iter().zip(groups).zip(shapes) {
        for ((read, column), (shape, leaf)) in read
            .columns
            .iter()
            .zip(&group.columns)
            .zip(shapes.iter().zip(&schema.leaves))
        {
            same(leaf, read, shape, &column.values)?;
        }
    }
    Ok(())
}

pub fn other(what: &str) -> Error {
    bad(format!(
        "{what}: what is read again is not what was written: no file is given"
    ))
}

/// Holds what is read of a column to be what was written.
pub fn same(leaf: &Leaf, read: &Column, shape: &Shape, values: &Values) -> Result<(), Error> {
    let found = Shape::of(leaf, read, shape.rows());
    match found.is_ok_and(|found| found == *shape) && read.values.same(values) {
        true => Ok(()),
        false => Err(other(&leaf.name)),
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Field, Physical};
    use super::*;

    #[test]
    fn a_file_that_does_not_have_its_values_is_not_given() {
        let fields = [
            Field::column("a", Physical::Int32).optional(),
            Field::column("b", Physical::Int64),
        ];
        let schema = Schema::new(&fields).unwrap();
        let columns = vec![
            Column::new(
                0,
                "a",
                Some(vec![true, false]),
                Values::Int32(vec![0x1234_5678]),
            ),
            Column::new(1, "b", None, Values::Int64(vec![0x1122_3344, 5])),
        ];
        let groups = [RowGroup { index: 0, columns }];
        let settings = |unread| Settings {
            pages: Pages {
                // The values are in the file once.
                statistics: false,
                index: false,
                ..Pages::default()
            },
            unread,
            ..Settings::default()
        };
        // Changes the byte that is so far after these ones.
        let fault = |after: &'static [u8], far: usize| {
            move |bytes: &mut [u8]| {
                let mut found = bytes.windows(after.len());
                let at = found.position(|some| some == after).unwrap();
                bytes[at + far] ^= 1;
            }
        };
        let not = |what: &str| {
            format!("{what}: what is read again is not what was written: no file is given")
        };
        let a: &[u8] = &[0x78, 0x56, 0x34, 0x12];
        for (after, far, why) in [
            (a, 0, not("a")),
            // The level of the first row, before its value.
            (&[0x03, 0x01, 0x78, 0x56], 1, String::new()),
            (&[0x44, 0x33, 0x22, 0x11], 0, not("b")),
        ] {
            let made = written(&schema, &groups, &settings(false), fault(after, far));
            let error = made.unwrap_err().0;
            assert!(error == why || why.is_empty(), "{error}");
            // It is the file read again that tells.
            let made = written(&schema, &groups, &settings(true), fault(after, far));
            let said = "it was not read again: nothing says that it has its values";
            assert_eq!(made.unwrap().told, [said]);
        }
        let shapes = [shapes(&schema, &groups[0], &mut |_| ()).unwrap()];
        let file = write(&schema, &groups, &settings(false)).unwrap().bytes;
        assert_eq!(again(&schema, &file, &groups, &shapes), Ok(()));
        let error = again(&schema, &file, &[], &shapes).unwrap_err();
        assert_eq!(error.0, not("row groups"));
    }
}
