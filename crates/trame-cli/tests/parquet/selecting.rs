//! What is not selected is not read; what selects nothing, what is spoilt and
//! what is not read at all are errors.

use std::sync::Arc;

use crate::common::{
    Kind, RowGroup, Table, Value, extract, properties, reference, selection, table,
};
use bytes::Bytes;
use parquet::basic::{Compression, Encoding, Type as Physical};
use parquet::data_type::Int32Type;
use parquet::file::properties::{WriterProperties, WriterVersion};
use parquet::file::reader::{FileReader, SerializedFileReader};
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use trame_cli::parquet::{Selection, to_json};
use trame_testing::command::directory;
use trame_testing::drawn::drawn;

/// Three columns in two row groups.
fn small() -> Table {
    let kind = |physical, optional| Kind {
        physical,
        optional,
        text: physical == Physical::BYTE_ARRAY,
        nested: false,
    };
    let group = |n: i32| {
        vec![
            vec![Value::Int32(n), Value::Int32(n + 1)],
            vec![Value::Null, Value::Text("weft".into())],
            vec![Value::Double(0.5), Value::Double(f64::from(n))],
        ]
    };
    Table {
        kinds: vec![
            kind(Physical::INT32, false),
            kind(Physical::BYTE_ARRAY, true),
            kind(Physical::DOUBLE, false),
        ],
        groups: vec![group(1), group(10)],
    }
}

fn written(table: &Table) -> Vec<u8> {
    table.write(Arc::new(WriterProperties::builder().build()))
}

fn said(file: &[u8], selection: &Selection) -> String {
    extract(file, selection).unwrap_err().to_string()
}

fn column(name: &str) -> Selection {
    Selection {
        column: Some(name.into()),
        ..Selection::default()
    }
}

#[test]
fn what_is_not_selected_is_not_read() {
    drawn(20, 3000, |c| {
        let table = table(c);
        let mut file = table.write(properties(c, &table));
        let selection = selection(c, &table);
        let expected = reference(&table, &file, &selection);
        let reader = SerializedFileReader::new(Bytes::copy_from_slice(&file)).unwrap();
        for group in 0..reader.num_row_groups() {
            for column in 0..table.kinds.len() {
                let selected = expected.iter().any(|selected| {
                    selected.index == group && selected.columns.iter().any(|c| c.index == column)
                });
                if !selected {
                    let chunk = reader.metadata().row_group(group).column(column);
                    let (start, length) = chunk.byte_range();
                    let range = start as usize..(start + length) as usize;
                    file[range].fill(0xff);
                }
            }
        }
        let groups = extract(&file, &selection);
        let groups = groups.unwrap_or_else(|error| panic!("{error}\n{table:?}\n{selection:?}"));
        assert_eq!(groups, expected, "{table:?}\n{selection:?}");
    });
}

#[test]
fn each_part_of_a_selection_narrows_it() {
    let file = written(&small());
    let shape = |selection: &Selection| -> Vec<(usize, Vec<usize>)> {
        let groups = extract(&file, selection).unwrap();
        let columns = |g: &RowGroup| g.columns.iter().map(|c| c.index).collect();
        groups.iter().map(|g| (g.index, columns(g))).collect()
    };
    let all = vec![0, 1, 2];
    assert_eq!(shape(&Selection::default()), [(0, all.clone()), (1, all)]);
    assert_eq!(shape(&column("c1")), [(0, vec![1]), (1, vec![1])]);
    let both = Selection {
        index: Some(2),
        row_group: Some(1),
        ..Selection::default()
    };
    assert_eq!(shape(&both), [(1, vec![2])]);
    let line = to_json(
        &trame_cli::parquet::extract(
            &file[..],
            &Selection {
                column: Some("c1".into()),
                index: Some(1),
                row_group: Some(1),
            },
        )
        .unwrap(),
    );
    assert_eq!(
        line,
        r#"{"row_groups":[{"index":1,"columns":[{"index":1,"name":"c1","values":[null,"weft"]}]}]}"#
    );
}

#[test]
fn a_selection_of_nothing_says_what_there_is() {
    let file = written(&small());
    let there = "no such column: the file has\n  0: c0\n  1: c1\n  2: c2";
    let index = |index| Selection {
        index: Some(index),
        ..Selection::default()
    };
    assert_eq!(said(&file, &column("c3")), there);
    assert_eq!(said(&file, &index(3)), there);
    assert_eq!(said(&file, &index(usize::MAX)), there);
    // Each is there, and they are not the same column.
    let both = Selection {
        index: Some(0),
        ..column("c1")
    };
    assert_eq!(said(&file, &both), there);
    for group in [2, usize::MAX] {
        let selection = Selection {
            row_group: Some(group),
            ..Selection::default()
        };
        let expected = format!("no row group {group}: the file has 2");
        assert_eq!(said(&file, &selection), expected);
    }
}

