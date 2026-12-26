//! What is known of a description to write its files with code, what is left to
//! the writer of the reference, and how deep that one goes.

use trame_core::write::writing::{Rule, Writing};
use trame_core::write::{DEEPEST, Put, Writer};
use trame_testing::lowering::{library, made};
use trame_testing::tables::table;

/// The writing of a description without its `meta`, as the inside of one map.
fn writing(part: &str) -> Writing {
    let source = format!("{{meta: {{id: t, endian: be, encoding: ASCII}}, {part}}}");
    let library = library(&source);
    let lowered = made(&library).unwrap_or_else(|why| panic!("{why:?}\n{source}"));
    Writing::of(&library, &lowered)
}

/// The fields that are left, and those that are in some cases.
fn left(part: &str) -> String {
    let (left, in_cases) = writing(part).left();
    let cases = in_cases.iter().map(|name| format!("{name} in cases"));
    let all: Vec<String> = left.into_iter().chain(cases).collect();
    match all.is_empty() {
        true => "nothing".into(),
        false => all.join(", "),
    }
}

#[test]
fn what_is_left_to_the_reference_is_little() {
    table(
        r#"
        ## Numbers, bytes and texts.
        seq: [{id: a, type: u1}, {id: b, type: f8le}, {id: c, size: 2}, {id: d, type: strz}] => nothing
        seq: [{id: a, type: u1, valid: 5}, {id: b, contents: abc}, {id: c, size-eos: true}] => nothing
        seq: [{id: a, size: 4, process: zlib}] => t/a
        seq: [{id: a, type: str, size: 9, terminator: 0, pad-right: 32}] => nothing
        ## Bits that end where a byte does, or before what starts on one.
        seq: [{id: a, type: b3}, {id: b, type: b13}, {id: c, type: b5}, {id: d, type: u1}] => nothing
        seq: [{id: a, type: b3}] => t/a
        seq: [{id: a, type: b3}, {id: c, type: b5, if: a == 1}, {id: d, type: u1}] => t/a, t/c
        seq: [{id: a, type: b4, repeat: expr, repeat-expr: 2}, {id: d, type: u1}] => t/a
        ## A type that ends inside a byte, and what starts there.
        seq: [{id: a, type: a}, {id: b, type: b4}, {id: c, type: u1}], types: {a: {seq: [{id: x, type: b4}]}} => t/a, t/b, t::a/x
        ## What repeats.
        seq: [{id: n, type: u1}, {id: a, type: u2, repeat: expr, repeat-expr: n}] => nothing
        seq: [{id: a, type: u2, repeat: eos}] => nothing
        seq: [{id: a, type: u2, repeat: until, repeat-until: _ == 0}] => nothing
        ## Structures, in a window or not.
        seq: [{id: a, type: a}, {id: b, type: a, size: 4}], types: {a: {seq: [{id: b, type: u1}]}} => nothing
        seq: [{id: a, type: a, size: 4, process: zlib}, {id: b, type: a, size-eos: true, process: xor(7)}], types: {a: {seq: [{id: b, type: u1}]}} => nothing
        seq: [{id: k, type: u1}, {id: a, type: a, size: 4, process: xor(k)}], types: {a: {seq: [{id: b, type: u1}]}} => t/a
        seq: [{id: k, type: u1}, {id: a, type: a(k)}], types: {a: {params: [{id: n, type: u1}], seq: [{id: b, size: n}]}} => nothing
        seq: [{id: k, type: u1}, {id: a, type: a(_io)}], types: {a: {params: [{id: n, type: io}], seq: [{id: b, size: 1}]}} => nothing
        ## What is chosen, by a number or by a text.
        seq: [{id: k, type: u1}, {id: a, type: {switch-on: k, cases: {1: u1, 2: a}}}], types: {a: {seq: [{id: b, type: u1}]}} => nothing
        seq: [{id: k, type: strz}, {id: a, type: {switch-on: k, cases: {'"a"': u1, '"b"': u2, _: u4}}}] => nothing
        seq: [{id: k, size: 1}, {id: a, type: {switch-on: "k.to_s('ASCII')", cases: {'"a"': u1, _: u4}}}] => nothing
        seq: [{id: k, type: u1}, {id: a, type: {switch-on: k, cases: {1: u1, k: u2}}}] => t/a
        ## Bytes of ASCII are never a text that has another character.
        seq: [{id: k, size: 2}, {id: a, type: {switch-on: "k.to_s('ASCII')", cases: {'"é"': u1, _: u4}}}] => t/a
        ## A condition, a size or a count.
        seq: [{id: k, type: u1}, {id: a, type: u1, if: k * 2 + 1 > 5 and not (k == 9)}] => nothing
        seq: [{id: k, type: str, size: 2}, {id: a, type: u1, if: k.to_i > 5 or k == "ab"}] => nothing
        seq: [{id: k, type: str, size: 2}, {id: a, type: u1, if: k + "c" == "abc"}] => t/a
        seq: [{id: k, type: f4}, {id: a, type: u1, if: k > 1.5}] => t/a
        seq: [{id: k, type: u1, repeat: eos}, {id: a, type: u1, if: "k.size > 2 and k[1] == 3"}] => nothing
        seq: [{id: k, type: u1, repeat: eos}, {id: a, type: u1, if: k.max == 3}] => t/a
        seq: [{id: a, type: u1, if: _io.pos == 0 or _io.eof}, {id: b, size: _io.size - _io.pos}] => nothing
        ## The place of an instance is that of when it was first asked for.
        seq: [{id: a, type: u1, if: p == 0}], instances: {p: {value: _io.pos}} => t/a
        seq: [{id: a, type: u1, if: p == 0}], instances: {p: {value: _io.size}} => nothing
        seq: [{id: a, size: h._sizeof - 1}, {id: h, type: h}], types: {h: {seq: [{id: b, type: u4}]}} => nothing
        ## An instance with no position is written when it is asked for: what asks for it is left, and all of who holds it.
        seq: [{id: n, type: u1}, {id: a, type: a}, {id: b, size: a.w}], types: {a: {seq: [{id: b, type: u1}], instances: {w: {type: u1}}}} => t/b, t::a/b
        seq: [{id: n, type: u1}, {id: a, type: a}, {id: b, size: n}], types: {a: {seq: [{id: b, type: u1}], instances: {w: {type: u1}}}} => t::a/b
        seq: [{id: n, type: u1}, {id: a, type: a}], instances: {v: {value: x + 1}, x: {value: a.w}}, types: {a: {seq: [{id: b, type: u1}], instances: {w: {type: u1}}}} => t/n, t/a, t::a/b
        seq: [{id: n, type: u1}, {id: a, type: a}], instances: {v: {value: x + 1}, x: {value: a.b}}, types: {a: {seq: [{id: b, type: u1}], instances: {w: {type: u1}}}} => t::a/b
        seq: [{id: a, type: a}], types: {a: {seq: [{id: b, type: u1}], instances: {w: {pos: 1, type: u1}, v: {value: w}}}} => nothing
        ## Up to other structures.
        seq: [{id: n, type: u1}, {id: a, type: a}], types: {a: {seq: [{id: b, size: _root.n + _parent.n}]}} => nothing
        seq: [{id: a, type: a}, {id: b, size: a.v}], types: {a: {seq: [{id: n, type: u1}], instances: {v: {value: n * 2}}}} => nothing
        "#,
        |cells| left(cells[0]),
    );
}

