//! Types that a description names and does not define (`ks-opaque-types`):
//! what the model says of them, how a field of one is lowered, what the rest
//! of the description may ask of what was found, and what stays refused. The
//! plans are run by the reference engine.

use trame_core::found::Found;
use trame_core::json::{Unwritten, json};
use trame_core::lower::Reading;
use trame_core::model::hash::Hashes;
use trame_core::model::store::{parse, to_bytes};
use trame_core::model::tree::Tree;
use trame_core::plan::{self, Functions, MAX_ARGS, Span};
use trame_ksy::import::import;
use trame_testing::lowering::{
    computes, libraries, library, lowered, made, refused, unread, worked_out,
};
use trame_testing::tables::{bytes, table};

/// A description whose first type is `t`, little-endian, that may name types
/// which nothing defines.
const OPAQUE: &str = "{meta: {id: t, endian: le, encoding: ASCII, ks-opaque-types: true}, $}\n";

fn described(rest: &str) -> String {
    OPAQUE.replace('$', rest)
}

/// Names of types in every place that has one, some defined.
const NAMES: &str = "params: [{id: p, type: given}, {id: q, type: 'many[]'}, {id: r, type: child}, {id: s, type: u1}],
  seq: [{id: a, type: hello}, {id: b, type: child}, {id: c, type: 'far::away(1)'}, {id: d, type: 'child::none'}, {id: e, type: 'child::inner'},
    {id: f, type: {switch-on: s, cases: {1: one, 2: child, 3: u1, _: hello}}}],
  instances: {g: {pos: 0, type: late}, h: {value: 1}},
  types: {child: {seq: [{id: a, type: hello, if: false}, {id: b, type: t, if: false}], types: {inner: {seq: [{id: a, type: nested, if: false}]}}}}";

fn way(name: &str) -> Vec<String> {
    name.split("::").map(str::to_string).collect()
}

fn paths(tree: &Tree) -> Vec<String> {
    (0..tree.nodes().len()).map(|at| tree.path(at)).collect()
}

#[test]
fn a_tree_has_a_type_for_each_name_that_nothing_defines() {
    let named = library(&described(NAMES));
    let (plain, tree) = (Tree::new(&named), Tree::with_opaque(&named));
    let first = plain.nodes().len();
    let not_defined = [
        "child::none",
        "far::away",
        "given",
        "hello",
        "late",
        "many",
        "nested",
        "one",
    ];
    // The others are where they were.
    assert_eq!(
        paths(&tree),
        [&paths(&plain)[..], &not_defined.map(String::from)].concat()
    );
    assert!((0..first).all(|at| tree.opaque(at).is_none()));
    for (at, name) in (first..).zip(not_defined) {
        // The same from any type of the description, and only with them.
        for from in 0..first {
            assert_eq!(
                (
                    tree.find_type(from, &way(name)),
                    plain.find_type(from, &way(name))
                ),
                (Some(at), None),
                "{name}"
            );
        }
        assert_eq!(tree.opaque(at).unwrap().join("::"), name);
    }
    // What is defined is found first, and what no field names is not there.
    let found =
        ["child", "child::inner", "nowhere", "away"].map(|name| tree.find_type(0, &way(name)));
    assert_eq!(found, [Some(1), Some(2), None, None]);

    // A name may be that of a type in one place and lead nowhere from another.
    let inner = "seq: [{id: a, type: inner}, {id: b, type: child}], types: {child: {seq: [{id: a, type: inner}], types: {inner: {seq: [{id: a, type: u1}]}}}}";
    let inner = library(&described(inner));
    let tree = Tree::with_opaque(&inner);
    assert_eq!(paths(&tree), ["t", "t::child", "t::child::inner", "inner"]);
    assert_eq!(
        [0, 1].map(|from| tree.find_type(from, &way("inner"))),
        [Some(3), Some(2)]
    );

    // An imported type comes before one that nothing defines.
    let hello = "meta: {id: hello}\nseq: [{id: one, type: u1}]\n";
    let both = libraries(
        &[&described("seq: [{id: a, type: hello}]"), hello],
        &[&[1], &[]],
    );
    let tree = Tree::with_opaque(&both);
    assert_eq!(
        (tree.nodes().len(), tree.find_type(0, &way("hello"))),
        (2, Some(1))
    );
}

