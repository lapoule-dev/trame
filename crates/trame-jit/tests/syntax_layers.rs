//! A field under a layer that is a syntax, by both engines: the same
//! answer, the same fields at the same places, the same streams and the same
//! steps, whatever the steps that a run is given and whatever is wrong with
//! the text. What a plan asks of the tree is answered by the run, and
//! compiled code asks the same run.

use std::sync::Arc;

use trame_core::contents::Shown;
use trame_core::json::with_computed;
use trame_core::lower::{Lowered, Missing};
use trame_core::model::Library;
use trame_core::plan::{self, Error, Functions, Parsed, most_steps};
use trame_jit::Program;
use trame_testing::lowering::{library, lowered};

/// A description as a plan and as compiled code, with what tells a run
/// what its fields are.
struct Both {
    library: Arc<Library>,
    lowered: Arc<Lowered>,
    shown: Arc<Shown>,
    functions: Functions,
    program: Program,
}

impl Both {
    fn new(source: &str) -> Both {
        let lowered = Arc::new(lowered(source));
        assert_eq!(lowered.unread, [""; 0], "{source}");
        let library = Arc::new(library(source));
        let shown = Arc::new(Shown::new(
            Arc::clone(&library),
            Arc::clone(&lowered),
            Vec::new(),
        ));
        let functions = Functions::new().telling(Arc::clone(&shown) as Arc<dyn plan::Trees>);
        let program = Program::compile(&lowered.plan).unwrap();
        Both {
            library,
            lowered,
            shown,
            program: program.with_functions(functions.clone()),
            functions,
        }
    }

    /// The answer of both engines within so many steps, which must be the
    /// same, and the steps that each took.
    #[track_caller]
    fn within(&self, input: &[u8], most: u64) -> (Result<Option<Parsed>, Error>, u64) {
        let plan = &self.lowered.plan;
        let (answer, _, steps) = plan::run_with(plan, input, most, &self.functions);
        let reference = (answer, steps);
        let (mut spans, mut streams) = (Vec::new(), Vec::new());
        let (end, steps) = (self.program).run_bounded(input, &mut spans, &mut streams, most);
        let parsed = |end| Parsed {
            end,
            spans,
            streams,
        };
        let compiled = (end.map(|end| end.map(parsed)), steps);
        assert!(
            compiled == reference,
            "within {most} steps of {}\ncompiled:  {compiled:?}\nreference: {reference:?}",
            String::from_utf8_lossy(input)
        );
        reference
    }

    /// The same with the steps that a run has when nothing says how many.
    #[track_caller]
    fn agree(&self, input: &[u8]) -> Option<Parsed> {
        let (answer, _) = self.within(input, most_steps(input.len()));
        answer.unwrap_or_else(|error| panic!("{error}"))
    }

    /// The data of what was found, with what the description computes.
    fn data(&self, parsed: &Parsed, input: &[u8]) -> String {
        let described = (&*self.library, self.shown.known().unwrap());
        let written = with_computed(described, &self.lowered, parsed, input).unwrap();
        written.json
    }
}

/// A text of JSON read through each thing that a plan asks of a tree: its
/// root, a node that steps lead to, a count, whether a key is there, the
/// elements of a list, the text of a leaf and its value as a type.
const SOURCE: &str = r#"
meta: {id: t, endian: le}
seq:
  - {id: d, size-eos: true, type: doc, -layers: [SYNTAX]}
types:
  doc:
    instances:
      count: {value: _io.size}
      name: {value: '_io["name"].as<str>'}
      n: {value: '_io["n"].as<s2>'}
      named: {value: '_io[_io["key"].as<str>].as<s2>'}
      f: {value: '_io["f"].as<f8>'}
      ok: {value: '_io["ok"].as<bool>'}
      has: {value: '_io.has("none") and not _io.has("nope")'}
      blob: {io: '_io["blob"]', size-eos: true, type: pair, -layers: [base64]}
      rows: {io: '_io["rows"][_index]', type: row, repeat: expr, repeat-expr: '_io["rows"].size'}
      first: {io: '_io["rows"][0]', type: row}
  row:
    instances:
      id: {value: '_io["id"].as<u1>'}
      tag: {io: '_io["tag"]', size-eos: true, type: str, encoding: UTF-8}
  pair:
    seq:
      - {id: a, type: u1}
      - {id: b, type: u1}
