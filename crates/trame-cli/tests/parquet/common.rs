//! Files written by the `parquet` crate, and what it reads of them.

use std::sync::Arc;

use bytes::Bytes;
use parquet::basic::{Compression, ConvertedType, Encoding, Repetition, Type as Physical};
use parquet::column::reader::{ColumnReader, get_typed_column_reader};
use parquet::column::writer::ColumnWriter;
use parquet::data_type::*;
use parquet::file::properties::{WriterProperties, WriterPropertiesPtr, WriterVersion};
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::file::serialized_reader::ReadOptionsBuilder;
use parquet::file::writer::SerializedFileWriter;
use parquet::record::{Field, Row};
use parquet::schema::types::{ColumnPath, Type, TypePtr};
use trame_cli::parquet::{List, Selection};
use trame_testing::drawn::Choices;

/// A value that owns what it holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Boolean(bool),
    Int32(i32),
    Int64(i64),
    Int96([u8; 12]),
    Float(f32),
    Double(f64),
    Bytes(Vec<u8>),
    Text(String),
    List(Vec<Value>),
}

impl From<trame_cli::parquet::Value<'_>> for Value {
    fn from(value: trame_cli::parquet::Value) -> Value {
        use trame_cli::parquet::Value as Read;
        match value {
            Read::Null => Value::Null,
            Read::Boolean(value) => Value::Boolean(value),
            Read::Int32(value) => Value::Int32(value),
            Read::Int64(value) => Value::Int64(value),
            Read::Int96(value) => Value::Int96(*value),
            Read::Float(value) => Value::Float(value),
            Read::Double(value) => Value::Double(value),
            Read::Bytes(value) => Value::Bytes(value.to_vec()),
            Read::Text(value) => Value::Text(value.into()),
        }
    }
}

/// A column that was read: a value for each row.
#[derive(Clone, Debug, PartialEq)]
pub struct Column {
    pub index: usize,
    pub name: String,
    pub values: Vec<Value>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RowGroup {
    pub index: usize,
    pub columns: Vec<Column>,
}

/// The values of these elements of lists that hold one another.
fn nested(
    lists: &[List],
    elements: std::ops::Range<usize>,
    items: &mut impl Iterator<Item = Value>,
) -> Vec<Value> {
    let Some((list, inner)) = lists.split_first() else {
        return items.take(elements.len()).collect();
    };
    let one = |at: usize| {
        let start = if at == 0 { 0 } else { list.ends[at - 1] };
        match list.present[at] {
            true => Value::List(nested(inner, start..list.ends[at], items)),
            false => Value::Null,
        }
    };
    elements.map(one).collect()
}

/// What this crate reads of a file, row by row.
pub fn extract(
    file: &[u8],
    selection: &Selection,
) -> Result<Vec<RowGroup>, trame_cli::parquet::Error> {
    let groups = trame_cli::parquet::extract(file, selection)?.into_iter();
    let groups = groups.map(|group| RowGroup {
        index: group.index,
        columns: (group.columns.iter())
            .map(|column| {
                let mut items = column.items().map(Value::from);
                let rows = column.lists.first().map(|rows| rows.ends.len());
                let values = match rows {
                    Some(rows) => nested(&column.lists, 0..rows, &mut items),
                    None => items.by_ref().collect(),
                };
                assert_eq!(items.next(), None);
                Column {
                    index: column.index,
                    name: column.name.clone(),
                    values,
                }
            })
            .collect(),
    });
    Ok(groups.collect())
}

/// A column of a table: its type, and how often it is there.
#[derive(Clone, Debug)]
pub struct Kind {
    pub physical: Physical,
    pub text: bool,
    /// Those of the groups that hold it, the outermost first, then its own.
    pub path: Vec<Repetition>,
}

impl Kind {
    pub fn defined(&self) -> i16 {
        let more = |one: &&Repetition| **one != Repetition::REQUIRED;
        self.path.iter().filter(more).count() as i16
    }

    /// Whether its values are bytes of a length that the schema gives.
    pub fn is_fixed(&self) -> bool {
        self.physical == Physical::FIXED_LEN_BYTE_ARRAY
    }

    pub fn repeats(&self) -> bool {
        self.path.contains(&Repetition::REPEATED)
    }

