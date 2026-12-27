//! A file made from its values by compiled code: the one of the reference,
//! and what the code asked of that one.

use trame_cli::{Engine, Making, Parser, Put, given};
use trame_testing::engines::parser;
use trame_testing::tables::table;

/// The bytes that code makes of values, which are those of the reference,
/// then the fields that it left to that one. Or why both make none.
fn made(source: &str, values: &str) -> String {
    let values = given::values(values).unwrap().values;
    let make = |engine: Engine| {
        let parser: Parser = parser(source, engine);
        let made = parser.make_with(&values, &Making::default());
        (made.map_err(|why| why.to_string()), parser.wrote())
    };
    let (reference, wrote) = make(Engine::Reference);
    assert_eq!((wrote.by_code, wrote.by_reference), (0, 1));
    let (by_code, wrote) = make(Engine::Compiled);
    assert_eq!(by_code, reference, "{source}");
    let gave_up = &wrote.gave_up;
    assert!(gave_up.is_empty(), "{gave_up:?} for {source}");
    match by_code {
        Err(why) => why,
        Ok(made) => {
            assert_eq!((wrote.by_code, wrote.by_reference), (1, 0));
            let hex: String = (made.bytes.iter().map(|byte| format!("{byte:02x}"))).collect();
            let asked = wrote.asked.iter().map(|(name, times)| match times {
                1 => name.clone(),
                times => format!("{name} {times} times"),
            });
            let all: Vec<String> = [hex].into_iter().chain(asked).collect();
            all.join(" + ")
        }
    }
}

/// Holds what [`made`] says: each line is a description without its `meta`,
/// as the inside of one map, then the values.
#[track_caller]
fn makes(lines: &str) {
    table(lines, |cells| match cells {
        [part, values] => {
            let meta = "meta: {id: t, endian: be, encoding: ASCII}";
            made(&format!("{{{meta}, {part}}}"), values)
        }
        _ => panic!("so many cells: {cells:?}"),
    });
}

/// The reference makes the first file, which is short. A long one pays for
/// the code, by what it is expected to take: nothing is timed.
#[test]
fn code_is_compiled_once_that_pays() {
    let parser = parser(
        "{meta: {id: t}, seq: [{id: a, type: u1, repeat: eos}]}",
        Engine::Tiered,
    );
    let file = |count: usize| {
        Put::Map(vec![(
            "a".into(),
            Put::List(vec![Put::Int(7); count].into()),
        )])
    };
    for (count, by_code) in [(3, 0), (3, 0), (200_000, 1), (3, 2)] {
        assert_eq!(parser.make(&file(count)).unwrap().bytes, vec![7; count]);
        assert_eq!(parser.wrote().by_code, by_code);
    }
    assert_eq!(parser.wrote().by_reference, 2);
}

#[test]
fn a_number_is_written_as_its_type_says() {
    makes(
        "
        seq: [{id: a, type: u1}, {id: b, type: s1}, {id: c, type: u2}, {id: d, type: s2le}] => {a: 255, b: -128, c: 65535, d: -2} => ff80fffffeff
        => {a: 256, b: 0, c: 0, d: 0} => a: 256 does not fit in u1
        => {a: 0, b: 128, c: 0, d: 0} => b: 128 does not fit in s1
        => {a: 0, b: 0, c: -1, d: 0} => c: -1 does not fit in u2be
        => {a: 0, b: 0, c: 0, d: -32769} => d: -32769 does not fit in s2le
        seq: [{id: a, type: u4le}, {id: b, type: s4}, {id: c, type: u8}, {id: d, type: s8le}] => {a: 4294967295, b: -1, c: 9223372036854775807, d: -9223372036854775808} => ffffffffffffffff7fffffffffffffff0000000000000080
        => {a: 1, b: 2147483648, c: 0, d: 0} => b: 2147483648 does not fit in s4be
        ## One of more than 63 bits, or told in another base, is for the reference.
        => {a: 1, b: 2, c: 18446744073709551615, d: 0x10} => 0100000000000002ffffffffffffffff1000000000000000
        seq: [{id: a, type: f4}, {id: b, type: f8le}] => {a: 1.5, b: -0.25} => 3fc00000000000000000d0bf
        => {a: 2, b: 3} => 400000000000000000000840
        => {a: 1e39, b: 0} => a: 1e39 does not fit in f4be
        => {a: 1e-60, b: 0} => a: 1e-60 does not fit in f4be
        => {a: -0.0, b: NaN} => 80000000000000000000f87f
        ## By its name, or with its name.
        seq: [{id: k, type: u1, enum: k}, {id: a, type: u1, if: k == k::two}], enums: {k: {1: one, 2: two}} => {k: two, a: 5} => 0205
        => {k: {name: one, value: 1}} => 01
        => {k: 2, a: 1} => 0201
        ## One that is not given is what it has to be, or what follows.
        seq: [{id: a, type: u1, valid: 7}, {id: n, type: u2}, {id: b, size: n}] => {b: 0102} => 0700020102
        ",
    );
}

