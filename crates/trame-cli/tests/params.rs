//! Values given to the parameters of the first type of a description, by
//! whoever makes a parser of it: through the library, with every engine,
//! and through the `trame` command, as a user runs it.
//!
//! The descriptions and the files of Kaitai are read from its submodules
//! when they are there.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_cli::{Engine, Error, Misfit, Parser, Unfit, Value};
use trame_core::model::Library;
use trame_ksy::import::import;

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

/// A description that takes a value of every sort.
const SORTS: &str = "
meta:
  id: t
  endian: be
  encoding: UTF-8
params:
  - id: len
    type: u1
  - id: more
    type: bool
  - id: kind
    type: u1
    enum: kind
  - id: word
    type: str
  - id: magic
    type: bytes
  - id: ratio
    type: f4
seq:
  - id: magic_read
    size: 2
    valid: magic
  - id: body
    size: len
  - id: only
    type: u1
    if: more
  - id: by_kind
    type:
      switch-on: kind
      cases:
        kind::short: u1
        kind::long: u2
  - id: named
    type: str
    size: 3
  - id: is_word
    type: u1
    if: named == word
  - id: float
    type: f4
    valid: ratio
  - id: next
    type: part
types:
  part:
    seq:
      - id: x
        size: _root.len
enums:
  kind:
    1: short
    2: long
";

const INPUT: &[u8] = b"\xca\xfeabc\x07\x01\x02a=b\x08\x3d\xcc\xcc\xcdxyz";

const DATA: &str = concat!(
    r#"{"magic_read":"cafe","body":"616263","only":7,"by_kind":258,"named":"a=b","is_word":8,"#,
    r#""float":0.1,"next":{"x":"78797a"}}"#
);

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    }
}

fn named(name: &str, value: impl Into<Value>) -> (String, Value) {
    (name.to_string(), value.into())
}

/// The data that every engine finds in these bytes with these values:
/// nothing when they do not match.
fn agreed(library: &Library, params: &[(String, Value)], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = Engine::ALL.map(|engine| {
        let parser = Parser::with_params(library, params, engine);
        let parser = parser.unwrap_or_else(|error| panic!("{error}"));
        parser.parse(input).unwrap().map(|(_, data)| data)
    });
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first
}

#[test]
fn every_engine_reads_with_the_values_that_are_given() {
    let library = library(SORTS);
    let typed = [
        named("ratio", Value::Float(0.1)),
        named("magic", Value::Bytes(vec![0xca, 0xfe])),
        named("word", Value::Text("a=b".into())),
        named("kind", Value::Int(2)),
        named("more", Value::Bool(true)),
        named("len", Value::Int(3)),
    ];
    assert_eq!(agreed(&library, &typed, INPUT).as_deref(), Some(DATA));
    let text = [
        named("len", "3"),
        named("more", "true"),
        named("kind", "long"),
        named("word", "a=b"),
        named("magic", "cafe"),
        named("ratio", "0.1"),
    ];
    assert_eq!(agreed(&library, &text, INPUT).as_deref(), Some(DATA));
    // Each value matters: with another, other data or no match.
    for (at, other) in ["2", "false", "short", "abc", "caff", "0.2"]
        .iter()
        .enumerate()
    {
        let mut params = text.clone();
        params[at].1 = Value::from(*other);
        assert_ne!(
            agreed(&library, &params, INPUT).as_deref(),
            Some(DATA),
            "{at}"
        );
    }
}

#[test]
fn a_parser_without_its_values_is_an_error_that_names_them() {
    let library = library(SORTS);
    for engine in Engine::ALL {
        for made in [
            Parser::new(&library, engine),
            Parser::with_params(&library, &[], engine),
        ] {
            let Err(error) = made else {
                panic!("a parser without values");
            };
            assert_eq!(
                error.to_string(),
                "\
the parameters of t:
  len: no value is given, it takes a number from 0 to 255 (u1)
  more: no value is given, it takes true or false (bool)
  kind: no value is given, it takes a name of kind or a number from 0 to 255 (u1)
  word: no value is given, it takes a string (str)
  magic: no value is given, it takes bytes in hexadecimal (bytes)
  ratio: no value is given, it takes a number (f4)"
            );
        }
    }
    // The library says it in types too.
    let plain = self::library("meta:\n  id: t\nseq:\n  - id: a\n    type: u1\n");
    assert!(Parser::new(&plain, Engine::Compiled).is_ok());
    let made = Parser::with_params(&plain, &[named("a", "1")], Engine::Compiled);
    let Err(Error::Params { ty, unfit }) = made else {
        panic!("a parser with a value for nothing");
    };
    assert_eq!(ty, "t");
    let unknown = Unfit {
        param: "a".into(),
        why: Misfit::Unknown,
    };
    assert_eq!(unfit, [unknown]);
}

