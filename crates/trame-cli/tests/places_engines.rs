//! Where a stream stands when an expression asks, by both engines: Kaitai
//! works an instance out when it is first asked for, and keeps it.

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

/// The keys of a description after its fields, the fields, one to a line,
/// and what they give of the bytes 1, 2, 3 and so on.
type Case<'a> = (&'a str, &'a [&'a str], &'a str);

#[track_caller]
fn all_give(cases: &[Case]) {
    for (keys, fields, wanted) in cases {
        let fields: String = fields
            .iter()
            .map(|one| format!("  - {{{one}}}\n"))
            .collect();
        let head = "meta: {id: t, endian: le, encoding: ASCII}";
        let description = format!("{head}\nseq:\n{fields}{keys}");
        let input: Vec<u8> = (1..=15).collect();
        assert_eq!(read(&description, &input), *wanted, "{description}");
    }
}

/// What may be no match in an instance that depends on where the stream is
/// is worked out where that is reached, and there alone.
#[test]
fn what_may_be_no_match_is_worked_out_where_the_stream_stands() {
    let element = "instances: {w: {value: 'b[_io.pos - 3]'}}\n";
    let past = "instances: {w: {value: 'b[_io.pos + 3]'}}\n";
    let chosen = "instances: {w: {value: '_io.pos + x.as<i>.q'}}
types: {i: {seq: [{id: q, type: u1}]}, j: {seq: [{id: r, type: u1}]}}
";
    let x = "id: x, type: {switch-on: a, cases: {1: i, 2: j}}";
    let y = "id: x, type: {switch-on: a, cases: {1: j, 2: i}}";
    let wide = "instances: {w: {value: '(x + 18000000000000000000) / _io.pos'}}\n";
    let (a, b) = ("id: a, type: u1", "id: b, size: 3");
    all_give(&[
        (
            element,
            &[a, b, "id: z, type: u1, if: w == 3", "id: y, size: w"],
            r#"{"a":1,"b":"020304","z":5,"y":"060708","w":3}"#,
        ),
        (
            element,
            &[
                a,
                b,
                "id: z, type: u1, if: a == 2 and w == 3",
                "id: y, size: w",
            ],
            r#"{"a":1,"b":"020304","y":"050607","w":3}"#,
        ),
        (past, &[a, b, "id: z, type: u1, if: w == 3"], "no match"),
        (
            chosen,
            &[a, x, "id: z, type: u1, if: w == 4", "id: y, size: w"],
            r#"{"a":1,"x":{"q":2},"z":3,"y":"04050607","w":4}"#,
        ),
        (
            chosen,
            &[a, y, "id: z, type: u1, if: a == 2 and w == 4"],
            r#"{"a":1,"x":{"r":2}}"#,
        ),
        (chosen, &[a, y, "id: z, type: u1, if: w == 4"], "no match"),
        (
            wide,
            &[
                "id: x, type: u4",
                "id: z, type: u1, if: w > 5",
                "id: y, type: u1, if: w < 5",
            ],
            r#"{"x":67305985,"z":5,"w":4500000000016826496}"#,
        ),
    ]);
}

