//! A file that is there, with other values and other rows.
//!
//! The file is not made anew: the columns that change are written in the place
//! of those that they were, in the same way, and every other byte before the
//! footer stays as it is. What follows moves, so that the footer and the page
//! index are written again.

use std::collections::BTreeMap;

use super::field::Schema;
use super::found::{Found, ways};
use super::moves::{self, Moves};
use super::order::Order;
use super::pages::{self, Pages, Written};
use super::rows::{Cell, Held, Rows};
use super::shape::{Shape, settle};
use super::thrift::{self, bad};
use super::told::Told;
use super::tree::{I16, I64, Struct, Tree};
use super::write::{File, Part, Placed, close, columns, describe, index, orders, other, same};
use super::{Error, MOST_VALUES, RowGroup, chosen, footer, last};

/// What changes in a file. Rows have the numbers that they have in the file
/// as it is, from 0, whatever their row group is and whatever is added or
/// removed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Changes {
    pub set: Vec<Set>,
    pub removed: Vec<usize>,
    pub added: Vec<Added>,
}

/// Another value.
#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    pub row: usize,
    /// The number of its column: that of [`Schema::columns`].
    pub column: usize,
    /// Its place in each of the lists that hold one another. Where there are
    /// more lists than places, it is a list that is given.
    pub at: Vec<usize>,
    pub to: Cell,
}

/// Rows that are added, each with a value for every column.
#[derive(Clone, Debug, PartialEq)]
pub struct Added {
    /// The row before which they stand: that after the last one is the end of
    /// the file.
    pub before: usize,
    pub rows: Vec<Vec<Cell>>,
}

/// What happens where a row is.
#[derive(Default)]
struct Event<'c> {
    added: Vec<&'c [Cell]>,
    is_removed: bool,
    set: Vec<&'c Set>,
}

/// What happens in a row group, by the number of each row in it.
type Events<'c> = BTreeMap<usize, Event<'c>>;

/// The path of a value: its row, its column, and its place in lists.
fn path(schema: &Schema, set: &Set) -> String {
    let at = set.at.iter().map(|at| format!("[{at}]"));
    let name = &schema.leaves[set.column].name;
    format!("[{}].{name}{}", set.row, at.collect::<String>())
}

/// What happens in each of the row groups, which have so many rows. When a
/// file has none, the rows added are in one more.
fn events<'c>(
    changes: &'c Changes,
    groups: &[usize],
    schema: &Schema,
) -> Result<Vec<Events<'c>>, Error> {
    let mut end = 0;
    let ends = groups.iter().map(|rows| {
        end += rows;
        end
    });
    let ends: Vec<usize> = ends.collect();
    let (count, columns) = (ends.last().copied().unwrap_or(0), schema.leaves.len());
    let mut all: Vec<Events> = groups.iter().map(|_| Events::new()).collect();
    if all.is_empty() && changes.added.iter().any(|added| !added.rows.is_empty()) {
        all.push(Events::new());
    }
    // The row group of a row, and its number there.
    let place = |row: usize| {
        let group = ends.partition_point(|end| *end <= row);
        let group = group.min(ends.len().saturating_sub(1));
        let first = group.checked_sub(1).map_or(0, |before| ends[before]);
        (group, row - first)
    };
    let there = |row: usize, most: usize| match row < most {
        true => Ok(place(row)),
        false => Err(bad(format!("no row {row}: the file has {count}"))),
    };
    for row in &changes.removed {
        let (group, at) = there(*row, count)?;
        let event = all[group].entry(at).or_default();
        if std::mem::replace(&mut event.is_removed, true) {
            return Err(bad(format!("row {row} is removed twice")));
        }
    }
    for set in &changes.set {
        let (group, at) = there(set.row, count)?;
        if set.column >= columns {
            let column = set.column;
            return Err(bad(format!("no column {column}: the file has {columns}")));
        }
        let event = all[group].entry(at).or_default();
        if event.is_removed {
            let path = path(schema, set);
            return Err(bad(format!(
                "{path}: it is changed, and its row is removed"
            )));
        }
        let within = |other: &&&Set| {
            other.column == set.column && other.at.iter().zip(&set.at).all(|(one, two)| one == two)
        };
        if let Some(other) = event.set.iter().find(within) {
            let [one, two] = [*other, set].map(|set| path(schema, set));
            return Err(bad(match one == two {
                true => format!("{one} is changed twice"),
                false => format!("{one} and {two} are changed, and one holds the other"),
            }));
        }
        event.set.push(set);
    }
    for added in &changes.added {
        let (group, at) = there(added.before, count + 1)?;
        for (nth, row) in added.rows.iter().enumerate() {
            if row.len() != columns {
                let (before, cells) = (added.before, row.len());
                return Err(bad(format!(
                    "row {nth} added before {before}: {cells} values, and the file has \
                     {columns} columns"
                )));
            }
            all[group].entry(at).or_default().added.push(row);
        }
    }
    Ok(all)
}

