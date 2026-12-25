//! The command: the data on standard output, one line for each row group,
//! and nothing else there.

use std::sync::Arc;

use parquet::data_type::Int32Type;
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use trame_testing::command::{directory, run};

const COMMAND: &str = env!("CARGO_BIN_EXE_trame-parquet");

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
    let dir = directory("parquet-command", &[("f.parquet", file())]);
    let line = |group: usize, index: usize, name: &str, value: i32| {
        format!(
            "{{\"row_group\":{group},\"columns\":[{{\"index\":{index},\"name\":\"{name}\",\"values\":[{value}]}}]}}\n"
        )
    };
    let data = |args: &[&str]| {
        let (code, out, err) = run(COMMAND, &dir, args);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{args:?}");
        out
    };
    let lines = line(0, 1, "b", 2) + &line(1, 1, "b", 12);
    assert_eq!(data(&["f.parquet", "--column", "b"]), lines);
    assert_eq!(data(&["--column-index", "1", "f.parquet"]), lines);
    let one = data(&["f.parquet", "--column-index", "0", "--row-group", "1"]);
    assert_eq!(one, line(1, 0, "a", 11));

    let (code, out, err) = run(COMMAND, &dir, &["f.parquet", "--column", "c"]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert_eq!(
        err,
        "trame-parquet: f.parquet: no such column: the file has\n  0: a\n  1: b\n"
    );
    let (code, out, _) = run(COMMAND, &dir, &["absent"]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    for wrong in [
        &[][..],
        &["f.parquet", "f.parquet"],
        &["f.parquet", "--column"],
        &["f.parquet", "--row-group", "-1"],
        &["f.parquet", "--column", "a", "--column", "b"],
        &["--wrong"],
    ] {
        let (code, out, err) = run(COMMAND, &dir, wrong);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{wrong:?}");
        assert!(err.starts_with("usage: "), "{err}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}
