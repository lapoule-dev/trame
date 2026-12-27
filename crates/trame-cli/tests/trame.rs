//! The `trame` command, run as a user runs it, on real files.

use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use trame_cli::formats::{Format, Formats};
use trame_testing::command::{self, directory};

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

/// A description of this crate's tests.
fn description(name: &str) -> String {
    format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// A real file: the samples of `trame-core`.
fn sample(name: &str) -> String {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../trame-core/tests/data");
    format!("{data}/{name}")
}

/// The exit code, standard output and standard error of a run.
fn run_in(dir: &Path, args: &[impl AsRef<OsStr>]) -> (Option<i32>, String, String) {
    command::run(TRAME, dir, args)
}

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    run_in(Path::new("."), args)
}

/// What the PNG holds, as `struct` and `zlib` of Python 3 read it: a
/// picture of 3 by 2, eight bits deep, in true colour.
const PNG_DATA: &str = concat!(
    r#"{"signature":"89504e470d0a1a0a","chunks":["#,
    r#"{"length":13,"type":{"name":"ihdr","value":1229472850},"#,
    r#""body":{"width":3,"height":2,"bit_depth":8,"#,
    r#""color_type":{"name":"truecolor","value":2},"#,
    r#""compression":0,"filter":0,"interlaced":0},"crc":303493453},"#,
    r#"{"length":28,"type":{"name":"idat","value":1229209940},"#,
    r#""body":"78da636060646266616563e760e0e4e2e6e1e5e3171004000401009a","#,
    r#""crc":4238922739},"#,
    r#"{"length":0,"type":{"name":"iend","value":1229278788},"body":"","crc":2923585666}"#,
    "]}\n"
);

/// What the WAV holds: two chunks of sixteen bytes.
const WAV_DATA: &str = concat!(
    r#"{"magic":"52494646","size":52,"body":{"form":"WAVE","chunks":["#,
    r#"{"id":"fmt ","size":16,"data":"0100020044ac000010b1020004001000","pad":""},"#,
    r#"{"id":"data","size":16,"data":"0000ffffe80318fcff7f00800c00f4ff","pad":""}"#,
    "]}}\n"
);

#[test]
fn parse_prints_the_data_of_real_files() {
    let (png, wav) = (sample("tiny.png"), sample("tiny.wav"));
    let (code, out, err) = run(&["parse", &description("png.ksy"), &png]);
    assert_eq!((code, out.as_str(), err.as_str()), (Some(0), PNG_DATA, ""));
    let (code, out, err) = run(&["parse", &description("riff.ksy"), &wav]);
    assert_eq!((code, out.as_str(), err.as_str()), (Some(0), WAV_DATA, ""));
    // One line for each file, in the order they are given.
    let (code, out, err) = run(&["parse", &description("png.ksy"), &png, &png]);
    assert_eq!(
        (code, out, err),
        (Some(0), PNG_DATA.repeat(2), String::new())
    );
}

#[test]
fn the_data_is_the_same_whichever_engine_ran() {
    let files = [
        ("png.ksy", "tiny.png", PNG_DATA),
        ("riff.ksy", "tiny.wav", WAV_DATA),
    ];
    for (format, file, data) in files {
        for engine in ["tiered", "compiled", "reference"] {
            let (format, file) = (description(format), sample(file));
            // Options go anywhere after the command.
            let (code, out, err) = run(&["parse", &format, "--engine", engine, &file]);
            assert_eq!(
                (code, out.as_str(), err.as_str()),
                (Some(0), data, ""),
                "{engine}"
            );
            let (code, out, _) = run(&["check", "--engine", engine, &format, &file]);
            assert_eq!(code, Some(0), "{engine}");
            assert!(out.ends_with(" bytes\n"), "{engine}: {out}");
        }
    }
}

#[test]
fn a_file_that_is_not_what_the_description_says_is_null_and_an_error() {
    let (png, wav) = (sample("tiny.png"), sample("tiny.wav"));
    let missing = "/nowhere/at/all.png";
    let (code, out, err) = run(&["parse", &description("png.ksy"), &wav, &png, missing]);
    assert_eq!(code, Some(1));
    assert_eq!(out, format!("null\n{PNG_DATA}null\n"));
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 2, "{err}");
    assert_eq!(
        lines[0],
        format!("trame: {wav}: not what the description says")
    );
    assert!(
        lines[1].starts_with("trame: /nowhere/at/all.png: "),
        "{err}"
    );
    // The last file alone decides nothing: one that fails is enough.
    let (code, out, _) = run(&["parse", &description("png.ksy"), &wav, &png]);
    assert_eq!((code, out), (Some(1), format!("null\n{PNG_DATA}")));
}