/// Whether rows come or go in a row group.
fn moves(events: &Events) -> bool {
    let mut events = events.values();
    events.any(|event| event.is_removed || !event.added.is_empty())
}

/// The columns of a row group to be read: those that change, and those that
/// have to say the same of a group that may be missing or repeated.
fn wanted(schema: &Schema, events: &Events) -> Vec<bool> {
    let mut wanted = vec![moves(events); schema.leaves.len()];
    for set in events.values().flat_map(|event| &event.set) {
        wanted[set.column] = true;
    }
    // The outermost ones, which hold the others, come first.
    for group in &schema.groups {
        let within = &mut wanted[group.leaves.clone()];
        if within.contains(&true) {
            within.fill(true);
        }
    }
    wanted
}

/// A column with what changes in its row group. `first` is the number of the
/// first row.
fn made(
    schema: &Schema,
    column: usize,
    old: &Held,
    events: &Events,
    first: usize,
) -> Result<Held, Error> {
    let leaf = &schema.leaves[column];
    let mut new = Held::none(leaf)?;
    let (mut rows, mut from) = (Rows::of(old), 0);
    for (row, event) in events {
        rows.copy(from..*row, &mut new);
        from = *row;
        for (nth, cells) in event.added.iter().enumerate() {
            let place = new.place(leaf, 0, cells[column].clone());
            let place = place.map_err(|why| {
                let (before, name) = (first + row, &leaf.name);
                bad(format!("row {nth} added before {before}, {name}{why}"))
            });
            new.push(place?);
        }
        let mut sets = event.set.iter().filter(|set| set.column == column);
        if event.is_removed {
            from = row + 1;
        } else if let Some(one) = sets.next() {
            let mut place = rows.row(*row);
            for set in [one].into_iter().chain(sets) {
                let put = new.put(leaf, &mut place, &set.at, set.to.clone());
                put.map_err(|why| bad(format!("[{}].{}{why}", set.row, leaf.name)))?;
            }
            new.push(place);
            from = row + 1;
        }
    }
    rows.copy(from..old.shape.rows(), &mut new);
    Ok(new)
}

/// What becomes of a column of a row group.
enum Fate {
    /// Its bytes stay.
    Stays,
    /// It is written again.
    New(Box<Again>),
}

/// A column that is written again.
struct Again {
    held: Held,
    found: Found,
    written: Written,
}

/// What becomes of a row group.
struct Group<'f> {
    meta: &'f Struct,
    /// How many rows it has. It is removed when none is left.
    rows: usize,
    is_removed: bool,
    /// Whether nothing says any more that its rows are sorted.
    is_mixed: bool,
    columns: Vec<Fate>,
}

/// What a file is, for its row groups to be written again.
struct Old<'f> {
    file: &'f [u8],
    footer: &'f Struct,
    schema: &'f Schema,
    orders: &'f [Option<Order>],
}

impl<'f> Old<'f> {
    /// What becomes of a row group, whose first row is `first` in the file.
    /// `read` are its columns that may change.
    fn group(
        &self,
        (meta, rows, first): (&'f Struct, usize, usize),
        read: RowGroup,
        events: &Events,
        tell: &mut dyn FnMut(String),
    ) -> Result<Group<'f>, Error> {
        let schema = self.schema;
        let added: usize = events.values().map(|event| event.added.len()).sum();
        let removed = events.values().filter(|event| event.is_removed).count();
        let left = rows - removed + added;
        if left > MOST_VALUES {
            return Err(bad(format!(
                "refused: {left} rows, and a row group has {MOST_VALUES} at most"
            )));
        }
        let mut group = Group {
            meta,
            rows: left,
            is_removed: left == 0 && removed > 0,
            is_mixed: false,
            columns: Vec::new(),
        };
        if group.is_removed {
            tell("no row is left in it: it is removed".into());
            return Ok(group);
        }
        let mut both: Vec<Option<(Held, Held)>> = schema.leaves.iter().map(|_| None).collect();
        for column in read.columns {
            let (at, leaf) = (column.index, &schema.leaves[column.index]);
            let shape = Shape::of(leaf, &column, rows);
            let old = Held {
                shape: shape.map_err(|error| bad(format!("{}: {error}", leaf.name)))?,
                values: column.values,
            };
            let new = made(schema, at, &old, events, first)?;
            both[at] = Some((old, new));
        }
        let shapes = both.iter_mut();
        let mut shapes: Vec<_> = shapes
            .map(|both| both.as_mut().map(|(_, new)| &mut new.shape))
            .collect();
        settle(&schema.groups, &schema.leaves, &mut shapes, true, tell)?;
        for ((both, chunk), at) in both.into_iter().zip(meta.list(1)).zip(0..) {
            let changed =
                both.filter(|(old, new)| old.shape != new.shape || !old.values.same(&new.values));
            let name = &schema.leaves[at].name;
            let Some((_, new)) = changed else {
                // Whoever has the new file does not know that this one had it.
                let what = match ways(self.file, chunk, self.footer) {
                    Ok(Found { wrong: None, .. }) => None,
                    Ok(Found { wrong: page, .. }) => page.map(|page| {
                        format!("the checksum of page {page} is not that of its bytes")
                    }),
                    Err(error) => {
                        let why = error.0.trim_start_matches("refused: ");
                        Some(format!("its checksums were not looked at: {why}"))
                    }
                };
                if let Some(what) = what {
                    tell(format!("{name}: its pages are copied as they are: {what}"));
                }
                group.columns.push(Fate::Stays);
                continue;
            };
            let again = self.column(at, chunk, new, &mut |what| tell(format!("{name}: {what}")));
            let again = again.map_err(|error| bad(format!("{name}: {error}")))?;
            group.columns.push(Fate::New(Box::new(again)));
        }
        let mut sorted = meta.list(4).filter_map(|by| by.int(1));
        let has_other = |column: i64| {
            let mut set = events.values().flat_map(|event| &event.set);
            set.any(|set| i64::try_from(set.column) == Ok(column))
        };
        group.is_mixed = meta.has(4) && (added > 0 || sorted.any(has_other));
        if group.is_mixed {
            tell("nothing says any more that its rows are sorted".into());
        }
        Ok(group)
    }