#[test]
fn bits_are_put_together() {
    makes(
        "
        seq: [{id: a, type: b3}, {id: b, type: b1}, {id: c, type: b12}] => {a: 5, b: true, c: 2050} => b802
        => {a: 8, b: true, c: 0} => a: 8 does not fit in 3 bits
        => {a: 1, b: 1, c: 0} => 3000 + t/a
        seq: [{id: a, type: b3le}, {id: b, type: b13le}] => {a: 5, b: 1} => 0d00
        seq: [{id: a, type: b64}] => {a: 9223372036854775807} => 7fffffffffffffff
        seq: [{id: a, type: b1}, {id: b, type: b64}, {id: c, type: b7}] => {a: true, b: 0, c: 1} => 800000000000000001 + t/a
        ## A type that ends inside a byte, where the next one starts.
        seq: [{id: a, type: a, repeat: expr, repeat-expr: 3}, {id: b, type: b4}, {id: c, type: u1}], types: {a: {seq: [{id: x, type: b4}]}} => {a: [{x: 1}, {x: 2}, {x: 3}], b: 4, c: 5} => 123405 + t/a + t::a/x 2 times
        ## Those that do not end a byte: the others are of no value.
        seq: [{id: a, type: b3}, {id: b, type: u1}] => {a: 7, b: 1} => e001
        ",
    );
}

#[test]
fn bytes_and_texts_have_their_room() {
    makes(
        "
        seq: [{id: a, size: 2}, {id: b, type: str, size: 3}] => {a: 0aff, b: abc} => 0aff616263
        => {a: 0aff, b: ab} => b would take 2 bytes, and its size is 3: no field of the file says it
        seq: [{id: a, type: strz}, {id: b, type: strz, encoding: UTF-8}] => {a: x, b: é} => 7800c3a900
        => {a: é, b: x} => a: ASCII does not write this text in one way
        seq: [{id: a, type: str, size: 4, pad-right: 32}, {id: b, size: 3, terminator: 9}] => {a: xy, b: 01} => 78792020010909
        seq: [{id: n, type: u1}, {id: a, size: n, type: strz}] => {n: 4, a: xy} => 0478790000
        => {a: xy} => 03787900 + t/a
        ## What is always the same, given or not, with a name or without.
        seq: [{id: m, contents: MZ}, {id: n, type: u1}] => {n: 7} => 4d5a07 + t/m
        => {m: 4d5a, n: 7} => 4d5a07
        => {m: 4d5b, n: 7} => m: it is always \"MZ\"
        seq: [{contents: MZ}, {id: n, type: u1}] => {n: 7} => 4d5a07 + t/_unnamed0
        => {m: 4d5a, n: 7} => m: the description has no such field
        ",
    );
}

/// Bytes that are given as such are those that code copies: not another
/// constant than the one of the description.
#[test]
fn a_constant_given_as_bytes_is_held_to_the_description() {
    let source = "{meta: {id: t}, seq: [{id: m, contents: MZ}, {id: n, type: u1}]}";
    for engine in [Engine::Reference, Engine::Compiled] {
        let parser = parser(source, engine);
        let make = |is: &[u8]| {
            let bytes = ("m".into(), Put::Bytes(is.into()));
            let made = parser.make(&Put::Map(vec![bytes, ("n".into(), Put::Int(7))]));
            made.map(|made| made.bytes).map_err(|why| why.to_string())
        };
        assert_eq!(make(b"MZ").unwrap(), b"MZ\x07");
        assert_eq!(make(b"M[").unwrap_err(), "m: it is always \"MZ\"");
    }
}

#[test]
fn what_repeats_is_counted() {
    makes(
        "
        seq: [{id: n, type: u1}, {id: a, type: u2le, repeat: expr, repeat-expr: n}] => {a: [1, 2]} => 0201000200
        => {n: 3, a: [1, 2]} => n: 3 is given, and 2 follows from the rest
        seq: [{id: a, type: strz, repeat: eos}] => {a: [x, '', yz]} => 780000797a00
        seq: [{id: a, type: a, repeat: until, repeat-until: _.b == 0}], types: {a: {seq: [{id: b, type: u1}]}} => {a: [{b: 2}, {b: 0}]} => 0200
        ## The number of an element, and an element of another list.
        seq: [{id: a, type: u1, repeat: eos}, {id: b, size: 0}] => {a: [1, 2], b: ''} => 0102
        seq: [{id: n, type: u1, repeat: expr, repeat-expr: 2}, {id: a, size: 'n[_index]', repeat: expr, repeat-expr: 2}] => {n: [2, 1], a: [0102, 03]} => 0201010203
        ",
    );
}

