//! The computed instances of a description in the data of a file: what each
//! sort of value is written as, where, when one is not there, and how far
//! working them out goes.

use std::sync::Arc;

use trame_core::computed::Known;
use trame_core::json::{Unwritten, Written, json, with_computed};
use trame_core::lower::{Given, lower_given};
use trame_core::plan::{Functions, run};
use trame_testing::lowering::{
    computes, described, library, lowered, numbered, worked_out, written,
};
use trame_testing::tables::bytes;
use trame_testing::tag;

/// The data with what is computed, or that it is too much.
fn both(description: &str, input: &[u8]) -> Result<Written, Unwritten> {
    let source = described(description);
    written(
        &library(&source),
        &lowered(&source),
        &Functions::new(),
        input,
    )
    .map(|written| written.expect("a match"))
}

/// The same as text: see `worked_out`.
fn data(description: &str, input: &[u8]) -> String {
    worked_out(&described(description), &Functions::new(), input)
}

/// Holds what is computed from the values of `lines`, over a field of every
/// sort: `value => what is written`.
#[track_caller]
fn values(lines: &str) {
    let source = described(
        "
seq: [
  {id: n, type: u1}, {id: big, type: u8}, {id: less, type: s2}, {id: single, type: f4}, {id: double, type: f8},
  {id: flag, type: b1}, {id: bits, type: b7}, {id: text, type: strz}, {id: raw, size: 4, pad-right: 0},
  {id: kind, type: u1, enum: kind}, {id: other, type: u1, enum: kind}, {id: list, type: u1, repeat: expr, repeat-expr: 3},
  {id: singles, type: f4, repeat: expr, repeat-expr: 2}, {id: kinds, type: u1, enum: kind, repeat: expr, repeat-expr: 2},
  {id: pairs, type: pair, repeat: expr, repeat-expr: 2}]
types: {pair: {seq: [{id: a, type: u1}, {id: in, type: inner}]}, inner: {seq: [{id: b, type: u1}]}}
enums: {kind: {1: one, 2: two}}
instances: {x: {value: $}}
",
    );
    // A bit that is set and 5, two bytes and the padding after them, and a
    // second kind that has no name.
    let input = bytes(
        "03 ffffffffffffffff feff f4:0.1 f8:0.1 85 'a\"b' 00 cafe0000 0109 070809 f4:1.5 f4:0.2 0201 0a0b0c0d",
    );
    trame_testing::tables::table(lines, |cells| {
        let quoted = format!("'{}'", cells[0].replace('\'', "''"));
        let data = worked_out(&source.replace('$', &quoted), &Functions::new(), &input);
        let (fields, computed) = data.split_once(",\"x\":").expect(&data);
        let value = computed.strip_suffix('}').unwrap();
        // One that names a field is written as the field is.
        let field = format!("\"{}\":", cells[0]);
        assert!(
            !fields.contains(&field) || value.contains("path") || fields.contains(&(field + value)),
            "{data}"
        );
        value.into()
    });
}

