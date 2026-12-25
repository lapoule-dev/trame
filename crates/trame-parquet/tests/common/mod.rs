//! Files written by the `parquet` crate, and what it reads of them.

// Each test program uses some of them.
#![allow(dead_code)]

use std::sync::Arc;

use bytes::Bytes;
use parquet::basic::{Compression, ConvertedType, Encoding, Repetition, Type as Physical};
use parquet::column::reader::{ColumnReader, get_typed_column_reader};
use parquet::column::writer::ColumnWriter;
use parquet::data_type::*;
use parquet::file::properties::{WriterProperties, WriterPropertiesPtr, WriterVersion};
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::types::{ColumnPath, Type, TypePtr};
use trame_parquet::Selection;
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
}

impl From<trame_parquet::Value<'_>> for Value {
    fn from(value: trame_parquet::Value) -> Value {
        use trame_parquet::Value as Read;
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

/// What this crate reads of a file, row by row.
pub fn extract(file: &[u8], selection: &Selection) -> Result<Vec<RowGroup>, trame_parquet::Error> {
    let groups = trame_parquet::extract(file, selection)?.into_iter();
    let groups = groups.map(|group| RowGroup {
        index: group.index,
        columns: (group.columns.iter())
            .map(|column| Column {
                index: column.index,
                name: column.name.clone(),
                values: column.rows().map(Value::from).collect(),
            })
            .collect(),
    });
    Ok(groups.collect())
}

/// A column of a table: its type, and whether it may be null.
#[derive(Clone, Copy, Debug)]
pub struct Kind {
    pub physical: Physical,
    pub optional: bool,
    pub text: bool,
    /// Under a group that may be null.
    pub nested: bool,
}

impl Kind {
    pub fn defined(self) -> i16 {
        i16::from(self.optional) + i16::from(self.nested)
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
        match self.kinds[column].nested {
            true => format!("g{column}.c{column}"),
            false => format!("c{column}"),
        }
    }

    fn schema(&self) -> TypePtr {
        let fields = self.kinds.iter().enumerate().map(|(index, kind)| {
            let repetition = match kind.optional {
                true => Repetition::OPTIONAL,
                false => Repetition::REQUIRED,
            };
            let name = format!("c{index}");
            let mut leaf =
                Type::primitive_type_builder(&name, kind.physical).with_repetition(repetition);
            if kind.text {
                leaf = leaf.with_converted_type(ConvertedType::UTF8);
            }
            if kind.physical == Physical::FIXED_LEN_BYTE_ARRAY {
                leaf = leaf.with_length(WIDTH as i32);
            }
            let leaf = Arc::new(leaf.build().unwrap());
            match kind.nested {
                false => leaf,
                true => Arc::new(
                    Type::group_type_builder(&format!("g{index}"))
                        .with_repetition(Repetition::OPTIONAL)
                        .with_fields(vec![leaf])
                        .build()
                        .unwrap(),
                ),
            }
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
                write(column.untyped(), *kind, values);
                column.close().unwrap();
            }
            rows.close().unwrap();
        }
        writer.into_inner().unwrap()
    }
}

fn write(writer: &mut ColumnWriter, kind: Kind, values: &[Value]) {
    // A null is at the level of its group, or one below the value.
    let levels: Vec<i16> = values
        .iter()
        .enumerate()
        .map(|(at, value)| match value {
            Value::Null => (at % kind.defined().max(1) as usize) as i16,
            _ => kind.defined(),
        })
        .collect();
    let levels = (kind.defined() > 0).then_some(&levels[..]);
    macro_rules! batch {
        ($writer:ident, $($pattern:pat => $value:expr),+) => {{
            let there: Vec<_> = values
                .iter()
                .filter_map(|value| match value {
                    $($pattern => Some($value),)+
                    _ => None,
                })
                .collect();
            $writer.write_batch(&there, levels, None).unwrap();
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

/// What the `parquet` crate reads of what is selected.
pub fn reference(table: &Table, file: &[u8], selection: &Selection) -> Vec<RowGroup> {
    let reader = SerializedFileReader::new(Bytes::copy_from_slice(file)).unwrap();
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
                || selection
                    .column
                    .as_ref()
                    .is_some_and(|wanted| *wanted != name)
            {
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

pub fn value(c: &mut Choices, kind: Kind) -> Value {
    if kind.defined() > 0 && c.one_in(4) {
        return Value::Null;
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
            let physical = c.pick(&PHYSICAL);
            Kind {
                physical,
                optional: c.one_in(2),
                text: physical == Physical::BYTE_ARRAY && c.one_in(2),
                nested: c.one_in(5),
            }
        })
        .collect();
    let groups = (0..1 + c.below(3))
        .map(|_| {
            let rows = 1 + c.pick(&[0, 3, 9, 40, 200]);
            let column = |kind: &Kind| (0..rows).map(|_| value(c, *kind)).collect();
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
        if kind.physical == Physical::BOOLEAN && c.one_in(2) {
            let path = match kind.nested {
                true => ColumnPath::new(vec![format!("g{index}"), format!("c{index}")]),
                false => ColumnPath::new(vec![format!("c{index}")]),
            };
            properties = properties.set_column_encoding(path, Encoding::RLE);
        }
    }
    Arc::new(properties.build())
}

pub fn selection(c: &mut Choices, table: &Table) -> Selection {
    let column = c.below(table.kinds.len());
    Selection {
        column: c.one_in(3).then(|| table.name(column)),
        index: c.one_in(3).then_some(column),
        row_group: c.one_in(3).then(|| c.below(table.groups.len())),
    }
}