    /// The names that lead to the column of this number.
    fn names(&self, index: usize) -> Vec<String> {
        let groups = (1..self.path.len()).map(|depth| format!("g{index}_{depth}"));
        groups.chain([format!("c{index}")]).collect()
    }
}

/// The length of the columns of bytes of a fixed one.
const WIDTH: usize = 3;

#[derive(Debug)]
pub struct Table {
    pub kinds: Vec<Kind>,
    /// For each row group, for each column, its values.
    pub groups: Vec<Vec<Vec<Value>>>,
}

impl Table {
    pub fn name(&self, column: usize) -> String {
        self.kinds[column].names(column).join(".")
    }

    fn schema(&self) -> TypePtr {
        let fields = self.kinds.iter().enumerate().map(|(index, kind)| {
            let names = kind.names(index);
            let mut parts = names.iter().zip(&kind.path).rev();
            let (name, repetition) = parts.next().unwrap();
            let mut leaf =
                Type::primitive_type_builder(name, kind.physical).with_repetition(*repetition);
            if kind.text {
                leaf = leaf.with_converted_type(ConvertedType::UTF8);
            }
            if kind.physical == Physical::FIXED_LEN_BYTE_ARRAY {
                leaf = leaf.with_length(WIDTH as i32);
            }
            let leaf = Arc::new(leaf.build().unwrap());
            parts.fold(leaf, |inner, (name, repetition)| {
                let group = Type::group_type_builder(name).with_repetition(*repetition);
                Arc::new(group.with_fields(vec![inner]).build().unwrap())
            })
        });
        let root = Type::group_type_builder("schema").with_fields(fields.collect());
        Arc::new(root.build().unwrap())
    }

    pub fn write(&self, properties: WriterPropertiesPtr) -> Vec<u8> {
        let mut writer = SerializedFileWriter::new(Vec::new(), self.schema(), properties).unwrap();
        for group in &self.groups {
            let mut rows = writer.next_row_group().unwrap();
            for (values, kind) in group.iter().zip(&self.kinds) {
                let mut column = rows.next_column().unwrap().unwrap();
                write(column.untyped(), kind, values);
                column.close().unwrap();
            }
            rows.close().unwrap();
        }
        writer.into_inner().unwrap()
    }
}

/// A column as the format has it: the values that are there, and the levels
/// of each place where there may be one.
#[derive(Default)]
struct Levels<'a> {
    values: Vec<&'a Value>,
    defined: Vec<i16>,
    repeats: Vec<i16>,
}

impl<'a> Levels<'a> {
    /// Adds a value, which starts an element of `depth` lists of which the
    /// first `repeat` go on.
    fn add(
        &mut self,
        value: &'a Value,
        path: &[Repetition],
        defined: i16,
        repeat: i16,
        depth: i16,
    ) {
        let turn = self.defined.len() % 2 == 1;
        let mut put = |value| {
            self.values.extend(value);
            self.defined.push(defined);
            self.repeats.push(repeat);
        };
        match (path.split_first(), value) {
            (None, value) => put(Some(value)),
            (Some((Repetition::REQUIRED, path)), _) => {
                self.add(value, path, defined, repeat, depth);
            }
            (Some((Repetition::OPTIONAL, path)), Value::Null) => {
                // It is what holds it that is null, or itself: turn by turn.
                let further = path.iter().find(|one| **one != Repetition::REQUIRED);
                match further == Some(&Repetition::OPTIONAL) && turn {
                    true => self.add(value, path, defined + 1, repeat, depth),
                    false => put(None),
                }
            }
            (Some((Repetition::OPTIONAL, path)), _) => {
                self.add(value, path, defined + 1, repeat, depth);
            }
            (Some((Repetition::REPEATED, path)), Value::List(all)) => {
                if all.is_empty() {
                    put(None);
                }
                for (at, one) in all.iter().enumerate() {
                    let repeat = if at == 0 { repeat } else { depth + 1 };
                    self.add(one, path, defined + 1, repeat, depth + 1);
                }
            }
            (Some((Repetition::REPEATED, _)), _) => panic!("no list: {value:?}"),
        }
    }
}

