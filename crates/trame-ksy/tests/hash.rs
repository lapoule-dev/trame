//! The content hashes of the types of a structure.
//!
//! The hashing is in `trame-core`. It is tested here because this is where
//! a structure can be written as a description.

use trame_core::hash::Hash;
use trame_core::model::hash::Hashes;
use trame_core::model::tree::Tree;
use trame_core::model::{Enum, Library, Type};
use trame_ksy::import::import;

fn library(sources: &[&str], imports: &[&[usize]]) -> Library {
    Library {
        roots: sources
            .iter()
            .map(|source| import(source).unwrap())
            .collect(),
        imports: imports.iter().map(|of| of.to_vec()).collect(),
    }
}

fn alone(source: &str) -> Library {
    library(&[source], &[&[]])
}

/// A description named `t` with this after its `meta`.
fn hash(rest: &str) -> Hash {
    alone(&format!("meta:\n  id: t\n{rest}")).hash()
}

/// The hash of the type at a path, `root::nested`.
fn of(library: &Library, path: &str) -> Hash {
    let tree = Tree::new(library);
    let found = (0..tree.nodes().len()).find(|&ty| tree.path(ty) == path);
    Hashes::of(&tree).get(found.expect("no such type"))
}

/// A description with one thing changed, which is there once.
fn edit(source: &str, from: &str, to: &str) -> String {
    assert_eq!(source.matches(from).count(), 1, "`{from}` once");
    source.replacen(from, to, 1)
}

#[track_caller]
fn distinct<T: std::fmt::Display>(hashes: &[(T, Hash)]) {
    for (i, (first, hash)) in hashes.iter().enumerate() {
        for (second, other) in &hashes[i + 1..] {
            assert_ne!(hash, other, "{first} and {second}");
        }
    }
}

/// Every construct of the model that a description can write.
const BASE: &str = r#"meta:
  id: base
  endian: le
  encoding: UTF-8
params:
  - id: p
    type: u4
    enum: colours
seq:
  - id: magic
    contents: [1, 2]
  - id: n
    type: u4
  - id: m
    type: u4
  - id: kind
    type: u1
    enum: colours
    valid:
      in-enum: true
  - id: checked
    type: u2
    valid:
      eq: 11
  - id: between
    type: u2
    valid:
      min: 12
      max: 13
  - id: either
    type: u2
    valid:
      any-of: [14, 15]
  - id: other
    type: u2
    valid:
      expr: _ != 16
  - id: text
    type: str
    size: n
    terminator: 7
    pad-right: 8
    include: false
    consume: true
    eos-error: true
  - id: line
    terminator: 10
    include: false
    consume: true
    eos-error: true
  - id: zname
    type: strz
  - id: blob
    size: 4
    process: xor(9)
  - id: rest
    size-eos: true
    if: n > 1
  - id: list
    type: u1
    repeat: expr
    repeat-expr: m
  - id: child
    type: child(n)
    parent: _root
  - id: choice
    type:
      switch-on: kind
      cases:
        colours::red: u1
        3: child(1)
        _: u2
  - id: flags
    type: b5
  - id: sum
    type: u1
    valid:
      expr: _ == sizeof<child> + bitsizeof<b3> + [1.5, "a", true].size + (-n + ~m + (not true).to_i)
  - id: pick
    type: u1
    valid:
      expr: '(n > 0 ? n : m) + text.to_s("x").length + child.as<child>.x + line[0]'
instances:
  total:
    value: n * 17
    enum: colours
    if: n == 18
  far:
    pos: 19
    io: _root._io
    type: s2
types:
  child:
    params:
      - id: q
        type: u4
    seq:
      - id: x
        type: u1
enums:
  colours:
    1: red
    2: green
"#;

