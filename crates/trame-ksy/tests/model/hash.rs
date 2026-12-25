//! The content hashes of the types of a structure.

use std::collections::BTreeMap;

use trame_core::hash::Hash;
use trame_core::model::hash::Hashes;
use trame_core::model::tree::Tree;
use trame_core::model::{Enum, Library, Type};
use trame_testing::lowering::{libraries, library, numbered};
use trame_testing::tables::table;

/// The hash of a description named `t` with this in it.
fn hash(rest: &str) -> Hash {
    library(&format!("meta: {{id: t}}\n{rest}\n")).hash()
}

/// The hash of the type at a path, `root::nested`.
fn of(library: &Library, path: &str) -> Hash {
    let tree = Tree::new(library);
    let found = (0..tree.nodes().len()).find(|&ty| tree.path(ty) == path);
    Hashes::of(&tree).get(found.expect("no such type"))
}

#[track_caller]
fn distinct(hashes: impl IntoIterator<Item = (String, Hash)>) {
    let mut seen = BTreeMap::new();
    for (name, hash) in hashes {
        if let Some(other) = seen.insert(hash.to_string(), name.clone()) {
            panic!("{name} hashes as {other}");
        }
    }
}

/// Holds, of each line, that what is between `|` hashes alike when the line
/// starts with `same`, and otherwise when it starts with `other`. What is
/// there stands for the `$` of the source.
#[track_caller]
fn compared(source: &str, lines: &str) {
    table(lines, |cells| {
        let hashes: Vec<Hash> = cells[0]
            .split(" | ")
            .map(|part| library(&source.replace('$', part.trim())).hash())
            .collect();
        let pairs = || {
            hashes
                .iter()
                .enumerate()
                .flat_map(|(at, one)| hashes[at + 1..].iter().map(move |other| one == other))
        };
        match (pairs().all(|same| same), pairs().any(|same| same)) {
            (true, _) => "same".into(),
            (_, false) => "other".into(),
            _ => "some the same".into(),
        }
    });
}

/// Every construct of the model that a description can write.
const BASE: &str = r#"
meta: {id: base, endian: le, encoding: UTF-8}
params: [{id: p, type: u4, enum: colours}]
seq:
  - {id: magic, contents: [1, 2]}
  - {id: n, type: u4}
  - {id: m, type: u4}
  - {id: kind, type: u1, enum: colours, valid: {in-enum: true}}
  - {id: checked, type: u2, valid: {eq: 11}}
  - {id: between, type: u2, valid: {min: 12, max: 13}}
  - {id: either, type: u2, valid: {any-of: [14, 15]}}
  - {id: other, type: u2, valid: {expr: _ != 16}}
  - {id: text, type: str, size: n, terminator: 7, pad-right: 8, include: false, consume: true, eos-error: true}
  - {id: line, terminator: 10, include: false, consume: true, eos-error: true}
  - {id: zname, type: strz}
  - {id: blob, size: 4, process: xor(9)}
  - {id: rest, size-eos: true, if: n > 1}
  - {id: list, type: u1, repeat: expr, repeat-expr: m}
  - {id: child, type: child(n), parent: _root}
  - {id: choice, type: {switch-on: kind, cases: {'colours::red': u1, 3: child(1), _: u2}}}
  - {id: flags, type: b5}
  - {id: sum, type: u1, valid: {expr: '_ == sizeof<child> + bitsizeof<b3> + [1.5, "a", true].size + (-n + ~m + (not true).to_i)'}}
  - {id: pick, type: u1, valid: {expr: '(n > 0 ? n : m) + text.to_s("x").length + child.as<child>.x + line[0]'}}
instances:
  total: {value: n * 17, enum: colours, if: n == 18}
  far: {pos: 19, io: _root._io, type: s2}
types: {child: {params: [{id: q, type: u4}], seq: [{id: x, type: u1}]}}
enums: {colours: {1: red, 2: green}}
"#;