    /// Writes a column again, in the way that it was.
    fn column(
        &self,
        at: usize,
        chunk: &Struct,
        held: Held,
        tell: &mut dyn FnMut(String),
    ) -> Result<Again, Error> {
        let mut found = ways(self.file, chunk, self.footer)?;
        if let Some(page) = found.wrong {
            return Err(bad(format!(
                "refused: the checksum of page {page} is not that of its bytes: its values are \
                 not sure"
            )));
        }
        found.told.drain(..).for_each(&mut *tell);
        let (leaf, order) = (&self.schema.leaves[at], self.orders[at].as_ref());
        let (pages, older) = (&found.pages, &found.older);
        let mut written = pages::write(&held.shape, &held.values, leaf, order, pages, older)?;
        written.told.drain(..).for_each(&mut *tell);
        Ok(Again {
            held,
            found,
            written,
        })
    }

    /// The parts of the file that are written again or taken out, and those
    /// that stay.
    fn moves<'g>(&self, groups: &'g [Group], end: usize) -> Result<Moves<'g>, Error> {
        let (mut edits, mut kept) = (Vec::new(), Vec::new());
        for (at, group) in groups.iter().enumerate() {
            for (column, chunk) in group.meta.list(1).enumerate() {
                let of_column = |error: Error| {
                    let name = &self.schema.leaves[column].name;
                    bad(format!("row group {at}: {name}: {error}"))
                };
                let file = self.file;
                let pages = moves::pages(file, chunk).map_err(of_column)?;
                let filter = moves::filter(file, chunk).map_err(of_column)?;
                let out: &[u8] = &[];
                match group.columns.get(column) {
                    Some(Fate::Stays) => kept.extend([pages].into_iter().chain(filter)),
                    Some(Fate::New(again)) => {
                        edits.push((pages, &again.written.bytes[..]));
                        edits.extend(filter.map(|filter| (filter, out)));
                    }
                    None => {
                        let gone = [pages].into_iter().chain(filter);
                        edits.extend(gone.filter(|part| !part.is_empty()).map(|part| (part, out)));
                    }
                }
                for id in [4, 6] {
                    let index = moves::index(file, chunk, id).map_err(of_column)?;
                    edits.extend(index.map(|index| (index, out)));
                }
            }
        }
        Moves::new(edits, kept, end)
    }

    /// A column as it is said again, whose bytes stay.
    fn stays(&self, chunk: &Struct, moves: &Moves) -> Result<Placed, Error> {
        let mut said = chunk.clone();
        said.keep(|id| !(4..=7).contains(&id));
        if let Some(meta) = chunk.structure(3) {
            let mut meta = meta.clone();
            for id in [9, 10, 11, 14] {
                moves.shift(&mut meta, id);
            }
            said = said.with_struct(3, meta);
        }
        let of = |id| moves::index(self.file, chunk, id);
        let places = of(4)?.map(|place| {
            thrift::structure(&self.file[place], |places, _| {
                let mut places = Struct::of(&places)?;
                let shifted = places.list(1).map(|page| {
                    let mut page = page.clone();
                    moves.shift(&mut page, 1);
                    page
                });
                let shifted = shifted.collect();
                places = places.with_structs(1, shifted);
                Ok(places)
            })
        });
        Ok(Placed {
            chunk: said,
            bounds: of(6)?.map(|place| self.file[place].to_vec()),
            places: places.transpose()?,
            told: Vec::new(),
        })
    }

    /// A column as it is said again, that was written again. What was said of
    /// its values and is not said any more is told.
    fn renewed(
        &self,
        at: usize,
        chunk: &Struct,
        again: &Again,
        moves: &Moves,
        tell: &mut dyn FnMut(String),
    ) -> Result<Placed, Error> {
        let (Again { found, written, .. }, order) = (again, self.orders[at].as_ref());
        let start = moves.starts(&written.bytes);
        let (pages, older) = (&found.pages, &found.older);
        let mut placed = Placed::new(written, chunk, start, order, pages, older);
        placed.chunk.keep(|id| matches!(id, 1..=3));
        let none = Struct::default();
        let mut lost = |what: &str, old: &Struct, new: &Struct, named: &[(i64, &str)]| {
            let lost = old.ids().filter(|id| !new.has(*id)).filter_map(|id| {
                let named = named.iter().find(|(known, _)| *known == id);
                match named {
                    Some((_, "")) => None,
                    Some((_, name)) => Some(name.to_string()),
                    None => Some(format!("the field {id} of {what}")),
                }
            });
            let lost: Vec<String> = lost.collect();
            if !lost.is_empty() {
                tell(format!("left out: {}", lost.join(", ")));
            }
        };
        // How many places are at each level says nothing when there is one.
        let of_levels = |mut of: Struct, ids: [i64; 2], pages: usize| {
            for id in ids {
                let is_one = matches!(of.get(id), Some(Tree::List(_, all)) if all.len() <= pages);
                of.keep(|other| other != id || !is_one);
            }
            of
        };
        // The page index is told of when it is written.
        let index = [(4, ""), (5, ""), (6, ""), (7, "")];
        lost("its chunk", chunk, &placed.chunk, &index);
        let old = chunk.structure(3).unwrap_or(&none);
        let new = placed.chunk.structure(3).unwrap_or(&none);
        let named = [
            (10, "its page of index"),
            (11, ""),
            (12, "what its values are between"),
            (14, "its Bloom filter"),
            (15, ""),
            (16, ""),
        ];
        lost("its metadata", old, new, &named);
        let of = |of: &Struct, id: i64| of.structure(id).cloned().unwrap_or_default();
        let named = [
            (1, "the greatest of its values in the oldest field for it"),
            (2, "the least of its values in the oldest field for it"),
            (4, "how many different values it has"),
            (5, "the greatest of its values"),
            (6, "the least of its values"),
            (7, ""),
            (8, ""),
        ];
        let mut statistics = of(old, 12);
        if again.held.values.is_empty() {
            // Of no value, there is nothing to say.
            statistics.keep(|id| !matches!(id, 1 | 2 | 5..=8));
        }
        lost("its statistics", &statistics, &of(new, 12), &named);
        let named = [
            (1, "how many bytes its values are"),
            (2, "how many of its values start each list"),
            (3, "how many of its values are at each level"),
        ];
        let sizes = of_levels(of(old, 16), [2, 3], 1);
        lost("its sizes", &sizes, &of(new, 16), &named);
        let parse = |bytes: &[u8]| thrift::structure(bytes, |fields, _| Struct::of(&fields));
        let bounds = moves::index(self.file, chunk, 6)?;
        if let (Some(old), Some(new)) = (bounds, &placed.bounds) {
            let old = parse(&self.file[old])?;
            let pages = match old.get(1) {
                Some(Tree::List(_, pages)) => pages.len(),
                _ => 0,
            };
            let old = of_levels(old, [6, 7], pages);
            lost("its page index", &old, &parse(new)?, &[]);
        }
        Ok(placed)
    }

    /// What the footer says of a row group again, but for where its page
    /// index is. `start` is where its first page goes.
    fn describe(&self, group: &Group, placed: &[Placed], start: Option<usize>) -> Struct {
        let mut meta = group.meta.clone();
        let sum = |id: i64| {
            let of = |chunk: &Struct| chunk.structure(3).and_then(|meta| meta.int(id));
            let new = placed.iter().filter_map(|placed| of(&placed.chunk));
            let old = group.meta.list(1).filter_map(of);
            new.fold(0i64, i64::saturating_add)
                .saturating_sub(old.fold(0i64, i64::saturating_add))
        };
        for (id, size) in [(2, 6), (6, 7)] {
            if let Some(old) = meta.int(id) {
                meta.set(id, I64, Tree::Int(old.saturating_add(sum(size))));
            }
        }
        meta.set(3, I64, Tree::Int(group.rows as i64));
        if let Some(start) = start.filter(|_| meta.int(5).is_some_and(|start| start > 0)) {
            meta.set(5, I64, Tree::Int(start as i64));
        }
        let is_mixed = group.is_mixed;
        meta.keep(|id| id != 4 || !is_mixed);
        meta
    }

    /// The whole file again. `new` are the columns of its first row group,
    /// when it had none.
    fn write(
        &self,
        groups: &[Group],
        new: Option<&[Held]>,
        end: usize,
        told: &mut Told,
    ) -> Result<Vec<u8>, Error> {
        let moves = self.moves(groups, end)?;
        let nameless = moves.nameless();
        if nameless > 0 {
            told.tell(
                None,
                format!("{nameless} bytes that nothing says the place of are kept as they are"),
            );
        }
        let (mut placed, mut metas) = (Vec::new(), Vec::new());
        for (at, group) in groups
            .iter()
            .enumerate()
            .filter(|(_, group)| !group.is_removed)
        {
            let mut columns = Vec::new();
            let mut copies = 0;
            for ((column, chunk), fate) in group.meta.list(1).enumerate().zip(&group.columns) {
                let name = &self.schema.leaves[column].name;
                let mut tell = |what: String| told.tell(Some(at), format!("{name}: {what}"));
                let one = match fate {
                    Fate::Stays => self.stays(chunk, &moves),
                    Fate::New(again) => self.renewed(column, chunk, again, &moves, &mut tell),
                };
                let mut one =
                    one.map_err(|error| bad(format!("row group {at}: {name}: {error}")))?;
                // Where the metadata of a column are outside of the footer,
                // they say the places that were.
                let old = chunk.int(2).unwrap_or(0);
                let pages = moves::pages(self.file, chunk)?;
                let first = chunk_start(&one.chunk);
                let has_moved = one.chunk.get(3) != chunk.get(3);
                if let (Ok(at), Some(first)) = (usize::try_from(old), first)
                    && at > 0
                    && (has_moved || moves.stays(at) != at)
                {
                    let to = match pages.contains(&at) {
                        true => first,
                        false => {
                            copies += 1;
                            0
                        }
                    };
                    one.chunk.set(2, I64, Tree::Int(to));
                }
                columns.push(one);
            }
            if copies > 0 {
                let what = format!(
                    "the footer says no more where there is a copy of what it says of {copies} \
                     columns"
                );
                told.tell(Some(at), what);
            }
            let first = columns.first().and_then(|one| chunk_start(&one.chunk));
            let start = first.and_then(|first| usize::try_from(first).ok());
            metas.push(self.describe(group, &columns, start));
            placed.push(columns);
        }
        let mut out = Part {
            start: 0,
            bytes: moves.apply(self.file),
        };
        let mut fresh = None;
        if let Some(held) = new {
            let held: Vec<_> = held
                .iter()
                .map(|held| (&held.shape, &held.values))
                .collect();
            let pages = Pages::default();
            let ways = vec![&pages; held.len()];
            let start = out.at();
            let rows = held.first().map_or(0, |(shape, _)| shape.rows());
            fresh = Some((start, rows));
            let mut made = columns(self.schema, self.orders, &held, &ways, &mut out)?;
            for (column, name) in made.iter_mut().zip(self.schema.columns()) {
                for what in column.told.drain(..) {
                    told.tell(Some(0), format!("{name}: {what}"));
                }
            }
            placed.push(made);
        }
        index(&mut placed, &mut out);
        let fresh = fresh.zip(placed.pop_if(|_| fresh.is_some()));
        let is_numbered = self.footer.list(4).any(|group| group.has(7));
        let all = metas.into_iter().zip(placed).enumerate();
        let all = all.map(|(at, (meta, columns))| {
            let chunks = columns.into_iter().map(|one| one.chunk).collect();
            let mut meta = meta.with_structs(1, chunks);
            if is_numbered && meta.has(7) {
                match i16::try_from(at) {
                    Ok(at) => meta.set(7, I16, Tree::Int(at.into())),
                    Err(_) => meta.keep(|id| id != 7),
                }
            }
            meta
        });
        let fresh = fresh.map(|((start, rows), columns)| describe(columns, start, rows));
        let mut footer = self.footer.clone();
        footer = footer.with_structs(4, all.chain(fresh).collect());
        let rows = |footer: &Struct| {
            let rows = footer.list(4).filter_map(|group| group.int(3));
            rows.fold(0i64, i64::saturating_add)
        };
        let (said, were, are) = (footer.int(3), rows(self.footer), rows(&footer));
        if let Some(said) = said.filter(|said| *said != were) {
            told.tell(
                None,
                format!("the footer said {said} rows, and its row groups {were}: it says {are}"),
            );
        }
        footer.set(3, I64, Tree::Int(are));
        let mut bytes = out.bytes;
        close(&footer, &mut bytes)?;
        match super::footer(&bytes[..])? == footer {
            true => Ok(bytes),
            false => Err(other("the footer")),
        }
    }

    /// Holds a file to be this one with what changes: the columns that were
    /// written again are read, and the parts of the others are where the
    /// footer and the page index say that they are.
    fn again(&self, groups: &[Group], new: Option<&[Held]>, file: &[u8]) -> Result<(), Error> {
        let left: Vec<&Group> = groups.iter().filter(|group| !group.is_removed).collect();
        let footer = footer(file)?;
        let held = |group: usize, column: usize| match left.get(group) {
            Some(group) => match &group.columns[column] {
                Fate::Stays => None,
                Fate::New(again) => Some(&again.held),
            },
            None => new.map(|new| &new[column]),
        };
        let read = chosen(file, |group, column| held(group, column).is_some())?;
        if read.len() != left.len() + usize::from(new.is_some()) {
            return Err(other("row groups"));
        }
        for group in &read {
            for column in &group.columns {
                let leaf = &self.schema.leaves[column.index];
                let held = held(group.index, column.index);
                let held = held.ok_or_else(|| other(&leaf.name))?;
                same(leaf, column, &held.shape, &held.values)?;
            }
        }
        for (old, new) in left.iter().zip(footer.list(4)) {
            let both = old.meta.list(1).zip(new.list(1)).zip(&old.columns);
            for (at, ((old, new), fate)) in both.enumerate() {
                if matches!(fate, Fate::Stays)
                    && Copied::of(self.file, old)? != Copied::of(file, new)?
                {
                    return Err(other(&self.schema.leaves[at].name));
                }
            }
        }
        Ok(())
    }
}

