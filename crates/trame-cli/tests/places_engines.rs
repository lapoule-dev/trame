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
