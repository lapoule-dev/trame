//! Files with other values and other rows: they have those that they are
//! given and all the others, for the `parquet` crate too, and what does not
//! change is where it was in them.

use std::collections::BTreeMap;
use std::sync::Arc;

use parquet::basic::{Compression, Repetition};
use parquet::file::metadata::{KeyValue, ParquetMetaData, SortingColumn};
use parquet::file::properties::{BloomFilterPosition, WriterProperties};
use trame_cli::parquet::{
    Added, Cell, Changes, Codec, Column, Dictionaries, Encoding, Field, File, Logical, Pages,
    Physical, Schema, Selection, Set, Settings, Values, change, write,
};
use trame_testing::drawn::{Choices, drawn};

use crate::common::{self, Kind, Table, Value, properties, reference, table, value};
use crate::writing::metadata;

fn cell(value: &Value) -> Cell {
    match value {
        Value::Null => Cell::Null,
        Value::Boolean(value) => Cell::Boolean(*value),
        Value::Int32(value) => Cell::Int32(*value),
        Value::Int64(value) => Cell::Int64(*value),
        Value::Int96(value) => Cell::Int96(*value),
        Value::Float(value) => Cell::Float(*value),
        Value::Double(value) => Cell::Double(*value),
        Value::Bytes(value) => Cell::Bytes(value.clone()),
        Value::Text(value) => Cell::Text(value.clone()),
        Value::List(all) => Cell::List(all.iter().map(cell).collect()),
    }
}

/// Another value for a place in this one, which is changed: its place in the
/// lists, and what is there.
fn other(c: &mut Choices, kind: &Kind, path: &[Repetition], of: &mut Value) -> (Vec<usize>, Value) {
    if let Value::List(all) = of
        && !all.is_empty()
        && !c.one_in(4)
    {
        let nth = c.below(all.len());
        let list = path.iter().position(|one| *one == Repetition::REPEATED);
        let path = &path[list.unwrap() + 1..];
        let (mut at, to) = other(c, kind, path, &mut all[nth]);
        at.insert(0, nth);
        return (at, to);
    }
    *of = value(c, kind, path);
    (Vec::new(), of.clone())
}

/// Changes that are drawn, and the rows that a file has with them, by row
/// group.
fn changes(c: &mut Choices, table: &Table) -> (Changes, Vec<Vec<Vec<Value>>>) {
    let mut changes = Changes::default();
    let count = |group: &Vec<Vec<Value>>| group[0].len();
    let rows: usize = table.groups.iter().map(count).sum();
    // The rows before each one, and at the end.
    let mut before: BTreeMap<usize, Vec<Vec<Value>>> = BTreeMap::new();
    let mut set: BTreeMap<(usize, usize), Vec<Vec<usize>>> = BTreeMap::new();
    let mut groups = table.groups.clone();
    let place = |row: usize| {
        let (mut group, mut at) = (0, row);
        while at >= count(&table.groups[group]) {
            at -= count(&table.groups[group]);
            group += 1;
        }
        (group, at)
    };
    for _ in 0..c.pick(&[1, 0, 2, 9]) {
        let (row, column) = (c.below(rows), c.below(table.kinds.len()));
        let (group, at) = place(row);
        let of = &mut groups[group][column][at];
        let mut new = of.clone();
        let kind = &table.kinds[column];
        let (within, to) = other(c, kind, &kind.path, &mut new);
        let there = set.entry((row, column)).or_default();
        // One is not in another.
        if there
            .iter()
            .any(|at| at.first() == within.first() || at.is_empty())
            || (within.is_empty() && !there.is_empty())
        {
            continue;
        }
        *of = new;
        there.push(within.clone());
        changes.set.push(Set {
            row,
            column,
            at: within,
            to: cell(&to),
        });
    }
    let some = c.pick(&[0, 1, 3]);
    for _ in 0..some {
        let at = c.below(rows + 1);
        let row = |c: &mut Choices| {
            let kinds = table.kinds.iter();
            kinds
                .map(|kind| value(c, kind, &kind.path))
                .collect::<Vec<Value>>()
        };
        let new: Vec<_> = (0..1 + c.below(3)).map(|_| row(c)).collect();
        changes.added.push(Added {
            before: at,
            rows: new
                .iter()
                .map(|row| row.iter().map(cell).collect())
                .collect(),
        });
        before.entry(at).or_default().extend(new);
    }
    let removed: Vec<usize> = match c.pick(&[0, 1, 2]) {
        0 => vec![],
        1 => (0..3).map(|_| c.below(rows)).collect(),
        // A whole row group.
        _ => {
            let group = c.below(table.groups.len());
            let first: usize = table.groups[..group].iter().map(count).sum();
            (first..first + count(&table.groups[group])).collect()
        }
    };
    for row in removed {
        let is_set = changes.set.iter().any(|set| set.row == row);
        if !is_set && !changes.removed.contains(&row) {
            changes.removed.push(row);
        }
    }
    let mut first = 0;
    let last = groups.len() - 1;
    let new = groups.iter().enumerate().map(|(nth, group)| {
        let mut columns: Vec<Vec<Value>> = vec![Vec::new(); group.len()];
        let mut add = |row: &mut dyn Iterator<Item = &Value>| {
            for (column, value) in columns.iter_mut().zip(row) {
                column.push(value.clone());
            }
        };
        let rows = count(group);
        for at in 0..rows + usize::from(nth == last) {
            for row in before.get(&(first + at)).into_iter().flatten() {
                add(&mut row.iter());
            }
            if at < rows && !changes.removed.contains(&(first + at)) {
                add(&mut group.iter().map(|column| &column[at]));
            }
        }
        first += rows;
        columns
    });
    let new: Vec<_> = new.filter(|group| count(group) > 0).collect();
    (changes, new)
}

