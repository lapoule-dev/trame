//! A description that means nothing somewhere gives no parser: the library
//! and the command say all that is wrong in it, and where. What is only
//! unusual is told, and the files are read.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_cli::{Engine, Error, Fault, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// Three things wrong, one of them in a type.
const WRONG: &str = "\
meta:
  id: wrong
seq:
  - {id: n, type: u1, if: 1}
  - {id: a, size: n, type: 'part(n)'}
types:
  part:
    seq:
      - {id: s, size: _parent.m}
";

const SAID: [(usize, &str, &str); 3] = [
    (
        4,
        "/seq/0/if",
        "a boolean is wanted, and this is a whole number",
    ),
    (
        5,
        "/seq/1/type",
        "the type has 0 parameters, and is given 1",
    ),
    (
        9,
        "/types/part/seq/0/size",
        "`m` is no field, parameter or instance of the type `wrong`",
    ),
];

/// Nothing wrong, and two things that are unusual.
const UNUSUAL: &str = "\
meta:
  id: unusual
  encoding: ascii
seq:
  - {id: size, type: u1}
  - {id: body, size: size}
  - {id: word, type: strz}
";

const WARNED: [(usize, &str, &str); 2] = [
    (
        3,
        "/meta/encoding",
        "the encoding `ascii` is usually named `ASCII`",
    ),
    (
        5,
        "/seq/0/id",
        "`size` is the size of `body`, which the name `len_body` would say",
    ),
];

/// A directory of its own for a test, with these files.
fn directory(test: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trame-cli-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (name, content) in files {
        fs::write(dir.join(name), content).unwrap();
    }
    fs::canonicalize(dir).unwrap()
}

