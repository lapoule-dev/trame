//! JSON and YAML as layers: a field whose bytes are a text of one of these
//! syntaxes is read by the structure that the model holds for it, and its
//! type speaks of the tree that the text writes. Every engine gives the same
//! data, and the same fields at the same places.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use trame_cli::{Engine, LeftOut, Missing, Parser};
use trame_core::model::known;
use trame_core::plan::{Functions, Parsed};
use trame_testing::engines::{agreed, parsers, read};
use trame_testing::tables::table;

/// A description with these keys after its header.
fn described(rest: &str) -> String {
    format!("meta: {{id: t, endian: le}}\n{rest}")
}

/// A description whose one field is a text under these layers, the last of
/// which is a syntax, and is the tree of it.
fn tree(layers: &str) -> String {
    let field = format!("{{id: d, size-eos: true, type: any, -layers: [{layers}]}}");
    described(&format!("seq: [{field}]\ntypes: {{any: {{}}}}\n"))
}

/// A description whose one field is a text under these layers, of whose
/// tree the type `doc` says these instances, one to a line. `more` are the
/// other types.
fn speaking(layers: &str, instances: &[&str], more: &str) -> String {
    let field = format!("{{id: d, size-eos: true, type: doc, -layers: [{layers}]}}");
    let instances: String = instances
        .iter()
        .map(|one| format!("      {one}\n"))
        .collect();
    described(&format!(
        "seq:\n  - {field}\ntypes:\n  doc:\n    instances:\n{instances}{more}"
    ))
}

/// What every engine reads of a text alone, by the structure of its syntax.
fn alone(syntax: &str) -> [Parser; 3] {
    let library = match syntax {
        "json" => known::json(),
        _ => known::yaml(),
    };
    Engine::ALL.map(|engine| Parser::new(&library, engine).unwrap())
}

/// The fields that every engine finds, the same at the same places.
#[track_caller]
fn fields(source: &str, input: &[u8]) -> Option<Parsed> {
    let [first, others @ ..] = parsers(source).map(|parser| parser.fields(input).unwrap());
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert!(*other == first, "{engine:?}\n{source}");
    }
    first
}

/// The instances that every engine leaves out of a file, each with why.
#[track_caller]
fn left_out(source: &str, input: &[u8]) -> Vec<(String, Missing)> {
    let told = |left: Vec<LeftOut>| -> Vec<(String, Missing)> {
        left.into_iter().map(|one| (one.path, one.why)).collect()
    };
    let [first, others @ ..] = parsers(source).map(|parser| {
        let data = parser.data(input).unwrap().expect("no match");
        told(data.left_out)
    });
    for other in others {
        assert_eq!(other, first, "{source}");
    }
    first
}

// The tree.

const JSON_TEXTS: [&str; 8] = [
    r#"{"a": [1, "x\n"], "b": null}"#,
    " [ ] ",
    "-12.5e3",
    r#""caf\u00e9 \ud83d\ude00""#,
    "true",
    "null",
    r#"{"": {"deep": [[[{"er": false}]]]}, "n": 18446744073709551616}"#,
    "[1, 2.0, \"three\", [4], {\"five\": 5}]\n",
];

const YAML_TEXTS: [&str; 5] = [
    "a: 1\nb: text\n",
    "- 1\n- two\n- 3.5\n",
    "list:\n- x: 1\n  y: true\n- x: 2\n  y: null\n",
    "quoted: \"a\\tb\"\nsingle: 'it''s'\n",
    "outer:\n  inner:\n    leaf: -4\n",
];