"#;

const JSON: &str = r#"{"name": "a\"b\u00e9", "key": "n", "n": -300, "f": 1.5, "ok": true, "none": null,
 "blob": "Bwk=", "rows": [{"id": 1, "tag": "x"}, {"id": 2, "tag": ""}]}"#;

const YAML: &str = "name: \"a\\\"b\\u00e9\"\nkey: n\nn: -300\nf: 1.5\nok: true\nnone: null\n\
                    blob: Bwk=\nrows:\n- id: 1\n  tag: x\n- id: 2\n  tag: ''\n";

const DATA: &str = concat!(
    r#"{"d":{"count":8,"name":"a\"bé","n":-300,"named":-300,"f":1.5,"ok":true,"has":true,"#,
    r#""blob":{"a":7,"b":9},"rows":[{"id":1,"tag":"x"},{"id":2,"tag":""}],"#,
    r#""first":{"id":1,"tag":"x"}}}"#
);

#[test]
fn both_engines_find_the_same_fields_under_a_syntax() {
    for (syntax, text) in [("json", JSON), ("yaml", YAML)] {
        let both = Both::new(&SOURCE.replace("SYNTAX", syntax));
        let parsed = both.agree(text.as_bytes()).expect("no match");
        assert_eq!(both.data(&parsed, text.as_bytes()), DATA, "{syntax}");
        assert_eq!(both.lowered.left_out(&parsed), [], "{syntax}");
    }
}

#[test]
fn both_engines_say_the_same_of_a_text_that_is_cut_or_spoilt() {
    for (syntax, text) in [("json", JSON), ("yaml", YAML)] {
        let both = Both::new(&SOURCE.replace("SYNTAX", syntax));
        let text = text.as_bytes();
        let (mut matched, mut not) = (0, 0);
        let mut count = |found: Option<Parsed>| match found {
            Some(_) => matched += 1,
            None => not += 1,
        };
        for cut in 0..text.len() {
            count(both.agree(&text[..cut]));
        }
        for at in 0..text.len() {
            for with in [0, b'"', b'}', b'9', b'\n', 0xff] {
                let mut spoilt = text.to_vec();
                spoilt[at] = with;
                count(both.agree(&spoilt));
            }
        }
        // Both happen: a text that is spoilt may still be one.
        assert!(
            matched > 0 && not > text.len() / 2,
            "{syntax}: {matched} {not}"
        );
    }
}

#[test]
fn both_engines_stop_the_same_when_steps_run_out_in_what_is_asked_of_a_tree() {
    let both = Both::new(&SOURCE.replace("SYNTAX", "json"));
    let text = JSON.as_bytes();
    let (whole, taken) = both.within(text, most_steps(text.len()));
    let whole = whole.unwrap().expect("no match");
    // All that the type says is tried once the text is read, with as many
    // steps as the run was given: with fewer than that takes, what is asked
    // of the tree is given up for that, by name, and the run goes on.
    let (mut gave_up, mut too_long) = (0, 0);
    for most in 0..taken {
        match both.within(text, most) {
            (Err(error), steps) => {
                assert_eq!((error, steps), (Error::TooManySteps { most }, most));
                gave_up += 1;
            }
            (Ok(Some(parsed)), _) if parsed == whole => {}
            (Ok(Some(parsed)), _) => {
                let left = both.lowered.left_out(&parsed);
                assert!(!left.is_empty(), "{most}");
                let long = left.iter().filter(|one| one.why == Missing::TooLong);
                assert!(long.count() > 0, "{most}: {left:?}");
                too_long += 1;
            }
            (Ok(None), _) => panic!("no match within {most} steps"),
        }
    }
    assert!(gave_up > 0 && too_long > 0, "{gave_up} {too_long}");
}