/// The bytes of the pages of a column.
fn pages<'f>(file: &'f [u8], of: &ParquetMetaData, group: usize, column: usize) -> &'f [u8] {
    let (start, length) = of.row_group(group).column(column).byte_range();
    &file[start as usize..(start + length) as usize]
}

#[test]
fn a_file_that_changes_has_the_rows_that_it_is_given_and_the_others() {
    let all = Selection::default();
    drawn(300, 1200, |c| {
        let table = table(c);
        let file = table.write(properties(c, &table));
        let (changes, groups) = changes(c, &table);
        let what = || format!("{table:?}\n{changes:?}");
        let made = change(&file, &changes).unwrap_or_else(|error| panic!("{error}\n{}", what()));
        let made = made.bytes;
        let expected = Table {
            kinds: table.kinds.clone(),
            groups,
        };
        let read = common::extract(&made, &all).unwrap();
        let of = read.iter().map(|group| {
            let columns = group.columns.iter();
            columns.map(|column| column.values.clone()).collect()
        });
        assert_eq!(of.collect::<Vec<Vec<_>>>(), expected.groups, "{}", what());
        assert_eq!(read, reference(&expected, &made, &all), "{}", what());
        // The same columns are there where nothing changes, and the others
        // are as they were in all but their values.
        let (old, new) = (metadata(&file), metadata(&made));
        if !changes.removed.is_empty() || !changes.added.is_empty() {
            return;
        }
        let mut first = 0;
        for (nth, group) in table.groups.iter().enumerate() {
            for column in 0..table.kinds.len() {
                let [was, is] = [&old, &new].map(|of| of.row_group(nth).column(column));
                let rows = first..first + group[0].len();
                let mut set = changes.set.iter();
                match set.any(|set| set.column == column && rows.contains(&set.row)) {
                    false => assert_eq!(
                        pages(&file, &old, nth, column),
                        pages(&made, &new, nth, column),
                    ),
                    true => {
                        assert_eq!(was.compression(), is.compression());
                        assert_eq!(was.statistics().is_some(), is.statistics().is_some());
                    }
                }
            }
            first += group[0].len();
        }
        if changes.set.is_empty() {
            assert_eq!(made, file);
        }
    });
}

