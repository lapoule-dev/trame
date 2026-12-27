//! What a description that has JSON or YAML as a layer answers beside the
//! data of a file: its relations, its elements one by one, and what writes.
//! Whatever is asked first of a parser, each answer is the same. What is
//! under a syntax is not written yet, and is refused by the field.

use trame_cli::{Edit, Engine, Parser, given};
use trame_core::write::Put;
use trame_testing::engines::{agreed, parser, parsers};

/// The same document in both syntaxes.
const DOCUMENTS: [(&str, &str); 2] = [
    (
        "json",
        r#"{"n": 2, "name": "ab", "rec": "Bwk=", "rows": [1, 2]}"#,
    ),
    ("yaml", "n: 2\nname: ab\nrec: Bwk=\nrows:\n- 1\n- 2\n"),
];

/// What a type says of the tree of one of these, by each way that there is.
const DOC: &str = r#"
  doc:
    instances:
      n: {value: '_io["n"].as<s8>'}
      name: {value: '_io["name"].as<str>'}
      text: {io: '_io["name"]', size-eos: true}
      rec: {io: '_io["rec"]', size-eos: true, type: rec, -layers: [base64]}
      rows: {io: '_io["rows"][_index]', type: row, repeat: expr, repeat-expr: '_io["rows"].size'}
      twice: {value: n * 2}
  row:
    instances:
      x: {value: _io.as<s4>}
  rec:
    seq: [{id: a, type: u1}, {id: b, type: u1}]
"#;

/// A document between numbers that say what it is, by relations that hold and
/// by one that need not.
fn sized(syntax: &str) -> String {
    format!(
        "meta: {{id: t, endian: le}}
seq:
  - {{id: n, type: u1, -relation: {{len: d}}}}
  - {{id: sum, type: u2, -relation: {{checksum: sum, field: d}}}}
  - {{id: d, size: n, type: doc, -layers: [{syntax}]}}
  - {{id: k, type: u1, -relation: {{len: after}}}}
  - {{id: after, size-eos: true}}
instances:
  more: {{value: 'd.n + d.rows[1].x + d.twice'}}
types:{DOC}"
    )
}

/// A file of [`sized`], whose last relation does not hold.
fn document(text: &str) -> Vec<u8> {
    let sum: u16 = text.bytes().map(u16::from).sum();
    let long = text.len() as u8;
    [&[long][..], &sum.to_le_bytes(), text.as_bytes(), b"\x05xyz"].concat()
}

const SIZED: &str =
    r#"{"n":2,"name":"ab","text":"6162","rec":{"a":7,"b":9},"rows":[{"x":1},{"x":2}],"twice":4}"#;

const NOT_YET: &str = "d: a value under a syntax is not written yet";

/// All that is asked of a parser and a file, each with its answer.
type Asked = (&'static str, fn(&Parser, &[u8]) -> String);

const ASKED: [Asked; 9] = [
    ("data", |parser, input| {
        let data = parser.data(input).unwrap().unwrap();
        format!("{} {:?} {:?}", data.json, data.left_out, data.uncomputed)
    }),
    ("relations", |parser, input| {
        let fields = parser.fields(input).unwrap().unwrap();
        format!("{:?}", parser.relations(input, &fields).unwrap())
    }),
    ("unheld", |parser, input| {
        let fields = parser.fields(input).unwrap().unwrap();
        format!("{:?}", parser.unheld(input, &fields).unwrap())
    }),
    ("write", |parser, input| {
        parser.write(input, &[("k", "3")]).unwrap_err().to_string()
    }),
    ("write_fields", |parser, input| {
        let fields = parser.fields(input).unwrap().unwrap();
        let none = parser.write_fields(input, &fields, &[]);
        none.unwrap_err().to_string()
    }),
    ("edit", |parser, input| {
        let edits = [Edit::Remove("d.rows[0]")];
        parser.edit(input, &edits).unwrap_err().to_string()
    }),
    ("make", |parser, input| {
        let fields = parser.fields(input).unwrap().unwrap();
        let values = parser.values(input, &fields).unwrap();
        let values = Put::from(values.contents.root());
        parser.make(&values).unwrap_err().to_string()
    }),
    ("rest", |parser, input| {
        let fields = parser.fields(input).unwrap().unwrap();
        parser.rest(input, &fields).unwrap_err().to_string()
    }),
    ("each", |parser, _| match parser.each(None) {
        Ok(_) => "elements".into(),
        Err(why) => why.to_string(),
    }),
];

#[test]
fn the_order_of_what_is_asked_changes_no_answer() {
    for (syntax, text) in DOCUMENTS {
        let (source, input) = (sized(syntax), document(text));
        for engine in Engine::ALL {
            let alone = ASKED.map(|(_, ask)| ask(&parser(&source, engine), &input));
            let data = format!(
                r#"{{"n":{},"sum":{},"d":{SIZED},"k":5,"after":"78797a","more":8}} [] []"#,
                input[0],
                u16::from_le_bytes([input[1], input[2]])
            );
            let unheld = r#"[Unheld { path: "k", is: Ok("5"), wanted: Ok("3") }]"#;
            let relations = format!("Relations {{ held: 2, unheld: {unheld} }}");
            let told = [&data, &relations, unheld];
            assert_eq!(alone[..3], told, "{syntax} {engine:?}");
            assert_eq!(alone[3..8], [NOT_YET; 5], "{syntax} {engine:?}");
            for (first, (before, _)) in ASKED.iter().enumerate() {
                let parser = parser(&source, engine);
                // Twice: what each finds out of the description is kept.
                for turn in (first..ASKED.len()).chain(0..ASKED.len()) {
                    let (name, ask) = ASKED[turn];
                    let answer = ask(&parser, &input);
                    assert_eq!(answer, alone[turn], "{name} after {before}, {engine:?}");
                }
            }
        }
    }
}

/// What each engine says of these edits, which is the same.
#[track_caller]
fn refused(parsers: &[Parser; 3], input: &[u8], edits: &[Edit<'_>]) -> String {
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.edit(input, edits).unwrap_err().to_string());
    for other in others {
        assert_eq!(other, first);
    }
    first
}

/// The same of a file to be made from these values.
#[track_caller]
fn unmade(parsers: &[Parser; 3], values: &str) -> String {
    let values = given::values(values).unwrap().values;
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.make(&values).unwrap_err().to_string());
    for other in others {
        assert_eq!(other, first);
    }
    first
}