/// Edits of [`BASE`], each of one thing.
const EDITS: &[(&str, &str)] = &[
    // Parameters.
    ("- id: p\n", "- id: p2\n"),
    ("type: u4\n    enum: colours", "type: u2\n    enum: colours"),
    ("    type: u4\n    enum: colours\n", ""),
    ("type: u4\n    enum: colours\nseq", "type: u4\nseq"),
    ("seq:\n  - id: magic", "  - id: more\nseq:\n  - id: magic"),
    // Fields.
    ("- id: magic", "- id: magic2"),
    ("- id: magic\n    contents", "- contents"),
    ("contents: [1, 2]", "contents: [1, 3]"),
    ("- id: n\n    type: u4", "- id: n\n    type: u4be"),
    ("- id: n\n    type: u4", "- id: n\n    type: s4"),
    ("- id: n\n    type: u4", "- id: n\n    type: f4"),
    ("- id: n\n    type: u4", "- id: n\n    type: u8"),
    (
        "  - id: n\n    type: u4\n  - id: m\n    type: u4\n",
        "  - id: m\n    type: u4\n  - id: n\n    type: u4\n",
    ),
    (
        "enum: colours\n    valid:\n      in-enum: true",
        "valid:\n      in-enum: true",
    ),
    ("in-enum: true", "in-enum: false"),
    ("eq: 11", "eq: 21"),
    ("    valid:\n      eq: 11\n", ""),
    ("min: 12", "min: 22"),
    ("      min: 12\n", ""),
    ("max: 13", "max: 23"),
    ("      max: 13\n", ""),
    ("min: 12\n      max: 13", "min: 13\n      max: 12"),
    ("eq: 11", "min: 11"),
    ("eq: 11", "expr: 11"),
    ("eq: 11", "any-of: [11]"),
    ("any-of: [14, 15]", "any-of: [14]"),
    ("any-of: [14, 15]", "any-of: [15, 14]"),
    ("expr: _ != 16", "expr: _ != 26"),
    ("    valid:\n      expr: _ != 16\n", ""),
    ("type: str\n    size: n", "size: n"),
    (
        "type: str\n    size: n",
        "type: str\n    encoding: ASCII\n    size: n",
    ),
    ("    type: strz\n", "    type: strz\n    include: true\n"),
    (
        "    type: strz\n",
        "    type: strz\n    terminator: 0\n    include: true\n",
    ),
    ("size: n\n", "size: m\n"),
    ("size: n\n", "size-eos: true\n"),
    ("terminator: 7", "terminator: 17"),
    (
        "    terminator: 7\n    pad-right: 8\n    include: false\n    consume: true\n    \
         eos-error: true\n",
        "    pad-right: 8\n",
    ),
    ("pad-right: 8", "pad-right: 18"),
    ("    pad-right: 8\n", ""),
    (
        "pad-right: 8\n    include: false",
        "pad-right: 8\n    include: true",
    ),
    (
        "pad-right: 8\n    include: false\n    consume: true",
        "pad-right: 8\n    include: false\n    consume: false",
    ),
    (
        "consume: true\n    eos-error: true\n  - id: line",
        "consume: true\n    eos-error: false\n  - id: line",
    ),
    ("terminator: 10", "terminator: 11"),
    (
        "terminator: 10\n    include: false",
        "terminator: 10\n    include: true",
    ),
    (
        "terminator: 10\n    include: false\n    consume: true",
        "terminator: 10\n    include: false\n    consume: false",
    ),
    (
        "consume: true\n    eos-error: true\n  - id: zname",
        "consume: true\n    eos-error: false\n  - id: zname",
    ),
    ("terminator: 10\n", "terminator: 10\n    size: 4\n"),
    (
        "type: strz\n  - id: blob",
        "type: str\n    terminator: 0\n  - id: blob",
    ),
    ("process: xor(9)", "process: xor(29)"),
    ("process: xor(9)", "process: rol(9)"),
    ("process: xor(9)", "process: ror(9)"),
    ("process: xor(9)", "process: zlib"),
    ("process: xor(9)", "process: mine(9)"),
    ("process: xor(9)", "process: yours(9)"),
    ("process: xor(9)", "process: mine(29)"),
    ("process: xor(9)", "process: mine"),
    ("    process: xor(9)\n", ""),
    ("size-eos: true\n    if", "size: 30\n    if"),
    ("if: n > 1", "if: n > 31"),
    ("    if: n > 1\n", ""),
    (
        "repeat: expr\n    repeat-expr: m",
        "repeat: expr\n    repeat-expr: n",
    ),
    ("repeat: expr\n    repeat-expr: m", "repeat: eos"),
    (
        "repeat: expr\n    repeat-expr: m",
        "repeat: until\n    repeat-until: m",
    ),
    (
        "repeat: expr\n    repeat-expr: m",
        "repeat: until\n    repeat-until: _ == 0",
    ),
    ("    repeat: expr\n    repeat-expr: m\n", ""),
    ("type: child(n)", "type: child(m)"),
    ("type: child(n)", "type: child(n, m)"),
    ("parent: _root\n", "parent: _parent\n"),
    ("    parent: _root\n", ""),
    ("switch-on: kind", "switch-on: n"),
    ("colours::red: u1", "colours::green: u1"),
    ("colours::red: u1", "colours::red: s1"),
    ("3: child(1)", "4: child(1)"),
    ("3: child(1)", "3: child(2)"),
    ("_: u2", "5: u2"),
    ("        _: u2\n", ""),
    ("type: b5", "type: b6"),
    ("type: b5", "type: b5le"),
    // Expressions.
    ("sizeof<child> +", "bitsizeof<child> +"),
    ("sizeof<child> +", "sizeof<base> +"),
    ("sizeof<child> +", "sizeof<nowhere> +"),
    ("sizeof<child> +", "sizeof<u4> +"),
    ("bitsizeof<b3>", "bitsizeof<b4>"),
    ("[1.5, ", "[2.5, "),
    ("\"a\", true]", "\"b\", true]"),
    ("\"a\", true]", "\"a\", false]"),
    ("\"a\", true]", "\"a\", true, 1]"),
    ("].size", "].first"),
    ("-n + ~m", "~n + ~m"),
    ("-n + ~m", "-n + -m"),
    ("(not true)", "(-true)"),
    ("-n + ~m", "-n - ~m"),
    ("-n + ~m", "-n * ~m"),
    ("-n + ~m", "-n / ~m"),
    ("-n + ~m", "-n % ~m"),
    ("-n + ~m", "-n << ~m"),
    ("-n + ~m", "-n >> ~m"),
    ("-n + ~m", "-n & ~m"),
    ("-n + ~m", "-n | ~m"),
    ("-n + ~m", "-n ^ ~m"),
    ("-n + ~m", "-n == ~m"),
    ("-n + ~m", "-n != ~m"),
    ("-n + ~m", "-n < ~m"),
    ("-n + ~m", "-n <= ~m"),
    ("-n + ~m", "-n > ~m"),
    ("-n + ~m", "-n >= ~m"),
    ("-n + ~m", "-n and ~m"),
    ("-n + ~m", "-n or ~m"),
    ("(n > 0 ? n : m)", "(n > 0 ? m : n)"),
    ("to_s(\"x\")", "to_i(\"x\")"),
    ("to_s(\"x\")", "to_s(\"y\")"),
    ("to_s(\"x\")", "to_s()"),
    ("as<child>", "as<base>"),
    ("as<child>", "as<child[]>"),
    ("as<child>", "as<bytes>"),
    ("line[0]", "line[1]"),
    // Instances.
    ("  total:\n", "  sum_of:\n"),
    ("value: n * 17", "value: n * 27"),
    ("enum: colours\n    if: n == 18", "if: n == 18"),
    ("if: n == 18", "if: n == 28"),
    ("    if: n == 18\n", ""),
    ("pos: 19", "pos: 29"),
    ("    pos: 19\n", ""),
    ("io: _root._io", "io: _io"),
    ("    io: _root._io\n", ""),
    ("type: s2", "type: u2"),
    // Enums: what they give, not their names.
    ("1: red", "1: rouge"),
    ("2: green", "3: green"),
    ("    2: green\n", ""),
    // A type that is referred to changes what refers to it.
    ("- id: x\n        type: u1", "- id: x\n        type: s1"),
    ("- id: q\n        type: u4", "- id: q\n        type: u2"),
];

