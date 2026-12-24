//! Types that a description names and does not define, given to a parser
//! through every engine: read by a function in Rust, or by the parser of
//! another description; one that is missing, that fails, that panics, that
//! takes too long or nests too deep; and what the command says of them.

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;

use trame_cli::{Arg, Does, Engine, Error, Failed, Found, Functions, Missing, Parser, Value};
use trame_core::model::Library;
use trame_core::plan::{self, Broken, MAX_DEPTH};
use trame_ksy::import::import;

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap_or_else(|error| panic!("{error}\n{source}"))],
        imports: vec![Vec::new()],
    }
}

/// A description of this name that may name types which it does not define.
fn open(id: &str, rest: &str) -> String {
    format!("meta: {{id: {id}, endian: le, encoding: ASCII, ks-opaque-types: true}}\n{rest}")
}

fn parser(source: &str, engine: Engine, functions: &Functions) -> Parser {
    Parser::new_with(&library(source), &[], engine, functions)
        .unwrap_or_else(|error| panic!("{error}\n{source}"))
}

/// These, and the parser of one more description, under its own name.
fn with(functions: Functions, name: &str, source: &str, engine: Engine) -> Functions {
    let made = Parser::type_of(&library(source), engine, &functions);
    let made = made.unwrap_or_else(|error| panic!("{error}\n{source}"));
    functions.with_type(name, made)
}

fn alone(name: &str, source: &str, engine: Engine) -> Functions {
    with(Functions::new(), name, source, engine)
}

/// The data of a file, the same whichever engine reads each description.
fn data(source: &str, others: &[(&str, &str)], input: &[u8]) -> Option<String> {
    let mut told: Option<Option<String>> = None;
    for outside in Engine::ALL {
        for inside in Engine::ALL {
            let all = others.iter().fold(Functions::new(), |all, (name, source)| {
                with(all, name, source, inside)
            });
            let parser = parser(source, outside, &all);
            let one = parser.data(input).unwrap_or_else(|error| panic!("{error}"));
            let checked = parser.check(input).unwrap();
            assert_eq!(checked, one.as_ref().map(|data| data.end));
            assert_eq!(parser.explain(input).unwrap().is_none(), one.is_some());
            let one = one.map(|data| {
                assert_eq!((data.left_out, data.uncomputed), (vec![], vec![]));
                data.json
            });
            let names = (outside.name(), inside.name());
            assert_eq!(told.get_or_insert_with(|| one.clone()), &one, "{names:?}");
        }
    }
    told.unwrap()
}

const POINT: &str = "
meta: {id: point, endian: le}
seq: [{id: x, type: u2}, {id: y, type: u1}]
instances:
  sum: {value: x + y}
  first: {pos: 0, type: u1}
  size: {value: _io.size}
";