/// What is there once in [`BASE`], and what is written there in its place,
/// between `||`: each is another structure.
const EDITS: &str = r#"
    {id: p, type: u4, enum: colours} => {id: p2, type: u4, enum: colours} || {id: p, type: u2, enum: colours}
    => {id: p} || {id: p, type: u4} || {id: p, type: u4, enum: colours}, {id: more}
    id: magic, contents: [1, 2] => id: magic2, contents: [1, 2] || contents: [1, 2] || id: magic, contents: [1, 3]
    {id: n, type: u4} => {id: n, type: u4be} || {id: n, type: s4} || {id: n, type: f4} || {id: n, type: u8}
    enum: colours, valid: {in-enum: true} => valid: {in-enum: true} || enum: colours, valid: {in-enum: false}
    , valid: {eq: 11} => || , valid: {eq: 21} || , valid: {min: 11} || , valid: {expr: 11} || , valid: {any-of: [11]}
    min: 12, max: 13 => min: 22, max: 13 || max: 13 || min: 12, max: 23 || min: 12 || min: 13, max: 12
    any-of: [14, 15] => any-of: [14] || any-of: [15, 14]
    , valid: {expr: _ != 16} => || , valid: {expr: _ != 26}
    type: str, size: n, terminator: 7 => size: n, terminator: 7 || type: str, encoding: ASCII, size: n, terminator: 7
    => type: str, size: m, terminator: 7 || type: str, size-eos: true, terminator: 7 || type: str, size: n, terminator: 17
    type: strz => type: strz, include: true || type: strz, terminator: 0, include: true || type: str, terminator: 0
    terminator: 7, pad-right: 8, include: false, consume: true, eos-error: true => pad-right: 8
    => terminator: 7, pad-right: 18 || terminator: 7 || terminator: 7, pad-right: 8, include: true
    => terminator: 7, pad-right: 8, consume: false || terminator: 7, pad-right: 8, eos-error: false
    terminator: 10, include: false, consume: true, eos-error: true => terminator: 11 || terminator: 10, include: true
    => terminator: 10, consume: false || terminator: 10, eos-error: false || terminator: 10, size: 4
    , process: xor(9) => || , process: xor(29) || , process: rol(9) || , process: ror(9) || , process: zlib
    => , process: mine(9) || , process: yours(9) || , process: mine(29) || , process: mine
    size-eos: true, if: n > 1 => size: 30, if: n > 1 || size-eos: true, if: n > 31 || size-eos: true
    , repeat: expr, repeat-expr: m => || , repeat: expr, repeat-expr: n || , repeat: eos
    => , repeat: until, repeat-until: m || , repeat: until, repeat-until: _ == 0
    child(n), parent: _root => child(m), parent: _root || 'child(n, m)', parent: _root || child(n), parent: _parent || child(n)
    switch-on: kind => switch-on: n
    'colours::red': u1 => 'colours::green': u1 || 'colours::red': s1
    3: child(1), _: u2 => 4: child(1), _: u2 || 3: child(2), _: u2 || 3: child(1), 5: u2 || 3: child(1)
    type: b5 => type: b6 || type: b5le
    == sizeof<child> => == bitsizeof<child> || == sizeof<base> || == sizeof<nowhere> || == sizeof<u4>
    bitsizeof<b3> => bitsizeof<b4>
    [1.5, "a", true].size => [2.5, "a", true].size || [1.5, "b", true].size || [1.5, "a", false].size
    => [1.5, "a", true, 1].size || [1.5, "a", true].first
    not true => -true
    -n + ~m => ~n + ~m || -n + -m || -n - ~m || -n * ~m || -n / ~m || -n % ~m || -n << ~m || -n >> ~m || -n & ~m
    => -n | ~m || -n ^ ~m || -n == ~m || -n != ~m || -n < ~m || -n <= ~m || -n > ~m || -n >= ~m || -n and ~m || -n or ~m
    ? n : m => ? m : n
    to_s("x") => to_i("x") || to_s("y") || to_s()
    as<child> => as<base> || as<child[]> || as<bytes>
    line[0] => line[1]
    total: => sum_of:
    value: n * 17, enum: colours, if: n == 18 => value: n * 27, enum: colours, if: n == 18 || value: n * 17, if: n == 18
    => value: n * 17, enum: colours, if: n == 28 || value: n * 17, enum: colours
    pos: 19, io: _root._io, type: s2 => pos: 29, io: _root._io, type: s2 || io: _root._io, type: s2 || pos: 19, io: _io, type: s2
    => pos: 19, type: s2 || pos: 19, io: _root._io, type: u2
    # Enums: what they give, not their names.
    1: red, 2: green => 1: rouge, 2: green || 1: red, 3: green || 1: red
    # A type that is referred to changes what refers to it.
    {id: q, type: u4}], seq: [{id: x, type: u1} => {id: q, type: u4}], seq: [{id: x, type: s1} || {id: q, type: u2}], seq: [{id: x, type: u1}
    # The order of two fields.
    {id: n, type: u4}@- {id: m, type: u4} => {id: m, type: u4}@- {id: n, type: u4}
"#;

#[test]
fn what_is_changed_changes_the_hash() {
    let mut hashes = vec![("nothing".to_string(), library(BASE).hash())];
    let mut there = "";
    for line in EDITS
        .trim()
        .lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#'))
    {
        let (from, to) = line.split_once("=>").unwrap();
        if !from.is_empty() {
            there = from.trim();
        }
        let written = |part: &str| part.trim().replace('@', "\n  ");
        assert_eq!(BASE.matches(&written(there)).count(), 1, "`{there}` once");
        for to in to.split("||").map(str::trim) {
            let edited = BASE.replacen(&written(there), &written(to), 1);
            hashes.push((format!("{there} => {to}"), library(&edited).hash()));
        }
    }
    assert_eq!(hashes.len(), 132);
    distinct(hashes);
}

/// A hash names a structure in caches that outlive a process: the writing
/// behind it changes only on purpose, with its version.
#[test]
fn the_writing_of_a_type_is_frozen() {
    // Every parameter type, a byte order chosen by a value, and a cycle.
    let every = "
meta: {id: t, endian: {switch-on: a, cases: {1: le, _: be}}}
params: [{id: a, type: u4}, {id: b, type: b3}, {id: c, type: bool}, {id: d, type: str}, {id: e, type: bytes}, {id: f, type: struct}, \
         {id: g, type: io}, {id: h, type: any}, {id: i, type: 't[]'}, {id: j, type: f8}]
seq: [{id: k, type: s2}, {id: l, type: more}]
types: {more: {seq: [{id: m, type: t}, {id: o, type: more}]}}
";
    for (source, expected) in [
        (
            "{meta: {id: t}, seq: [{id: a, type: u1}]}",
            "a5459b140fa60918a16b765f16e8714a6df3e95559cc3c628f35be88b06bfd45",
        ),
        (
            BASE,
            "ab07163a7d6f642f01e010c2b777082cd44352ea721df97a6b04666370324031",
        ),
        (
            every,
            "94ca372cb3e787141cb2e39cd668b4790ee6c3fdc7e870a4cb18258c93b9e970",
        ),
    ] {
        assert_eq!(library(source).hash().to_string(), expected);
    }
    assert_eq!(Library::alone(Type::default()).hash(), hash(""));
}

#[test]
fn every_name_that_a_type_uses_is_written_its_own_way() {
    let each = |source: &str, parts: &str| {
        let hashed = |part: &str| (part.to_string(), hash(&source.replace('$', part)));
        distinct(parts.split(" | ").map(hashed));
    };
    each(
        "params: [{id: p, type: '$'}]\ntypes: {one: {}}",
        "u4 | u4be | s4 | f4 | u1 | b4 | bool | str | bytes | struct | io | any | one | nowhere | u4[] | u4[][] | str[]",
    );
    // A name that names nothing is written as it is.
    each(
        "seq: [{id: a, $}]",
        "type: nowhere | type: elsewhere | type: 'no::where' | type: u1, enum: nothing | type: u1, enum: nothing_else | \
         size: 'nothing::x' | size: 'nothing::y' | size: 'other::x' | size: x.as<nothing> | size: x.as<other> | \
         size: 'x.as<nothing[]>' | size: sizeof<nothing> | size: sizeof<other>",
    );
    // A built-in name in `sizeof` or a cast is not a type of that name.
    let named = |names: &str| {
        names
            .split(' ')
            .map(|name| format!("  {name}: {{}}\n"))
            .collect::<String>()
    };
    let types = named("u1 u4 b3 b5 b3le b3be bool str bytes struct io any one two");
    let source = format!("seq: [{{id: a, size: '$'}}]\ntypes:\n{types}");
    each(
        &source,
        "sizeof<u1> | sizeof<u4> | sizeof<b3> | sizeof<b5> | sizeof<b3le> | sizeof<b3be> | x.as<u1> | x.as<u4> | x.as<b3> | x.as<bool> | \
         x.as<str> | x.as<bytes> | x.as<struct> | x.as<io> | x.as<any> | x.as<u1[]> | x.as<u4[]> | x.as<one> | x.as<one[]> | sizeof<one>",
    );
    // Types of one shape are one, by whatever name. `sizeof` knows no `str`:
    // there it is the type.
    compared(
        &format!("meta: {{id: t}}\n{source}"),
        "
        sizeof<one> | sizeof<two> | sizeof<str> => same
        x.as<one> | x.as<two> => same
        x.as<one[]> | x.as<two[]> => same
        ",
    );
    // A number with no fixed order is written by its kind and its width.
    let numbers = "u2 | u4 | u8 | s4 | f4 | u4le | u4be";
    each("seq: [{id: v, type: $}]", numbers);
    let choice = |ty: &str| {
        library(&format!(
            "{{meta: {{id: t, endian: {{switch-on: 1, cases: {{1: le}}}}}}, seq: [{{id: v, type: {ty}}}]}}"
        ))
    };
    distinct(
        numbers
            .split(" | ")
            .map(|ty| (ty.to_string(), choice(ty).hash())),
    );
}

#[test]
fn what_two_descriptions_say_otherwise_is_the_same_type() {
    // The names of types and of enums do not count, nor the order that they
    // are declared in, nor what nothing uses.
    let base = library(BASE).hash();
    let renamed = BASE
        .replace("child(", "kid(")
        .replace("<child>", "<kid>")
        .replace("{child:", "{kid:");
    let renamed = renamed
        .replace("colours", "hues")
        .replace("id: base", "id: other");
    assert_eq!(library(&renamed).hash(), base);
    // The order and the encoding that are inherited may be written.
    for (from, to) in [
        ("{1: red, 2: green}", "{2: green, 1: red}"),
        ("types: {child:", "types: {unused: {}, child:"),
        ("enums: {", "enums: {unused: {1: one}, "),
        ("{id: n, type: u4}", "{id: n, type: u4le}"),
        ("type: str,", "type: str, encoding: UTF-8,"),
        ("type: b5", "type: b5be"),
        ("type: u4, enum", "type: u4le, enum"),
    ] {
        assert_eq!(BASE.matches(from).count(), 1, "`{from}` once");
        assert_eq!(library(&BASE.replace(from, to)).hash(), base, "{from}");
    }
    // Which value `e::x` is depends on the order of two that have a label. So
    // does the name of a value written twice.
    compared(
        "{meta: {id: t}, seq: [{id: a, type: u1, enum: e}], enums: {e: {$}}}",
        "
        1: x, 2: x | 2: x, 1: x => other
        1: x, 0x1: y | 0x1: y, 1: x => other
        1: x, 0x1: y, 0: z | 0: z, 1: x, 0x1: y => same
        ",
    );
    // What is inherited counts where it is used.
    compared(
        "{meta: {id: t$",
        "
        , bit-endian: le}, seq: [{id: a, type: one}], types: {one: {seq: [{id: b, type: b3}]}}} | }, seq: [{id: a, type: one}], types: {one: {seq: [{id: b, type: b3le}]}}} => same
        , bit-endian: le}, seq: [{id: a, type: one}], types: {one: {seq: [{id: b, type: b3}]}}} | }, seq: [{id: a, type: one}], types: {one: {seq: [{id: b, type: b3}]}}} => other
        , encoding: ASCII}, seq: [{id: b, type: str, size: 1}]} | }, seq: [{id: b, type: str, size: 1, encoding: ASCII}]} | , encoding: UTF-8}, seq: [{id: b, type: str, size: 1, encoding: ASCII}]} => same
        , encoding: ASCII}, seq: [{id: b, type: str, size: 1}]} | }, seq: [{id: b, type: str, size: 1}]} => other
        # A type that declares a choice of order chooses whatever it reads. A
        # fixed order that nothing takes does not count.
        }, seq: [{id: v, type: u2le}]} | , endian: be}, seq: [{id: v, type: u2le}]} => same
        }, seq: [{id: v, type: u2le}]} | , endian: {switch-on: 1, cases: {1: le}}}, seq: [{id: v, type: u2le}]} | , endian: {switch-on: 1, cases: {2: le}}}, seq: [{id: v, type: u2le}]} | , endian: {switch-on: 1, cases: {1: be}}}, seq: [{id: v, type: u2le}]} => other
        # A child is told apart by what its parent holds.
        }, seq: [{id: n, type: u1}, {id: m, type: u1}, {id: c, type: c}], types: {c: {seq: [{id: a, size: _parent.n}]}}} | }, seq: [{id: m, type: u1}, {id: n, type: u1}, {id: c, type: c}], types: {c: {seq: [{id: a, size: _parent.n}]}}} => other
        ",
    );
}