#[test]
fn what_is_changed_changes_the_hash() {
    let mut hashes = vec![("nothing".to_string(), alone(BASE).hash())];
    for (from, to) in EDITS {
        let edited = edit(BASE, from, to);
        hashes.push((format!("{from:?} -> {to:?}"), alone(&edited).hash()));
    }
    distinct(&hashes);
}

/// A hash names a structure in caches that outlive a process: the writing
/// behind it changes only on purpose, with its version.
#[test]
fn the_writing_of_a_type_is_frozen() {
    let small = hash("seq:\n  - id: a\n    type: u1\n");
    assert_eq!(
        small.to_string(),
        "a5459b140fa60918a16b765f16e8714a6df3e95559cc3c628f35be88b06bfd45"
    );
    assert_eq!(
        alone(BASE).hash().to_string(),
        "ab07163a7d6f642f01e010c2b777082cd44352ea721df97a6b04666370324031"
    );
    // Every parameter type, a byte order chosen by a value, and a cycle.
    let other = hash(
        "  endian:\n    switch-on: a\n    cases:\n      1: le\n      _: be\nparams:\n  \
         - {id: a, type: u4}\n  - {id: b, type: b3}\n  - {id: c, type: bool}\n  \
         - {id: d, type: str}\n  - {id: e, type: bytes}\n  - {id: f, type: struct}\n  \
         - {id: g, type: io}\n  - {id: h, type: any}\n  - {id: i, type: 't[]'}\n  \
         - {id: j, type: f8}\nseq:\n  - {id: k, type: s2}\n  - {id: l, type: more}\n\
         types:\n  more:\n    seq:\n      - {id: m, type: t}\n      - {id: o, type: more}\n",
    );
    assert_eq!(
        other.to_string(),
        "94ca372cb3e787141cb2e39cd668b4790ee6c3fdc7e870a4cb18258c93b9e970"
    );
}

