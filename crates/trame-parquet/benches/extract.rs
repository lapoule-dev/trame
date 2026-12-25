//! What is selected of a Parquet file, from its bytes in memory to typed
//! values in memory, by trame-parquet and by the `parquet` crate, on one
//! thread.
//!
//! ```sh
//! cargo bench -p trame-parquet --bench extract
//! ```
//!
//! The files are made from a fixed seed: 10 columns of mixed types, some
//! with nulls, in 4 row groups, without compression (about 10 MB), with
//! Snappy and with Zstandard. The `parquet` crate is read by its column
//! readers, which read the columns asked for and no other.
//!
//! The two do not do quite the same:
//! - values: both give for each column the values that are there, and apart
//!   which rows have one. trame-parquet copies the strings end to end, and
//!   checks that they are UTF-8; those of the `parquet` crate are slices of
//!   the pages, not checked.
//! - checksums: neither checks those of the pages (the crate does with its
//!   feature `crc`, which is not on).
//! - Zstandard: trame-parquet decodes with `ruzstd` (Rust), the crate with
//!   the C library. Both decode Snappy with `snap`.
//! - the parser of trame-parquet is made once for the process, outside the
//!   time. Both read the footer in the time.
//!
//! `TRAME_BENCH_MS` and `TRAME_BENCH_SAMPLES` set the samples.

use std::sync::Arc;

use bytes::Bytes;
use parquet::basic::Compression;
use parquet::column::reader::{ColumnReader, get_typed_column_reader};
use parquet::column::writer::ColumnWriter;
use parquet::data_type::*;
use parquet::file::properties::WriterProperties;
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use trame_parquet::{Column, RowGroup, Selection, Values, extract};

#[allow(dead_code)]
#[path = "../../trame-jit/benches/timer/mod.rs"]
mod timer;
use timer::{Timer, call, pretty_time};

const GROUPS: usize = 4;
const ROWS: usize = 35_000;
const SCHEMA: &str = "message rows {
    required int64 id;
    optional boolean flag;
    optional int32 kind;
    required int32 count;
    optional int64 amount;
    optional float ratio;
    required double weight;
    optional binary city (UTF8);
    required binary name (UTF8);
    required fixed_len_byte_array(8) key;
}";
const CITIES: [&str; 6] = ["Lyon", "Roubaix", "Elbeuf", "Calais", "Troyes", "Castres"];

/// SplitMix64.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

/// The levels of an optional column, one value in eight being null, and as
/// many values as are there.
fn optional<T>(random: &mut Random, mut value: impl FnMut(&mut Random) -> T) -> (Vec<i16>, Vec<T>) {
    let levels: Vec<i16> = (0..ROWS)
        .map(|_| i16::from(!random.next().is_multiple_of(8)))
        .collect();
    let there = levels.iter().filter(|level| **level == 1).count();
    (levels, (0..there).map(|_| value(random)).collect())
}

fn required<T>(mut value: impl FnMut(usize) -> T) -> Vec<T> {
    (0..ROWS).map(&mut value).collect()
}

fn write(writer: &mut ColumnWriter, column: usize, group: usize, random: &mut Random) {
    macro_rules! put {
        ($w:ident, optional $value:expr) => {{
            let (levels, values) = optional(random, $value);
            $w.write_batch(&values, Some(&levels), None).unwrap();
        }};
        ($w:ident, $values:expr) => {{
            $w.write_batch(&$values, None, None).unwrap();
        }};
    }
    match (column, writer) {
        (0, ColumnWriter::Int64ColumnWriter(w)) => {
            put!(w, required(|row| (group * ROWS + row) as i64))
        }
        (1, ColumnWriter::BoolColumnWriter(w)) => {
            put!(w, optional | r | r.next().is_multiple_of(2))
        }
        (2, ColumnWriter::Int32ColumnWriter(w)) => put!(w, optional | r | (r.next() % 20) as i32),
        (3, ColumnWriter::Int32ColumnWriter(w)) => put!(w, required(|_| random.next() as i32)),
        (4, ColumnWriter::Int64ColumnWriter(w)) => {
            put!(w, optional | r | (r.next() % 1_000_000) as i64)
        }
        (5, ColumnWriter::FloatColumnWriter(w)) => {
            put!(w, optional | r | (r.next() % 1000) as f32 / 8.0)
        }
        (6, ColumnWriter::DoubleColumnWriter(w)) => {
            put!(w, required(|_| random.next() as f64 / 1e6))
        }
        (7, ColumnWriter::ByteArrayColumnWriter(w)) => {
            put!(
                w,
                optional | r | ByteArray::from(CITIES[(r.next() % 6) as usize])
            )
        }
        (8, ColumnWriter::ByteArrayColumnWriter(w)) => put!(
            w,
            required(|_| ByteArray::from(format!("row {:x}", random.next()).as_str()))
        ),
        (9, ColumnWriter::FixedLenByteArrayColumnWriter(w)) => put!(
            w,
            required(|_| FixedLenByteArray::from(random.next().to_le_bytes().to_vec()))
        ),
        _ => unreachable!("the columns of the schema"),
    }
}