fn write(writer: &mut ColumnWriter, kind: &Kind, rows: &[Value]) {
    let mut all = Levels::default();
    for row in rows {
        all.add(row, &kind.path, 0, 0, 0);
    }
    let values = all.values;
    let levels = (kind.defined() > 0).then_some(&all.defined[..]);
    let repeats = kind.repeats().then_some(&all.repeats[..]);
    macro_rules! batch {
        ($writer:ident, $($pattern:pat => $value:expr),+) => {{
            let there: Vec<_> = values
                .iter()
                .filter_map(|value| match *value {
                    $($pattern => Some($value),)+
                    _ => None,
                })
                .collect();
            $writer.write_batch(&there, levels, repeats).unwrap();
        }};
    }
    match writer {
        ColumnWriter::BoolColumnWriter(w) => batch!(w, Value::Boolean(v) => *v),
        ColumnWriter::Int32ColumnWriter(w) => batch!(w, Value::Int32(v) => *v),
        ColumnWriter::Int64ColumnWriter(w) => batch!(w, Value::Int64(v) => *v),
        ColumnWriter::Int96ColumnWriter(w) => batch!(w, Value::Int96(v) => {
            let word = |at: usize| u32::from_le_bytes(v[at..at + 4].try_into().unwrap());
            Int96::from(vec![word(0), word(4), word(8)])
        }),
        ColumnWriter::FloatColumnWriter(w) => batch!(w, Value::Float(v) => *v),
        ColumnWriter::DoubleColumnWriter(w) => batch!(w, Value::Double(v) => *v),
        ColumnWriter::ByteArrayColumnWriter(w) => batch!(w,
            Value::Bytes(v) => ByteArray::from(v.clone()),
            Value::Text(v) => ByteArray::from(v.as_str())),
        ColumnWriter::FixedLenByteArrayColumnWriter(w) => {
            batch!(w, Value::Bytes(v) => FixedLenByteArray::from(v.clone()))
        }
    }
}

fn read_column<T: parquet::data_type::DataType>(
    reader: ColumnReader,
    rows: usize,
    defined: i16,
    value: impl Fn(&T::T) -> Value,
) -> Vec<Value> {
    let mut reader = get_typed_column_reader::<T>(reader);
    let (mut levels, mut values) = (Vec::new(), Vec::new());
    let mut read = 0;
    while read < rows {
        let levels = (defined > 0).then_some(&mut levels);
        let (records, _, _) = reader
            .read_records(rows - read, levels, None, &mut values)
            .unwrap();
        assert!(records > 0);
        read += records;
    }
    if defined == 0 {
        return values.iter().map(value).collect();
    }
    let mut values = values.iter();
    let one = |level: &i16| match *level == defined {
        true => value(values.next().unwrap()),
        false => Value::Null,
    };
    levels.iter().map(one).collect()
}

/// A row of a column in lists, from what the `parquet` crate makes of it.
fn of_field(field: &Field) -> Value {
    match field {
        Field::Null => Value::Null,
        Field::Bool(value) => Value::Boolean(*value),
        Field::Int(value) => Value::Int32(*value),
        Field::Long(value) => Value::Int64(*value),
        Field::Float(value) => Value::Float(*value),
        Field::Double(value) => Value::Double(*value),
        Field::Str(value) => Value::Text(value.clone()),
        Field::Bytes(value) => Value::Bytes(value.data().to_vec()),
        Field::ListInternal(list) => Value::List(list.elements().iter().map(of_field).collect()),
        // Each group holds one thing.
        Field::Group(row) => of_field(row.get_column_iter().next().unwrap().1),
        other => panic!("{other:?}"),
    }
}