#[test]
fn every_type_of_a_value_is_written_its_own_way() {
    let types = [
        "u4", "u4be", "s4", "f4", "u1", "b4", "bool", "str", "bytes", "struct", "io", "any", "one",
        "nowhere", "u4[]", "u4[][]", "str[]",
    ];
    let hashes: Vec<(&str, Hash)> = types
        .iter()
        .map(|ty| {
            let source = format!("params:\n  - {{id: p, type: '{ty}'}}\ntypes:\n  one: {{}}\n");
            (*ty, hash(&source))
        })
        .collect();
    distinct(&hashes);
}

#[test]
fn names_of_types_order_of_declarations_and_what_nothing_uses_do_not_count() {
    let base = alone(BASE).hash();
    let renamed = BASE
        .replace("child(", "kid(")
        .replace("<child>", "<kid>")
        .replace("\n  child:\n", "\n  kid:\n")
        .replace("colours", "hues")
        .replace("id: base", "id: other");
    assert_eq!(alone(&renamed).hash(), base);
    let edits = [
        ("    1: red\n    2: green\n", "    2: green\n    1: red\n"),
        ("types:\n  child:", "types:\n  unused: {}\n  child:"),
        ("enums:\n", "enums:\n  unused:\n    1: one\n"),
        // The order and encoding that are inherited, written where used.
        ("- id: n\n    type: u4", "- id: n\n    type: u4le"),
        ("type: str\n", "type: str\n    encoding: UTF-8\n"),
        ("type: b5", "type: b5be"),
        (
            "type: u4\n    enum: colours",
            "type: u4le\n    enum: colours",
        ),
    ];
    for (from, to) in edits {
        assert_eq!(alone(&edit(BASE, from, to)).hash(), base, "{from:?}");
    }
    let nested = |types: &str| hash(&format!("seq:\n  - {{id: a, type: one}}\ntypes:\n{types}"));
    let (one, two) = (
        "  one: {}\n",
        "  two:\n    seq:\n      - {id: b, type: u1}\n",
    );
    assert_eq!(
        nested(&format!("{one}{two}")),
        nested(&format!("{two}{one}"))
    );
}

#[test]
fn an_enum_with_a_label_for_two_values_keeps_its_order() {
    let values = |values: &str| {
        hash(&format!(
            "seq:\n  - {{id: a, type: u1, enum: e}}\nenums:\n  e: {{{values}}}\n"
        ))
    };
    // Which value `e::x` is depends on the order.
    assert_ne!(values("1: x, 2: x"), values("2: x, 1: x"));
    // So does the name of a value written twice.
    assert_ne!(values("1: x, 0x1: y"), values("0x1: y, 1: x"));
    assert_eq!(values("1: x, 0x1: y, 0: z"), values("0: z, 1: x, 0x1: y"));
}

#[test]
fn a_type_hashes_alike_wherever_it_stands() {
    let body = "seq:\n  - {id: a, type: u2le}\n  - {id: b, type: str, size: 2, encoding: ASCII}\n";
    let main = |rest: &str| {
        format!(
            "meta:\n  id: main\n{rest}seq:\n  - {{id: c, type: part}}\n\
             \x20 - {{id: d, type: u1, valid: {{expr: _ == sizeof<part>}}}}\n"
        )
    };
    let indented = body.replace('\n', "\n    ");
    let nested = alone(&format!("{}types:\n  part:\n    {indented}\n", main("")));
    let part = format!("meta:\n  id: part\n{body}");
    let imported = library(&[&main("  imports:\n    - part\n"), &part], &[&[1], &[]]);
    assert_eq!(imported.hash(), nested.hash());
    assert_eq!(of(&imported, "part"), of(&nested, "main::part"));
    // Without the import the name is that of nothing.
    let lost = library(&[&main(""), &part], &[&[], &[]]);
    assert_ne!(lost.hash(), nested.hash());
}