/// A file of three columns and of two row groups of two rows.
fn small() -> (Schema, Vec<u8>) {
    let schema = Schema::new(&[
        Field::column("city", Physical::Bytes).means(Logical::String),
        Field::column("price", Physical::Int32)
            .means(Logical::Integer {
                bits: 16,
                signed: true,
            })
            .optional(),
        Field::group(
            "g",
            vec![
                Field::column("a", Physical::Int64).optional(),
                Field::column("b", Physical::Int64).repeated(),
            ],
        )
        .optional(),
    ])
    .unwrap();
    let group = |index, cities: [&str; 2], price: i32| {
        let list = |ends: &[usize]| trame_cli::parquet::List {
            present: vec![true; 2],
            ends: ends.to_vec(),
        };
        let mut b = Column::new(3, "g.b", None, Values::Int64(vec![7, 8, 9]));
        b.lists = vec![list(&[2, 3])];
        let present = Some(vec![true, false]);
        trame_cli::parquet::RowGroup {
            index,
            columns: vec![
                Column::new(0, "city", None, Values::text(cities)),
                Column::new(1, "price", present.clone(), Values::Int32(vec![price])),
                Column::new(2, "g.a", present, Values::Int64(vec![5])),
                b,
            ],
        }
    };
    let groups = [
        group(0, ["Lyon", "Troyes"], 12),
        group(1, ["Roanne", "Lyon"], 13),
    ];
    let settings = Settings {
        metadata: vec![("pandas".into(), Some("{}".into()))],
        pages: Pages {
            checksums: true,
            ..Pages::default()
        },
        ..Settings::default()
    };
    let file = write(&schema, &groups, &settings).unwrap();
    assert_eq!(file.told, [""; 0]);
    (schema, file.bytes)
}

fn set(row: usize, column: usize, at: &[usize], to: Cell) -> Set {
    Set {
        row,
        column,
        at: at.to_vec(),
        to,
    }
}

#[test]
fn changes_that_a_file_cannot_take_are_refused() {
    let (_, file) = small();
    assert_eq!(change(&file, &Changes::default()).unwrap().bytes, file);
    let sets = |all: &[Set]| Changes {
        set: all.to_vec(),
        ..Changes::default()
    };
    let null = || Cell::Null;
    let text = |text: &str| Cell::Text(text.into());
    let long = Cell::Int64;
    let added = |before, row: Vec<Cell>| Changes {
        added: vec![Added {
            before,
            rows: vec![row],
        }],
        ..Changes::default()
    };
    let removed = |rows: &[usize]| Changes {
        removed: rows.to_vec(),
        ..Changes::default()
    };
    let row = |city, b| vec![city, null(), null(), Cell::List(b)];
    let cases = [
        (
            sets(&[set(4, 0, &[], text("a"))]),
            "no row 4: the file has 4",
        ),
        (
            sets(&[set(0, 4, &[], null())]),
            "no column 4: the file has 4",
        ),
        (
            sets(&[set(3, 0, &[], null())]),
            "row group 1: [3].city: null is given, and the schema says that something is there",
        ),
        (
            sets(&[set(3, 0, &[], long(1))]),
            "row group 1: [3].city: INT64 is given, and the schema says text",
        ),
        (
            sets(&[set(3, 1, &[], Cell::Int32(40_000))]),
            "row group 1: [3].price: 40000 is not from -32768 to 32767",
        ),
        (
            sets(&[set(3, 0, &[0], text("a"))]),
            "row group 1: [3].city: it is no list",
        ),
        (
            sets(&[set(1, 3, &[], long(1))]),
            "row group 0: [1].g.b: INT64 is given, and the schema says a list",
        ),
        (
            sets(&[set(1, 3, &[], Cell::List(vec![long(1), text("a")]))]),
            "row group 0: [1].g.b[1]: text is given, and the schema says INT64",
        ),
        (
            sets(&[set(1, 3, &[1], long(1))]),
            "row group 0: [1].g.b[1]: the list has 1 elements",
        ),
        (
            sets(&[set(1, 3, &[0], null())]),
            "row group 0: [1].g.b[0]: null is given, and the schema says that something is there",
        ),
        (
            sets(&[set(1, 3, &[0, 0], long(1))]),
            "row group 0: [1].g.b[0]: it is no list",
        ),
        (
            sets(&[set(1, 1, &[], null()), set(1, 1, &[], null())]),
            "[1].price is changed twice",
        ),
        (
            sets(&[set(1, 3, &[0], long(1)), set(1, 3, &[], Cell::List(vec![]))]),
            "[1].g.b[0] and [1].g.b are changed, and one holds the other",
        ),
        (removed(&[4]), "no row 4: the file has 4"),
        (removed(&[1, 1]), "row 1 is removed twice"),
        (
            Changes {
                removed: vec![1],
                ..sets(&[set(1, 1, &[], null())])
            },
            "[1].price: it is changed, and its row is removed",
        ),
        (added(5, vec![]), "no row 5: the file has 4"),
        (
            added(4, vec![null()]),
            "row 0 added before 4: 1 values, and the file has 4 columns",
        ),
        (
            added(2, row(null(), vec![])),
            "row group 1: row 0 added before 2, city: null is given, and the schema says that \
             something is there",
        ),
        (
            added(2, row(text(""), vec![null()])),
            "row group 1: row 0 added before 2, g.b[0]: null is given, and the schema says that \
             something is there",
        ),
    ];
    for (changes, why) in cases {
        let error = change(&file, &changes).err().map(|error| error.0);
        assert_eq!(error.as_deref(), Some(why));
    }
    // A page that is not what its checksum says is copied, and no value is
    // taken from it.
    let mut wrong = file.clone();
    let (start, length) = metadata(&file).row_group(0).column(1).byte_range();
    wrong[(start + length) as usize - 1] ^= 1;
    let why = "row group 0: price: its pages are copied as they are: the checksum of page 0 is \
               not that of its bytes";
    let same = change(&wrong, &sets(&[set(1, 1, &[], null())])).unwrap();
    assert_eq!((same.told, same.bytes == wrong), (vec![why.into()], true));
    let made = change(&wrong, &sets(&[set(1, 0, &[], text("a"))])).unwrap();
    assert_eq!(made.told, [why]);
    let error = change(&wrong, &sets(&[set(1, 1, &[], Cell::Int32(1))])).unwrap_err();
    let why = "row group 0: price: refused: the checksum of page 0 is not that of its bytes: \
               its values are not sure";
    assert_eq!(error.0, why);
}