#[test]
fn a_first_type_read_again_is_the_same_for_every_engine() {
    let library = library(
        "
meta:
  id: t
params:
  - id: n
    type: u1
seq:
  - id: body
    size: n
  - id: next
    type: t(n - 1)
    if: n > 1
  - id: end
    size: _root.n
",
    );
    let read = |n: &str, input: &[u8]| agreed(&library, &[named("n", n)], input);
    assert_eq!(
        read("2", b"abcABCD").as_deref(),
        Some(r#"{"body":"6162","next":{"body":"63","end":"4142"},"end":"4344"}"#)
    );
    assert_eq!(read("2", b"abcABC"), None);
    assert_eq!(
        read("1", b"aA").as_deref(),
        Some(r#"{"body":"61","end":"41"}"#)
    );
}

/// A directory of its own for a test, removed at the end.
struct Files(PathBuf);

impl Files {
    fn new(test: &str, files: &[(&str, &[u8])]) -> Files {
        let name = format!("trame-cli-params-{}-{test}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for (name, content) in files {
            fs::write(dir.join(name), content).unwrap();
        }
        Files(dir)
    }

    /// The exit code, standard output and standard error of a run there.
    fn run<A: AsRef<OsStr>>(&self, args: &[A]) -> (Option<i32>, String, String) {
        run_in(&self.0, args)
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run_in<A: AsRef<OsStr>>(dir: &Path, args: &[A]) -> (Option<i32>, String, String) {
    let mut command = Command::new(TRAME);
    let output = command.args(args).current_dir(dir).output().unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    let (out, err) = (text(output.stdout), text(output.stderr));
    (output.status.code(), out, err)
}

#[test]
fn the_command_takes_the_values_before_and_after_the_files() {
    let dir = Files::new("order", &[("t.ksy", SORTS.as_bytes()), ("in", INPUT)]);
    // What comes after the first `=` is the value: `word` holds one.
    let orders = [
        "parse --param len=3 --param more=true --param kind=long --param word=a=b \
         --param magic=CAFE --param ratio=1e-1 t.ksy in",
        "parse t.ksy in --param ratio=0.1 --param magic=cafe --param word=a=b \
         --param kind=0x2 --param more=true --param len=0b11",
        "parse --param len=3 t.ksy --param more=true --param kind=2 --param word=a=b in \
         --param magic=cafe --param ratio=0.1",
    ];
    for order in orders {
        for engine in ["tiered", "compiled", "reference"] {
            let mut args: Vec<&str> = order.split_whitespace().collect();
            args.extend(["--engine", engine]);
            let (code, out, err) = dir.run(&args);
            let expected = (Some(0), format!("{DATA}\n"), String::new());
            assert_eq!((code, out, err), expected, "{engine}: {order}");
        }
    }
    // `check` reads with them too, and every file is read with the same.
    let short: Vec<&str> = orders[0].split_whitespace().skip(1).collect();
    let args = [&["check"][..], &short, &["in"]].concat();
    let (code, out, err) = dir.run(&args);
    assert_eq!((code, err.as_str()), (Some(0), ""), "{out}");
    assert_eq!(out.lines().count(), 2);
    assert!(
        out.lines()
            .all(|line| line.starts_with("in: ok, 19 of 19 bytes")),
        "{out}"
    );
    let args = [&args[..], &["--param", "len=2"]].concat();
    assert_eq!(dir.run(&args).0, Some(2));
}

#[test]
fn a_string_is_given_as_it_is_and_may_be_empty() {
    let source = "
meta:
  id: t
  encoding: UTF-8
params:
  - id: word
    type: str
seq:
  - id: a
    type: str
    size-eos: true
  - id: same
    size: 0
    if: a == word
";
    let dir = Files::new(
        "text",
        &[
            ("t.ksy", source.as_bytes()),
            ("in", " é=\"x\" ".as_bytes()),
            ("none", b""),
        ],
    );
    let (code, out, err) = dir.run(&["parse", "t.ksy", "in", "--param", "word= é=\"x\" "]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    assert_eq!(out, "{\"a\":\" é=\\\"x\\\" \",\"same\":\"\"}\n");
    let (code, out, _) = dir.run(&["parse", "t.ksy", "in", "--param", "word=é"]);
    assert_eq!(
        (code, out.as_str()),
        (Some(0), "{\"a\":\" é=\\\"x\\\" \"}\n")
    );
    let (code, out, _) = dir.run(&["parse", "t.ksy", "none", "--param", "word="]);
    assert_eq!(
        (code, out.as_str()),
        (Some(0), "{\"a\":\"\",\"same\":\"\"}\n")
    );
}

#[test]
fn what_does_not_fit_is_told_before_any_file_is_read() {
    let dir = Files::new("unfit", &[("t.ksy", SORTS.as_bytes())]);
    // The file is not there: nothing is said of it.
    let args = [
        "parse",
        "--param",
        "len=256",
        "--param",
        "more=yes",
        "t.ksy",
        "--param",
        "kind=longer",
        "missing",
        "--param",
        "word=a",
        "--param",
        "word=a",
        "--param",
        "magic=caf",
        "--param",
        "other=1",
    ];
    let expected = "\
trame: the parameters of t:
  len: \"256\" is out of range, it takes a number from 0 to 255 (u1)
  more: \"yes\" does not do, it takes true or false (bool)
  kind: \"longer\" is not a name of the enum, it takes a name of kind or a number from 0 to 255 (u1)
  word: it is given twice
  magic: \"caf\" does not do, it takes bytes in hexadecimal (bytes)
  ratio: no value is given, it takes a number (f4)
  other: the type has no such parameter
each is given with --param NAME=VALUE
";
    for command in ["parse", "check"] {
        let mut args = args;
        args[0] = command;
        let (code, out, err) = dir.run(&args);
        assert_eq!((code, out.as_str(), err.as_str()), (Some(2), "", expected));
    }
}

#[test]
fn an_option_that_gives_no_value_is_no_command() {
    let dir = Files::new("usage", &[("t.ksy", SORTS.as_bytes()), ("in", INPUT)]);
    for (args, message) in [
        (vec!["parse", "t.ksy", "in", "--param"], "--param: no name"),
        (
            vec!["parse", "--param", "len", "t.ksy", "in"],
            "--param: no value: len",
        ),
        (
            vec!["check", "t.ksy", "in", "--params", "len=1"],
            "unknown option: --params",
        ),
        (
            vec!["check", "t.ksy", "in", "--param=len=1"],
            "unknown option: --param=len=1",
        ),
    ] {
        let (code, out, err) = dir.run(&args);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{args:?}");
        let start = format!("trame: {message}\n\nusage: trame parse ");
        assert!(err.starts_with(&start), "{args:?}: {err}");
        assert!(err.contains("\n--param NAME=VALUE\n"), "{err}");
    }
    // No name is the name of no parameter.
    let (code, _, err) = dir.run(&["check", "t.ksy", "in", "--param", "=1"]);
    assert_eq!(code, Some(2));
    assert!(
        err.contains("\n  : the type has no such parameter\n"),
        "{err}"
    );
}

#[cfg(unix)]
#[test]
fn a_value_that_is_not_text_is_an_error() {
    use std::ffi::OsString;
    use std::os::unix::ffi::OsStringExt;

    let dir = Files::new("bytes", &[("t.ksy", SORTS.as_bytes()), ("in", INPUT)]);
    let args = [
        OsString::from("parse"),
        "t.ksy".into(),
        "in".into(),
        "--param".into(),
        OsString::from_vec(b"word=\xff".to_vec()),
    ];
    let (code, out, err) = dir.run(&args);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.starts_with("trame: --param: not UTF-8: word="), "{err}");
}

/// A part of Kaitai's repositories, when its submodule is there.
fn kaitai(part: &str) -> Option<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai");
    let dir = dir.join(part);
    if fs::read_dir(&dir).is_ok_and(|mut files| files.next().is_some()) {
        return Some(dir);
    }
    eprintln!("skipped: kaitai/{part} is not there (git submodule update --init kaitai/{part})");
    None
}

/// What `trame parse` prints with every engine, run in this directory.
fn printed(dir: &Path, args: &[&str]) -> String {
    let [first, others @ ..] = Engine::ALL.map(|engine| {
        let args = [&["parse", "--engine", engine.name()], args].concat();
        let (code, out, err) = run_in(dir, &args);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{args:?}: {out}");
        out
    });
    assert!(others.iter().all(|other| *other == first), "{args:?}");
    first
}

#[test]
fn a_description_of_the_suite_reads_its_file() {
    let Some(suite) = kaitai("tests") else { return };
    let args = ["formats/params_def.ksy", "src/term_strz.bin"];
    // The values and the data that the suite says for this description.
    let given = ["--param", "len=5", "--param", "has_trailer=true"];
    assert_eq!(
        printed(
            &suite,
            &[args, [given[0], given[1]], [given[2], given[3]]].concat()
        ),
        "{\"buf\":\"foo|b\",\"trailer\":97}\n"
    );
    let (code, out, err) = run_in(&suite, &[&["check"][..], &args].concat());
    let expected = "\
trame: the parameters of params_def:
  len: no value is given, it takes a number from 0 to 4294967295 (u4)
  has_trailer: no value is given, it takes true or false (bool)
each is given with --param NAME=VALUE
";
    assert_eq!((code, out.as_str(), err.as_str()), (Some(2), "", expected));
}

#[test]
fn the_descriptions_of_the_gallery_are_read_with_their_values() {
    let Some(gallery) = kaitai("formats") else {
        return;
    };
    let datagram = b"\x00\x35\x00\x36\x00\x0b\x12\x34xyz";
    let hop = [&b"\x11\x04abc"[..], datagram].concat();
    let dir = Files::new(
        "gallery",
        &[
            ("digits", &[0, 0, 0, 3, 1, 3, 3, 7]),
            ("packed", &[0x73, 0x31, 0x30, 0]),
            ("datagram", datagram),
            ("hop", &hop),
        ],
    );
    let file = |name: &str| dir.0.join(name).to_str().unwrap().to_string();
    let read = |description: &str, params: &[&str], name: &str| {
        let file = file(name);
        let mut args = vec!["--root", ".", description, file.as_str()];
        args.extend(params.iter().flat_map(|param| ["--param", *param]));
        printed(&gallery, &args)
    };
    // The number of the documentation of `bcd`: 31337, in two forms.
    assert_eq!(
        read(
            "common/bcd.ksy",
            &["num_digits=8", "bits_per_digit=8", "is_le=false"],
            "digits"
        ),
        "{\"digits\":[0,0,0,3,1,3,3,7],\"as_int\":31337,\"as_int_le\":73313000,\
         \"last_idx\":7,\"as_int_be\":31337}\n"
    );
    assert_eq!(
        read(
            "common/bcd.ksy",
            &["num_digits=8", "bits_per_digit=4", "is_le=true"],
            "packed"
        ),
        "{\"digits\":[7,3,3,1,3,0,0,0],\"as_int\":31337,\"as_int_le\":31337,\
         \"last_idx\":7,\"as_int_be\":73313000}\n"
    );
    let udp = concat!(
        r#"{"body":{"src_port":53,"dst_port":54,"length":11,"checksum":4660,"#,
        r#""body":"78797a"},"protocol":{"name":"udp","value":17}}"#
    );
    let body = "network/protocol_body.ksy";
    assert_eq!(
        read(body, &["protocol_num=17"], "datagram"),
        format!("{udp}\n")
    );
    // The options that a datagram follows read the first type again, with
    // a number of their own.
    assert_eq!(
        read(body, &["protocol_num=0"], "hop"),
        format!(
            "{{\"body\":{{\"next_header_type\":17,\"hdr_ext_len\":4,\"body\":\"616263\",\
             \"next_header\":{udp}}},\"protocol\":{{\"name\":\"hopopt\",\"value\":0}}}}\n"
        )
    );
}
