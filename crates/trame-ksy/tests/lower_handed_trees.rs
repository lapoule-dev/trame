//! What a function is handed for a stream, its bytes and where it stands;
//! for a structure, its data; and for an array of structures, the list of
//! their data. The values are those that Kaitai gives, but for the instances
//! of a structure, which Kaitai reads when they are asked for. The plans are
//! run by the reference engine.

use std::sync::Arc;

use trame_core::contents::Shown;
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
        Arg::Tree(tree) => tree.to_json().replace('"', "'"),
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
        // Nothing, whatever it is handed.
        .with("nothing", |_| Ok(Box::new(|_: &[u8]| Ok(Vec::new()))))
        .with_type("said", move |args| {
            let told = Found::text(&all(args));
            Ok(Box::new(move |_: &[u8]| Ok((0, told.clone()))))
        })
}

/// The data a description finds in these bytes, once nothing is left
/// unread.
fn data(source: &str, input: &[u8]) -> String {
    within(source, input, plan::most_steps(input.len())).unwrap()
}

/// The same with so many steps.
fn within(source: &str, input: &[u8], most: u64) -> Result<String, plan::Error> {
    let lowered = Arc::new(lowered(source));
    assert_eq!(lowered.unread, Vec::<String>::new(), "{source}");
    let library = Arc::new(library(source));
    let shown = Shown::new(library, Arc::clone(&lowered), Vec::new());
    let functions = functions().telling(Arc::new(shown));
    let (found, _, _) = plan::run_with(&lowered.plan, input, most, &functions);
    Ok(match found? {
        Some(parsed) => json(&lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    })
}

/// What the fields `x` that [`saying`] writes were handed, in their order.
fn said(source: &str, input: &[u8]) -> Vec<String> {
    let data = data(source, input);
    let said = data.split(r#""said":""#).skip(1);
    said.map(|said| said.split('"').next().unwrap().into())
        .collect()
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

/// Structures that are read before a function is handed them.
fn structures(rest: &str) -> String {
    described(&format!(
        "{rest}types:
{WORDS}  hdr: {{seq: [{{id: a, type: u1}}, {{id: inr, type: inn}}]}}
  inn: {{seq: [{{id: b, type: u1}}, {{id: c, type: str, size: 1}}]}}
"
    ))
}

#[test]
fn a_structure_is_its_data() {
    let source = structures(&format!(
        "seq:
  - {{id: h, type: hdr}}
  - {}
  - {}
",
        saying("h, h.inr, 3, h.a"),
        saying("h.a == 2 ? h : h2, h2, _root.h").replace("id: x", "id: y"),
    ))
    .replace("\ntypes:", "\ninstances: {h2: {value: h}}\ntypes:");
    let hdr = "{'a':2,'inr':{'b':3,'c':'A'}}";
    assert_eq!(
        said(&source, &[2, 3, b'A', 5, 6]),
        [
            format!("{hdr} {{'b':3,'c':'A'}} Int(3) Int(2)"),
            format!("{hdr} {hdr} {hdr}"),
        ]
    );
}

#[test]
fn a_structure_that_is_still_read_is_what_was_read_before() {
    // Neither the field that the function is for, nor the structures that
    // this field is in.
    let source = described(&format!(
        "seq:
  - {{id: n, type: u1}}
  - {{id: h, type: hdr}}
  - {{id: s, type: sub}}
  - {}
types:
{WORDS}  hdr: {{seq: [{{id: a, type: u1}}]}}
  sub:
    seq:
      - {{id: k, type: u1}}
      - {{id: t, type: low}}
      - {{id: l, type: u1}}
  low:
    seq:
      - {{id: m, type: u1}}
      - {}
",
        saying("_root, s"),
        saying("_parent, _parent._parent, _root, _root.h"),
    ));
    let (hdr, low) = ("'h':{'a':2}", "'m':4,'x':{'said':");
    let first = format!("{{'k':3}} {{'n':1,{hdr}}} {{'n':1,{hdr}}} {{'a':2}}");
    let sub = format!("{{'k':3,'t':{{{low}'{first}'}}}},'l':6}}");
    // A text in a text has its quotes behind a stroke.
    let found = said(&source, &[1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(found[0], first);
    assert_eq!(found[1], format!("{{'n':1,{hdr},'s':{sub}}} {sub}"));
}

#[test]
fn an_array_of_structures_is_the_list_of_their_data() {
    let source = described(&format!(
        "seq:
  - {{id: h, type: hdr}}
  - {{id: pts, type: pt, repeat: expr, repeat-expr: 3}}
  - {}
  - {}
  - {}
types:
{WORDS}  hdr: {{seq: [{{id: a, type: u1}}]}}
  pt: {{seq: [{{id: q, type: u1}}]}}
",
        saying("pts, pts[1], pts.first, pts.last"),
        saying("[h, h], [pts[2]], [pts, pts]").replace("id: x", "id: y"),
        saying("pts[h.a], h.a == 1 ? pts[0] : h").replace("id: x", "id: z"),
    ));
    let all = "[{'q':2},{'q':4},{'q':6}]";
    assert_eq!(
        said(&source, &[1, 2, 4, 6, 7, 8, 9]),
        [
            format!("{all} {{'q':4}} {{'q':2}} {{'q':6}}"),
            format!("[{{'a':1}},{{'a':1}}] [{{'q':6}}] [{all},{all}]"),
            "{'q':4} {'q':2}".into(),
        ]
    );
}

#[test]
fn an_array_that_is_still_read_has_the_elements_before() {
    let source = described(&format!(
        "seq:
  - {{id: pts, type: pt, repeat: eos}}
types:
{WORDS}  pt:
    seq:
      - {{id: q, type: u1}}
      - {}
",
        saying("_parent.pts, _parent, q").replace("size: 1", "size: 0"),
    ));
    let element = |q: u8, said: &str| format!("{{'q':{q},'x':{{'said':'{said}'}}}}");
    let first = "[] {'pts':[]} Int(2)";
    let one = element(2, first);
    let second = format!("[{one}] {{'pts':[{one}]}} Int(3)");
    assert_eq!(said(&source, &[2, 3]), [first.to_string(), second]);
}

#[test]
fn a_structure_has_its_instances_once_it_is_read() {
    let source = described(&format!(
        "seq:
  - {{id: n, type: u1}}
  - {{id: h, type: hdr}}
  - {}
instances:
  up: {{value: n + 1}}
types:
{WORDS}  hdr:
    seq:
      - {{id: a, type: u1, enum: e}}
      - {{id: b, type: b3}}
      - {{id: s, type: 'said(_parent)'}}
      - {}
    instances:
      twice: {{value: b * 2 + _parent.n}}
      first: {{pos: 0, type: u1}}
      gone: {{pos: 9, type: u1}}
enums: {{e: {{2: two}}}}
",
        saying("h, _root").replace("id: x", "id: y"),
        saying("_root.n"),
    ));
    let found = said(&source, &[7, 2, 0x60, 5, 6]);
    assert_eq!(found[0], "Int(7)");
    let two = "{'name':'two','value':2}";
    let hdr =
        format!("{{'a':{two},'b':3,'s':'{{'n':7}}','x':{{'said':'Int(7)'}},'twice':13,'first':7}}");
    assert_eq!(found[1], format!("{hdr} {{'n':7,'h':{hdr}}}"));
}

#[test]
fn a_structure_that_is_not_there_is_no_match() {
    let source = |args: &str| {
        described(&format!(
            "seq:
  - {{id: n, type: u1}}
  - {{id: h, type: hdr, if: n == 2}}
  - {{id: pts, type: hdr, repeat: expr, repeat-expr: 2}}
  - {}
types:
{WORDS}  hdr: {{seq: [{{id: a, type: u1}}]}}
",
            saying(args)
        ))
    };
    let there = |args: &str, n: u8| data(&source(args), &[n, 7, 8, 9, 10]);
    assert!(there("h", 2).contains(r#""said":"{'a':7}""#));
    assert_eq!(there("h", 1), "no match");
    assert_eq!(there("[h]", 1), "no match");
    // Unless a condition does not take it.
    assert!(there("n == 2 ? h : pts[1]", 1).contains(r#""said":"{'a':8}""#));
    // Neither is an element that the array has not.
    assert!(there("pts[n - 1]", 1).contains(r#""said":"{'a':7}""#));
    for index in ["n + 1", "n - 2", "2", "-1"] {
        assert_eq!(there(&format!("pts[{index}]"), 1), "no match", "{index}");
    }
}

#[test]
fn a_parameter_that_is_a_structure_is_handed_on() {
    let source = described(&format!(
        "seq:
  - {{id: h, type: hdr}}
  - {{id: pts, type: hdr, repeat: expr, repeat-expr: 2}}
  - {{id: p, type: 'par(h, pts, h)'}}
types:
{WORDS}  hdr: {{seq: [{{id: a, type: u1}}]}}
  par:
    params: [{{id: one, type: hdr}}, {{id: all, type: 'hdr[]'}}, {{id: any, type: struct}}]
    seq: [{}]
",
        saying("one, all, all[1], any")
    ));
    assert_eq!(
        said(&source, &[1, 2, 3, 4]),
        ["{'a':1} [{'a':2},{'a':3}] {'a':3} {'a':1}"]
    );
}

#[test]
fn a_type_that_is_not_defined_is_handed_a_structure() {
    let source = described(
        "seq:
  - {id: h, type: hdr}
  - {id: a, type: 'said(h, [h])'}
  - {id: s, type: sub}
types:
  hdr: {seq: [{id: a, type: u1}]}
  sub: {seq: [{id: b, type: u1}, {id: c, type: said(_parent)}]}
",
    );
    let first = "{'a':1} [{'a':1}]";
    assert_eq!(
        data(&source, &[1, 2]),
        format!(
            r#"{{"h":{{"a":1}},"a":"{first}","s":{{"b":2,"c":"{{'h':{{'a':1}},'a':'{first}'}}"}}}}"#
        )
    );
}

#[test]
fn a_structure_of_one_type_of_a_choice_is_handed_as_the_one_that_was_read() {
    let source = described(&format!(
        "seq:
  - {{id: n, type: u1}}
  - {{id: one, type: pick(n)}}
  - {{id: all, type: {{switch-on: _index % 2, cases: {{0: hdr, 1: sub}}}}, repeat: expr, repeat-expr: 3}}
  - {{id: far, type: par(one.is)}}
types:
{WORDS}  hdr: {{seq: [{{id: a, type: u1}}]}}
  sub: {{seq: [{{id: b, type: u1}}, {{id: s, type: 'said(_parent)'}}]}}
  pick:
    params: [{{id: n, type: u1}}]
    seq:
      - {{id: is, type: {{switch-on: n, cases: {{1: hdr, 2: sub, 3: hdr}}}}}}
      - {}
  par:
    params: [{{id: of, type: struct}}]
    seq: [{}]
",
        saying("is"),
        saying("of, _parent.all, _root.all[1], _root.one.is"),
    ));
    let read = |n: u8| said(&source, &[n, 5, 6, 7, 8, 9, 10]);
    for n in [1, 3] {
        let found = read(n);
        let one = "{'a':5}";
        assert_eq!(found[0], one, "{n}");
        // The second element was handed all that was read before it.
        let root = format!("'n':{n},'one':{{'is':{one},'x':{{'said':'{one}'}}}}");
        let second = format!("{{'b':8,'s':'{{{root},'all':[{{'a':7}}]}}'}}");
        let all = format!("[{{'a':7}},{second},{{'a':9}}]");
        assert_eq!(found[1], format!("{one} {all} {second} {one}"), "{n}");
    }
    // Nothing of the structure around the first one is read yet, and what it
    // was given is not its data.
    assert_eq!(read(2)[0], "{'b':5,'s':'{}'}");
    // The one of no case is not read.
    assert_eq!(data(&source, &[4, 5, 6, 7, 8, 9]), "no match");
}

/// What a rule recorded is dropped when it read ahead, or again: where its
/// structure was is then nowhere.
#[test]
fn a_structure_that_is_read_later_or_again_is_refused_by_name() {
    let dropped = "expr/a structure that is read later or read again, handed";
    let hands = "expr/a value of what hands a structure to a function, read ahead or again";
    // Of an element that is not the last one read.
    let source = |rest: &str| {
        described(&format!(
            "seq:
  - {{id: pts, type: pt, repeat: expr, repeat-expr: 3}}
  - {rest}
types:
{WORDS}  pt: {{seq: [{{id: q, type: u1}}, {{id: h, type: hdr}}, {}]}}
  hdr: {{seq: [{{id: a, type: u1}}]}}
",
            saying("h")
        ))
    };
    assert_eq!(refused(&source(&saying("pts[1].h"))), [dropped]);
    assert_eq!(refused(&source("{id: x, size: 'pts[1].q'}")), [hands]);
}

#[test]
fn an_instance_that_is_a_structure_is_read_when_it_is_handed() {
    let source = described(&format!(
        "seq:
  - {{id: n, type: u1}}
  - {{id: p, type: par}}
  - {}
instances:
  far: {{pos: 3, type: hdr}}
  all: {{pos: 3, type: hdr, repeat: expr, repeat-expr: 2}}
  gone: {{pos: 5, type: hdr, if: n == 2}}
types:
{WORDS}  hdr: {{seq: [{{id: a, type: u1}}]}}
  par: {{seq: [{}]}}
",
        saying("far, all, all[1]"),
        saying("_parent.far, _root.all"),
    ));
    let all = "[{'a':4},{'a':5}]";
    assert_eq!(
        said(&source, &[1, 2, 3, 4, 5]),
        [
            format!("{{'a':4}} {all}"),
            format!("{{'a':4}} {all} {{'a':5}}")
        ]
    );
    // Neither is there when the second element is past the end.
    assert_eq!(data(&source, &[1, 2, 3, 4]), "no match");
    // One that is not read is handed no more than a field.
    let gone = source.replace("said(far, ", "said(gone, ");
    assert!(data(&gone, &[2, 2, 3, 4, 5, 6]).contains("{'a':6}"));
    assert_eq!(data(&gone, &[1, 2, 3, 4, 5, 6]), "no match");
}

/// Putting data together takes steps: a function that is handed all that was
/// read, for each element, ends the run and not the patience of who waits.
#[test]
fn what_is_handed_over_and_over_ends_the_run() {
    let source = described(&format!(
        "seq:
  - {{id: pts, type: pt, repeat: eos}}
types:
{WORDS}  pt:
    seq:
      - {{id: q, type: u1}}
      - {{id: x, size: 0, process: nothing(_root)}}
"
    ));
    let small = data(&source, &[7; 40]);
    assert_eq!(small.matches("\"q\":7").count(), 40);
    let long = vec![7; 20_000];
    let most = plan::most_steps(long.len());
    let started = std::time::Instant::now();
    let answer = within(&source, &long, most);
    assert_eq!(answer, Err(plan::Error::TooManySteps { most }));
    assert!(started.elapsed().as_secs() < 60);
}

/// What reads a type that is not defined gives data that a function may be
/// handed too, as part of a structure.
#[test]
fn what_a_type_that_is_not_defined_gave_is_part_of_the_data() {
    let source = described(&format!(
        "seq:
  - {{id: h, type: hdr}}
  - {}
types:
{WORDS}  hdr: {{seq: [{{id: o, type: said(1)}}, {{id: a, type: u1}}]}}
",
        saying("h")
    ));
    assert_eq!(said(&source, &[1, 2]), ["{'o':'Int(1)','a':1}"]);
    // By itself, of another structure, in an array, and one of a choice.
    let own = described(&format!(
        "seq:
  - {{id: a, type: said(1)}}
  - {{id: all, type: said(_index), repeat: expr, repeat-expr: 2}}
  - {{id: h, type: hdr}}
  - {{id: one, type: {{switch-on: h.a, cases: {{2: said(2), 3: hdr}}}}}}
  - {{id: gone, type: said(3), if: h.a == 3}}
  - {}
types:
{WORDS}  hdr: {{seq: [{{id: a, type: u1}}, {{id: o, type: 'said(_root.a, a)'}}]}}
",
        saying("a, all, all[1], h.o, one")
    ));
    let o = "' 'Int(1)' Int(2)'".replacen("' '", "''", 1);
    assert_eq!(
        said(&own, &[2, 0]),
        [format!(
            "'Int(1)' ['Int(0)','Int(1)'] 'Int(1)' {o} 'Int(2)'"
        )]
    );
    // One that is not read.
    let none = own.replace("h.o, one", "gone");
    assert!(said(&none, &[3, 7, 7, 7])[0].ends_with(" 'Int(3)'"));
    assert_eq!(data(&none, &[2, 0]), "no match");
}