#[test]
fn a_child_is_told_apart_by_what_its_parent_holds() {
    let parent = |first: &str, second: &str| {
        hash(&format!(
            "seq:\n  - {{id: {first}, type: u1}}\n  - {{id: {second}, type: u1}}\n  \
             - {{id: child, type: child}}\ntypes:\n  child:\n    seq:\n      \
             - {{id: a, size: _parent.n}}\n"
        ))
    };
    assert_ne!(parent("n", "m"), parent("m", "n"));
}

/// `root::a::b`, where `b` reads a number whose order is chosen by the value
/// of `tag`, declared by the type named. `b` also holds a type of its own.
fn chosen(by: &str, label: u32, inner: &str) -> Library {
    let meta = |name: &str, indent: &str| {
        if name != by {
            return String::new();
        }
        format!(
            "{indent}meta:\n{indent}  endian:\n{indent}    switch-on: tag == e::x\n\
             {indent}    cases:\n{indent}      true: le\n{indent}      _: be\n"
        )
    };
    let declared = |name: &str, indent: &str| match name == by {
        true => format!("{indent}enums:\n{indent}  e:\n{indent}    {label}: x\n"),
        false => String::new(),
    };
    let root_meta = match by {
        "root" => meta("root", "").replacen("meta:\n", "meta:\n  id: root\n", 1),
        _ => "meta:\n  id: root\n".to_string(),
    };
    alone(&format!(
        "{root_meta}seq:\n  - {{id: a, type: a}}\n{root_enums}types:\n  a:\n{a_meta}    seq:\n      \
         - {{id: b, type: b}}\n{a_enums}    types:\n      b:\n{b_meta}        seq:\n          \
         - {{id: v, type: u2}}\n          - {{id: w, type: inner}}\n{b_enums}        types:\n          \
         inner:\n            seq:\n              - {{id: z, type: {inner}}}\n",
        root_enums = declared("root", ""),
        a_meta = meta("a", "    "),
        a_enums = declared("a", "    "),
        b_meta = meta("b", "        "),
        b_enums = declared("b", "        "),
    ))
}

#[test]
fn a_byte_order_chosen_by_a_value_is_written_with_where_it_is_chosen() {
    let b = |library: &Library| of(library, "root::a::b");
    let by = [("its own", "b"), ("one out", "a"), ("two out", "root")];
    let hashes = by.map(|(name, by)| (name, b(&chosen(by, 1, "u1"))));
    distinct(&hashes);
    // Its names are those of the type that declares it.
    for by in ["a", "root"] {
        assert_ne!(b(&chosen(by, 1, "u1")), b(&chosen(by, 2, "u1")), "{by}");
    }
    // An enum of the same name in the type that reads is not the one.
    let mut shadowed = chosen("a", 1, "u1");
    shadowed.roots[0].types[0].types[0].enums.push(Enum {
        id: "e".into(),
        values: vec![(7, "x".into())],
    });
    assert_eq!(b(&shadowed), b(&chosen("a", 1, "u1")));
    // What comes after it is looked up from the type that reads again.
    assert_ne!(b(&chosen("a", 1, "u1")), b(&chosen("a", 1, "s1")));
}

#[test]
fn a_type_that_declares_a_choice_of_order_chooses_whatever_it_reads() {
    let fields = "seq:\n  - {id: tag, type: u1}\n  - {id: v, type: u2le}\n";
    let choice = "  endian:\n    switch-on: tag\n    cases:\n      1: le\n";
    let with = |meta: &str| hash(&format!("{meta}{fields}"));
    distinct(&[
        ("none", with("")),
        ("one case", with(choice)),
        ("another", with(&choice.replace("1: le", "2: le"))),
        ("the other order", with(&choice.replace("1: le", "1: be"))),
    ]);
    // A fixed order that nothing takes does not count.
    assert_eq!(with("  endian: be\n"), with(""));
}