/// A list, or one of two things, is written out at each place that names
/// it. What it says of where the stream stands is kept from the first.
#[test]
fn a_list_and_a_choice_are_kept_from_where_they_are_first_asked_for() {
    let list = "instances: {w: {value: '[_io.pos, 5]'}}\n";
    let both = "instances: {k: {value: _io.pos}, w: {value: '[k, 3]'}}\n";
    let text = "instances: {w: {value: '[_io.pos.to_s, \"b\"]'}}\n";
    let texts = "instances: {k: {value: _io.pos.to_s}, w: {value: '[k, \"b\"]'}}\n";
    let under = "instances: {k: {value: _io.pos}, w: {value: '[_io.pos, k]', if: _io.pos < 3}}\n";
    let cond = "instances: {w: {value: '[a, 300]', if: _io.pos < 3}}\n";
    let one_of = "instances: {m: {pos: 2, type: u1, repeat: expr, repeat-expr: 2}, \
                  n: {pos: 4, type: u1, repeat: expr, repeat-expr: 2}, \
                  w: {value: '_io.pos == 1 ? m : n', if: _io.pos < 3}}\n";
    let lone = "instances: {w: {value: _io.pos.to_s, if: _io.pos < 3}}\n";
    let ends = "instances: {w: {value: '[_io.eof, _io.pos == 3, _io.pos < 4]'}}\n";
    let arrays = "instances: {m: {pos: 2, type: u1, repeat: expr, repeat-expr: 2}, \
                  n: {pos: 4, type: u1, repeat: expr, repeat-expr: 2}, \
                  w: {value: '_io.pos == 2 ? m : n'}}\n";
    let structures = "instances: {m: {pos: 2, type: i}, n: {pos: 4, type: i}, \
                      v: {value: w}, w: {value: '_io.pos == 2 ? m : n'}}
types: {i: {seq: [{id: q, type: u1}]}}
";
    let handed = "instances: {w: {value: '[_io.pos, 5]'}}
types: {i: {params: [{id: p, type: 's4[]'}], seq: [{id: q, type: u1}, {id: r, size: 'p[0]'}]}}
";
    let late = "instances: {w: {value: '[_io.pos, 5]', if: _io.pos > 1}}
types: {i: {params: [{id: p, type: 's4[]'}], seq: [{id: q, type: u1}, {id: r, size: 'p[0]', if: q > 2}]}}
";
    let after = "types: {i: {seq: [{id: q, type: u1}], instances: {w: {value: '[_io.pos, 5]'}}}}\n";
    let (a, x) = ("id: a, type: u1", "id: x, type: u1");
    all_give(&[
        (
            list,
            &[
                a,
                "id: x, size: 2",
                "id: v, size: w.min",
                "id: u, size: w.first, if: w.max == 5",
            ],
            r#"{"a":1,"x":"0203","v":"040506","u":"070809","w":[3,5]}"#,
        ),
        // Whoever asks for one item asks for them all, where it is reached.
        (
            list,
            &[
                a,
                "id: z, type: u1, if: 'w[1] == 5'",
                x,
                "id: v, size: 'w[0]'",
            ],
            r#"{"a":1,"z":2,"x":3,"v":"04","w":[1,5]}"#,
        ),
        (
            list,
            &[
                a,
                "id: z, type: u1, if: 'a == 2 and w[1] == 5'",
                x,
                "id: v, size: 'w[0]'",
            ],
            r#"{"a":1,"x":2,"v":"0304","w":[2,5]}"#,
        ),
        // Once the field is begun, and for its rounds.
        (
            list,
            &[
                a,
                "id: z, type: u1, repeat: expr, repeat-expr: 3, valid: {expr: 'w[0] == 2'}",
                "id: v, size: 'w[0]'",
            ],
            r#"{"a":1,"z":[2,3,4],"v":"0506","w":[2,5]}"#,
        ),
        // The instances that it names are asked for with it.
        (
            both,
            &[
                a,
                "id: z, type: u1, if: 'w[1] == 3'",
                x,
                "id: v, size: k",
                "id: u, size: 'w[0]'",
            ],
            r#"{"a":1,"z":2,"x":3,"v":"04","u":"05","k":1,"w":[1,3]}"#,
        ),
        (
            text,
            &[
                a,
                "id: z, type: u1, if: 'w[1] == \"b\"'",
                x,
                "id: v, size: 1, if: 'w[0] == \"1\"'",
            ],
            r#"{"a":1,"z":2,"x":3,"v":"04","w":["1","b"]}"#,
        ),
        (
            texts,
            &[
                a,
                "id: z, type: u1, if: 'w[1] == \"b\"'",
                x,
                "id: v, size: k.to_i",
            ],
            r#"{"a":1,"z":2,"x":3,"v":"04","k":"1","w":["1","b"]}"#,
        ),
        // Its condition is worked out with it.
        (
            under,
            &[
                a,
                "id: z, type: u1, if: 'w[1] == 1'",
                x,
                "id: v, size: 'w[0]'",
                "id: u, size: k",
            ],
            r#"{"a":1,"z":2,"x":3,"v":"04","u":"05","k":1,"w":[1,1]}"#,
        ),
        (
            cond,
            &[
                a,
                "id: z, type: u1, if: 'w[1] == 300'",
                x,
                "id: v, size: 'w[0]'",
            ],
            r#"{"a":1,"z":2,"x":3,"v":"04","w":[1,300]}"#,
        ),
        (
            one_of,
            &[
                a,
                "id: z, type: u1, if: 'w[1] == 4'",
                x,
                "id: v, size: 'w[0]'",
            ],
            r#"{"a":1,"z":2,"x":3,"v":"040506","m":[3,4],"n":[5,6],"w":[3,4]}"#,
        ),
        // What is a string is there or not from its first ask as well.
        (
            lone,
            &[
                a,
                "id: z, type: u1, if: 'w == \"1\"'",
                x,
                "id: v, size: w.length",
            ],
            r#"{"a":1,"z":2,"x":3,"v":"04","w":"1"}"#,
        ),
        (
            ends,
            &[
                a,
                "id: x, size: 2",
                "id: v, size: 1, if: 'w[2]'",
                "id: y, size: 1, if: 'w[1]'",
            ],
            r#"{"a":1,"x":"0203","v":"04","y":"05","w":[false,true,true]}"#,
        ),
        (
            arrays,
            &[
                a,
                x,
                "id: z, type: u1, if: 'w[1] == 4'",
                "id: v, size: 'w[0]'",
            ],
            r#"{"a":1,"x":2,"z":3,"v":"040506","m":[3,4],"n":[5,6],"w":[3,4]}"#,
        ),
        (
            structures,
            &[a, x, "id: z, type: u1, if: v.q == 3", "id: y, size: w.q"],
            r#"{"a":1,"x":2,"z":3,"y":"040506","m":{"q":3},"n":{"q":5},"v":{"path":"m"},"w":{"path":"m"}}"#,
        ),
        (
            handed,
            &[
                a,
                "id: x, size: 2",
                "id: v, type: i(w)",
                "id: u, size: w.first",
            ],
            r#"{"a":1,"x":"0203","v":{"q":4,"r":"050607"},"u":"08090a","w":[3,5]}"#,
        ),
        // A list that is handed while its `if` says no is asked for again.
        (
            late,
            &[
                a,
                "id: v, type: i(w)",
                "id: x, size: w.first, if: 'w[1] == 5'",
            ],
            r#"{"a":1,"v":{"q":2},"x":"0304"}"#,
        ),
        // From outside, right where the structure ends.
        (
            after,
            &[a, "id: z, type: i", "id: v, size: 'z.w[0]'"],
            r#"{"a":1,"z":{"q":2},"v":"0304"}"#,
        ),
        // Once the stream has moved, it is not where it would be asked for.
        (
            after,
            &[a, "id: z, type: i", x, "id: v, size: 'z.w[0]'"],
            "not said by a plan yet:\n  t/v: instance/that depends on where the stream is, asked \
             for from another structure once it moved",
        ),
    ]);
}