#[test]
fn a_parser_reads_a_type_of_another_description() {
    let source = open(
        "t",
        "
seq:
  - {id: one, type: point}
  - {id: sized, type: point, size: 4}
  - {id: ended, type: point, terminator: 0x7c}
  - {id: hidden, type: point, size: 3, process: xor(1)}
  - {id: some, type: point, repeat: expr, repeat-expr: one.y}
  - {id: last, type: u1}
  - {id: chosen, type: {switch-on: last, cases: {5: point, _: u1}}}
instances:
  far: {pos: 1, type: point}
  asked: {value: 'some[1].sum + one.x'}
",
    );
    let input = [
        &[1, 0, 2][..],
        &[3, 0, 4, 9],
        &[5, 0, 6, 0x7c],
        &[6, 1, 9],
        &[1, 0, 1, 2, 0, 2],
        &[5],
        &[7, 0, 8],
    ]
    .concat();
    let point = |x: u16, y: u8, size: usize| {
        let (sum, first) = (x + u16::from(y), x as u8);
        format!(r#"{{"x":{x},"y":{y},"sum":{sum},"first":{first},"size":{size}}}"#)
    };
    let rest = |from: usize| input.len() - from;
    let expected = format!(
        r#"{{"one":{},"sized":{},"ended":{},"hidden":{},"some":[{},{}],"last":5,"chosen":{},"far":{},"asked":5}}"#,
        point(1, 2, rest(0)),
        point(3, 4, 4),
        point(5, 6, 3),
        point(7, 8, 3),
        point(1, 1, rest(14)),
        point(2, 2, rest(17)),
        point(7, 8, rest(21)),
        point(0x200, 3, rest(1)),
    );
    assert_eq!(data(&source, &[("point", POINT)], &input), Some(expected));
    // One byte fewer is no match, and why is told from where the type is.
    let short = &input[..input.len() - 1];
    assert_eq!(data(&source, &[("point", POINT)], short), None);
    let functions = alone("point", POINT, Engine::Tiered);
    let parser = parser(&source, Engine::Tiered, &functions);
    let why = parser.explain(short).unwrap().unwrap().to_string();
    for part in ["at byte 21", "in chosen", "point", "at byte 2, in y"] {
        assert!(why.contains(part), "{part}: {why}");
    }
}

/// The last field read is that of the type, and not a field of its own that
/// holds what was found.
#[test]
fn the_field_of_a_type_is_told_by_its_name() {
    let source = open(
        "t",
        "seq: [{id: a, type: u1}, {id: all, type: point, repeat: eos}]\n",
    );
    for engine in Engine::ALL {
        let parser = parser(&source, engine, &alone("point", POINT, engine));
        let parsed = parser.fields(&[9, 1, 0, 2, 1, 0, 2]).unwrap().unwrap();
        assert_eq!(parser.last_read(&parsed), Some(("all/1".into(), 7)));
    }
}

/// `_root` in the other description is its own first type, whatever holds
/// it, and what is computed over the structures of the two stays in each.
#[test]
fn a_description_keeps_its_own_root() {
    let child = "
meta: {id: child, encoding: ASCII}
seq:
  - {id: a, type: str, terminator: 0x7c}
  - {id: b, type: str, terminator: 0x7c, consume: false}
  - {id: c, type: inner}
types:
  inner:
    seq:
      - {id: c, type: str, terminator: 0x40, include: true, if: _root.yes}
    instances: {up: {value: _parent}, top: {value: _root}}
instances:
  'yes': {value: 'true'}
";
    let source = open(
        "t",
        "
seq: [{id: held, type: holder}]
types: {holder: {seq: [{id: child, type: child}]}}
instances: {'yes': {value: 'false'}, same: {value: held.child}}
",
    );
    let found = r#"{"a":"foo","b":"bar","c":{"c":"|baz@","up":{"path":"held/child"},"top":{"path":"held/child"}},"yes":true}"#;
    let json = data(&source, &[("child", child)], b"foo|bar|baz@").unwrap();
    assert!(
        json.starts_with(&format!(r#"{{"held":{{"child":{found}}}"#)),
        "{json}"
    );
    assert!(json.contains(r#""yes":false"#), "{json}");
}

const BUFFER: &str = "
meta: {id: buffer, endian: le, encoding: ASCII}
params: [{id: len, type: u4}, {id: more, type: bool}]
seq:
  - {id: buf, type: str, size: len}
  - {id: last, type: u1, if: more}
instances: {twice: {value: len * 2}}
";

#[test]
fn a_type_is_read_with_its_arguments() {
    let source = open(
        "t",
        "
seq:
  - {id: one, type: 'buffer(5, true)'}
  - {id: n, type: u1}
  - {id: two, type: 'buffer(n, n > 2)', repeat: expr, repeat-expr: 2}
",
    );
    let read =
        |buf: &str, last: &str| format!(r#"{{"buf":"{buf}"{last},"twice":{}}}"#, 2 * buf.len());
    let others = [("buffer", BUFFER)];
    let json = data(&source, &others, b"foo|ba\x02abcd").unwrap();
    let two = [read("ab", ""), read("cd", "")].join(",");
    let one = read("foo|b", r#","last":97"#);
    assert_eq!(json, format!(r#"{{"one":{one},"n":2,"two":[{two}]}}"#));
    let json = data(&source, &others, b"foo|ba\x03abcdefgh").unwrap();
    let two = [read("abc", r#","last":100"#), read("efg", r#","last":104"#)].join(",");
    assert_eq!(json, format!(r#"{{"one":{one},"n":3,"two":[{two}]}}"#));
    // A number that is 0 or 1 is a boolean where one is asked for.
    let number = open(
        "t",
        "seq: [{id: n, type: u1}, {id: a, type: 'buffer(1, n)'}]\n",
    );
    let json = data(&number, &others, &[1, b'a', 7]).unwrap();
    assert!(json.contains(r#""buf":"a","last":7"#), "{json}");
    let json = data(&number, &others, &[0, b'a', 7]).unwrap();
    assert!(json.contains(r#""buf":"a","twice""#), "{json}");
    // What it does not take is no match, and says why.
    let told = |call: &str, input: &[u8]| {
        let source = open(
            "t",
            &format!("seq: [{{id: n, type: s1}}, {{id: a, type: '{call}'}}]\n"),
        );
        assert_eq!(data(&source, &others, input), None, "{call}");
        let functions = alone("buffer", BUFFER, Engine::Tiered);
        let parser = parser(&source, Engine::Tiered, &functions);
        parser.explain(input).unwrap().unwrap().to_string()
    };
    for (call, why) in [
        ("buffer", "it takes 2 arguments and is handed 0"),
        ("buffer(1)", "it takes 2 arguments and is handed 1"),
        (
            "buffer(\"1\", true)",
            "len: Str(\"1\") is not something that it takes",
        ),
        ("buffer(1, 2)", "more: 2 does not do"),
        ("buffer(n, true)", "len: -1 is out of range"),
    ] {
        let told = told(call, &[0xff, 1, 2, 3]);
        assert!(told.contains(why), "{call}: {told}");
    }
    let one = open("t", "seq: [{id: a, type: 'point(1)'}]\n");
    assert_eq!(data(&one, &[("point", POINT)], &[1, 2, 3]), None);
}

/// The bytes that a type is shown are read first when they are counted, or
/// end at a terminator: `_io.pos` is past them, as in Kaitai.
#[test]
fn an_argument_is_worked_out_once_the_bytes_of_the_type_are_read() {
    let at = "
meta: {id: at}
params: [{id: p, type: u4}]
seq: [{id: m, size: 'p == 3 ? 1 : 0'}]
instances: {got: {value: p}}
";
    let source = open(
        "t",
        "
seq:
  - {id: a, type: at(_io.pos), size: 3}
  - {id: b, type: at(_io.pos), terminator: 0x2c}
  - {id: c, type: at(_io.pos), terminator: 0x2c, consume: false}
  - {id: e, type: at(_io.pos)}
  - {id: f, type: at(here), size: 2}
  - {id: g, size: here - 8}
  - {id: h, type: 'at(_io.eof ? 3 : 0)', size-eos: true}
instances: {here: {value: _io.pos}}
",
    );
    let held = |m: &str, got: u8| format!(r#"{{"m":"{m}","got":{got}}}"#);
    let [a, b, c, e] = [("61", 3), ("", 6), ("", 7), ("", 7)].map(|(m, got)| held(m, got));
    let (f, h) = (held("", 9), held("7a", 3));
    let expected =
        format!(r#"{{"a":{a},"b":{b},"c":{c},"e":{e},"f":{f},"g":"78","h":{h},"here":9}}"#);
    let input = b"abcde,f,,xz";
    assert_eq!(data(&source, &[("at", at)], input), Some(expected));
}

/// Every sort of value that a type is handed is a value of its parameter.
#[test]
fn a_parameter_is_given_every_sort_of_argument() {
    let other = "
meta: {id: other, endian: le}
params:
  - {id: b, type: bool}
  - {id: f, type: f8}
  - {id: s, type: str}
  - {id: y, type: bytes}
  - {id: e, type: u1, enum: kind}
  - {id: i, type: s2}
seq: [{id: a, type: u1, if: b}]
instances:
  values: {value: '[f, f + 1]'}
  text: {value: s + \"!\"}
  size: {value: y.size}
  named: {value: e}
  less: {value: i}
enums: {kind: {7: seven}}
";
    let source = open(
        "t",
        "seq: [{id: n, type: u1}, {id: x, type: 'other(n == 1, 1.5, \"12\", [1, 2], n + 6, -n)'}]\n",
    );
    assert_eq!(
        data(&source, &[("other", other)], &[1, 5]).unwrap(),
        concat!(
            r#"{"n":1,"x":{"a":5,"values":[1.5,2.5],"text":"12!","size":2,"#,
            r#""named":{"name":"seven","value":7},"less":-1}}"#
        )
    );
}

/// More lists of arguments than are kept from one run to the next.
#[test]
fn a_type_is_read_with_as_many_arguments_as_a_file_says() {
    let source = open(
        "t",
        "seq: [{id: all, type: 'buffer(_index % 100 + 1, false)', repeat: eos}]\n",
    );
    let sizes = || (1..=100).cycle().take(230);
    let input = vec![b'a'; sizes().sum()];
    let mut told = Vec::new();
    for outside in Engine::ALL {
        let functions = alone("buffer", BUFFER, Engine::Tiered);
        let parser = parser(&source, outside, &functions);
        // The second time with those that were kept.
        for _ in 0..2 {
            told.push(parser.parse(&input).unwrap().unwrap().1);
        }
    }
    assert!(told.iter().all(|one| *one == told[0]));
    for size in sizes() {
        assert!(told[0].contains(&format!(r#"{{"buf":"{}","twice":"#, "a".repeat(size))));
    }
}

#[test]
fn a_choice_is_made_between_two_types_that_were_read() {
    let source = |hidden: bool| {
        open(
            "t",
            &format!(
                "
seq:
  - {{id: plain, size: 1, type: hello, if: not hidden}}
  - {{id: other, size: 1, type: hello, process: xor(3), if: hidden}}
instances:
  hidden: {{value: '{hidden}'}}
  chosen: {{value: 'not hidden ? plain : other'}}
  one: {{value: chosen.one}}
"
            ),
        )
    };
    let hello = "{meta: {id: hello}, seq: [{id: one, type: u1}]}";
    let read = |hidden| data(&source(hidden), &[("hello", hello)], b"f").unwrap();
    let plain = r#"{"plain":{"one":102},"hidden":false,"chosen":{"path":"plain"},"one":102}"#;
    assert_eq!(read(false), plain);
    let other = r#"{"other":{"one":101},"hidden":true,"chosen":{"path":"other"},"one":101}"#;
    assert_eq!(read(true), other);
}

/// What reads in Rust: `word` takes a length and as many bytes, `odd` one
/// byte that is odd, `falls` panics on `!`, `long` says that it read more
/// than there is.
fn functions() -> Functions {
    Functions::new()
        .with_type("word", |_| {
            Ok(Box::new(|bytes: &[u8]| {
                let len = usize::from(*bytes.first().ok_or("it is empty")?);
                let word = bytes.get(1..=len).ok_or("it is cut")?;
                let found = [("len", Found::int(len as u8)), ("word", Found::bytes(word))];
                Ok((1 + len, Found::structure(found)))
            }))
        })
        .with_type("odd", |args| {
            let by = match *args {
                [] => 1,
                [Arg::Int(by)] => by as u8,
                _ => return Err(format!("{args:?}")),
            };
            Ok(Box::new(move |bytes: &[u8]| match bytes.first() {
                Some(byte) if byte % 2 == 1 => Ok((1, Found::int(byte.wrapping_mul(by)))),
                _ => Err("it is not odd".into()),
            }))
        })
        .with_type("falls", |_| {
            Ok(Box::new(|bytes: &[u8]| match bytes.first() {
                Some(b'!') => panic!("it fell on {} bytes", bytes.len()),
                _ => Ok((0, Found::null())),
            }))
        })
        .with_type("long", |_| {
            Ok(Box::new(|bytes: &[u8]| {
                Ok((bytes.len() + 1, Found::null()))
            }))
        })
}

/// What every engine gives for the same bytes, whoever reads the types.
#[test]
fn the_engines_read_the_same_types() {
    let part = open(
        "part",
        "
seq:
  - {id: len, type: b3}
  - {id: is, type: b1}
  - {id: by, type: b4}
  - {id: word, type: word, if: is}
  - {id: odd, type: 'odd(by)', repeat: expr, repeat-expr: len % 3, if: not is}
  - {id: rest, size: 'is ? word.len % 3 : 0'}
instances:
  late: {pos: len, type: odd}
  sum: {value: 'is ? word.len : odd.size'}
",
    );
    let source = open(
        "t",
        "
seq:
  - {id: n, type: u1}
  - {id: parts, type: part, repeat: expr, repeat-expr: n % 4}
  - {id: sized, type: part, size: parts.size, if: n % 8 > 5}
  - {id: buffer, type: 'buffer(n % 5, n % 2 == 0)', if: n > 128}
  - {id: end, type: falls}
instances:
  far: {pos: n % 6, type: word}
",
    );
    let parsers: Vec<Parser> = Engine::ALL
        .iter()
        .map(|engine| {
            let all = with(functions(), "part", &part, *engine);
            parser(&source, *engine, &with(all, "buffer", BUFFER, *engine))
        })
        .collect();
    let (mut state, mut told) = (11u64, [0; 3]);
    for _ in 0..6000 {
        let mut next = || {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (state >> 33) as u8
        };
        let len = next() % 24;
        let input: Vec<u8> = (0..len)
            .map(|_| match next() % 4 {
                0 => next(),
                1 => b'!',
                _ => next() % 8,
            })
            .collect();
        let read = parsers[0].data(&input);
        for parser in &parsers[1..] {
            assert_eq!(parser.data(&input), read, "{input:?}");
            assert_eq!(parser.check(&input), parsers[0].check(&input), "{input:?}");
        }
        told[match read {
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
fn a_type_that_is_missing_is_told_before_anything_is_read() {
    let source = open(
        "t",
        "
seq:
  - {id: a, type: word}
  - {id: b, type: gone}
  - {id: c, type: inner}
  - {id: d, size: 1, process: gone(1)}
types:
  inner: {seq: [{id: e, type: 'other::gone(1)'}, {id: f, type: gone, size: 1}]}
instances:
  far: {pos: 0, type: far}
",
    );
    for engine in Engine::ALL {
        let missing = match Parser::new_with(&library(&source), &[], engine, &functions()) {
            Err(error @ Error::NotGiven(_)) => error,
            Err(error) => panic!("{error}"),
            Ok(_) => panic!("a parser"),
        };
        let expected = "\
functions of `process` that were not given:
  t/d: gone
types that are not defined, and that nothing was given to read:
  t/b: gone
  t/far: far
  t::inner/e: other::gone
  t::inner/f: gone";
        assert_eq!(missing.to_string(), expected);
        let Error::NotGiven(missing) = missing else {
            unreachable!()
        };
        let reads = |one: &&trame_cli::NotGiven| one.does == Does::Reads;
        assert_eq!(missing.iter().filter(reads).count(), 4);
    }
    // A type that nothing says may be missing is wrong.
    let source = "{meta: {id: t}, seq: [{id: a, type: word}]}";
    let refused = Parser::new_with(&library(source), &[], Engine::Reference, &functions());
    assert!(matches!(refused, Err(Error::Faults { .. })));
}

#[test]
fn one_that_fails_is_no_match_and_one_that_panics_an_error() {
    let one = |ty: &str| {
        open(
            "t",
            &format!("seq: [{{id: n, type: u1}}, {{id: a, type: {ty}}}]\n"),
        )
    };
    for engine in Engine::ALL {
        let made = |ty: &str| parser(&one(ty), engine, &functions());
        let why = |ty: &str, input: &[u8]| {
            let parser = made(ty);
            assert_eq!(parser.data(input), Ok(None));
            assert_eq!(parser.check(input), Ok(None));
            parser.explain(input).unwrap().unwrap().to_string()
        };
        for (ty, input, reason) in [
            ("odd", &[0, 2][..], "it is not odd"),
            ("word", &[0], "it is empty"),
            ("word", &[0, 2, 0], "it is cut"),
            ("'odd(1, 2)'", &[0, 1], "[Int(1), Int(2)]"),
            ("long", &[0, 1], "it says that it read 2 bytes of 1"),
        ] {
            let why = why(ty, input);
            for part in ["at byte 1, in a", reason] {
                assert!(why.contains(part), "{ty}: {why}");
            }
        }
        // In the parser of another description too.
        let within = with(functions(), "held", &one("falls"), engine);
        for parser in [made("falls"), parser(&one("held"), engine, &within)] {
            let input = b"aa!!";
            let Err(Failed::Run(plan::Error::Function(broken))) = parser.data(&input[1..]) else {
                panic!("no error");
            };
            assert!(
                broken.to_string().contains("`falls` panicked: it fell on"),
                "{broken}"
            );
            assert!(parser.check(&input[1..]).is_err());
            assert!(parser.explain(&input[1..]).is_err());
            // Of that file, and of no other.
            assert!(parser.data(b"abc").unwrap().is_some());
        }
    }
}

/// The steps of a type are those of the run that asks for it.
#[test]
fn a_type_takes_the_steps_of_the_file() {
    // Each looks at all that follows: as many times as there are bytes.
    let rest = "
meta: {id: rest}
seq: [{id: a, type: u1}]
instances: {all: {pos: 0, type: u1, repeat: eos}}
";
    // Each works much out, and holds little.
    let works = "
meta: {id: works, encoding: ASCII}
seq: [{id: a, type: u1}]
instances:
  text: {pos: 0, type: str, size-eos: true}
  long: {value: (text + text + text + text + text + text + text + text).length}
";
    let source = open("t", "seq: [{id: rows, type: other, repeat: eos}]\n");
    for other in [rest, works] {
        for engine in Engine::ALL {
            let parser = parser(&source, engine, &alone("other", other, engine));
            assert!(parser.data(&[7; 50]).unwrap().is_some());
            let input = vec![7; 40_000];
            let stopped = parser.data(&input).unwrap_err();
            let most = plan::most_steps(input.len());
            let error = plan::Error::TooManySteps { most };
            assert_eq!(stopped, Failed::Run(error), "{}", engine.name());
            assert_eq!(
                parser.check(&input),
                Err(plan::Error::TooManySteps { most })
            );
        }
    }
}

/// What is not in the bytes that are read costs steps too: a parser for
/// each list of arguments, and a stack for each type that is deep.
#[test]
fn a_parser_and_a_stack_are_paid_for() {
    let stops = |source: &str, others: &[(&str, &str)], input: &[u8]| {
        let mut told = Engine::ALL.iter().map(|engine| {
            let all = others.iter().fold(Functions::new(), |all, (name, source)| {
                with(all, name, source, *engine)
            });
            let read = parser(source, *engine, &all).data(input);
            match read {
                Ok(read) => {
                    assert!(read.is_some());
                    false
                }
                Err(error) => {
                    let most = plan::most_steps(input.len());
                    let steps = plan::Error::TooManySteps { most };
                    assert_eq!(error, Failed::Run(steps));
                    true
                }
            }
        });
        let first = told.next().unwrap();
        assert!(told.all(|other| other == first));
        first
    };
    let one = "{meta: {id: one}, params: [{id: n, type: u2}], seq: [{id: a, type: u1}]}";
    let source = open("t", "seq: [{id: all, type: one(_index), repeat: eos}]\n");
    assert!(!stops(&source, &[("one", one)], &[1; 200]));
    assert!(stops(&source, &[("one", one)], &[1; 300]));
    // The same one is not made again.
    let source = open(
        "t",
        "seq: [{id: all, type: one(_index % 9), repeat: eos}]\n",
    );
    assert!(!stops(&source, &[("one", one)], &[1; 1000]));

    let point = "{meta: {id: point}, seq: [{id: a, type: u1}]}";
    let source = open(
        "t",
        "
seq:
  - {id: more, type: u1}
  - {id: next, type: t, if: more == 1}
  - {id: all, type: point, repeat: eos, if: more == 0}
",
    );
    let nested = |deep: usize| [vec![1; deep], vec![0; 400]].concat();
    assert!(!stops(&source, &[("point", point)], &nested(10)));
    assert!(stops(&source, &[("point", point)], &nested(100)));

    // A type that is not there is read once more, to tell why: these are
    // bytes for which reading them once each time is not too much.
    let bytes = "
meta: {id: bytes}
seq: [{id: all, type: u1, repeat: eos}, {id: more, type: u1}]
";
    let source = open(
        "t",
        "
seq: [{id: rows, type: row, repeat: eos}]
types:
  row: {seq: [{id: a, type: u1}], instances: {b: {pos: 0, type: bytes}}}
",
    );
    // Past that, those that are not there are not looked for any more.
    let whys = |rows: usize| {
        let told = Engine::ALL.map(|engine| {
            let parser = parser(&source, engine, &alone("bytes", bytes, engine));
            let data = parser.data(&vec![1; rows]).unwrap().unwrap();
            assert_eq!(data.left_out.len(), rows);
            let why = |why: Missing| data.left_out.iter().filter(|one| one.why == why).count();
            [why(Missing::NoMatch), why(Missing::TooLong)]
        });
        assert!(told.iter().all(|other| *other == told[0]), "{told:?}");
        told[0]
    };
    assert_eq!(whys(300), [300, 0]);
    let [read, not] = whys(450);
    assert!(read > 250 && not > 0 && read + not == 450, "{read} {not}");
}

/// Does this with the stack of a thread as it comes.
fn on_a_thread(work: impl FnOnce() + Send + 'static) {
    let thread = thread::Builder::new().stack_size(2 << 20);
    thread.spawn(work).unwrap().join().unwrap();
}

/// This, in as many parentheses as an expression may have.
fn deep(inside: &str) -> String {
    format!("{}{inside}{}", "(1 + ".repeat(30), ")".repeat(30))
}

/// Instances that need as much of the stack as working one out may: each
/// is worked out inside the next, and the last is asked for first.
fn much(from: &str) -> String {
    let mut instances = format!("instances:\n  much: {{value: x20}}\n  x0: {{value: {from}}}\n");
    for next in 1..=20 {
        let last = deep(&format!("x{}", next - 1));
        instances += &format!("  x{next}: {{value: '{last}'}}\n");
    }
    instances
}

/// A type nests as if it were read where it stands, and what it computes
/// has the room that it needs, as deep as a run goes.
#[test]
fn a_type_nests_with_what_holds_it_and_no_deeper() {
    let inner = format!(
        "
meta: {{id: inner}}
seq: [{{id: a, type: u1}}, {{id: next, type: inner, if: a > 1}}]
{}",
        much("a")
    );
    let source = open(
        "t",
        "
seq:
  - {id: more, type: u1}
  - {id: next, type: t, if: more == 1}
  - {id: held, type: inner, if: more == 0}
",
    );
    on_a_thread(move || {
        for engine in Engine::ALL {
            let parser = parser(&source, engine, &alone("inner", &inner, engine));
            let read = |outside: usize, inside: usize| {
                let input = [vec![1; outside], vec![0], vec![2; inside], vec![1]].concat();
                parser.data(&input)
            };
            // How deep it goes in what stands at some depth.
            let deepest = |outside: usize| {
                let (mut fits, mut not) = (0, MAX_DEPTH);
                while fits + 1 < not {
                    let some = (fits + not) / 2;
                    match read(outside, some) {
                        Ok(Some(data)) => {
                            assert!(data.json.ends_with('}'));
                            fits = some;
                        }
                        Ok(None) => panic!("no match"),
                        Err(error) => {
                            assert!(error.to_string().contains("deep"), "{error}");
                            not = some;
                        }
                    }
                }
                fits
            };
            // Each level outside is one that is not there inside.
            let counts = [0, 50, 100, 150, 190].map(deepest);
            let most = counts[0];
            assert!(most > 190, "{most}");
            assert_eq!(counts, [0, 50, 100, 150, 190].map(|outside| most - outside));
        }
    });
}

/// The parser for some arguments is made where they are known, however deep
/// that is.
#[test]
fn a_parser_is_made_for_arguments_that_are_known_deep_in_a_file() {
    // As much of the stack as making a plan of an expression takes.
    let handed = format!(
        "
meta: {{id: handed}}
params: [{{id: n, type: u1}}]
seq: [{{id: a, type: u1, if: '{} > 0'}}]
{}",
        deep("x1"),
        much("n")
    );
    let source = open(
        "t",
        "
seq:
  - {id: more, type: u1}
  - {id: next, type: t, if: more == 1}
  - {id: held, type: handed(more), if: more == 0}
",
    );
    on_a_thread(move || {
        for engine in Engine::ALL {
            let parser = parser(&source, engine, &alone("handed", &handed, engine));
            let read = |outside: usize| {
                let input = [vec![1; outside], vec![0, 7]].concat();
                parser.data(&input)
            };
            let deepest = (0..MAX_DEPTH).rev().find(|deep| read(*deep).is_ok());
            let deepest = deepest.unwrap_or_else(|| panic!("{:?}", read(0)));
            assert!(deepest > 190, "{deepest}");
            let json = read(deepest).unwrap().unwrap().json;
            assert!(
                json.contains(r#""held":{"a":7,"much":600,"x0":0,"#),
                "{json}"
            );
        }
    });
}

/// Descriptions inside one another, each read by the parser of the next.
#[test]
fn types_inside_types_are_bounded_too() {
    on_a_thread(|| {
        for engine in [Engine::Reference, Engine::Tiered] {
            let last = "{meta: {id: d0}, seq: [{id: a, type: u1}]}";
            let mut all = alone("d0", last, engine);
            let mut told = Vec::new();
            for at in 1..80 {
                let source = open(
                    &format!("d{at}"),
                    &format!("seq: [{{id: a, type: d{}}}]\n", at - 1),
                );
                let parser = parser(&source, engine, &all);
                told.push(match parser.data(&[7]) {
                    Ok(Some(data)) => {
                        let (open, shut) = (r#"{"a":"#.repeat(at + 1), "}".repeat(at + 1));
                        assert_eq!(data.json, format!("{open}7{shut}"));
                        true
                    }
                    Ok(None) => panic!("no match"),
                    Err(Failed::Run(plan::Error::Function(Broken::GaveUp { why, .. }))) => {
                        assert!(why.contains("deep"), "{why}");
                        false
                    }
                    Err(error) => panic!("{error}"),
                });
                all = all.with_type(&format!("d{at}"), parser.into_type());
            }
            let deepest = told.iter().take_while(|read| **read).count();
            assert!((30..70).contains(&deepest), "{deepest}");
            assert!(told[deepest..].iter().all(|read| !read));
        }
    });
}

#[test]
fn a_parser_is_given_as_a_type_with_what_it_was_given() {
    let library = library(BUFFER);
    let given = [
        ("len".to_string(), Value::Int(2)),
        ("more".to_string(), Value::Bool(false)),
    ];
    let one = open("t", "seq: [{id: a, type: buffer}]\n");
    for engine in Engine::ALL {
        let buffer = Parser::with_params(&library, &given, engine).unwrap();
        let functions = Functions::new().with_type("buffer", buffer.into_type());
        let made = parser(&one, engine, &functions);
        let json = made.parse(b"abc").unwrap().unwrap().1;
        assert_eq!(json, r#"{"a":{"buf":"ab","twice":4}}"#);
        // It takes no more.
        let handed = open("t", "seq: [{id: a, type: 'buffer(1)'}]\n");
        let handed = parser(&handed, engine, &functions);
        let why = handed.explain(b"abc").unwrap().unwrap().to_string();
        assert!(
            why.contains("it takes 0 arguments and is handed 1"),
            "{why}"
        );
    }
}

#[test]
fn a_description_that_gives_no_type_says_so() {
    let made = |source: &str| match Parser::type_of(
        &library(source),
        Engine::Reference,
        &Functions::new(),
    ) {
        Ok(_) => String::new(),
        Err(error) => error.to_string(),
    };
    assert_eq!(made(BUFFER), "");
    let missing = made(&open("t", "seq: [{id: a, type: gone}]\n"));
    assert!(missing.contains("t/a: gone"), "{missing}");
    // No value that is given is a structure.
    let whole = "
meta: {id: t}
params: [{id: n, type: u1}, {id: of, type: t}, {id: io, type: io}]
seq: [{id: a, type: u1}]
";
    let whole = made(whole);
    assert!(whole.contains("of: a structure"), "{whole}");
    assert!(whole.contains("io: a stream"), "{whole}");
    assert!(!whole.contains("n: "), "{whole}");
    // What cannot be known without the arguments ends the run.
    let late = open(
        "late",
        "params: [{id: n, type: u1}]\nseq: [{id: a, type: gone}]\n",
    );
    for engine in Engine::ALL {
        let source = open("t", "seq: [{id: a, type: 'late(1)'}]\n");
        let parser = parser(&source, engine, &alone("late", &late, engine));
        let error = parser.data(&[1]).unwrap_err().to_string();
        for part in ["late", "late/a: gone"] {
            assert!(error.contains(part), "{error}");
        }
    }
}

#[test]
fn a_parser_with_types_is_shared_between_threads() {
    let source = open(
        "t",
        "seq: [{id: n, type: u1}, {id: a, type: 'buffer(n, false)'}]\n",
    );
    let functions = alone("buffer", BUFFER, Engine::Tiered);
    let parser = parser(&source, Engine::Tiered, &functions);
    thread::scope(|scope| {
        for n in 0..4u8 {
            let parser = &parser;
            scope.spawn(move || {
                for _ in 0..50 {
                    let read = parser.parse(&[n, b'a', b'a', b'a']).unwrap().unwrap().1;
                    let buf = "a".repeat(n.into());
                    assert!(read.contains(&format!(r#""buf":"{buf}""#)), "{read}");
                }
            });
        }
    });
}

/// The descriptions of the suite that name others without importing them,
/// on its own file, when it is there.
#[test]
fn the_descriptions_of_the_suite_read_each_other() {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    let formats = suite.join("formats");
    if !formats.join("opaque_external_type.ksy").exists() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return;
    }
    let input = fs::read(suite.join("src/term_strz.bin")).unwrap();
    for engine in Engine::ALL {
        let mut functions = Functions::new();
        for name in ["hello_world", "opaque_external_type_02_child", "params_def"] {
            let file = formats.join(format!("{name}.ksy"));
            let library = trame_ksy::load::load(&file, &formats).unwrap();
            let read = Parser::type_of(&library, engine, &Functions::new()).unwrap();
            functions = functions.with_type(name, read);
        }
        for (name, expected) in [
            ("opaque_external_type", r#"{"hw":{"one":102}}"#),
            (
                "opaque_external_type_02_parent",
                r#"{"parent":{"child":{"s1":"foo","s2":"bar","s3":{"s3":"|baz@"},"some_method":true}}}"#,
            ),
            (
                "opaque_with_param",
                r#"{"one":{"buf":"foo|b","trailer":97}}"#,
            ),
            (
                "type_ternary_opaque",
                r#"{"dif_wo_hack":{"one":102},"is_hack":false,"dif":{"path":"dif_wo_hack"}}"#,
            ),
        ] {
            let file = formats.join(format!("{name}.ksy"));
            let parser = Parser::load_with(&file, &[&formats], &[], engine, &functions).unwrap();
            let data = parser.parse(&input).unwrap().unwrap().1;
            assert_eq!(data, expected, "{name}, {}", engine.name());
        }
    }
}

/// A directory of these files, for this test alone.
fn directory(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("trame-opaque-{name}-{}", std::process::id()));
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
fn the_command_says_which_type_is_missing_and_who_takes_it() {
    let source = open(
        "t",
        "seq: [{id: a, type: hello}, {id: b, type: 'far::away(1)'}]\n",
    );
    let files: [(&str, &[u8]); 2] = [("t.ksy", source.as_bytes()), ("file.bin", b"ab")];
    let dir = directory("command", &files);
    for command in ["parse", "check"] {
        for engine in Engine::ALL {
            let args = [command, "--engine", engine.name(), "t.ksy", "file.bin"];
            let (code, out, err) = run_in(&dir, &args);
            assert_eq!((code, out.as_str()), (Some(2), ""));
            let expected = "\
trame: types that are not defined, and that nothing was given to read:
  t/a: hello
  t/b: far::away
trame: this command takes no function: the library `trame-cli` takes them, written in Rust
";
            assert_eq!(err, expected);
        }
    }
    // One that may not be missing is refused, and says nothing of them.
    let other = source.replace("ks-opaque-types: true", "ks-opaque-types: false");
    fs::write(dir.join("other.ksy"), other).unwrap();
    let (code, _, err) = run_in(&dir, &["parse", "other.ksy", "file.bin"]);
    assert_eq!(code, Some(2));
    assert!(!err.contains("function"), "{err}");
    fs::remove_dir_all(dir).unwrap();
}
