//! Types that a description names and does not define (`ks-opaque-types`):
//! what the model says of them, how a field of one is lowered, what the rest
//! of the description may ask of what was found, and what stays refused. The
//! plans are run by the reference engine.

use std::sync::Arc;

use trame_core::computed::Known;
use trame_core::found::Found;
use trame_core::json::{Unwritten, json, with_computed};
use trame_core::lower::{Lowered, Reading, Unsupported, lower};
use trame_core::model::Library;
use trame_core::model::hash::Hashes;
use trame_core::model::store::{parse, to_bytes};
use trame_core::model::tree::Tree;
use trame_core::plan::{self, Functions, MAX_ARGS, Span};
use trame_ksy::import::import;

fn library(sources: &[&str], imports: &[&[usize]]) -> Library {
    Library {
        roots: sources
            .iter()
            .map(|source| import(source).unwrap_or_else(|error| panic!("{error}\n{source}")))
            .collect(),
        imports: imports.iter().map(|of| of.to_vec()).collect(),
    }
}

/// A description whose first type is `t`, little-endian, that may name types
/// which nothing defines.
fn described(rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n  ks-opaque-types: true\n{rest}")
}

fn alone(source: &str) -> Library {
    library(&[source], &[&[]])
}

/// Names of types in every place that has one, some defined.
const NAMES: &str = "
params:
  - {id: p, type: given}
  - {id: q, type: 'many[]'}
  - {id: r, type: child}
  - {id: s, type: u1}
seq:
  - {id: a, type: hello}
  - {id: b, type: child}
  - {id: c, type: 'far::away(1)'}
  - {id: d, type: 'child::none'}
  - {id: e, type: child::inner}
  - id: f
    type:
      switch-on: s
      cases:
        1: one
        2: child
        3: u1
        _: hello
instances:
  g: {pos: 0, type: late}
  h: {value: 1}
types:
  child:
    seq:
      - {id: a, type: hello, if: false}
      - {id: b, type: t, if: false}
    types:
      inner: {seq: [{id: a, type: nested, if: false}]}
";

const NOT_DEFINED: [&str; 8] = [
    "child::none",
    "far::away",
    "given",
    "hello",
    "late",
    "many",
    "nested",
    "one",
];

#[test]
fn a_description_says_whether_it_may_name_types_that_nothing_defines() {
    let said = |line: &str| {
        let source = format!("meta:\n  id: t\n{line}seq:\n  - {{id: a, type: hello}}\n");
        alone(&source).roots[0].opaque_types
    };
    assert!(said("  ks-opaque-types: true\n"));
    assert!(!said("  ks-opaque-types: false\n"));
    assert!(!said(""));
    let wrong = import("meta: {id: t, ks-opaque-types: 1}\n").unwrap_err();
    assert!(wrong.to_string().contains("ks-opaque-types"), "{wrong}");
}

#[test]
fn a_tree_has_a_type_for_each_name_that_nothing_defines() {
    let library = alone(&described(NAMES));
    let plain = Tree::new(&library);
    let tree = Tree::with_opaque(&library);
    let first = plain.nodes().len();
    let names: Vec<String> = (first..tree.nodes().len())
        .map(|at| tree.path(at))
        .collect();
    assert_eq!(names, NOT_DEFINED);
    // The others are where they were.
    for at in 0..first {
        assert_eq!(tree.path(at), plain.path(at));
        assert_eq!(tree.opaque(at), None);
    }
    let find = |tree: &Tree, from: usize, name: &str| {
        let path: Vec<String> = name.split("::").map(str::to_string).collect();
        tree.find_type(from, &path)
    };
    for (at, name) in NOT_DEFINED.iter().enumerate() {
        // The same from any type of the description, and only with them.
        for from in 0..first {
            assert_eq!(find(&tree, from, name), Some(first + at), "{name}");
            assert_eq!(find(&plain, from, name), None, "{name}");
        }
        assert_eq!(tree.opaque(first + at).unwrap().join("::"), *name);
    }
    // What is defined is found first, and what no field names is not there.
    assert_eq!(find(&tree, 0, "child"), Some(1));
    assert_eq!(find(&tree, 0, "child::inner"), Some(2));
    assert_eq!(find(&tree, 0, "nowhere"), None);
    assert_eq!(find(&tree, 0, "away"), None);
}