#[test]
fn the_data_of_the_field_is_that_of_the_text_read_alone() {
    for (syntax, texts) in [("json", &JSON_TEXTS[..]), ("yaml", &YAML_TEXTS)] {
        let (alone, layered) = (alone(syntax), parsers(&tree(syntax)));
        for text in texts {
            let whole = agreed(&alone, text.as_bytes()).unwrap_or_else(|| panic!("{text}"));
            let under = agreed(&layered, text.as_bytes());
            assert_eq!(under, Some(format!(r#"{{"d":{whole}}}"#)), "{text}");
        }
    }
    // It is the tree, and not what happens to be the same on both sides.
    assert_eq!(
        read(&tree("json"), JSON_TEXTS[0].as_bytes()),
        r#"{"d":{"a":[1,"x\n"],"b":null}}"#
    );
    assert_eq!(
        read(&tree("yaml"), YAML_TEXTS[2].as_bytes()),
        r#"{"d":{"list":[{"x":1,"y":true},{"x":2,"y":null}]}}"#
    );
    // What is no text of the syntax is no match, as it is alone.
    for text in ["", "{", r#"{"a": 1,}"#, "[1] [2]", "{'a': 1}", "nul"] {
        assert_eq!(agreed(&alone("json"), text.as_bytes()), None, "{text}");
        assert_eq!(read(&tree("json"), text.as_bytes()), "no match", "{text}");
    }
}

#[test]
fn each_field_under_a_syntax_has_a_tree_of_its_own() {
    // Two of them in a repetition, one more read at a position, and one of
    // the other syntax.
    let source = described(
        "seq:
  - {id: n, type: u1}
  - {id: docs, size: n, type: any, -layers: [json], repeat: expr, repeat-expr: 2}
instances:
  again: {pos: 4, size: n, type: first, -layers: [json]}
  other: {pos: 7, size: 4, type: second, -layers: [yaml]}
types:
  any: {}
  first: {instances: {v: {value: '_io[0].as<s8>'}}}
  second: {instances: {v: {value: '_io[0].as<s8>'}}}
",
    );
    assert_eq!(
        read(&source, b"\x03[1][2]- 5\n"),
        r#"{"n":3,"docs":[[1],[2]],"again":{"v":2},"other":{"v":5}}"#
    );
}

// What a description says of the tree.

const SPOKEN: &str = r#"{"a": {"b": [10, {"c": "deep"}]}, "list": [1, 2, 3],
 "name": "x\ny \u00e9 \ud83d\ude00", "n": -5, "big": 18446744073709551615,
 "f": 2.5, "e": 1e3, "t": true, "no": false, "z": null, "empty": {}, "": 7,
 "k\"q": 8, "twice": 1, "twice": 2}"#;

/// What an expression is worth in a type that speaks of the tree of
/// [`SPOKEN`], by every engine: `nothing` when it has no value there.
fn worth(expr: &str) -> String {
    let source = speaking("json", &[&format!("v: {{value: '{expr}'}}")], "");
    let data = read(&source, SPOKEN.as_bytes());
    match data.strip_prefix(r#"{"d":{"v":"#) {
        Some(rest) => rest.strip_suffix("}}").unwrap().to_string(),
        None if data == r#"{"d":{}}"# => "nothing".into(),
        None => data,
    }
}

#[test]
fn a_description_speaks_of_the_members_and_the_elements_of_a_tree() {
    table(
        r#"
        # A member of a map, an element of a list, to any depth.
        _io["n"].as<s8> => -5
        _io["list"][2].as<s8> => 3
        _io["a"]["b"][0].as<s8> => 10
        _io["a"]["b"][1]["c"].as<str> => "deep"
        # A key that is empty, and one that the text writes with an escape.
        _io[""].as<s8> => 7
        _io["k\"q"].as<s8> => 8
        # Of two members of one key, the first.
        _io["twice"].as<s8> => 1
        # A step that the tree itself gives.
        _io["list"][_io["n"].as<s8> + 6].as<s8> => 2
        _io["list"][0].as<s8> + _io["list"][1].as<s8> * 10 => 21
        # How many members or elements: the member written twice is one.
        _io.size => 14
        _io["list"].size => 3
        _io["empty"].size => 0
        _io["a"]["b"].size => 2
        # Whether a key or an element is there.
        _io.has("z") => true
        _io.has("") => true
        _io.has("nope") => false
        _io["list"].has(2) => true
        _io["list"].has(3) => false
        _io["list"].has(-1) => false
        _io["list"].has("2") => false
        _io["n"].has(0) => false
        _io["a"].has("b") ? 1 : 2 => 1
        "#,
        |cells| worth(cells[0]),
    );
}

/// A description whose type `doc` speaks of the tree of a text by a key that
/// the file has before that text: it is handed it, and names it `by`.
fn keyed(syntax: &str, instances: &[&str]) -> String {
    let instances: String = instances
        .iter()
        .map(|one| format!("      {one}\n"))
        .collect();
    let field = format!("{{id: d, size-eos: true, type: doc(key), -layers: [{syntax}]}}");
    described(&format!(
        "seq:
  - {{id: key, type: strz, encoding: UTF-8}}
  - {{id: n, type: u1}}
  - {field}
types:
  number: {{instances: {{v: {{value: _io.as<s8>}}}}}}
  doc:
    params: [{{id: by, type: str}}]
    instances:
      which: {{value: '_io[\"k\"].as<str>'}}
{instances}"
    ))
}

/// The same tree in each syntax.
const KEYED: [(&str, &str); 2] = [
    (
        "json",
        r#"{"k": "b", "b": 2, "": 3, "caf\u00e9": 4, "in": {"b": [5, 6]}, "1": 8, "s": "b"}"#,
    ),
    (
        "yaml",
        "k: b\nb: 2\n\"\": 3\n\"caf\\u00e9\": 4\nin:\n  b:\n  - 5\n  - 6\n\"1\": 8\ns: b\n",
    ),
];

/// A file of [`keyed`]: the key, a one, and the text.
fn with_key(key: &str, text: &str) -> Vec<u8> {
    format!("{key}\0\x01{text}").into_bytes()
}

#[test]
fn a_key_is_any_text_whoever_gives_it() {
    table(
        r#"
        # A field of the file, however it is named.
        b => _io[by].as<s8> => 2
        b => _io[_root.key].as<s8> => 2
        b => _io[_parent.key].as<s8> => 2
        (empty) => _io[by].as<s8> => 3
        café => _io[by].as<s8> => 4
        1 => _io[by].as<s8> => 8
        # A leaf of the tree itself, there or by an instance.
        b => _io[_io["k"].as<str>].as<s8> => 2
        b => _io[_io[_io["s"].as<str>.length == 1 ? "k" : "in"].as<str>].as<s8> => 2
        b => _io[which].as<s8> => 2
        # Wherever it is on the path, and more than once.
        b => _io["in"][by][1].as<s8> => 6
        in => _io[by][which][0].as<s8> => 5
        in => _io[by][_root.d.which][_root.n].as<s8> => 6
        b => _io["in"][by].size => 2
        s => _io[by].as<str> => "b"
        # A text that is made.
        caf => _io[by + "é"].as<s8> => 4
        c => _io[by + "af" + "é"].as<s8> => 4
        no => _io[_root.n.to_s].as<s8> => 8
        bcd => _io[by.substring(0, 1)].as<s8> => 2
        ni => _io[by.reverse][which][0].as<s8> => 5
        b => _io.has(by + "b") => false
        # One of two.
        b => _io[_root.n == 1 ? by : "k"].as<s8> => 2
        b => _io[_root.n == 2 ? by : "1"].as<s8> => 8
        # What the tree does not have, as by a key that the description writes.
        nope => _io[by].as<s8> => nothing
        nope => _io["in"][by].size => nothing
        B => _io[by].as<s8> => nothing
        b => _io["nope"][by].as<s8> => nothing
        b => _io["in"][by][by].as<s8> => nothing
        # Whether it is there.
        b => _io.has(by) => true
        nope => _io.has(by) => false
        (empty) => _io.has(by) => true
        b => _io["in"].has(_io["k"].as<str>) => true
        k => _io["in"].has(by) => false
        b => _io["in"][by].has(by) => false
        b => _io.has(by) and not _io.has(_io["s"].as<str> == "b" ? "x" : by) => true
        "#,
        |cells| {
            let [key, expr] = [cells[0], cells[1]];
            let key = if key == "(empty)" { "" } else { key };
            let both = KEYED.map(|(syntax, text)| {
                let source = keyed(syntax, &[&format!("v: {{value: '{expr}'}}")]);
                let data = read(&source, &with_key(key, text));
                let of_doc = data.split_once(r#""d":{"which":"b""#);
                match of_doc.and_then(|(_, rest)| rest.strip_suffix("}}")) {
                    Some("") => "nothing".into(),
                    Some(v) => v.strip_prefix(r#","v":"#).unwrap_or(&data).to_string(),
                    None => data,
                }
            });
            assert_eq!(both[0], both[1], "{key} {expr}");
            both[0].clone()
        },
    );
}

#[test]
fn a_key_that_is_not_there_is_no_match_where_what_it_leads_to_is_needed() {
    // What follows the text is as long as what the key leads to.
    let source = described(
        "seq:
  - {id: key, size: 1, type: str, encoding: UTF-8}
  - {id: d, size: 16, type: doc(key), -layers: [json]}
  - {id: after, size: d.v}
types: {doc: {params: [{id: by, type: str}], instances: {v: {value: '_io[by].as<u1>'}}}}
",
    );
    let input = |key: u8| [&[key][..], br#"{"a": 1, "k": 5}x"#].concat();
    assert_eq!(
        read(&source, &input(b'a')),
        r#"{"key":"a","d":{"v":1},"after":"78"}"#
    );
    // A key that the map does not have, and bytes that are no text.
    for key in [b'z', 0xff] {
        assert_eq!(read(&source, &input(key)), "no match", "{key:02x}");
        for parser in parsers(&source) {
            let why = parser.explain(&input(key)).unwrap().unwrap();
            assert_eq!(
                why.lines(),
                ["at byte 17, after d: a check does not hold"],
                "{key:02x}"
            );
        }
    }
    // Where nothing needs it, it is left out by the name of what is asked,
    // and not said to be there or not.
    let source = keyed("json", &["v: {value: '_io.has(by)'}"]);
    let text = [b"\xff\0\x01", KEYED[0].1.as_bytes()].concat();
    assert!(read(&source, &text).ends_with(r#""d":{"which":"b"}}"#));
    let not = (String::from("d/ _io has(by)"), Missing::NoMatch);
    assert_eq!(left_out(&source, &text), [not]);
}

#[test]
fn a_key_of_the_file_reads_all_that_a_key_of_the_description_reads() {
    let instances = |key: &str| {
        [
            format!("text: {{io: '_io[{key}]', size-eos: true}}"),
            format!(
                "all: {{io: '_io[\"in\"][{key}][_index]', type: number, repeat: expr, \
                 repeat-expr: '_io[\"in\"][{key}].size'}}"
            ),
        ]
    };
    let source = |syntax: &str, key: &str| {
        let [text, all] = instances(key);
        keyed(syntax, &[&text, &all])
    };
    for (syntax, text) in KEYED {
        for (key, expected) in [
            ("s", r#""text":"62"}}"#),
            ("b", r#""all":[{"v":5},{"v":6}]}}"#),
            ("nope", r#""d":{"which":"b"}}"#),
        ] {
            let input = with_key(key, text);
            let (by_file, by_text) = (source(syntax, "by"), source(syntax, &format!("\"{key}\"")));
            let data = read(&by_file, &input);
            assert!(data.ends_with(expected), "{data}");
            assert_eq!(data, read(&by_text, &input));
            // What is not there is left out by name, and as many times.
            let left = |source: &str| -> Vec<(String, Missing)> {
                let left = left_out(source, &input);
                left.into_iter()
                    .filter(|(path, _)| !path.contains(' '))
                    .collect()
            };
            assert_eq!(left(&by_file), left(&by_text), "{key}");
            assert_eq!(
                left(&by_file).len(),
                usize::from(key != "s") + usize::from(key != "b")
            );
        }
    }
}

#[test]
fn a_path_is_as_long_as_the_tree_is_deep() {
    // More steps than a function is handed at once: the first are a node
    // that the others start from.
    for depth in [2, 11, 12, 13, 14, 26, 40] {
        let text = format!("{}7{}", "[".repeat(depth), "]".repeat(depth));
        let value = format!("v: {{value: '_io{}.as<s8>'}}", "[0]".repeat(depth));
        let has = format!("h: {{value: '_io{}.has(0)'}}", "[0]".repeat(depth - 1));
        let leaf = format!("t: {{io: '_io{}', type: any}}", "[0]".repeat(depth - 1));
        let source = speaking("json", &[&value, &has, &leaf], "  any: {}\n");
        let data = read(&source, text.as_bytes());
        assert_eq!(data, r#"{"d":{"v":7,"h":true,"t":{}}}"#, "{depth}");
        // One step more leads nowhere: the number is a node, which has no
        // element, and the type that says nothing of it reads it.
        let deeper = format!("{}7{}", "[".repeat(depth - 1), "]".repeat(depth - 1));
        let data = read(&source, deeper.as_bytes());
        assert_eq!(data, r#"{"d":{"h":false,"t":{}}}"#, "{depth}");
        // And two more lead to no node at all.
        let deeper = format!("{}7{}", "[".repeat(depth - 2), "]".repeat(depth - 2));
        assert_eq!(read(&source, deeper.as_bytes()), r#"{"d":{}}"#, "{depth}");
    }
}

#[test]
fn a_leaf_has_a_value_of_the_type_that_is_asked() {
    table(
        r#"
        # A text, what stands for something else undone.
        _io["name"].as<str> => "x\ny é 😀"
        _io["name"].as<str>.length => 7
        # A whole number, when the type holds it.
        _io["n"].as<s1> => -5
        _io["n"].as<s2> => -5
        _io["n"].as<s4> => -5
        _io["n"].as<u1> => nothing
        _io["list"][2].as<u1> => 3
        _io["list"][2].as<u2> => 3
        _io["list"][2].as<u4> => 3
        _io["big"].as<u8> => 18446744073709551615
        _io["big"].as<s8> => nothing
        _io["f"].as<s4> => nothing
        _io["e"].as<s4> => nothing
        # A float, which a whole number is too.
        _io["f"].as<f8> => 2.5
        _io["f"].as<f4> => 2.5
        _io["e"].as<f8> => 1000
        _io["n"].as<f8> => -5
        _io["n"].as<f8> / 2 => -2.5
        # A truth value.
        _io["t"].as<bool> => true
        _io["no"].as<bool> => false
        _io["t"].as<bool> ? 3 : 4 => 3
        # Nothing: no value of any type, and the key is there.
        _io["z"].as<str> => nothing
        _io["z"].as<s8> => nothing
        _io["z"].as<bool> => nothing
        # A leaf is of one sort, and a map or a list has no value.
        _io["n"].as<str> => nothing
        _io["n"].as<bool> => nothing
        _io["name"].as<s8> => nothing
        _io["t"].as<u1> => nothing
        _io["list"].as<str> => nothing
        _io["a"].as<s8> => nothing
        _io["name"].size => nothing
        # What is not there, or is asked of the wrong sort.
        _io["nope"].as<s8> => nothing
        _io["list"][3].as<s8> => nothing
        _io["list"]["0"].as<s8> => nothing
        _io["a"][0].as<s8> => nothing
        _io["nope"]["deeper"].size => nothing
        "#,
        |cells| worth(cells[0]),
    );
}

/// What reads the first element of a list as a type, by the syntax and the
/// type.
type Numbers = RefCell<BTreeMap<(String, String), [Parser; 3]>>;

/// What the first element of a list is worth as this type, in that syntax or
/// the same in `both`: `nothing` when it has no value as one.
fn number(known: &Numbers, syntax: &str, written: &str, ty: &str) -> String {
    let value = |syntax: &str| {
        let mut known = known.borrow_mut();
        let parsers = known.entry((syntax.into(), ty.into())).or_insert_with(|| {
            let value = format!("v: {{value: '_io[0].as<{ty}>'}}");
            let last = "last: {value: '_io[1].as<u1>'}";
            parsers(&speaking(syntax, &[&value, last], ""))
        });
        let text = match syntax {
            "json" => format!("[{written}, 1]"),
            _ => format!("- {written}\n- 1\n"),
        };
        let data = agreed(parsers, text.as_bytes()).expect("no match");
        match data.strip_prefix(r#"{"d":{"v":"#) {
            Some(v) => v.strip_suffix(r#","last":1}}"#).unwrap_or(&data).into(),
            None if data == r#"{"d":{"last":1}}"# => "nothing".into(),
            None => data,
        }
    };
    if syntax != "both" {
        return value(syntax);
    }
    let (json, yaml) = (value("json"), value("yaml"));
    assert_eq!(json, yaml, "{written} as {ty}");
    json
}

/// The documents of the syntaxes say it by how a number is written: JSON has
/// an integer, and may add a fraction and an exponent (RFC 8259, section 6);
/// YAML has integers and floats, one that has a point or an exponent being a
/// float (1.2.2, sections 10.2.2 and 10.3.2).
#[test]
fn a_whole_number_is_one_that_is_written_with_no_point_and_no_exponent() {
    let known = Numbers::default();
    table(
        "
        # A sign and digits, whichever sign zero has.
        both => 0 => s8 => 0
        both => -0 => s8 => 0
        both => -0 => s1 => 0
        both => -0 => u1 => 0
        both => -0 => u8 => 0
        both => -7 => s8 => -7
        yaml => +7 => u1 => 7
        yaml => +0 => u1 => 0
        yaml => -00 => u1 => 0
        yaml => 007 => u1 => 7
        yaml => 0x1F => u1 => 31
        yaml => 0o17 => u1 => 15
        # A point or an exponent, whatever the number is.
        both => 1.0 => s8 => nothing
        both => 0.0 => s8 => nothing
        both => -0.0 => s8 => nothing
        both => 1e3 => s8 => nothing
        both => 1E3 => u8 => nothing
        both => 10e-1 => u8 => nothing
        both => 0e0 => u8 => nothing
        both => -0e0 => u8 => nothing
        yaml => 7. => s8 => nothing
        yaml => .inf => s8 => nothing
        yaml => .nan => s8 => nothing
        # The same, asked as floats.
        both => -0 => f8 => -0
        both => -0 => f4 => -0
        both => 1.0 => f8 => 1
        both => 1e3 => f4 => 1000
        ",
        |cells| number(&known, cells[0], cells[1], cells[2]),
    );
}

#[test]
fn a_number_that_the_type_does_not_hold_is_left_out() {
    let known = Numbers::default();
    table(
        r#"
        # The least and the most of each whole type, and one past them.
        both => -128 => s1 => -128
        both => -129 => s1 => nothing
        both => 127 => s1 => 127
        both => 128 => s1 => nothing
        both => 255 => u1 => 255
        both => 256 => u1 => nothing
        both => -1 => u1 => nothing
        both => -32768 => s2 => -32768
        both => -32769 => s2 => nothing
        both => 32767 => s2 => 32767
        both => 32768 => s2 => nothing
        both => 65535 => u2 => 65535
        both => 65536 => u2 => nothing
        both => -2147483648 => s4 => -2147483648
        both => -2147483649 => s4 => nothing
        both => 2147483647 => s4 => 2147483647
        both => 2147483648 => s4 => nothing
        both => 4294967295 => u4 => 4294967295
        both => 4294967296 => u4 => nothing
        both => -9223372036854775808 => s8 => -9223372036854775808
        both => -9223372036854775809 => s8 => nothing
        both => 9223372036854775807 => s8 => 9223372036854775807
        both => 9223372036854775808 => s8 => nothing
        both => 18446744073709551615 => u8 => 18446744073709551615
        both => 18446744073709551616 => u8 => nothing
        # The most that a float of four bytes has, what is rounded to it, and what is not.
        both => 3.4028234e38 => f4 => 340282350000000000000000000000000000000
        both => 3.40282356e38 => f4 => 340282350000000000000000000000000000000
        both => 3.4028236e38 => f4 => nothing
        both => -3.4028236e38 => f4 => nothing
        both => 1e39 => f4 => nothing
        both => 1e39 => f8 => 1000000000000000000000000000000000000000
        both => 1e999 => f8 => nothing
        both => 1e999 => f4 => nothing
        # An infinite one that is written so.
        yaml => .inf => f4 => "Infinity"
        yaml => -.inf => f4 => "-Infinity"
        yaml => .inf => f8 => "Infinity"
        yaml => .nan => f4 => "NaN"
        # One too small to tell from zero is the nearest there is.
        both => 1e-60 => f4 => 0
        both => 1e-9 => f8 => 0.000000001
        "#,
        |cells| number(&known, cells[0], cells[1], cells[2]),
    );
}

#[test]
fn a_key_that_has_no_value_hides_none_of_the_others() {
    // Half of a character that takes two is no text.
    for (syntax, text) in [
        (
            "json",
            r#"{"\ud800": 1, "name": "x", "\ud800 and": 2, "n": 3}"#,
        ),
        (
            "yaml",
            "\"\\ud800\": 1\nname: x\n\"\\ud800 and\": 2\nn: 3\n",
        ),
    ] {
        let instances = [
            r#"name: {value: '_io["name"].as<str>'}"#,
            r#"n: {value: '_io["n"].as<u1>'}"#,
            r#"size: {value: _io.size}"#,
            r#"has: {value: '_io.has("n")'}"#,
            r#"not: {value: '_io.has("nope")'}"#,
        ];
        let source = speaking(syntax, &instances, "");
        assert_eq!(
            read(&source, text.as_bytes()),
            r#"{"d":{"name":"x","n":3,"size":4,"has":true,"not":false}}"#,
            "{syntax}"
        );
        assert_eq!(left_out(&source, text.as_bytes()), [], "{syntax}");
    }
}

/// What is added for a thing that is asked is named by it, and what the
/// lowering adds elsewhere has `is` in its name: whatever a key is, neither is
/// taken for the other, and two keys have two names.
#[test]
fn a_key_is_named_whatever_words_it_has() {
    for (syntax, text) in [("json", "{KEYS}"), ("yaml", "KEYS\n")] {
        for (key, other) in [
            ("a is b", "a is_ b"),
            ("a is is b", "a is_ is_ b"),
            (" is ", ".is."),
            ("is is is", "is.is.is"),
            ("a.is.is.is.b", "a is is is b"),
            ("whether there is a", "whether this was read"),
        ] {
            let instances = [
                format!(r#"one: {{value: '_io["{key}"].as<u1>'}}"#),
                format!(r#"two: {{value: '_io["{other}"].as<u1>'}}"#),
                format!(r#"has: {{value: '_io.has("{key}") and _io.has("{other}")'}}"#),
                r#"sum: {value: one + two}"#.into(),
            ];
            let source = speaking(syntax, &instances.each_ref().map(|one| one.as_str()), "");
            let separator = if syntax == "json" { ", " } else { "\n" };
            let keys = format!(r#""{key}": 1{separator}"{other}": 2"#);
            let data = read(&source, text.replace("KEYS", &keys).as_bytes());
            let expected = r#"{"d":{"one":1,"two":2,"has":true,"sum":3}}"#;
            assert_eq!(data, expected, "{syntax}: {key} {other}");
            // What is left out is told by a name that is of none of those.
            let empty = if syntax == "json" { "{}" } else { "z: 1\n" };
            for (path, _) in left_out(&source, empty.as_bytes()) {
                assert!(
                    path.starts_with("d/ _io[") && !path.contains(" is "),
                    "{path}"
                );
            }
        }
    }
}

/// What is counted of a map is what may be asked of it: the keys that lead to
/// a member. The first of those written for one key is that member, and no
/// path leads to the others.
#[test]
fn a_map_has_as_many_members_as_it_has_keys() {
    let instances = [
        "size: {value: _io.size}",
        r#"a: {value: '_io["a"].as<s8>'}"#,
        r#"b: {value: '_io["b"].as<s8>'}"#,
    ];
    let [json, yaml] = ["json", "yaml"].map(|syntax| parsers(&speaking(syntax, &instances, "")));
    table(
        r#"
        {} => {"size":0}
        {"a": 1, "b": 2} => {"size":2,"a":1,"b":2}
        # Written twice, one after the other or not, and more.
        {"a": 1, "a": 2} => {"size":1,"a":1}
        {"a": 1, "b": 2, "a": 3} => {"size":2,"a":1,"b":2}
        {"b": 1, "a": 2, "a": 3, "b": 4, "a": 5} => {"size":2,"a":2,"b":1}
        # The same key, however it is written.
        {"\u0061": 1, "a": 2, "\u0062": 3} => {"size":2,"a":1,"b":3}
        # The sort of what they lead to is all the same.
        {"a": 1, "a": null, "a": {"a": 1}} => {"size":1,"a":1}
        # Keys that have no value are not that of another, and are one when written the same.
        {"\ud800": 1, "a": 2, "\ud801": 3, "\\ud800": 4} => {"size":4,"a":2}
        {"\ud800": 1, "a": 2, "\ud800": 3} => {"size":2,"a":2}
        "#,
        |cells| {
            let of = |parsers: &[Parser; 3], text: &str| {
                let data = agreed(parsers, text.as_bytes()).expect("no match");
                let d = data
                    .strip_prefix(r#"{"d":"#)
                    .and_then(|d| d.strip_suffix('}'));
                d.unwrap_or(&data).to_string()
            };
            let of_json = of(&json, cells[0]);
            // The same map, one member to a line.
            let members = cells[0].trim_matches(['{', '}']);
            if !members.is_empty() && !members.contains('{') {
                let lines = members.replace(", ", "\n") + "\n";
                assert_eq!(of(&yaml, &lines), of_json, "{lines}");
            }
            of_json
        },
    );
}

#[test]
fn what_a_tree_does_not_have_is_left_out_by_name() {
    let instances = [
        r#"n: {value: '_io["n"].as<u1>'}"#,
        r#"m: {value: '_io["m"].as<u1> + 1'}"#,
        r#"text: {io: '_io["s"]', size-eos: true}"#,
        r#"guarded: {io: '_io["s"]', size-eos: true, if: '_io.has("s")'}"#,
    ];
    let source = speaking("json", &instances, "");
    let input = br#"{"n": 4}"#;
    assert_eq!(read(&source, input), r#"{"d":{"n":4}}"#);
    // The instance that reads what is not there, and what was asked there,
    // as the description writes it. One whose condition says that it is
    // not there is not tried.
    let not = |path: &str| (path.to_string(), Missing::NoMatch);
    assert_eq!(
        left_out(&source, input),
        [not("d/text"), not(r#"d/ _io["m"] as<u1>"#)]
    );
    // And the value that is made of one says so.
    for parser in parsers(&source) {
        let data = parser.data(input).unwrap().unwrap();
        let said: Vec<String> = data.uncomputed.iter().map(ToString::to_string).collect();
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].starts_with("d/m (t::doc/m): "), "{said:?}");
        assert!(said[0].contains(r#"_io["m"] as<u1>"#), "{said:?}");
    }
    // With all of it there, nothing is left out.
    let whole = br#"{"n": 4, "m": 1, "s": "ab"}"#;
    assert_eq!(
        read(&source, whole),
        r#"{"d":{"n":4,"m":2,"text":"6162","guarded":"6162"}}"#
    );
    assert_eq!(left_out(&source, whole), []);
}

#[test]
fn what_a_field_needs_of_a_tree_is_no_match_when_it_is_not_there() {
    let field = "{id: d, size: 10, type: doc, -layers: [json]}";
    let source = described(&format!(
        "seq:\n  - {field}\n  - {{id: after, size: d.n}}\ntypes:\n  doc:\n    instances:\n      \
         n: {{value: '_io[\"n\"].as<u1>'}}\n"
    ));
    table(
        r#"
        {"n": 2} => {"d":{"n":2},"after":"6162"}
        {"n": 0} => {"d":{"n":0},"after":""}
        # More than is left, no key, another sort, nothing, more than the type holds.
        {"n": 3} => no match
        {"m": 2} => no match
        {"n": "2"} => no match
        {"n": [2]} => no match
        {"n":null} => no match
        {"n": 256} => no match
        {"n": 2.5} => no match
        # No map, and no text of the syntax.
        [2] => no match
        {"n": 2 => no match
        "#,
        |cells| read(&source, format!("{:<10}ab", cells[0]).as_bytes()),
    );
}

// A leaf as a stream.

#[test]
fn an_instance_reads_from_a_leaf_that_is_a_text() {
    let instances = [
        // Its bytes, a string, a number and a type, in the text itself.
        r#"bytes: {io: '_io["s"]', size-eos: true}"#,
        r#"text: {io: '_io["s"]', size-eos: true, type: str, encoding: UTF-8}"#,
        r#"number: {io: '_io["s"]', type: u2}"#,
        r#"pair: {io: '_io["s"]', type: pair}"#,
        // In what its layers make of the text.
        r#"hex: {io: '_io["hex"]', size-eos: true, -layers: [hex]}"#,
        r#"record: {io: '_io["record"]', size-eos: true, type: pair, -layers: [base64]}"#,
        // A step further down, and a leaf of a list.
        r#"deep: {io: '_io["in"][1]["s"]', size-eos: true, type: str, encoding: UTF-8}"#,
    ];
    let more = "  pair:\n    seq:\n      - {id: a, type: u1}\n      - {id: b, type: u1}\n";
    let source = speaking("json", &instances, more);
    let input = br#"{"s": "A\u0042\n", "hex": "00ff", "record": "Bwk=", "in": [0, {"s": "\""}]}"#;
    assert_eq!(
        read(&source, input),
        r#"{"d":{"bytes":"41420a","text":"AB\n","number":16961,"pair":{"a":65,"b":66},"#
            .to_string()
            + r#""hex":"00ff","record":{"a":7,"b":9},"deep":"\""}}"#
    );
    assert_eq!(left_out(&source, input), []);
    // A leaf that is no text is no stream, and a text that the layers or
    // the type do not read is not there.
    for (input, gone) in [
        (
            &br#"{"s": 5, "hex": "00ff", "record": "Bwk=", "in": [0, {"s": ""}]}"#[..],
            4,
        ),
        (
            br#"{"s": "AB", "hex": "0g", "record": "Bwk=", "in": [0, {"s": ""}]}"#,
            1,
        ),
        (
            br#"{"s": "AB", "hex": "", "record": "Bw==", "in": [0, {"s": ""}]}"#,
            1,
        ),
        (
            br#"{"s": "A", "hex": "", "record": "Bwk=", "in": [0, {"s": ""}]}"#,
            2,
        ),
        (
            br#"{"s": "AB", "hex": "", "record": "Bwk=", "in": {"s": ""}}"#,
            1,
        ),
    ] {
        let left = left_out(&source, input);
        let said = String::from_utf8_lossy(input);
        assert_eq!(left.len(), gone, "{said}: {left:?}");
        assert!(left.iter().all(|(_, why)| *why == Missing::NoMatch));
    }
}

/// The stream of these bytes among those of a run.
fn stream<'a>(parsed: &'a Parsed, bytes: &[u8]) -> &'a trame_core::plan::Stream {
    let found = parsed.streams.iter().find(|one| one.bytes == bytes);
    found.unwrap_or_else(|| panic!("no stream of {bytes:02x?}"))
}

#[test]
fn what_is_read_from_a_leaf_is_told_where_its_text_stands() {
    let record = r#"record: {io: '_io["payload"]', size-eos: true, type: pair, -layers: [base64]}"#;
    let text = r#"text: {io: '_io["s"]', size-eos: true}"#;
    let more = "  pair:\n    seq:\n      - {id: a, type: u1}\n      - {id: b, type: u1}\n";
    let source = speaking("json", &[record, text], more);
    //             0         1         2         3
    //             0123456789012345678901234567890123
    let input = br#"{"payload": "Bwk=", "s": "a\n\u0041"}"#;
    assert_eq!(
        read(&source, input),
        r#"{"d":{"record":{"a":7,"b":9},"text":"610a41"}}"#
    );
    let parsed = fields(&source, input).unwrap();
    // The text of the leaf is in the file, between its quotes; what it was
    // decoded to says where that text is, among the streams of the run.
    let leaf = stream(&parsed, b"Bwk=");
    assert_eq!(leaf.read, 13..17);
    assert_eq!(&input[13..17], b"Bwk=");
    let decoded = stream(&parsed, &[7, 9]);
    assert_eq!(decoded.read, leaf.start..leaf.start + 4);
    // What stands for something else is undone in the stream, and the
    // place is that of the text as it is written.
    let undone = stream(&parsed, b"a\nA");
    assert_eq!(undone.read, 26..35);
    assert_eq!(&input[26..35], br"a\n\u0041");
    // Under layers of bytes, the text stands in what they decode to.
    let source = speaking("hex, json", &[text], "");
    let hex: String = input.iter().map(|byte| format!("{byte:02x}")).collect();
    let parsed = fields(&source, hex.as_bytes()).unwrap();
    let whole = stream(&parsed, input);
    assert_eq!(whole.read, 0..hex.len() as u64);
    let undone = stream(&parsed, b"a\nA");
    assert_eq!(undone.read, whole.start + 26..whole.start + 35);
}

#[test]
fn a_list_is_walked_element_by_element() {
    let instances = [
        // Each element a stream.
        r#"names: {io: '_io["names"][_index]', size-eos: true, type: str, encoding: UTF-8, repeat: expr, repeat-expr: '_io["names"].size'}"#,
        // From the last to the first.
        r#"back: {io: '_io["names"][_io["names"].size - 1 - _index]', size-eos: true, repeat: expr, repeat-expr: '_io["names"].size'}"#,
        // Each element a type that speaks of it, which walks a list of its own.
        r#"rows: {io: '_io["rows"][_index]', type: row, repeat: expr, repeat-expr: '_io["rows"].size'}"#,
        // One element, and the tree itself.
        r#"second: {io: '_io["rows"][1]', type: row}"#,
        "all: {io: _io, type: count}",
        // A list with no element.
        r#"none: {io: '_io["none"][_index]', size-eos: true, repeat: expr, repeat-expr: '_io["none"].size'}"#,
    ];
    let more = r#"  row:
    instances:
      id: {value: '_io["id"].as<s4>'}
      tags: {io: '_io["tags"][_index]', type: tag, repeat: expr, repeat-expr: '_io["tags"].size'}
  tag:
    instances:
      text: {io: _io, size-eos: true, type: str, encoding: UTF-8}
      long: {value: '_io.as<str>.length'}
  count:
    instances:
      members: {value: _io.size}
"#;
    let source = speaking("json", &instances, more);
    let input = br#"{"names": ["ab", "", "c"], "none": [],
        "rows": [{"id": 1, "tags": ["x", "yz"]}, {"id": -2, "tags": []}]}"#;
    assert_eq!(
        read(&source, input),
        r#"{"d":{"names":["ab","","c"],"back":["63","","6162"],"#.to_string()
            + r#""rows":[{"id":1,"tags":[{"text":"x","long":1},{"text":"yz","long":2}]},"#
            + r#"{"id":-2,"tags":[]}],"second":{"id":-2,"tags":[]},"all":{"members":3},"#
            + r#""none":[]}}"#
    );
    assert_eq!(left_out(&source, input), []);
    // More elements asked than there are: the instance is not there.
    let over =
        r#"names: {io: '_io["names"][_index]', size-eos: true, repeat: expr, repeat-expr: 4}"#;
    let source = speaking("json", &[over], "");
    assert_eq!(read(&source, input), r#"{"d":{}}"#);
    let left = left_out(&source, input);
    assert_eq!(left, [("d/names".to_string(), Missing::NoMatch)]);
    // And a map is no list.
    let map = r#"names: {io: '_io[_index]', size-eos: true, repeat: expr, repeat-expr: 1}"#;
    let source = speaking("json", &[map], "");
    assert_eq!(read(&source, input), r#"{"d":{}}"#);
}

// With layers of bytes, in any order and to any depth.

/// `{"a":123}` as gzip writes it, then as base64 does: made with Python
/// 3.13, `base64.b64encode(gzip.compress(b'{"a":123}', mtime=0))`.
const PACKED: &str = "H4sIAAAAAAAC/6tWSlSyMjQyrgUATak/FgkAAAA=";

#[test]
fn a_syntax_is_read_under_layers_of_bytes_and_layers_under_its_leaves() {
    // JSON inside gzip inside base64.
    let value = r#"a: {value: '_io["a"].as<s8>'}"#;
    let source = speaking("base64, gzip, json", &[value], "");
    assert_eq!(read(&source, PACKED.as_bytes()), r#"{"d":{"a":123}}"#);
    assert_eq!(
        read(&tree("base64, gzip, json"), PACKED.as_bytes()),
        r#"{"d":{"a":123}}"#
    );
    // Base64 in a YAML scalar that holds gzip that holds JSON, and JSON in
    // a YAML scalar as it is.
    let instances = [
        r#"packed: {io: '_io["packed"]', size-eos: true, type: inner, -layers: [base64, gzip, json]}"#,
        r#"plain: {io: '_io["plain"]', size-eos: true, type: inner, -layers: [json]}"#,
        r#"tree: {io: '_io["plain"]', size-eos: true, type: any, -layers: [json]}"#,
    ];
    let more = "  inner:\n    instances:\n      a: {value: '_io[\"a\"].as<s8>'}\n  any: {}\n";
    let source = speaking("yaml", &instances, more);
    let input = format!("packed: {PACKED}\nplain: '{{\"a\": 4}}'\n");
    assert_eq!(
        read(&source, input.as_bytes()),
        r#"{"d":{"packed":{"a":123},"plain":{"a":4},"tree":{"a":4}}}"#
    );
    // A type that speaks of its tree is read in a leaf of its own kind: to
    // any depth, each text in a string of the one around it.
    let instances = [
        r#"depth: {value: '_io["d"].as<s8>'}"#,
        r#"inner: {io: '_io["inner"]', size-eos: true, type: doc, -layers: [json]}"#,
    ];
    let source = speaking("json", &instances, "");
    let mut text = String::from(r#"{"d": 5}"#);
    for depth in (0..5).rev() {
        let inside = text.replace('\\', r"\\").replace('"', "\\\"");
        text = format!(r#"{{"d": {depth}, "inner": "{inside}"}}"#);
    }
    let mut wanted = String::from(r#"{"depth":5}"#);
    for depth in (0..5).rev() {
        wanted = format!(r#"{{"depth":{depth},"inner":{wanted}}}"#);
    }
    assert_eq!(
        read(&source, text.as_bytes()),
        format!(r#"{{"d":{wanted}}}"#)
    );
}

// Bounds.

#[test]
fn a_type_reads_itself_in_a_leaf_of_its_tree_as_deep_as_the_file_goes() {
    // A text of JSON in a string of a text of JSON, and so on: each level
    // writes the quotes of the one inside once more, so a file goes as deep
    // as its size allows and no deeper.
    let instances = [
        r#"n: {value: '_io["n"].as<s8>'}"#,
        r#"inner: {io: '_io["x"]', size-eos: true, type: doc, -layers: [json]}"#,
    ];
    let source = speaking("json", &instances, "");
    let quoted = |text: &str| text.replace('\\', r"\\").replace('"', r#"\""#);
    let nested = |depth: usize| {
        (0..depth)
            .rev()
            .fold(String::new(), |inside, level| match inside.is_empty() {
                true => format!(r#"{{"n": {level}}}"#),
                false => format!(r#"{{"n": {level}, "x": "{}"}}"#, quoted(&inside)),
            })
    };
    let data = |depth: usize| {
        let inner = (0..depth)
            .rev()
            .fold(String::new(), |inside, level| match inside.is_empty() {
                true => format!(r#"{{"n":{level}}}"#),
                false => format!(r#"{{"n":{level},"inner":{inside}}}"#),
            });
        format!(r#"{{"d":{inner}}}"#)
    };
    for depth in [1, 2, 3, 8, 16] {
        let text = nested(depth);
        assert!(text.len() >> depth > 0, "{depth}: {}", text.len());
        assert_eq!(read(&source, text.as_bytes()), data(depth), "{depth}");
    }
}

#[test]
fn a_type_that_reads_itself_at_the_same_node_ends() {
    let doc = r#"a: {io: '_io["a"]', type: row}"#;
    let text = br#"{"a": [1, 2]}"#;
    // It is the structure that is being read, as for any instance that would
    // read one again: by itself, by another type, and however often.
    for (row, data) in [
        ("again: {io: _io, type: row}", r#""again":{"path":"d/a"}"#),
        (
            "o: {io: _io, type: other}",
            r#""o":{"back":{"path":"d/a"},"n":2}"#,
        ),
        (
            "again: {io: _io, type: row}, one: {io: _io, type: row}",
            r#""again":{"path":"d/a"},"one":{"path":"d/a"}"#,
        ),
    ] {
        let other = match row.contains("other") {
            true => "  other: {instances: {back: {io: _io, type: row}, n: {value: _io.size}}}\n",
            false => "",
        };
        let more = format!("  row: {{instances: {{{row}, n: {{value: _io.size}}}}}}\n{other}");
        let source = speaking("json", &[doc], &more);
        let expected = format!(r#"{{"d":{{"a":{{{data},"n":2}}}}}}"#);
        assert_eq!(read(&source, text), expected, "{row}");
        assert_eq!(left_out(&source, text), [], "{row}");
    }
    // One that is handed another number each time is another structure each
    // time, and is read as deep as a run goes: the deepest is left out for
    // that, with nothing around it lost.
    let row = "  row:
    params: [{id: k, type: s4}]
    instances: {again: {io: _io, type: row(k + 1)}, n: {value: _io.size}}
";
    let source = speaking("json", &[r#"a: {io: '_io["a"]', type: row(0)}"#], row);
    let data = read(&source, text);
    let deep = data.matches("again").count();
    assert!((100..=1024).contains(&deep), "{deep}");
    assert!(data.ends_with(r#","n":2},"n":2}}}"#), "{deep}");
    let left = left_out(&source, text);
    let expected = format!("d/a{}", "/again".repeat(deep + 1));
    assert_eq!(left, [(expected, Missing::TooDeep)], "{deep}");
}

#[test]
fn a_tree_too_deep_for_a_run_is_an_error() {
    // What nests in a text is read by a type that reads itself: as deep as
    // the operations of a run may nest, and no deeper.
    let deep = |depth: usize| [vec![b'['; depth], vec![b']'; depth]].concat();
    let source = speaking("json", &["n: {value: _io.size}"], "");
    assert_eq!(read(&source, &deep(64)), r#"{"d":{"n":1}}"#);
    let error = "operations nested more than 1024 deep";
    for depth in [1024, 100_000] {
        assert_eq!(read(&source, &deep(depth)), error, "{depth}");
        assert_eq!(read(&tree("json"), &deep(depth)), error, "{depth}");
    }
    let maps = |depth: usize| {
        let mut text: String = (0..depth)
            .map(|level| format!("{}a:\n", " ".repeat(level)))
            .collect();
        text.push_str(&format!("{}a: 1\n", " ".repeat(depth)));
        text
    };
    let source = speaking("yaml", &["n: {value: _io.size}"], "");
    assert_eq!(read(&source, maps(32).as_bytes()), r#"{"d":{"n":1}}"#);
    assert_eq!(read(&source, maps(1024).as_bytes()), error);
}

/// A text of 300 kibibytes under so many layers of gzip, each of which
/// stores what it holds as it is: every layer decodes to as much.
fn under_gzip(layers: usize) -> Vec<u8> {
    let text = format!(r#"{{"a": "{}"}}"#, "x".repeat(300 << 10));
    (0..layers).fold(text.into_bytes(), |bytes, _| stored(&bytes))
}

/// Bytes as a gzip file that stores them as they are.
fn stored(bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    let mut blocks = bytes.chunks(0xffff).peekable();
    while let Some(block) = blocks.next() {
        let len = block.len() as u16;
        out.push(u8::from(blocks.peek().is_none()));
        out.extend(len.to_le_bytes());
        out.extend((!len).to_le_bytes());
        out.extend(block);
    }
    out.extend(crc32(bytes).to_le_bytes());
    out.extend((bytes.len() as u32).to_le_bytes());
    out
}

/// The checksum that gzip ends with.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

#[test]
fn layers_that_decode_more_than_a_run_may_keep_are_an_error() {
    // No bound is on how many layers a field has: it is on what they decode
    // to, all together, and on the steps that decoding takes.
    let value = r#"n: {value: '_io["a"].as<str>.length'}"#;
    let layers = |count: usize| format!("{}, json", vec!["gzip"; count].join(", "));
    let source = speaking(&layers(3), &[value], "");
    assert_eq!(read(&source, &under_gzip(3)), r#"{"d":{"n":307200}}"#);
    // Forty times three hundred kibibytes are more than sixteen times the
    // file and four mebibytes.
    let source = speaking(&layers(40), &[value], "");
    let input = under_gzip(40);
    let most = trame_core::plan::most_decoded(input.len());
    assert!((300 << 10) * 40 > most);
    assert_eq!(
        read(&source, &input),
        format!("more than {most} bytes decoded")
    );
}

/// Six mebibytes of zeros as gzip writes them, as gzip writes that, in
/// base64: 102 bytes that decode to 6144, and those to 6291456. Made with
/// Python 3.13: `gzip.compress(gzip.compress(bytes(6 << 20), 9, mtime=0), 9,
/// mtime=0)`.
const ZEROS: &str = "H4sIAAAAAAAC/+3QsQ1AQBxG8e/+1UVlA2tIFCJaOzDKJUqNAexgBjGGFcQIjlvj8n7V\
                     q1+1eCUW78O5P8L67o8vBAAAAAAAMheuubcUXRyb0xgCAEAGNhvKtpYmfVXIxKwAGAAA";

#[test]
fn a_leaf_that_decodes_to_more_than_a_run_may_keep_is_left_out_by_name() {
    let instances = [
        r#"once: {io: '_io["big"]', size-eos: true, type: u2, -layers: [base64, gzip]}"#,
        r#"twice: {io: '_io["big"]', size-eos: true, -layers: [base64, gzip, gzip]}"#,
    ];
    let source = speaking("json", &instances, "");
    let text = format!(r#"{{"big": "{ZEROS}"}}"#);
    assert!(trame_core::plan::most_decoded(text.len()) < 6 << 20);
    // The first layers are read, and the instance that decodes too much
    // is not in the data: why is told with it.
    assert_eq!(read(&source, text.as_bytes()), r#"{"d":{"once":35615}}"#);
    let left = left_out(&source, text.as_bytes());
    assert_eq!(left, [("d/twice".to_string(), Missing::TooMuch)]);
}

#[test]
fn the_text_of_a_leaf_is_kept_for_each_instance_that_reads_it_within_what_a_run_keeps() {
    // A text of a mebibyte, read by so many instances: each has a stream
    // of it, and a run keeps sixteen times the file and four mebibytes.
    let readers = |count: usize| -> Vec<String> {
        let one = |at| format!("b{at}: {{io: '_io[\"s\"]', size-eos: true}}");
        (0..count).map(one).collect()
    };
    let text = format!(r#"{{"s": "{}"}}"#, "x".repeat(1 << 20));
    let source = |count: usize| {
        let readers = readers(count);
        let readers: Vec<&str> = readers.iter().map(|one| &**one).collect();
        speaking("json", &readers, "")
    };
    assert_eq!(left_out(&source(4), text.as_bytes()), []);
    let left = left_out(&source(24), text.as_bytes());
    assert!(!left.is_empty() && left.len() < 24, "{left:?}");
    assert!(left.iter().all(|(_, why)| *why == Missing::TooMuch));
}

// Texts that are cut or spoilt.

/// A document that another program made: Python 3.13 with its `json`
/// module, `json.dumps(data, indent=2)`. `payload` and each `blob` are a
/// record in base64 (`TR`, a number of two bytes, a count of one byte and
/// as many numbers of four bytes, little-endian), `inner` is a JSON text,
/// and `packed` the same text as gzip writes it, in base64.
const MADE_JSON: &str = r#"{
  "name": "caf\u00e9 \"quoted\"\n\ttab",
  "version": 3,
  "ratio": 0.25,
  "ok": true,
  "none": null,
  "payload": "VFIHAAMBAAAAAAABAP////8=",
  "rows": [
    {
      "id": 1,
      "blob": "VFIBAAA="
    },
    {
      "id": 2,
      "blob": "VFIBAgEJAAAA"
    }
  ],
  "inner": "{\"kind\": \"inner\", \"depth\": 2}",
  "packed": "H4sIAAAAAAAC/6tWys7MS1GyUlDKzMtLLVLSUVBKSS0oyQCKGNUCAHqFlHAdAAAA"
}"#;

/// The same data as PyYAML 6.0.3 writes them:
/// `yaml.safe_dump(data, allow_unicode=True, sort_keys=False)`.
const MADE_YAML: &str = r#"name: "café \"quoted\"\n\ttab"
version: 3
ratio: 0.25
ok: true
none: null
payload: VFIHAAMBAAAAAAABAP////8=
rows:
- id: 1
  blob: VFIBAAA=
- id: 2
  blob: VFIBAgEJAAAA
inner: '{"kind": "inner", "depth": 2}'
packed: H4sIAAAAAAAC/6tWys7MS1GyUlDKzMtLLVLSUVBKSS0oyQCKGNUCAHqFlHAdAAAA
"#;

/// What is said of such a document, under these layers.
fn made(layers: &str) -> String {
    let instances = [
        r#"name: {value: '_io["name"].as<str>'}"#,
        r#"version: {value: '_io["version"].as<u1>'}"#,
        r#"ratio: {value: '_io["ratio"].as<f8>'}"#,
        r#"ok: {value: '_io["ok"].as<bool>'}"#,
        "members: {value: _io.size}",
        r#"has_none: {value: '_io.has("none")'}"#,
        r#"payload: {io: '_io["payload"]', size-eos: true, type: record, -layers: [base64]}"#,
        r#"rows: {io: '_io["rows"][_index]', type: row, repeat: expr, repeat-expr: '_io["rows"].size'}"#,
        r#"inner: {io: '_io["inner"]', size-eos: true, type: inner, -layers: [json]}"#,
        r#"packed: {io: '_io["packed"]', size-eos: true, type: inner, -layers: [base64, gzip, json]}"#,
    ];
    let more = r#"  row:
    instances:
      id: {value: '_io["id"].as<s4>'}
      blob: {io: '_io["blob"]', size-eos: true, type: record, -layers: [base64]}
  inner:
    instances:
      kind: {value: '_io["kind"].as<str>'}
      depth: {value: '_io["depth"].as<s8>'}
  record:
    seq:
      - {id: magic, contents: TR}
      - {id: id, type: u2}
      - {id: count, type: u1}
      - {id: values, type: u4, repeat: expr, repeat-expr: count}
"#;
    speaking(layers, &instances, more)
}

/// What [`made`] reads in either document.
const MADE: &str = concat!(
    r#"{"d":{"name":"café \"quoted\"\n\ttab","version":3,"ratio":0.25,"ok":true,"#,
    r#""members":9,"has_none":true,"#,
    r#""payload":{"magic":"5452","id":7,"count":3,"values":[1,65536,4294967295]},"#,
    r#""rows":[{"id":1,"blob":{"magic":"5452","id":1,"count":0,"values":[]}},"#,
    r#"{"id":2,"blob":{"magic":"5452","id":513,"count":1,"values":[9]}}],"#,
    r#""inner":{"kind":"inner","depth":2},"packed":{"kind":"inner","depth":2}}}"#
);

#[test]
fn documents_that_another_program_made_are_read_down_to_their_records() {
    for (syntax, text) in [("json", MADE_JSON), ("yaml", MADE_YAML)] {
        let source = made(syntax);
        assert_eq!(read(&source, text.as_bytes()), MADE, "{syntax}");
        assert_eq!(left_out(&source, text.as_bytes()), [], "{syntax}");
        // The same fields at the same places, whichever engine.
        let parsed = fields(&source, text.as_bytes()).unwrap();
        assert_eq!(parsed.end, text.len());
        // The tree is the data of the text read alone.
        let whole = agreed(&alone(syntax), text.as_bytes()).unwrap();
        let under = read(&tree(syntax), text.as_bytes());
        assert_eq!(under, format!(r#"{{"d":{whole}}}"#));
        // The same under a layer of bytes.
        let hex: String = text.bytes().map(|byte| format!("{byte:02x}")).collect();
        let source = made(&format!("hex, {syntax}"));
        assert_eq!(read(&source, hex.as_bytes()), MADE, "{syntax}");
    }
}

/// Whether a field that is the tree of a text has the data of the text read
/// alone, is no match as it is, or has no value for the same reason: a
/// text that is worth nothing is told with the path of what holds it.
fn as_alone(under: &Option<String>, alone: &Option<String>) -> bool {
    match (under, alone) {
        (None, None) => true,
        (Some(under), Some(alone)) => {
            *under == format!(r#"{{"d":{alone}}}"#) || *under == format!("d/{alone}")
        }
        _ => false,
    }
}

/// A description that needs what [`made`] reads of a document: the field
/// after it is as long as a number of its last record says, less 9.
fn needing(syntax: &str) -> String {
    let after = "  - {id: after, size: 'd.rows[1].blob.values[0] - 9'}\ntypes:";
    made(syntax).replacen("types:", after, 1)
}

#[test]
fn a_text_that_is_cut_or_spoilt_is_no_match_and_no_engine_crashes() {
    let wanted = MADE.replacen("}}}", r#"}},"after":""}"#, 1);
    let (source, text) = (needing("json"), MADE_JSON.as_bytes());
    let all = parsers(&source);
    assert_eq!(agreed(&all, text), Some(wanted.clone()));
    // A text of JSON that is cut is none, wherever the cut is.
    for cut in 0..text.len() {
        assert_eq!(agreed(&all, &text[..cut]), None, "cut at {cut}");
    }
    // A byte that no text has is none either, and one that stays a text is
    // read as the text that it then is: the tree is that of the text
    // alone, or there is none.
    let (trees, whole) = (parsers(&tree("json")), alone("json"));
    for at in 0..text.len() {
        for with in [0, b'"', b'}', b'9'] {
            let mut spoilt = text.to_vec();
            spoilt[at] = with;
            let under = agreed(&trees, &spoilt);
            let read_alone = agreed(&whole, &spoilt);
            assert!(as_alone(&under, &read_alone), "{with} at {at}");
            let said = agreed(&all, &spoilt);
            match (with, under) {
                (0, under) => assert_eq!((under, said), (None, None), "at {at}"),
                (_, None) => assert_eq!(said, None, "{with} at {at}"),
                // What is still a text may still hold what is needed.
                (_, Some(_)) => {}
            }
        }
    }
    // The same of YAML, of which a part may be a text too.
    let (source, text) = (needing("yaml"), MADE_YAML.as_bytes());
    let (all, trees, whole) = (parsers(&source), parsers(&tree("yaml")), alone("yaml"));
    assert_eq!(agreed(&all, text), Some(wanted));
    // Where the record that is needed ends: a text that is cut before has
    // not all of it.
    let needed = MADE_YAML.find("VFIBAgEJAAAA").unwrap() + 12;
    let mut matched = 0;
    for cut in 0..text.len() {
        let under = agreed(&trees, &text[..cut]);
        let read_alone = agreed(&whole, &text[..cut]);
        assert!(as_alone(&under, &read_alone), "cut at {cut}");
        let said = agreed(&all, &text[..cut]);
        assert!(said.is_none() || cut >= needed, "cut at {cut}: {said:?}");
        matched += usize::from(said.is_some());
    }
    assert!(matched > 0);
    for at in 0..text.len() {
        let mut spoilt = text.to_vec();
        spoilt[at] = 0;
        let under = agreed(&trees, &spoilt);
        let read_alone = agreed(&whole, &spoilt);
        assert!(as_alone(&under, &read_alone), "at {at}");
        agreed(&all, &spoilt);
    }
    // Layers of bytes that are cut are no match either. The last character
    // is padding, which base64 does without where nothing says how it was
    // written.
    let all = parsers(&speaking(
        "base64, gzip, json",
        &["n: {value: _io.size}"],
        "",
    ));
    assert_eq!(
        agreed(&all, PACKED.as_bytes()).as_deref(),
        Some(r#"{"d":{"n":1}}"#)
    );
    for cut in 0..PACKED.len() - 1 {
        assert_eq!(
            agreed(&all, &PACKED.as_bytes()[..cut]),
            None,
            "cut at {cut}"
        );
    }
}

#[test]
fn what_the_structure_of_a_syntax_does_not_read_is_no_match_under_a_layer_either() {
    // Constructs of YAML that real files have, of which the structure of
    // the model reads some: a field under the layer is what the text is
    // alone, a tree or no match, whichever it is today.
    let texts = [
        "a: |\n  x\n  y\nb: 1\n",
        "a: >\n  x\n  y\n",
        "a: [1, 2]\n",
        "a: {b: 1}\n",
        "---\na: 1\n---\nb: 2\n",
        "a: 1\n...\n",
        "a: &x 1\nb: *x\n",
        "a: !!str 1\n",
        "a: x\n  y\n",
        "? a\n: 1\n",
        "# c\n",
        "",
        "a:\n- 1\n- 2\n",
        "a: 'it''s' # c\n",
    ];
    let (whole, trees) = (alone("yaml"), parsers(&tree("yaml")));
    let counted = parsers(&speaking("yaml", &["n: {value: _io.size}"], ""));
    for text in texts {
        let (under, read_alone) = (
            agreed(&trees, text.as_bytes()),
            agreed(&whole, text.as_bytes()),
        );
        assert!(as_alone(&under, &read_alone), "{text:?}");
        // And nothing is said of a tree that is not read.
        let said = agreed(&counted, text.as_bytes());
        assert_eq!(said.is_some(), read_alone.is_some(), "{text:?}");
    }
}

// The structure of the model.

#[test]
fn the_record_in_json_of_the_model_is_read() {
    let library = known::record_in_json();
    let parsers = Engine::ALL.map(|engine| Parser::new(&library, engine).unwrap());
    // A number of two bytes and one of four, in base64.
    let input = br#"{"payload": "BwAJAAAA", "other": 1}"#;
    assert_eq!(
        agreed(&parsers, input).as_deref(),
        Some(r#"{"document":{"payload":{"id":7,"size":9}}}"#)
    );
    assert_eq!(agreed(&parsers, br#"{"payload": "BwAJAAAA""#), None);
    // The record is not asked for by a field: one that is not there is
    // left out.
    for parser in &parsers {
        let data = parser.data(br#"{"payload": "BwAJ"}"#).unwrap().unwrap();
        assert_eq!(data.json, r#"{"document":{}}"#);
        let left: Vec<&str> = data.left_out.iter().map(|one| &*one.path).collect();
        assert_eq!(left, ["document/payload"]);
    }
}

#[test]
fn a_description_that_speaks_of_a_tree_reads_a_type_of_another() {
    let instances = [
        r#"n: {value: '_io["n"].as<s8>'}"#,
        r#"text: {io: '_io["s"]', size-eos: true}"#,
    ];
    let inner = trame_testing::lowering::library(&speaking("json", &instances, ""));
    let outer = "meta: {id: o, ks-opaque-types: true}\nseq: [{id: x, type: inner}]\n";
    let outer = trame_testing::lowering::library(outer);
    for engine in Engine::ALL {
        let inner = Parser::new(&inner, engine).unwrap();
        let functions = Functions::new().with_type("inner", inner.into_type());
        let outer = Parser::new_with(&outer, &[], engine, &functions).unwrap();
        let data = outer.parse(br#"{"n": 5, "s": "ab"}"#).unwrap().unwrap().1;
        assert_eq!(data, r#"{"x":{"d":{"n":5,"text":"6162"}}}"#, "{engine:?}");
    }
}

// Outside a tree.

#[test]
fn what_is_said_of_a_tree_is_refused_by_name_where_there_is_none() {
    // In what a plan works out.
    for (size, refused) in [
        (r#"_io.has("x") ? 1 : 0"#, "expr/method: has"),
        ("_io[0].size", "expr/element of an array"),
    ] {
        let source = described(&format!("seq: [{{id: a, size: '{size}'}}]\n"));
        let said = format!("not said by a plan yet:\n  t/a: {refused}");
        assert_eq!(read(&source, b"ab"), said);
    }
    // In what is computed from the fields: it has no value, and says so.
    let source = described("seq: [{id: a, type: u1}]\ninstances: {h: {value: '_io.has(\"x\")'}}\n");
    assert_eq!(read(&source, b"ab"), r#"{"a":97}"#);
    for parser in parsers(&source) {
        let data = parser.data(b"ab").unwrap().unwrap();
        assert_eq!(data.uncomputed.len(), 1);
        assert_eq!(data.uncomputed[0].path, "h");
    }
}

// Files of the corpus.

/// The files of the corpus that are of these types, when a test is told
/// where its store is: the path of each in its source, and its bytes.
fn corpus(kind: &str) -> Option<Vec<(String, Vec<u8>)>> {
    let Some(store) = std::env::var_os("TRAME_CORPUS_STORE").map(PathBuf::from) else {
        eprintln!("skipped: no store of the corpus (set TRAME_CORPUS_STORE to its directory)");
        return None;
    };
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/manifest.tsv");
    let manifest = std::fs::read_to_string(manifest).unwrap();
    let mut files = Vec::new();
    for line in manifest.lines().filter(|line| !line.starts_with('#')) {
        let cells: Vec<&str> = line.split('\t').collect();
        if cells[0] != kind {
            continue;
        }
        let (path, hash) = (cells[3], cells[6]);
        let bytes = std::fs::read(store.join(kind).join(hash));
        files.push((
            path.to_string(),
            bytes.unwrap_or_else(|why| panic!("{path}: {why}")),
        ));
    }
    Some(files)
}

#[test]
fn the_texts_of_the_corpus_are_the_same_under_a_layer_as_alone() {
    for syntax in ["json", "yaml"] {
        let Some(files) = corpus(&format!("text/{syntax}")) else {
            return;
        };
        assert!(!files.is_empty());
        let (whole, trees) = (alone(syntax), parsers(&tree(syntax)));
        let hexed = parsers(&tree(&format!("hex, {syntax}")));
        let counted = parsers(&speaking(syntax, &["n: {value: _io.size}"], ""));
        let mut matched = Vec::new();
        for (path, bytes) in &files {
            let read_alone = agreed(&whole, bytes);
            let wanted = read_alone.as_ref().map(|data| format!(r#"{{"d":{data}}}"#));
            assert!(agreed(&trees, bytes) == wanted, "{path}");
            // Under a layer of bytes too.
            let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
            assert!(agreed(&hexed, hex.as_bytes()) == wanted, "{path}");
            // How many members or elements it has is what another reader
            // of the syntax counts, which keeps one member for each key.
            let count = agreed(&counted, bytes);
            if syntax == "json" {
                let other: Option<serde_json::Value> = serde_json::from_slice(bytes).ok();
                assert_eq!(read_alone.is_some(), other.is_some(), "{path}");
                let len = other.and_then(|other| match other {
                    serde_json::Value::Object(map) => Some(map.len()),
                    serde_json::Value::Array(list) => Some(list.len()),
                    _ => None,
                });
                if let Some(len) = len {
                    let wanted = format!(r#"{{"d":{{"n":{len}}}}}"#);
                    assert!(count.as_deref() == Some(&*wanted), "{path}");
                }
            }
            matched.push((path.as_str(), read_alone.is_some(), count.is_some()));
        }
        // Which are read is told, and nothing of what they hold.
        for (path, read, counted) in &matched {
            eprintln!("text/{syntax}: {path}: read {read}, a map or a list {counted}");
        }
        assert!(
            matched.iter().any(|(_, read, _)| *read),
            "none of text/{syntax}"
        );
    }
}