#[test]
fn a_string_with_values_inside_is_hashed_by_what_it_says() {
    compared(
        "{meta: {id: t}, instances: {shown: {value: '$'}}}",
        r#"
        # Another text, another value, another order, a part less.
        f"a{count}b" | f"A{count}b" | f"a{count}c" | f"a{total}b" | f"a{count + 0}b" | f"{count}ab" | f"ab{count}" => other
        f"a{count}b" | f"a{count}" | f"{count}b" | f"a{count}b{count}" | f"a{f"{count}"}b" => other
        # A value written as a string is text: the same tree, the same hash.
        f"a{count}b" | f"a{ count }b" => same
        f"a{"b"}" | f"ab" => same
        # A string with no value inside is not the plain string, nor the name.
        f"ab" | "ab" => other
        f"{count}" | count => other
        f"" | "" => other
        f"{[a]}" | [a] => other
        f"{a}{b}" | [a, b] => other
        "#,
    );
}

#[test]
fn a_type_hashes_alike_wherever_it_stands() {
    let main = "meta: {id: main, imports: [part]}\nseq: [{id: c, type: part}, {id: d, type: u1, valid: {expr: _ == sizeof<part>}}]\n";
    let body = "seq: [{id: a, type: u2le}, {id: b, type: str, size: 2, encoding: ASCII}]";
    let alone = main.replace(", imports: [part]", "");
    let nested = library(&format!("{alone}types: {{part: {{{body}}}}}\n"));
    let part = format!("meta: {{id: part}}\n{body}\n");
    let imported = libraries(&[main, &part], &[&[1], &[]]);
    assert_eq!(imported.hash(), nested.hash());
    assert_eq!(of(&imported, "part"), of(&nested, "main::part"));
    // Without the import the name is that of nothing.
    assert_ne!(
        libraries(&[&alone, &part], &[&[], &[]]).hash(),
        nested.hash()
    );
}