/// The flag is that of the description whose text names the type: not that
/// of one that imports it, nor one that a nested type says.
#[test]
fn a_description_says_it_for_itself_alone() {
    let without = "meta: {id: u}\nseq:\n  - {id: a, type: hello, if: false}\n";
    let with = described("seq:\n  - {id: a, type: hello}\n  - {id: b, type: u}\n");
    let both = library(&[&with, without], &[&[1], &[]]);
    let tree = Tree::with_opaque(&both);
    let hello = ["hello".to_string()];
    assert_eq!(tree.nodes().len(), 3);
    assert_eq!(tree.find_type(0, &hello), Some(2));
    assert_eq!(tree.find_type(1, &hello), None);
    assert!(tree.may_be_opaque(0) && !tree.may_be_opaque(1));

    let nested = "
meta: {id: t}
seq:
  - {id: a, type: u}
types:
  u:
    meta: {ks-opaque-types: true}
    seq:
      - {id: a, type: hello}
";
    let library = alone(nested);
    assert_eq!(Tree::with_opaque(&library).nodes().len(), 2);
}

#[test]
fn an_imported_type_comes_before_one_that_nothing_defines() {
    let hello = "meta: {id: hello}\nseq:\n  - {id: one, type: u1}\n";
    let source = described("seq:\n  - {id: a, type: hello}\n");
    let both = library(&[&source, hello], &[&[1], &[]]);
    let tree = Tree::with_opaque(&both);
    assert_eq!(tree.nodes().len(), 2);
    assert_eq!(tree.find_type(0, &["hello".into()]), Some(1));
}

/// A name may be that of a type in one place and lead nowhere from another.
#[test]
fn a_name_is_looked_for_from_where_it_is_written() {
    let library = alone(&described(
        "
seq:
  - {id: a, type: inner}
  - {id: b, type: child}
types:
  child:
    seq:
      - {id: a, type: inner}
    types:
      inner: {seq: [{id: a, type: u1}]}
",
    ));
    let tree = Tree::with_opaque(&library);
    let inner = ["inner".to_string()];
    let paths: Vec<String> = (0..tree.nodes().len()).map(|at| tree.path(at)).collect();
    assert_eq!(paths, ["t", "t::child", "t::child::inner", "inner"]);
    assert_eq!(tree.find_type(0, &inner), Some(3));
    assert_eq!(tree.find_type(1, &inner), Some(2));
}

#[test]
fn it_is_stored_and_nothing_else_moves() {
    let with = alone(&described(NAMES));
    let mut without = with.clone();
    without.roots[0].opaque_types = false;
    let (long, short) = (to_bytes(&with), to_bytes(&without));
    assert_eq!(parse(&long).unwrap(), with);
    assert_eq!(parse(&short).unwrap(), without);
    // One byte says it, and none that nothing does.
    assert_eq!(long.len(), short.len() + 1);
    let at = long.iter().zip(&short).position(|(a, b)| a != b).unwrap();
    assert_eq!([&long[..at], &long[at + 1..]].concat(), short);
    // Beside type parameters and evidence, which have tags there too.
    let mut every = with;
    every.roots[0].type_params = vec!["x".into()];
    every.roots[0].types[0].opaque_types = true;
    assert_eq!(parse(&to_bytes(&every)).unwrap(), every);
}

#[test]
fn a_type_that_is_read_by_a_function_is_not_one_that_cannot_be_read() {
    let hash = |source: &str| alone(source).hash();
    let without = |source: &str| source.replace("  ks-opaque-types: true\n", "");
    // Nothing changes for a description that defines what it names.
    let all = described("seq:\n  - {id: a, type: u}\ntypes:\n  u: {seq: [{id: b, type: u1}]}\n");
    assert_eq!(hash(&all), hash(&without(&all)));
    let source = described("seq:\n  - {id: a, type: hello}\n");
    assert_ne!(hash(&source), hash(&without(&source)));
    // Its name is part of what the description is.
    assert_ne!(hash(&source), hash(&source.replace("hello", "world")));
    // The types that do not name one are what they were.
    let library = alone(&described(NAMES));
    let mut other = library.clone();
    other.roots[0].opaque_types = false;
    let (tree, plain) = (Tree::new(&library), Tree::new(&other));
    let (with, without) = (Hashes::of(&tree), Hashes::of(&plain));
    assert_ne!(with.get(0), without.get(0));
}

