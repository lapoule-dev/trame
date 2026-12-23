//! Functions of `process` given to a parser, through every engine: what
//! they decode, one that is missing, one that fails and one that panics,
//! and what the command says of them.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use trame_cli::{Arg, Engine, Error, Failed, Functions, Parser, Value};
use trame_core::model::Library;
use trame_core::plan::{self, Broken};
use trame_ksy::import::import;

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    }
}

fn parser(source: &str, engine: Engine, functions: &Functions) -> Parser {
    Parser::new_with(&library(source), &[], engine, functions)
        .unwrap_or_else(|error| panic!("{error}"))
}

/// `shift(by)` adds a number to every byte; `wrap` puts `_` around the
/// bytes; `odd` fails for an even count of them; `falls` panics when the
/// first byte is `!`.
fn functions() -> Functions {
    Functions::new()
        .with("shift", |args| match *args {
            [Arg::Int(by)] => Ok(Box::new(move |bytes: &[u8]| {
                Ok(bytes
                    .iter()
                    .map(|byte| byte.wrapping_add(by as u8))
                    .collect())
            })),
            _ => Err("it takes a number".into()),
        })
        .with("a.wrap", |_| {
            Ok(Box::new(|bytes: &[u8]| Ok([b"_", bytes, b"_"].concat())))
        })
        .with("odd", |_| {
            Ok(Box::new(|bytes: &[u8]| match bytes.len() % 2 {
                1 => Ok(bytes.to_vec()),
                _ => Err(format!("{} bytes", bytes.len())),
            }))
        })
        .with("falls", |_| {
            Ok(Box::new(|bytes: &[u8]| match bytes.first() {
                Some(b'!') => panic!("it fell on {} bytes", bytes.len()),
                _ => Ok(bytes.to_vec()),
            }))
        })
}

/// Lines of words, each in bytes that two functions decode, one in the
/// other.
const LINES: &str = "\
meta:
  id: lines
  endian: le
seq:
  - {id: by, type: u1}
  - id: lines
    size: 4
    repeat: eos
    process: shift(by + _index)
    type: line
types:
  line:
    seq:
      - {id: kind, type: u1}
      - {id: rest, size-eos: true, process: a.wrap}
instances:
  first: {pos: 1, size: 1, process: shift(_io.pos)}
";

#[test]
fn a_parser_reads_with_the_functions_it_is_given() {
    let input = b"\x01abcdefgh";
    let expected = "{\"by\":1,\"lines\":[{\"kind\":98,\"rest\":\"5f6364655f\"},\
                    {\"kind\":103,\"rest\":\"5f68696a5f\"}],\"first\":\"63\"}";
    for engine in Engine::ALL {
        let parser = parser(LINES, engine, &functions());
        // More than one time: the engine that decides when to compile goes
        // from one to the other.
        parser.expect(1 << 30);
        for _ in 0..3 {
            let (end, data) = parser.parse(input).unwrap().unwrap();
            assert_eq!((end, data.as_str()), (9, expected), "{}", engine.name());
        }
        assert_eq!(parser.compiled(), engine != Engine::Reference);
        assert_eq!(parser.check(input), Ok(Some(9)));
        assert_eq!(parser.explain(input), Ok(None));
    }
}

/// What two engines give for the same bytes, once each has read them.
#[test]
fn the_engines_read_the_same_with_functions() {
    let source = "\
meta:
  id: t
seq:
  - {id: len, type: u1}
  - id: parts
    type: part
    repeat: expr
    repeat-expr: len % 4
types:
  part:
    seq:
      - {id: len, type: b3}
      - {id: odd, type: b1}
      - {id: by, type: b4}
      - {id: a, size: len, process: odd, if: odd}
      - {id: b, size: len, process: 'shift(odd ? by : -by)', type: inner}
      - {id: c, terminator: 0x21, eos-error: false, process: a.wrap, if: by == 1}
  inner:
    seq:
      - {id: n, type: u1}
      - {id: rest, size: n % 8, process: 'falls'}
instances:
  late: {pos: len, size: 2, process: a.wrap}
";
    let parsers: Vec<Parser> = Engine::ALL
        .iter()
        .map(|engine| parser(source, *engine, &functions()))
        .collect();
    let (mut state, mut told) = (7u64, [0; 3]);
    for _ in 0..8000 {
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as u8
        };
        let len = usize::from(next() % 24);
        let input: Vec<u8> = (0..len)
            .map(|_| match next() % 4 {
                0 => b'!',
                1 => next(),
                _ => next() & 0x53,
            })
            .collect();
        let read: Vec<_> = parsers.iter().map(|parser| parser.data(&input)).collect();
        assert_eq!(read[0], read[1], "{input:?}");
        assert_eq!(read[0], read[2], "{input:?}");
        let checked: Vec<_> = parsers.iter().map(|one| one.check_told(&input)).collect();
        assert_eq!(checked[0], checked[1], "{input:?}");
        assert_eq!(checked[0], checked[2], "{input:?}");
        told[match &read[0] {
            Ok(Some(_)) => 0,
            Ok(None) => 1,
            Err(error) => {
                assert!(error.to_string().contains("`falls` panicked"), "{error}");
                2
            }
        }] += 1;
    }
    assert!(told.iter().all(|many| *many > 20), "{told:?}");
}