fn file(compression: Compression) -> Bytes {
    let schema = Arc::new(parse_message_type(SCHEMA).unwrap());
    let properties = WriterProperties::builder().set_compression(compression);
    let properties = Arc::new(properties.build());
    let mut writer = SerializedFileWriter::new(Vec::new(), schema, properties).unwrap();
    let mut random = Random(1);
    for group in 0..GROUPS {
        let mut rows = writer.next_row_group().unwrap();
        let mut index = 0;
        while let Some(mut column) = rows.next_column().unwrap() {
            write(column.untyped(), index, group, &mut random);
            column.close().unwrap();
            index += 1;
        }
        rows.close().unwrap();
    }
    writer.into_inner().unwrap().into()
}

/// The values of a chunk as the crate gives them.
enum Read {
    Boolean(Vec<i16>, Vec<bool>),
    Int32(Vec<i16>, Vec<i32>),
    Int64(Vec<i16>, Vec<i64>),
    Float(Vec<i16>, Vec<f32>),
    Double(Vec<i16>, Vec<f64>),
    Bytes(Vec<i16>, Vec<ByteArray>),
    Fixed(Vec<i16>, Vec<FixedLenByteArray>),
}

fn column<T: DataType>(reader: ColumnReader, rows: usize) -> (Vec<i16>, Vec<T::T>) {
    let mut reader = get_typed_column_reader::<T>(reader);
    let (mut levels, mut values) = (Vec::with_capacity(rows), Vec::with_capacity(rows));
    let mut read = 0;
    while read < rows {
        let (records, _, _) = reader
            .read_records(rows - read, Some(&mut levels), None, &mut values)
            .unwrap();
        assert!(records > 0);
        read += records;
    }
    (levels, values)
}

/// What the `parquet` crate reads: the columns of each row group selected.
fn theirs(file: &Bytes, selection: &Selection) -> Vec<Vec<Read>> {
    let reader = SerializedFileReader::new(file.clone()).unwrap();
    let schema = reader.metadata().file_metadata().schema_descr();
    let wanted: Vec<usize> = (0..schema.num_columns())
        .filter(|&at| {
            let name = selection.column.as_ref();
            name.is_none_or(|name| *name == schema.column(at).path().string())
        })
        .collect();
    let groups = (0..reader.num_row_groups())
        .filter(|&group| selection.row_group.is_none_or(|wanted| wanted == group));
    groups
        .map(|group| {
            let group = reader.get_row_group(group).unwrap();
            let rows = group.metadata().num_rows() as usize;
            let one = |&at: &usize| {
                macro_rules! typed {
                    ($variant:ident, $type:ty, $reader:expr) => {{
                        let (levels, values) = column::<$type>($reader, rows);
                        Read::$variant(levels, values)
                    }};
                }
                let reader = group.get_column_reader(at).unwrap();
                match reader {
                    ColumnReader::BoolColumnReader(_) => typed!(Boolean, BoolType, reader),
                    ColumnReader::Int32ColumnReader(_) => typed!(Int32, Int32Type, reader),
                    ColumnReader::Int64ColumnReader(_) => typed!(Int64, Int64Type, reader),
                    ColumnReader::FloatColumnReader(_) => typed!(Float, FloatType, reader),
                    ColumnReader::DoubleColumnReader(_) => typed!(Double, DoubleType, reader),
                    ColumnReader::ByteArrayColumnReader(_) => {
                        typed!(Bytes, ByteArrayType, reader)
                    }
                    ColumnReader::FixedLenByteArrayColumnReader(_) => {
                        typed!(Fixed, FixedLenByteArrayType, reader)
                    }
                    ColumnReader::Int96ColumnReader(_) => unreachable!("no such column"),
                }
            };
            wanted.iter().map(one).collect()
        })
        .collect()
}

