//! What is not selected is not read; what selects nothing, what is spoilt and
//! what is not read at all are errors.

use std::sync::Arc;

use crate::common::{
    Kind, RowGroup, Table, Value, extract, properties, reference, selection, table,
};
use bytes::Bytes;
use parquet::basic::{Compression, Repetition, Type as Physical};
use parquet::file::properties::WriterProperties;
use parquet::file::reader::{FileReader, SerializedFileReader};
use trame_cli::parquet::{Selection, to_json};
use trame_testing::command::directory;
use trame_testing::drawn::drawn;

/// Three columns in two row groups.
fn small() -> Table {
    let kind = |physical, optional| Kind {
        physical,
        text: physical == Physical::BYTE_ARRAY,
        path: vec![if optional {
            Repetition::OPTIONAL
        } else {
            Repetition::REQUIRED
        }],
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

/// Lists of lists, among them those that are null and those that are empty.
#[test]
fn lists_are_written_as_lists() {
    let (some, all) = (|n| Value::Text(format!("t{n}")), Value::List);
    let table = Table {
        kinds: vec![Kind {
            physical: Physical::BYTE_ARRAY,
            text: true,
            path: vec![
                Repetition::OPTIONAL,
                Repetition::REPEATED,
                Repetition::OPTIONAL,
                Repetition::REPEATED,
                Repetition::OPTIONAL,
            ],
        }],
        groups: vec![vec![vec![
            all(vec![
                all(vec![some(1), Value::Null]),
                Value::Null,
                all(vec![]),
            ]),
            Value::Null,
            all(vec![]),
            all(vec![all(vec![some(2)])]),
        ]]],
    };
    let file = written(&table);
    let name = "g0_1.g0_2.g0_3.g0_4.c0";
    // By its name, or by that of a group that holds it.
    for selected in [name, "g0_1.g0_2", "g0_1"] {
        let groups = trame_cli::parquet::extract(&file[..], &column(selected)).unwrap();
        let expected = format!(
            r#"{{"row_groups":[{{"index":0,"columns":[{{"index":0,"name":"{name}","values":[[["t1",null],null,[]],null,[],[["t2"]]]}}]}}]}}"#
        );
        assert_eq!(to_json(&groups), expected);
    }
    // A part of a name is not one.
    let there = format!("no such column: the file has\n  0: {name}");
    assert_eq!(said(&file, &column("g0")), there);
    assert_eq!(said(&file, &column("g0_1.")), there);
}

/// Which elements have a value is not said when each has.
#[test]
fn elements_that_are_all_there_are_not_marked() {
    let (one, all) = (|n| Value::Int32(n), Value::List);
    let table = Table {
        kinds: vec![Kind {
            physical: Physical::INT32,
            text: false,
            path: vec![Repetition::REPEATED],
        }],
        groups: vec![vec![vec![all(vec![one(1), one(2)]), all(vec![])]]],
    };
    let groups = trame_cli::parquet::extract(&written(&table)[..], &Selection::default());
    let column = &groups.unwrap()[0].columns[0];
    assert_eq!(column.present, None);
    assert_eq!(column.lists[0].present, [true, true]);
    assert_eq!(column.lists[0].ends, [2, 2]);
}

#[test]
fn what_is_not_read_is_refused_by_name() {
    // The number of its codec is after that of the path, where nothing else
    // is so: Snappy, that becomes LZO, and Brotli.
    let properties = WriterProperties::builder().set_compression(Compression::SNAPPY);
    let file = small().write(Arc::new(properties.build()));
    let (path, codec) = (b"\x19\x18\x02c0\x15", file.len());
    let at = (0..codec).find(|at| file[*at..].starts_with(path)).unwrap() + path.len();
    assert_eq!(file[at], 2);
    for (codec, name) in [(3, "LZO"), (4, "BROTLI"), (8, "8")] {
        let mut file = file.clone();
        file[at] = 2 * codec;
        let expected = format!("column c0, row group 0: refused: the codec {name}");
        assert_eq!(said(&file, &Selection::default()), expected);
    }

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