/// What the `parquet` crate reads of what is selected.
pub fn reference(table: &Table, file: &[u8], selection: &Selection) -> Vec<RowGroup> {
    // Where all the columns have a page index, it says where the pages are.
    let bytes = Bytes::copy_from_slice(file);
    let mut reader = SerializedFileReader::new(bytes.clone()).unwrap();
    let groups = reader.metadata().row_groups().iter();
    let mut columns = groups.flat_map(|group| group.columns());
    if columns.all(|column| column.offset_index_offset().is_some()) {
        let options = ReadOptionsBuilder::new().with_page_index().build();
        reader = SerializedFileReader::new_with_options(bytes, options).unwrap();
    }
    let mut out = Vec::new();
    for index in 0..reader.num_row_groups() {
        if selection.row_group.is_some_and(|wanted| wanted != index) {
            continue;
        }
        let group = reader.get_row_group(index).unwrap();
        let rows = group.metadata().num_rows() as usize;
        let mut columns = Vec::new();
        for (column, kind) in table.kinds.iter().enumerate() {
            let name = group.metadata().column(column).column_path().string();
            if selection.index.is_some_and(|wanted| wanted != column)
                || selection.column.as_ref().is_some_and(|wanted| {
                    *wanted != name && !name.starts_with(&format!("{wanted}."))
                })
            {
                continue;
            }
            if kind.repeats() {
                let rows = group.get_row_iter(None).unwrap();
                let one = |row: Row| of_field(row.get_column_iter().nth(column).unwrap().1);
                columns.push(Column {
                    index: column,
                    name,
                    values: rows.map(|row| one(row.unwrap())).collect(),
                });
                continue;
            }
            let reader = group.get_column_reader(column).unwrap();
            let defined = kind.defined();
            macro_rules! typed {
                ($type:ty, $value:expr) => {
                    read_column::<$type>(reader, rows, defined, $value)
                };
            }
            let values = match kind.physical {
                Physical::BOOLEAN => typed!(BoolType, |v| Value::Boolean(*v)),
                Physical::INT32 => typed!(Int32Type, |v| Value::Int32(*v)),
                Physical::INT64 => typed!(Int64Type, |v| Value::Int64(*v)),
                Physical::INT96 => typed!(Int96Type, |v| {
                    let words = v.data().iter().flat_map(|word| word.to_le_bytes());
                    Value::Int96(words.collect::<Vec<_>>().try_into().unwrap())
                }),
                Physical::FLOAT => typed!(FloatType, |v| Value::Float(*v)),
                Physical::DOUBLE => typed!(DoubleType, |v| Value::Double(*v)),
                Physical::BYTE_ARRAY if kind.text => typed!(ByteArrayType, |v| {
                    Value::Text(v.as_utf8().unwrap().into())
                }),
                Physical::BYTE_ARRAY => {
                    typed!(ByteArrayType, |v| Value::Bytes(v.data().to_vec()))
                }
                Physical::FIXED_LEN_BYTE_ARRAY => {
                    typed!(FixedLenByteArrayType, |v| Value::Bytes(v.data().to_vec()))
                }
            };
            columns.push(Column {
                index: column,
                name,
                values,
            });
        }
        out.push(RowGroup { index, columns });
    }
    out
}

pub const PHYSICAL: [Physical; 8] = [
    Physical::INT32,
    Physical::INT64,
    Physical::BOOLEAN,
    Physical::BYTE_ARRAY,
    Physical::DOUBLE,
    Physical::FLOAT,
    Physical::INT96,
    Physical::FIXED_LEN_BYTE_ARRAY,
];

pub fn value(c: &mut Choices, kind: &Kind, path: &[Repetition]) -> Value {
    match path.split_first() {
        Some((Repetition::OPTIONAL, _)) if c.one_in(4) => return Value::Null,
        Some((Repetition::REPEATED, path)) => {
            let all = 0..c.pick(&[0, 1, 2, 5]);
            return Value::List(all.map(|_| value(c, kind, path)).collect());
        }
        Some((_, path)) => return value(c, kind, path),
        None => {}
    }
    // Few different numbers, so that a dictionary repeats them.
    let number = c.pick(&[0, 1, -1, 7, 300, i32::MIN, i32::MAX]);
    match kind.physical {
        Physical::BOOLEAN => Value::Boolean(c.one_in(2)),
        Physical::INT32 => Value::Int32(number),
        Physical::INT64 => Value::Int64(i64::from(number) << c.pick(&[0, 32])),
        Physical::INT96 => Value::Int96([c.byte(); 12]),
        Physical::FLOAT => Value::Float(number as f32 / 8.0),
        Physical::DOUBLE => Value::Double(f64::from(number) / 8.0),
        Physical::BYTE_ARRAY if kind.text => {
            Value::Text(c.pick(&["", "warp", "weft", "a.b", "\u{e9}\""]).into())
        }
        Physical::BYTE_ARRAY => Value::Bytes(c.bytes(5)),
        Physical::FIXED_LEN_BYTE_ARRAY => Value::Bytes(vec![c.byte(); WIDTH]),
    }
}