/// Whether the values of the crate are those that trame-parquet gives, and
/// for the same rows.
fn same(column: &Column, read: &Read) -> bool {
    let rows = |levels: &[i16]| match &column.present {
        Some(present) => levels
            .iter()
            .map(|level| *level == 1)
            .eq(present.iter().copied()),
        None => levels.is_empty(),
    };
    fn slices<'a>(
        ends: &[usize],
        all: &[u8],
        mut theirs: impl ExactSizeIterator<Item = &'a [u8]>,
    ) -> bool {
        let mut start = 0;
        ends.len() == theirs.len()
            && ends.iter().all(|end| {
                let value = &all[std::mem::replace(&mut start, *end)..*end];
                theirs.next() == Some(value)
            })
    }
    match (read, &column.values) {
        (Read::Boolean(l, v), Values::Boolean(values)) => rows(l) && v == values,
        (Read::Int32(l, v), Values::Int32(values)) => rows(l) && v == values,
        (Read::Int64(l, v), Values::Int64(values)) => rows(l) && v == values,
        (Read::Float(l, v), Values::Float(values)) => rows(l) && v == values,
        (Read::Double(l, v), Values::Double(values)) => rows(l) && v == values,
        (Read::Bytes(l, v), Values::Text { ends, all }) => {
            rows(l) && slices(ends, all.as_bytes(), v.iter().map(|v| v.data()))
        }
        (Read::Fixed(l, v), Values::Bytes { ends, all }) => {
            rows(l) && slices(ends, all, v.iter().map(|v| v.data()))
        }
        _ => false,
    }
}

fn check(ours: &[RowGroup], theirs: &[Vec<Read>]) {
    assert_eq!(ours.len(), theirs.len());
    for (ours, theirs) in ours.iter().zip(theirs) {
        assert_eq!(ours.columns.len(), theirs.len());
        for (column, read) in ours.columns.iter().zip(theirs) {
            assert!(same(column, read), "{}", column.name);
        }
    }
}

fn main() {
    let timer = Timer::from_args();
    let by_name = Selection {
        column: Some("weight".into()),
        ..Selection::default()
    };
    let one_chunk = Selection {
        row_group: Some(2),
        ..by_name.clone()
    };
    let lines = [
        ("the whole file", Selection::default()),
        ("one column by its name", by_name.clone()),
        ("one column, one row group", one_chunk),
    ];
    println!(
        "{:<12} {:<27} {:>14} {:>14} {:>9}",
        "compression", "selection", "trame-parquet", "parquet", "ratio"
    );
    for (name, compression) in [
        ("none", Compression::UNCOMPRESSED),
        ("Snappy", Compression::SNAPPY),
        ("Zstandard", Compression::ZSTD(Default::default())),
    ] {
        let file = file(compression);
        for (line, selection) in &lines {
            check(
                &extract(&file[..], selection).unwrap(),
                &theirs(&file, selection),
            );
            let times = timer.time(&mut [
                call(|| extract(&file[..], selection).unwrap()),
                call(|| theirs(&file, selection)),
            ]);
            println!(
                "{name:<12} {line:<27} {:>14} {:>14} {:>8.1}x",
                pretty_time(times[0]),
                pretty_time(times[1]),
                times[0] / times[1],
            );
        }
        println!("{name:<12} the file is of {} bytes", file.len());
    }
}