#[test]
fn a_function_that_is_missing_is_told_before_anything_is_read() {
    let source = "\
meta:
  id: t
seq:
  - {id: a, size: 1, process: a.wrap}
  - {id: b, size: 1, process: gone(1)}
  - {id: c, type: inner}
  - {id: d, size: 1, process: xor(1)}
types:
  inner:
    seq:
      - {id: e, size: 1, process: gone(2)}
      - {id: f, size: 1, process: other}
instances:
  far: {pos: 0, size: 1, process: 'other(3)'}
  unread: {pos: 0, size: 1, process: 'nowhere([])'}
";
    let told = |made: Result<Parser, Error>| match made {
        Ok(_) => panic!("a parser"),
        Err(error) => {
            assert!(matches!(error, Error::NotGiven(_)), "{error:?}");
            error.to_string()
        }
    };
    let dir = directory("missing", &[("t.ksy", source.as_bytes())]);
    let file = dir.join("t.ksy");
    for engine in Engine::ALL {
        // Each place of each, and none that an instance that is not read
        // would call.
        let some = "\
functions of `process` that were not given:
  t/b: gone
  t/far: other
  t::inner/e: gone
  t::inner/f: other";
        let given = Parser::new_with(&library(source), &[], engine, &functions());
        assert_eq!(told(given), some);
        let given = Parser::load_with(&file, &[&dir], &[], engine, &functions());
        assert_eq!(told(given), some);
        // The other ways of making a parser give none.
        let all = some.replacen("  t/b", "  t/a: a.wrap\n  t/b", 1);
        assert_eq!(told(Parser::new(&library(source), engine)), all);
        assert_eq!(told(Parser::load(&file, &dir, engine)), all);
        assert_eq!(told(Parser::load_from(&file, &[&dir], engine)), all);
    }
    let functions = functions()
        .with("gone", |_| Ok(Box::new(|_: &[u8]| Ok(Vec::new()))))
        .with("other", |_| Ok(Box::new(|_: &[u8]| Ok(vec![7]))));
    let expected = r#"{"a":"5f615f","b":"","c":{"e":"","f":"07"},"d":"64","far":"07"}"#;
    for engine in Engine::ALL {
        let parser = Parser::load_with(&file, &[&dir], &[], engine, &functions).unwrap();
        assert_eq!(parser.unread(), ["t/unread"]);
        assert_eq!(parser.parse(b"abcde").unwrap().unwrap().1, expected);
    }
    fs::remove_dir_all(dir).unwrap();
}