/// What a column that is copied has, wherever it is in its file.
#[derive(PartialEq)]
struct Copied<'f> {
    pages: &'f [u8],
    filter: Option<&'f [u8]>,
    /// How far each page is from the first one, by the page index.
    places: Vec<Option<i64>>,
}

impl Copied<'_> {
    fn of<'f>(file: &'f [u8], chunk: &Struct) -> Result<Copied<'f>, Error> {
        let pages = moves::pages(file, chunk)?;
        let start = pages.start as i64;
        let places = match moves::index(file, chunk, 4)? {
            None => Vec::new(),
            Some(index) => thrift::structure(&file[index], |index, _| {
                let far = |page: &Struct| page.int(1)?.checked_sub(start);
                Ok(Struct::of(&index)?.list(1).map(far).collect())
            })?,
        };
        Ok(Copied {
            pages: &file[pages],
            filter: moves::filter(file, chunk)?.map(|filter| &file[filter]),
            places,
        })
    }
}

/// Where the pages of a column start.
fn chunk_start(chunk: &Struct) -> Option<i64> {
    let meta = chunk.structure(3)?;
    Some(super::chunk::first(meta.int(9)?, meta.int(11)))
}

/// Writes a file again with what changes. The schema stays, and so do the
/// metadata that the footer has under names, the row groups, the columns that
/// nothing changes in, and the way in which each of the others is written:
/// its codec, its encoding, the version of its pages, their size, whether
/// they have statistics, checksums and an index.
///
/// A row is added to the row group of the one before which it stands. A row
/// group that is left without a row is removed. What is said of the values
/// of a column that is written again, and that cannot be told from them, is
/// left out, as its Bloom filter, and is told.
///
/// The columns that nothing changes in are not read, but for the checksums of
/// their pages: one that is wrong stays, and is told.
///
/// Without a change, the file is given as it is. With some, what it gives is
/// read again before it is given.
pub fn change(file: &[u8], changes: &Changes) -> Result<File, Error> {
    changed(file, changes, |_| ())
}