/// `root::a::b`, where `b` reads a number whose order is chosen by the value
/// of `tag`, declared by the type named. `b` also holds a type of its own.
fn chosen(by: &str, label: u32, inner: &str) -> Library {
    let choice = "endian: {switch-on: 'tag == e::x', cases: {true: le, _: be}}";
    let declared = |name: &str| match name == by {
        true => format!("meta: {{{choice}}}, enums: {{e: {{{label}: x}}}}, "),
        false => String::new(),
    };
    let root = declared("root").replace("meta: {", "");
    let root = if root.is_empty() {
        "}, ".to_string()
    } else {
        format!(", {root}")
    };
    let source = format!(
        "{{meta: {{id: root{root}seq: [{{id: a, type: a}}], types: {{a: {{{}seq: [{{id: b, type: b}}], types: {{b: {{{}seq: \
         [{{id: v, type: u2}}, {{id: w, type: inner}}], types: {{inner: {{seq: [{{id: z, type: {inner}}}]}}}}}}}}}}}}}}",
        declared("a"),
        declared("b"),
    );
    library(&source)
}

#[test]
fn a_byte_order_chosen_by_a_value_is_written_with_where_it_is_chosen() {
    let b = |library: &Library| of(library, "root::a::b");
    distinct(["b", "a", "root"].map(|by| (by.to_string(), b(&chosen(by, 1, "u1")))));
    // Its names are those of the type that declares it.
    for by in ["a", "root"] {
        assert_ne!(b(&chosen(by, 1, "u1")), b(&chosen(by, 2, "u1")), "{by}");
    }
    // An enum of the same name in the type that reads is not the one.
    let mut shadowed = chosen("a", 1, "u1");
    let values = vec![(7, "x".into())];
    shadowed.roots[0].types[0].types[0].enums.push(Enum {
        id: "e".into(),
        values,
    });
    assert_eq!(b(&shadowed), b(&chosen("a", 1, "u1")));
    // What comes after it is looked up from the type that reads again.
    assert_ne!(b(&chosen("a", 1, "u1")), b(&chosen("a", 1, "s1")));
}