#[test]
fn a_description_says_it_for_itself_alone() {
    // Not one that imports it, nor one of its types.
    let without = "meta: {id: u}\nseq: [{id: a, type: hello, if: false}]\n";
    let both = libraries(
        &[
            &described("seq: [{id: a, type: hello}, {id: b, type: u}]"),
            without,
        ],
        &[&[1], &[]],
    );
    let tree = Tree::with_opaque(&both);
    assert_eq!(tree.nodes().len(), 3);
    assert_eq!(
        [0, 1].map(|from| tree.find_type(from, &way("hello"))),
        [Some(2), None]
    );
    assert!(tree.may_be_opaque(0) && !tree.may_be_opaque(1));
    let nested = "meta: {id: t}\nseq: [{id: a, type: u}]\ntypes: {u: {meta: {ks-opaque-types: true}, seq: [{id: a, type: hello}]}}\n";
    assert_eq!(Tree::with_opaque(&library(nested)).nodes().len(), 2);

    // Without it, such a type is refused as it was.
    let said = |says: &str| format!("meta: {{id: t{says}}}\nseq: [{{id: a, type: odd}}]\n");
    for (says, expected) in [
        ("", "t/a: type/not found"),
        (", ks-opaque-types: false", "t/a: type/not found"),
        (", ks-opaque-types: true", "lowered"),
    ] {
        assert_eq!(
            library(&said(says)).roots[0].opaque_types,
            expected == "lowered"
        );
        assert_eq!(refused(&said(says)), [expected]);
    }
    let wrong = import(&said(", ks-opaque-types: 1")).unwrap_err();
    assert!(wrong.to_string().contains("ks-opaque-types"), "{wrong}");
    // Whichever imports the other.
    for (says, place) in [(true, "other/a"), (false, "t/a")] {
        let source = |id: &str, says: bool, rest: &str| {
            format!(
                "meta: {{id: {id}, ks-opaque-types: {says}}}\nseq: [{{id: a, type: odd}}{rest}]\n"
            )
        };
        let both = libraries(
            &[
                &source("t", says, ", {id: b, type: other}"),
                &source("other", !says, ""),
            ],
            &[&[1], &[]],
        );
        assert_eq!(
            made(&both).unwrap_err(),
            [format!("{place}: type/not found")]
        );
    }
}

#[test]
fn it_is_stored_and_hashed_and_nothing_else_moves() {
    let with = library(&described(NAMES));
    let mut without = with.clone();
    without.roots[0].opaque_types = false;
    let (long, short) = (to_bytes(&with), to_bytes(&without));
    assert_eq!(
        (parse(&long).unwrap(), parse(&short).unwrap()),
        (with.clone(), without.clone())
    );
    // One byte says it, and none that nothing does.
    let at = long.iter().zip(&short).position(|(a, b)| a != b).unwrap();
    assert_eq!([&long[..at], &long[at + 1..]].concat(), short);
    // Beside type parameters and evidence, which have tags there too.
    let mut every = with.clone();
    every.roots[0].type_params = vec!["x".into()];
    every.roots[0].types[0].opaque_types = true;
    assert_eq!(parse(&to_bytes(&every)).unwrap(), every);

    // A type that a function reads is not one that cannot be read, and its
    // name is part of what the description is.
    let hash = |source: &str| library(source).hash();
    let plain = |source: &str| source.replace(", ks-opaque-types: true", "");
    let source = described("seq: [{id: a, type: hello}]");
    assert_ne!(hash(&source), hash(&plain(&source)));
    assert_ne!(hash(&source), hash(&source.replace("hello", "world")));
    let (tree, other) = (Tree::new(&with), Tree::new(&without));
    assert_ne!(Hashes::of(&tree).get(0), Hashes::of(&other).get(0));
    // Nothing changes for a description that defines what it names.
    let all = described("seq: [{id: a, type: u}], types: {u: {seq: [{id: b, type: u1}]}}");
    assert_eq!(hash(&all), hash(&plain(&all)));
}