#[test]
fn a_value_is_written_as_a_field_of_its_sort_is() {
    values(
        r#"
        n => 3
        big => 18446744073709551615
        less => -2
        single => 0.1
        double => 0.1
        flag => true
        bits => 5
        text => "a\"b"
        raw => "cafe"
        kind => {"name":"one","value":1}
        other => 9
        list => [7,8,9]
        singles => [1.5,0.2]
        kinds => [{"name":"two","value":2},{"name":"one","value":1}]
        # Integers are exact, and divided towards the lower one.
        n * -2 => -6
        big + 1 => 18446744073709551616
        less / 3 => -1
        less % 5 => 3
        n << 3 => 24
        less << 0 => -2
        n - 3 << 200 => 0
        less >> 1 => -1
        big & 6 => 6
        n | 4 => 7
        n ^ 1 => 2
        n.as<u2> => 3
        # Floats are of eight bytes, with the digits that say them again.
        single * 1 => 0.10000000149011612
        double + 0.2 => 0.30000000000000004
        double / 0 => "Infinity"
        -double / 0 => "-Infinity"
        (double - double) / 0 => "NaN"
        n * 1.0 => 3
        n > 2 and not flag => false
        text == "a\"b" => true
        raw == [0xca, 0xfe] => true
        text + "\n\u00e9" + n.to_s => "a\"b\né3"
        raw.to_s("ISO-8859-1") => "Êþ"
        text.reverse.substring(0, 2) => "b\""
        # Bytes are a list of numbers that is written out, each a byte.
        [1, 2, 0xff] => "0102ff"
        list.as<bytes> => "070809"
        [1, 2, 256] => [1,2,256]
        [n, 2] => [3,2]
        [1.5, 2.0] => [1.5,2]
        [text, "c"] => ["a\"b","c"]
        [[1, 2], list] => ["0102",[7,8,9]]
        # Enums have a name when the value has one.
        kind::two => {"name":"two","value":2}
        n > 5 ? kind : kinds[0] => {"name":"two","value":2}
        [kind, kind::two] => [{"name":"one","value":1},{"name":"two","value":2}]
        kind.to_i + 1 => 2
        # Structures are the way to them.
        pairs[1] => {"path":"pairs/1"}
        pairs[1].in => {"path":"pairs/1/in"}
        pairs => [{"path":"pairs/0"},{"path":"pairs/1"}]
        _root => {"path":""}
        pairs.last.as<pair>.in.b => 13
        pairs.last.in.as<inner> => {"path":"pairs/1/in"}
        # What is asked of arrays and of bytes, read or worked out.
        list.size * 100 + list.max * 10 + list.first => 397
        raw.length => 2
        raw[1] => 254
        singles.last => 0.2
        list[n - 1] => 9
        [n, 256, 7].size + [n, 256].last => 259
        [[256, 1], [n]][0][1] => 1
        # Sizes that are known before anything is read.
        sizeof<pair> * 10 + pairs[0].in.b - 11 + raw._sizeof => 24
        bitsizeof<b7> => 7
        "#,
    );
}