/// The same. `fault` is what a test does to the bytes before they are read
/// again.
fn changed(file: &[u8], changes: &Changes, fault: impl FnOnce(&mut [u8])) -> Result<File, Error> {
    let (start, _) = last(file)?;
    let footer = footer(file)?;
    if footer.has(8) {
        return Err(bad("refused: an encrypted file"));
    }
    let schema = Schema::from(footer.list(2).cloned().collect())?;
    let rows = footer.list(4).map(|group| {
        if group.list(1).any(|chunk| chunk.has(1)) {
            return Err(bad("refused: a chunk kept in another file"));
        }
        let rows = group.int(3).and_then(|rows| usize::try_from(rows).ok());
        let rows = rows.filter(|rows| *rows <= MOST_VALUES);
        rows.ok_or_else(|| bad("refused: a row group of too many rows"))
    });
    let rows = rows.collect::<Result<Vec<usize>, Error>>()?;
    let events = events(changes, &rows, &schema)?;
    let orders = orders(&schema, Some(&footer));
    let old = Old {
        file,
        footer: &footer,
        schema: &schema,
        orders: &orders,
    };
    let wanted: Vec<Vec<bool>> = events
        .iter()
        .map(|events| wanted(&schema, events))
        .collect();
    let read = chosen(file, |group, column| wanted[group][column])?;
    let (mut told, mut groups, mut first) = (Told::default(), Vec::new(), 0);
    for (((meta, rows), read), events) in footer.list(4).zip(rows).zip(read).zip(&events) {
        let at = read.index;
        let mut tell = |what: String| told.tell(Some(at), what);
        let group = old.group((meta, rows, first), read, events, &mut tell);
        groups.push(group.map_err(|error| bad(format!("row group {at}: {error}")))?);
        first += rows;
    }
    // What is left are the rows of a file that had none.
    let new = events.get(groups.len());
    let new = new
        .map(|events| added(&schema, events, &mut told))
        .transpose()?;
    let stays = |fate: &Fate| matches!(fate, Fate::Stays);
    let is_same = |group: &Group| !group.is_removed && group.columns.iter().all(stays);
    if groups.iter().all(is_same) && new.is_none() {
        return Ok(File {
            bytes: file.to_vec(),
            told: told.lines(),
        });
    }
    if events.iter().any(moves) && footer.has(5) {
        let names = footer.list(5).map(|one| match one.get(1) {
            Some(Tree::Binary(name)) => String::from_utf8_lossy(name).into_owned(),
            _ => String::new(),
        });
        let names = names.collect::<Vec<_>>().join(", ");
        told.tell(
            None,
            format!(
                "rows come or go, and what the footer says under names stays as it is: {names}"
            ),
        );
    }
    let mut bytes = old.write(&groups, new.as_deref(), start as usize, &mut told)?;
    fault(&mut bytes);
    old.again(&groups, new.as_deref(), &bytes)?;
    Ok(File {
        bytes,
        told: told.lines(),
    })
}