/// What a type of a choice is handed is asked for when it is chosen. Where
/// something later asks as well, the data does not say that this was first.
#[test]
fn what_a_choice_hands_is_asked_for_before_what_is_read_ends_it() {
    let choice = |on: &str, rest: &str| {
        format!(
            "meta: {{id: t, encoding: ASCII}}\nseq:\n  - {{id: a, type: u1}}\n  \
             - {{id: f, type: {{switch-on: '{on}', cases: {{1: i(s), _: i(s)}}}}, {rest}}}\n\
             instances: {{w: {{value: _io.pos}}, s: {{value: w.to_s}}}}\n\
             types: {{i: {{params: [{{id: p, type: str}}], seq: [{{id: b, size: 2}}]}}}}\n"
        )
    };
    let until = "repeat: until, repeat-until: 's.to_i < 9'";
    let (short, both) = (r#"[{"b":"0203"}]"#, r#"[{"b":"0203"},{"b":"0405"}]"#);
    for (on, rest, wanted) in [
        ("a", until, format!(r#"{{"a":1,"f":{short}}}"#)),
        // Past the bytes that it is given, both are asked at one place.
        (
            "a",
            &format!("size: 2, {until}"),
            format!(r#"{{"a":1,"f":{short},"w":3,"s":"3"}}"#),
        ),
        (
            "_index > 0 ? s.to_i : 1",
            "repeat: expr, repeat-expr: 2",
            format!(r#"{{"a":1,"f":{both}}}"#),
        ),
        // What says which type it is comes first.
        (
            "s.to_i",
            "repeat: expr, repeat-expr: 2",
            format!(r#"{{"a":1,"f":{both},"w":1,"s":"1"}}"#),
        ),
    ] {
        assert_eq!(
            read(&choice(on, rest), &[1, 2, 3, 4, 5]),
            wanted,
            "{on} {rest}"
        );
    }
}

/// Kaitai asks again for an instance whose `if` said no. Where the data
/// cannot tell what it is in the end, it says so and gives nothing.
#[test]
fn an_instance_whose_condition_said_no_is_told_not_known() {
    let description = |asked: &str, cond: &str| {
        format!(
            "meta: {{id: t, encoding: ASCII}}\nseq:\n  - {{id: a, type: u1}}\n  \
             - {{id: z, type: u1, if: '{asked}'}}\n  - {{id: y, size: 1}}\n\
             instances: {{w: {{value: _io.pos.to_s, if: {cond}}}}}\n"
        )
    };
    let told = |description: &str| {
        let library = Library::alone(import(description).unwrap());
        let parser = Parser::new(&library, Engine::Reference).unwrap();
        let data = parser.data(&[1, 2, 3]).unwrap().unwrap();
        (data.json, data.uncomputed.len())
    };
    for (asked, cond, wanted, notes) in [
        (r#"w == "1""#, "_io.pos > 1", r#"{"a":1,"y":"02"}"#, 1),
        // Nothing asks for it before the end.
        ("a == 2", "_io.pos > 1", r#"{"a":1,"y":"02","w":"2"}"#, 0),
        ("a == 2", "_io.pos > 2", r#"{"a":1,"y":"02"}"#, 0),
        // It says no wherever the stream stands.
        (r#"w == "1""#, "a > 1", r#"{"a":1,"y":"02"}"#, 0),
    ] {
        let told = told(&description(asked, cond));
        assert_eq!(told, (wanted.to_string(), notes), "{asked} {cond}");
    }
}