/// `run`: a byte says how many follow; `half` of them is a number too large
/// for a plan when the byte is above 127. `said`: what it is handed, then
/// one byte. `odd`: fails for an even byte. `rest`: all there is. `none`:
/// nothing, of no byte. `deep.lists`: a list of lists. `ways`: where some
/// structures stand in what it found.
fn functions() -> Functions {
    Functions::new()
        .with_type("run", |_| {
            Ok(Box::new(|bytes: &[u8]| {
                let len = usize::from(*bytes.first().ok_or("there is no byte")? & 15);
                let held = bytes.get(1..1 + len).ok_or("it is cut short")?;
                let text: String = held.iter().map(|byte| char::from(*byte)).collect();
                let found = Found::structure([
                    ("len", Found::int(len as i64)),
                    ("odd", Found::bool(len % 2 == 1)),
                    ("held", Found::bytes(held)),
                    ("text", Found::text(&text)),
                    (
                        "in",
                        Found::structure([
                            ("first", Found::int(held.first().copied().unwrap_or(0))),
                            (
                                "list",
                                Found::list(held.iter().map(|byte| Found::int(*byte))),
                            ),
                        ]),
                    ),
                ]);
                Ok((1 + len, found))
            }))
        })
        .with_type("said", |args| {
            let said: Vec<String> = args.iter().map(|arg| format!("{arg:?}")).collect();
            let said = Found::text(&said.join(" "));
            Ok(Box::new(move |bytes: &[u8]| match bytes.first() {
                Some(_) => Ok((1, said.clone())),
                None => Err("there is no byte".into()),
            }))
        })
        .with_type("odd", |_| {
            Ok(Box::new(|bytes: &[u8]| match bytes.first() {
                Some(byte) if byte % 2 == 1 => Ok((1, Found::int(*byte))),
                Some(byte) => Err(format!("{byte} is even")),
                None => Err("there is no byte".into()),
            }))
        })
        .with_type("rest", |_| {
            Ok(Box::new(|bytes: &[u8]| {
                Ok((bytes.len(), Found::bytes(bytes)))
            }))
        })
        .with_type("none", |_| Ok(Box::new(|_: &[u8]| Ok((0, Found::null())))))
        .with_type("deep::lists", |_| {
            let list = Found::list([Found::list([Found::int(1)]), Found::list([])]);
            Ok(Box::new(move |_: &[u8]| Ok((0, list.clone()))))
        })
        .with_type("ways", |_| {
            let inside = Found::structure([("up", Found::path("")), ("at", Found::path("in"))]);
            let found =
                Found::structure([("in", inside), ("ways", Found::list([Found::path("in")]))]);
            Ok(Box::new(move |_: &[u8]| Ok((0, found.clone()))))
        })
        .with("twice", |_| {
            Ok(Box::new(|bytes: &[u8]| Ok([bytes, bytes].concat())))
        })
}

