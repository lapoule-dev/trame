//! The command: the data on standard output, one line for each file, and
//! nothing else there.

use std::sync::Arc;

use parquet::data_type::Int32Type;
use parquet::file::properties::WriterProperties;
use parquet::file::writer::SerializedFileWriter;
use parquet::schema::parser::parse_message_type;
use trame_testing::command::{directory, run, run_bytes};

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

/// The bytes of a file that is written are those on standard output, and what
/// it lost is on the other.
#[test]
fn a_file_is_written_with_other_values() {
    let dir = directory("parquet-write", &[("f.parquet", file())]);
    let write = |set: &[&str]| {
        let mut args = vec!["write", "--format", "parquet"];
        for one in set {
            args.extend(["--set", one]);
        }
        args.push("f.parquet");
        run_bytes(COMMAND, &dir, &args)
    };
    let (code, bytes, err) = write(&["[1].b=7", "row_groups[0].columns[0].values[0]:=-3"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    std::fs::write(dir.join("new.parquet"), bytes).unwrap();
    let (_, out, _) = run(
        COMMAND,
        &dir,
        &["parse", "--format", "parquet", "new.parquet"],
    );
    let group = |index, a, b| {
        format!(
            "{{\"index\":{index},\"columns\":[{{\"index\":0,\"name\":\"a\",\"values\":[{a}]}},\
             {{\"index\":1,\"name\":\"b\",\"values\":[{b}]}}]}}"
        )
    };
    let line = [group(0, -3, 2), group(1, 11, 7)].join(",");
    assert_eq!(out, format!("{{\"row_groups\":[{line}]}}\n"));
    for (set, why) in [
        (["[2].b=7"], "[2].b: no row 2: the file has 2"),
        (
            ["[0].b:=null"],
            "row group 0: [0].b: null is given, and the schema says that something is there",
        ),
        (
            ["[0].b=1.5"],
            "[0].b: a whole number is asked for, and 1.5 is given",
        ),
    ] {
        let (code, out, err) = write(&set);
        let said = format!("trame: f.parquet: {why}\n");
        assert_eq!((code, out, err), (Some(1), vec![], said));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// Rows come and go by their places in the file as it is.
#[test]
fn rows_are_added_and_removed() {
    let dir = directory("parquet-rows", &[("f.parquet", file())]);
    let write = |args: &[&str]| {
        let args = [&["write", "--format", "parquet"], args, &["f.parquet"]].concat();
        run_bytes(COMMAND, &dir, &args)
    };
    let rows = [
        "--add",
        r#"[1]:={"b":6,"a":5}"#,
        "--add",
        r#"[]:={"a":7,"b":8}"#,
        "--set",
        "[1].b=9",
        "--remove",
        "[0]",
        "--add",
        r#"[-1]:={"a":-1,"b":-2}"#,
    ];
    let (code, bytes, told) = write(&rows);
    assert_eq!(code, Some(0), "{told}");
    std::fs::write(dir.join("new.parquet"), bytes).unwrap();
    let args = ["parse", "--format", "parquet", "new.parquet"];
    let (_, out, _) = run(COMMAND, &dir, &args);
    let values: Vec<&str> = out.split("\"values\":").skip(1).collect();
    let values = values.iter().map(|rest| rest.split('}').next().unwrap());
    assert_eq!(
        values.collect::<Vec<_>>().join(" "),
        "[5,-1,11,7] [6,-2,9,8]"
    );
    for (args, why) in [
        (
            ["--add", r#"[1]:={"a":1}"#],
            "[1]: b is not given: null says that it has no value",
        ),
        (
            ["--add", r#"[1]:={"a":1,"a":1,"b":2}"#],
            "[1]: a is given twice",
        ),
        (
            ["--add", r#"[1]:={"a":1,"b":2,"c":3}"#],
            "[1]: no such column: c",
        ),
        (
            ["--add", r#"[1]:={"a":1.5,"b":2}"#],
            "[1]: a: a whole number is asked for, and 1.5 is given",
        ),
        (
            ["--add", "[1]:=[1,2]"],
            "[1]: invalid type: sequence, expected an object with the names of the columns",
        ),
        (["--add", "[1]:={"], "[1]: EOF while parsing an object"),
        (["--add", "[3]:={}"], "[3]: no row 3: the file has 2"),
        (
            ["--add", "[1].a:=1"],
            "[1].a: a row is given by its number, as [3]",
        ),
        (["--remove", "[2]"], "no row 2: the file has 2"),
        (
            ["--remove", "[]"],
            "[]: a row is given by its number, as [3]",
        ),
        (
            ["--remove", "[0].a"],
            "[0].a: a row is given by its number, as [3]",
        ),
    ] {
        let (code, out, told) = write(&args);
        let said = format!("trame: f.parquet: {why}\n");
        assert_eq!((code, out, told), (Some(1), vec![], said));
    }
    std::fs::remove_dir_all(dir).unwrap();
}

/// A number that its column has no room for is told, and so is what the file
/// had and has no more.
#[test]
fn what_a_written_file_loses_is_told() {
    let schema = "message m { required double a; }";
    let schema = Arc::new(parse_message_type(schema).unwrap());
    let properties = WriterProperties::builder().set_bloom_filter_enabled(true);
    let mut writer =
        SerializedFileWriter::new(Vec::new(), schema, Arc::new(properties.build())).unwrap();
    let mut rows = writer.next_row_group().unwrap();
    let mut column = rows.next_column().unwrap().unwrap();
    let typed = column.typed::<parquet::data_type::DoubleType>();
    typed.write_batch(&[1.5, 2.5], None, None).unwrap();
    column.close().unwrap();
    rows.close().unwrap();
    let dir = directory(
        "parquet-told",
        &[("f.parquet", writer.into_inner().unwrap())],
    );
    let set = "[0].a=0.12345678901234567890";
    let args = ["write", "--format", "parquet", "--set", set, "f.parquet"];
    let (code, bytes, err) = run_bytes(COMMAND, &dir, &args);
    let told = "trame: f.parquet: [0].a: 0.12345678901234567890 is rounded to \
                0.12345678901234568, which DOUBLE has room for\n\
                trame: f.parquet: row group 0: a: left out: its Bloom filter\n";
    assert_eq!((code, err.as_str()), (Some(0), told));
    assert!(bytes.starts_with(b"PAR1"));
    std::fs::remove_dir_all(dir).unwrap();
}

/// The rows that are printed of a file, changed, make another with the same
/// columns, however they are laid out.
#[test]
fn a_file_is_made_of_the_rows_that_are_printed() {
    let dir = directory("parquet-from", &[("f.parquet", file())]);
    let parse = |file: &str| run(COMMAND, &dir, &["parse", "--format", "parquet", file]).1;
    let write = |text: &str| {
        std::fs::write(dir.join("rows.json"), text).unwrap();
        let from = ["--from", "rows.json", "f.parquet"];
        let args = [&["write", "--format", "parquet"][..], &from].concat();
        run_bytes(COMMAND, &dir, &args)
    };
    let printed = parse("f.parquet");
    let more = printed.replacen("\"values\":[1]", "\"values\":[1,5]", 1);
    let more = more.replacen("\"values\":[2]", "\"values\":[2,6]", 1);
    assert_ne!(more, printed);
    for text in [&more, &more.replace(',', ",\n  ")] {
        let (code, bytes, err) = write(text);
        let told = "trame: f.parquet: the file is no longer said to be of ";
        assert!(code == Some(0) && err.starts_with(told), "{err}");
        assert_eq!(err.lines().count(), 1, "{err}");
        std::fs::write(dir.join("new.parquet"), bytes).unwrap();
        assert_eq!(parse("new.parquet"), more);
    }
    for (text, why) in [
        (
            more.replace("[1,5]", "[1,5.5]"),
            "line 1: row group 0: a[1]: a whole number is asked for, and 5.5 is given",
        ),
        (
            format!("\n\n{}", printed.replace("[2]", "[]")),
            "line 3: row group 0: b: 0 rows, where there are 1",
        ),
        (
            format!("{printed}\n{{"),
            "line 3, column 1: EOF while parsing an object",
        ),
    ] {
        let (code, out, err) = write(&text);
        let said = format!("trame: f.parquet: rows.json: {why}\n");
        assert_eq!((code, out, err), (Some(1), vec![], said));
    }
    std::fs::remove_dir_all(dir).unwrap();
}