/// The files are read side by side, and nobody sees it: what is printed is
/// in their order on both outputs.
#[test]
fn what_is_printed_is_the_same_however_many_files_are_read_at_once() {
    let (png, wav) = (sample("tiny.png"), sample("tiny.wav"));
    let format = description("png.ksy");
    let mut files: Vec<&str> = [&*png, &*wav, &*png, "/nowhere/at/all.png"].repeat(20);
    files.push(&png);
    for command in ["parse", "check"] {
        let printed = |jobs: &[&str]| run(&[&[command], jobs, &[&format], &files[..]].concat());
        let one = printed(&["--jobs", "1"]);
        assert_eq!(one.0, Some(1));
        assert_eq!(one.1.lines().count(), files.len());
        for jobs in [&["--jobs", "3"][..], &["--jobs", "200"], &[]] {
            assert_eq!(printed(jobs), one, "{command} {jobs:?}");
        }
    }
}

#[test]
fn check_says_how_much_of_each_file_is_read_and_prints_no_data() {
    let (png, wav) = (sample("tiny.png"), sample("tiny.wav"));
    let (code, out, err) = run(&["check", &description("png.ksy"), &png]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert_eq!(out, format!("{png}: ok, 85 of 85 bytes\n"));

    let missing = "/nowhere/at/all.png";
    let (code, out, err) = run(&["check", &description("riff.ksy"), &wav, &png, missing]);
    assert_eq!(code, Some(1));
    let expected = format!("{wav}: ok, 60 of 60 bytes\n{png}: no\n{missing}: no\n");
    assert_eq!(out, expected);
    let lines: Vec<&str> = err.lines().collect();
    assert_eq!(lines.len(), 3, "{err}");
    assert_eq!(
        lines[0],
        format!("trame: {png}: not what the description says")
    );
    let why = "expected the bytes 52 49 46 46 (\"RIFF\"), found 89 50 4e 47";
    assert_eq!(
        lines[1],
        format!("trame: {png}: at byte 0, in magic: {why}")
    );
    assert!(
        lines[2].starts_with("trame: /nowhere/at/all.png: "),
        "{err}"
    );

    // A description that stops before the end of a file says where.
    let start = "meta:\n  id: start\nseq:\n  - id: signature\n    size: 8\n";
    let dir = directory("check", &[("start.ksy", start.as_bytes())]);
    let start = dir.join("start.ksy");
    let (code, out, err) = run(&["check", start.to_str().unwrap(), &png]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    let last = "the last field read is signature, which ends at byte 8";
    assert_eq!(out, format!("{png}: ok, 8 of 85 bytes, {last}\n"));
    fs::remove_dir_all(dir).unwrap();
}

/// A magic, then chunks to the end: a kind that must be 1, a length, a body.
const CHUNKS: &str = "\
meta:
  id: chunks
seq:
  - id: magic
    contents: TRAM
  - id: chunks
    type: chunk
    repeat: eos
types:
  chunk:
    seq:
      - id: kind
        type: u1
        valid: 1
      - id: len
        type: u1
      - id: body
        size: len
";

#[test]
fn check_says_where_a_file_stopped_and_why() {
    let start = "meta:\n  id: start\nseq:\n  - id: magic\n    contents: TRAM\n  \
                 - id: n\n    type: u1\n";
    let empty = "meta:\n  id: empty\nseq:\n  - id: n\n    type: u1\n    if: false\n";
    let files: [(&str, &[u8]); 8] = [
        ("chunks.ksy", CHUNKS.as_bytes()),
        ("start.ksy", start.as_bytes()),
        ("empty.ksy", empty.as_bytes()),
        ("magic", b"MART\x01\x00"),
        ("short", b"TRAM\x01\x00\x01\x09z"),
        ("kind", b"TRAM\x02\x00"),
        ("whole", b"TRAM\x01\x01z"),
        ("longer", b"TRAM\x07xx"),
    ];
    let dir = directory("why", &files);
    let not = |file: &str| format!("trame: {file}: not what the description says\n");
    let why = |file: &str, lines: &[&str]| {
        let lines = lines.iter().map(|line| format!("trame: {file}: {line}\n"));
        not(file) + &lines.collect::<String>()
    };
    let expected = [
        why(
            "magic",
            &[
                "at byte 0, in magic: expected the bytes 54 52 41 4d (\"TRAM\"), \
               found 4d 41 52 54 (\"MART\")",
            ],
        ),
        why(
            "short",
            &["at byte 8, in chunks/1/body: \
               the end comes too soon: 9 bytes wanted, 1 left"],
        ),
        why(
            "kind",
            &["at byte 5, in chunks/0, after chunks/0/kind: a check does not hold"],
        ),
    ];
    for engine in ["tiered", "compiled", "reference"] {
        let args = [
            "check",
            "--engine",
            engine,
            "chunks.ksy",
            "magic",
            "short",
            "kind",
            "whole",
        ];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!(code, Some(1), "{engine}");
        let lines = "magic: no\nshort: no\nkind: no\nwhole: ok, 7 of 7 bytes\n";
        assert_eq!(out, lines, "{engine}");
        assert_eq!(err, expected.concat(), "{engine}");

        // A file read in part: the last field read.
        let args = ["check", "--engine", engine, "start.ksy", "longer"];
        let (code, out, err) = run_in(&dir, &args);
        let line = "longer: ok, 5 of 7 bytes, the last field read is n, which ends at byte 5\n";
        assert_eq!((code, out.as_str(), err.as_str()), (Some(0), line, ""));
        let args = ["check", "--engine", engine, "empty.ksy", "longer"];
        let (code, out, _) = run_in(&dir, &args);
        let line = "longer: ok, 0 of 7 bytes, no field is read\n";
        assert_eq!((code, out.as_str()), (Some(0), line));

        // Parsing says what it said.
        let args = ["parse", "--engine", engine, "chunks.ksy", "magic"];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!((code, out.as_str()), (Some(1), "null\n"));
        assert_eq!(err, not("magic"));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn the_commands_write_to_standard_output_and_to_no_file() {
    let byte = "meta:\n  id: byte\nseq:\n  - id: value\n    type: u1\n";
    let files: [(&str, &[u8]); 2] = [("byte.ksy", byte.as_bytes()), ("file.bin", &[7])];
    let dir = directory("output", &files);
    let held = || {
        let names = fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name());
        let mut names: Vec<_> = names.collect();
        names.sort();
        names
    };
    let before = held();
    assert_eq!(before, ["byte.ksy", "file.bin"]);
    for engine in ["tiered", "compiled", "reference"] {
        let args = [
            "parse",
            "--engine",
            engine,
            "byte.ksy",
            "file.bin",
            "missing.bin",
        ];
        let (code, out, _) = run_in(&dir, &args);
        assert_eq!((code, out.as_str()), (Some(1), "{\"value\":7}\nnull\n"));
        let args = ["check", "--engine", engine, "byte.ksy", "file.bin"];
        let (code, out, _) = run_in(&dir, &args);
        assert_eq!(
            (code, out.as_str()),
            (Some(0), "file.bin: ok, 1 of 1 bytes\n")
        );
    }
    // No option names a file to write.
    for option in ["--output", "-o"] {
        let args = ["parse", option, "out.json", "byte.ksy", "file.bin"];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{option}");
        let start = format!("trame: unknown option: {option}\n");
        assert!(err.starts_with(&start), "{err}");
    }
    // A name that starts with a dash is a file once it is a path.
    fs::write(dir.join("-.bin"), [8]).unwrap();
    let (code, out, _) = run_in(&dir, &["parse", "byte.ksy", "./-.bin"]);
    assert_eq!((code, out.as_str()), (Some(0), "{\"value\":8}\n"));
    fs::remove_file(dir.join("-.bin")).unwrap();
    assert_eq!(held(), before);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn arguments_that_make_no_command_are_refused() {
    let (format, png) = (description("png.ksy"), sample("tiny.png"));
    let cases: [(&[&str], &str); 40] = [
        (&[], "no command"),
        (&["read", &format, &png], "unknown command: read"),
        (
            &["--engine", "compiled", "parse", &format, &png],
            "unknown command: --engine",
        ),
        (&["parse"], "no description"),
        (&["parse", &format], "no file"),
        (&["check", &format, "--engine", "compiled"], "no file"),
        (&["parse", &format, &png, "--engine"], "--engine: no name"),
        (
            &["parse", "--engine", "fast", &format, &png],
            "--engine: unknown engine: fast",
        ),
        (&["check", &format, &png, "--root"], "--root: no directory"),
        (
            &["check", "--verbose", &format, &png],
            "unknown option: --verbose",
        ),
        (
            &["check", &format, "-", &png, "-"],
            "-: the standard input is one file",
        ),
        (
            &["parse", "--format", "parquet", "-"],
            "--format parquet: - is not taken, a file is read by parts",
        ),
        (&["check", &format, &png, "--jobs"], "--jobs: no count"),
        (
            &["parse", "--jobs", "0", &format, &png],
            "--jobs: not a count above zero: 0",
        ),
        (&["parse", &png, "--format"], "--format: no name"),
        (&["check", "--format", "json"], "no file"),
        (
            &["parse", "--format", "json", "--root", ".", &png],
            "--format: -I, --root, --param and --warnings are for a description",
        ),
        (
            &["parse", "--format", "json", "--param", "a=1", &png],
            "--format: -I, --root, --param and --warnings are for a description",
        ),
        (
            &["write", &format, &png],
            "write: nothing to change, --set, --add or --remove says what",
        ),
        (&["write", &format, &png, "--set"], "--set: no name"),
        (
            &["write", &format, &png, "--set", "a"],
            "--set: no value: a",
        ),
        (
            &["write", "--set", "a=1", &format, &png, &png],
            "write: one file at a time",
        ),
        (
            &["parse", "--set", "a=1", &format, &png],
            "--set, --add and --remove are for write",
        ),
        (
            &["check", "--remove", "a", &format, &png],
            "--set, --add and --remove are for write",
        ),
        (
            &["write", "--add", "a[]=1", &format, &png],
            "--add: it takes JSON, as PATH:=JSON",
        ),
        (&["write", &format, &png, "--add"], "--add: no name"),
        (&["write", &format, &png, "--remove"], "--remove: no path"),
        (
            &[
                "write", "--format", "parquet", "--set", "a=1", "--column", "a", &png,
            ],
            "write: --column, --column-index and --row-group are for parse and check",
        ),
        (&["parse", "--from", "-", &format], "--from is for write"),
        (
            &["write", "--from", "-", &format, &png],
            "--from: it takes no file",
        ),
        (
            &["write", "--from", "-", "--set", "a=1", &format],
            "--from: it takes no --set, --add nor --remove",
        ),
        (&["write", &format, "--from"], "--from: no file"),
        (
            &["write", "--adjust", "--set", "a=1", &format, &png],
            "--adjust is for write --from, and not for --format parquet",
        ),
        (
            &["write", "--format", "parquet", "--from", "-"],
            "--from: a file of Parquet gives its columns",
        ),
        (
            &[
                "write", "--adjust", "--format", "parquet", "--from", "-", &png,
            ],
            "--adjust is for write --from, and not for --format parquet",
        ),
        (&["parse", "--each"], "--each: no field"),
        (
            &["check", "--each", "chunks", &format, &png],
            "--each is for parse, without --whole nor --format parquet",
        ),
        (
            &["parse", "--each", "chunks", &format, &png, &png],
            "--each: one file at a time",
        ),
        (
            &["check", "--whole", &format, &png],
            "--whole is for parse, and not for --format parquet",
        ),
        (
            &["formats", "json"],
            "formats: it takes --licences and nothing else",
        ),
    ];
    for (args, message) in cases {
        let (code, out, err) = run(args);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{args:?}");
        let start = format!("trame: {message}\n\nusage: trame parse ");
        assert!(err.starts_with(&start), "{args:?}: {err}");
        assert!(err.ends_with("(default: where DESCRIPTION is)\n"), "{err}");
    }
}

#[test]
fn a_description_that_gives_no_parser_is_refused() {
    let png = sample("tiny.png");
    let refused = "\
meta:
  id: t
seq:
  - id: kind
    type: str
    size: 1
    encoding: KOI8-U
  - id: body
    type:
      switch-on: kind.to_i
      cases:
        'kind == kind ? 1 : 2': u1
";
    let dir = directory("refused", &[("t.ksy", refused.as_bytes())]);
    let description = dir.join("t.ksy");
    for command in ["parse", "check"] {
        let (code, out, err) = run(&[command, description.to_str().unwrap(), &png]);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{command}");
        let expected = "\
trame: not said by a plan yet:
  t/body: encoding/KOI8-U
  t/body: encoding/KOI8-U for a string that is measured
";
        assert_eq!(err, expected, "{command}");
        let (code, out, err) = run(&[command, "/nowhere/at/all.ksy", &png]);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{command}");
        // Where it should be is looked at first.
        assert!(err.starts_with("trame: /nowhere/at: "), "{err}");
        let missing = dir.join("missing.ksy");
        let (code, out, err) = run(&[command, missing.to_str().unwrap(), &png]);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{command}");
        let start = format!("trame: {}: ", missing.display());
        assert!(err.starts_with(&start), "{err}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn imports_are_read_beside_the_description_or_from_the_root() {
    let first = "\
meta:
  id: first
  imports:
    - /common/byte
seq:
  - id: one
    type: byte
";
    let beside = first.replace("/common/byte", "common/byte");
    let byte = "meta:\n  id: byte\nseq:\n  - id: value\n    type: u1\n";
    let other = byte.replace("u1", "s1");
    let files: [(&str, &[u8]); 5] = [
        ("formats/first.ksy", first.as_bytes()),
        ("formats/beside.ksy", beside.as_bytes()),
        ("formats/common/byte.ksy", byte.as_bytes()),
        ("common/byte.ksy", other.as_bytes()),
        ("file.bin", &[0xff]),
    ];
    let dir = directory("imports", &files);
    let formats = dir.join("formats");
    let unsigned = "{\"one\":{\"value\":255}}\n";
    let signed = "{\"one\":{\"value\":-1}}\n";
    // Without a root, `/` is where the description is.
    let args = ["parse", "formats/first.ksy", "file.bin"];
    assert_eq!(
        run_in(&dir, &args),
        (Some(0), unsigned.into(), String::new())
    );
    let args = ["parse", "first.ksy", "../file.bin"];
    assert_eq!(
        run_in(&formats, &args),
        (Some(0), unsigned.into(), String::new())
    );
    let args = ["parse", "formats/beside.ksy", "file.bin"];
    assert_eq!(
        run_in(&dir, &args),
        (Some(0), unsigned.into(), String::new())
    );
    // With one, it is the root, before or after the description.
    let args = ["parse", "--root", ".", "formats/first.ksy", "file.bin"];
    assert_eq!(run_in(&dir, &args), (Some(0), signed.into(), String::new()));
    let args = ["parse", "formats/first.ksy", "file.bin", "--root", "."];
    assert_eq!(run_in(&dir, &args), (Some(0), signed.into(), String::new()));
    let args = ["check", "--root", "..", "first.ksy", "../file.bin"];
    let expected = "../file.bin: ok, 1 of 1 bytes\n";
    assert_eq!(
        run_in(&formats, &args),
        (Some(0), expected.into(), String::new())
    );
    // A root that has no such description.
    let (code, out, err) = run_in(
        &dir,
        &["parse", "--root", "common", "formats/first.ksy", "file.bin"],
    );
    assert_eq!((code, out.as_str()), (Some(2), ""), "{err}");
    assert!(err.starts_with("trame: "), "{err}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn an_engine_that_gives_up_is_an_error_for_that_file_only() {
    let deep = "\
meta:
  id: deep
seq:
  - id: more
    type: u1
  - id: inner
    type: deep
    if: more == 1
";
    let files: [(&str, &[u8]); 3] = [
        ("deep.ksy", deep.as_bytes()),
        ("deep.bin", &[1; 5000]),
        ("flat.bin", &[1, 0]),
    ];
    let dir = directory("deep", &files);
    for engine in ["tiered", "compiled", "reference"] {
        let args = [
            "parse", "--engine", engine, "deep.ksy", "deep.bin", "flat.bin",
        ];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!(code, Some(1), "{engine}");
        assert_eq!(
            out, "null\n{\"more\":1,\"inner\":{\"more\":0}}\n",
            "{engine}"
        );
        assert_eq!(
            err,
            "trame: deep.bin: operations nested more than 1024 deep\n"
        );
        let args = [
            "check", "--engine", engine, "deep.ksy", "deep.bin", "flat.bin",
        ];
        let (code, out, err) = run_in(&dir, &args);
        assert_eq!(code, Some(1), "{engine}");
        assert_eq!(
            out, "deep.bin: no\nflat.bin: ok, 2 of 2 bytes\n",
            "{engine}"
        );
        assert_eq!(
            err,
            "trame: deep.bin: operations nested more than 1024 deep\n"
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn parse_says_which_instances_it_does_not_print() {
    let source = "\
meta:
  id: t
seq:
  - id: a
    type: u1
instances:
  far:
    pos: 0
    size: 1
    process: mine([])
  further:
    pos: 1
    size: 1
    process: mine([])
  near:
    pos: 1
    type: u1
";
    let files: [(&str, &[u8]); 2] = [("t.ksy", source.as_bytes()), ("file.bin", &[7, 8])];
    let dir = directory("unread", &files);
    let (code, out, err) = run_in(&dir, &["parse", "t.ksy", "file.bin"]);
    assert_eq!((code, out.as_str()), (Some(0), "{\"a\":7,\"near\":8}\n"));
    let expected = "trame: instances read at a position are not printed: t/far, t/further\n";
    assert_eq!(err, expected);
    // Checking prints no data: nothing is missing from it.
    let (code, out, err) = run_in(&dir, &["check", "t.ksy", "file.bin"]);
    let expected = "file.bin: ok, 1 of 2 bytes, the last field read is a, which ends at byte 1\n";
    assert_eq!((code, out.as_str(), err.as_str()), (Some(0), expected, ""));
    fs::remove_dir_all(dir).unwrap();
}

/// Names that are not text are names all the same.
#[cfg(unix)]
#[test]
fn a_name_that_is_not_text_is_a_file_or_an_error_and_never_a_crash() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let byte = "meta:\n  id: byte\nseq:\n  - id: value\n    type: u1\n";
    let dir = directory("names", &[("byte.ksy", byte.as_bytes())]);
    let name = || OsString::from_vec(vec![b'f', 0xff, b'.', b'b']);
    let nowhere = || OsString::from_vec(vec![b'd', 0xfe]);
    let text = |part: &str| OsString::from(part);
    // Some file systems only take names that are text: the file is then
    // missing, which is an error of that file like any other.
    let written = fs::write(dir.join(name()), [9]).is_ok();
    let (code, out, err) = run_in(&dir, &[text("parse"), text("byte.ksy"), name()]);
    match written {
        true => assert_eq!(
            (code, out.as_str(), err.as_str()),
            (Some(0), "{\"value\":9}\n", "")
        ),
        false => assert_eq!((code, out.as_str()), (Some(1), "null\n"), "{err}"),
    }
    for (args, code) in [
        (vec![name()], 2),
        (
            vec![
                text("parse"),
                text("--engine"),
                name(),
                text("byte.ksy"),
                name(),
            ],
            2,
        ),
        (vec![text("parse"), name(), name()], 2),
        (
            vec![
                text("check"),
                text("--root"),
                nowhere(),
                text("byte.ksy"),
                name(),
            ],
            2,
        ),
    ] {
        let (found, out, err) = run_in(&dir, &args);
        assert_eq!((found, out.as_str()), (Some(code), ""), "{args:?}: {err}");
        assert!(err.starts_with("trame: "), "{args:?}: {err}");
    }
    fs::remove_dir_all(dir).unwrap();
}

/// The command that the tests are built with carries a pack of formats only
/// when `TRAME_FORMATS` named one: what it says is right either way.
#[test]
fn a_format_that_is_carried_needs_no_description() {
    let formats = Formats::carried().unwrap().list();
    let named = option_env!("TRAME_FORMATS").is_some_and(|name| !name.is_empty());
    assert_eq!(!formats.is_empty(), named);
    let (code, out, err) = run(&["formats"]);
    assert_eq!(code, Some(0));
    let line = |one: &Format| format!("{}\t{}\t{}", one.name, one.licence, one.source);
    let mut lines: Vec<String> = formats.iter().map(line).collect();
    // Parquet needs no pack.
    lines.push("parquet\tMIT\thttps://github.com/lapoule-dev/trame".into());
    lines.sort();
    assert_eq!(out.lines().collect::<Vec<_>>(), lines);
    assert_eq!(err.is_empty(), !formats.is_empty(), "{err}");

    let dir = directory("format_carried", &[("a.json", r#"{"a": [1, true]}"#)]);
    let said = "not a format that this program knows: ";
    let how = "(`trame formats` lists them)";
    let unknown = run_in(&dir, &["parse", "--format", "no/such", "a.json"]);
    let expected = format!("trame: {said}no/such {how}\n");
    assert_eq!(unknown, (Some(2), String::new(), expected));
    let engines = [&[][..], &["--engine", "reference"], &["--engine", "tiered"]];
    for engine in engines {
        let json = |command| {
            run_in(
                &dir,
                &[&[command, "--format", "json"], engine, &["a.json"]].concat(),
            )
        };
        let (parsed, checked) = (json("parse"), json("check"));
        if formats.iter().any(|one| one.name == "json") {
            let data = "{\"a\":[1,true]}\n".to_string();
            assert_eq!(parsed, (Some(0), data, String::new()));
            let told = "a.json: ok, 16 of 16 bytes\n".to_string();
            assert_eq!(checked, (Some(0), told, String::new()));
        } else {
            let expected = format!("trame: {said}json {how}\n");
            assert_eq!(parsed, (Some(2), String::new(), expected));
            assert_eq!(checked, parsed);
        }
    }
    fs::remove_dir_all(dir).unwrap();
}

/// A chunk that takes one byte: its size, the padding after it and the size
/// of the whole file change with it.
#[test]
fn write_prints_a_file_with_other_values() {
    let (riff, wav) = (description("riff.ksy"), sample("tiny.wav"));
    let write = |set: &str| {
        let args = ["write", "--set", set, &riff, &wav];
        command::run_bytes(TRAME, Path::new("."), &args)
    };
    let old = fs::read(&wav).unwrap();
    let (code, new, told) = write("body.chunks[-1].data=07");
    assert_eq!(code, Some(0), "{told}");
    // The sizes, at 4 and at 40, are 14 and 15 bytes less: a byte of padding.
    let mut expected = old[..46].to_vec();
    expected[4] -= 14;
    expected[40] = 1;
    expected[44..].copy_from_slice(&[7, 0]);
    assert_eq!(new, expected);
    let changed = ["size", "body.chunks[1].size", "body.chunks[1].pad"];
    let changed = changed.map(|path| format!("trame: {wav}: changed too: {path}\n"));
    assert_eq!(told, changed.concat());

    let refused = |set: &str, why: &str| {
        let (code, out, told) = write(set);
        assert_eq!((code, &out[..]), (Some(1), &b""[..]), "{told}");
        assert_eq!(told, format!("trame: {wav}: {why}\n"));
    };
    refused("body.chunk=1", "body.chunk: body has no chunk");
    refused(
        "body.chunks[0].size=3",
        "body.chunks[0].size is asked to be 16 by the size of body.chunks[0].data, and to be something else",
    );
    let (code, out, told) = run(&["write", "--set", "size=1", &riff, &sample("tiny.png")]);
    assert_eq!((code, out.as_str()), (Some(1), ""));
    assert!(
        told.ends_with(": not what the description says\n"),
        "{told}"
    );
}

/// Elements come and go, in any mix: what measures them follows, and what no
/// value says of them is told.
/// What nothing says of an element that comes is zeros, and it is told.
#[test]
fn write_tells_what_no_value_says_of_an_element() {
    let source = "{meta: {id: t}, seq: [{id: a, type: a, size: 3, repeat: eos}], \
                  types: {a: {seq: [{id: b, type: u1}]}}}";
    let files = [("t.ksy", source.into()), ("f.bin", vec![1, 8, 9])];
    let dir = command::directory("write-unsaid", &files);
    let args = ["write", "--add", "a[]:={b: 2}", "t.ksy", "f.bin"];
    let (code, bytes, told) = command::run_bytes(TRAME, &dir, &args);
    let said = "trame: f.bin: 2 bytes are said by no value, and zero: from byte 1 of a[1] on\n";
    assert_eq!((code, &told[..]), (Some(0), said));
    assert_eq!(bytes, [1, 8, 9, 2, 0, 0]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn write_adds_and_removes_elements() {
    let (riff, wav) = (description("riff.ksy"), sample("tiny.wav"));
    let write = |args: &[&str]| {
        let args = [&["write"], args, &[&riff[..], &wav]].concat();
        command::run_bytes(TRAME, Path::new("."), &args)
    };
    let new = r#"body.chunks[1]:={"id":"note","data":"0102ff","pad":"00"}"#;
    let set = r#"body.chunks[0].data:="00""#;
    let (code, bytes, told) = write(&["--add", new, "--remove", "body.chunks[1]", "--set", set]);
    assert_eq!(code, Some(0), "{told}");
    let expected = b"RIFF\x1a\0\0\0WAVEfmt \x01\0\0\0\0\0note\x03\0\0\0\x01\x02\xff\0";
    assert_eq!(bytes, expected);
    let changed = ["size", "chunks[0].size", "chunks[0].pad", "chunks[1].size"];
    let changed = changed.map(|path| match path {
        "size" => format!("trame: {wav}: changed too: {path}\n"),
        path => format!("trame: {wav}: changed too: body.{path}\n"),
    });
    assert_eq!(told, changed.concat());
    for (args, why) in [
        (
            ["--add", "body.chunks[]:={\"id\":"],
            "body.chunks[]: not JSON: while parsing a node, did not find expected node content at line 2",
        ),
        (
            ["--add", "body.chunks[]:=null"],
            "body.chunks[]: a value is asked for, and null is none",
        ),
        (
            ["--add", "body.chunks[9]:={}"],
            "body.chunks[9]: the list has 2 elements",
        ),
        (
            ["--remove", "body.chunks"],
            "body.chunks: it has no condition: it is always there",
        ),
        (
            [
                "--set",
                "body.chunks[0]:={\"id\":\"toolong\",\"data\":\"00\",\"pad\":\"00\"}",
            ],
            "body.chunks[0].id would take 7 bytes, and its size is 4: no field of the file says it",
        ),
    ] {
        let (code, out, told) = write(&args);
        assert_eq!((code, &out[..]), (Some(1), &b""[..]), "{told}");
        assert_eq!(told, format!("trame: {wav}: {why}\n"));
    }
}

/// What is printed of a file makes it again. Told alone, the values say what
/// they lack, and what is not so among them is refused.
/// `parse | write | parse`, with no file between them.
#[test]
fn a_dash_is_the_standard_input() {
    let (riff, wav) = (description("riff.ksy"), sample("tiny.wav"));
    let with = |args: &[&str], input: &[u8]| command::run_with(TRAME, Path::new("."), args, input);
    let old = fs::read(&wav).unwrap();
    let (_, values, _) = run(&["parse", &riff, &wav]);
    let parsed = with(&["parse", &riff, "-"], &old);
    let ok = |out: &[u8]| (Some(0), out.to_vec(), String::new());
    assert_eq!(parsed, ok(values.as_bytes()));
    assert_eq!(with(&["write", "--from", "-", &riff], &parsed.1), ok(&old));

    // Beside a file, in its place.
    let (code, out, _) = with(&["parse", &riff, &wav, "-", &wav], b"");
    let lines = format!("{values}null\n{values}");
    assert_eq!((code, out), (Some(1), lines.into_bytes()));
    let line = format!("-: ok, {0} of {0} bytes\n", old.len());
    assert_eq!(with(&["check", &riff, "-"], &old), ok(line.as_bytes()));

    let set = ["write", "--set", "size=1", &riff, "-"];
    let (code, out, told) = with(&set, &old);
    assert_eq!((code, &out[..]), (Some(1), &b""[..]));
    assert!(told.starts_with("trame: -: size "), "{told}");

    let told = "trame: -: it is not text in UTF-8\n";
    let not = with(&["write", "--from", "-", &riff], b"\xff");
    assert_eq!(not, (Some(1), Vec::new(), told.into()));
}

/// The description stops at the second byte. An instance is read further on
/// when the first one says so.
const STOPS: &str = "
meta:
  id: t
seq:
  - id: at
    type: u1
  - id: next
    type: u1
instances:
  far:
    pos: at
    type: u1
    if: at > 0
";

#[test]
fn parse_says_where_reading_stops() {
    let dir = command::directory(
        "stops",
        &[
            ("t.ksy", STOPS.as_bytes()),
            ("all.bin", &[4, 1, 0, 0, 7]),
            ("some.bin", &[2, 1, 7, 0, 0]),
            ("two.bin", &[0, 1, 0, 0, 0]),
        ],
    );
    let stops = |file: &str, at: usize| {
        format!("trame: {file}: nothing is read past byte {at}, of 5: --whole prints the rest\n")
    };
    for engine in ["reference", "compiled", "tiered"] {
        let args = [
            "--engine", engine, "t.ksy", "all.bin", "some.bin", "two.bin",
        ];
        let (code, _, told) = run_in(&dir, &[&["parse"], &args[..]].concat());
        let expected = stops("some.bin", 3) + &stops("two.bin", 2);
        assert_eq!((code, told), (Some(0), expected), "{engine}");
        let whole = run_in(&dir, &[&["parse", "--whole"], &args[..]].concat());
        assert_eq!((whole.0, &whole.2[..]), (Some(0), ""), "{engine}");
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn write_makes_a_file_from_what_parse_prints() {
    let dir = command::directory("made", &[("none", "")]);
    let (riff, wav) = (description("riff.ksy"), sample("tiny.wav"));
    let old = fs::read(&wav).unwrap();
    let (code, whole, told) = run(&["parse", "--whole", &riff, &wav]);
    assert_eq!((code, &told[..]), (Some(0), ""));
    let values = dir.join("values");
    let write = |text: &str, options: &[&str]| {
        fs::write(&values, text).unwrap();
        let from = values.to_str().unwrap();
        let args = [&["write", "--from", from, &riff], options].concat();
        let (code, bytes, told) = command::run_bytes(TRAME, Path::new("."), &args);
        (code, bytes, told.replace(from, "VALUES"))
    };
    assert_eq!(write(&whole, &[]), (Some(0), old.clone(), String::new()));
    for engine in ["reference", "compiled", "tiered"] {
        let made = write(&whole, &["--engine", engine]);
        assert_eq!(made, (Some(0), old.clone(), String::new()), "{engine}");
    }

    // Without its sizes, and as YAML.
    let (_, alone, _) = run(&["parse", &riff, &wav]);
    let size = old.len() - 8;
    let less = alone.replacen(&format!("\"size\":{size},"), "", 1);
    assert_eq!(write(&less, &[]), (Some(0), old.clone(), String::new()));

    let wrong = alone.replacen(&format!("\"size\":{size},"), "\"size\":3,", 1);
    let why = format!("trame: VALUES: size: 3 is given, and {size} follows from the rest\n");
    assert_eq!(write(&wrong, &[]), (Some(1), Vec::new(), why));
    let why = format!("trame: VALUES: worked out again: size: 3 is given, and it is {size}\n");
    assert_eq!(write(&wrong, &["--adjust"]), (Some(0), old.clone(), why));

    // What no value says has its place, or there is no file.
    let after = r#""_rest":{"size":SIZE}"#.replace("SIZE", &old.len().to_string());
    assert_eq!(whole.matches(&after).count(), 1, "{whole}");
    let more = whole.replace(&after, r#""_rest":{"gaps":["ab"],"after":2}"#);
    let why = "_rest: 1 + 2 bytes that no value says are given, and there is room for none";
    let told = format!("trame: VALUES: {why}\n");
    assert_eq!(write(&more, &[]), (Some(1), Vec::new(), told));
    let told = format!("trame: VALUES: left out: {why}\n");
    assert_eq!(write(&more, &["--adjust"]), (Some(0), old.clone(), told));

    // A length that the file does not have is refused, or left out and told:
    // never dropped without a word.
    let size = old.len();
    for (given, why) in [
        (size + 1, "what follows them is not said"),
        (size - 1, "which of them go is not said"),
        (0, "which of them go is not said"),
    ] {
        let other = whole.replace(&after, &format!(r#""_rest":{{"size":{given}}}"#));
        let why = format!("{given} is given, and the values make {size} bytes: {why}");
        for engine in ["reference", "compiled", "tiered"] {
            let told = format!("trame: VALUES: _rest.size: {why}\n");
            let made = write(&other, &["--engine", engine]);
            assert_eq!(made, (Some(1), Vec::new(), told), "{engine}");
            let told = format!("trame: VALUES: left out: _rest: its size: {why}\n");
            let made = write(&other, &["--engine", engine, "--adjust"]);
            assert_eq!(made, (Some(0), old.clone(), told), "{engine}");
        }
    }

    let (code, out, told) = write("[", &[]);
    assert_eq!((code, &out[..]), (Some(1), &b""[..]), "{told}");
    fs::remove_dir_all(dir).unwrap();
}
