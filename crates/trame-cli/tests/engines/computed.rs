//! The computed instances of the data of a file: the same whichever engine
//! found the fields, those of descriptions of the gallery of Kaitai, and what
//! the command says of the others.

use std::fs;
use std::path::Path;
use std::process::Command;

use trame_cli::{Arg, Data, Engine, Failed, Functions, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;
use trame_testing::agreement::{found, kaitai, loaded};
use trame_testing::files::sample;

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

#[test]
fn descriptions_of_the_gallery_compute_what_they_say_of_real_files() {
    let Some(gallery) = kaitai().map(|kaitai| kaitai.join("formats")) else {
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
        let parsers = loaded(&gallery.join(description), &gallery);
        let data = found(&parsers, &sample(file)).expect("no match");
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