#[test]
fn an_element_that_is_not_there_is_known_not_to_be() {
    let read = "with these values the file would not be what the description says: \
                at byte 11, after at: a check does not hold";
    let part = "seq: [{id: n, type: u1, repeat: expr, repeat-expr: 3}, {id: at, type: s8le}, \
                {id: a, size: 'n[at]'}]";
    makes(&format!(
        "
        {part} => {{n: [2, 1, 0], at: 0, a: 0707}} => 02010000000000000000000707
        => {{n: [2, 1, 0], at: 1, a: 07}} => 020100010000000000000007
        => {{n: [2, 1, 0], at: 2, a: ''}} => 0201000200000000000000
        => {{n: [2, 1, 0], at: 0, a: 07}} => n[0]: 2 is given, and 1 follows from the rest
        => {{n: [2, 1, 0], at: 3, a: ''}} => {read}
        => {{n: [2, 1, 0], at: 4294967295, a: ''}} => {read}
        => {{n: [2, 1, 0], at: 4294967296, a: 0707}} => {read}
        => {{n: [2, 1, 0], at: -1, a: ''}} => {read}
        => {{n: [2, 1, 0], at: -9223372036854775808, a: ''}} => {read}
        "
    ));
}

#[test]
fn a_structure_stands_in_its_window() {
    makes(
        "
        seq: [{id: n, type: u1}, {id: a, type: a, size: n}, {id: b, type: u1}], types: {a: {seq: [{id: c, type: u1}, {id: d, size-eos: true}]}} => {n: 3, a: {c: 1, d: 0203}, b: 4} => 0301020304
        ## A size that is to be worked out is for the reference.
        => {a: {c: 1, d: 0203}, b: 4} => 0301020304 + t/a
        => {n: 1, a: {c: 1, d: 0203}, b: 4} => n: 1 is given, and 3 follows from the rest
        seq: [{id: a, type: a, size: 4, process: xor(0x0f)}], types: {a: {seq: [{id: c, type: u4}]}} => {a: {c: 1}} => 0f0f0f0e
        ## What it is handed, and what holds it.
        seq: [{id: n, type: u1}, {id: a, type: a(n + 1)}], types: {a: {params: [{id: p, type: u1}], seq: [{id: c, size: p}, {id: d, size: _parent.n}, {id: e, size: _root.n}]}} => {n: 1, a: {c: 0102, d: 03, e: 04}} => 0101020304
        ## Where a stream stands, and how long it is, for one that is written later.
        seq: [{id: n, type: u1}, {id: a, type: a(_io.pos)}], types: {a: {params: [{id: p, type: u4}], seq: [{id: b, type: u1}], instances: {at: {pos: p + 1, type: u1}}}} => {n: 9, a: {b: 1, at: 2}} => 090102 + t::a/instances
        ## What each is handed is worked out as where it starts, and asked for once both are there.
        seq: [{id: l, type: a(_io.pos), repeat: expr, repeat-expr: 2}], types: {a: {params: [{id: p, type: u4}], seq: [{id: b, type: u1}, {id: c, type: u1}], instances: {at: {pos: p + 4, type: u2}}}} => {l: [{b: 0, c: 1, at: 7}, {b: 0, c: 2, at: 8}]} => 0001000200070008 + t::a/instances 2 times
        seq: [{id: a, type: a, size: 2}, {id: b, type: a, size: 3}], types: {a: {seq: [{id: b, type: u1}], instances: {l: {pos: _parent.b.b, type: u1, if: _io.size == 3}}}} => {a: {b: 1}, b: {b: 2, l: 5}} => 0100020005 + t::a/instances
        ## The order of its bytes is chosen where it is, or above.
        seq: [{id: o, type: u1}, {id: a, type: a}], types: {a: {meta: {endian: {switch-on: _root.o, cases: {1: le, _: be}}}, seq: [{id: b, type: u2}, {id: c, type: c}], types: {c: {seq: [{id: d, type: u2}]}}}} => {o: 1, a: {b: 1, c: {d: 2}}} => 0101000200
        => {o: 0, a: {b: 1, c: {d: 2}}} => 0000010002
        ## An instance is placed by the reference, which also leaves the bytes that
        ## come before it, and written by the code of its type.
        seq: [{id: p, type: u1}], instances: {a: {pos: p, type: a}}, types: {a: {seq: [{id: c, type: u1}, {id: d, type: u1}]}} => {p: 2, a: {c: 7, d: 8}} => 02000708 + t/instances + t::a/c
        ",
    );
}

