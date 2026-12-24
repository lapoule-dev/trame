//! What a function is handed for a stream, in the parser of a description:
//! every engine hands the same, on whole files and on damaged ones.

use trame_cli::{Arg, Engine, Found, Functions, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap_or_else(|error| panic!("{error}\n{source}"))],
        imports: vec![Vec::new()],
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// An argument, as the text that a function was handed it.
fn told(arg: &Arg) -> String {
    match arg {
        Arg::Stream { bytes, pos } => format!("{}@{pos}", hex(bytes)),
        Arg::List(items) => {
            let items: Vec<String> = items.iter().map(told).collect();
            format!("[{}]", items.join(","))
        }
        other => format!("{other:?}"),
    }
}

/// What a function was handed, as text: `said` gives it in place of the
/// bytes that it decodes, and the type `said`, which has no byte, is it.
/// The type `rest` is what its stream has after where it stands.
fn functions() -> Functions {
    let all = |args: &[Arg]| args.iter().map(told).collect::<Vec<_>>().join(" ");
    Functions::new()
        .with("said", move |args| {
            let told = all(args).into_bytes();
            Ok(Box::new(move |_: &[u8]| Ok(told.clone())))
        })
        .with_type("said", move |args| {
            let told = Found::text(&all(args));
            Ok(Box::new(move |_: &[u8]| Ok((0, told.clone()))))
        })
        .with_type("rest", |args| match args {
            [Arg::Stream { bytes, pos }] => {
                let rest = bytes.get(*pos as usize..).map(hex);
                let rest = Found::text(&rest.ok_or("it stands past its bytes")?);
                Ok(Box::new(move |_: &[u8]| Ok((0, rest.clone()))))
            }
            _ => Err("it takes a stream".into()),
        })
}

/// The parsers of a description, one for each engine.
fn parsers(source: &str, functions: &Functions) -> [Parser; 3] {
    let library = library(source);
    Engine::ALL.map(|engine| {
        let parser = Parser::new_with(&library, &[], engine, functions);
        parser.unwrap_or_else(|error| panic!("{error}\n{source}"))
    })
}

/// Whether these bytes match, which every engine says, with the same data;
/// and so does the command that checks a file only.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers.each_ref().map(|parser| {
        let found = parser.parse(input).unwrap();
        let checked = parser.check(input).unwrap();
        assert_eq!(checked, found.as_ref().map(|(end, _)| *end), "{input:?}");
        found
    });
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first.map(|(_, data)| data)
}

/// Streams of elements, of bytes that were decoded and of the file.
const STREAMS: &str = "
meta: {id: t, endian: le, encoding: ASCII, ks-opaque-types: true}
seq:
  - {id: count, type: u1}
  - {id: parts, type: part, size: 3, repeat: expr, repeat-expr: count}
  - {id: far, type: part, size: 3, process: xor(1), if: count == 2}
  - {id: said, size: 0, process: 'said(_io, [parts[0]._io, parts.last._io])', type: words}
  - {id: rest, type: 'rest(count == 2 ? far._io : _io)'}
types:
  words: {seq: [{id: words, type: str, size-eos: true}]}
  part:
    seq:
      - {id: len, type: u1}
      - {id: own, type: 'said(_io, _parent._io)'}
";

#[test]
fn every_engine_hands_the_same_streams() {
    let parsers = parsers(STREAMS, &functions());
    let input = b"\x02\x01ab\x02cd\x01ef";
    let whole = format!("{}@", hex(input));
    let part =
        |len: u8, bytes: &str, at: u8| format!(r#"{{"len":{len},"own":"{bytes}@1 {whole}{at}"}}"#);
    let (one, two) = (part(1, "016162", 4), part(2, "026364", 7));
    assert_eq!(
        agreed(&parsers, input).unwrap(),
        format!(
            r#"{{"count":2,"parts":[{one},{two}],"far":{},"said":{{"words":"{whole}10 [016162@1,026364@1]"}},"rest":"6467"}}"#,
            part(0, "006467", 10)
        )
    );
    // One that is not there is no match, and every engine says so.
    let mut there = 0;
    for len in 0..input.len() {
        there += usize::from(agreed(&parsers, &input[..len]).is_some());
        for byte in [0, 1, 2, 3, 0xff] {
            let mut damaged = input.to_vec();
            damaged[len] = byte;
            there += usize::from(agreed(&parsers, &damaged).is_some());
        }
    }
    // Some do, and some do not.
    assert_eq!(there, 48);
}

/// A type that a parser of another description reads takes no stream: one
/// that says it does is no such type, and one that takes something else is
/// not handed one.
#[test]
fn a_type_of_another_description_takes_no_stream() {
    let other = |ty: &str| {
        let params = format!("[{{id: of, type: {ty}}}]");
        library(&format!(
            "{{meta: {{id: other}}, params: {params}, seq: [{{id: a, type: u1}}]}}"
        ))
    };
    let refused = Parser::type_of(&other("io"), Engine::Reference, &Functions::new());
    let refused = refused.err().unwrap().to_string();
    assert!(refused.contains("a stream"), "{refused}");
    let source = "{meta: {id: t, ks-opaque-types: true}, seq: [{id: a, type: other(_io)}]}";
    for engine in Engine::ALL {
        let other = Parser::type_of(&other("u4"), engine, &Functions::new()).unwrap();
        let functions = Functions::new().with_type("other", other);
        let parser = Parser::new_with(&library(source), &[], engine, &functions).unwrap();
        assert_eq!(parser.parse(b"ab").unwrap(), None);
        let why = parser.explain(b"ab").unwrap().unwrap().to_string();
        assert!(why.contains("is not something that it takes"), "{why}");
    }
}
