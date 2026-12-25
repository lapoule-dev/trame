//! Files written from columns: they are read as what was written, here and by
//! the `parquet` crate, with the statistics that it gives to the same values.

use bytes::Bytes;
use parquet::basic::{ConvertedType, LogicalType, TimeUnit, Type};
use parquet::file::metadata::{PageIndexPolicy, ParquetMetaData, ParquetMetaDataReader};
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::record::Field as Item;
use trame_cli::parquet::{
    Codec, Column, Dictionaries, Encoding, Field, File, List, Logical, Pages, Physical, RowGroup,
    Schema, Selection, Settings, Unit, Values, extract, write,
};
use trame_testing::drawn::{Choices, drawn};

use crate::common::{self, reference, table};

const CODECS: [Codec; 6] = [
    Codec::None,
    Codec::Snappy,
    Codec::Gzip,
    Codec::Zstd,
    Codec::Lz4,
    Codec::Lz4Raw,
];

/// Ways to write a column of this type.
fn pages(c: &mut Choices, values: &Values, fixed: bool) -> Pages {
    use Encoding::{Delta, DeltaLengths, DeltaPrefixes, Plain, Rle, Split};
    let encodings: &[Encoding] = match values {
        Values::Boolean(_) => &[Plain, Rle],
        Values::Int32(_) | Values::Int64(_) => &[Plain, Delta, Split],
        Values::Int96(_) => &[Plain],
        Values::Float(_) | Values::Double(_) => &[Plain, Split],
        _ if fixed => &[Plain, DeltaPrefixes, Split],
        _ => &[Plain, DeltaLengths, DeltaPrefixes],
    };
    let asked = [
        Dictionaries::Never,
        Dictionaries::Shorter,
        Dictionaries::Always,
    ];
    // Booleans have none.
    let asked = match values {
        Values::Boolean(_) => &asked[..2],
        _ => &asked,
    };
    Pages {
        codec: c.pick(&CODECS),
        encoding: c.pick(encodings),
        dictionary: c.pick(asked),
        // Past it, the pages of a column are no longer of places.
        dictionary_bytes: c.pick(&[1 << 20, 16, 0]),
        version_two: c.one_in(2),
        rows: c.pick(&[20_000, 1, 5, 64]),
        bytes: c.pick(&[1 << 20, 0, 40]),
        statistics: !c.one_in(4),
        page_statistics: c.one_in(2),
        index: !c.one_in(4),
        checksums: c.one_in(2),
    }
}

fn settings(c: &mut Choices, schema: &Schema, group: &RowGroup, fixed: &[bool]) -> Settings {
    let names = schema.columns().zip(&group.columns).zip(fixed);
    Settings {
        columns: names
            .map(|((name, column), fixed)| (name.into(), pages(c, &column.values, *fixed)))
            .collect(),
        ..Settings::default()
    }
}

#[test]
fn what_is_written_is_read_as_what_it_was_made_of() {
    drawn(60, 3000, |c| {
        let table = table(c);
        let first = table.write(common::properties(c, &table));
        let all = Selection::default();
        let groups = extract(&first[..], &all).unwrap();
        let schema = Schema::of(&first[..]).unwrap();
        let fixed: Vec<bool> = table.kinds.iter().map(common::Kind::is_fixed).collect();
        let settings = settings(c, &schema, &groups[0], &fixed);
        let what = || format!("{table:?}\n{settings:?}");
        match write(&schema, &groups, &settings) {
            Ok(File { bytes: file, .. }) => {
                assert_eq!(extract(&file[..], &all).unwrap(), groups, "{}", what());
                let expected = common::extract(&first, &all).unwrap();
                assert_eq!(reference(&table, &file, &all), expected, "{}", what());
            }
            Err(error) => panic!("{error}\n{}", what()),
        }
    });
}

pub fn metadata(file: &[u8]) -> ParquetMetaData {
    let reader = ParquetMetaDataReader::new().with_page_index_policy(PageIndexPolicy::Required);
    let bytes = Bytes::copy_from_slice(file);
    reader.parse_and_finish(&bytes).unwrap()
}