#[test]
fn a_file_that_is_cut_is_an_error() {
    let file = written(&small());
    for end in 0..file.len() {
        assert!(
            extract(&file[..end], &Selection::default()).is_err(),
            "{end}"
        );
    }
    // Both ends kept, the middle gone: the footer says of pages that are not
    // where it says, or is not all there.
    let length = u32::from_le_bytes(file[file.len() - 8..][..4].try_into().unwrap());
    let footer = file.len() - 8 - length as usize;
    for (from, to) in [
        (4, 5),
        (4, footer),
        (footer / 2, footer),
        (footer, footer + 1),
    ] {
        let cut = [&file[..from], &file[to..]].concat();
        assert!(
            extract(&cut, &Selection::default()).is_err(),
            "{from}..{to}"
        );
    }
}

/// Of a file on disk, the footer and the chunks selected are read, and the
/// data are those of the same bytes in memory.
#[test]
fn a_file_on_disk_gives_the_same_data() {
    let bytes = written(&small());
    let dir = directory("parquet-on-disk", &[("f.parquet", bytes.clone())]);
    let file = std::fs::File::open(dir.join("f.parquet")).unwrap();
    for selection in [Selection::default(), column("c1")] {
        let read = trame_cli::parquet::extract(&file, &selection).unwrap();
        assert_eq!(
            Ok(read),
            trame_cli::parquet::extract(&bytes[..], &selection)
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// A chunk that is selected and cannot be read says so.
#[test]
fn a_spoilt_page_is_told_as_such() {
    let mut file = written(&small());
    // The header of the first page: no structure of Thrift.
    file[4..12].fill(0xff);
    let error = said(&file, &Selection::default());
    let expected = "column c0, row group 0: metadata that cannot be read";
    assert_eq!(error, expected);
}

/// Whatever a byte becomes, there is an answer: there are no checksums, so it
/// may be values.
#[test]
fn a_spoilt_file_is_answered() {
    drawn(400, 200, |c| {
        let table = small();
        let mut file = table.write(properties(c, &table));
        for _ in 0..1 + c.below(4) {
            let at = c.below(file.len());
            file[at] = c.byte();
        }
        let _ = extract(&file, &Selection::default());
    });
}

/// A file of one column, `a`, with the pages of these settings.
fn one_column(schema: &str, properties: WriterProperties) -> Vec<u8> {
    let schema = Arc::new(parse_message_type(schema).unwrap());
    let mut writer = SerializedFileWriter::new(Vec::new(), schema, Arc::new(properties)).unwrap();
    let mut rows = writer.next_row_group().unwrap();
    let mut column = rows.next_column().unwrap().unwrap();
    let levels = [0, 0];
    let repeats = column.typed::<Int32Type>().get_descriptor().max_rep_level() > 0;
    let definitions = repeats.then_some([1, 1]);
    column
        .typed::<Int32Type>()
        .write_batch(
            &[1, 2],
            definitions.as_ref().map(|d| &d[..]),
            repeats.then_some(&levels[..]),
        )
        .unwrap();
    column.close().unwrap();
    rows.close().unwrap();
    writer.into_inner().unwrap()
}

#[test]
fn what_is_not_read_is_refused_by_name() {
    let required = "message m { required int32 a; }";
    let plain = || WriterProperties::builder().set_dictionary_enabled(false);
    let cases = [
        (
            plain().set_encoding(Encoding::DELTA_BINARY_PACKED),
            "refused: the encoding DELTA_BINARY_PACKED",
        ),
        (
            plain().set_encoding(Encoding::BYTE_STREAM_SPLIT),
            "refused: the encoding BYTE_STREAM_SPLIT",
        ),
        (
            plain()
                .set_writer_version(WriterVersion::PARQUET_2_0)
                .set_compression(Compression::LZ4_RAW),
            "refused: the codec LZ4_RAW",
        ),
        (
            plain().set_compression(Compression::LZ4),
            "refused: the codec LZ4",
        ),
    ];
    for (properties, expected) in cases {
        let file = one_column(required, properties.build());
        let expected = format!("column a, row group 0: {expected}");
        assert_eq!(said(&file, &Selection::default()), expected);
    }
    let file = one_column("message m { repeated int32 a; }", plain().build());
    let expected = "column a, row group 0: refused: a repeated column";
    assert_eq!(said(&file, &Selection::default()), expected);

    let mut file = written(&small());
    let end = file.len();
    file[end - 4..].copy_from_slice(b"PARE");
    assert_eq!(
        said(&file, &Selection::default()),
        "refused: an encrypted footer (PARE)"
    );
    let none = "not a Parquet file: no PAR1 at both ends";
    assert_eq!(said(b"PAR1", &Selection::default()), none);
}