#[test]
fn what_is_under_a_syntax_is_not_written_and_is_refused_by_its_field() {
    let new = given::comes("5").unwrap();
    for (syntax, text) in DOCUMENTS {
        let (parsers, input) = (parsers(&sized(syntax)), document(text));
        // Whatever of the file is another, what is of the tree and what is
        // around it, what is there and what is not.
        for path in [
            "k",
            "n",
            "after",
            "d",
            "d.n",
            "d.name",
            "d.text",
            "d.rec.a",
            "d.rows[1]",
            "d.rows[1].x",
            "d.nope",
        ] {
            for edit in [
                Edit::Set(path, "3"),
                Edit::Put(path, &new),
                Edit::Add(path, &new),
                Edit::Remove(path),
            ] {
                assert_eq!(refused(&parsers, &input, &[edit]), NOT_YET, "{edit:?}");
            }
        }
        assert_eq!(refused(&parsers, &input, &[]), NOT_YET);
        // From values: all of them, some, and none.
        for values in [
            format!("{{sum: 1, d: {SIZED}, k: 3, after: xyz}}"),
            r#"{"d": {"n": 2}, "k": 0, "after": ""}"#.into(),
            r#"{"d": {}, "k": 0, "after": ""}"#.into(),
            r#"{"d": "{}", "k": 0, "after": ""}"#.into(),
            r#"{"k": 0, "after": ""}"#.into(),
        ] {
            assert_eq!(unmade(&parsers, &values), NOT_YET, "{values}");
        }
    }
}