/// The bounds, the nulls and the levels of each column and of each of its
/// pages, and the rows that start them. The crate says that floats are in the
/// total order of IEEE 754, where a zero is told from the other: here they
/// are not. Dates of 96 bits have no order that a file says of its columns
/// in the same way.
#[test]
fn the_statistics_and_the_index_are_those_of_the_parquet_crate() {
    drawn(60, 3000, |c| {
        let table = table(c);
        let rows = c.pick(&[20_000, 1, 5, 64]);
        let properties = parquet::file::properties::WriterProperties::builder()
            .set_data_page_row_count_limit(rows)
            .set_write_batch_size(1)
            .build();
        let theirs = table.write(properties.into());
        let groups = extract(&theirs[..], &Selection::default()).unwrap();
        let schema = Schema::of(&theirs[..]).unwrap();
        let settings = Settings {
            pages: Pages {
                rows,
                ..Pages::default()
            },
            ..Settings::default()
        };
        let ours = metadata(&write(&schema, &groups, &settings).unwrap().bytes);
        let theirs = metadata(&theirs);
        for (at, group) in theirs.row_groups().iter().enumerate() {
            for (column, theirs_of) in group.columns().iter().enumerate() {
                let ours_of = ours.row_group(at).column(column);
                let physical = table.kinds[column].physical;
                if physical == Type::INT96 {
                    let bounds = ours_of.statistics().map(|of| of.min_bytes_opt());
                    assert_eq!(bounds, Some(None));
                    continue;
                }
                let floats = matches!(physical, Type::FLOAT | Type::DOUBLE);
                let what = format!("{table:?}\n{rows} rows, column {column}, group {at}");
                let known = |of: &parquet::file::metadata::ColumnChunkMetaData| {
                    let of = of.statistics().unwrap();
                    let bounds = [of.min_bytes_opt(), of.max_bytes_opt()];
                    let bounds = bounds.map(|bound| {
                        let mut bound = bound?.to_vec();
                        if floats && *bound == *(-0f64).to_le_bytes().split_at(8 - bound.len()).1 {
                            bound.fill(0);
                        }
                        Some(bound)
                    });
                    (bounds, of.null_count_opt())
                };
                assert_eq!(known(ours_of), known(theirs_of), "{what}");
                let index = |of: &ParquetMetaData| {
                    let index = of.page_index_for_row_group(at);
                    let places = index.offset_index(column).unwrap();
                    let rows = places.page_locations().iter();
                    let rows: Vec<i64> = rows.map(|page| page.first_row_index).collect();
                    let sizes = places.unencoded_byte_array_data_bytes();
                    let index = format!("{:?}", index.column_index(column));
                    (rows, sizes.cloned(), index.replace("-0.0", "0.0"))
                };
                assert_eq!(index(&ours), index(&theirs), "{what}");
            }
        }
    });
}

/// What stands in a field of a row.
#[derive(Clone, Debug)]
enum Node {
    Null,
    Value(i64),
    Group(Vec<Node>),
    List(Vec<Node>),
}