/// Types that refer to each other: each line is a name and its fields.
fn graph(types: &str) -> Library {
    let line = |line: &str| {
        let (name, fields) = line.trim().split_once(": ").unwrap();
        format!("  {name}: {{seq: [{fields}]}}\n")
    };
    let types: String = types.trim().lines().map(line).collect();
    library(&format!("meta: {{id: root}}\ntypes:\n{types}"))
}

#[test]
fn types_in_a_cycle_are_hashed_by_the_shape_of_the_cycle() {
    // A ring of three types, of which only the targets and the number of the
    // last one differ.
    let ring = |last: &str| {
        let source = "
            a: {id: x, type: u1}, {id: next, type: b, if: x != 0}
            b: {id: x, type: u1}, {id: next, type: c, if: x != 0}
            c: {id: x, type: LAST}, {id: next, type: a, if: x != 0}
        ";
        let library = graph(&source.replace("LAST", last));
        ["root::a", "root::b", "root::c"].map(|ty| of(&library, ty))
    };
    let [a, b, c] = ring("u1");
    assert_eq!((b, c), (a, a));
    distinct(
        [a].into_iter()
            .chain(ring("s1"))
            .enumerate()
            .map(|(at, hash)| (at.to_string(), hash)),
    );
    // A type that holds itself, and two that hold each other: whatever their
    // names, and in whatever library.
    let me = of(
        &graph("me: {id: x, type: u1}, {id: next, type: me, if: x != 0}"),
        "root::me",
    );
    let you = graph(
        "other: {id: y, type: u4be}\nyou: {id: x, type: u1}, {id: next, type: you, if: x != 0}",
    );
    assert_eq!(of(&you, "root::you"), me);
    let pair = graph(
        "me: {id: x, type: u1}, {id: next, type: it, if: x != 0}\nit: {id: x, type: u1}, {id: next, type: me, if: x != 0}",
    );
    assert_eq!(of(&pair, "root::me"), of(&pair, "root::it"));
    // One that holds a type that holds itself is outside the cycle, and is
    // written otherwise.
    let holder = graph(
        "me: {id: x, type: u1}, {id: next, type: it, if: x != 0}\nit: {id: x, type: u1}, {id: next, type: it, if: x != 0}",
    );
    assert_eq!(of(&holder, "root::it"), me);
    assert_ne!(of(&holder, "root::me"), me);
    // Inside a cycle a type is the number it was reached by.
    let first = |fields: &str| {
        let [x, y] = fields.split(' ').collect::<Vec<_>>()[..] else {
            panic!("two types")
        };
        let library = graph(&format!(
            "a: {{id: x, type: {x}}}, {{id: y, type: {y}}}\nb: {{id: p, type: a}}\nc: {{id: q, type: a}}, {{id: r, type: u1}}"
        ));
        (fields.to_string(), of(&library, "root::a"))
    };
    distinct(["b c", "c b", "b b", "a b", "b a"].map(first));
    // A type hashes alike whoever else refers to it.
    let alone = graph("one: {id: l, type: leaf}\nleaf: {id: x, type: u1}");
    let shared = graph(
        "
        all: {id: a, type: one}, {id: b, type: two}
        one: {id: l, type: leaf}
        two: {id: m, type: leaf}, {id: n, type: one}
        leaf: {id: x, type: u1}
        ",
    );
    for ty in ["root::one", "root::leaf"] {
        assert_eq!(of(&alone, ty), of(&shared, ty), "{ty}");
    }
}

#[test]
fn a_long_chain_and_a_wide_ring_are_hashed_in_time() {
    // Types in one description, each holding the next; the last holds this.
    let chain = |count: usize, end: &str| {
        let types = numbered(0..count - 1, "", "  t#: {seq: [{id: a, type: t#+}]}\n");
        library(&format!(
            "meta: {{id: root}}\nseq: [{{id: a, type: t0}}]\ntypes:\n{types}  t{}: {{seq: [{{id: a, type: {end}}}]}}\n",
            count - 1
        ))
    };
    assert_ne!(chain(5_000, "u1").hash(), chain(5_000, "s1").hash());
    let ring = chain(300, "t0");
    let tree = Tree::new(&ring);
    let hashes = Hashes::of(&tree);
    assert!((2..=300).all(|ty| hashes.get(ty) == hashes.get(1)));
    assert_ne!(hashes.get(0), hashes.get(1));
}
