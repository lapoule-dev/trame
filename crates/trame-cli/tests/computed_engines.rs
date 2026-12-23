//! The computed instances of the data of a file: the same whichever engine
//! found the fields, those that the test suite of Kaitai states, those of
//! descriptions of its gallery, and what the command says of the others.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_cli::{Arg, Data, Engine, Error, Failed, Functions, Parser};
use trame_core::expr::{self, Env, EvalError, Expr, Value};
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_ksy::kst::{self, Expected, Expects};
use trame_ksy::load::load_from;
use trame_ksy::yaml::{self, Yaml};

/// The parsers of a description, one for each engine.
fn parsers(description: &str) -> [Parser; 3] {
    let source = format!("meta:\n  id: t\n  endian: le\n{description}");
    let library = Library::alone(import(&source).unwrap());
    Engine::ALL
        .map(|engine| Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}")))
}

/// What a file holds, which every engine gives.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Result<Option<Data>, Failed> {
    let [first, others @ ..] = parsers.each_ref().map(|parser| parser.data(input));
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first
}

fn told(data: &Data) -> Vec<String> {
    data.uncomputed.iter().map(ToString::to_string).collect()
}

const ENTRIES: &str = "
seq:
  - {id: count, type: u1}
  - {id: entries, type: 'entry(_index)', repeat: expr, repeat-expr: count}
  - {id: rest, size-eos: true}
instances:
  names: {value: '[entries[0].name, \"none\"]'}
  last: {value: entries.last}
  total: {value: entries.last.sum}
  table: {value: '[1, 10, 100, 1000]'}
types:
  entry:
    params: [{id: nth, type: u1}]
    seq:
      - {id: kind, type: u1, enum: kind}
      - {id: at, type: u1}
      - id: value
        type:
          switch-on: kind
          cases:
            'kind::byte': u1
            'kind::float': f4
            'kind::pair': pair
    instances:
      body: {pos: at, size: 2}
      name: {value: 'kind == kind::pair ? \"pair\" : body.to_s(\"ASCII\")'}
      weight: {value: '_root.table[nth]'}
      sum: {value: 'weight + (nth == 0 ? 0 : _parent.entries[nth - 1].sum)'}
      half: {value: 'value.as<pair>.left / 2.0', if: 'kind == kind::pair'}
      same: {value: value}
  pair:
    seq:
      - {id: left, type: u1}
      - {id: right, type: u1}
    instances:
      ratio: {value: left / right}
enums:
  kind: {0: byte, 1: float, 2: pair}
";

#[test]
fn every_engine_gives_the_same_values() {
    let parsers = parsers(ENTRIES);
    let input = [
        &[3, 0, 0, 7, 1, 1][..],
        &0.1f32.to_le_bytes(),
        &[2, 11, 9, 0, b'o', b'k'],
    ]
    .concat();
    let data = agreed(&parsers, &input).unwrap().expect("no match");
    let expected = concat!(
        r#"{"count":3,"entries":["#,
        r#"{"kind":{"name":"byte","value":0},"at":0,"value":7,"body":"0300","#,
        r#""name":"\u0003\u0000","weight":1,"sum":1,"same":7},"#,
        r#"{"kind":{"name":"float","value":1},"at":1,"value":0.1,"body":"0000","#,
        r#""name":"\u0000\u0000","weight":10,"sum":11,"same":0.1},"#,
        r#"{"kind":{"name":"pair","value":2},"at":11,"value":{"left":9,"right":0},"#,
        r#""body":"0b09","name":"pair","weight":100,"sum":111,"half":4.5,"#,
        r#""same":{"path":"entries/2/value"}}],"rest":"6f6b","#,
        r#""names":["\u0003\u0000","none"],"last":{"path":"entries/2"},"#,
        r#""total":111,"table":[1,10,100,1000]}"#
    );
    assert_eq!(data.json, expected);
    let ratio = "entries/2/value/ratio (t::pair/ratio): it cannot be worked out: \
                 division by zero";
    assert_eq!(told(&data), [ratio]);
    // Every file that is a little different, whether it is read or not.
    let mut read = 0;
    for at in 0..input.len() {
        for byte in [0, 1, 2, 3, 200] {
            let mut other = input.clone();
            other[at] = byte;
            read += usize::from(agreed(&parsers, &other).unwrap().is_some());
        }
    }
    assert!(read > 40, "{read}");
}