fn run(dir: &Path, args: &[&str]) -> (Option<i32>, String, String) {
    let command = Command::new(env!("CARGO_BIN_EXE_trame"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (
        command.status.code(),
        text(command.stdout),
        text(command.stderr),
    )
}

/// Faults as they are told of a file, or of a library that comes from none.
fn faults(file: &Path, said: &[(usize, &str, &str)], warning: bool, lines: bool) -> Vec<Fault> {
    let fault = |(line, at, said): &(usize, &str, &str)| Fault {
        file: file.into(),
        line: if lines { *line } else { 0 },
        column: 0,
        at: Some(at.to_string()),
        warning,
        said: said.to_string(),
    };
    said.iter().map(fault).collect()
}

#[test]
fn a_description_with_faults_gives_no_parser_and_all_are_told() {
    let dir = directory("faults", &[("wrong.ksy", WRONG), ("file.bin", "\x01a")]);
    let file = dir.join("wrong.ksy");
    let refused = |made: Result<Parser, Error>| match made {
        Err(Error::Faults { faults, load: None }) => faults,
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("a parser"),
    };
    for engine in Engine::ALL {
        let made = Parser::load_from(&file, &[&dir], engine);
        assert_eq!(refused(made), faults(&file, &SAID, false, true));
        // The same library, that comes from no file.
        let library = Library::alone(import(WRONG).unwrap());
        let expected = faults(Path::new("wrong"), &SAID, false, false);
        assert_eq!(refused(Parser::new(&library, engine)), expected);
    }

    let mut expected = String::from("trame: wrong in the description:\n");
    for (line, at, said) in SAID {
        expected += &format!("  {}: line {line}: {at}: {said}\n", file.display());
    }
    for command in ["parse", "check"] {
        let ran = run(&dir, &[command, "wrong.ksy", "file.bin"]);
        assert_eq!(ran, (Some(2), String::new(), expected.clone()));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_the_text_says_wrong_is_told_with_what_the_importer_says() {
    let source = "meta: {id: t}\nseq:\n  - {id: A, sise: 1}\n  - {id: b, type: u1, repeat: no}\n";
    let dir = directory("text", &[("t.ksy", source), ("no.ksy", "a: [\n")]);
    let made = Parser::load(&dir.join("t.ksy"), &dir, Engine::Reference);
    let Err(Error::Faults { faults, load }) = made else {
        panic!("a parser");
    };
    let at: Vec<&str> = faults.iter().filter_map(|one| one.at.as_deref()).collect();
    assert_eq!(at, ["/seq/0/id", "/seq/0/sise", "/seq/1/repeat"]);
    assert_eq!(load.unwrap().error.construct, "unknown key/attribute: sise");
    // A text that is no tree has a line and a column.
    let (code, out, err) = run(&dir, &["check", "no.ksy", "t.ksy"]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    let start = format!(
        "trame: wrong in the description:\n  {}: line 2, column 1: ",
        dir.join("no.ksy").display()
    );
    assert!(err.starts_with(&start), "{err}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_is_unusual_is_told_and_the_files_are_read() {
    let dir = directory(
        "unusual",
        &[("unusual.ksy", UNUSUAL), ("file.bin", "\x01ab\0")],
    );
    let file = dir.join("unusual.ksy");
    let data = r#"{"size":1,"body":"61","word":"b"}"#;
    for engine in Engine::ALL {
        let loaded = Parser::load(&file, &dir, engine).unwrap();
        assert_eq!(loaded.warnings(), faults(&file, &WARNED, true, true));
        let library = Library::alone(import(UNUSUAL).unwrap());
        let made = Parser::new(&library, engine).unwrap();
        let expected = faults(Path::new("unusual"), &WARNED, true, false);
        assert_eq!(made.warnings(), expected);
        for parser in [loaded, made] {
            assert_eq!(parser.parse(b"\x01ab\0").unwrap().unwrap().1, data);
        }
    }

    let mut expected = String::new();
    for (line, at, said) in WARNED {
        expected += &format!(
            "trame: {}: line {line}: {at}: warning: {said}\n",
            file.display()
        );
    }
    let line = "file.bin: ok, 4 of 4 bytes\n".to_string();
    for (command, out) in [("parse", format!("{data}\n")), ("check", line)] {
        let ran = run(&dir, &[command, "--warnings", "unusual.ksy", "file.bin"]);
        assert_eq!(ran, (Some(0), out.clone(), expected.clone()));
        // Told to who asks.
        let ran = run(&dir, &[command, "unusual.ksy", "file.bin"]);
        assert_eq!(ran, (Some(0), out, String::new()));
    }

    // One that is as others write it says nothing.
    let usual = UNUSUAL
        .replace("ascii", "ASCII")
        .replace("size: size", "size: len_body");
    fs::write(&file, usual.replace("id: size", "id: len_body")).unwrap();
    let (code, _, err) = run(&dir, &["check", "--warnings", "unusual.ksy", "file.bin"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_type_that_nothing_defines_is_a_fault_unless_the_description_says() {
    let source = "meta: {id: t}\nseq:\n  - {id: a, type: elsewhere}\n";
    let opaque = source.replace("id: t", "id: t, ks-opaque-types: true");
    let dir = directory("lacks", &[("t.ksy", source), ("opaque.ksy", &opaque)]);
    let library = |source: &str| Library::alone(import(source).unwrap());
    let made = |source: &str| Parser::new(&library(source), Engine::Reference);
    let load = |name: &str| Parser::load(&dir.join(name), &dir, Engine::Reference);
    for made in [made(source), load("t.ksy")] {
        let Err(error @ Error::Faults { .. }) = made else {
            panic!("a parser, or another error");
        };
        let why = "/seq/0/type: no type has the name `elsewhere`";
        assert!(error.to_string().contains(why), "{error}");
    }
    // It is then read by what is given for it, and nothing is.
    for made in [made(&opaque), load("opaque.ksy")] {
        let Err(Error::NotGiven(missing)) = made else {
            panic!("a parser, or another error");
        };
        assert_eq!(missing.len(), 1);
        assert_eq!(missing[0].function, "elsewhere");
    }
    fs::remove_dir_all(dir).unwrap();
}