pub fn table(c: &mut Choices) -> Table {
    let columns = 1 + c.below(4);
    let kinds: Vec<Kind> = (0..columns)
        .map(|_| {
            let mut path = Vec::new();
            if c.one_in(3) {
                let depth = 1 + c.below(4);
                let each = [
                    Repetition::REPEATED,
                    Repetition::OPTIONAL,
                    Repetition::REQUIRED,
                ];
                path.extend((0..depth).map(|_| c.pick(&each)));
            }
            path.push(c.pick(&[Repetition::REQUIRED, Repetition::OPTIONAL]));
            let physical = match path.contains(&Repetition::REPEATED) {
                // Its crate gives those of 96 bits as dates.
                true => c.pick(&[&PHYSICAL[..6], &PHYSICAL[7..]].concat()),
                false => c.pick(&PHYSICAL),
            };
            Kind {
                physical,
                text: physical == Physical::BYTE_ARRAY && c.one_in(2),
                path,
            }
        })
        .collect();
    let groups = (0..1 + c.below(3))
        .map(|_| {
            let rows = 1 + c.pick(&[0, 3, 9, 40, 200]);
            let column = |kind: &Kind| (0..rows).map(|_| value(c, kind, &kind.path)).collect();
            kinds.iter().map(column).collect()
        })
        .collect();
    Table { kinds, groups }
}

pub fn properties(c: &mut Choices, table: &Table) -> WriterPropertiesPtr {
    let two = c.one_in(2);
    let compression = c.pick(&[
        Compression::UNCOMPRESSED,
        Compression::SNAPPY,
        Compression::GZIP(Default::default()),
        Compression::ZSTD(Default::default()),
        Compression::LZ4,
        Compression::LZ4_RAW,
    ]);
    let version = match two {
        true => WriterVersion::PARQUET_2_0,
        false => WriterVersion::PARQUET_1_0,
    };
    let dictionary = !c.one_in(3);
    let mut properties = WriterProperties::builder()
        .set_writer_version(version)
        .set_compression(compression)
        .set_dictionary_enabled(dictionary)
        // Past it, the pages of a chunk are no longer of indices.
        .set_dictionary_page_size_limit(c.pick(&[1 << 20, 16]))
        .set_data_page_row_count_limit(c.pick(&[20_000, 1, 5, 64]))
        .set_write_batch_size(c.pick(&[1024, 1, 7]))
        .set_encoding(Encoding::PLAIN);
    for (index, kind) in table.kinds.iter().enumerate() {
        let encodings = match kind.physical {
            Physical::BOOLEAN => vec![Encoding::RLE],
            Physical::INT32 | Physical::INT64 => {
                vec![Encoding::DELTA_BINARY_PACKED, Encoding::BYTE_STREAM_SPLIT]
            }
            Physical::FLOAT | Physical::DOUBLE => vec![Encoding::BYTE_STREAM_SPLIT],
            Physical::BYTE_ARRAY => {
                vec![
                    Encoding::DELTA_LENGTH_BYTE_ARRAY,
                    Encoding::DELTA_BYTE_ARRAY,
                ]
            }
            Physical::FIXED_LEN_BYTE_ARRAY => {
                vec![Encoding::DELTA_BYTE_ARRAY, Encoding::BYTE_STREAM_SPLIT]
            }
            Physical::INT96 => vec![],
        };
        if !encodings.is_empty() && !c.one_in(3) {
            let path = ColumnPath::new(kind.names(index));
            properties = properties
                .set_column_dictionary_enabled(path.clone(), dictionary && c.one_in(2))
                .set_column_encoding(path, c.pick(&encodings));
        }
    }
    Arc::new(properties.build())
}

pub fn selection(c: &mut Choices, table: &Table) -> Selection {
    let column = c.below(table.kinds.len());
    let mut name = table.name(column);
    // The group that holds it holds it alone.
    if c.one_in(3) {
        name.truncate(name.find('.').unwrap_or(name.len()));
    }
    Selection {
        column: c.one_in(3).then_some(name),
        index: c.one_in(3).then_some(column),
        row_group: c.one_in(3).then(|| c.below(table.groups.len())),
    }
}