#[test]
fn instances_are_in_the_order_they_are_declared_with_the_names_they_say() {
    // Whole descriptions, and what is in the data of their files.
    let rows = r#"
        # A number is given the name that its instance says.
        seq: [{id: a, type: u1, repeat: eos}], instances: {named: {value: 'a[0]', enum: kind}, not: {value: 'a[1]', enum: kind}, far: {value: 'a[0]', enum: 'deep::kind'}},
            types: {deep: {enums: {kind: {1: other}}}}, enums: {kind: {1: one}}
          => 0102 => {"a":[1,2],"named":{"name":"one","value":1},"not":2,"far":{"name":"other","value":1}}
        # Wherever they come from.
        seq: [{id: a, type: u1}, {id: b, type: part}],
            instances: {first: {value: last_read.c + a}, far: {pos: 2, type: u1}, second: {value: '[far, 300]'}, last_read: {pos: 1, type: part}, third: {value: a}},
            types: {part: {seq: [{id: c, type: u1}], instances: {twice: {value: c * 2}, again: {pos: 0, type: u1}, thrice: {value: c * 3}}}}
          => 010507 => {"a":1,"b":{"c":5,"twice":10,"again":1,"thrice":15},"first":6,"far":7,"second":[7,300],"last_read":{"c":5,"twice":10,"again":1,"thrice":15},"third":1}
        # What needs a value that is not there cannot be worked out, and is
        # told. What is only not there is not.
        seq: [{id: a, type: u1}, {id: b, type: u1, if: a == 1}],
            instances: {held: {value: a, if: a == 1}, not_read: {value: b}, is_there: {value: a, if: held == 1}, uses: {value: b + 1}}
          => 0102 => {"a":1,"b":2,"held":1,"not_read":2,"is_there":1,"uses":3}
        => 03 => {"a":3}; uses (t/uses): it cannot be worked out: value of what was not read
        # Each value that a file does not let work out is told.
        seq: [{id: count, type: u1}, {id: all, type: one, repeat: expr, repeat-expr: count}], instances: {far: {pos: 200, type: u1}, near: {value: far}},
            types: {one: {seq: [{id: a, type: u1}], instances: {ratio: {value: 12 / a}, nth: {value: '_parent.all[a]'}, number: {value: '"x".to_i + a', if: a == 3}, seen: {value: '_parent.as<one>', if: a == 3}}}}
          => 03000203 => {"count":3,"all":[{"a":0,"nth":{"path":"all/0"}},{"a":2,"ratio":6,"nth":{"path":"all/2"}},{"a":3,"ratio":4}]}
            ; all/0/ratio (t::one/ratio): it cannot be worked out: division by zero
            ; all/2/nth (t::one/nth): it cannot be worked out: index 3 out of range for length 3
            ; all/2/number (t::one/number): it cannot be worked out: integer "x" in base 10
            ; all/2/seen (t::one/seen): it cannot be worked out: a structure of type t as one
            ; near (t/near): it cannot be worked out: `far`, which was left out
        # And once by its name when no file would.
        seq: [{id: all, type: one, repeat: eos}], instances: {stream: {value: _io}},
            types: {one: {seq: [{id: a, type: u1}, {id: s, size: a}], instances: {size: {value: s._sizeof}, at: {value: _io.pos}, sum: {value: a + "x"}, good: {value: a}}}}
          => 000000 => {"all":[{"a":0,"s":"","good":0},{"a":0,"s":"","good":0},{"a":0,"s":"","good":0}]}
            ; all/0/size (t::one/size): not known how to work it out: size of a type, and so are 2 others
            ; all/0/at (t::one/at): not known how to work it out: `_io.pos` that depends on when it is asked, and so are 2 others
            ; all/0/sum (t::one/sum): not known how to work it out: `+` does not apply to int and str, and so are 2 others
            ; stream (t/stream): not known how to work it out: a stream as a value
        # Where the stream of `m` stands is told by none of its names. The one
        # of `l`, which has bytes of its own, stays where it ended.
        seq: [{id: a, type: u1}, {id: m, type: m}, {id: z, type: u1}],
            types: {m: {seq: [{id: l, type: l}, {id: b, type: u1}], instances: {i: {value: _root.m.l._io.pos}, j: {value: _root.m._io.pos}, size: {value: _root.m.l._io.size}}}, l: {seq: [{id: x, type: u1}]}}
          => 0203010504 => {"a":2,"m":{"l":{"x":3},"b":1,"size":5},"z":5}
            ; m/i (t::m/i): not known how to work it out: `_io.pos` that depends on when it is asked
            ; m/j (t::m/j): not known how to work it out: `_io.pos` that depends on when it is asked
        seq: [{id: a, type: u1}, {id: m, type: m}, {id: z, type: u1}],
            types: {m: {seq: [{id: l, type: l, size: 2}, {id: b, type: u1}], instances: {i: {value: _root.m.l._io.pos}, eof: {value: _root.m.l._io.eof}}}, l: {seq: [{id: x, type: u1}]}}
          => 0203010504 => {"a":2,"m":{"l":{"x":3},"b":5,"i":1,"eof":false},"z":4}
        # One computed from itself is an error and not a hang.
        seq: [{id: a, type: u1}], instances: {itself: {value: itself}, one: {value: two + 1}, two: {value: three}, three: {value: one, if: one > 0}, good: {value: a}}
          => 01 => {"a":1,"good":1}; itself (t/itself): it is computed from itself; one (t/one): it is computed from itself; two (t/two): it is computed from itself; three (t/three): it is computed from itself
        # A structure knows what holds it and what it was handed.
        seq: [{id: n, type: u1}, {id: a, type: 'part(n + 1, _root)'}, {id: list, type: 'part(_index * 10, a)', repeat: expr, repeat-expr: 2}, {id: alone, type: 'part(0, _root)', parent: false}],
            types: {part: {params: [{id: given, type: u2}, {id: other, type: struct}], seq: [{id: c, type: u1}], instances: {sum: {value: given + c}, up: {value: _parent}, top: {value: _root.n}, sent: {value: other}}}}
          => 0401020309 => {"n":4,"a":{"c":1,"sum":6,"up":{"path":""},"top":4,"sent":{"path":""}},"list":[{"c":2,"sum":2,"up":{"path":""},"top":4,"sent":{"path":"a"}},{"c":3,"sum":13,"up":{"path":""},"top":4,"sent":{"path":"a"}}],"alone":{"c":9,"sum":9,"top":4,"sent":{"path":""}}}
        # So does one in another in a list.
        seq: [{id: outers, type: outer, repeat: eos}],
            types: {outer: {seq: [{id: inner, type: inner}], instances: {a: {value: 5}}}, inner: {seq: [{id: c, type: u1}], instances: {up: {value: _parent}, sum: {value: _parent.a + c}, above: {value: _parent._parent}}}}
          => 0102 => {"outers":[{"inner":{"c":1,"up":{"path":"outers/0"},"sum":6,"above":{"path":""}},"a":5},{"inner":{"c":2,"up":{"path":"outers/1"},"sum":7,"above":{"path":""}},"a":5}]}
        # One that holds no field is of the type that its choice took.
        seq: [{id: tags, type: u1, repeat: expr, repeat-expr: 3}, {id: bodies, type: {switch-on: 'tags[_index]', cases: {1: 'one(5)', 2: 'two(6)', _: none}}, size: 1, repeat: expr, repeat-expr: 3}],
            types: {one: {params: [{id: p, type: u1}], instances: {x: {value: p + 1}}}, two: {params: [{id: p, type: u1}], instances: {y: {value: p + 2}}}, none: {}}
          => 020103000000 => {"tags":[2,1,3],"bodies":[{"y":8},{"x":6},{}]}
        "#;
    let rows = rows.replace("\n            ; ", "; ");
    computes(
        "{meta: {id: t, endian: le, encoding: ASCII}, $}\n",
        &Functions::new(),
        &rows,
    );
}

