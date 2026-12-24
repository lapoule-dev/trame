//! Values that were not those of Kaitai, by both engines. What each
//! description gives was worked out by hand from the bytes, by what the
//! user guide says: an instance is worked out when it is first asked for,
//! once, and `_io.pos` is where the stream stands then.

use trame_cli::{Arg, Engine, Functions, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The data of these bytes, the same by both engines, or why there is none.
#[track_caller]
fn read(description: &str, input: &[u8]) -> String {
    let library = match import(description) {
        Ok(first) => Library::alone(first),
        Err(error) => panic!("{error}\n{description}"),
    };
    let [one, other] = [Engine::Reference, Engine::Compiled].map(|engine| {
        let parser = Parser::new(&library, engine).map_err(|error| error.to_string())?;
        let data = parser.data(input).map_err(|error| error.to_string())?;
        data.map(|data| data.json).ok_or("no match".to_string())
    });
    assert_eq!(one, other, "the engines differ\n{description}");
    one.unwrap_or_else(|why| why)
}

/// The bytes 0, 1, 2 and so on, each of which is its place.
fn places(count: u8) -> Vec<u8> {
    (0..count).collect()
}

/// A description of these fields, one to a line, and of these other keys.
fn with(fields: &[&str], keys: &str) -> String {
    let fields = fields.iter().map(|field| format!("  - {{{field}}}\n"));
    let fields: String = fields.collect();
    format!("meta: {{id: t, endian: le}}\nseq:\n{fields}{keys}")
}

/// Holds descriptions of these keys to what they give of the first bytes.
#[track_caller]
fn all_give(keys: &str, cases: &[(&[&str], &str)]) {
    for (fields, wanted) in cases {
        let description = with(fields, keys);
        assert_eq!(read(&description, &places(12)), *wanted, "{description}");
    }
}

/// `l` takes two bytes, and `w` is where its stream stands.
const L: &str = "types:
  l:
    seq: [{id: b, size: 2}]
    instances: {w: {value: _io.pos}, twice: {value: w + w}}
  asks:
    seq: [{id: b, size: 2}, {id: c, type: u1, if: w == 2}]
    instances: {w: {value: _io.pos}}
";

#[test]
fn a_structure_is_asked_where_its_stream_stands_by_the_next_field() {
    all_give(
        L,
        &[
            // Asked at once: the stream stands where `l` ended, and that is
            // kept for the fields that follow.
            (
                &["id: l, type: l", "id: z, size: l.w", "id: y, size: l.w"],
                r#"{"l":{"b":"0001"},"z":"0203","y":"0405"}"#,
            ),
            (
                &["id: l, type: l", "id: z, size: l.twice"],
                r#"{"l":{"b":"0001"},"z":"02030405"}"#,
            ),
            // It asked for it itself, or has bytes of its own: from then on
            // the number is the same.
            (
                &["id: l, type: asks", "id: a, type: u1", "id: z, size: l.w"],
                r#"{"l":{"b":"0001","c":2,"w":2},"a":3,"z":"0405"}"#,
            ),
            (
                &[
                    "id: l, type: l, size: 3",
                    "id: a, type: u1",
                    "id: z, size: l.w",
                ],
                r#"{"l":{"b":"0001"},"a":3,"z":"0405"}"#,
            ),
            // Each element where it ended, for the condition that ends the
            // repetition, and the last for the next field.
            (
                &[
                    "id: l, type: l, repeat: until, repeat-until: _.w == 4",
                    "id: z, size: l.last.w",
                ],
                r#"{"l":[{"b":"0001"},{"b":"0203"}],"z":"04050607"}"#,
            ),
        ],
    );
}

#[test]
fn an_instance_is_kept_from_the_field_that_asks_first() {
    let w = "instances: {w: {value: _io.pos}, more: {value: w + 1}}\n";
    all_give(
        w,
        &[
            // It is 1 once the first element is read, and stays so. The data
            // does not say it where `_` was looked at before.
            (
                &[
                    "id: x, type: u1, repeat: until, repeat-until: w == 3 or _ == 4",
                    "id: z, size: w",
                ],
                r#"{"x":[0,1,2,3,4],"z":"05","w":1,"more":2}"#,
            ),
            (
                &[
                    "id: x, type: u1, repeat: until, repeat-until: _ == more",
                    "id: z, size: w",
                ],
                r#"{"x":[0,1,2],"z":"03"}"#,
            ),
            // One that a round may not reach is worked out in the first that
            // does.
            (
                &[
                    "id: x, type: u1, repeat: until, repeat-until: _ >= 1 and w == 2",
                    "id: a, type: u1",
                    "id: z, size: w",
                ],
                r#"{"x":[0,1],"a":2,"z":"0304"}"#,
            ),
            (
                &[
                    "id: x, type: u1, valid: {expr: w == 1}",
                    "id: a, type: u1",
                    "id: z, size: w",
                ],
                r#"{"x":0,"a":1,"z":"02","w":1,"more":2}"#,
            ),
            (
                &[
                    "id: x, type: u1, repeat: expr, repeat-expr: 3, valid: {expr: w == 1}",
                    "id: z, size: w",
                ],
                r#"{"x":[0,1,2],"z":"03","w":1,"more":2}"#,
            ),
        ],
    );
    // Its size is worked out once its position is gone to.
    let at = "instances: {w: {value: _io.pos}, i: {pos: 3, size: w}}\n";
    all_give(
        at,
        &[(
            &["id: a, type: u1, if: 'i[0] == 3'", "id: z, size: w"],
            r#"{"a":0,"z":"010203","i":"030405"}"#,
        )],
    );
}

#[test]
fn an_instance_that_is_read_is_read_where_it_is_first_asked_for() {
    let r = "instances: {r: {pos: _io.pos + 1, type: u1}}\n";
    all_give(
        r,
        &[
            // The stream stands at 1 by then, and `r` is no element of `x`.
            (
                &[
                    "id: x, type: u1, repeat: until, repeat-until: _ == r",
                    "id: z, size: r",
                ],
                r#"{"x":[0,1,2],"z":"0304","r":2}"#,
            ),
            (
                &["id: x, type: u1, valid: {expr: r == 2}", "id: z, size: r"],
                r#"{"x":0,"z":"0102","r":2}"#,
            ),
        ],
    );
}

/// Strings that say where the stream stands are kept as numbers are.
#[test]
fn a_string_is_kept_from_where_it_is_first_asked_for() {
    let l = "types:
  l: {seq: [{id: b, size: 2}], instances: {n: {value: _io.pos.to_s}}}
  own:
    seq: [{id: b, size: 2}, {id: c, size: n.length}]
    instances: {n: {value: _io.pos.to_s}}
";
    let next = ["id: l, type: l", "id: z, size: l.n.to_i"];
    let own = ["id: l, type: own", "id: a, type: u1", next[1]];
    let apart = ["id: l, type: l, size: 3", "id: a, type: u1", next[1]];
    all_give(
        l,
        &[
            (
                &[next[0], next[1], "id: y, size: l.n.to_i"],
                r#"{"l":{"b":"0001"},"z":"0203","y":"0405"}"#,
            ),
            (
                &own,
                r#"{"l":{"b":"0001","c":"02","n":"2"},"a":3,"z":"0405"}"#,
            ),
            (&apart, r#"{"l":{"b":"0001"},"a":3,"z":"0405"}"#),
        ],
    );
    let m = "instances: {n: {value: _io.pos.to_s}}
types:
  m: {seq: [{id: q, size: _parent.n.to_i}, {id: r, size: _parent.n.to_i}]}
";
    let last = "id: z, size: n.to_i";
    all_give(
        m,
        &[
            // By the structure below, before it reads anything.
            (
                &["id: a, type: u1", "id: m, type: m", last],
                r#"{"a":0,"m":{"q":"01","r":"02"},"z":"03","n":"1"}"#,
            ),
            // By the one above, before the other: it is that everywhere.
            (
                &[
                    "id: a, type: u1",
                    "id: g, size: n.to_i",
                    "id: m, type: m",
                    last,
                ],
                r#"{"a":0,"g":"01","m":{"q":"02","r":"03"},"z":"04","n":"1"}"#,
            ),
            // By the first element: one that is read again is what it was.
            (
                &[
                    "id: a, type: u1",
                    "id: m, type: m, repeat: expr, repeat-expr: 2",
                    "id: z, size: 'm[1].r[0]'",
                ],
                r#"{"a":0,"m":[{"q":"01","r":"02"},{"q":"03","r":"04"}],"z":"05060708","n":"1"}"#,
            ),
        ],
    );
}

/// A string is made to be compared, even with what it can never be.
#[test]
fn what_is_compared_is_asked_for_though_it_can_be_no_such_string() {
    let keys = "instances: {w: {value: _io.pos}, s: {value: '\"b\" + w.to_s'}}\n";
    for asked in [
        "s == \"a2\"",
        "s.reverse == \"x\"",
        "s + \"a\" == \"b\"",
        "\"a\" + s == \"b\"",
        "s + s == \"a\"",
        "s + s + \"a\" == \"b\"",
        "f\"{s}a\" == \"b\"",
        "w.to_s == \"x\"",
    ] {
        let first = format!("id: a, size: '{asked} ? 1 : 2'");
        let description = with(&[&first, "id: z, size: w + 1"], keys);
        let wanted = r#"{"a":"0001","z":"02","w":0,"s":"b0"}"#;
        assert_eq!(read(&description, &places(12)), wanted, "{asked}");
    }
}

/// Kaitai works the arguments of a type out when it makes the structure,
/// whether that uses them or not: here only the last field shows it.
#[test]
fn an_argument_is_asked_for_whether_the_type_uses_it_or_not() {
    let types = |of: &str, uses: &str| {
        format!(
            "instances:
  w: {{value: _io.pos}}
  l: {{value: '[w, 9]'}}
  t: {{value: w.to_s}}
  r: {{pos: _io.pos, type: g}}
  ra: {{pos: _io.pos, type: g, repeat: expr, repeat-expr: 2}}
  rb: {{pos: _io.pos, size: 2}}
  n: {{pos: _io.pos, type: u1}}
types:
  g: {{seq: [{{id: v, type: u1}}]}}
  d: {{params: [{{id: p, type: {of}}}], seq: [{{id: b, type: u1}}{uses}]}}
"
        )
    };
    // What is handed, by the structure that has it and by one below it,
    // what the type may ask of it, and what shows where it was asked for.
    for (own, below, of, uses, shows) in [
        ("[w, 1]", "[_parent.w, 1]", "'u1[]'", "p[0]", "w"),
        ("l", "_parent.l", "'u1[]'", "p[0]", "w"),
        ("[t, l[1].to_s]", "[_parent.t]", "'str[]'", "p[0].to_i", "w"),
        ("t", "_parent.t", "str", "p.to_i", "w"),
        (
            "[w].as<bytes>",
            "[_parent.w].as<bytes>",
            "bytes",
            "p[0]",
            "w",
        ),
        ("[n]", "[_parent.n]", "'u1[]'", "p[0]", "n"),
        ("r", "_parent.r", "g", "p.v", "r.v"),
        ("ra", "_parent.ra", "'g[]'", "p[0].v", "ra[0].v"),
        ("rb", "_parent.rb", "bytes", "p[0]", "rb[0]"),
        ("r._io", "_parent.r._io", "io", "p.size - 11", "r.v"),
    ] {
        let used = format!(", {{id: q, size: '{uses}'}}");
        let last = format!("id: z, size: '{shows}'");
        for (uses, x, z) in [
            ("", r#"{"b":1}"#, "02"),
            (&used, r#"{"b":1,"q":"02"}"#, "03"),
        ] {
            let keys = types(of, uses);
            let held = format!("{keys}  e: {{seq: [{{id: x, type: 'd({below})'}}]}}\n");
            for (keys, field, x) in [
                (keys, format!("id: x, type: 'd({own})'"), x.to_string()),
                (held, "id: x, type: e".to_string(), format!("{{\"x\":{x}}}")),
            ] {
                let description = with(&["id: a, type: u1", &field, &last], &keys);
                let data = read(&description, &places(12));
                let wanted = format!(r#"{{"a":0,"x":{x},"z":"{z}""#);
                assert!(data.starts_with(&wanted), "{data}\n{description}");
            }
        }
    }
}

/// One that cannot be made is no match where the type uses it, whichever
/// of its uses comes first.
#[test]
fn an_argument_that_cannot_be_made_where_it_is_asked_for_is_not_there() {
    let keys = |uses: &str| {
        format!(
            "instances: {{t: {{value: '_io.pos.to_s.substring(0, 2)'}}}}
types: {{d: {{params: [{{id: p, type: str}}], seq: [{{id: q, size: '{uses}'}}]}}}}
"
        )
    };
    let after = |count: u8, uses: &str| {
        let first = format!("id: a, size: {count}");
        read(
            &with(&[&first, "id: x, type: d(t)"], &keys(uses)),
            &places(14),
        )
    };
    for uses in [
        "p.length",
        "p.length + p.to_i - 10",
        "p.reverse.length",
        "p == \"x\" ? 1 : 2",
    ] {
        assert_eq!(after(1, uses), "no match", "{uses}");
        let wanted = r#"{"a":"00010203040506070809","x":{"q":"0a0b"},"t":"10"}"#;
        assert_eq!(after(10, uses), wanted, "{uses}");
    }
    // Nor is it what the element before was handed.
    let each = |least: u8| {
        let part = format!("(t + \\\"ab\\\").substring(0, {least} + _index)");
        let x = format!("id: x, type: \"d({part})\", repeat: expr, repeat-expr: 2");
        let keys = keys("p.length").replace("'_io.pos.to_s.substring(0, 2)'", "_io.pos.to_s");
        read(&with(&["id: a, type: u1", &x], &keys), &places(12))
    };
    assert_eq!(
        each(2),
        r#"{"a":0,"x":[{"q":"0102"},{"q":"030405"}],"t":"1"}"#
    );
    assert_eq!(each(3), "no match");
}

/// `_io` is the stream of the type in every key of an instance that is read
/// in another one: it stands at 4 once `x` is read.
#[test]
fn an_instance_read_in_another_stream_asks_where_its_own_stands() {
    let keys = "instances: {far: {io: b._io, pos: 0, size: _io.pos - 2}}\n\
                types: {held: {seq: [{id: q, type: u1}]}}\n";
    let fields = [
        "id: b, type: held, size: 3",
        "id: x, type: u1, valid: {expr: far.size == 2}",
    ];
    all_give(keys, &[(&fields, r#"{"b":{"q":0},"x":3,"far":"0001"}"#)]);
}

/// A type that is read in one byte order or the other is written twice.
#[test]
fn each_byte_order_asks_where_the_stream_stands() {
    let keys = "types:
  l:
    meta: {endian: {switch-on: _root.a, cases: {0: be, 1: le}}}
    seq: [{id: b, type: u2}, {id: x, type: u1, valid: {expr: r == w}},
      {id: c, type: u1}, {id: y, size: w - 3}]
    instances: {w: {value: _io.pos}, r: {pos: _io.pos, type: u1}}
";
    let of = |first: u8| {
        let input = [first, 1, 0, 3, 4, 5, 6];
        read(&with(&["id: a, type: u1", "id: l, type: l"], keys), &input)
    };
    assert_eq!(
        of(0),
        r#"{"a":0,"l":{"b":256,"x":3,"c":4,"y":"05","w":4,"r":4}}"#
    );
    assert_eq!(
        of(1),
        r#"{"a":1,"l":{"b":1,"x":3,"c":4,"y":"05","w":4,"r":4}}"#
    );
}

#[test]
fn a_key_is_worked_out_once_the_bytes_are_read() {
    let w = "instances: {w: {value: _io.pos}}\n";
    all_give(
        &format!("{w}{L}"),
        &[
            // The key is 3, and not 1: 1 and 2 are 2 and 1 with it.
            (
                &[
                    "id: a, type: u1",
                    "id: x, size: 2, process: xor(w)",
                    "id: z, size: w",
                ],
                r#"{"a":0,"x":"0201","z":"030405","w":3}"#,
            ),
            // Rotated by 3 bits to the left.
            (
                &[
                    "id: a, type: u1",
                    "id: x, size: 2, process: rol(w)",
                    "id: z, size: w",
                ],
                r#"{"a":0,"x":"0810","z":"030405","w":3}"#,
            ),
            // The bytes of a list, made of it.
            (
                &[
                    "id: a, type: u1",
                    "id: x, size: 2, process: 'xor([w, 0])'",
                    "id: z, size: w",
                ],
                r#"{"a":0,"x":"0202","z":"030405","w":3}"#,
            ),
        ],
    );
}

/// The same bytes with 0 first, for which there is no match, and with 1.
#[track_caller]
fn only_with_one(description: &str, rest: &[u8], given: &str) {
    let of = |first: u8| read(description, &[&[first], rest].concat());
    assert_eq!(of(0), "no match", "{description}");
    assert_eq!(of(1), format!("{{\"a\":1,{given}}}"), "{description}");
}

/// `w` stands for something read, and is nothing where `a` is not 1.
#[test]
fn what_an_instance_under_an_if_stands_for_is_nothing_without_it() {
    let types = "\ntypes:
  l: {seq: [{id: b, type: u1}]}
  p: {params: [{id: p, type: l}], seq: [{id: x, size: p.b - 1}]}
  q: {seq: [{id: x, size: _root.w.b - 1}]}
";
    let one = |held: &str, field: &str| {
        let types = if held.contains("type: l") { types } else { "" };
        let keys = format!("instances: {{w: {{value: l, if: a == 1}}}}{types}");
        with(&["id: a, type: u1", held, field], &keys)
    };
    // A structure, whoever asks: a size, a value of a `?:`, a structure
    // that is handed it or that names it from inside.
    let l = "id: l, type: l";
    for (field, given) in [
        ("id: z, size: w.b - 1", r#""z":"03""#),
        ("id: z, size: _root.w.b - 1", r#""z":"03""#),
        ("id: z, size: \"a < 5 ? w.b - 1 : 9\"", r#""z":"03""#),
        ("id: z, type: u1, valid: {min: w.b}", r#""z":3"#),
        ("id: z, type: p(w)", r#""z":{"x":"03"}"#),
        ("id: z, type: q", r#""z":{"x":"03"}"#),
    ] {
        let given = format!(r#""l":{{"b":2}},{given},"w":{{"path":"l"}}"#);
        only_with_one(&one(l, field), &[2, 3, 4], &given);
    }
    // An array, bytes, a string: an element, how many, a method.
    let list = "id: l, type: u1, repeat: expr, repeat-expr: 2";
    let list_of = |z: &str| format!(r#""l":[2,3],"z":"{z}","w":[2,3]"#);
    only_with_one(
        &one(list, "id: z, size: \"w[0]\""),
        &[2, 3, 4, 5],
        &list_of("0405"),
    );
    only_with_one(
        &one(list, "id: z, size: w.size - 1"),
        &[2, 3, 4, 5],
        &list_of("04"),
    );
    let wide = "id: l, type: u2, repeat: expr, repeat-expr: 2";
    let given = r#""l":[2,3],"z":"0405","w":[2,3]"#;
    for size in ["\"w[0]\"", "w.first", "w.size"] {
        let z = format!("id: z, size: {size}");
        only_with_one(&one(wide, &z), &[2, 0, 3, 0, 4, 5], given);
    }
    let many = "id: l, type: l, repeat: expr, repeat-expr: 2";
    let given = r#""l":[{"b":2},{"b":3}],"z":"0405","w":[{"path":"l/0"},{"path":"l/1"}]"#;
    for size in ["\"w[0].b\"", "w.last.b - 1", "w.size"] {
        let z = format!("id: z, size: {size}");
        let description = one(many, &z)
            .replace("size: p.b - 1", "size: 0")
            .replace("_root.w.b - 1", "0");
        only_with_one(&description, &[2, 3, 4, 5], given);
    }
    let bytes = r#""l":"0203","z":"0405","w":"0203""#;
    for size in ["w[0]", "w.length", "w.first"] {
        let z = format!("id: z, size: \"{size}\"");
        only_with_one(&one("id: l, size: 2", &z), &[2, 3, 4, 5], bytes);
    }
    let string = "id: l, type: str, encoding: ASCII, size: 1";
    for cond in [
        "w.to_i == 2",
        "w.length == 1",
        "w.substring(0, 1) == '2'",
        "w.reverse == '2'",
        "w.to_b('ASCII')[0] == 50",
        "(w + 'x').length == 2",
    ] {
        let z = format!("id: z, type: u1, if: \"{cond}\"");
        only_with_one(&one(string, &z), b"2\x04", r#""l":"2","z":4,"w":"2""#);
    }
    // A list that is written, a choice of two and a number, whose text is
    // asked for.
    for (value, cond, given) in [
        ("'[a, 7]'", "w[1] == 7", "[1,7]"),
        ("'a < 5 ? [a, 7] : [a, 8]'", "w[1] == 7", "[1,7]"),
        ("l", "w.to_s == '2'", "2"),
    ] {
        let z = format!("id: z, type: u1, if: \"{cond}\"");
        let description =
            one("id: l, type: u1", &z).replace("value: l", &format!("value: {value}"));
        let given = format!(r#""l":2,"z":4,"w":{given}"#);
        only_with_one(&description, &[2, 4], &given);
    }
    // A stream.
    let stream = one(l, "id: z, size: v.pos").replace("{w:", "{v: {value: _io, if: a == 1}, w:");
    let given = r#""l":{"b":2},"z":"0304","w":{"path":"l"}"#;
    only_with_one(&stream, &[2, 3, 4], given);
}

/// Through another instance too, whichever of the two has the `if`, and
/// from the structure that holds them.
#[test]
fn an_if_counts_through_other_instances() {
    let of = |instances: &str, z: &str| {
        format!(
            "meta: {{id: t, endian: le}}
seq: [{{id: a, type: u1}}, {{id: h, type: h}}, {{id: z, size: {z}}}]
types:
  l: {{seq: [{{id: b, type: u1}}]}}
  h: {{seq: [{{id: l, type: l}}], instances: {instances}}}
"
        )
    };
    let given = r#""h":{"l":{"b":2},"v":{"path":"h/l"},"w":{"path":"h/l"}},"z":"0304""#;
    for instances in [
        "{v: {value: l, if: _parent.a == 1}, w: {value: v, if: _parent.a == 1}}",
        "{v: {value: l, if: _parent.a == 1}, w: {value: v, if: _parent.a < 2}}",
        "{v: {value: l, if: _parent.a < 2}, w: {value: v, if: _parent.a == 1}}",
        "{v: {value: l, if: _parent.a == 1}, w: {value: v}}",
    ] {
        let input = |first: u8| [first, 2, 3, 4];
        let description = of(instances, "h.w.b");
        assert_eq!(read(&description, &input(0)), "no match", "{instances}");
        assert_eq!(
            read(&description, &input(1)),
            format!("{{\"a\":1,{given}}}")
        );
    }
}

/// So it does for bytes and a string: of two instances, each `if` counts.
#[test]
fn an_if_counts_through_other_instances_for_bytes_and_a_string() {
    let bytes = "id: l, size: 2";
    let string = "id: l, type: str, encoding: ASCII, size: 2";
    for (held, cond) in [
        (bytes, "w[0] == 50"),
        (bytes, "w.first == 50"),
        (bytes, "w.length == 2"),
        (string, "w.to_i == 23"),
        (string, "w.substring(0, 1) == '2'"),
    ] {
        for instances in [
            "{v: {value: l, if: a == 1}, w: {value: v}}",
            "{v: {value: l, if: a == 1}, w: {value: v, if: a < 2}}",
            "{v: {value: l, if: a < 2}, w: {value: v, if: a == 1}}",
        ] {
            let z = format!("id: z, type: u1, if: \"{cond}\"");
            let keys = format!("instances: {instances}\n");
            let description = with(&["id: a, type: u1", held, &z], &keys);
            let given = |first: u8| read(&description, &[first, 50, 51, 4]);
            assert_eq!(given(0), "no match", "{cond} {instances}");
            assert!(given(1).contains("\"z\":4"), "{cond} {instances}");
        }
    }
}

/// Nothing is asked of it where nobody needs it, and compared as it is it
/// is equal to nothing.
#[test]
fn an_instance_under_an_if_is_asked_only_where_it_counts() {
    let one = |held: &str, cond: &str| {
        let keys = "instances: {w: {value: l, if: a == 1}}
types:
  l: {seq: [{id: b, type: u1}]}
";
        let z = format!("id: z, type: u1, if: \"{cond}\"");
        read(&with(&["id: a, type: u1", held, &z], keys), &[0, 50, 4])
    };
    let l = "id: l, type: l";
    // A number is one all the same.
    assert_eq!(one("id: l, type: u1", "w == 50"), r#"{"a":0,"l":50,"z":4}"#);
    let (there, absent) = (r#"{"a":0,"l":{"b":50},"z":4}"#, r#"{"a":0,"l":{"b":50}}"#);
    assert_eq!(one(l, "a == 0 or w.b == 50"), there);
    assert_eq!(one(l, "a == 1 and w.b == 50"), absent);
    assert_eq!(one(l, "(a == 1 ? w.b : 50) == 50"), there);
    let string = "id: l, type: str, encoding: ASCII, size: 1";
    let (there, absent) = (r#"{"a":0,"l":"2","z":4}"#, r#"{"a":0,"l":"2"}"#);
    for (cond, wanted) in [
        ("w == '2'", absent),
        ("w != '2'", there),
        ("'2' == w", absent),
        ("'2' != w", there),
        ("w == ''", absent),
        ("w == w", absent),
        ("w == l", absent),
        ("w < '3'", absent),
        ("w < l + 'x'", absent),
    ] {
        assert_eq!(one(string, cond), wanted, "{cond}");
    }
    // Through another that has the `if`, by itself or as well: what it
    // stands for is not looked for either.
    for instances in [
        "{v: {value: l, if: a == 1}, w: {value: v}}",
        "{v: {value: l, if: a == 1}, w: {value: v, if: a == 1}}",
        "{v: {value: k, if: a == 1}, w: {value: v.s, if: a == 1}}",
    ] {
        let keys = format!(
            "instances: {instances}
types: {{k: {{seq: [{{id: s, type: str, encoding: ASCII, size: 1}}]}}}}
"
        );
        let fields = ["id: a, type: u1", string, "id: k, type: k"];
        for cond in ["w == '2'", "w == l", "w < l + 'x'", "_root.w == l"] {
            let z = format!("id: z, type: u1, if: \"{cond}\"");
            let description = with(&[&fields[..], &[&z]].concat(), &keys);
            let given = |first: u8| read(&description, &[first, 50, 50, 4]);
            let read = r#""l":"2","k":{"s":"2"}"#;
            let absent = format!("{{\"a\":0,{read}}}");
            assert_eq!(given(0), absent, "{instances} {cond}");
            assert!(given(1).contains("\"z\":4"), "{instances} {cond}");
        }
    }
    // Bytes, named through the structure too.
    let (there, absent) = (r#"{"a":0,"l":"32","z":4}"#, r#"{"a":0,"l":"32"}"#);
    for (cond, wanted) in [
        ("_root.w == l", absent),
        ("_root.w < [90]", absent),
        ("_root.w != l", there),
        ("w == [50]", absent),
    ] {
        assert_eq!(one("id: l, size: 1", cond), wanted, "{cond}");
    }
}

/// A `?:` between an integer and a float is a float, whichever is taken:
/// `v` is worked out in the data, and `z` is there when a plan finds that
/// the same is over 1.
#[test]
fn a_choice_between_an_integer_and_a_float_is_a_float() {
    let of = |value: &str, more: &str| {
        let keys = format!(
            "instances: {{v: {{value: '{value}'}}{more}}}
types:
  l:
    seq: [{{id: x, type: u1}}, {{id: g, type: f4}}]
    instances: {{h: {{value: x * 0.5}}, k: {{value: 'x == 3 ? x : g'}}, m: {{value: 'x == 3 ? x : n'}}, n: {{value: 1}}}}
"
        );
        let z = format!("id: z, type: u1, if: '({value}) > 1'");
        let fields = [
            "id: c, type: u1",
            "id: n, type: u1",
            "id: g, type: u1",
            "id: f, type: f4",
            "id: l, type: l",
            &z,
        ];
        let input = [1, 3, 5, 0, 0, 0x20, 0x40, 3, 0, 0, 0x20, 0x40, 9];
        let data = read(&with(&fields, &keys), &input);
        assert!(data.contains("\"z\":9"), "{value} is {data}");
        let v = data.split("\"v\":").nth(1).unwrap_or(&data);
        v.split([',', '}']).next().unwrap_or_default().to_string()
    };
    for (value, wanted) in [
        ("(c == 1 ? 3 : 2.5) / 2", "1.5"),
        ("(c == 0 ? 2.5 : 3) / 2", "1.5"),
        ("(c == 0 ? 3 : 2.5) / 2", "1.25"),
        ("(c == 1 ? 3 : -2.5) / 2", "1.5"),
        ("(c == 1 ? 3 : 1 + 2.5) / 2", "1.5"),
        ("(c == 1 ? 3 : (c == 2 ? 1 : 2.5)) / 2", "1.5"),
        ("(c == 1 ? (c == 1 ? 3 : 4) : 2.5) / 2", "1.5"),
        // A field, an instance and a member, each of its own type.
        ("(c == 1 ? n : f) / 2", "1.5"),
        ("(c == 0 ? f : n) / 2", "1.5"),
        ("(c == 1 ? n : -f) / 2", "1.5"),
        ("(c == 1 ? n : l.g) / 2", "1.5"),
        ("(c == 1 ? n : l.h) / 2", "1.5"),
        ("(c == 1 ? n : l.h * n) / 2", "1.5"),
        ("l.k / 2", "1.5"),
        ("(c == 1 ? 3 : f).to_i / 2 + 1", "2"),
        // Two integers are divided as before, `g` too, which is a float in
        // the other type.
        ("(c == 1 ? 7 : 2) / 2", "3"),
        ("(c == 1 ? n + 4 : g) / 2", "3"),
        ("l.m / 2 + 1", "2"),
    ] {
        assert_eq!(of(value, ""), wanted, "{value}");
    }
    assert_eq!(of("w / 2", ", w: {value: 'c == 1 ? n : f'}"), "1.5");
}

/// So is an integer that is handed to a parameter that is a float.
#[test]
fn an_integer_handed_as_a_float_is_a_float() {
    let of = |ty: &str, given: &str| {
        let keys = format!(
            "types:
  p:
    params: [{{id: p, type: {ty}}}]
    seq: [{{id: x, type: u1, if: p / 2 > 1}}]
    instances: {{v: {{value: p / 2}}}}
"
        );
        let z = format!("id: z, type: p({given})");
        read(&with(&["id: n, type: u1", &z], &keys), &[3, 9])
    };
    let half = r#"{"n":3,"z":{"x":9,"v":1.5}}"#;
    for ty in ["f4", "f8", "f4be"] {
        for given in ["n", "3", "3.0"] {
            assert_eq!(of(ty, given), half, "{given} for {ty}");
        }
    }
    assert_eq!(of("u1", "n"), r#"{"n":3,"z":{"v":1}}"#);
}

/// The first of two arguments that ask for the same is the one that reads.
#[test]
fn an_instance_with_no_position_is_read_for_the_first_that_asks() {
    let keys = "instances: {i: {type: u1}, j: {type: u1}}
types: {p: {params: [{id: p, type: u1}, {id: q, type: u1}], seq: [{id: x, size: p, if: q == 2}]}}
";
    let of = |args: &str| {
        let z = format!("id: z, type: \"p({args})\"");
        read(&with(&["id: a, type: u1", &z], keys), &places(8))
    };
    let given = r#"{"a":0,"z":{"x":"03"},"i":2,"j":1}"#;
    assert_eq!(of("j, i + j - 1"), given);
    assert_eq!(of("j, j - j + i"), given);
}

/// A type that nothing defines is read by a function, from a whole byte to a
/// whole byte: what comes after it starts with a new one, and goes on from
/// the bits before it where it is not read.
#[test]
fn bits_after_a_type_that_nothing_defines_start_at_a_whole_byte() {
    let description = "
meta: {id: t, ks-opaque-types: true}
seq: [{id: a, type: b3}, {id: o, type: outside, if: a == 5}, {id: c, type: b5}, {id: d, type: u1}]
";
    let library = Library::alone(import(description).unwrap());
    let one = Library::alone(import("meta: {id: outside}\nseq: [{id: x, type: u1}]\n").unwrap());
    let of = |input: &[u8]| {
        let given = Engine::ALL.map(|engine| {
            let read = Parser::type_of(&one, engine, &Functions::new()).unwrap();
            let functions = Functions::new().with_type("outside", read);
            let parser = Parser::new_with(&library, &[], engine, &functions).unwrap();
            let data = parser.data(input).unwrap();
            data.map_or("no match".to_string(), |data| data.json)
        });
        assert!(given.iter().all(|one| *one == given[0]), "{given:?}");
        given[0].clone()
    };
    let read = of(&[0b1011_1111, 7, 0b0001_1000, 9]);
    assert_eq!(read, r#"{"a":5,"o":{"x":7},"c":3,"d":9}"#);
    assert_eq!(of(&[0b1001_1110, 9]), r#"{"a":4,"c":30,"d":9}"#);
}

/// Where a structure above stands, for one that it holds.
#[test]
fn a_structure_above_is_asked_before_anything_is_read() {
    let of = |seq: &str| {
        format!(
            "instances: {{w: {{value: _io.pos}}}}\ntypes:\n  m:\n    seq: [{seq}]\n    \
             instances: {{at: {{pos: _parent.w + b, size: 1}}}}\n"
        )
    };
    let fields = ["id: a, type: u1", "id: m, type: m", "id: y, size: w"];
    // `m` starts at 1, and `at` is of no concern: `w` is known by then.
    assert_eq!(
        read(
            &with(&fields, &of("{id: z, size: _parent.w}, {id: b, type: u1}")),
            &places(12)
        ),
        r#"{"a":0,"m":{"z":"01","b":2,"at":"03"},"y":"03","w":1}"#
    );
    // With bytes of its own, those are passed over: 4 are read.
    let own = ["id: a, type: u1", "id: m, type: m, size: 3"];
    assert_eq!(
        read(
            &with(&own, &of("{id: b, type: u1}, {id: z, size: _parent.w % 3}")),
            &places(12)
        ),
        r#"{"a":0,"m":{"b":1,"z":"02"},"w":4}"#
    );
}

/// What an instance asks for once everything is read is what it is in the
/// end: `gguf` says so where its tensors start.
#[test]
fn an_instance_asked_for_in_the_end_is_what_the_whole_structure_left() {
    let types = "types:
  info:
    seq: [{id: o, type: u1}]
    instances: {data: {pos: _parent.start + o, size: 1}}
";
    let fields = [
        "id: a, type: u1",
        "id: t, type: info, repeat: expr, repeat-expr: 2",
        "id: pad, size: 1",
    ];
    let input = [9, 0, 1, 9, 0x0a, 0x0b, 0x0c];
    let wanted = r#"{"a":9,"t":[{"o":0,"data":"0a"},{"o":1,"data":"0b"}],"pad":"09","start":4}"#;
    let keys = format!("instances: {{start: {{value: _io.pos}}}}\n{types}");
    assert_eq!(read(&with(&fields, &keys), &input), wanted);
    // The same when a last field asks for it.
    let mut asked = fields.to_vec();
    asked.push("size: 0, if: start < 0");
    assert_eq!(read(&with(&asked, &keys), &input), wanted);
}

/// What an alias names stands in its place, a field as well as what is
/// merged in one.
#[test]
fn a_description_may_be_written_with_aliases() {
    let description = "meta: {id: t, endian: le}
-shared:
  sized: &sized {type: pair, size: 3}
  twice: &twice {repeat: expr, repeat-expr: &two 2}
seq:
  - &first {id: a, type: u1}
  - {id: b, <<: *sized}
  - {<<: [*twice, *sized], id: c, size: *two}
types:
  pair:
    seq: [*first, {id: m, type: u1, valid: &m {min: *two}}, {id: n, type: u1, if: _io.size == 3, valid: *m}]
";
    assert_eq!(
        read(description, &[1, 2, 3, 4, 5, 6, 7, 8]),
        r#"{"a":1,"b":{"a":2,"m":3,"n":4},"c":[{"a":5,"m":6},{"a":7,"m":8}]}"#
    );
    assert_eq!(read(description, &[1, 2, 3, 0, 5, 6, 7, 8]), "no match");
}

/// A name that YAML makes a boolean is `true` or `false`, whatever word it
/// is written as, and with quotes it is that word.
#[test]
fn a_name_that_yaml_makes_a_boolean_is_true_or_false() {
    let description = "meta: {id: on, endian: le}
seq:
  - {id: on, type: YES}
  - {id: a, type: yes, repeat: expr, repeat-expr: 2}
  - {id: 'on', type: u1, enum: TRUE}
  - {id: 'no', type: {switch-on: 'a[0].b', cases: {2: On}}}
types: {yes: {seq: [{id: b, type: u1}]}}
enums: {On: {7: Yes, 8: 'yes', 9: {id: False}}}
instances: {OFF: {value: 'a[1].b'}}
";
    let seven = r#"{"true":{"b":1},"a":[{"b":2},{"b":3}],"on":{"name":"true","value":7},"no":{"b":5},"false":3}"#;
    assert_eq!(read(description, &[1, 2, 3, 7, 5]), seven);
    for (byte, name) in [(8, "yes"), (9, "false")] {
        let named = format!(r#""on":{{"name":"{name}","value":{byte}}}"#);
        let data = read(description, &[1, 2, 3, byte, 5]);
        assert!(data.contains(&named), "{data}");
    }
}

/// A count is not asked for where the `if` of its field says no: `k` is
/// what it was for the field after, in the data as in the plan.
#[test]
fn a_count_is_not_asked_for_where_its_field_is_not_there() {
    let fields = [
        "id: a, type: u1",
        "id: b, type: u1, if: a == 1, repeat: expr, repeat-expr: k",
        "id: c, type: u1",
        "id: d, size: k",
    ];
    let description = with(&fields, "instances: {k: {value: _io.pos}}\n");
    assert_eq!(
        read(&description, &[0, 1, 2, 3]),
        r#"{"a":0,"c":1,"d":"0203","k":2}"#
    );
    assert_eq!(
        read(&description, &[1, 1, 2, 3]),
        r#"{"a":1,"b":[1],"c":2,"d":"03","k":1}"#
    );
    // Of a field that is there with no element, the count was asked for.
    let fields = [
        "id: b, type: u1, repeat: expr, repeat-expr: k",
        "id: c, type: u1",
        "id: d, size: k",
    ];
    let description = with(&fields, "instances: {k: {value: _io.pos}}\n");
    assert_eq!(
        read(&description, &[1, 2]),
        r#"{"b":[],"c":1,"d":"","k":0}"#
    );
}

/// The data says what was kept, whoever asked for it first: a structure
/// inside, or what is worked out once something is read.
#[test]
fn what_was_kept_is_in_the_data_whoever_asked_for_it_first() {
    let a = "id: a, type: u1";
    // By a structure inside, where it starts, or past its bytes when it has
    // its own.
    let inside = |b: &str, types: &str, given: &str| {
        let keys = format!("instances: {{x: {{value: _io.pos}}}}\ntypes: {{{types}}}\n");
        all_give(&keys, &[(&[a, b, "id: z, size: x"], given)]);
    };
    inside(
        "id: b, type: i",
        "i: {seq: [{id: d, size: _parent.x}, {id: c, type: u1}]}",
        r#"{"a":0,"b":{"d":"01","c":2},"z":"03","x":1}"#,
    );
    inside(
        "id: b, type: i, size: 3",
        "i: {seq: [{id: d, size: _parent.x - 2}, {id: c, type: u1}]}",
        r#"{"a":0,"b":{"d":"0102","c":3},"z":"04050607","x":4}"#,
    );
    inside(
        "id: b, type: o",
        "o: {seq: [{id: i, type: i}]}, \
         i: {seq: [{id: d, size: _parent._parent.x}, {id: c, type: u1}]}",
        r#"{"a":0,"b":{"i":{"d":"01","c":2}},"z":"03","x":1}"#,
    );
    // Its bytes are decoded: its own stream starts at 0.
    inside(
        "id: b, type: i, size: 3, process: xor(1)",
        "i: {seq: [{id: d, size: _io.pos + _parent.x - 2}, {id: c, type: u1}]}",
        r#"{"a":0,"b":{"d":"0003","c":2},"z":"04050607","x":4}"#,
    );
    // By the second element, which is the first that is a structure.
    let keys = "instances: {x: {value: _io.pos}}
types: {i: {seq: [{id: d, size: _parent.x}, {id: c, type: u1}]}}
";
    let b = "id: b, type: {switch-on: _index, cases: {0: u1, _: i}}, repeat: expr, repeat-expr: 3";
    let given = r#"{"a":0,"b":[1,{"d":"0203","c":4},{"d":"0506","c":7}],"x":2}"#;
    all_give(keys, &[(&[a, b], given)]);
    // By a key once the bytes are read, by `valid` and by what ends a
    // repetition once the element is.
    let keys = "instances: {x: {value: _io.pos}}
types: {l: {seq: [{id: d, size: 2}]}}
";
    all_give(
        keys,
        &[
            (
                &[a, "id: b, size: 2, process: xor(x)"],
                r#"{"a":0,"b":"0201","x":3}"#,
            ),
            (
                &[
                    a,
                    "id: b, size: 2, process: xor(x), repeat: expr, repeat-expr: 2",
                ],
                r#"{"a":0,"b":["0201","0007"],"x":3}"#,
            ),
            (
                &[a, "id: b, type: u1, valid: {expr: x == 2}"],
                r#"{"a":0,"b":1,"x":2}"#,
            ),
            (
                &[
                    a,
                    "id: b, type: u1, valid: {max: x}, repeat: expr, repeat-expr: 2",
                ],
                r#"{"a":0,"b":[1,2],"x":2}"#,
            ),
            (
                &[a, "id: b, type: l, repeat: until, repeat-until: x > 0"],
                r#"{"a":0,"b":[{"d":"0102"}],"x":3}"#,
            ),
        ],
    );
}

/// What a function is handed is worked out once the bytes are read.
#[test]
fn what_a_function_is_handed_asks_past_its_bytes() {
    let fields = ["id: a, type: u1", "id: b, size: 2, process: shift(x)"];
    let description = with(&fields, "instances: {x: {value: _io.pos}}\n");
    let library = Library::alone(import(&description).unwrap());
    let functions = Functions::new().with("shift", |args| match *args {
        [Arg::Int(by)] => Ok(Box::new(move |bytes: &[u8]| {
            Ok(bytes.iter().map(|byte| byte + by as u8).collect())
        })),
        _ => Err("it takes a number".into()),
    });
    for engine in Engine::ALL {
        let parser = Parser::new_with(&library, &[], engine, &functions).unwrap();
        let data = parser.data(&[0, 1, 2]).unwrap().expect("no match");
        assert_eq!(data.json, r#"{"a":0,"b":"0405","x":3}"#);
    }
}

/// `m` has no position: it moves the stream when `e` asks for it. What was
/// read of `b` does not show that, and where `x` was asked is not told.
#[test]
fn where_a_stream_stands_is_not_told_after_a_structure_that_moved_it() {
    let keys = "instances: {x: {value: _io.pos}}
types:
  i:
    seq: [{id: c, type: u1}, {id: e, type: u1, if: m == 9}]
    instances: {m: {type: u1}, x: {value: 7}}
";
    let fields = [
        "id: a, type: u1",
        "id: b, type: i",
        "id: z, size: x, if: b.x == 7",
    ];
    let given = r#"{"a":0,"b":{"c":1,"m":2,"x":7},"z":"030405"}"#;
    all_give(keys, &[(&fields, given)]);
}

/// Each structure asks for an instance and for the one after it, and is in
/// the one that asks for the two after: where each was asked is looked for
/// through all of them, one inside the other.
#[test]
fn who_asked_first_is_looked_for_through_structures_that_ask_for_each_other() {
    let count = 28;
    let named = |at: usize| format!("x{at}: {{value: _io.pos + {at}}}");
    let named: Vec<String> = (0..=count).map(named).collect();
    let mut types = String::new();
    for at in 1..=count {
        let held = match at < count {
            true => format!("o{}", at + 1),
            false => "u1".to_string(),
        };
        let (one, next) = (count - at, count - at + 1);
        types += &format!(
            "  o{at}: {{seq: [{{id: i, type: {held}, if: _root.x{next} + _root.x{one} > 0}}]}}\n"
        );
    }
    let keys = format!("instances: {{{}}}\ntypes:\n{types}", named.join(", "));
    let data = read(
        &with(&["id: a, type: u1", "id: i, type: o1"], &keys),
        &[0, 1],
    );
    let given: Vec<String> = (0..=count)
        .map(|at| format!(r#""x{at}":{}"#, at + 1))
        .collect();
    assert!(data.ends_with(&format!(",{}}}", given.join(","))), "{data}");
}

/// Structures one after the other do not nest: two hundred are gone through
/// to see that none asks, then `z` does.
#[test]
fn who_asked_first_is_looked_for_in_every_structure() {
    let keys = "instances: {x: {value: _io.pos}, y: {value: x + 0}}
types:
  i: {seq: [{id: d, type: u1}], instances: {x: {value: 7}}}
";
    let fields = [
        "id: i, type: i, repeat: expr, repeat-expr: 200",
        "id: z, size: y - 200, if: 'i[0].x == 7'",
    ];
    let data = read(&with(&fields, keys), &[0; 200]);
    assert!(data.ends_with(r#","z":"","x":200,"y":200}"#), "{data}");
}

/// Structures nest as deep as a file says: who asked first is looked for
/// some deep, and is not known further in.
#[test]
fn who_asked_first_is_looked_for_some_structures_deep() {
    let of = |deep: usize| {
        let description = format!(
            "meta: {{id: t, endian: le}}
seq: [{{id: s, type: n}}, {{id: z, size: x - {deep}}}]
instances: {{x: {{value: _io.pos}}}}
types:
  n:
    seq:
      - {{id: d, type: u1}}
      - {{id: n, type: n, if: d > 0}}
      - {{id: q, size: n.x - 3, if: d > 0}}
    instances: {{x: {{value: 3}}}}
"
        );
        // One in another, the innermost with 0.
        let bytes = [vec![1; deep - 1], vec![0, 7]].concat();
        read(&description, &bytes)
    };
    for deep in [1, 2, 32] {
        let end = format!(r#","z":"","x":{deep}}}"#);
        let data = of(deep);
        assert!(data.ends_with(&end), "{deep}: {data}");
    }
    for deep in [33, 60] {
        let data = of(deep);
        assert!(data.ends_with(r#","z":""}"#), "{deep}: {data}");
    }
}

/// What nests too deep is worked out alone, then kept for who waits for it.
/// `x` is asked for through forty instances, and by a deep expression.
#[test]
fn where_a_stream_stands_is_worked_out_once_however_deep_it_is_asked() {
    let deep = (0..28).fold("x - x".to_string(), |expr, _| format!("({expr}) + 0"));
    for chain in [20, 32, 40, 46, 60] {
        let named = |at: usize| format!("y{at}: {{value: y{} + 0}}, ", at + 1);
        let named: String = (0..chain).map(named).collect();
        let keys = format!("instances: {{{named}y{chain}: {{value: x}}, x: {{value: _io.pos}}}}\n");
        let description = with(&["id: a, type: u1", &format!("id: b, size: {deep}")], &keys);
        let data = read(&description, &[0]);
        assert!(
            data.ends_with(&format!(r#""y{chain}":1,"x":1}}"#)),
            "{data}"
        );
    }
}

/// A description names one that only another imports, and the first one,
/// that nothing imports: it is then given its parameters by who reads it,
/// not from outside.
#[test]
fn a_description_reads_any_that_is_loaded() {
    let sources = [
        "meta: {id: main}
params: [{id: n, type: u1}]
seq: [{id: a, size: n}, {id: b, type: other, if: n > 1}]
instances: {twice: {value: n * 2}, kind: {value: 'third::kind::known.to_i'}}
",
        "meta: {id: other}
seq: [{id: m, type: main(1)}, {id: c, type: third}]
instances: {of_main: {value: m.twice}, same: {value: 'c.k == third::kind::known'}}
",
        "meta: {id: third}
seq: [{id: k, type: u1, enum: kind}, {id: d, type: other, if: k == kind::again}]
enums: {kind: {1: known, 2: again}}
",
    ];
    let library = Library {
        roots: sources.map(|source| import(source).unwrap()).to_vec(),
        // The first imports the second, which imports the third.
        imports: vec![vec![1], vec![2], vec![]],
    };
    let params = [("n".to_string(), "3".into())];
    let read = |input: &[u8]| {
        let of = |engine| {
            let parser = Parser::with_params(&library, &params, engine).unwrap();
            parser.data(input).unwrap().expect("no match")
        };
        let [one, other] = [Engine::Reference, Engine::Compiled].map(of);
        assert_eq!(one, other);
        assert_eq!(one.uncomputed, []);
        one.json
    };
    let main = |byte: &str| format!(r#"{{"a":"{byte}","twice":2,"kind":1}}"#);
    let last = |byte: &str| {
        let main = main(byte);
        format!(
            r#"{{"m":{main},"c":{{"k":{{"name":"known","value":1}}}},"of_main":2,"same":true}}"#
        )
    };
    let first = |b: &str| format!(r#"{{"a":"030405","b":{b},"twice":6,"kind":1}}"#);
    assert_eq!(read(&[3, 4, 5, 6, 1]), first(&last("06")));
    let (main, inner) = (main("06"), last("07"));
    let c = format!(r#"{{"k":{{"name":"again","value":2}},"d":{inner}}}"#);
    let again = format!(r#"{{"m":{main},"c":{c},"of_main":2,"same":false}}"#);
    assert_eq!(read(&[3, 4, 5, 6, 2, 7, 1]), first(&again));
}

/// A number among the cases of a choice has no use for the size and the
/// `process` of its field: it asks for neither, and what they name is asked
/// for later, or by a later element.
#[test]
fn a_number_that_a_choice_takes_asks_for_no_size_and_no_key() {
    let keys = "instances: {x: {value: _io.pos}}
types: {i: {seq: [{id: c, type: u1}]}}
";
    let of = |keys: &str| format!("id: b, type: {{switch-on: a, cases: {{0: u1, 1: i}}}}, {keys}");
    let given = |first: u8, choice: &str| {
        let fields = [
            "id: a, type: u1",
            choice,
            "id: q, size: 1",
            "id: z, size: x",
        ];
        let mut input = places(12);
        input[0] = first;
        read(&with(&fields, keys), &input)
    };
    let sized = of("size: x");
    let number = r#"{"a":0,"b":1,"q":"02","z":"030405","x":3}"#;
    assert_eq!(given(0, &sized), number);
    let structure = r#"{"a":1,"b":{"c":1},"q":"02","z":"03","x":1}"#;
    assert_eq!(given(1, &sized), structure);
    assert_eq!(
        given(2, &sized),
        r#"{"a":2,"b":"01","q":"02","z":"03","x":1}"#
    );
    let keyed = of("size: 1, process: xor(x)");
    assert_eq!(given(0, &keyed), number);
    let structure = r#"{"a":1,"b":{"c":3},"q":"02","z":"0304","x":2}"#;
    assert_eq!(given(1, &keyed), structure);
    // The first is a number, and the second asks.
    let many = |keys: &str| {
        let on = "'_index == 0 ? 0 : 2'";
        let more = "repeat: expr, repeat-expr: 2";
        format!("id: b, type: {{switch-on: {on}, cases: {{0: u1, 1: i}}}}, {keys}, {more}")
    };
    let later = r#"{"a":0,"b":[1,"0203"],"q":"04","z":"0506","x":2}"#;
    assert_eq!(given(0, &many("size: x")), later);
    let later = r#"{"a":0,"b":[1,"01"],"q":"03","z":"040506","x":3}"#;
    assert_eq!(given(0, &many("size: 1, process: xor(x)")), later);
}

/// A field that chooses between numbers is a float when one of them is, as
/// a `?:` is: whatever it takes, its half is a half.
#[test]
fn a_choice_between_numbers_is_a_float_where_one_is() {
    let of = |keys: &str, first: u8, bytes: &[u8]| {
        let cases = "{0: u1, 1: f4, 2: f8, 3: s8, 4: u8, 5: b12, 6: s1}";
        let field = format!("id: f, type: {{switch-on: k, cases: {cases}}}{keys}");
        let fields = [
            "id: k, type: u1",
            &field,
            "id: z, size: 'f < -1e18 ? 1 : f == 2.5 ? 2 : f > 1.8e19 ? 3 : f == 291 ? 4 : f.to_i'",
        ];
        let keys = "instances: {half: {value: f / 2}, below: {value: 0 - f}}\n";
        let mut input = vec![first];
        input.extend(bytes);
        input.extend([9; 5]);
        read(&with(&fields, keys), &input)
    };
    let given = |k: u8, f: &str, z: usize, rest: &str| {
        let z = "09".repeat(z);
        format!(r#"{{"k":{k},"f":{f},"z":"{z}",{rest}}}"#)
    };
    let five = given(0, "5", 5, r#""half":2.5,"below":-5"#);
    assert_eq!(of("", 0, &[5]), five);
    let half = r#""half":1.25,"below":-2.5"#;
    let (narrow, wide) = (2.5_f32.to_le_bytes(), 2.5_f64.to_le_bytes());
    assert_eq!(of("", 1, &narrow), given(1, "2.5", 2, half));
    assert_eq!(of("", 2, &wide), given(2, "2.5", 2, half));
    let least = i64::MIN.to_le_bytes();
    let rest = r#""half":-4611686018427388000,"below":9223372036854776000"#;
    assert_eq!(of("", 3, &least), given(3, "-9223372036854775808", 1, rest));
    let rest = r#""half":9223372036854776000,"below":-18446744073709552000"#;
    assert_eq!(
        of("", 4, &[255; 8]),
        given(4, "18446744073709551615", 3, rest)
    );
    let rest = r#""half":145.5,"below":-291"#;
    assert_eq!(of("", 5, &[0x12, 0x30]), given(5, "291", 4, rest));
    let rest = r#""half":0.5,"below":-1"#;
    assert_eq!(of("", 6, &[1]), given(6, "1", 1, rest));

    // What `valid` says of it is said of the float.
    for (valid, held) in [
        (", valid: 2.5", [true, false, false]),
        (", valid: {min: 2, max: 2.75}", [true, true, false]),
        (", valid: {any-of: [1, 2, 2.5]}", [true, true, false]),
        (", valid: {expr: _ / 2 > 1.125}", [true, false, true]),
    ] {
        for (value, held) in [2.5, 2.0, 3.0].into_iter().zip(held) {
            let mut read = vec![
                of(valid, 1, &(value as f32).to_le_bytes()),
                of(valid, 2, &f64::to_le_bytes(value)),
            ];
            if value != 2.5 {
                read.push(of(valid, 0, &[value as u8]));
            }
            let is = |data: &String| (data != "no match") == held;
            assert!(read.iter().all(is), "{valid}, {value}: {read:?}");
        }
    }
}

/// So is each element of an array of them, and each is handed as one.
#[test]
fn an_array_of_choices_between_numbers_is_one_of_floats() {
    let element = "{switch-on: _index % 3, cases: {0: u1, 1: f4, _: f8}}";
    let fields = [
        "id: k, type: u1",
        &format!("id: f, type: {element}, repeat: until, repeat-until: _ / 2 == 0.5"),
        "id: a, size: 'f[k].to_i + f[0].to_i'",
        "id: b, size: '(f.max * 2).to_i'",
        "id: c, size: '(f.min * 4).to_i'",
        "id: d, size: 1, if: 'f[0] / 2 == 1.5 and f.last < 1.5'",
        "id: e, type: t(f)",
    ];
    let mut input = vec![2, 3];
    input.extend(1.5_f32.to_le_bytes());
    input.extend(0.5_f64.to_le_bytes());
    input.push(1);
    input.extend(0..21);
    let data = read(&with(&fields, HANDED_FLOATS), &input);
    let expected = concat!(
        r#"{"k":2,"f":[3,1.5,0.5,1],"a":"000102","b":"030405060708","c":"090a","d":"0b","#,
        r#""e":{"h":"0c0d0e","i":"0f","j":"1011","m":"121314"}}"#
    );
    assert_eq!(data, expected);
}

/// A type that is handed a list of floats, and what it takes of it.
const HANDED_FLOATS: &str = "types: {t: {params: [{id: l, type: 'f8[]'}], seq: [\
     {id: h, size: '(l[1] * 2).to_i'}, \
     {id: i, size: '(l.min * 2).to_i'}, \
     {id: j, size: '((l.first + l.last) / 4 * 2).to_i'}, \
     {id: m, size: '(l[0] / 2 * 2).to_i'}]}}\n";

/// A list is of floats when one of its elements is one: an integer beside
/// it is handed as a float, by whatever name it is asked for.
#[test]
fn an_integer_among_floats_is_handed_as_one() {
    let input: Vec<u8> = [3].into_iter().chain(1..=30).collect();
    for list in ["[k, 1.5, 3]", "[3, k / 2.0, k]", "[k, k * 0.5, 3.0]"] {
        let fields = ["id: k, type: u1", &format!("id: g, type: 't({list})'")];
        let expected = r#"{"k":3,"g":{"h":"010203","i":"040506","j":"070809","m":"0a0b0c"}}"#;
        assert_eq!(
            read(&with(&fields, HANDED_FLOATS), &input),
            expected,
            "{list}"
        );
    }
}

/// `contents` is what the bytes are once they are decoded, as many as are
/// written whatever else is said of them.
#[test]
fn contents_are_compared_once_they_are_decoded() {
    let keys = "instances: {k: {value: _io.pos - 1}, m: {value: 'a == [0, 2]'}}\n";
    let of = |a: &str| {
        let a = format!("id: a, contents: [0, 2], {a}");
        read(&with(&[&a, "id: z, type: u1"], keys), &[1, 3, 1, 3, 4])
    };
    let one = r#"{"a":"0002","z":1,"k":1,"m":true}"#;
    for keys in [
        "process: xor(1)",
        "process: xor(k)",
        "process: xor(1), size: 3",
        "process: xor(1), size-eos: true",
        "process: xor(1), pad-right: 3",
        "process: xor(1), terminator: 3",
    ] {
        let last = if keys.contains("(k)") { "1" } else { "2" };
        let one = one.replace(r#""k":1"#, &format!(r#""k":{last}"#));
        assert_eq!(of(keys), one, "{keys}");
    }
    assert_eq!(of("process: xor(2)"), "no match");
    assert_eq!(of("process: rol(1)"), "no match");
    // Each element of an array is, and none where there is no field.
    let each = "process: xor(1), repeat: expr, repeat-expr: 2";
    let keys = "instances: {}\n";
    let fields = [
        &format!("id: a, contents: [0, 2], {each}"),
        "id: z, type: u1",
    ];
    let input = [1, 3, 1, 3, 4];
    assert_eq!(
        read(&with(&fields, keys), &input),
        r#"{"a":["0002","0002"],"z":4}"#
    );
    let fields = [
        "id: a, contents: b, process: xor(1), if: false",
        "id: z, type: u1",
    ];
    assert_eq!(read(&with(&fields, keys), &input), r#"{"z":1}"#);
}

/// A string that a choice takes is read as its bytes stand, whatever is said
/// to decode them: what decodes the others is not worked out for it.
#[test]
fn a_string_that_a_choice_takes_is_not_decoded() {
    let fields = [
        "id: a, type: u1",
        "id: b, type: {switch-on: a, cases: {0: str, 1: strz, 2: i, 3: u1}}, size: 3, process: xor(k)",
        "id: c, type: u1",
        "id: d, size: k - 2",
    ];
    let keys = "instances: {k: {value: _io.pos}}
types: {i: {seq: [{id: s, type: str, size: 2}]}}
";
    let description = with(&fields, keys).replace("le}", "le, encoding: ASCII}");
    for (input, wanted) in [
        // The key is first asked for past `c`, by `d`, which is not there.
        (
            &b"\x00ABC\x01xyz"[..],
            r#"{"a":0,"b":"ABC","c":1,"d":"78797a","k":5}"#,
        ),
        (
            b"\x01A\0C\x01xyz",
            r#"{"a":1,"b":"A","c":1,"d":"78797a","k":5}"#,
        ),
        // By what decodes the bytes, once they are read.
        (
            b"\x02ABC\x01xyz",
            r#"{"a":2,"b":{"s":"EF"},"c":1,"d":"7879","k":4}"#,
        ),
        (b"\x03A\x01xyzt", r#"{"a":3,"b":65,"c":1,"d":"78","k":3}"#),
        (
            b"\x04ABC\x01xyz",
            r#"{"a":4,"b":"454647","c":1,"d":"7879","k":4}"#,
        ),
    ] {
        assert_eq!(read(&description, input), wanted, "{input:?}");
    }
    // Its size is asked for before it is read, as that of any other.
    let fields = [
        "id: a, type: u1",
        "id: b, type: {switch-on: a, cases: {0: str}}, size: k + 1, process: xor(1)",
        "id: d, size: k",
    ];
    let description = with(&fields, "instances: {k: {value: _io.pos}}\n");
    let description = description.replace("le}", "le, encoding: ASCII}");
    let wanted = r#"{"a":0,"b":"AB","d":"43","k":1}"#;
    assert_eq!(read(&description, b"\0ABCD"), wanted);
    // One that a terminator ends goes on past it, and its bytes are asked
    // for in the data.
    let fields = [
        "id: a, type: u1",
        "id: b, type: {switch-on: a, cases: {0: strz}}, process: xor(1), repeat: expr, repeat-expr: 2",
        "id: c, size: k",
    ];
    let keys = "instances: {k: {value: _io.pos - 5}, m: {value: 'b[1]'}}\n";
    let description = with(&fields, keys).replace("le}", "le, encoding: ASCII}");
    let wanted = r#"{"a":0,"b":["AB","C"],"c":"04","k":1,"m":"C"}"#;
    assert_eq!(read(&description, b"\0AB\0C\0\x04"), wanted);
}

/// An instance that is read goes to its own place, and what it asks for
/// there first is kept from there: the data does not give what the next name
/// of the same expression would have had.
#[test]
fn what_an_instance_that_is_read_asks_for_first_is_not_told_from_elsewhere() {
    let far = "k: {value: _io.pos}, far: {pos: 5, type: u1, valid: {expr: k < 7}}";
    let through = "k: {value: _io.pos}, far: {pos: 5, type: u1, valid: {expr: n < 7}}, \
                   n: {value: k + 0}, m: {value: l}, l: {value: far}";
    let first = "m: {value: far}, k: {value: _io.pos}, \
                 far: {pos: 5, type: u1, valid: {expr: k < 7}}";
    let alone = "k: {value: _io.pos}, far: {pos: 5, type: u1, valid: {expr: _ < 7}}";
    for (cond, instances, wanted) in [
        ("far == 5 and k == 6", far, r#"{"a":0,"b":1,"c":2,"far":5}"#),
        (
            "m == 5 and k == 6",
            through,
            r#"{"a":0,"b":1,"c":2,"far":5,"m":5,"l":5}"#,
        ),
        // Though the data has worked `m` out before.
        (
            "m == 5 and k == 6",
            first,
            r#"{"a":0,"b":1,"c":2,"m":5,"far":5}"#,
        ),
        // Asked for before, it is told: so it is where nothing hides it.
        (
            "k == 1 and far == 5",
            far,
            r#"{"a":0,"b":1,"c":2,"k":1,"far":5}"#,
        ),
        (
            "far == 5 and k == 1",
            alone,
            r#"{"a":0,"b":1,"c":2,"k":1,"far":5}"#,
        ),
    ] {
        let second = format!("id: b, type: u1, if: '{cond}'");
        let fields = ["id: a, type: u1", second.as_str(), "id: c, type: u1"];
        let description = with(&fields, &format!("instances: {{{instances}}}\n"));
        let found = read(&description, b"\x00\x01\x02\x03\x04\x05\x06\x07\x08");
        assert_eq!(found, wanted, "{cond} {instances}");
    }
}

/// Until something of a field is read, all that is said of it asks from
/// where it starts, and so does the first element of an array.
#[test]
fn a_field_that_may_have_asked_asks_again_before_it_is_read() {
    let input = b"\x00\x02\x02\x03\x04\x05\x06\x07\x08";
    for (field, wanted) in [
        (
            "size: r, if: a == 0 or r == 1",
            r#"{"a":0,"b":"0202","c":3,"r":2}"#,
        ),
        (
            "type: i, if: a == 0 or r == 1",
            r#"{"a":0,"b":{"d":"0202"},"c":3,"r":2}"#,
        ),
        (
            "type: j(r), if: a == 0 or r == 1",
            r#"{"a":0,"b":{"e":2},"c":2,"r":2}"#,
        ),
        (
            "size: r, repeat: expr, repeat-expr: 'a == 1 ? r : 2'",
            r#"{"a":0,"b":["0202","0304"],"c":5,"r":2}"#,
        ),
        (
            "type: i, repeat: expr, repeat-expr: 'a == 1 ? r : 2'",
            r#"{"a":0,"b":[{"d":"0202"},{"d":"0304"}],"c":5,"r":2}"#,
        ),
    ] {
        let field = format!("id: b, {field}");
        let fields = ["id: a, type: u1", field.as_str(), "id: c, type: u1"];
        let types = match field.contains("type: i") {
            true => "types: {i: {seq: [{id: d, size: _parent.r}]}}",
            false => "types: {j: {params: [{id: p, type: u1}], seq: [{id: e, type: u1}]}}",
        };
        let after = format!("instances: {{r: {{pos: _io.pos, type: u1}}}}\n{types}\n");
        assert_eq!(read(&with(&fields, &after), input), wanted, "{field}");
    }
}