#[test]
fn every_engine_computes_from_what_its_parser_is_given() {
    let description = "
meta: {id: t, endian: le}
params:
  - {id: n, type: u2}
seq:
  - {id: held, size: 2, process: 'shift(n)', type: held}
  - {id: sub, type: t(n - 1), if: n > 1}
instances:
  double: {value: n * 2}
types:
  held:
    seq:
      - {id: a, type: u1}
      - {id: b, type: u1}
    instances:
      sum: {value: a + b}
      top: {value: _root.n}
";
    let library = Library::alone(import(description).unwrap());
    let functions = Functions::new().with("shift", |args| match *args {
        [Arg::Int(by)] => Ok(Box::new(move |bytes: &[u8]| {
            Ok(bytes.iter().map(|byte| byte + by as u8).collect())
        })),
        _ => Err("it takes a number".into()),
    });
    let params = [("n".to_string(), "2".into())];
    let parsers = Engine::ALL.map(|engine| {
        Parser::new_with(&library, &params, engine, &functions)
            .unwrap_or_else(|error| panic!("{error}"))
    });
    let data = agreed(&parsers, &[1, 2, 3, 4]).unwrap().expect("no match");
    let expected = concat!(
        r#"{"held":{"a":3,"b":4,"sum":7,"top":2},"#,
        r#""sub":{"held":{"a":4,"b":5,"sum":9,"top":2},"double":2},"#,
        r#""double":4}"#
    );
    assert_eq!(data.json, expected);
    assert_eq!(told(&data), Vec::<String>::new());
}

#[test]
fn a_number_of_eight_bytes_is_the_same_in_a_plan_and_in_the_data() {
    // Each condition is asked twice: of the plan, which reads one byte or
    // two by it, and of what the data says of it.
    let conds = [
        "a > 5",
        "a / 2 > 5",
        "a - 1 > b",
        "a.as<s8> == b",
        "a.as<s8> < 0",
        "b.as<u8> > 5",
        "b.as<u8> == a",
        "b.as<u8> / 3 > 100",
        "b.as<u8>.as<s8> == b",
        "c.as<u8> > a",
        "(c - 1).as<u8> == 18446744073709551615",
        "(a + 1).as<s8> == 0",
        "a.to_s == \"18446744073709551615\"",
    ];
    let words = [
        0,
        1,
        7,
        1 << 62,
        (1 << 63) - 1,
        1 << 63,
        u64::MAX - 1,
        u64::MAX,
    ];
    let (mut held, mut not) = (0, 0);
    for cond in conds {
        let parsers = parsers(&format!(
            "seq:\n  - {{id: a, type: u8}}\n  - {{id: b, type: s8}}\n  - {{id: c, type: s1}}\n  \
             - {{id: said, size: '({cond}) ? 1 : 2'}}\ninstances:\n  same: {{value: '{cond}'}}\n"
        ));
        for (a, b) in words.iter().flat_map(|a| words.map(|b| (*a, b))) {
            for c in [0, 0xff] {
                let input = [&a.to_le_bytes()[..], &b.to_le_bytes(), &[c, 0, 0]].concat();
                let what = format!("{cond}: {a} {b} {c}");
                let data = agreed(&parsers, &input).unwrap().expect(&what);
                let holds = data.end == 18;
                assert!(
                    data.json.ends_with(&format!(r#","same":{holds}}}"#)),
                    "{what}: {data:?}"
                );
                held += usize::from(holds);
                not += usize::from(!holds);
            }
        }
    }
    assert!(held > 300 && not > 300, "{held} {not}");
}

#[test]
fn what_takes_too_many_steps_is_an_error_and_is_checked_all_the_same() {
    let mut description = "seq: [{id: a, size-eos: true}]\ninstances:\n".to_string();
    description += "  x0: {value: a}\n";
    for next in 1..=100 {
        let last = next - 1;
        description += &format!("  x{next}: {{value: '[x{last}, x{last}]'}}\n");
    }
    let parsers = parsers(&description);
    let error = agreed(&parsers, b"ab").unwrap_err();
    assert!(matches!(error, Failed::Computed(_)), "{error}");
    let expected = "what is computed from it takes more than 4195072 steps";
    assert_eq!(error.to_string(), expected);
    // Checking computes nothing.
    for parser in &parsers {
        assert_eq!(parser.check(b"ab"), Ok(Some(2)));
    }
}

/// What a specification expects is made of constants.
struct Constants;

impl Env for Constants {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        Err(EvalError::UnknownName(name.into()))
    }
}

/// The JSON where a way by names and by numbers leads. A structure that is
/// a value is where its path says.
fn at<'j>(data: &'j Yaml, way: &Expr) -> Option<&'j Yaml> {
    let (base, name) = match way {
        Expr::Name(name) => return data.get(name),
        Expr::Member(base, name) => (base, name),
        Expr::Index(base, index) => match **index {
            Expr::Int(index) => return at(data, base)?.items().get(index as usize),
            _ => return None,
        },
        _ => return None,
    };
    let held = at(data, base)?;
    let path = || {
        let mut names = held.get("path")?.text()?.split('/');
        names.try_fold(data, |held, name| match held {
            Yaml::Seq(items) => items.get(name.parse::<usize>().ok()?),
            _ => held.get(name),
        })
    };
    held.get(name).or_else(|| path()?.get(name))
}