#[test]
fn a_number_with_no_fixed_order_is_written_by_its_kind_and_width() {
    let choice = "  endian:\n    switch-on: 1\n    cases:\n      1: le\n";
    let mut hashes = Vec::new();
    for meta in ["", choice] {
        for ty in ["u2", "u4", "u8", "s4", "f4", "u4le", "u4be"] {
            let source = format!("{meta}seq:\n  - {{id: v, type: {ty}}}\n");
            hashes.push((format!("{ty} under {meta:?}"), hash(&source)));
        }
    }
    distinct(&hashes);
}

#[test]
fn what_is_inherited_counts_where_it_is_used() {
    let inner = |meta: &str, field: &str| {
        hash(&format!(
            "{meta}seq:\n  - {{id: a, type: one}}\ntypes:\n  one:\n    seq:\n      - {field}\n"
        ))
    };
    let (bits, text) = ("{id: b, type: b3}", "{id: s, type: str, size: 1}");
    let little = "  bit-endian: le\n";
    assert_ne!(inner(little, bits), inner("", bits));
    assert_eq!(inner(little, bits), inner("", "{id: b, type: b3le}"));
    let ascii = "  encoding: ASCII\n";
    let said = "{id: s, type: str, size: 1, encoding: ASCII}";
    assert_ne!(inner(ascii, text), inner("", text));
    assert_eq!(inner(ascii, text), inner("", said));
    assert_eq!(inner("  encoding: UTF-8\n", said), inner("", said));
}

/// A description whose types refer to each other: each given as its name
/// and its fields.
fn graph(types: &[(&str, &str)]) -> Library {
    let mut source = "meta:\n  id: root\ntypes:\n".to_string();
    for (name, fields) in types {
        source.push_str(&format!("  {name}:\n    seq:\n"));
        for field in fields.split(';') {
            source.push_str(&format!("      - {{{field}}}\n"));
        }
    }
    alone(&source)
}

/// A ring of three types, of which only the targets and `c`'s number differ.
fn ring(last: &str) -> [Hash; 3] {
    let next =
        |ty: &str, number: &str| format!("id: x, type: {number};id: next, type: {ty}, if: x != 0");
    let library = graph(&[
        ("a", &next("b", "u1")),
        ("b", &next("c", "u1")),
        ("c", &next("a", last)),
    ]);
    ["root::a", "root::b", "root::c"].map(|ty| of(&library, ty))
}

#[test]
fn types_in_a_cycle_are_hashed_by_the_shape_of_the_cycle() {
    let [a, b, c] = ring("u1");
    assert_eq!((b, c), (a, a));
    let other = ring("s1");
    distinct(&[
        ("same", a),
        ("a", other[0]),
        ("b", other[1]),
        ("c", other[2]),
    ]);

    // A type that holds itself, and two that hold each other: whatever
    // their names, and in whatever library.
    let alike = "id: x, type: u1;id: next, type: me, if: x != 0";
    let holds_itself = graph(&[("me", alike)]);
    let me = of(&holds_itself, "root::me");
    let elsewhere = graph(&[
        ("other", "id: y, type: u4be"),
        ("you", &alike.replace("me,", "you,")),
    ]);
    assert_eq!(of(&elsewhere, "root::you"), me);
    let pair = graph(&[("me", &alike.replace("me,", "it,")), ("it", alike)]);
    assert_eq!(of(&pair, "root::me"), of(&pair, "root::it"));
    // One that holds a type that holds itself is outside the cycle, and is
    // written otherwise.
    let it = alike.replace("me,", "it,");
    let holder = graph(&[("it", &it), ("me", &it)]);
    assert_eq!(of(&holder, "root::it"), me);
    assert_ne!(of(&holder, "root::me"), me);
}

#[test]
fn inside_a_cycle_a_type_is_the_number_it_was_reached_by() {
    let (b, c) = ("id: p, type: a", "id: q, type: a;id: r, type: u1");
    let first = |fields: &str| {
        let library = graph(&[("a", fields), ("b", b), ("c", c)]);
        of(&library, "root::a")
    };
    distinct(&[
        ("b c", first("id: x, type: b;id: y, type: c")),
        ("c b", first("id: x, type: c;id: y, type: b")),
        ("b b", first("id: x, type: b;id: y, type: b")),
        ("a b", first("id: x, type: a;id: y, type: b")),
        ("b a", first("id: x, type: b;id: y, type: a")),
    ]);
}

