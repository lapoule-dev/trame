//! What a function is handed for a stream: its bytes, and where it stands.
//! The values are those that Kaitai gives. The plans are run by the
//! reference engine.

use trame_core::found::Found;
use trame_core::json::json;
use trame_core::lower::{Lowered, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan::{self, Arg, Functions};
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap_or_else(|error| panic!("{error}\n{source}"))],
        imports: vec![Vec::new()],
    }
}

/// A description whose first type is `t`, little-endian.
fn described(rest: &str) -> String {
    format!("meta: {{id: t, endian: le, encoding: ASCII, ks-opaque-types: true}}\n{rest}")
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}\n{source}"))
}

/// The names of what is refused, each once.
fn refused(source: &str) -> Vec<String> {
    let names = |all: &[Unsupported]| -> Vec<String> {
        let mut names: Vec<String> = all.iter().map(|one| one.construct.clone()).collect();
        names.dedup();
        names
    };
    match lower(&library(source)) {
        Ok(lowered) => names(&lowered.why_unread.concat()),
        Err(refused) => names(&refused),
    }
}

/// An argument, as the text that a function was handed it.
fn told(arg: &Arg) -> String {
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|byte| format!("{byte:02x}")).collect() };
    match arg {
        Arg::Bytes(bytes) => hex(bytes),
        Arg::Stream { bytes, pos } => format!("{}@{pos}", hex(bytes)),
        Arg::List(items) => {
            let items: Vec<String> = items.iter().map(told).collect();
            format!("[{}]", items.join(","))
        }
        other => format!("{other:?}"),
    }
}

/// `said` gives what it was handed as text, in place of the bytes that it
/// decodes, and the type `said`, which has no byte, is that text.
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
}