/// `run`: the low half of a byte says how many follow. `said`: what it is
/// handed, then one byte. `odd`: fails for an even byte. `rest`: all there
/// is. `none`: nothing, of no byte. `deep.lists`: a list of lists. `ways`:
/// where some structures stand in what it found.
fn functions() -> Functions {
    let first = |bytes: &[u8]| bytes.first().copied().ok_or("there is no byte");
    Functions::new()
        .with_type("run", move |_| {
            Ok(Box::new(move |bytes: &[u8]| {
                let len = usize::from(first(bytes)? & 15);
                let held = bytes.get(1..1 + len).ok_or("it is cut short")?;
                let list = Found::list(held.iter().map(|byte| Found::int(*byte)));
                let inside = Found::structure([
                    ("first", Found::int(held.first().copied().unwrap_or(0))),
                    ("list", list),
                ]);
                let text: String = held.iter().map(|byte| char::from(*byte)).collect();
                let found = [
                    ("len", Found::int(len as i64)),
                    ("odd", Found::bool(len % 2 == 1)),
                    ("held", Found::bytes(held)),
                    ("text", Found::text(&text)),
                    ("in", inside),
                ];
                Ok((1 + len, Found::structure(found)))
            }))
        })
        .with_type("said", move |args| {
            let said: Vec<String> = args.iter().map(|arg| format!("{arg:?}")).collect();
            let said = Found::text(&said.join(" "));
            Ok(Box::new(move |bytes: &[u8]| {
                first(bytes).map(|_| (1, said.clone())).map_err(Into::into)
            }))
        })
        .with_type("odd", move |_| {
            Ok(Box::new(move |bytes: &[u8]| match first(bytes)? {
                byte if byte % 2 == 1 => Ok((1, Found::int(byte))),
                byte => Err(format!("{byte} is even")),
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

/// Holds what is read: `$ of a description => bytes => data`. `NONE` is what
/// `run` finds in 00, and `ONE` in 0161.
#[track_caller]
fn finds(lines: &str) {
    let none = r#"{"len":0,"odd":false,"held":"","text":"","in":{"first":0,"list":[]}}"#;
    let one = r#"{"len":1,"odd":true,"held":"61","text":"a","in":{"first":97,"list":[97]}}"#;
    computes(
        OPAQUE,
        &functions(),
        &lines.replace("NONE", none).replace("ONE", one),
    );
}

#[test]
fn a_type_stands_where_any_type_does() {
    finds(
        r#"
        # What follows is read after what it read. One that the bytes are not
        # is no match, and an instance is then left out as any other is.
        seq: [{id: a, type: odd}, {id: b, type: u1}] => 0304 => {"a":3,"b":4}
        => 0201 => no match
        => 01 => no match
        seq: [{id: a, type: u1}], instances: {b: {pos: 0, type: odd}} => 01 => {"a":1,"b":1}
        => 02 => {"a":2}
        # With a size, it need not read it all; up to a terminator; in bytes
        # that are decoded.
        seq: [{id: a, type: odd, size: 3}, {id: b, type: rest, size: 3, terminator: 0}, {id: c, type: rest, terminator: 0}, {id: d, type: odd, size: 1, process: xor(1)},
            {id: e, type: rest, size: 2, process: twice}, {id: f, type: rest, terminator: 0, process: twice}, {id: g, type: none},
            {id: h, type: odd, size: 3, process: xor(1)}, {id: i, type: rest, size-eos: true}]
          => 030909 010009 0200 04 0506 0700 020202 0809 => {"a":3,"b":"01","c":"02","d":5,"e":"05060506","f":"0707","g":null,"h":3,"i":"0809"}
        # Repeated, in every way.
        seq: [{id: a, type: odd, repeat: expr, repeat-expr: 2}, {id: b, type: run, repeat: until, repeat-until: _.len == 0},
            {id: c, type: odd, size: 2, repeat: expr, repeat-expr: 2}, {id: d, type: odd, repeat: eos}]
          => 0103 0161 00 0500 0700 090b => {"a":[1,3],"b":[ONE,NONE],"c":[5,7],"d":[9,11]}
        # Chosen among others, under a condition, at a position, in a
        # structure.
        seq: [{id: n, type: u1}, {id: a, type: {switch-on: n, cases: {1: odd, 2: rest, 3: u1, 4: named}}, size: 1}, {id: b, type: odd, if: n == 1}],
            types: {named: {seq: [{id: x, type: rest}]}}, instances: {c: {pos: 1, type: odd}, d: {pos: 0, size: 2, type: rest}, e: {pos: 1, type: 'deep::lists'}}
          => 010305 => {"n":1,"a":3,"b":5,"c":3,"d":"0103","e":[[1],[]]}
        => 0203 => {"n":2,"a":"03","c":3,"d":"0203","e":[[1],[]]}
        => 0403 => {"n":4,"a":{"x":"03"},"c":3,"d":"0403","e":[[1],[]]}
        # It starts and ends at a whole byte.
        seq: [{id: a, type: b3}, {id: b, type: odd}, {id: c, type: b4}, {id: d, type: none}, {id: e, type: u1}] => ff035507 => {"a":7,"b":3,"c":5,"d":null,"e":7}
        # One that takes no byte never moves: there is no end to what is
        # repeated to the end of bytes that are left. One that takes them
        # ends it.
        seq: [{id: a, type: none, repeat: eos}] => => {"a":[]}
        => 01 => more than 262160 steps
        seq: [{id: a, type: none, repeat: expr, repeat-expr: 3}] => => {"a":[null,null,null]}
        seq: [{id: a, type: rest, repeat: eos}] => 0102 => {"a":["0102"]}
        # It may take bytes, whatever it is: an instance of one is read where
        # any that takes some is, after the sequence.
        seq: [{id: n, type: u1}], instances: {a: {type: none}, b: {type: run}, c: {type: odd}} => 07 0161 0509 => {"n":7,"a":null,"b":ONE,"c":5}
        seq: [{id: n, type: in}], types: {in: {instances: {a: {type: odd}}}} => 0509 => {"n":{"a":5}}
        "#,
    );
    let followed = lowered(&described(
        "seq: [{id: n, type: in}, {id: m, type: u1}], types: {in: {instances: {a: {type: odd}}}}",
    ));
    let shared =
        "t::in/a: instance/with no position, in a stream that is not that of its structure";
    assert_eq!(unread(&followed), [format!("t::in/a <- {shared}")]);
}

#[test]
fn a_type_is_handed_its_arguments_as_they_are_written() {
    finds(
        r#"
        seq: [{id: n, type: u1}, {id: a, type: 'said(1 + n, n == 2, 1.5, "text", [1, 2])'}, {id: b, type: 'said(n > 1 ? "yes" : "no", _io.pos, s.x)', size: 1},
            {id: c, type: 'said(_index, _io.pos)', repeat: expr, repeat-expr: 2}, {id: d, type: said}, {id: e, type: 'said(_io.size - _io.pos)', size: 1},
            {id: f, type: 'said(_io.size - _io.pos)', size: 1, process: xor(1)}, {id: g, type: 'said(_io.size - _io.pos)'}],
            instances: {s: {pos: 0, type: held(7)}}, types: {held: {params: [{id: y, type: u1}], seq: [{id: x, type: u1}], instances: {z: {pos: 0, type: 'said(y, x)'}}}}
          => 02 00*8 => {"n":2,"a":"Int(3) Bool(true) Float(1.5) Str(\"text\") Bytes([1, 2])","b":"Str(\"yes\") Int(3) Int(2)","c":["Int(0) Int(3)","Int(1) Int(4)"],"d":"","e":"Int(2)","f":"Int(1)","g":"Int(1)","s":{"x":2,"z":"Int(7) Int(2)"}}
        "#,
    );
    // What a plan has no way to hand is refused by name.
    let with = |args: &str| {
        refused(&described(&format!("seq: [{{id: s, type: strz}}, {{id: l, type: u1, repeat: expr, repeat-expr: 2}}, {{id: a, type: 'said({args})'}}]"))).join("; ")
    };
    table(
        "
        s => lowered
        l => lowered
        [] => t/a: type/argument that is an empty list
        a => t/a: expr/field that is not read yet
        ",
        |cells| with(cells[0]),
    );
    let many = [MAX_ARGS, MAX_ARGS + 1].map(|count| with(&vec!["1"; count].join(", ")));
    assert_eq!(
        many,
        ["lowered", "t/a: type/more arguments than a plan hands"]
    );
}

#[test]
fn the_rest_is_read_with_what_was_found() {
    finds(
        r#"
        # What was found is asked for by the plan: it says when it reads.
        seq: [{id: r, type: run}, {id: a, size: r.len}, {id: b, type: u1, if: r.odd}, {id: c, type: u1, repeat: expr, repeat-expr: r.in.first - 0x60},
            {id: d, type: {switch-on: r.in.list.size, cases: {1: u1, 2: u2}}}, {id: e, type: u1, if: r.in.list.last == 0x61 and r.text.length == 1}]
          => 0161 09 08 07 06 05 => {"r":ONE,"a":"09","b":8,"c":[7],"d":6,"e":5}
        # Handed to a type, and asked from a structure inside and of one.
        seq: [{id: r, type: run}, {id: a, type: inner(r.len)}, {id: b, size: a.own.len}, {id: c, size: a.many}],
            types: {inner: {params: [{id: n, type: u1}], seq: [{id: x, size: n}, {id: y, size: _parent.r.len + _root.r.in.first - 0x61}, {id: own, type: run}], instances: {many: {value: own.len + 1}}}}
          => 0161 01 02 0161 04 0506 => {"r":ONE,"a":{"x":"01","y":"02","own":ONE,"many":2},"b":"04","c":"0506"}
        # Of the elements of an array, the last one read and one read again.
        seq: [{id: n, type: u1}, {id: all, type: run, repeat: expr, repeat-expr: n}, {id: a, size: 'all[0].len + all.last.len', if: n > 0},
            {id: b, type: u1, repeat: until, repeat-until: '_ == all[1].in.first'}]
          => 02 0161 0161 0708 0161 => {"n":2,"all":[ONE,ONE],"a":"0708","b":[1,97]}
        # Of the one before, by what is handed to the next.
        seq: [{id: r, type: run}, {id: all, type: 'said(_index, _index > 0 ? all[_index - 1].length : r.len)', repeat: expr, repeat-expr: 3}]
          => 0161 000000 => {"r":ONE,"all":["Int(0) Int(1)","Int(1) Int(13)","Int(2) Int(14)"]}
        # Seen as one type of several, and handed to a type as it is.
        seq: [{id: n, type: u1}, {id: a, type: {switch-on: n, cases: {1: run, 2: pair}}}, {id: b, size: a.as<run>.len, if: n == 1}, {id: c, size: a.as<pair>.len, if: n == 2},
            {id: r, type: run}, {id: d, type: inner(r)}],
            types: {pair: {seq: [{id: len, type: u1}]}, inner: {params: [{id: p, type: run}], seq: [{id: x, size: p.len}], instances: {y: {value: p.held}, z: {value: p}}}},
            instances: {e: {value: 'n == 1 ? a.as<run>.len : a.as<pair>.len'}}
          => 01 0161 05 0161 07 => {"n":1,"a":ONE,"b":"05","r":ONE,"d":{"x":"07","y":"61","z":{"path":"r"}},"e":1}
        => 02 01 05 0161 07 => {"n":2,"a":{"len":1},"c":"05","r":ONE,"d":{"x":"07","y":"61","z":{"path":"r"}},"e":1}
        # What a function says of where a structure stands is said from what
        # it found: the data says it from the first structure of the file.
        seq: [{id: a, type: ways}, {id: b, type: inner, repeat: expr, repeat-expr: 2}], types: {inner: {seq: [{id: x, type: ways, repeat: expr, repeat-expr: 1}]}},
            instances: {c: {pos: 0, type: ways}, d: {value: a.ways}, e: {value: a.in.at}, f: {value: 'b[1].x[0].in.up'}}
          => => {"a":{"in":{"up":{"path":"a"},"at":{"path":"a/in"}},"ways":[{"path":"a/in"}]},"b":[{"x":[{"in":{"up":{"path":"b/0/x/0"},"at":{"path":"b/0/x/0/in"}},"ways":[{"path":"b/0/x/0/in"}]}]},{"x":[{"in":{"up":{"path":"b/1/x/0"},"at":{"path":"b/1/x/0/in"}},"ways":[{"path":"b/1/x/0/in"}]}]}],"c":{"in":{"up":{"path":"c"},"at":{"path":"c/in"}},"ways":[{"path":"c/in"}]},"d":[{"path":"a/in"}],"e":{"path":"a/in"},"f":{"path":"b/1/x/0"}}
        "#,
    );
    // A member that was not found, or that no number of a plan holds, is not
    // there: no match where it is asked for, and nothing where it is not.
    table(
        "r.len => there\nr.nowhere => not\nr.len.more => not\nr.in => not\nr.held => not\nr.in.first => there\nr.in.list.first => there",
        |cells| {
            let source = described(&format!(
                "seq: [{{id: r, type: run}}, {{id: n, type: u1}}, {{id: a, size: {}, if: n == 1}}]",
                cells[0]
            ));
            let [asked, not_asked] = [1, 0].map(|asks| {
                worked_out(
                    &source,
                    &functions(),
                    &[&[1, 1, asks][..], &[7; 9]].concat(),
                ) != "no match"
            });
            assert!(not_asked, "{}", cells[0]);
            if asked { "there".into() } else { "not".into() }
        },
    );
}

#[test]
fn what_a_plan_cannot_ask_of_a_type_is_refused_by_name() {
    let source = described(
        "seq: [{id: r, type: run}, {id: l, type: run, repeat: eos}, {id: a, size: 'ASKED'}]",
    );
    let more = "expr/more than members of a type that is not defined";
    // Of the elements of an array it is asked where they are read. Of the
    // rest, as of any type.
    let lines = "
        r._io.size => t/a: MORE
        r._parent.x => t/a: MORE
        r.in._root.x => t/a: MORE
        r.in.list[0] => t/a: MORE
        l.last._io.size => t/a: MORE
        r.text == \"a\" ? 1 : 2 => t/a: MORE
        r.held == [1] ? 1 : 2 => t/a: MORE
        l[0]._io.size => t/l: MORE
        l.first._io.size => t/l: MORE
        l[1]._parent.r.len => t/l: MORE
        r._sizeof => t/a: expr/_sizeof of what has no fixed size
        r => t/a: expr/a structure as a value
        ";
    table(&lines.replace("MORE", more), |cells| {
        refused(&source.replace("ASKED", cells[0])).join("; ")
    });
}

#[test]
fn what_was_found_is_only_written_in_the_field_of_its_type() {
    // A plan names the types that it needs as they are written, and where.
    let source = described(
        "seq: [{id: a, type: odd}, {id: b, type: 'deep::lists'}, {id: c, type: inner}], types: {inner: {seq: [{id: d, type: odd, if: false}]}}",
    );
    let lowered_from = lowered(&source);
    let called = lowered_from.plan.types();
    let mut named: Vec<_> = called
        .iter()
        .map(|one| {
            (
                lowered_from.plan.fields[one.field.unwrap() as usize].as_str(),
                one.function,
            )
        })
        .collect();
    named.sort_unstable();
    assert_eq!(
        named,
        [
            ("t/a", "odd"),
            ("t/b", "deep::lists"),
            ("t::inner/d", "odd")
        ]
    );

    // Fields that no run gave are refused, wherever what was found stands.
    let lowered = lowered(&described("seq: [{id: a, type: odd}, {id: b, type: run}]"));
    let input = [3, 1, 0x61];
    let (found, ..) = plan::run_with(
        &lowered.plan,
        &input,
        plan::most_steps(input.len()),
        &functions(),
    );
    let parsed = found.unwrap().unwrap();
    let readings: Vec<_> = parsed
        .spans
        .iter()
        .map(|span| &lowered.fields[span.field as usize].reading)
        .collect();
    assert_eq!(
        readings,
        [
            &Reading::Opaque,
            &Reading::Found,
            &Reading::Opaque,
            &Reading::Found
        ]
    );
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

#[test]
fn an_instance_is_computed_over_what_was_found() {
    // The value, or why there is none.
    let source = described(
        "seq: [{id: r, type: run}, {id: k, type: rest}], instances: {x: {value: 'VALUE'}}",
    );
    table(
        r#"
        r.len + 1 => 3
        r.odd => false
        not r.odd => true
        r.held => "6162"
        r.held.length => 2
        r.held[1] => 98
        r.text => "ab"
        r.text + "!" => "ab!"
        r.text.reverse => "ba"
        r.in.list => [97,98]
        r.in.list[1] => 98
        r.in.list.size => 2
        r.in.list.first => 97
        r.in.list.last => 98
        r.in.list.max => 98
        r.in.first.as<u1> => 97
        k => "07"
        k[0] => 7
        # A part of it is a value too, and a structure is where it is.
        r => {"path":"r"}
        r.in => {"path":"r/in"}
        r.as<run>.len => 2
        r.in.as<struct>.first => 97
        [r.in, r] => [{"path":"r/in"},{"path":"r"}]
        # What is not there, and what is of another type.
        r.nowhere => it cannot be worked out: `nowhere`, which was not found
        r.in.list[2] => it cannot be worked out: index 2 out of range for length 2
        r._io.size => not known how to work it out: `_io` of a type that is not defined
        r.in.as<run> => it cannot be worked out: a structure as run
        k.as<run> => it cannot be worked out: bytes [0x07] as run
        "#,
        |cells| {
            let data = worked_out(
                &source.replace("VALUE", cells[0]),
                &functions(),
                &bytes("02 'ab' 07"),
            );
            let rest = data.split_once(r#","k":"07""#).unwrap().1;
            match rest.split_once("; x (t/x): ") {
                Some((_, why)) => why.into(),
                None => rest
                    .strip_prefix(",\"x\":")
                    .unwrap()
                    .strip_suffix('}')
                    .unwrap()
                    .into(),
            }
        },
    );
}