/// The rule of a type.
fn rule<'w>(writing: &'w Writing, path: &str) -> &'w Rule {
    let found = writing.rules.iter().find(|rule| rule.path == path);
    found.unwrap_or_else(|| panic!("no type {path}"))
}

#[test]
fn types_written_alike_have_one_key() {
    // Each line has the types `a` and `b`, and whether they run one code.
    table(
        "
        a: {seq: [{id: x, type: u1}]}, b: {seq: [{id: y, type: u1}]} => same
        a: {seq: [{id: x, type: u1}]}, b: {seq: [{id: y, type: s1}]} => not
        a: {seq: [{id: x, size: 2}]}, b: {seq: [{id: y, size: 3}]} => same
        a: {seq: [{id: x, type: u2le}]}, b: {seq: [{id: y, type: u2be}]} => not
        a: {seq: [{id: n, type: u1}, {id: x, type: u1, if: n == 1}]}, b: {seq: [{id: n, type: u1}, {id: x, type: u1, if: n == 2}]} => not
        a: {seq: [{id: x, type: a}]}, b: {seq: [{id: x, type: b}]} => same
        a: {seq: [{id: x, type: a}]}, b: {seq: [{id: x, type: a}]} => same
        ",
        |cells| {
            let part = "seq: [{id: a, type: a, if: false}, {id: b, type: b, if: false}]";
            let writing = writing(&format!("{part}, types: {{{}}}", cells[0]));
            let same = rule(&writing, "t::a").key == rule(&writing, "t::b").key;
            if same { "same" } else { "not" }.into()
        },
    );
}

#[test]
fn structures_are_written_as_deep_as_values_nest() {
    let map = |items: &[(&str, &Put)]| {
        let items = items.iter();
        Put::Map(
            items
                .map(|(name, value)| (name.to_string(), (*value).clone()))
                .collect(),
        )
    };
    let makes = |source: &str, data: &Put| {
        let library = library(source);
        let lowered = made(&library).unwrap_or_else(|why| panic!("{why:?}\n{source}"));
        let made = Writer::new(&library, &lowered, Vec::new()).make(data, None);
        made.ok().map(|made| made.written.bytes.len())
    };
    let source = "{meta: {id: t}, seq: [{id: n, type: u1}, {id: a, type: t, if: n != 0}]}";
    for (deep, long) in [
        (1, Some(1)),
        (40, Some(40)),
        (DEEPEST - 1, Some(DEEPEST - 1)),
        (DEEPEST, None),
        (DEEPEST + 1, None),
        (4 * DEEPEST, None),
    ] {
        let last = map(&[("n", &Put::Int(0))]);
        let data = (1..deep).fold(last, |held, _| map(&[("n", &Put::Int(1)), ("a", &held)]));
        assert_eq!(makes(source, &data), long, "{deep}");
    }
    // Forty types, each with a field of the next, and nothing given for them.
    let types = (0..40).map(|at| {
        let next = if at == 39 {
            String::new()
        } else {
            format!(", {{id: a, type: a{}}}", at + 1)
        };
        format!("a{at}: {{seq: [{{id: n, contents: x}}{next}]}}")
    });
    let types = types.collect::<Vec<_>>().join(", ");
    let source_of = format!("{{meta: {{id: t}}, seq: [{{id: a, type: a0}}], types: {{{types}}}}}");
    assert_eq!(makes(&source_of, &map(&[])), Some(40));
    // One that always holds another, which no value says.
    let endless = "{meta: {id: t}, seq: [{id: n, type: u1}, {id: a, type: t}]}";
    assert_eq!(makes(endless, &map(&[("n", &Put::Int(1))])), None);
}
