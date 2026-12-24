//! Values that were not those of Kaitai, by both engines. What each
//! description gives was worked out by hand from the bytes, by what the
//! user guide says: an instance is worked out when it is first asked for,
//! once, and `_io.pos` is where the stream stands then.

use trame_cli::{Engine, Parser};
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
            // It is 1 once the first element is read, and stays so.
            (
                &[
                    "id: x, type: u1, repeat: until, repeat-until: w == 3 or _ == 4",
                    "id: z, size: w",
                ],
                r#"{"x":[0,1,2,3,4],"z":"05"}"#,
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
                r#"{"x":0,"a":1,"z":"02"}"#,
            ),
            (
                &[
                    "id: x, type: u1, repeat: expr, repeat-expr: 3, valid: {expr: w == 1}",
                    "id: z, size: w",
                ],
                r#"{"x":[0,1,2],"z":"03"}"#,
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
                r#"{"a":0,"m":{"q":"01","r":"02"},"z":"03"}"#,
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
                r#"{"a":0,"m":[{"q":"01","r":"02"},{"q":"03","r":"04"}],"z":"05060708"}"#,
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
    assert_eq!(of(0), r#"{"a":0,"l":{"b":256,"x":3,"c":4,"y":"05","r":4}}"#);
    assert_eq!(of(1), r#"{"a":1,"l":{"b":1,"x":3,"c":4,"y":"05","r":4}}"#);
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
                r#"{"a":0,"x":"0201","z":"030405"}"#,
            ),
            // Rotated by 3 bits to the left.
            (
                &[
                    "id: a, type: u1",
                    "id: x, size: 2, process: rol(w)",
                    "id: z, size: w",
                ],
                r#"{"a":0,"x":"0810","z":"030405"}"#,
            ),
            // The bytes of a list, made of it.
            (
                &[
                    "id: a, type: u1",
                    "id: x, size: 2, process: 'xor([w, 0])'",
                    "id: z, size: w",
                ],
                r#"{"a":0,"x":"0202","z":"030405"}"#,
            ),
        ],
    );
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
        r#"{"a":0,"m":{"z":"01","b":2,"at":"03"},"y":"03"}"#
    );
    // With bytes of its own, those are passed over: 4 are read.
    let own = ["id: a, type: u1", "id: m, type: m, size: 3"];
    assert_eq!(
        read(
            &with(&own, &of("{id: b, type: u1}, {id: z, size: _parent.w % 3}")),
            &places(12)
        ),
        r#"{"a":0,"m":{"b":1,"z":"02"}}"#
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