/// The data a description finds in these bytes, once nothing is left
/// unread.
fn data(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new(), "{source}");
    let most = plan::most_steps(input.len());
    let (found, _, _) = plan::run_with(&lowered.plan, input, most, &functions());
    match found.unwrap() {
        Some(parsed) => json(&lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// The bytes that the streams below are of, and their digits.
const INPUT: [u8; 17] = [
    1, 2, 3, 4, 5, 6, 7, 8, 9, 6, 0xb, 0xc, 0xd, 0xe, 0xf, 0x10, 0x11,
];
const ALL: &str = "010203040506070809060b0c0d0e0f1011";

/// `said` in a field `x` of one byte, whose value is text.
fn saying(args: &str) -> String {
    format!("{{id: x, size: 1, process: 'said({args})', type: words}}")
}

const WORDS: &str = "  words: {seq: [{id: said, type: str, size-eos: true}]}\n";

#[test]
fn a_stream_is_its_bytes_and_where_it_stands() {
    // After the bytes that are decoded, and once all of a structure is read
    // for one that has a stream of its own.
    let source = described(&format!(
        "seq:
  - {{id: n, type: u1}}
  - {{id: h, type: hdr, size: 3}}
  - {}
  - {{id: s, type: sub, size: 4}}
  - {{id: g, type: b3}}
  - {{id: c, size: 1, process: said(_io), type: words}}
types:
{WORDS}  hdr: {{seq: [{{id: v, type: u1}}]}}
  sub:
    seq:
      - {{id: k, type: u1}}
      - {}
",
        saying("_io, h._io"),
        saying("_io, _parent._io, _root.h._io, k == 6 ? _io : _parent._io"),
    ));
    let whole = format!("{ALL}@");
    assert_eq!(
        data(&source, &INPUT),
        format!(
            r#"{{"n":1,"h":{{"v":2}},"x":{{"said":"{whole}5 020304@1"}},"s":{{"k":6,"x":{{"said":"06070809@2 {whole}9 020304@1 06070809@2"}}}},"g":0,"c":{{"said":"{whole}11"}}}}"#
        )
    );
}

#[test]
fn a_stream_in_a_byte_stands_after_it() {
    let source = described(&format!(
        "seq:
  - {{id: g, type: b3}}
  - {{id: a, type: said(_io)}}
  - {{id: rest, type: b5}}
  - {}
types:
{WORDS}",
        saying("_io")
    ));
    assert_eq!(
        data(&source, &INPUT[..3]),
        r#"{"g":0,"a":"010203@1","rest":0,"x":{"said":"010203@3"}}"#
    );
}

#[test]
fn an_instance_that_is_a_stream_is_that_stream() {
    let source = described(&format!(
        "seq:
  - {{id: k, type: u1}}
  - {{id: h, type: hdr, size: 2}}
  - {}
instances:
  own: {{value: _io}}
  cho: {{value: 'k == 6 ? _io : own'}}
  her: {{value: h._io}}
types:
{WORDS}  hdr: {{seq: [{{id: v, type: u1}}]}}
",
        saying("own, cho, her")
    ));
    let said = "01020304@4 01020304@4 0203@1";
    assert_eq!(
        data(&source, &INPUT[..4]),
        format!(r#"{{"k":1,"h":{{"v":2}},"x":{{"said":"{said}"}}}}"#)
    );
}

#[test]
fn a_list_of_streams_is_handed_as_one() {
    let source = described(&format!(
        "seq:
  - {{id: h, type: hdr, size: 2}}
  - {{id: a, type: 'said([_io, h._io])'}}
  - {}
types:
{WORDS}  hdr: {{seq: [{{id: v, type: u1}}]}}
",
        saying("[[h._io], [_io, h._io]], _io")
    ));
    let (whole, own) = ("010203", "0102@1");
    assert_eq!(
        data(&source, &INPUT[..3]),
        format!(
            r#"{{"h":{{"v":1}},"a":"[{whole}@2,{own}]","x":{{"said":"[[{own}],[{whole}@3,{own}]] {whole}@3"}}}}"#
        )
    );
}

#[test]
fn a_parameter_that_is_a_stream_is_handed_on() {
    let source = described(&format!(
        "seq:
  - {{id: h, type: hdr, size: 3}}
  - {{id: p, type: par(h._io)}}
types:
{WORDS}  hdr: {{seq: [{{id: v, type: u1}}]}}
  par:
    params: [{{id: one, type: io}}]
    seq: [{}]
",
        saying("one, one.size")
    ));
    assert_eq!(
        data(&source, &INPUT[..4]),
        r#"{"h":{"v":1},"p":{"x":{"said":"010203@1 Int(3)"}}}"#
    );
}

#[test]
fn a_stream_that_is_not_there_is_no_match() {
    let source = |args: &str| {
        described(&format!(
            "seq:
  - {{id: n, type: u1}}
  - {{id: h, type: hdr, size: 1, if: n == 2}}
  - {}
types:
{WORDS}  hdr: {{seq: [{{id: v, type: u1}}]}}
",
            saying(args)
        ))
    };
    let there = |args: &str, n: u8| data(&source(args), &[n, 7, 8]);
    assert!(there("h._io", 2).contains(r#""said":"07@1""#));
    assert_eq!(there("h._io", 1), "no match");
    // Unless a condition does not take it.
    assert!(there("n == 2 ? h._io : _io", 2).contains(r#""said":"07@1""#));
    assert!(there("n == 2 ? h._io : _io", 1).contains(r#""said":"010708@2""#));
}

#[test]
fn a_stream_is_still_no_value() {
    let refused = |rest: &str| refused(&described(rest));
    let value = "expr/a stream as a value";
    // Where a plan needs a number, and of a list that holds something else.
    assert_eq!(refused("seq: [{id: a, size: _io}]"), [value]);
    let mixed = "seq: [{id: a, size: 1, process: 'said([_io, 1])'}]";
    assert_eq!(
        refused(mixed),
        ["process/argument that is of several sorts"]
    );
    // Where it stands is asked, and refused where that is.
    let moving = "expr/place in a stream that is still read, asked from another structure";
    let handed = "seq: [{id: p, type: par(_io)}]
types: {par: {params: [{id: s, type: io}], seq: [{id: x, size: 1, process: said(s)}]}}";
    assert_eq!(refused(handed), [moving]);
}

#[test]
fn a_function_that_is_handed_a_stream_asks_where_it_stands() {
    // What an instance with no position reads moves the stream.
    let beside = "instance/with no position, beside an expression that asks where a stream is";
    let source = |args: &str| {
        described(&format!(
            "seq:
  - {{id: p, type: par}}
instances:
  w: {{type: u1}}
types:
  par: {{seq: [{{id: x, size: 1, process: 'said({args})'}}]}}
"
        ))
    };
    assert_eq!(refused(&source("_parent._io.size")), Vec::<String>::new());
    for args in ["_parent._io.pos", "_parent._io", "[_parent._io]"] {
        assert_eq!(refused(&source(args)), [beside], "{args}");
    }
}