/// Whether an expression is such a way, and not through what Kaitai puts in
/// every structure or asks of a value.
fn is_way(expr: &Expr) -> bool {
    let of_data = |name: &str| {
        !name.starts_with('_') && !["size", "length", "first", "last", "to_s"].contains(&name)
    };
    match expr {
        Expr::Name(name) => of_data(name),
        Expr::Member(base, name) => of_data(name) && is_way(base),
        Expr::Index(base, index) => matches!(**index, Expr::Int(_)) && is_way(base),
        _ => false,
    }
}

/// Whether a way goes through one of these names.
fn through(way: &Expr, names: &HashSet<String>) -> bool {
    match way {
        Expr::Name(name) => names.contains(name),
        Expr::Member(base, name) => names.contains(name) || through(base, names),
        Expr::Index(base, _) => through(base, names),
        _ => false,
    }
}

/// Whether the JSON is what a specification expects, or `None` for what is
/// not a constant.
fn says(json: &Yaml, expected: &Expr) -> Option<bool> {
    if let Expr::EnumLit { label, .. } = expected {
        return Some(json.get("name").and_then(Yaml::text) == Some(label));
    }
    let text = json.text();
    Some(match expr::eval(expected, &Constants).ok()? {
        Value::Int(number) => text == Some(&number.to_string()),
        Value::Bool(bit) => text == Some(&bit.to_string()),
        Value::Str(expected) => text == Some(&expected),
        Value::Float(float) => {
            let read: f64 = text?.parse().ok()?;
            read == float || read as f32 == float as f32
        }
        Value::Array(items) => {
            let byte = |item: &Value| match item {
                Value::Int(byte @ 0..=255) => Some(format!("{byte:02x}")),
                _ => None,
            };
            let bytes: Option<String> = items.iter().map(byte).collect();
            match text {
                Some(_) => text == bytes.as_deref(),
                None => {
                    let Expr::Array(items) = expected else {
                        return None;
                    };
                    let mut both = json.items().iter().zip(items);
                    json.items().len() == items.len()
                        && both.all(|(json, item)| says(json, item) == Some(true))
                }
            }
        }
        _ => return None,
    })
}

/// Kaitai's own suite and gallery, when their submodules are there.
fn kaitai(name: &str) -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai");
    let found = root.join(name);
    if !found
        .read_dir()
        .is_ok_and(|mut files| files.next().is_some())
    {
        eprintln!("skipped: no {name} of Kaitai Struct (git submodule update --init)");
        return None;
    }
    Some(found)
}