#[test]
fn what_a_file_loses_when_it_changes_is_told() {
    let (schema, file) = small();
    let told = |file: &[u8], changes: Changes| change(file, &changes).unwrap().told;
    let sets = |all: &[Set]| Changes {
        set: all.to_vec(),
        ..Changes::default()
    };
    let removed = |rows: &[usize]| Changes {
        removed: rows.to_vec(),
        ..Changes::default()
    };
    let none = [""; 0];
    // Only values: nothing is lost.
    let price = || set(0, 1, &[], Cell::Int32(5));
    assert_eq!(told(&file, sets(&[price()])), none);
    let moves = "rows come or go, and what the footer says under names stays as it is: pandas";
    let gone = "row group 0: no row is left in it: it is removed";
    assert_eq!(told(&file, removed(&[0])), [moves]);
    assert_eq!(told(&file, removed(&[0, 1])), [gone, moves]);
    // Of a group that is null, nothing says so but the columns in it: here
    // `g.b` is a list, which says that it is there.
    let null = |column| set(0, column, &[], Cell::Null);
    assert_eq!(told(&file, sets(&[null(2)])), none);
    let alone =
        Schema::new(&[
            Field::group("g", vec![Field::column("a", Physical::Int64).optional()]).optional(),
        ])
        .unwrap();
    let column = Column::new(0, "g.a", Some(vec![true]), Values::Int64(vec![5]));
    let group = trame_cli::parquet::RowGroup {
        index: 0,
        columns: vec![column],
    };
    let made = write(&alone, &[group], &Settings::default()).unwrap().bytes;
    let unsaid = "row group 0: g: nothing says whether it is there in 1 places where nothing in \
                  it is: it is null";
    assert_eq!(told(&made, sets(&[null(0)])), [unsaid]);

    // No row is left, then there are some again.
    let empty = change(&file, &removed(&[0, 1, 2, 3])).unwrap().bytes;
    assert_eq!(metadata(&empty).num_row_groups(), 0);
    let row = vec![
        Cell::Text("Nantes".into()),
        Cell::Null,
        Cell::Null,
        Cell::List(vec![]),
    ];
    let added = |before| Changes {
        added: vec![Added {
            before,
            rows: vec![row.clone(), row.clone()],
        }],
        ..Changes::default()
    };
    let again = change(&empty, &added(0)).unwrap();
    assert_eq!(again.told, [moves]);
    assert_eq!(metadata(&again.bytes).file_metadata().num_rows(), 2);
    assert_eq!(schema.columns().count(), 4);
}

/// A file of the `parquet` crate that has what this one does not write.
fn rich(filters: BloomFilterPosition) -> (Table, Vec<u8>) {
    let kind = |physical| Kind {
        physical,
        text: false,
        path: vec![Repetition::REQUIRED],
    };
    let table = Table {
        kinds: vec![
            kind(parquet::basic::Type::INT32),
            kind(parquet::basic::Type::INT64),
        ],
        groups: (0..2)
            .map(|_| {
                vec![
                    (0..50).map(Value::Int32).collect(),
                    (0..50).map(|at| Value::Int64(at % 3)).collect(),
                ]
            })
            .collect(),
    };
    let sorted = SortingColumn {
        column_idx: 0,
        descending: false,
        nulls_first: false,
    };
    let properties = WriterProperties::builder()
        .set_bloom_filter_enabled(true)
        .set_bloom_filter_max_ndv(100)
        .set_bloom_filter_position(filters)
        .set_compression(Compression::SNAPPY)
        .set_sorting_columns(Some(vec![sorted]))
        .set_created_by("a writer".into())
        .set_key_value_metadata(Some(vec![KeyValue::new("k".into(), None)]))
        .set_data_page_row_count_limit(7)
        .set_write_batch_size(7);
    let file = table.write(Arc::new(properties.build()));
    (table, file)
}