/// How often a field is there, and the fields that it holds, if it is a group.
#[derive(Clone, Debug)]
struct Shape {
    often: Often,
    holds: Vec<Shape>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Often {
    Once,
    AtMostOnce,
    AnyTimes,
}

fn shape(c: &mut Choices, depth: usize) -> Shape {
    let count = if depth == 0 { 0 } else { c.below(4) };
    Shape {
        often: c.pick(&[Often::AtMostOnce, Often::AnyTimes, Often::Once]),
        holds: (0..count).map(|_| shape(c, depth - 1)).collect(),
    }
}

fn node(c: &mut Choices, shape: &Shape) -> Node {
    let one = |c: &mut Choices| match shape.holds.is_empty() {
        true => Node::Value(c.below(5) as i64),
        false => Node::Group(shape.holds.iter().map(|held| node(c, held)).collect()),
    };
    match shape.often {
        Often::AtMostOnce if c.one_in(3) => Node::Null,
        Often::AnyTimes => {
            let count = c.pick(&[0, 1, 3]);
            Node::List((0..count).map(|_| one(c)).collect())
        }
        _ => one(c),
    }
}

fn field(name: String, shape: &Shape) -> Field {
    let field = match shape.holds.is_empty() {
        true => Field::column(name, Physical::Int64),
        false => Field::group(name.clone(), fields(&shape.holds)),
    };
    match shape.often {
        Often::Once => field,
        Often::AtMostOnce => field.optional(),
        Often::AnyTimes => field.repeated(),
    }
}

fn fields(shapes: &[Shape]) -> Vec<Field> {
    let named = shapes.iter().enumerate();
    named
        .map(|(at, shape)| field(format!("f{at}"), shape))
        .collect()
}

/// The fields that lead to each column, and the place of each in what holds
/// it.
fn columns(shapes: &[Shape], path: &[(usize, Often)], out: &mut Vec<Vec<(usize, Often)>>) {
    for (at, shape) in shapes.iter().enumerate() {
        let path = [path, &[(at, shape.often)]].concat();
        match shape.holds.is_empty() {
            true => out.push(path),
            false => columns(&shape.holds, &path, out),
        }
    }
}

/// Adds what a column has under a group of a row. `level` is that of the
/// group, and `depth` how many lists it is in.
fn shred(group: &[Node], path: &[(usize, Often)], level: u8, depth: usize, out: &mut Column) {
    let ((at, often), path) = path.split_first().unwrap();
    let held = |node: &Node, level: u8, depth: usize, out: &mut Column| match node {
        Node::Group(group) => shred(group, path, level, depth, out),
        Node::Value(value) => {
            let Values::Int64(all) = &mut out.values else {
                panic!("numbers");
            };
            all.push(*value);
            out.present.get_or_insert_default().push(true);
            out.reached[depth].push(level);
        }
        node => panic!("{node:?}"),
    };
    match &group[*at] {
        Node::Null => {
            match out.lists.get_mut(depth) {
                Some(list) => {
                    list.present.push(false);
                    list.ends.push(list.ends.last().copied().unwrap_or(0));
                }
                None => out.present.get_or_insert_default().push(false),
            }
            out.reached[depth].push(level);
        }
        Node::List(nodes) => {
            for node in nodes {
                held(node, level + 1, depth + 1, out);
            }
            out.reached[depth].push(level);
            let end = out.reached[depth + 1].len();
            out.lists[depth].present.push(true);
            out.lists[depth].ends.push(end);
        }
        node => held(node, level + u8::from(*often != Often::Once), depth, out),
    }
}

/// A column of these rows.
fn column(index: usize, path: &[(usize, Often)], rows: &[Vec<Node>]) -> Column {
    let names: Vec<String> = path.iter().map(|(at, _)| format!("f{at}")).collect();
    let lists = path.iter().filter(|(_, often)| *often == Often::AnyTimes);
    let lists = lists.count();
    let mut column = Column::new(index, &names.join("."), None, Values::Int64(vec![]));
    column.lists = vec![List::default(); lists];
    column.reached = vec![vec![]; lists + 1];
    for row in rows {
        shred(row, path, 0, 0, &mut column);
    }
    // Levels say more only where several of what holds a value may be missing,
    // from one list to the next.
    let mut maybe = vec![0; lists + 1];
    let mut depth = 0;
    for (_, often) in path {
        match often {
            Often::Once => {}
            Often::AtMostOnce => maybe[depth] += 1,
            Often::AnyTimes => depth += 1,
        }
    }
    for (levels, maybe) in column.reached.iter_mut().zip(&maybe) {
        if *maybe < 2 {
            levels.clear();
        }
    }
    if column.reached.iter().all(Vec::is_empty) {
        column.reached.clear();
    }
    column.present = match maybe[lists] {
        0 => None,
        _ => Some(column.present.unwrap_or_default()),
    };
    column
}

/// Whether the `parquet` crate reads this.
fn is(item: &Item, node: &Node) -> bool {
    match (item, node) {
        (Item::Null, Node::Null) => true,
        (Item::Long(one), Node::Value(other)) => one == other,
        (Item::Group(row), Node::Group(nodes)) => {
            let items = row.get_column_iter().map(|(_, item)| item);
            row.len() == nodes.len() && items.zip(nodes).all(|(item, node)| is(item, node))
        }
        (Item::ListInternal(items), Node::List(nodes)) => {
            let items = items.elements();
            items.len() == nodes.len() && items.iter().zip(nodes).all(|(item, node)| is(item, node))
        }
        _ => false,
    }
}

#[test]
fn groups_that_hold_several_columns_are_there_where_they_were() {
    drawn(150, 2000, |c| {
        let count = 1 + c.below(3);
        let shapes: Vec<Shape> = (0..count).map(|_| shape(c, 3)).collect();
        let rows: Vec<Vec<Node>> = (0..c.pick(&[1, 0, 4, 20]))
            .map(|_| shapes.iter().map(|shape| node(c, shape)).collect())
            .collect();
        let schema = Schema::new(&fields(&shapes)).unwrap();
        let mut paths = Vec::new();
        columns(&shapes, &[], &mut paths);
        let paths = paths.iter().enumerate();
        let columns: Vec<Column> = paths.map(|(at, path)| column(at, path, &rows)).collect();
        let mut groups = vec![RowGroup { index: 0, columns }];
        let what = format!("{shapes:?}\n{rows:?}");
        let settings = Settings {
            pages: pages(c, &Values::Int64(vec![]), false),
            ..Settings::default()
        };
        let write = |groups: &[RowGroup]| match write(&schema, groups, &settings) {
            Ok(file) => file,
            Err(error) => panic!("{error}\n{what}"),
        };
        let File { bytes: file, .. } = write(&groups);
        let read = extract(&file[..], &Selection::default()).unwrap();
        assert_eq!(read, groups, "{what}");
        let reader = SerializedFileReader::new(Bytes::from(file)).unwrap();
        let read = reader.get_row_iter(None).unwrap();
        let read = read.map(|row| Item::Group(row.unwrap()));
        let read: Vec<Item> = read.collect();
        assert_eq!(read.len(), rows.len(), "{what}");
        for (item, row) in read.iter().zip(&rows) {
            assert!(is(item, &Node::Group(row.clone())), "{item:?}\n{what}");
        }
        // Columns that do not say which group is missing are written too: a
        // group is there when something in it is.
        for column in &mut groups[0].columns {
            column.reached.clear();
        }
        let File { bytes: file, .. } = write(&groups);
        let mut read = extract(&file[..], &Selection::default()).unwrap();
        for column in &mut read[0].columns {
            column.reached.clear();
        }
        assert_eq!(read, groups, "{what}");
        let reader = SerializedFileReader::new(Bytes::from(file)).unwrap();
        assert_eq!(reader.get_row_iter(None).unwrap().count(), rows.len());
    });
}

#[test]
fn a_schema_says_what_its_values_mean() {
    use Physical::{Bytes, Double, Fixed, Int32, Int64};
    let timestamp = |utc, unit| Logical::Timestamp { utc, unit };
    let cases = [
        (
            Bytes,
            Logical::String,
            LogicalType::String,
            ConvertedType::UTF8,
        ),
        (Bytes, Logical::Enum, LogicalType::Enum, ConvertedType::ENUM),
        (Bytes, Logical::Json, LogicalType::Json, ConvertedType::JSON),
        (Bytes, Logical::Bson, LogicalType::Bson, ConvertedType::BSON),
        (Int32, Logical::Date, LogicalType::Date, ConvertedType::DATE),
        (
            Fixed(5),
            Logical::Decimal {
                precision: 11,
                scale: 2,
            },
            LogicalType::decimal(2, 11),
            ConvertedType::DECIMAL,
        ),
        (
            Int32,
            Logical::Time {
                utc: false,
                unit: Unit::Millis,
            },
            LogicalType::time(false, TimeUnit::MILLIS),
            ConvertedType::TIME_MILLIS,
        ),
        (
            Int64,
            timestamp(true, Unit::Millis),
            LogicalType::timestamp(true, TimeUnit::MILLIS),
            ConvertedType::TIMESTAMP_MILLIS,
        ),
        (
            Int64,
            timestamp(true, Unit::Micros),
            LogicalType::timestamp(true, TimeUnit::MICROS),
            ConvertedType::TIMESTAMP_MICROS,
        ),
        (
            Int64,
            timestamp(false, Unit::Nanos),
            LogicalType::timestamp(false, TimeUnit::NANOS),
            ConvertedType::NONE,
        ),
        (
            Int32,
            Logical::Integer {
                bits: 8,
                signed: true,
            },
            LogicalType::integer(8, true),
            ConvertedType::INT_8,
        ),
        (
            Int64,
            Logical::Integer {
                bits: 64,
                signed: false,
            },
            LogicalType::integer(64, false),
            ConvertedType::UINT_64,
        ),
        (
            Double,
            Logical::Unknown,
            LogicalType::Unknown,
            ConvertedType::NONE,
        ),
        (
            Fixed(16),
            Logical::Uuid,
            LogicalType::Uuid,
            ConvertedType::NONE,
        ),
        (
            Fixed(2),
            Logical::Float16,
            LogicalType::Float16,
            ConvertedType::NONE,
        ),
    ];
    let field = |at: usize| Field::column(format!("c{at}"), cases[at].0).means(cases[at].1);
    let mut all: Vec<Field> = (0..cases.len()).map(field).collect();
    all[3] = all[3].clone().id(7);
    let text = Field::column("x", Bytes).means(Logical::String).optional();
    all.push(Field::list("tags", text).optional());
    let schema = Schema::new(&all).unwrap();
    let settings = Settings {
        metadata: vec![("weft".into(), Some("warp".into())), ("none".into(), None)],
        ..Settings::default()
    };
    let file = write(&schema, &[], &settings).unwrap().bytes;
    let meta = metadata_alone(&file);
    let schema = meta.file_metadata().schema_descr();
    for (at, (_, _, logical, converted)) in cases.iter().enumerate() {
        let column = schema.column(at);
        assert_eq!(column.logical_type_ref(), Some(logical), "column {at}");
        assert_eq!(column.converted_type(), *converted, "column {at}");
    }
    assert_eq!(schema.column(3).self_type().get_basic_info().id(), 7);
    let list = schema.column(cases.len());
    assert_eq!(list.path().string(), "tags.list.element");
    assert_eq!((list.max_def_level(), list.max_rep_level()), (3, 1));
    let root = schema.root_schema().get_fields().last().unwrap().clone();
    assert_eq!(
        root.get_basic_info().logical_type_ref(),
        Some(&LogicalType::List)
    );
    let said = meta.file_metadata().key_value_metadata().unwrap();
    let said: Vec<_> = (said.iter())
        .map(|one| (&one.key[..], one.value.as_deref()))
        .collect();
    assert_eq!(said, [("weft", Some("warp")), ("none", None)]);
    // What is of another type is refused, by the name of its column.
    let of = |field: Field| Schema::new(&[field]).err().map(|error| error.0);
    let bad = [
        (
            Field::column("a", Double).means(Logical::Date),
            "a: Date is not said of values of the type Double",
        ),
        (
            Field::group("g", vec![Field::column("a", Int32)]).means(Logical::Uuid),
            "g: Uuid is not said of a group",
        ),
        (Field::group("g", vec![]), "g: a group that holds nothing"),
        (Field::column("a", Fixed(0)), "a: bytes of no length"),
        (
            Field::group(
                "g",
                vec![Field::column("a", Int32), Field::column("a", Int64)],
            ),
            "g: two fields named a",
        ),
        (
            Field::column("a", Int32).means(Logical::Decimal {
                precision: 10,
                scale: 0,
            }),
            "a: Decimal { precision: 10, scale: 0 } is not said of values of the type Int32",
        ),
    ];
    for (field, why) in bad {
        assert_eq!(of(field).as_deref(), Some(why));
    }
}

/// The metadata of a file that has no page index, for it has no page.
fn metadata_alone(file: &[u8]) -> ParquetMetaData {
    let reader = SerializedFileReader::new(Bytes::copy_from_slice(file)).unwrap();
    reader.metadata().clone()
}

/// What is no column of the schema is refused, and what is told says where.
#[test]
fn columns_that_do_not_agree_are_refused() {
    let schema = Schema::new(&[
        Field::column("a", Physical::Int32),
        Field::group(
            "g",
            vec![
                Field::column("b", Physical::Int32),
                Field::column("c", Physical::Fixed(2)).optional(),
            ],
        )
        .optional(),
        Field::group(
            "l",
            vec![
                Field::column("d", Physical::Int32),
                Field::column("e", Physical::Bytes).means(Logical::String),
            ],
        )
        .repeated(),
    ])
    .unwrap();
    let list = |ends: &[usize]| List {
        present: vec![true; ends.len()],
        ends: ends.to_vec(),
    };
    let numbers = |numbers: &[i32]| Values::Int32(numbers.to_vec());
    let of = || {
        let mut d = Column::new(3, "l.d", None, numbers(&[7, 8]));
        let mut e = Column::new(4, "l.e", None, Values::text(["x", "\u{e9}"]));
        d.lists = vec![list(&[0, 2])];
        e.lists = vec![list(&[0, 2])];
        vec![
            Column::new(0, "a", None, numbers(&[1, 2])),
            Column::new(1, "g.b", Some(vec![false, true]), numbers(&[3])),
            Column::new(2, "g.c", Some(vec![false; 2]), Values::bytes([[0; 0]; 0])),
            d,
            e,
        ]
    };
    let made = |columns| {
        write(
            &schema,
            &[RowGroup { index: 0, columns }],
            &Settings::default(),
        )
    };
    made(of()).unwrap();
    type Break = fn(&mut Vec<Column>);
    let cases: [(Break, &str); 20] = [
        (|all| drop(all.pop()), "4 columns, and the schema has 5"),
        (
            |all| all.swap(1, 2),
            "column 2, g.c, where the schema has 1, g.b",
        ),
        (
            |all| all[1].name = "b".into(),
            "column 1, b, where the schema has 1, g.b",
        ),
        (
            |all| all[0].values = Values::Int64(vec![1, 2]),
            "a: values of INT64, and the schema says INT32",
        ),
        (
            |all| all[4].values = Values::bytes(["x", "y"]),
            "l.e: values of bytes, and the schema says text",
        ),
        (
            |all| all[0].present = Some(vec![true, false]),
            "a: place 1: nothing is there, and the schema says that something is",
        ),
        (
            |all| all[1].present = Some(vec![true; 3]),
            "g.b: 3 rows, where there are 2",
        ),
        (
            |all| all[1].present = Some(vec![true; 2]),
            "g.b: 1 values, and it says that 2 are there",
        ),
        (
            |all| all[3].values = Values::Int32(vec![7]),
            "l.d: 1 elements, where there are 2",
        ),
        (
            |all| all[3].lists.clear(),
            "l.d: it is in 0 lists, and the schema says 1",
        ),
        (
            |all| all[3].lists[0].ends = vec![2, 1],
            "l.d: list 1, from 2 to 1, ends before it starts",
        ),
        (
            |all| all[3].lists[0].present = vec![true, false],
            "l.d: place 1: nothing is there, and the schema says that something is",
        ),
        (
            |all| all[3].lists[0].ends = vec![1, 2],
            "l.d and l.e are both in l, and have 1 and 0 elements in list 0",
        ),
        (
            |all| {
                all[2].present = Some(vec![true, false]);
                all[2].values = Values::bytes(["no"]);
            },
            "g is there in row 0 by g.c, and is not by g.b",
        ),
        (
            |all| all[2].reached = vec![vec![1, 1]],
            "g is there in row 0 by g.c, and is not by g.b",
        ),
        (
            |all| {
                all[2].present = Some(vec![false, true]);
                all[2].values = Values::bytes(["yes"]);
            },
            "g.c: value 0 has 3 bytes, and the schema says 2",
        ),
        (
            |all| all[2].reached = vec![vec![0, 2]],
            "g.c: place 1 is missing, and its level is 2 of 2",
        ),
        (
            |all| all[2].reached = vec![vec![0]],
            "g.c: 1 levels, where there are 2",
        ),
        (
            |all| all[2].reached = vec![vec![]; 2],
            "g.c: levels at 2 depths, and the schema says 1",
        ),
        (
            |all| {
                all[4].values = Values::Text {
                    ends: vec![1, 3],
                    all: "\u{e9}x".into(),
                }
            },
            "l.e: value 0 ends within a character",
        ),
    ];
    for (change, why) in cases {
        let mut columns = of();
        change(&mut columns);
        let why = format!("row group 0: {why}");
        assert_eq!(made(columns).err().map(|error| error.0), Some(why));
    }
    let of_settings = |settings, index| {
        let columns = of();
        let group = RowGroup { index, columns };
        write(&schema, &[group], &settings).unwrap_err().0
    };
    let pages = |change: fn(&mut Pages)| {
        let mut pages = Pages::default();
        change(&mut pages);
        pages
    };
    let named = |name: &str| (name.to_string(), Pages::default());
    let cases = [
        (
            vec![named("b")],
            Pages::default(),
            "the schema has no column b",
        ),
        (
            vec![named("a"), named("a")],
            Pages::default(),
            "a: it is said twice how it is written",
        ),
        (
            vec![],
            pages(|pages| pages.encoding = Encoding::Delta),
            "row group 0: g.c: the encoding Delta is not for values of its type",
        ),
    ];
    for (columns, pages, why) in cases {
        let settings = Settings {
            columns,
            pages,
            ..Settings::default()
        };
        assert_eq!(of_settings(settings, 0), why);
    }
    let why = "row group 0: it is given as the row group 3";
    assert_eq!(of_settings(Settings::default(), 3), why);
}

/// A value that the schema leaves no room for is refused, and so is a
/// dictionary of booleans.
#[test]
fn what_the_schema_says_of_a_value_holds() {
    let int = |bits, signed| Logical::Integer { bits, signed };
    let time = |unit| Logical::Time { utc: true, unit };
    let decimal = Logical::Decimal {
        precision: 2,
        scale: 0,
    };
    let (day, longs) = (86_400_000, |all: &[i64]| Values::Int64(all.to_vec()));
    let ints = |all: &[i32]| Values::Int32(all.to_vec());
    // Values that it has room for, then one that it has none for.
    let cases = [
        (
            int(8, true),
            ints(&[-128, 127]),
            ints(&[-129]),
            "-129 is not from -128 to 127",
        ),
        (
            int(8, false),
            ints(&[0, 255]),
            ints(&[-1]),
            "-1 is not from 0 to 255",
        ),
        (
            int(16, true),
            ints(&[-32768, 32767]),
            ints(&[32768]),
            "32768 is not from -32768 to 32767",
        ),
        (
            int(16, false),
            ints(&[65535]),
            ints(&[65536]),
            "65536 is not from 0 to 65535",
        ),
        (
            decimal,
            ints(&[99, -99]),
            ints(&[100]),
            "100 is not from -99 to 99",
        ),
        (
            time(Unit::Millis),
            ints(&[0]),
            ints(&[86_400_000]),
            "86400000 is not from 0 to 86399999",
        ),
        (
            time(Unit::Nanos),
            longs(&[day * 1_000_000 - 1]),
            longs(&[-1]),
            "-1 is not from 0 to 86399999999999",
        ),
        (
            decimal,
            Values::bytes([b"\x63"]),
            Values::bytes([b"\x64"]),
            "64 is not a decimal of 2 digits",
        ),
    ];
    let made = |field: Field, values: Values| {
        let schema = Schema::new(&[field]).unwrap();
        let columns = vec![Column::new(0, "a", None, values)];
        write(
            &schema,
            &[RowGroup { index: 0, columns }],
            &Settings::default(),
        )
    };
    for (logical, fits, does_not, why) in cases {
        let physical = match &fits {
            Values::Int32(_) => Physical::Int32,
            Values::Int64(_) => Physical::Int64,
            _ => Physical::Bytes,
        };
        let field = || Field::column("a", physical).means(logical);
        assert_eq!(made(field(), fits).unwrap().told, [""; 0]);
        let error = made(field(), does_not).unwrap_err();
        assert_eq!(error.0, format!("row group 0: a: value 0: {why}"));
    }
    let schema = Schema::new(&[Field::column("a", Physical::Boolean)]).unwrap();
    let columns = vec![Column::new(0, "a", None, Values::Boolean(vec![true]))];
    let settings = Settings {
        pages: Pages {
            dictionary: Dictionaries::Always,
            ..Pages::default()
        },
        ..Settings::default()
    };
    let error = write(&schema, &[RowGroup { index: 0, columns }], &settings).unwrap_err();
    let why = "row group 0: a: booleans have no dictionary, and one is asked for";
    assert_eq!(error.0, why);
}

/// What was asked for and is not in the file is told, and what nothing said
/// and was chosen.
#[test]
fn what_a_file_does_not_have_is_told() {
    let long = |count| Values::bytes([vec![7; count]]);
    let nan = || Values::Double(vec![f64::NAN]);
    let always = Pages {
        dictionary: Dictionaries::Always,
        dictionary_bytes: 8,
        rows: 1,
        ..Pages::default()
    };
    let no_index = Pages {
        index: false,
        ..Pages::default()
    };
    let none = Pages {
        statistics: false,
        ..no_index.clone()
    };
    let decimal = Logical::Decimal {
        precision: 4000,
        scale: 0,
    };
    let int96 = || Values::Int96(vec![[0; 12]]);
    let plain = |physical| Field::column("a", physical);
    use Physical::{Bytes, Double, Int64, Int96};
    let no_order = "a: its type has no order: nothing says what its values are between";
    let cases = [
        (plain(Int64), Values::Int64(vec![1]), Pages::default(), None),
        (plain(Int96), int96(), Pages::default(), Some(no_order)),
        (plain(Int96), int96(), no_index.clone(), Some(no_order)),
        (plain(Int96), int96(), none, None),
        (plain(Bytes), long(64), Pages::default(), None),
        (
            plain(Bytes),
            long(65),
            Pages::default(),
            Some("a: its statistics have the first 64 bytes of values that are longer"),
        ),
        (
            plain(Bytes).means(Logical::Bson),
            long(4097),
            Pages::default(),
            Some("a: values of more than 4096 bytes: nothing says what they are between"),
        ),
        (
            plain(Double),
            nan(),
            Pages::default(),
            Some(
                "a: a page has values that are all no number: nothing says what its pages are \
                 between",
            ),
        ),
        (plain(Double), nan(), no_index, None),
        (
            plain(Int64),
            Values::Int64(vec![1, 1, 2]),
            always,
            Some("a: its dictionary is full at 8 bytes: 1 pages of 3 have their values in Plain"),
        ),
        (plain(Bytes).means(decimal), long(9), Pages::default(), None),
    ];
    for (field, values, pages, told) in cases {
        let schema = Schema::new(&[field]).unwrap();
        let settings = Settings {
            pages,
            ..Settings::default()
        };
        let group = |index| RowGroup {
            index,
            columns: vec![Column::new(0, "a", None, values.clone())],
        };
        let file = |groups: &[RowGroup]| write(&schema, groups, &settings).unwrap().told;
        let told: Vec<&str> = told.into_iter().collect();
        let line = |of: &str| -> Vec<String> {
            told.iter()
                .map(|told| format!("row group {of}: {told}"))
                .collect()
        };
        assert_eq!(file(&[group(0)]), line("0"));
        assert_eq!(file(&[group(0), group(1)]), line("0 and another one"));
        let three = [group(0), group(1), group(2)];
        assert_eq!(file(&three), line("0 and 2 others"));
    }
    // A group that may be missing, and that nothing says is.
    let held = Field::column("a", Physical::Int64).optional();
    let schema = Schema::new(&[Field::group("g", vec![held]).optional()]).unwrap();
    let one = |reached: &[u8]| {
        let present = Some(vec![false, true, false]);
        let mut column = Column::new(0, "g.a", present, Values::Int64(vec![5]));
        column
            .reached
            .extend((!reached.is_empty()).then(|| reached.to_vec()));
        let columns = vec![column];
        let settings = Settings {
            unread: reached.is_empty(),
            ..Settings::default()
        };
        write(&schema, &[RowGroup { index: 0, columns }], &settings).unwrap()
    };
    let expected = [
        "row group 0: g: nothing says whether it is there in 2 places where nothing in it is: \
         it is null",
        "it was not read again: nothing says that it has its values",
    ];
    assert_eq!(one(&[]).told, expected);
    assert_eq!(one(&[0, 2, 1]).told, [""; 0]);
    let read = |file: File| extract(&file.bytes[..], &Selection::default()).unwrap();
    assert_eq!(read(one(&[]))[0].columns[0].reached, [[0, 2, 0]]);
    assert_eq!(read(one(&[0, 2, 1]))[0].columns[0].reached, [[0, 2, 1]]);
}