#[test]
fn a_type_hashes_alike_whoever_else_refers_to_it() {
    let leaf = "id: x, type: u1";
    let held = "id: l, type: leaf";
    let alone = graph(&[("one", held), ("leaf", leaf)]);
    let shared = graph(&[
        ("all", "id: a, type: one;id: b, type: two"),
        ("one", held),
        ("two", "id: m, type: leaf;id: n, type: one"),
        ("leaf", leaf),
    ]);
    for ty in ["root::one", "root::leaf"] {
        assert_eq!(of(&alone, ty), of(&shared, ty), "{ty}");
    }
}

#[test]
fn a_name_that_names_nothing_is_written_as_it_is() {
    let fields = [
        "id: a, type: nowhere",
        "id: a, type: elsewhere",
        "id: a, type: no::where",
        "id: a, type: u1, enum: nothing",
        "id: a, type: u1, enum: nothing_else",
        "id: a, size: 'nothing::x'",
        "id: a, size: 'nothing::y'",
        "id: a, size: 'other::x'",
        "id: a, size: 'x.as<nothing>'",
        "id: a, size: 'x.as<other>'",
        "id: a, size: 'x.as<nothing[]>'",
        "id: a, size: 'sizeof<nothing>'",
        "id: a, size: 'sizeof<other>'",
    ];
    let hashes = fields.map(|field| (field, hash(&format!("seq:\n  - {{{field}}}\n"))));
    distinct(&hashes);
}

#[test]
fn a_built_in_name_in_sizeof_or_a_cast_is_not_a_type_of_that_name() {
    let with = |size: &str| {
        let names = [
            "u1", "u4", "b3", "b5", "b3le", "b3be", "bool", "str", "bytes", "struct", "io", "any",
            "one", "two",
        ];
        let types: String = names
            .iter()
            .map(|name| format!("  {name}: {{}}\n"))
            .collect();
        hash(&format!(
            "seq:\n  - {{id: a, size: '{size}'}}\ntypes:\n{types}"
        ))
    };
    let sizes = [
        "sizeof<u1>",
        "sizeof<u4>",
        "sizeof<b3>",
        "sizeof<b5>",
        "sizeof<b3le>",
        "sizeof<b3be>",
        "x.as<u1>",
        "x.as<u4>",
        "x.as<b3>",
        "x.as<bool>",
        "x.as<str>",
        "x.as<bytes>",
        "x.as<struct>",
        "x.as<io>",
        "x.as<any>",
        "x.as<u1[]>",
        "x.as<u4[]>",
    ];
    distinct(&sizes.map(|size| (size, with(size))));
    // Types of one shape are one, by whatever name.
    for [one, two] in [
        ["sizeof<one>", "sizeof<two>"],
        ["x.as<one>", "x.as<two>"],
        ["x.as<one[]>", "x.as<two[]>"],
    ] {
        assert_eq!(with(one), with(two), "{one}");
    }
    assert_ne!(with("x.as<one>"), with("x.as<one[]>"));
    // `sizeof` knows no `str`: there it is the type.
    assert_eq!(with("sizeof<str>"), with("sizeof<one>"));
}

/// `count` types in one description, each holding the next; the last holds
/// `end`.
fn chain(count: usize, end: &str) -> Library {
    let mut source = "meta:\n  id: root\nseq:\n  - {id: a, type: t0}\ntypes:\n".to_string();
    for i in 0..count {
        let next = match i + 1 {
            next if next == count => end.to_string(),
            next => format!("t{next}"),
        };
        source.push_str(&format!(
            "  t{i}:\n    seq:\n      - {{id: a, type: {next}}}\n"
        ));
    }
    alone(&source)
}

#[test]
fn a_long_chain_and_a_wide_ring_are_hashed_in_time() {
    let chain_of = |end: &str| chain(5_000, end).hash();
    assert_ne!(chain_of("u1"), chain_of("s1"));
    let ring = chain(300, "t0");
    let tree = Tree::new(&ring);
    let hashes = Hashes::of(&tree);
    assert!((2..=300).all(|ty| hashes.get(ty) == hashes.get(1)));
    assert_ne!(hashes.get(0), hashes.get(1));
}

#[test]
fn a_type_with_nothing_in_it_is_one_hash() {
    let empty = Library::alone(Type::default());
    assert_eq!(empty.hash(), hash(""));
}