/// No field says which type an empty structure is of, and the one after it,
/// known by then for a structure that computes nothing, is not in it.
#[test]
fn a_structure_without_a_field_has_what_it_computes() {
    let source = "
seq: [{id: a, type: some(false)}, {id: b, type: some(true)}]
types:
  some:
    params: [{id: with, type: bool}]
    seq: [{id: none, type: none, if: with}, {id: x, type: u1}]
  none: {instances: {said: {value: '\"so\"'}}}
";
    let expected = r#"{"a":{"x":1},"b":{"none":{"said":"so"},"x":2}}"#;
    assert_eq!(data(source, &[1, 2]), expected);
}

#[test]
fn a_stream_says_its_size_and_where_it_stands() {
    // `here` is asked for by the size of the third field, `late` by nothing.
    let source = "
seq: [{id: a, type: strz}, {id: b, type: b4}, {id: c, size: here - 3}, {id: d, type: part, size: 4}, {id: e, type: part}]
instances: {here: {value: _io.pos}, late: {value: _io.pos}, size: {value: _io.size}, over: {value: _io.eof}}
types:
  part:
    seq: [{id: f, type: u1}, {id: g, type: u1, if: not _io.eof and more}]
    instances: {more: {value: _io.pos < 3}, size: {value: _io.size}, above: {value: _parent._io.size}, after: {value: _io.pos}}
";
    let why = "not known how to work it out: `_io.pos` that depends on when it is asked";
    let expected = concat!(
        r#"{"a":"ab","b":1,"c":"cc","d":{"f":7,"g":8,"more":true,"size":4,"above":11,"after":2},"#,
        r#""e":{"f":6,"more":false,"size":11,"above":11},"here":4,"late":10,"size":11,"over":false}"#
    );
    assert_eq!(
        data(source, &bytes("'ab' 0010cc 07080909 0605")),
        format!("{expected}; e/after (t::part/after): {why}")
    );

    // Not when something else may have asked: in each, `x` may be asked for
    // first at another place than the one a field of the sequence shows.
    for seen in [
        // By what is checked of a field once it is read, or by one of
        // several values, which may not be looked at.
        "{id: b, type: u1, valid: {expr: _ < x}}",
        "{id: b, type: u1, valid: {any-of: [1, x]}}",
        // By what ends a repetition, a case, and an instance that is read.
        "{id: b, type: u1, repeat: until, repeat-until: _ < x}",
        "{id: b, type: {switch-on: a, cases: {x: u1, _: s1}}}",
        "{id: b, size: far}, {id: c, type: u1}",
    ] {
        // The same, when a field that comes after shows another place.
        for after in ["", ", {id: e, size: x - x}"] {
            let source = format!(
                "seq: [{{id: a, type: u1}}, {seen}{after}]\ninstances: {{x: {{value: _io.pos}}, far: {{pos: x, type: u1}}}}\n"
            );
            let found = data(&source, &[0, 1, 2, 3]);
            assert!(
                found.contains(&format!("; x (t/x): {why}")),
                "{seen}{after}: {found}"
            );
        }
    }

    // It is not at its end while bits are left.
    for (bits, expected) in [
        (4, r#"{"a":5,"over":false}"#),
        (8, r#"{"a":95,"over":true}"#),
    ] {
        assert_eq!(
            data(
                &format!(
                    "seq: [{{id: a, type: b{bits}}}]\ninstances: {{over: {{value: _io.eof}}}}\n"
                ),
                &[0x5f]
            ),
            expected
        );
    }

    // What says where an instance is asks before the stream moves there: `x`
    // is where the sequence ended, whoever asks first. Its size, and what the
    // structure that is there says, ask later.
    let far = |far: &str| {
        data(
            &format!(
                "seq: [{{id: a, type: u2be}}]\ninstances: {{x: {{value: _io.pos}}, far: {far}\n"
            ),
            &[1, 2, 3, 4],
        )
    };
    assert_eq!(
        far("{pos: x + 1, type: u1, if: x > 0}}"),
        r#"{"a":258,"x":2,"far":4}"#
    );
    for keys in [
        "{pos: 1, size: x}}",
        "{pos: 1, type: u1, repeat: expr, repeat-expr: x}}",
        "{pos: 1, type: in}}\ntypes: {in: {seq: [{id: d, size: up}], instances: {up: {value: _parent.x}}}}",
    ] {
        let found = far(keys);
        assert!(
            found.contains(&format!("; x (t/x): {why}")),
            "{keys}: {found}"
        );
    }
}

/// So many instances, `x1` and after, each from the one before it: `LAST`
/// stands for its name. `x0` is `first`.
fn chain(first: &str, next: &str, times: usize) -> String {
    let one = format!(", x#: {{value: '{}'}}", next.replace("LAST", "x#-"));
    let all = numbered(1..=times, "", &one);
    format!("seq: [{{id: a, type: u1}}]\ninstances: {{x0: {{value: '{first}'}}{all}}}\n")
}

#[tag(slow)]
#[test]
fn what_takes_more_steps_than_a_file_is_given_is_an_error() {
    // Each is twice the one before.
    let doubled = |times: usize| chain("\"0123456789abcdef\"", "LAST + LAST", times);
    let few = data(&doubled(8), &[1]);
    assert!(few.ends_with(&("0123456789abcdef".repeat(256) + "\"}")));
    for times in [20, 200] {
        let Err(Unwritten::TooMuch(error)) = both(&doubled(times), &[1]) else {
            panic!("{times}: something was written")
        };
        assert_eq!(
            error.to_string(),
            format!(
                "what is computed from it takes more than {} steps",
                error.steps
            )
        );
    }
    // And with nothing long, but what is written: each holds twice the list
    // before it.
    assert!(matches!(
        both(&chain("[a, a]", "[LAST, LAST]", 64), &[1]),
        Err(Unwritten::TooMuch(_))
    ));
    // Bytes of the file that are written again and again.
    let same = |times: usize| {
        both(
            &chain("a", "a", times).replace("type: u1", "size-eos: true"),
            &vec![7; 40_000],
        )
    };
    assert!(same(100).unwrap().json.len() > 100 * 80_000);
    assert!(matches!(same(200), Err(Unwritten::TooMuch(_))));
}

#[test]
fn what_each_value_takes_is_counted_once() {
    // Asked for twice by the next, in two ways: without keeping them, the
    // last is 2^200 additions.
    let last = (0..200).fold(1, |last, _| last * 2 % 1000);
    let found = data(&chain("a", "(LAST + LAST) % 1000", 200), &[1]);
    assert!(found.ends_with(&format!(",\"x200\":{last}}}")), "{found}");
    // A table that every structure looks into is not copied for each: it
    // would be more steps than this file is given.
    let numbers: Vec<String> = (0..2000).map(|n| (n * 7).to_string()).collect();
    let table = format!(
        "seq: [{{id: all, type: one, repeat: eos}}]\ninstances: {{table: {{value: '[{}]'}}}}\ntypes: {{one: {{seq: [{{id: v, type: u1}}], instances: {{found: {{value: '_root.table[v] + _root.table.size'}}}}}}}}\n",
        numbers.join(", ")
    );
    assert!(data(&table, &vec![9; 20_000]).starts_with(r#"{"all":[{"v":9,"found":2063},"#));
    // Each element asks for the one after it: the first needs them all.
    let source = "
seq: [{id: all, type: one(_index), repeat: eos}]
instances: {sum: {value: 'all[0].sum'}}
types: {one: {params: [{id: i, type: u4}], seq: [{id: v, type: u1}], instances: {sum: {value: 'i + 1 < _root.all.size ? v + _root.all[i + 1].sum : v'}}}}
";
    let found = data(source, &vec![3; 10_000]);
    assert!(found.starts_with(r#"{"all":[{"v":3,"sum":30000},{"v":3,"sum":29997},"#));
    assert!(found.ends_with(r#"{"v":3,"sum":3}],"sum":30000}"#));
}

#[tag(slow)]
#[test]
fn values_nest_as_deep_as_an_expression_does() {
    // Each list holds the one before it: written, they would nest as deep
    // as the description is long. The second chain takes the list back out
    // of the one that holds it.
    let lists = chain("[a, 256]", "[LAST]", 5000);
    let more = "same: {value: 'x5000 == x5000'}, equal: {value: 'x2 == [[[a, 256]]] and x2 != [[[a, 257]]]'}";
    let found = both(
        &lists.replace("instances: {", &format!("instances: {{{more}, ")),
        &[7],
    )
    .unwrap();
    assert!(found.json.contains(&format!(
        "\"x63\":{}7,256{}",
        "[".repeat(64),
        "]".repeat(64)
    )));
    assert!(!found.json.contains("\"x64\":") && found.json.contains("\"equal\":true"));
    let lines: Vec<String> = found.uncomputed.iter().map(ToString::to_string).collect();
    for name in ["x64", "x5000", "same"] {
        let line = format!(
            "{name} (t/{name}): not known how to work it out: lists nested more than 64 deep"
        );
        assert!(lines.contains(&line), "{name}");
    }
    let back = both(&chain("[a]", "[[LAST[0]]]", 5000), &[7]).unwrap();
    assert!(back.uncomputed.iter().any(|one| {
        one.to_string()
            .starts_with("x5000 (t/x5000): not known how")
    }));
    // One expression inside another, each as deep as the parser reads, on
    // the stack of the thread of a test. The last is asked for first.
    let deep = format!("{}LAST{}", "(1 + ".repeat(30), ")".repeat(30));
    let source = chain("a", &deep, 100).replace("instances: {", "instances: {y: {value: x100}, ");
    let found = data(&source, &[1]);
    assert!(
        found.starts_with(r#"{"a":1,"y":3001,"x0":1,"x1":31,"#),
        "{found}"
    );
    // What is told of a long value is not as long.
    let source = "seq: [{id: a, type: str, size-eos: true}]\ninstances: {number: {value: a.to_i}, cast: {value: a.as<u1>}}\n";
    let found = both(source, &[b'x'; 5000]).unwrap().uncomputed;
    assert_eq!(found.len(), 2);
    for line in found.iter().map(ToString::to_string) {
        assert!(line.contains("xxxxxxxxxx") && line.len() < 200, "{line}");
    }
}

/// The data of a file read with a description whose first type is given
/// these values for its parameters.
fn given(description: &str, values: &[(&str, &str)], input: &[u8]) -> String {
    let library = library(&described(description));
    let values: Vec<_> = values
        .iter()
        .map(|&(name, value)| (name.to_string(), value.into()))
        .collect();
    let given = Given::of(&library, &values).unwrap_or_else(|unfit| panic!("{unfit:?}"));
    let lowered = lower_given(&given).unwrap_or_else(|refused| panic!("{refused:?}"));
    let parsed = run(&lowered.plan, input).unwrap().expect("a match");
    // What is given is no field of the file, and is not in its data.
    let read = json(&lowered, &parsed, input).unwrap();
    assert!(
        values
            .iter()
            .all(|(name, _)| !read.contains(&format!("\"{name}\":"))),
        "{read}"
    );
    let known = Known::of(&library, &lowered).expect("something computed");
    let known = Arc::new(known.given(given.values().to_vec()));
    let written = with_computed((&library, &known), &lowered, &parsed, input).expect("too much");
    assert_eq!(written.uncomputed, []);
    written.json
}

#[test]
fn a_value_is_computed_from_what_the_first_type_was_given() {
    let source = "
params: [{id: n, type: u2}, {id: kind, type: u1, enum: kinds}, {id: word, type: str}, {id: raw, type: bytes}, {id: loose}, {id: ratio, type: f8}, {id: flag, type: b1}]
seq: [{id: part, type: part}]
instances:
  double: {value: n * 2}
  is_dog: {value: 'kind == kinds::dog'}
  same_kind: {value: kind}
  back: {value: word.reverse}
  same_raw: {value: raw}
  first: {value: 'raw[0]'}
  same_loose: {value: loose}
  half: {value: ratio / 2}
  neither: {value: not flag}
types: {part: {seq: [{id: a, type: u1}], instances: {by_root: {value: _root.n + a}, by_parent: {value: _parent.word.length}}}}
enums: {kinds: {1: cat, 2: dog}}
";
    let values = [
        ("n", "300"),
        ("kind", "dog"),
        ("word", "abc"),
        ("raw", "0aff"),
        ("loose", "01"),
        ("ratio", "2.5"),
        ("flag", "true"),
    ];
    let expected = concat!(
        r#"{"part":{"a":7,"by_root":307,"by_parent":3},"double":600,"is_dog":true,"same_kind":{"name":"dog","value":2},"back":"cba","#,
        r#""same_raw":"0aff","first":10,"same_loose":"01","half":1.25,"neither":false}"#
    );
    assert_eq!(given(source, &values, &[7]), expected);
    // Read again, it computes from what its field gives.
    let again = "
params: [{id: n, type: u1}]
seq: [{id: a, type: u1}, {id: sub, type: t(n - 1), if: n > 0}]
instances: {double: {value: n * 2}, of_root: {value: _root.n}}
";
    let expected = r#"{"a":7,"sub":{"a":8,"sub":{"a":9,"double":0,"of_root":2},"double":2,"of_root":2},"double":4,"of_root":2}"#;
    assert_eq!(given(again, &[("n", "2")], &[7, 8, 9]), expected);
}