/// The columns of the first rows of a file.
fn added(schema: &Schema, events: &Events, told: &mut Told) -> Result<Vec<Held>, Error> {
    let leaves = schema.leaves.iter().enumerate();
    let columns = leaves.map(|(at, leaf)| made(schema, at, &Held::none(leaf)?, events, 0));
    let mut columns = columns.collect::<Result<Vec<Held>, Error>>()?;
    let shapes = columns.iter_mut().map(|held| Some(&mut held.shape));
    let mut shapes: Vec<_> = shapes.collect();
    let mut tell = |what: String| told.tell(Some(0), what);
    settle(&schema.groups, &schema.leaves, &mut shapes, true, &mut tell)?;
    Ok(columns)
}

#[cfg(test)]
mod tests {
    use super::super::values::Values;
    use super::super::{Column, Field, Physical, Settings, write};
    use super::*;

    const HOLE: &[u8] = b"a hole";

    /// A file of two columns whose footer is changed, with bytes before it
    /// that nothing says the place of, at the place that is given.
    fn file(edit: impl Fn(&mut Struct, usize)) -> Vec<u8> {
        let schema = Schema::new(&[
            Field::column("a", Physical::Int32),
            Field::column("b", Physical::Int32),
        ]);
        let schema = schema.unwrap();
        let column = |index, name| {
            let values = Values::Int32((0..100).collect());
            Column::new(index, name, None, values)
        };
        let columns = vec![column(0, "a"), column(1, "b")];
        let groups = [RowGroup { index: 0, columns }];
        let file = write(&schema, &groups, &Settings::default()).unwrap().bytes;
        let mut footer = footer(&file[..]).unwrap();
        let (start, _) = last(&file[..]).unwrap();
        let mut file = [&file[..start as usize], HOLE].concat();
        edit(&mut footer, start as usize);
        close(&footer, &mut file).unwrap();
        file
    }