fn lowered(source: &str) -> Lowered {
    lower(&alone(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}\n{source}"))
}

fn refused(source: &str) -> Vec<String> {
    match lower(&alone(source)) {
        Ok(lowered) if lowered.unread.is_empty() => vec!["lowered".into()],
        Ok(lowered) => lowered.why_unread[0]
            .iter()
            .map(Unsupported::to_string)
            .collect(),
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// The data a description finds in these bytes, what it computes included,
/// and what of that could not be worked out.
fn told(source: &str, input: &[u8]) -> Option<(String, Vec<String>)> {
    let library = alone(source);
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new(), "{source}");
    let most = plan::most_steps(input.len());
    let (found, _, _) = plan::run_with(&lowered.plan, input, most, &functions());
    let parsed = found.unwrap_or_else(|error| panic!("{error}\n{source}"))?;
    let Some(known) = Known::of(&library, &lowered) else {
        return Some((json(&lowered, &parsed, input).unwrap(), Vec::new()));
    };
    let known = Arc::new(known);
    let written = with_computed((&library, &known), &lowered, &parsed, input).unwrap();
    let uncomputed = written.uncomputed.iter().map(ToString::to_string);
    Some((written.json, uncomputed.collect()))
}

/// The data, when everything that is computed is in it.
fn data(source: &str, input: &[u8]) -> String {
    let Some((data, uncomputed)) = told(source, input) else {
        return "no match".into();
    };
    assert_eq!(uncomputed, Vec::<String>::new(), "{data}\n{source}");
    data
}

#[test]
fn a_type_stands_where_any_type_does() {
    // What follows is read after what it read.
    let source = described("seq:\n  - {id: a, type: odd}\n  - {id: b, type: u1}\n");
    assert_eq!(data(&source, &[3, 4]), r#"{"a":3,"b":4}"#);
    // With a size, it need not read it all; up to a terminator; in bytes that
    // are decoded.
    let source = described(
        "
seq:
  - {id: a, type: odd, size: 3}
  - {id: b, type: rest, size: 3, terminator: 0}
  - {id: c, type: rest, terminator: 0}
  - {id: d, type: odd, size: 1, process: xor(1)}
  - {id: e, type: rest, size: 2, process: twice}
  - {id: f, type: rest, terminator: 0, process: twice}
  - {id: g, type: none}
  - {id: h, type: odd, size: 3, process: xor(1)}
  - {id: i, type: rest, size-eos: true}
",
    );
    let input = [3, 9, 9, 1, 0, 9, 2, 0, 4, 5, 6, 7, 0, 2, 2, 2, 8, 9];
    let expected = concat!(
        r#"{"a":3,"b":"01","c":"02","d":5,"e":"05060506","f":"0707","g":null,"h":3,"#,
        r#""i":"0809"}"#
    );
    assert_eq!(data(&source, &input), expected);
    // Repeated, in every way.
    let source = described(
        "
seq:
  - {id: a, type: odd, repeat: expr, repeat-expr: 2}
  - {id: b, type: run, repeat: until, repeat-until: _.len == 0}
  - {id: c, type: odd, size: 2, repeat: expr, repeat-expr: 2}
  - {id: d, type: odd, repeat: eos}
",
    );
    let input = [1, 3, 1, 0x61, 0, 5, 0, 7, 0, 9, 11];
    let run = r#"{"len":1,"odd":true,"held":"61","text":"a","in":{"first":97,"list":[97]}}"#;
    let none = r#"{"len":0,"odd":false,"held":"","text":"","in":{"first":0,"list":[]}}"#;
    let expected = format!(r#"{{"a":[1,3],"b":[{run},{none}],"c":[5,7],"d":[9,11]}}"#);
    assert_eq!(data(&source, &input), expected);
    // Chosen among others, under a condition, at a position, in a structure.
    let source = described(
        "
seq:
  - {id: n, type: u1}
  - id: a
    type:
      switch-on: n
      cases:
        1: odd
        2: rest
        3: u1
        4: named
    size: 1
  - {id: b, type: odd, if: n == 1}
types:
  named:
    seq:
      - {id: x, type: rest}
instances:
  c: {pos: 1, type: odd}
  d: {pos: 0, size: 2, type: rest}
  e: {pos: 1, type: deep::lists}
",
    );
    let expected = [
        (
            vec![1, 3, 5],
            r#"{"n":1,"a":3,"b":5,"c":3,"d":"0103","e":[[1],[]]}"#,
        ),
        (
            vec![2, 3],
            r#"{"n":2,"a":"03","c":3,"d":"0203","e":[[1],[]]}"#,
        ),
        (
            vec![4, 3],
            r#"{"n":4,"a":{"x":"03"},"c":3,"d":"0403","e":[[1],[]]}"#,
        ),
    ];
    for (input, expected) in expected {
        assert_eq!(data(&source, &input), expected);
    }
}

#[test]
fn a_type_that_the_bytes_are_not_is_no_match() {
    let source = described("seq:\n  - {id: a, type: odd}\n  - {id: b, type: u1}\n");
    assert_eq!(data(&source, &[2, 1]), "no match");
    assert_eq!(data(&source, &[1]), "no match");
    // An instance is then left out of the file, as any other is.
    let source = described("seq: [{id: a, type: u1}]\ninstances:\n  b: {pos: 0, type: odd}\n");
    assert_eq!(data(&source, &[1]), r#"{"a":1,"b":1}"#);
    assert_eq!(data(&source, &[2]), r#"{"a":2}"#);
}

#[test]
fn a_type_starts_and_ends_at_a_whole_byte() {
    let source = described(
        "
seq:
  - {id: a, type: b3}
  - {id: b, type: odd}
  - {id: c, type: b4}
  - {id: d, type: none}
  - {id: e, type: u1}
",
    );
    assert_eq!(
        data(&source, &[0xff, 3, 0x55, 7]),
        r#"{"a":7,"b":3,"c":5,"d":null,"e":7}"#
    );
}

#[test]
fn a_type_is_handed_its_arguments_as_they_are_written() {
    let source = described(
        "
params: []
seq:
  - {id: n, type: u1}
  - {id: a, type: 'said(1 + n, n == 2, 1.5, \"text\", [1, 2])'}
  - {id: b, type: 'said(n > 1 ? \"yes\" : \"no\", _io.pos, s.x)', size: 1}
  - {id: c, type: 'said(_index, _io.pos)', repeat: expr, repeat-expr: 2}
  - {id: d, type: said}
  - {id: e, type: 'said(_io.size - _io.pos)', size: 1}
  - {id: f, type: 'said(_io.size - _io.pos)', size: 1, process: xor(1)}
  - {id: g, type: 'said(_io.size - _io.pos)'}
instances:
  s: {pos: 0, type: held(7)}
types:
  held:
    params: [{id: y, type: u1}]
    seq: [{id: x, type: u1}]
    instances: {z: {pos: 0, type: 'said(y, x)'}}
",
    );
    let expected = concat!(
        r#"{"n":2,"a":"Int(3) Bool(true) Float(1.5) Str(\"text\") Bytes([1, 2])","#,
        r#""b":"Str(\"yes\") Int(3) Int(2)","c":["Int(0) Int(3)","Int(1) Int(4)"],"d":"","#,
        r#""e":"Int(2)","f":"Int(1)","g":"Int(1)","#,
        r#""s":{"x":2,"z":"Int(7) Int(2)"}}"#
    );
    assert_eq!(data(&source, &[2, 0, 0, 0, 0, 0, 0, 0, 0]), expected);

    // What a plan has no way to hand is refused by name.
    let with = |args: &str| {
        let seq =
            "seq:\n  - {id: s, type: strz}\n  - {id: l, type: u1, repeat: expr, repeat-expr: 2}\n";
        refused(&described(&format!(
            "{seq}  - {{id: a, type: 'said({args})'}}\n"
        )))
    };
    let expected = [
        ("s", "t/a: type/argument that is a string of the file"),
        ("l", "t/a: type/argument that is an array"),
        ("[]", "t/a: type/argument that is an empty list"),
        ("a", "t/a: type/argument that is a structure"),
    ];
    for (args, expected) in expected {
        assert_eq!(with(args), [expected], "{args}");
    }
    let many = |count: usize| vec!["1"; count].join(", ");
    assert_eq!(with(&many(MAX_ARGS)), ["lowered"]);
    let expected = "t/a: type/more arguments than a plan hands";
    assert_eq!(with(&many(MAX_ARGS + 1)), [expected]);
}

/// What was found is asked for by the plan: it says when it reads.
#[test]
fn the_rest_is_read_with_what_was_found() {
    let source = described(
        "
seq:
  - {id: r, type: run}
  - {id: a, size: r.len}
  - {id: b, type: u1, if: r.odd}
  - {id: c, type: u1, repeat: expr, repeat-expr: r.in.first - 0x60}
  - id: d
    type: {switch-on: r.in.list.size, cases: {1: u1, 2: u2}}
  - {id: e, type: u1, if: r.in.list.last == 0x61 and r.text.length == 1}
",
    );
    let input = [1, 0x61, 9, 8, 7, 6, 5];
    let expected = r#""a":"09","b":8,"c":[7],"d":6,"e":5}"#;
    let found = data(&source, &input);
    assert!(found.ends_with(expected), "{found}");
    // Handed to a type, and asked from a structure inside and of one.
    let source = described(
        "
seq:
  - {id: r, type: run}
  - {id: a, type: inner(r.len)}
  - {id: b, size: a.own.len}
  - {id: c, size: a.many}
types:
  inner:
    params: [{id: n, type: u1}]
    seq:
      - {id: x, size: n}
      - {id: y, size: _parent.r.len + _root.r.in.first - 0x61}
      - {id: own, type: run}
    instances:
      many: {value: own.len + 1}
",
    );
    let found = data(&source, &[1, 0x61, 1, 2, 1, 3, 4, 5, 6]);
    assert!(
        found.contains(r#""a":{"x":"01","y":"02","own":{"len":1,"#),
        "{found}"
    );
    assert!(
        found.ends_with(r#""many":2},"b":"04","c":"0506"}"#),
        "{found}"
    );
    // Of the elements of an array, the last one read and one read again.
    let source = described(
        "
seq:
  - {id: n, type: u1}
  - {id: all, type: run, repeat: expr, repeat-expr: n}
  - {id: a, size: 'all[0].len + all.last.len', if: n > 0}
  - {id: b, type: u1, repeat: until, repeat-until: '_ == all[1].in.first'}
",
    );
    let found = data(&source, &[2, 1, 0x61, 2, 5, 6, 7, 8, 9, 1, 5]);
    assert!(found.ends_with(r#""a":"070809","b":[1,5]}"#), "{found}");
    // Of the one before, by what is handed to the next.
    let source = described(
        "
seq:
  - {id: r, type: run}
  - id: all
    type: 'said(_index, _index > 0 ? all[_index - 1].length : r.len)'
    repeat: expr
    repeat-expr: 3
",
    );
    let found = data(&source, &[1, 0x61, 0, 0, 0]);
    let expected = r#""all":["Int(0) Int(1)","Int(1) Int(13)","Int(2) Int(14)"]}"#;
    assert!(found.ends_with(expected), "{found}");
}

/// Seen as one type of several, and handed to a type as it is.
#[test]
fn what_was_found_is_asked_for_through_a_cast_and_a_parameter() {
    let source = described(
        "
seq:
  - {id: n, type: u1}
  - id: a
    type: {switch-on: n, cases: {1: run, 2: pair}}
  - {id: b, size: a.as<run>.len, if: n == 1}
  - {id: c, size: a.as<pair>.len, if: n == 2}
  - {id: r, type: run}
  - {id: d, type: inner(r)}
types:
  pair:
    seq: [{id: len, type: u1}]
  inner:
    params: [{id: p, type: run}]
    seq:
      - {id: x, size: p.len}
    instances:
      y: {value: p.held}
      z: {value: p}
instances:
  e: {value: 'n == 1 ? a.as<run>.len : a.as<pair>.len'}
",
    );
    let run = r#"{"len":1,"odd":true,"held":"61","text":"a","in":{"first":97,"list":[97]}}"#;
    let rest = format!(r#""r":{run},"d":{{"x":"07","y":"61","z":{{"path":"r"}}}},"e":1}}"#);
    let expected = format!(r#"{{"n":1,"a":{run},"b":"05",{rest}"#);
    assert_eq!(data(&source, &[1, 1, 0x61, 5, 1, 0x61, 7]), expected);
    let expected = format!(r#"{{"n":2,"a":{{"len":1}},"c":"05",{rest}"#);
    assert_eq!(data(&source, &[2, 1, 5, 1, 0x61, 7]), expected);
}

/// One that takes no byte never moves: it is no round of what is repeated to
/// the end, as any other type that takes none.
#[test]
fn a_type_that_takes_nothing_is_not_repeated_for_ever() {
    let source = described("seq:\n  - {id: a, type: none, repeat: eos}\n");
    assert_eq!(data(&source, &[]), r#"{"a":[]}"#);
    assert_eq!(data(&source, &[1]), "no match");
    let source = described("seq:\n  - {id: a, type: none, repeat: expr, repeat-expr: 3}\n");
    assert_eq!(data(&source, &[]), r#"{"a":[null,null,null]}"#);
    // One that takes what is left ends it.
    let source = described("seq:\n  - {id: a, type: rest, repeat: eos}\n");
    assert_eq!(data(&source, &[1, 2]), r#"{"a":["0102"]}"#);
}

/// A member that was not found, or that no number of a plan holds, is not
/// there: no match where it is asked for, and nothing where it is not.
#[test]
fn a_member_that_was_not_found_is_no_match_where_it_is_asked_for() {
    for (asked, there) in [
        ("r.len", true),
        ("r.nowhere", false),
        ("r.len.more", false),
        ("r.in", false),
        ("r.held", false),
        ("r.in.first", true),
        ("r.in.list.first", true),
    ] {
        let source = described(&format!(
            "seq:\n  - {{id: r, type: run}}\n  - {{id: n, type: u1}}\n  \
             - {{id: a, size: {asked}, if: n == 1}}\n"
        ));
        assert_eq!(data(&source, &[1, 1, 1, 7]) != "no match", there, "{asked}");
        assert_ne!(data(&source, &[1, 1, 0, 7]), "no match", "{asked}");
    }
}

#[test]
fn what_a_plan_cannot_ask_of_a_type_is_refused_by_name() {
    let asking = |asked: &str| {
        let seq = "seq:\n  - {id: r, type: run}\n  - {id: l, type: run, repeat: eos}\n";
        refused(&described(&format!(
            "{seq}  - {{id: a, size: '{asked}'}}\n"
        )))
    };
    let more = "t/a: expr/more than members of a type that is not defined";
    for asked in [
        "r._io.size",
        "r._parent.x",
        "r.in._root.x",
        "r.in.list[0]",
        "l.last._io.size",
        r#"r.text == "a" ? 1 : 2"#,
        "r.held == [1] ? 1 : 2",
    ] {
        assert_eq!(asking(asked), [more], "{asked}");
    }
    // Of the elements of an array it is asked where they are read.
    for asked in ["l[0]._io.size", "l.first._io.size", "l[1]._parent.r.len"] {
        assert_eq!(asking(asked), [more.replace("/a", "/l")], "{asked}");
    }
    // As of any type.
    let size = "t/a: expr/_sizeof of what has no fixed size";
    assert_eq!(asking("r._sizeof"), [size]);
    assert_eq!(asking("r"), ["t/a: expr/a structure as a value"]);
}

/// It may take bytes, whatever it is: it is read where any instance that
/// takes some is.
#[test]
fn an_instance_with_no_position_is_read_after_the_sequence() {
    let source = described(
        "seq:\n  - {id: n, type: u1}\ninstances:\n  a: {type: none}\n  b: {type: run}\n  c: {type: odd}\n",
    );
    let run = r#"{"len":1,"odd":true,"held":"61","text":"a","in":{"first":97,"list":[97]}}"#;
    let expected = format!(r#"{{"n":7,"a":null,"b":{run},"c":5}}"#);
    assert_eq!(data(&source, &[7, 1, 0x61, 5, 9]), expected);
    // So it is in a structure that is the last thing read of the stream it
    // shares, and not where something follows.
    let of = |rest: &str| {
        let types = "types: {in: {instances: {a: {type: odd}}}}\n";
        described(&format!("seq: [{{id: n, type: in}}{rest}]\n{types}"))
    };
    assert_eq!(data(&of(""), &[5, 9]), r#"{"n":{"a":5}}"#);
    let shared =
        "t::in/a: instance/with no position, in a stream that is not that of its structure";
    assert_eq!(refused(&of(", {id: m, type: u1}")), [shared]);
}

/// Without `ks-opaque-types: true`, a type that is not defined is refused as
/// it was.
#[test]
fn a_type_that_is_not_defined_is_refused_unless_the_description_says() {
    let with = described("seq:\n  - {id: a, type: odd}\n");
    for line in ["", "  ks-opaque-types: false\n"] {
        let source = with.replace("  ks-opaque-types: true\n", line);
        assert_eq!(refused(&source), ["t/a: type/not found"]);
    }
    assert_eq!(refused(&with), ["lowered"]);
    // Each description says it for itself, whichever imports the other.
    let source = |id: &str, says: bool, rest: &str| {
        format!("meta: {{id: {id}, ks-opaque-types: {says}}}\nseq: [{{id: a, type: odd}}{rest}]\n")
    };
    for says in [true, false] {
        let first = source("t", says, ", {id: b, type: other}");
        let library = library(&[&first, &source("other", !says, "")], &[&[1], &[]]);
        let refused = lower(&library).expect_err("one of them does not say it");
        let refused: Vec<String> = refused.iter().map(Unsupported::to_string).collect();
        let place = if says { "other/a" } else { "t/a" };
        assert_eq!(refused, [format!("{place}: type/not found")]);
    }
}

/// What a plan names is the type as it is written, and where.
#[test]
fn a_plan_names_the_types_that_it_needs() {
    let source = described(
        "
seq:
  - {id: a, type: odd}
  - {id: b, type: deep::lists}
  - {id: c, type: inner}
types:
  inner: {seq: [{id: d, type: odd, if: false}]}
",
    );
    let lowered = lowered(&source);
    let called = lowered.plan.types();
    let mut named: Vec<(&str, &str)> = called
        .iter()
        .map(|one| {
            let field = &lowered.plan.fields[one.field.unwrap() as usize];
            (field.as_str(), one.function)
        })
        .collect();
    named.sort_unstable();
    let expected = [
        ("t/a", "odd"),
        ("t/b", "deep::lists"),
        ("t::inner/d", "odd"),
    ];
    assert_eq!(named, expected);
}

/// Fields that no run gave are refused, wherever what was found stands.
#[test]
fn what_was_found_is_only_written_in_the_field_of_its_type() {
    let source = described("seq:\n  - {id: a, type: odd}\n  - {id: b, type: run}\n");
    let input = [3, 1, 0x61];
    let lowered = lowered(&source);
    let most = plan::most_steps(input.len());
    let (found, _, _) = plan::run_with(&lowered.plan, &input, most, &functions());
    let parsed = found.unwrap().unwrap();
    let kinds: Vec<_> = lowered.fields.iter().map(|field| &field.reading).collect();
    let (opaque, inside) = (&parsed.spans[0], &parsed.spans[1]);
    assert_eq!(kinds[opaque.field as usize], &Reading::Opaque);
    assert_eq!(kinds[inside.field as usize], &Reading::Found);
    assert_eq!(parsed.spans.len(), 4);

    let written = |change: &dyn Fn(&mut Vec<Span>)| {
        let mut parsed = parsed.clone();
        change(&mut parsed.spans);
        json(&lowered, &parsed, &input).map_err(|why| match why {
            Unwritten::Malformed(error) => (error.span, error.what),
            other => panic!("{other}"),
        })
    };
    assert!(written(&|_| ()).is_ok());
    let not_found = "not what was found of a type";
    let of_no_type = "what was found of no type";
    type Change<'c> = &'c dyn Fn(&mut Vec<Span>);
    let cases: [(Change, (usize, &str)); 8] = [
        // Nothing is inside, at the end or not.
        (&|spans| spans.truncate(3), (2, not_found)),
        (&|spans| spans[0].inside = 0, (0, not_found)),
        (&|spans| spans[0].inside = 2, (0, not_found)),
        // What is inside is something else, or is what no function gave.
        (&|spans| spans[1].field = spans[0].field, (0, not_found)),
        (&|spans| spans[1].inside = 1, (0, not_found)),
        (&|spans| spans[1].end -= 1, (0, not_found)),
        // It is inside nothing.
        (&|spans| _ = spans.remove(0), (0, of_no_type)),
        (&|spans| spans.insert(2, spans[1]), (2, of_no_type)),
    ];
    for (nth, (change, expected)) in cases.into_iter().enumerate() {
        assert_eq!(written(change), Err(expected), "case {nth}");
    }
}

/// What a function says of where a structure stands is said from what it
/// found: the data says it from the first structure of the file.
#[test]
fn the_way_to_a_structure_that_was_found_starts_at_the_first_of_the_file() {
    let source = described(
        "
seq:
  - {id: a, type: ways}
  - {id: b, type: inner, repeat: expr, repeat-expr: 2}
instances:
  c: {pos: 0, type: ways}
  d: {value: a.ways}
  e: {value: a.in.at}
  f: {value: 'b[1].x[0].in.up'}
types:
  inner: {seq: [{id: x, type: ways, repeat: expr, repeat-expr: 1}]}
",
    );
    let ways = |from: &str| {
        format!(
            r#"{{"in":{{"up":{{"path":"{from}"}},"at":{{"path":"{from}/in"}}}},"ways":[{{"path":"{from}/in"}}]}}"#
        )
    };
    let expected = format!(
        r#"{{"a":{},"b":[{{"x":[{}]}},{{"x":[{}]}}],"c":{},{}}}"#,
        ways("a"),
        ways("b/0/x/0"),
        ways("b/1/x/0"),
        ways("c"),
        r#""d":[{"path":"a/in"}],"e":{"path":"a/in"},"f":{"path":"b/1/x/0"}"#,
    );
    assert_eq!(data(&source, &[]), expected);
}

/// What the description computes over what was found.
#[test]
fn an_instance_is_computed_over_what_was_found() {
    let values = |values: &[&str], input: &[u8]| -> (Vec<String>, Vec<String>) {
        let mut source =
            described("seq:\n  - {id: r, type: run}\n  - {id: k, type: rest}\ninstances:\n");
        for (index, value) in values.iter().enumerate() {
            source += &format!("  x{index}: {{value: '{}'}}\n", value.replace('\'', "''"));
        }
        let (data, uncomputed) = told(&source, input).expect("no match");
        let mut found = Vec::new();
        for index in 0..values.len() {
            let after = data.split_once(&format!("\"x{index}\":"));
            let end = format!(",\"x{}\":", index + 1);
            found.push(match after {
                Some((_, after)) => match after.split_once(&end) {
                    Some((value, _)) => value.into(),
                    None => after.strip_suffix('}').unwrap().into(),
                },
                None => "nothing".into(),
            });
        }
        (found, uncomputed)
    };
    let of = |value: &str| {
        let (mut found, uncomputed) = values(&[value], &[2, 0x61, 0x62, 7]);
        match uncomputed.first() {
            Some(why) => why.clone(),
            None => found.remove(0),
        }
    };
    for (value, expected) in [
        ("r.len + 1", "3"),
        ("r.odd", "false"),
        ("not r.odd", "true"),
        ("r.held", "\"6162\""),
        ("r.held.length", "2"),
        ("r.held[1]", "98"),
        ("r.text", "\"ab\""),
        ("r.text + \"!\"", "\"ab!\""),
        ("r.text.reverse", "\"ba\""),
        ("r.in.list", "[97,98]"),
        ("r.in.list[1]", "98"),
        ("r.in.list.size", "2"),
        ("r.in.list.first", "97"),
        ("r.in.list.last", "98"),
        ("r.in.list.max", "98"),
        ("r.in.first.as<u1>", "97"),
        ("k", "\"07\""),
        ("k[0]", "7"),
        // A part of it is a value too, and a structure is where it is.
        ("r", r#"{"path":"r"}"#),
        ("r.in", r#"{"path":"r/in"}"#),
        ("r.as<run>.len", "2"),
        ("r.in.as<struct>.first", "97"),
        ("[r.in, r]", r#"[{"path":"r/in"},{"path":"r"}]"#),
    ] {
        assert_eq!(of(value), expected, "{value}");
    }
    for (value, expected) in [
        ("r.nowhere", "`nowhere`, which was not found"),
        ("r.in.list[2]", "2"),
        ("r._io.size", "`_io` of a type that is not defined"),
        ("r.in.as<run>", "run"),
        ("k.as<run>", "run"),
    ] {
        let why = of(value);
        assert!(why.contains(expected), "{value}: {why}");
    }
}