#[test]
fn the_data_says_what_the_specifications_of_the_suite_state() {
    let Some(suite) = kaitai("tests") else { return };
    let formats = suite.join("formats");
    let dirs = [formats.clone(), formats.join("ks_path")];
    let (mut stated, mut absent, mut wrong) = (0, Vec::new(), Vec::new());
    let mut specs: Vec<PathBuf> = fs::read_dir(suite.join("spec/ks"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    specs.sort();
    for file in specs {
        let Ok(spec) = kst::load(&file) else { continue };
        let Expects::Data(asserts) = &spec.expects else {
            continue;
        };
        let description = formats.join(format!("{}.ksy", spec.id));
        let load = |engine| Parser::load_from(&description, &dirs, engine);
        let parsers = match (load(Engine::Reference), load(Engine::Compiled)) {
            (Ok(one), Ok(other)) => [one, other],
            (Err(Error::Refused(_) | Error::Load(_) | Error::NotGiven(_)), _) => continue,
            _ => panic!("{}", spec.id),
        };
        let input = fs::read(suite.join("src").join(&spec.data)).unwrap();
        // The data has no parameters, and no instance that no plan reads.
        let library = load_from(&description, &dirs).unwrap();
        let types = library.roots.iter().flat_map(|root| root.all());
        let params = types.flat_map(|ty| ty.params.iter().map(|param| param.id.clone()));
        let unread = parsers[0].unread().iter();
        let unread = unread.filter_map(|name| Some(name.rsplit_once('/')?.1.to_string()));
        let handed: HashSet<String> = params.chain(unread).collect();
        let [one, other] = parsers.each_ref().map(|parser| parser.data(&input));
        assert_eq!(one, other, "{}", spec.id);
        let Ok(Some(data)) = one else { continue };
        let json = yaml::load(&data.json).unwrap();
        for assert in asserts {
            let Expected::Value(expected) = &assert.expected else {
                continue;
            };
            let parsed = (expr::parse(&assert.actual), expr::parse(expected));
            let (Ok(actual), Ok(expected)) = parsed else {
                continue;
            };
            if !is_way(&actual) || expected == Expr::Name("null".into()) {
                continue;
            }
            let name = format!("{}: {}", spec.id, assert.actual);
            match at(&json, &actual) {
                None if through(&actual, &handed) => {}
                None => absent.push(name),
                Some(json) => match says(json, &expected) {
                    Some(true) => stated += 1,
                    Some(false) => wrong.push(name),
                    None => {}
                },
            }
        }
    }
    assert_eq!(wrong, Vec::<String>::new());
    // Bytes are one text: one of them has no place of its own.
    let bytes = [0, 1].map(|at| format!("expr_bytes_non_literal: calc_bytes[{at}]"));
    assert_eq!(absent, bytes);
    assert!(stated > 1150, "{stated}");
}

/// The data of a file read with a description of the gallery.
fn of_the_gallery(gallery: &Path, description: &str, input: &[u8]) -> Data {
    let parsers = Engine::ALL.map(|engine| {
        Parser::load(&gallery.join(description), gallery, engine)
            .unwrap_or_else(|error| panic!("{error}"))
    });
    agreed(&parsers, input).unwrap().expect("no match")
}

fn sample(name: &str) -> Vec<u8> {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/../trame-core/tests/data");
    fs::read(format!("{data}/{name}")).unwrap()
}

#[test]
fn descriptions_of_the_gallery_compute_what_they_say_of_real_files() {
    let Some(gallery) = kaitai("formats") else {
        return;
    };
    // What each computes of its file, in the order it is written.
    let cases: [(&str, &str, &[&str]); 3] = [
        (
            "media/wav.ksy",
            "tiny.wav",
            &[
                r#""chunk_id":{"name":"riff","value":1179011410},"is_riff_chunk":true,"#,
                r#""form_type":{"name":"wave","value":1163280727},"is_form_type_wave":true,"#,
                r#""chunk_id":{"name":"fmt","value":544501094},"chunk_data":{"#,
                r#""is_extensible":false,"is_basic_pcm":true,"is_basic_float":false,"#,
                r#""chunk_id":{"name":"data","value":1635017060},"chunk_data":{"#,
            ],
        ),
        (
            "archive/zip.ksy",
            "tiny.zip",
            &[
                r#""hour":0,"second":0,"padded_second":"00","padded_minute":"00","#,
                r#""year_minus_1980":0,"year":1980,"padded_day":"01","padded_month":"01","#,
                r#""padded_year":"1980"}"#,
                r#""deflated_mode":{"name":"normal","value":0}"#,
            ],
        ),
        (
            "image/png.ksy",
            "tiny.png",
            &[
                r#""type":"IDAT","is_ancillary":false,"is_private":false,"#,
                r#""type":"IEND","is_ancillary":false,"is_private":false,"#,
            ],
        ),
    ];
    for (description, file, parts) in cases {
        let data = of_the_gallery(&gallery, description, &sample(file));
        assert_eq!(told(&data), Vec::<String>::new(), "{file}");
        let mut left = data.json.as_str();
        for part in parts {
            let Some((_, rest)) = left.split_once(part) else {
                panic!("{file}: no {part} in {left}");
            };
            left = rest;
        }
    }
}

#[test]
fn the_command_prints_what_is_computed_and_says_what_is_not() {
    let dir = std::env::temp_dir().join(format!("trame-computed-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let description = "\
meta: {id: t}
seq:
  - {id: a, type: u1, repeat: eos}
instances:
  half: {value: 'a[0] / 2.0'}
  ratio: {value: 'a[0] / a[1]'}
  stream: {value: _io}
";
    let (ksy, one, two) = (dir.join("t.ksy"), dir.join("one"), dir.join("two"));
    fs::write(&ksy, description).unwrap();
    fs::write(&one, [6, 2]).unwrap();
    fs::write(&two, [3, 0]).unwrap();
    let run = |command: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_trame"))
            .args([Path::new(command), &ksy, &one, &two])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (text(output.stdout), text(output.stderr))
    };
    let (out, err) = run("parse");
    assert_eq!(
        out,
        "{\"a\":[6,2],\"half\":3,\"ratio\":3}\n{\"a\":[3,0],\"half\":1.5}\n"
    );
    let stream = "not computed: stream (t/stream): not known how to work it out: \
                  a stream as a value";
    let ratio = "not computed: ratio (t/ratio): it cannot be worked out: division by zero";
    let (one, two) = (one.display(), two.display());
    let expected =
        format!("trame: {one}: {stream}\ntrame: {two}: {ratio}\ntrame: {two}: {stream}\n");
    assert_eq!(err, expected);
    // Checking says nothing of them.
    let (out, err) = run("check");
    assert_eq!(out.lines().count(), 2);
    assert_eq!(err, "");
    fs::remove_dir_all(&dir).unwrap();
}
