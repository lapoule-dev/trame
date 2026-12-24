//! Instances left out of a file: what the library gives and what the
//! `trame` command says, whichever engine ran.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_cli::{Checked, Data, Engine, LeftOut, Missing, Parser};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

fn parser(source: &str, engine: Engine) -> Parser {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}"))
}

/// A real file: the samples of `trame-core`.
fn sample(name: &str) -> Vec<u8> {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../trame-core/tests/data");
    fs::read(format!("{data}/{name}")).unwrap()
}

/// A directory of its own for a test, with these files.
fn directory(test: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let name = format!("trame-cli-left-out-{}-{test}", std::process::id());
    let dir = std::env::temp_dir().join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (name, content) in files {
        fs::write(dir.join(name), content).unwrap();
    }
    dir
}

/// The exit code, standard output and standard error of a run.
fn run_in(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let output = Command::new(TRAME)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (
        output.status.code(),
        text(output.stdout),
        text(output.stderr),
    )
}

/// Boxes that each say where a byte is, which must be at most 9; one more
/// read at byte 1; and a body that is a box, or a byte, by its kind.
const BOXES: &str = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: boxes
    type: box
    repeat: expr
    repeat-expr: n
  - id: kinds
    type: kind
    repeat: expr
    repeat-expr: 2
instances:
  first:
    pos: 1
    type: box
types:
  box:
    seq:
      - id: ofs
        type: u1
    instances:
      far:
        pos: ofs
        type: u1
        valid:
          max: 9
  kind:
    seq:
      - id: kind
        type: u1
      - id: body
        type:
          switch-on: kind
          cases:
            1: box
            _: u1
";

/// Two boxes, the second pointing past the end; a byte; a box that points
/// at a byte too large, which is the last of the file and in no field.
const BOXES_FILE: [u8; 8] = [2, 0, 9, 0, 5, 1, 7, 10];

const BOXES_DATA: &str = concat!(
    r#"{"n":2,"boxes":[{"ofs":0,"far":2},{"ofs":9}],"#,
    r#""kinds":[{"kind":0,"body":5},{"kind":1,"body":{"ofs":7}}],"#,
    r#""first":{"ofs":0,"far":2}}"#
);

fn boxes_left_out() -> Vec<LeftOut> {
    let far = |path: &str, why| LeftOut {
        path: path.into(),
        name: "t::box/far".into(),
        why,
    };
    vec![
        far("boxes/1/far", Missing::Outside),
        far("kinds/1/body/far", Missing::NoMatch),
    ]
}

const BOXES_LINES: &str = "\
trame: file.bin: left out: boxes/1/far (t::box/far): its position is not in its stream
trame: file.bin: left out: kinds/1/body/far (t::box/far): the bytes at its position do not match
";

/// A file checked to this byte, and what was left out of it.
fn told(end: usize, left_out: Vec<LeftOut>) -> Checked {
    Checked {
        end,
        left_out: Ok(left_out),
    }
}

#[test]
fn the_library_gives_the_data_and_what_was_left_out_of_it() {
    for engine in Engine::ALL {
        let parser = parser(BOXES, engine);
        assert!(parser.unread().is_empty());
        let data = parser.data(&BOXES_FILE).unwrap().expect("no match");
        let expected = Data {
            end: 7,
            json: BOXES_DATA.into(),
            left_out: boxes_left_out(),
            uncomputed: Vec::new(),
        };
        assert_eq!(data, expected, "{engine:?}");
        // Parsing alone gives the same data, and checking the same list,
        // from the few fields it records.
        let parsed = parser.parse(&BOXES_FILE).unwrap();
        assert_eq!(parsed, Some((7, BOXES_DATA.to_string())), "{engine:?}");
        let checked = parser.check_told(&BOXES_FILE).unwrap();
        assert_eq!(checked, Some(told(7, boxes_left_out())), "{engine:?}");
        assert_eq!(parser.check(&BOXES_FILE), Ok(Some(7)), "{engine:?}");
        let fields = parser.fields(&BOXES_FILE).unwrap().unwrap();
        assert_eq!(parser.left_out(&fields), boxes_left_out(), "{engine:?}");
        // Nothing left out is an empty list.
        let whole = [1, 0, 0, 5, 0, 6, 0, 0];
        let data = parser.data(&whole).unwrap().expect("no match");
        assert_eq!(data.left_out, Vec::new(), "{engine:?}");
        assert_eq!(parser.check_told(&whole), Ok(Some(told(6, Vec::new()))));
        // A file that does not match has none.
        assert_eq!(parser.data(&[9]), Ok(None), "{engine:?}");
        assert_eq!(parser.check_told(&[9]), Ok(None), "{engine:?}");
    }
}