#[test]
fn the_field_that_is_refused_is_the_first_that_the_file_has() {
    // The tree itself, in a list and at a position, and a type that speaks of
    // one under other layers.
    for (syntax, text) in [("json", "[1]"), ("yaml", "- 1")] {
        let source = format!(
            "meta: {{id: t, endian: le}}
seq:
  - {{id: count, type: u1}}
  - {{id: head, type: head}}
  - {{id: docs, size: 3, type: any, -layers: [{syntax}], repeat: expr, repeat-expr: count}}
instances:
  last: {{pos: 6, size: 4, type: one, -layers: [base64, {syntax}], if: head.has == 1}}
types:
  any: {{}}
  head: {{seq: [{{id: has, type: u1}}, {{id: fill, size: 4}}]}}
  one: {{instances: {{x: {{value: '_io[0].as<u1>'}}}}}}
"
        );
        let parsers = parsers(&source);
        let not_yet = |field: &str| format!("{field}: a value under a syntax is not written yet");
        let base64 = match syntax {
            "json" => "WzFd",
            _ => "LSAx",
        };
        // In the list: whichever of them is asked for.
        let input = ["\x02\0fill", text, text].concat();
        let data = r#"{"count":2,"head":{"has":0,"fill":"66696c6c"},"docs":[[1],[1]]}"#;
        assert_eq!(agreed(&parsers, input.as_bytes()).as_deref(), Some(data));
        for path in ["docs[0]", "docs[1][0]", "head.fill"] {
            let edits = [Edit::Set(path, "9")];
            assert_eq!(
                refused(&parsers, input.as_bytes(), &edits),
                not_yet("docs[0]")
            );
        }
        // At the position alone.
        let input = ["\0\x01fill", base64].concat();
        let data = r#"{"count":0,"head":{"has":1,"fill":"66696c6c"},"docs":[],"last":{"x":1}}"#;
        assert_eq!(agreed(&parsers, input.as_bytes()).as_deref(), Some(data));
        let edits = [Edit::Set("head.fill", "9999")];
        assert_eq!(refused(&parsers, input.as_bytes(), &edits), not_yet("last"));
        for (values, field) in [
            (
                r#"{head: {has: 0, fill: "00000000"}, docs: [[1], [1]]}"#,
                "docs[0]",
            ),
            (
                r#"{head: {has: 1, fill: "00000000"}, docs: [], last: {x: 1}}"#,
                "last",
            ),
        ] {
            assert_eq!(unmade(&parsers, values), not_yet(field), "{values}");
        }

        // A file that has none of them is written and made.
        let input = b"\0\0fill";
        for parser in &parsers {
            let written = parser.write(input, &[("head.fill", "66696c6d")]);
            assert_eq!(written.unwrap().bytes, b"\0\0film");
            // Not one that would have one then.
            let added = given::comes("[1]").unwrap();
            for (edit, why) in [
                (Edit::Add("docs[]", &added), not_yet("docs[0]")),
                (
                    Edit::Set("head.has", "1"),
                    "with these values the file would be read otherwise, from its end on".into(),
                ),
            ] {
                assert_eq!(parser.edit(input, &[edit]).unwrap_err().to_string(), why);
            }
            let values = given::values(r#"{head: {has: 0, fill: "66696c6c"}, docs: []}"#);
            let made = parser.make(&values.unwrap().values).unwrap();
            assert_eq!(made.bytes, input);
        }
        // By code, which goes by the types of what is read.
        let wrote = parsers[1].wrote();
        assert_eq!((wrote.by_code, wrote.gave_up.len()), (1, 0));
    }
}

/// The elements of a file that comes in pieces of so many bytes, and what it
/// ends with.
fn one_by_one(parser: &Parser, input: &[u8], long: usize) -> (Vec<String>, String) {
    let mut each = parser.each(None).unwrap();
    let mut all = Vec::new();
    for piece in input.chunks(long) {
        let read = each.more(piece);
        all.extend(read.elements.into_iter().map(|one| one.json));
        if let Some(stopped) = read.stopped {
            return (all, stopped.to_string());
        }
    }
    let end = match each.end() {
        Ok(count) => count.to_string(),
        Err(stopped) => stopped.to_string(),
    };
    (all, end)
}

#[test]
fn the_elements_of_a_file_are_read_one_by_one_under_a_syntax() {
    for (syntax, text) in DOCUMENTS {
        let source = format!(
            "meta: {{id: t, endian: le}}
seq:
  - {{id: head, type: u1}}
  - {{id: all, type: one, repeat: eos}}
types:
  one:
    seq:
      - {{id: n, type: u1}}
      - {{id: d, size: n, type: doc, -layers: [{syntax}]}}
    instances:
      more: {{value: d.n + 1}}
{}",
            DOC.trim_start_matches('\n')
        );
        let one = [&[text.len() as u8], text.as_bytes()].concat();
        let input = [b"\0".to_vec(), one.clone(), one].concat();
        let element = format!(r#"{{"n":{},"d":{SIZED},"more":3}}"#, text.len());
        for engine in Engine::ALL {
            let parser = parser(&source, engine);
            let whole = parser.data(&input).unwrap().unwrap().json;
            assert_eq!(
                whole,
                format!(r#"{{"head":0,"all":[{element},{element}]}}"#)
            );
            let both = || (vec![element.clone(); 2], "2".to_string());
            assert_eq!(one_by_one(&parser, &input, 7), both(), "{engine:?}");
            assert_eq!(one_by_one(&parser, &input, input.len()), both());
            // The last one is no text of the syntax once it is cut.
            let (some, why) = one_by_one(&parser, &input[..input.len() - 1], 7);
            assert_eq!(some, [&*element], "{engine:?}");
            assert!(why.starts_with("after 1 elements: "), "{why}");
        }
    }
}

#[test]
fn a_file_that_is_cut_or_spoilt_is_answered_and_never_written() {
    for (syntax, text) in DOCUMENTS {
        let source = sized(syntax);
        let engines = [Engine::Reference, Engine::Compiled].map(|engine| parser(&source, engine));
        let input = document(text);
        let cut = (0..input.len()).map(|end| input[..end].to_vec());
        let spoilt = (0..input.len()).flat_map(|at| {
            [0, b'"', b'x', 0xff].map(|byte| {
                let mut input = input.clone();
                input[at] = byte;
                input
            })
        });
        let mut read = 0;
        for input in cut.chain(spoilt) {
            let answers = engines.each_ref().map(|parser| {
                let fields = parser.fields(&input).unwrap()?;
                let relations = parser.relations(&input, &fields).unwrap();
                let why = parser.write(&input, &[("k", "3")]).unwrap_err();
                assert_eq!(why.to_string(), NOT_YET);
                assert_eq!(relations.held + relations.unheld.len(), 3);
                Some((parser.data(&input).unwrap(), relations))
            });
            let [reference, compiled] = answers;
            assert!(reference == compiled, "{input:02x?}");
            read += usize::from(reference.is_some());
        }
        assert!(read > 50, "{read}");
    }
}