/// Wherever they are: after their row group, or after all of them.
#[test]
fn filters_and_the_order_of_rows_are_lost_where_values_change() {
    filters_are_lost(BloomFilterPosition::AfterRowGroup);
    filters_are_lost(BloomFilterPosition::End);
}

fn filters_are_lost(position: BloomFilterPosition) {
    let (table, file) = rich(position);
    let count = |file: &[u8]| {
        let of = metadata(file);
        let columns = of.row_groups().iter().flat_map(|group| group.columns());
        let filters = columns.filter(|column| column.bloom_filter_offset().is_some());
        let sorted = of.row_groups().iter();
        let sorted = sorted.filter(|group| group.sorting_columns().is_some());
        (filters.count(), sorted.count())
    };
    assert_eq!(count(&file), (4, 2));
    let filters = |file: &[u8]| -> Vec<Option<Vec<u8>>> {
        let of = metadata(file);
        let columns = of.row_groups().iter().flat_map(|group| group.columns());
        let filter = |column: &parquet::file::metadata::ColumnChunkMetaData| {
            let start = column.bloom_filter_offset()? as usize;
            let length = column.bloom_filter_length().unwrap() as usize;
            Some(file[start..start + length].to_vec())
        };
        columns.map(filter).collect()
    };
    let before = filters(&file);
    let made = |changes: &Changes| {
        let File { bytes, told } = change(&file, changes).unwrap();
        for (was, is) in before.iter().zip(filters(&bytes)) {
            assert!(is.is_none() || is == *was, "a filter is not where it was");
        }
        let columns = common::extract(&bytes, &Selection::default()).unwrap();
        assert_eq!(columns, reference(&table, &bytes, &Selection::default()));
        (count(&bytes), told)
    };
    let sets = |all: &[Set]| Changes {
        set: all.to_vec(),
        ..Changes::default()
    };
    let filter = |group: usize, column: usize| {
        format!("row group {group}: c{column}: left out: its Bloom filter")
    };
    let unsorted =
        |group: usize| format!("row group {group}: nothing says any more that its rows are sorted");
    let changes = sets(&[set(1, 1, &[], Cell::Int64(9))]);
    assert_eq!(made(&changes), ((3, 2), vec![filter(0, 1)]));
    let changes = sets(&[set(51, 0, &[], Cell::Int32(9))]);
    assert_eq!(made(&changes), ((3, 1), vec![unsorted(1), filter(1, 0)]));
    // Rows that go leave the others in their order.
    let names = "rows come or go, and what the footer says under names stays as it is: k";
    let changes = Changes {
        removed: vec![3],
        ..Changes::default()
    };
    let expected = vec![names.into(), filter(0, 0), filter(0, 1)];
    assert_eq!(made(&changes), ((2, 2), expected));

    // Another file that is made to be like this one has none, and says it.
    let (settings, told) = Settings::of(&file[..]).unwrap();
    let both = |what: &str| format!("row group 0 and another one: {what}");
    let expected = [
        both("c0: its Bloom filter is not written"),
        both("c1: its Bloom filter is not written"),
        both("nothing says that its rows are sorted"),
        "the file is no longer said to be of a writer".into(),
    ];
    assert_eq!(told, expected);
    assert_eq!(settings.metadata, [("k".into(), None)]);
    let ways = settings.columns.iter().map(|(name, pages)| {
        let Pages {
            codec,
            encoding,
            dictionary,
            rows,
            index,
            ..
        } = *pages;
        (&name[..], codec, encoding, dictionary, rows, index)
    });
    let ways: Vec<_> = ways.collect();
    let way = |name| {
        (
            name,
            Codec::Snappy,
            Encoding::Plain,
            Dictionaries::Always,
            7,
            true,
        )
    };
    assert_eq!(ways, [way("c0"), way("c1")]);
}