#[test]
fn what_is_chosen_is_its_case() {
    makes(
        r#"
        seq: [{id: k, type: u1}, {id: a, type: {switch-on: k, cases: {1: u1, 2: u2, 3: a}}}], types: {a: {seq: [{id: b, type: u1}]}} => {k: 1, a: 5} => 0105
        => {k: 2, a: 5} => 020005
        => {k: 3, a: {b: 6}} => 0306
        => {k: 4} => 04
        => {k: 4, a: 5} => a: no case of its choice is taken
        seq: [{id: k, type: strz}, {id: a, type: {switch-on: k, cases: {'"ab"': u1, '"b"': u2, _: u4}}}] => {k: ab, a: 1} => 61620001
        => {k: b, a: 1} => 62000001
        => {k: abc, a: 1} => 6162630000000001
        ## Bytes that are read as a text.
        seq: [{id: k, size: 2}, {id: a, type: {switch-on: "k.to_s('ASCII')", cases: {'"ab"': u1, _: u2}}}] => {k: 6162, a: 1} => 616201
        => {k: 6163, a: 1} => 61630001
        "#,
    );
}

#[test]
fn an_expression_is_worked_out_or_asked_for() {
    // The condition of `a` and its value, over `n`, `m` and `t`.
    let says = |cond: &str| {
        let part = format!(
            "seq: [{{id: n, type: s8}}, {{id: m, type: s8}}, {{id: t, type: strz}}, {{id: a, type: u1, if: '{}'}}]",
            cond.replace('\'', "''")
        );
        format!("{{meta: {{id: t, endian: be, encoding: ASCII}}, {part}}}")
    };
    let largest = i64::MAX;
    let most = &largest.to_string();
    table(
        &r#"
        n + m == 7 => 3 4 x => holds
        n - m == -1 => 3 4 x => holds
        n * m == 12 => 3 4 x => holds
        n / m == -4 => -7 2 x => holds
        n % m == 1 => -7 2 x => holds
        n / m == 1 => 1 0 x => fails
        n % m == 1 => 1 0 x => fails
        n << m == 12 => 3 2 x => holds
        n >> m == -2 => -8 2 x => holds
        n << m == 0 => 3 64 x => asked
        n >> m == 0 => 3 64 x => asked, holds
        n & m == 2 => 6 3 x => holds
        (n | m) ^ 1 == 6 => 6 3 x => holds
        ~n == -4 and -m == -4 => 3 4 x => holds
        n < m or n > 9 => 3 4 x => holds
        n >= m and n <= 9 => 3 4 x => does not
        not (n != m) => 4 4 x => holds
        (n > 0 ? n : m) == 3 => 3 4 x => holds
        ## What leaves 64 bits is for the reference.
        n + m > 0 => MOST 1 x => asked, holds
        n * m > 0 => MOST 2 x => asked, holds
        n - m > 0 => MOST -2 x => asked, holds
        n << m > 0 => MOST 1 x => asked, holds
        ## Texts.
        t == "abc" => 0 0 abc => holds
        t != "abc" => 0 0 ab => holds
        t.to_i == 12 => 0 0 012 => holds
        t.to_i(16) == 18 => 0 0 12 => holds
        t.to_i == 12 => 0 0 x => fails
        n.as<u1> == 3 => 3 0 x => holds
        n.as<u1> == 3 => 256 0 x => fails
        "#
        .replace("MOST", most),
        |cells| {
            let [cond, values] = cells else {
                panic!("so many cells: {cells:?}");
            };
            let [n, m, t] = values.split(' ').collect::<Vec<_>>()[..] else {
                panic!("three values: {values}");
            };
            let given = format!("{{n: {n}, m: {m}, t: '{t}'");
            let source = says(cond);
            // A field whose condition does not hold is not given.
            let there = made(&source, &format!("{given}, a: 9}}"));
            let not = made(&source, &format!("{given}}}"));
            let asked = if [&there, &not].iter().any(|one| one.contains(" + t/a")) {
                "asked"
            } else {
                ""
            };
            let holds = match (there.contains(':'), not.contains(':')) {
                (false, _) => "holds",
                (true, false) => "does not",
                (true, true) => "fails",
            };
            match (asked, holds) {
                ("", holds) => holds.into(),
                (asked, "does not") => asked.into(),
                (asked, holds) => format!("{asked}, {holds}"),
            }
        },
    );
}