/// The parameters of the first type are values, and what a function is
/// handed may be one of them.
#[test]
fn a_description_may_need_values_and_functions_at_once() {
    let source = "\
meta:
  id: t
params:
  - {id: by, type: s1}
seq:
  - {id: a, size: 2, process: shift(by)}
";
    let dir = directory("both", &[("t.ksy", source.as_bytes())]);
    let file = dir.join("t.ksy");
    let value = [("by".to_string(), Value::Int(-1))];
    let told = |made: Result<Parser, Error>| made.err().map(|error| error.to_string());
    for engine in Engine::ALL {
        let parser = Parser::load_with(&file, &[&dir], &value, engine, &functions()).unwrap();
        assert_eq!(parser.parse(b"bc").unwrap().unwrap().1, r#"{"a":"6162"}"#);
        // Each is asked for without the other.
        let without = Parser::load_with_params(&file, &[&dir], &value, engine);
        let missing = "functions of `process` that were not given:\n  t/a: shift";
        assert_eq!(told(without).as_deref(), Some(missing));
        let without = Parser::new_with(&library(source), &[], engine, &functions());
        let missing = "the parameters of t:\n  by: no value is given, it takes a number from -128 to 127 (s1)";
        assert_eq!(told(without).as_deref(), Some(missing));
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn one_that_says_that_it_failed_is_no_match_and_its_reason_is_told() {
    let source = "\
meta:
  id: t
seq:
  - {id: len, type: u1}
  - {id: a, size: len, process: odd}
instances:
  far: {pos: 1, size: 2, process: odd}
";
    for engine in Engine::ALL {
        let parser = parser(source, engine, &functions());
        let data = parser.data(b"\x01ab").unwrap().unwrap();
        assert_eq!(data.json, r#"{"len":1,"a":"61"}"#);
        let left: Vec<String> = data.left_out.iter().map(|one| one.to_string()).collect();
        assert_eq!(
            left,
            ["far (t/far): the bytes at its position do not match"]
        );
        assert_eq!(parser.data(b"\x02ab"), Ok(None));
        assert_eq!(parser.check(b"\x02ab"), Ok(None));
        let why = parser.explain(b"\x02ab").unwrap().unwrap();
        let said = why.lines();
        let expected = "the function `odd` does not decode what follows: 2 bytes";
        assert!(said[0].ends_with(expected), "{said:?}");
    }
}

#[test]
fn one_that_panics_is_an_error_of_the_file_and_of_no_other() {
    let source = "\
meta:
  id: t
seq:
  - {id: a, size: 2, process: falls}
instances:
  far: {pos: 1, type: inner}
types:
  inner:
    seq:
      - {id: b, size: 1, process: falls}
";
    let fell = |bytes: usize| {
        plan::Error::Function(Broken::Panicked {
            name: "falls".into(),
            said: format!("it fell on {bytes} bytes"),
        })
    };
    for engine in Engine::ALL {
        let parser = parser(source, engine, &functions());
        // An instance that a file may be without is not one it is without
        // when the function that decodes it panics.
        for (input, bytes) in [(b"!a", 2), (b"a!", 1)] {
            let error = parser.data(input).unwrap_err();
            let said = format!("the function `falls` panicked: it fell on {bytes} bytes");
            assert_eq!(error.to_string(), said, "{}", engine.name());
            assert_eq!(error, Failed::Run(fell(bytes)));
            assert_eq!(parser.fields(input), Err(fell(bytes)));
            assert_eq!(parser.check(input), Err(fell(bytes)));
            assert_eq!(parser.explain(input), Err(fell(bytes)));
        }
        let data = parser.data(b"ab").unwrap().unwrap();
        assert_eq!(data.json, r#"{"a":"6162","far":{"b":"62"}}"#);
        assert_eq!(parser.check(b"ab"), Ok(Some(2)));
    }
}

#[test]
fn a_function_that_panicked_is_not_asked_again_for_the_same_file() {
    // Checking has a second plan, for a file too deep for the first.
    let source = "\
meta:
  id: t
seq:
  - {id: a, size: 1, process: counted}
instances:
  far: {pos: 9, type: u1}
";
    let mut found = Vec::new();
    for engine in Engine::ALL {
        let calls = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&calls);
        let functions = Functions::new().with("counted", move |_| {
            count.fetch_add(1, Ordering::Relaxed);
            panic!("never")
        });
        let checked = parser(source, engine, &functions).check(b"a");
        found.push((checked.is_err(), calls.load(Ordering::Relaxed)));
    }
    assert_eq!(found, [(true, 1); 3]);
}

#[test]
fn a_file_too_deep_for_the_marks_is_checked_with_the_functions() {
    // Each level is a field and a function: the plan with no field goes
    // deeper than the one that keeps some.
    let source = "\
meta:
  id: t
seq:
  - {id: more, type: u1}
  - {id: next, size-eos: true, process: shift(0), type: t, if: more != 0}
instances:
  far: {pos: 0, type: u1, if: more == 0}
";
    let mut depths = Vec::new();
    for engine in Engine::ALL {
        let parser = parser(source, engine, &functions());
        let deepest = (1..600).find(|deep| {
            let input: Vec<u8> = (0..*deep).map(|at| u8::from(at + 1 < *deep)).collect();
            let told = parser.check_told(&input).unwrap().unwrap();
            told.left_out.is_err()
        });
        depths.push(deepest);
    }
    assert!(depths[0].is_some(), "{depths:?}");
    assert!(depths.iter().all(|one| *one == depths[0]), "{depths:?}");
}

#[test]
fn a_parser_with_functions_is_shared_between_threads() {
    fn shared<T: Send + Sync>(value: T) -> T {
        value
    }
    let parser = shared(parser(LINES, Engine::Tiered, &functions()));
    std::thread::scope(|scope| {
        for by in 0..4u8 {
            let parser = &parser;
            scope.spawn(move || {
                for _ in 0..50 {
                    let read = parser.parse(&[by, 1, 2, 3, 4]).unwrap().unwrap();
                    assert!(read.1.contains(&format!("\"kind\":{}", by + 1)), "{read:?}");
                }
            });
        }
    });
}

/// The specifications of the suite whose functions are not in their
/// descriptions, on its own files, when it is there.
#[test]
fn the_functions_of_the_suite_decode_its_files() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    let formats = suite.join("formats");
    if !formats.join("process_custom.ksy").exists() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return;
    }
    let around = |bytes: &[u8]| Ok([b"_", bytes, b"_"].concat());
    let functions = Functions::new()
        .with("my_custom_fx", |args| match *args {
            [Arg::Int(key), Arg::Bool(up), Arg::Bytes(_)] => Ok(Box::new(move |bytes: &[u8]| {
                let by = if up {
                    key as u8
                } else {
                    (key as u8).wrapping_neg()
                };
                Ok(bytes.iter().map(|byte| byte.wrapping_add(by)).collect())
            })),
            _ => Err(format!("{args:?}")),
        })
        .with("nested.deeply.custom_fx", move |args| match *args {
            [Arg::Int(7)] => Ok(Box::new(around)),
            _ => Err(format!("{args:?}")),
        })
        .with("custom_fx_no_args", move |args| match *args {
            [] => Ok(Box::new(around)),
            _ => Err(format!("{args:?}")),
        });
    for (name, file, expected) in [
        (
            "process_custom",
            "process_rotate.bin",
            r#"{"buf1":"10b39494f4","buf2":"5fba7b9363235f","key":1,"buf3":"2933b138b1"}"#,
        ),
        (
            "process_custom_no_args",
            "process_rotate.bin",
            r#"{"buf":"5f09ac8d8ded5f"}"#,
        ),
        (
            "process_term_struct",
            "term_strz.bin",
            r#"{"s1":{"value":"464f4f"},"s2":{"value":"424152"},"s3":{"value":"5c42415a20"}}"#,
        ),
        // `a` is 0x8888a704, then 0x7aaa92d1. The two instances of the
        // structure without a function read in the streams of the others.
        (
            "process_repeat_usertype_dynarg_custom",
            "process_rotate.bin",
            r#"{"blocks":[{"a":2290657028},{"a":2057999057}],"blocks_b":{"dummy":1,"blocks_0_b":232,"blocks_1_b":58}}"#,
        ),
    ] {
        let input = fs::read(suite.join("src").join(file)).unwrap();
        let description = formats.join(format!("{name}.ksy"));
        for engine in Engine::ALL {
            let parser =
                Parser::load_with(&description, &[&formats], &[], engine, &functions).unwrap();
            let data = parser.parse(&input).unwrap().unwrap().1;
            assert_eq!(data, expected, "{name}, {}", engine.name());
        }
    }
}

/// A directory of these files, for this test alone.
fn directory(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trame-functions-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (name, bytes) in files {
        fs::write(dir.join(name), bytes).unwrap();
    }
    dir
}

fn run_in<A: AsRef<OsStr>>(dir: &Path, args: &[A]) -> (Option<i32>, String, String) {
    let ran = Command::new(TRAME)
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (ran.status.code(), text(ran.stdout), text(ran.stderr))
}

#[test]
fn the_command_says_which_function_is_missing_and_who_takes_it() {
    let dir = directory(
        "command",
        &[("lines.ksy", LINES.as_bytes()), ("file.bin", b"\x01abcd")],
    );
    for command in ["parse", "check"] {
        for engine in Engine::ALL {
            let args = [command, "--engine", engine.name(), "lines.ksy", "file.bin"];
            let (code, out, err) = run_in(&dir, &args);
            assert_eq!((code, out.as_str()), (Some(2), ""));
            let expected = "\
trame: functions of `process` that were not given:
  lines/lines: shift
  lines/first: shift
  lines::line/rest: a.wrap
trame: this command takes no function: the library `trame-cli` takes them, written in Rust
";
            assert_eq!(err, expected);
        }
    }
    // What is refused for another reason says nothing of them.
    fs::write(
        dir.join("other.ksy"),
        "meta: {id: t}\nseq:\n  - {id: a, type: gone}\n",
    )
    .unwrap();
    let (code, _, err) = run_in(&dir, &["parse", "other.ksy", "file.bin"]);
    assert_eq!(code, Some(2));
    // The name of the directory has the word.
    let err = err.replace(&dir.display().to_string(), "");
    assert!(!err.contains("function"), "{err}");
    fs::remove_dir_all(dir).unwrap();
}