#[test]
fn parse_prints_the_data_and_says_what_was_left_out() {
    let files: [(&str, &[u8]); 3] = [
        ("t.ksy", BOXES.as_bytes()),
        ("file.bin", &BOXES_FILE),
        ("whole.bin", &[1, 0, 0, 5, 0, 6]),
    ];
    let dir = directory("parse", &files);
    for engine in ["tiered", "compiled", "reference"] {
        let args = ["parse", "--engine", engine, "t.ksy", "file.bin"];
        let (code, out, err) = run_in(&dir, &args);
        // The file is what the description says: the code is that of one.
        assert_eq!(code, Some(0), "{engine}");
        assert_eq!(out, format!("{BOXES_DATA}\n"), "{engine}");
        assert_eq!(err, BOXES_LINES, "{engine}");
        // Each file has its own lines, and one with nothing left out none.
        let args = [
            "parse",
            "--engine",
            engine,
            "t.ksy",
            "whole.bin",
            "file.bin",
        ];
        let (code, out, err) = run_in(&dir, &args);
        let whole = concat!(
            r#"{"n":1,"boxes":[{"ofs":0,"far":1}],"#,
            r#""kinds":[{"kind":0,"body":5},{"kind":0,"body":6}],"#,
            r#""first":{"ofs":0,"far":1}}"#
        );
        assert_eq!(code, Some(0), "{engine}");
        assert_eq!(out, format!("{whole}\n{BOXES_DATA}\n"), "{engine}");
        assert_eq!(err, BOXES_LINES, "{engine}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn check_says_what_was_left_out_and_that_the_file_is_what_is_described() {
    let files: [(&str, &[u8]); 4] = [
        ("t.ksy", BOXES.as_bytes()),
        ("file.bin", &BOXES_FILE),
        ("more.bin", &[1, 9, 0, 5, 0, 6, 0]),
        ("not.bin", &[9]),
    ];
    let dir = directory("check", &files);
    for engine in ["tiered", "compiled", "reference"] {
        let args = ["check", "--engine", engine, "t.ksy", "file.bin"];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!(code, Some(0), "{engine}");
        // The last field read is one of the data, not what says that an
        // instance was left out.
        let last = "the last field read is kinds/1/body/ofs, which ends at byte 7";
        assert_eq!(
            out,
            format!("file.bin: ok, 7 of 8 bytes, {last}\n"),
            "{engine}"
        );
        assert_eq!(err, BOXES_LINES, "{engine}");
        let args = ["check", "--engine", engine, "t.ksy", "more.bin", "not.bin"];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!(code, Some(1), "{engine}");
        let last = "the last field read is kinds/1/body, which ends at byte 6";
        let expected = format!("more.bin: ok, 6 of 7 bytes, {last}\nnot.bin: no\n");
        assert_eq!(out, expected, "{engine}");
        let lines: Vec<&str> = err.lines().collect();
        let left = "left out: boxes/0/far (t::box/far): its position is not in its stream";
        assert_eq!(lines[0], format!("trame: more.bin: {left}"), "{engine}");
        let left = "left out: first/far (t::box/far): its position is not in its stream";
        assert_eq!(lines[1], format!("trame: more.bin: {left}"), "{engine}");
        assert_eq!(lines[2], "trame: not.bin: not what the description says");
        assert_eq!(lines.len(), 4, "{err}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_instance_asked_for_is_an_error_and_one_that_no_file_has_is_told_apart() {
    let source = "\
meta:
  id: t
seq:
  - id: a
    type: u1
  - id: x
    size: asked
instances:
  asked:
    pos: a
    type: u1
  spare:
    pos: a + 1
    type: u1
  packed:
    pos: 0
    size: 1
    process: mine([])
";
    let files: [(&str, &[u8]); 3] = [
        ("t.ksy", source.as_bytes()),
        ("file.bin", &[1, 0]),
        ("short.bin", &[5, 0]),
    ];
    let dir = directory("asked", &files);
    // What the parser reads in no file is said once, and what it could not
    // read in this one with the file.
    let (code, out, err) = run_in(&dir, &["parse", "t.ksy", "file.bin"]);
    assert_eq!(
        (code, out.as_str()),
        (Some(0), "{\"a\":1,\"x\":\"\",\"asked\":0}\n")
    );
    let expected = "\
trame: instances read at a position are not printed: t/packed
trame: file.bin: left out: spare (t/spare): the bytes at its position do not match
";
    assert_eq!(err, expected);
    // The sequence asks for the other: without it the file does not match.
    for command in ["parse", "check"] {
        let (code, out, err) = run_in(&dir, &[command, "t.ksy", "short.bin"]);
        assert_eq!(code, Some(1), "{command}");
        assert!(out == "null\n" || out == "short.bin: no\n", "{out}");
        assert!(
            err.contains("trame: short.bin: not what the description says"),
            "{err}"
        );
        assert!(!err.contains("left out"), "{err}");
    }
    let (_, _, err) = run_in(&dir, &["check", "t.ksy", "short.bin"]);
    let why = "asked is read at byte 5, past the end of the file at byte 2";
    assert!(err.contains(why), "{err}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_element_is_told_by_its_number_whatever_the_others_are() {
    // Every other element is a byte, which can hold no instance: checking
    // keeps them all the same, for the numbers of those after them.
    let source = "\
meta:
  id: t
seq:
  - id: items
    type:
      switch-on: _index % 2
      cases:
        1: box
        _: u1
    repeat: expr
    repeat-expr: 4
types:
  box:
    seq:
      - id: ofs
        type: u1
    instances:
      far:
        pos: ofs
        type: u1
";
    let left = |path: &str| LeftOut {
        path: path.into(),
        name: "t::box/far".into(),
        why: Missing::Outside,
    };
    for engine in Engine::ALL {
        let parser = parser(source, engine);
        let data = parser.data(&[5, 9, 6, 8]).unwrap().expect("no match");
        assert_eq!(data.json, r#"{"items":[5,{"ofs":9},6,{"ofs":8}]}"#);
        let expected = vec![left("items/1/far"), left("items/3/far")];
        assert_eq!(data.left_out, expected, "{engine:?}");
        let checked = parser.check_told(&[5, 9, 6, 8]).unwrap();
        assert_eq!(checked, Some(told(4, expected)), "{engine:?}");
        let checked = parser.check_told(&[5, 0, 6, 8]).unwrap();
        assert_eq!(
            checked,
            Some(told(4, vec![left("items/3/far")])),
            "{engine:?}"
        );
    }
}

/// The end of a ZIP archive, written here for the test: the record that
/// ends the file, the one before it in a ZIP64 archive, and the entries
/// of the directory, each with what it says of its file.
const ZIP: &str = "
meta:
  id: zip_end
  endian: le
instances:
  end:
    pos: _io.size - 22
    type: end_record
  locator:
    pos: _io.size - 42
    type: locator
  entries:
    pos: end.directory_at
    type: entry
    repeat: expr
    repeat-expr: end.entries
types:
  end_record:
    seq:
      - id: magic
        contents: [0x50, 0x4b, 5, 6]
      - id: skipped
        size: 6
      - id: entries
        type: u2
      - id: directory_size
        type: u4
      - id: directory_at
        type: u4
  locator:
    seq:
      - id: magic
        contents: [0x50, 0x4b, 6, 7]
  entry:
    seq:
      - id: magic
        contents: [0x50, 0x4b, 1, 2]
      - id: skipped
        size: 24
      - id: name_size
        type: u2
      - id: extra_size
        type: u2
      - id: comment_size
        type: u2
      - id: more
        size: 8
      - id: at
        type: u4
      - id: name
        size: name_size
      - id: rest
        size: extra_size + comment_size
    instances:
      file:
        pos: at
        type: file
      zip64:
        pos: at + 1000
        size: 4
  file:
    seq:
      - id: magic
        contents: [0x50, 0x4b, 3, 4]
";

#[test]
fn the_engines_say_the_same_of_real_files() {
    let zip = sample("tiny.zip");
    let lists: Vec<_> = Engine::ALL
        .into_iter()
        .map(|engine| {
            let parser = parser(ZIP, engine);
            assert!(parser.unread().is_empty());
            let data = parser.data(&zip).unwrap().expect("no match");
            let checked = parser.check_told(&zip).unwrap().expect("no match");
            assert_eq!(checked, told(data.end, data.left_out.clone()), "{engine:?}");
            // A file of another kind, and the archive cut short.
            for other in [&sample("tiny.png")[..], &zip[..250], &zip[..60], &[]] {
                let data = parser.data(other).unwrap().expect("no match");
                let checked = parser.check_told(other).unwrap().expect("no match");
                assert_eq!(checked, told(data.end, data.left_out), "{engine:?}");
            }
            data
        })
        .collect();
    assert_eq!(lists[0], lists[1]);
    assert_eq!(lists[0], lists[2]);
    // The archive has two files and is not a ZIP64 one.
    let told: Vec<_> = lists[0].left_out.iter().map(LeftOut::to_string).collect();
    let expected = [
        "locator (zip_end/locator): the bytes at its position do not match",
        "entries/0/zip64 (zip_end::entry/zip64): its position is not in its stream",
        "entries/1/zip64 (zip_end::entry/zip64): its position is not in its stream",
    ];
    assert_eq!(told, expected);
    assert!(lists[0].json.contains(r#""name":"68656c6c6f2e747874""#));
    assert_eq!(
        lists[0]
            .json
            .matches(r#""file":{"magic":"504b0304"}"#)
            .count(),
        2
    );
}

/// A list: each node says where the next one is, and 0 ends it.
const LIST: &str = "
meta:
  id: list
  endian: le
seq:
  - id: next
    type: u2
instances:
  then:
    pos: next
    type: list
    if: next != 0
";

/// A list of so many nodes after the first, one after the other.
fn list(nodes: u16) -> Vec<u8> {
    let places = (1..=nodes).map(|node| 2 * node).chain([0]);
    places.flat_map(u16::to_le_bytes).collect()
}

#[test]
fn a_list_through_instances_is_read_as_deep_as_a_run_goes() {
    // Each node is read inside the one before, as deep as the bound on
    // depth lets it: seven operations a node. The next one is then left
    // out, and checking says the same as reading does.
    for engine in [Engine::Reference, Engine::Compiled] {
        let parser = parser(LIST, engine);
        let data = parser.data(&list(140)).unwrap().expect("no match");
        assert_eq!(data.left_out, Vec::new());
        assert_eq!(data.json.matches("next").count(), 141);
        for nodes in [165, 180, 2000] {
            let data = parser.data(&list(nodes)).unwrap().expect("no match");
            assert_eq!(data.json.matches("next").count(), 145);
            let next = LeftOut {
                path: ["then"; 145].join("/"),
                name: "list/then".into(),
                why: Missing::TooDeep,
            };
            assert_eq!(data.left_out, [next]);
            let checked = parser.check_told(&list(nodes));
            assert_eq!(checked, Ok(Some(told(2, data.left_out))));
        }
        // A list that leaves the file is told at the node where it does.
        let mut cut = list(3);
        cut.truncate(6);
        let checked = parser.check_told(&cut).unwrap().expect("no match");
        let left: Vec<_> = checked
            .left_out
            .unwrap()
            .iter()
            .map(LeftOut::to_string)
            .collect();
        assert_eq!(
            left,
            ["then/then/then (list/then): the bytes at its position do not match"]
        );
    }
}

/// A list whose nodes follow one another, each in a structure of its own: a
/// field that may hold an instance left out, on the way from a node to the
/// next, and that the file cannot do without. The last one is 0, or 1 when
/// it has an instance that is not there.
const BOXED: &str = "
meta:
  id: boxed
  endian: le
seq:
  - id: node
    type: node
types:
  node:
    seq:
      - id: next
        type: u2
      - id: then
        type: boxed
        if: next > 1
    instances:
      far:
        pos: 60000
        type: u1
        if: next == 1
";

#[test]
fn a_file_too_deep_for_what_says_where_is_checked_all_the_same() {
    for engine in [Engine::Reference, Engine::Compiled] {
        let parser = parser(BOXED, engine);
        // The longest list that is checked: searched, with a bound.
        let checks = |nodes: u16| parser.check(&list(nodes)).is_ok();
        let (mut reads, mut gives_up) = (1, 2000);
        assert!(checks(reads) && !checks(gives_up));
        while gives_up - reads > 1 {
            let middle = (reads + gives_up) / 2;
            match checks(middle) {
                true => reads = middle,
                false => gives_up = middle,
            }
        }
        // At that length the file matches, and what was left out of it is
        // not told: the engine gave up on the plan that would.
        let end = |nodes: u16| 2 * (usize::from(nodes) + 1);
        let checked = parser.check_told(&list(reads)).unwrap().expect("no match");
        assert_eq!(
            (checked.end, checked.left_out),
            (end(reads), Err(plan::Error::TooDeep)),
            "{engine:?}"
        );
        assert_eq!(
            parser.check_told(&list(gives_up)),
            Err(plan::Error::TooDeep)
        );
        // A shorter one is told.
        let mut half = list(reads / 2);
        assert_eq!(
            parser.check_told(&half),
            Ok(Some(told(end(reads / 2), Vec::new())))
        );
        half[2 * usize::from(reads / 2)] = 1;
        let checked = parser.check_told(&half).unwrap().expect("no match");
        assert_eq!(checked.left_out.map(|left| left.len()), Ok(1), "{engine:?}");
    }
    // The command says so, and that the file is what is described.
    let nodes = {
        let parser = parser(BOXED, Engine::Reference);
        (1..2000)
            .rev()
            .find(|&nodes| parser.check(&list(nodes)).is_ok())
            .unwrap()
    };
    let files: [(&str, &[u8]); 2] = [("boxed.ksy", BOXED.as_bytes()), ("deep.bin", &list(nodes))];
    let dir = directory("deep", &files);
    for engine in ["tiered", "compiled", "reference"] {
        let args = ["check", "--engine", engine, "boxed.ksy", "deep.bin"];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!(code, Some(0), "{engine}: {err}");
        let len = 2 * (nodes + 1);
        let ok = format!("deep.bin: ok, {len} of {len} bytes");
        assert!(out.starts_with(&ok), "{engine}: {out}");
        let line = "trame: deep.bin: what was left out is not told: ";
        let lines: Vec<&str> = err.lines().collect();
        assert_eq!(lines.len(), 1, "{engine}: {err}");
        assert!(lines[0].starts_with(line), "{engine}: {err}");
        assert!(
            lines[0].ends_with(&plan::Error::TooDeep.to_string()),
            "{engine}: {err}"
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_last_field_read_is_one_of_the_data() {
    let source = "\
meta:
  id: t
seq:
  - id: a
    type: u1
  - id: inner
    type: holder
instances:
  far:
    pos: 9
    type: u1
types:
  holder:
    seq:
      - id: b
        type: u1
    instances:
      far:
        pos: 9
        type: u1
";
    let parser = parser(source, Engine::Reference);
    let fields = parser.fields(&[1, 2, 3]).unwrap().unwrap();
    assert_eq!(parser.left_out(&fields).len(), 2);
    // The mark of the structure is in it, and that of the file after it.
    assert_eq!(parser.last_read(&fields), Some(("inner/b".into(), 2)));
    // Nothing but marks is no field read.
    let only = source.replace(
        "  - id: a\n    type: u1\n  - id: inner\n    type: holder\n",
        "",
    );
    let parser = self::parser(&only.replacen("seq:\n", "seq: []\n", 1), Engine::Reference);
    let fields = parser.fields(&[1, 2, 3]).unwrap().unwrap();
    assert_eq!(parser.left_out(&fields).len(), 1);
    assert_eq!(parser.last_read(&fields), None);
}