    /// Changes the row group of a footer, and each of its columns.
    fn group(footer: &mut Struct, edit: impl Fn(&mut Struct), chunk: impl Fn(&mut Struct)) {
        let mut group = footer.list(4).next().unwrap().clone();
        let chunks = group.list(1).cloned().map(|mut one| {
            chunk(&mut one);
            one
        });
        let chunks = chunks.collect();
        group = group.with_structs(1, chunks);
        edit(&mut group);
        *footer = std::mem::take(footer).with_structs(4, vec![group]);
    }

    fn set(row: usize) -> Changes {
        Changes {
            set: vec![Set {
                row,
                column: 1,
                at: vec![],
                to: Cell::Int32(-1),
            }],
            ..Changes::default()
        }
    }

    #[test]
    fn what_a_footer_says_that_nothing_here_writes_is_kept_or_told() {
        let file = file(|footer, end| {
            footer.set(3, I64, Tree::Int(7));
            footer.set(99, I64, Tree::Int(1));
            group(
                footer,
                |group| group.set(98, I64, Tree::Int(2)),
                |chunk| {
                    chunk.set(2, I64, Tree::Int(end as i64));
                    chunk.set(97, I64, Tree::Int(3));
                    let mut meta = chunk.structure(3).unwrap().clone();
                    meta.set(96, I64, Tree::Int(4));
                    let known = meta.structure(12).unwrap().clone();
                    let known = known.with_long(4, 100).with_long(95, 5);
                    let known = known.with_bytes(1, [99, 0, 0, 0]);
                    *chunk = std::mem::take(chunk).with_struct(3, meta.with_struct(12, known));
                },
            );
        });
        let made = change(&file, &set(5)).unwrap();
        let mut told = vec![
            "6 bytes that nothing says the place of are kept as they are",
            "row group 0: b: left out: the field 97 of its chunk",
            "row group 0: b: left out: the field 96 of its metadata",
            "row group 0: b: left out: how many different values it has, the field 95 of its \
             statistics",
            "row group 0: the footer says no more where there is a copy of what it says of 2 \
             columns",
            "the footer said 7 rows, and its row groups 100: it says 100",
        ];
        assert_eq!(made.told, told);
        let again = footer(&made.bytes[..]).unwrap();
        assert_eq!((again.int(3), again.int(99)), (Some(100), Some(1)));
        let group = again.list(4).next().unwrap();
        assert_eq!(group.int(98), Some(2));
        let chunks: Vec<&Struct> = group.list(1).collect();
        assert_eq!([chunks[0].int(97), chunks[1].int(97)], [Some(3), None]);
        assert_eq!([chunks[0].int(2), chunks[1].int(2)], [Some(0), Some(0)]);
        let of = |chunk: &Struct| chunk.structure(3)?.structure(12)?.int(4);
        assert_eq!([of(chunks[0]), of(chunks[1])], [Some(100), None]);
        assert!(made.bytes.windows(HOLE.len()).any(|bytes| bytes == HOLE));
        // What was told once is not there any more.
        told.truncate(1);
        assert_eq!(change(&made.bytes, &set(6)).unwrap().told, told);
    }

