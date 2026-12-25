//! The command: the data on standard output, one line for each file, and
//! nothing else there.

use std::sync::Arc;

use parquet::data_type::Int32Type;
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use trame_testing::command::{directory, run};

const COMMAND: &str = env!("CARGO_BIN_EXE_trame");

fn file() -> Vec<u8> {
    let schema = "message m { required int32 a; required int32 b; }";
    let schema = Arc::new(parse_message_type(schema).unwrap());
    let properties = Arc::new(WriterProperties::builder().build());
    let mut writer = SerializedFileWriter::new(Vec::new(), schema, properties).unwrap();
    for group in [0, 10] {
        let mut rows = writer.next_row_group().unwrap();
        for value in [1, 2] {
            let mut column = rows.next_column().unwrap().unwrap();
            let typed = column.typed::<Int32Type>();
            typed.write_batch(&[group + value], None, None).unwrap();
            column.close().unwrap();
        }
        rows.close().unwrap();
    }
    writer.into_inner().unwrap()
}

#[test]
fn the_data_of_what_is_selected_is_written() {
    let bytes = file();
    let cut = bytes[..bytes.len() - 1].to_vec();
    let files = [("f.parquet", bytes), ("cut.parquet", cut)];
    let dir = directory("parquet-command", &files);
    let run = |args: &[&str]| {
        run(
            COMMAND,
            &dir,
            &[&["parse", "--format", "parquet"], args].concat(),
        )
    };
    let column = |index: usize, name: &str, value: i32| {
        format!("{{\"index\":{index},\"name\":\"{name}\",\"values\":[{value}]}}")
    };
    let group = |index: usize, columns: &[String]| {
        format!("{{\"index\":{index},\"columns\":[{}]}}", columns.join(","))
    };
    let line = |groups: &[String]| format!("{{\"row_groups\":[{}]}}\n", groups.join(","));
    let data = |args: &[&str]| {
        let (code, out, err) = run(args);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{args:?}");
        out
    };
    let b = line(&[
        group(0, &[column(1, "b", 2)]),
        group(1, &[column(1, "b", 12)]),
    ]);
    assert_eq!(data(&["f.parquet", "--column", "b"]), b);
    assert_eq!(data(&["--column-index", "1", "f.parquet"]), b);
    assert_eq!(
        data(&["--column", "b", "f.parquet", "f.parquet"]),
        b.repeat(2)
    );
    let one = data(&["f.parquet", "--column-index", "0", "--row-group", "1"]);
    assert_eq!(one, line(&[group(1, &[column(0, "a", 11)])]));
    let second = [column(0, "a", 11), column(1, "b", 12)];
    let one = data(&["f.parquet", "--row-group", "1"]);
    assert_eq!(one, line(&[group(1, &second)]));

    // A file that is not read has its line, and the others theirs.
    let (code, out, err) = run(&["--column", "b", "cut.parquet", "f.parquet", "absent"]);
    assert_eq!((code, out), (Some(1), format!("null\n{b}null\n")));
    let not = "trame: cut.parquet: not a Parquet file: no PAR1 at both ends\ntrame: absent: ";
    assert!(err.starts_with(not), "{err}");
    let (code, out, err) = run(&["f.parquet", "--column", "c"]);
    assert_eq!((code, out.as_str()), (Some(1), "null\n"));
    let there = "no such column: the file has\n  0: a\n  1: b\n";
    assert_eq!(err, format!("trame: f.parquet: {there}"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn whether_a_file_can_be_read_is_checked() {
    let files = [
        ("f.parquet", file()),
        ("not.parquet", b"PAR1PAR1PAR1".to_vec()),
    ];
    let dir = directory("parquet-check", &files);
    let args = ["check", "--format", "parquet", "f.parquet", "not.parquet"];
    let (code, out, err) = run(COMMAND, &dir, &args);
    let said = "f.parquet: ok, 2 row groups\nnot.parquet: no\n";
    assert_eq!((code, out.as_str()), (Some(1), said));
    assert!(err.starts_with("trame: not.parquet: "), "{err}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_options_of_parquet_are_for_parquet() {
    let only = "--column, --column-index and --row-group are for --format parquet";
    let parquet = ["parse", "--format", "parquet", "f"];
    let of = |more: &[&'static str]| [&parquet[..], more].concat();
    for (args, message) in [
        (of(&["--column"]), "--column: no name"),
        (of(&["--column-index"]), "--column-index: no number"),
        (
            of(&["--row-group", "-1"]),
            "--row-group: not a number from 0: -1",
        ),
        (
            of(&["--column-index", "a"]),
            "--column-index: not a number from 0: a",
        ),
        (
            of(&["--engine", "tiered"]),
            "--format parquet: it takes no --engine",
        ),
        (
            vec!["parse", "--format", "json", "--column", "a", "f"],
            only,
        ),
        (vec!["check", "t.ksy", "--row-group", "0", "f"], only),
        (vec!["parse", "f", "--column-index", "0"], only),
    ] {
        let (code, out, err) = run(COMMAND, std::path::Path::new("."), &args);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{args:?}");
        let start = format!("trame: {message}\n\nusage: ");
        assert!(err.starts_with(&start), "{args:?}: {err}");
    }
    let (code, out, _) = run(COMMAND, std::path::Path::new("."), &["formats"]);
    assert_eq!(code, Some(0));
    let mut names = out.lines().map(|line| line.split('\t').next());
    assert!(names.any(|name| name == Some("parquet")), "{out}");
    assert!(out.lines().is_sorted(), "{out}");
}