#[test]
fn a_key_that_no_step_is_left_to_undo_is_not_said_to_be_another() {
    // All that is asked shares the steps, and takes more of them than the
    // text does.
    let has = |key: usize| format!(r#"h{key}: {{value: '_io.has("{key}")'}}"#);
    let others: Vec<String> = (0..60).map(has).collect();
    let instances = format!(
        r#"{{{}, n: {{value: '_io["n"].as<u1>'}}, has: {{value: '_io.has("n")'}}}}"#,
        others.join(", ")
    );
    let field = "{id: d, size-eos: true, type: doc, -layers: [json]}";
    let both = Both::new(&format!(
        "{{meta: {{id: t}}, seq: [{field}], types: {{doc: {{instances: {instances}}}}}}}"
    ));
    // The keys before the one that is asked for, and that one, have escapes.
    let text = br#"{"\u0061": 1, "\ud800": 2, "b\n": 3, "\u006e": 4}"#;
    let (whole, taken) = both.within(text, most_steps(text.len()));
    let whole = whole.unwrap().expect("no match");
    let data = both.data(&whole, text);
    assert!(
        data.ends_with(r#""h59":false,"n":4,"has":true}}"#),
        "{data}"
    );
    let mut too_long = 0;
    for most in 0..taken {
        let Ok(parsed) = both.within(text, most).0 else {
            continue;
        };
        let parsed = parsed.expect("no match");
        for left in both.lowered.left_out(&parsed) {
            assert_eq!(left.why, Missing::TooLong, "{most}: {left:?}");
            too_long += 1;
        }
        let said = both.data(&parsed, text);
        assert!(!said.contains(r#""has":false"#), "{most}: {said}");
    }
    assert!(too_long > 0);
}

#[test]
fn what_is_asked_of_a_tree_is_paid_in_steps() {
    // The count of a list is found by going over its elements: a step for
    // each sixteen of them, which a run that asks nothing does not take.
    let source = |value: &str| {
        let doc = format!("doc: {{instances: {{n: {{value: {value}}}}}}}");
        let field = "{id: d, size-eos: true, type: doc, -layers: [json]}";
        format!("{{meta: {{id: t}}, seq: [{field}], types: {{{doc}}}}}")
    };
    let (asks, asks_nothing) = (Both::new(&source("_io.size")), Both::new(&source("1")));
    let more = |text: String, elements: usize| {
        let most = most_steps(text.len());
        let (found, with) = asks.within(text.as_bytes(), most);
        assert_eq!(
            asks.data(&found.unwrap().unwrap(), text.as_bytes()),
            format!(r#"{{"d":{{"n":{elements}}}}}"#)
        );
        let (found, without) = asks_nothing.within(text.as_bytes(), most);
        assert!(found.unwrap().is_some());
        with - without
    };
    let list = |elements: usize| {
        let text = format!("[{}0]", "0,".repeat(elements - 1));
        more(text, elements)
    };
    let (few, many) = (list(1600), list(4800));
    assert!(few > 100, "{few}");
    assert_eq!(many - few, 200);
    // That of a map by its keys, each looked at as long as it is: its fields
    // are two for each member, and there is a step for each key and for each
    // sixteen bytes of one.
    let map = |members: usize, wide: usize| {
        let member = |key: usize| format!(r#""{key:0wide$}":0"#);
        let members: Vec<String> = (0..members).map(member).collect();
        more(format!("{{{}}}", members.join(",")), members.len())
    };
    let few = map(800, 5);
    assert_eq!(map(1600, 5) - few, 100 + 800);
    assert_eq!(map(800, 37) - few, 800 * 2);
}