    /// A column that was written again is read, and the bytes of one that
    /// was copied are compared.
    #[test]
    fn a_changed_file_that_does_not_have_its_values_is_not_given() {
        let file = file(|_, _| {});
        // The pages of the two columns, and the last byte of each.
        let ends = |file: &[u8]| {
            let footer = footer(file).unwrap();
            let chunks = footer.list(4).next().unwrap().list(1);
            let ends = chunks.map(|chunk| moves::pages(file, chunk).unwrap().end - 1);
            ends.collect::<Vec<usize>>()
        };
        for (column, name) in [(0, "a"), (1, "b")] {
            let fault = |bytes: &mut [u8]| bytes[ends(bytes)[column]] ^= 1;
            let error = changed(&file, &set(5), fault).unwrap_err().0;
            let why = "what is read again is not what was written: no file is given";
            assert_eq!(error, format!("{name}: {why}"));
        }
        assert!(changed(&file, &set(5), |_| ()).is_ok());
    }

    /// A codec that is not written, which may be one that is not read.
    #[test]
    fn a_column_that_is_not_looked_at_is_told() {
        let file = file(|footer, _| {
            let codec = |chunk: &mut Struct| {
                let mut meta = chunk.structure(3).unwrap().clone();
                if meta.int(9) == Some(4) {
                    meta.set(4, super::super::tree::I32, Tree::Int(4));
                }
                *chunk = std::mem::take(chunk).with_struct(3, meta);
            };
            group(footer, |_| {}, codec);
        });
        let why = "row group 0: a: its pages are copied as they are: its checksums were not \
                   looked at: the codec 4, which is not written";
        let made = change(&file, &set(5)).unwrap();
        assert!(made.told.iter().any(|told| told == why), "{:?}", made.told);
        let of_a = Changes {
            set: vec![Set {
                column: 0,
                ..set(5).set[0].clone()
            }],
            ..Changes::default()
        };
        assert!(change(&file, &of_a).is_err());
    }

    #[test]
    fn a_file_whose_parts_are_not_where_they_can_be_is_refused() {
        type Edit = fn(&mut Struct, usize);
        fn meta(footer: &mut Struct, edit: impl Fn(&mut Struct)) {
            let of_chunk = |chunk: &mut Struct| {
                let mut meta = chunk.structure(3).unwrap().clone();
                edit(&mut meta);
                *chunk = std::mem::take(chunk).with_struct(3, meta);
            };
            group(footer, |_| {}, of_chunk);
        }
        let cases: [(Edit, &str); 6] = [
            (
                // Both columns are the same bytes.
                |footer, _| meta(footer, |meta| meta.set(9, I64, Tree::Int(4))),
                "refused: the bytes from 4 to",
            ),
            (
                |footer, end| meta(footer, |meta| meta.set(14, I64, Tree::Int(end as i64 + 99))),
                "row group 0: a: ",
            ),
            (
                |footer, _| {
                    let shift = |chunk: &mut Struct| {
                        chunk.set(7, super::super::tree::I32, Tree::Int(1 << 20));
                    };
                    group(footer, |_| {}, shift);
                },
                "row group 0: a: 1048576 bytes at ",
            ),
            (
                |footer, _| {
                    let cut = |chunk: &mut Struct| chunk.keep(|id| id != 7);
                    group(footer, |_| {}, cut);
                },
                "row group 0: a: a part of its page index without its place or its length",
            ),
            (
                |footer, _| {
                    let away = |chunk: &mut Struct| {
                        *chunk = std::mem::take(chunk).with_bytes(1, &b"other"[..]);
                    };
                    group(footer, |_| {}, away);
                },
                "refused: a chunk kept in another file",
            ),
            (
                |footer, _| *footer = std::mem::take(footer).with_struct(8, Struct::default()),
                "refused: an encrypted file",
            ),
        ];
        for (edit, why) in cases {
            let error = change(&file(edit), &set(5)).unwrap_err().0;
            assert!(error.starts_with(why), "{error}\n{why}");
        }
    }
}
