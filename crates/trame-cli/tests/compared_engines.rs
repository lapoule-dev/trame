//! Items of lists that an expression makes, values compared, and what is
//! decoded, read by both engines: what the data says of an expression, and
//! what a plan decides with it.
//!
//! The values were checked with Kaitai itself: its compiler and its Python
//! runtime give them for the same descriptions and the same bytes.

use trame_cli::{Engine, Functions, Parser};
use trame_core::model::Library;
use trame_ksy::check::check_alone;

/// The fields that the expressions name, and where fields are added.
const SEQ: &str = "meta: {id: t, endian: le, encoding: UTF-8}
seq:
  - {id: s, type: str, size: 4}
  - {id: b, size: 4}
  - {id: f, type: f4}
  - {id: d, type: str, size: 4}
  - {id: n, type: u2}
  - {id: neg, type: s2}
";
const TYPES: &str = "types:
  pt:
    seq: [{id: x, type: u1}, {id: y, type: u1}]
    instances: {part: {value: 12 / (y - 3)}}
  deep: {seq: [{id: inner, type: pt}]}
  sub: {seq: [{id: q, type: u1}], instances: {pe: {value: q + 1}}}
";
const INSTANCES: &str = "enums: {e: {1: one, 2: two, 3: three}}
instances:
  arr: {pos: 4, type: u1, repeat: expr, repeat-expr: 4}
  strs: {pos: 0, type: str, size: 2, repeat: expr, repeat-expr: 2}
  flts: {pos: 8, type: f4, repeat: expr, repeat-expr: 1}
  pts: {pos: 4, type: pt, repeat: expr, repeat-expr: 2}
  sb: {pos: 4, type: sub, size: 3}
  deeps: {pos: 4, type: deep, repeat: expr, repeat-expr: 2}
";

/// A string, four bytes, a float, a string of digits, then the number `n`,
/// one below zero, and what is left.
fn input(n: u16) -> Vec<u8> {
    let head = b"AbcA\x05\x03\x01\x09\x00\x00\xc0\x3f1234";
    let left = [0xff, 0xfe].into_iter().chain(*b"zyxwzyxw");
    head.iter()
        .copied()
        .chain(n.to_le_bytes())
        .chain(left)
        .collect()
}

/// The parsers of a description that means something, by both engines.
fn parsers(source: &str) -> Result<[Parser; 2], String> {
    let root = check_alone(source).unwrap_or_else(|wrong| panic!("{wrong}\n{source}"));
    let library = Library::alone(root);
    let functions =
        Functions::new().with("same", |_| Ok(Box::new(|bytes: &[u8]| Ok(bytes.to_vec()))));
    let of = |engine| {
        let parser = Parser::new_with(&library, &[], engine, &functions);
        parser.map_err(|error| error.to_string())
    };
    Ok([of(Engine::Reference)?, of(Engine::Compiled)?])
}

/// The data of these bytes, the same by both engines.
fn read(parsers: &[Parser; 2], input: &[u8]) -> String {
    let [one, other] = parsers.each_ref().map(|parser| {
        let data = parser.data(input).unwrap();
        data.map_or("no match".to_string(), |data| data.json)
    });
    assert_eq!(one, other, "the engines differ");
    one
}

/// The value of a member of the data at its top: nothing when it has none.
fn member<'d>(data: &'d str, name: &str) -> Option<&'d str> {
    let named = format!("\"{name}\":");
    let after = &data[data.find(&named)? + named.len()..];
    let (mut depth, mut text) = (0, false);
    let end = after.char_indices().find(|(_, one)| {
        match one {
            '"' => text = !text,
            '[' | '{' if !text => depth += 1,
            ']' | '}' if !text => depth -= 1,
            _ => {}
        }
        depth < 0 || depth == 0 && !text && *one == ','
    });
    Some(&after[..end?.0])
}

fn quoted(expr: &str) -> String {
    format!("'{}'", expr.replace('\'', "''"))
}

/// Holds each expression to its value in the data, where `n` is 2, and to
/// what a plan decides that it is: the same value, written as an
/// expression. `more` is added to the instances.
fn hold(more: &str, cases: &[(&str, &str, &str)]) {
    for (expr, value, same) in cases {
        let holds = quoted(&format!("({expr}) == {same}"));
        let source = format!(
            "{SEQ}  - {{id: z, type: u1, if: {holds}}}\n{TYPES}{INSTANCES}{more}  \
             w: {{value: {}}}\n",
            quoted(expr)
        );
        let parsers = parsers(&source).unwrap_or_else(|why| panic!("{expr}: {why}"));
        let data = read(&parsers, &input(2));
        assert_eq!(member(&data, "w"), Some(*value), "{expr}: {data}");
        assert_eq!(member(&data, "z"), Some("122"), "{expr}: {data}");
    }
}

/// Holds each expression to having no value: none in the data, and no match
/// where a plan needs it.
fn without_value(more: &str, cases: &[&str]) {
    for expr in cases {
        let data = format!(
            "{SEQ}{TYPES}{INSTANCES}{more}  w: {{value: {}}}\n",
            quoted(expr)
        );
        let parsers = parsers(&data).unwrap_or_else(|why| panic!("{expr}: {why}"));
        let data = read(&parsers, &input(2));
        assert_eq!(member(&data, "w"), None, "{expr}: {data}");
        let needed = quoted(&format!("({expr}) == ({expr})"));
        let plan = format!("{SEQ}  - {{id: z, type: u1, if: {needed}}}\n{TYPES}{INSTANCES}{more}");
        let parsers = self::parsers(&plan).unwrap_or_else(|why| panic!("{expr}: {why}"));
        assert_eq!(read(&parsers, &input(2)), "no match", "{expr}");
    }
}

/// What is asked of an item of a list that an expression makes, at a place
/// that is written.
#[test]
fn an_item_at_a_written_place_is_asked_what_its_value_is() {
    hold(
        "  lists: {value: \"[[n, 300], [n, 400]]\"}\n",
        &[
            ("[[n, 300], [n, 400]][0][1]", "300", "300"),
            ("[[n, 300], [n, 400]].last.last", "400", "400"),
            ("[pts[0], pts[1]].last.y", "9", "9"),
            ("[[n, 300], [n, 400]][0].size", "2", "2"),
            ("[[n, 300], [n, 400]][1].max", "400", "400"),
            ("lists[1][1]", "400", "400"),
            ("lists.first.last", "300", "300"),
            ("[[1.5, f], [f, 2.5]][1][1]", "2.5", "2.5"),
            ("[[[1.5, f]], [[f, 2.5]]][1][0][1]", "2.5", "2.5"),
            ("[[[1.5, f]], [[f, 2.5]]][1].first.last.to_i", "2", "2"),
            ("[[s, d], [d, s]][0][1]", "\"1234\"", "\"1234\""),
            ("[[d, s], [s, d]][0][0].to_i(16)", "4660", "4660"),
            ("[arr, arr][0][1]", "3", "3"),
            ("[strs, strs][0][1].reverse", "\"Ac\"", "\"Ac\""),
            ("[pts, pts][0][1].x", "1", "1"),
            ("[[pts[0]], [pts[1]]][1].first.x", "1", "1"),
            ("[d, s][0].to_i(16)", "4660", "4660"),
            ("[d, s].first.substring(1, 3)", "\"23\"", "\"23\""),
            ("[f, 2.5][0].to_i", "1", "1"),
            ("[sb, sb][0].pe", "6", "6"),
        ],
    );
}

/// The same at a place that is worked out.
#[test]
fn an_item_at_a_place_that_is_worked_out_is_asked_what_its_value_is() {
    hold(
        "  lists: {value: \"[[n, 300], [n, 400]]\"}\n",
        &[
            ("[[n, 300], [n, 400]][n-1][n-1]", "400", "400"),
            ("[[n, 300], [n, 400]][n-1].max", "400", "400"),
            ("[[n, 300], [n, 400]][n-2].size", "2", "2"),
            ("lists[n-1][0]", "2", "2"),
            ("lists[n-2].last", "300", "300"),
            ("[[1.5, f], [f, 2.5]][n-1][1]", "2.5", "2.5"),
            ("[[1.5, f], [f, 2.5]][n-1].min", "1.5", "1.5"),
            ("[[s, d], [d, s]][n-1][1]", "\"AbcA\"", "\"AbcA\""),
            ("[arr, arr][n-1][1]", "3", "3"),
            ("[arr, arr][n-1].max", "9", "9"),
            ("[strs, strs][n-1][n-1].length", "2", "2"),
            ("[flts, flts][n-1][0]", "1.5", "1.5"),
            ("[pts, pts][n-1][n-1].x", "1", "1"),
            ("[pts[0], pts[1]][n-1].x", "1", "1"),
            ("[sb, sb][n-1].pe", "6", "6"),
            ("[[pts[0]], [pts[1]]][n-1][0].x", "1", "1"),
            ("[[[n, 300]], [[n, 400]]][n-1][0][n-1]", "400", "400"),
            ("[[[1.5, f]], [[f, 2.5]]][n-1][0][1]", "2.5", "2.5"),
            ("[[[pts[0]]], [[pts[1]]]][n-1][0][0].y", "9", "9"),
            // The other structure has none: it divides by zero.
            ("[pts[0], pts[1]][n-1].part", "2", "2"),
            ("[n == 2, false][n-2].to_i", "1", "1"),
            ("[f, 2.5][n-1].to_i", "2", "2"),
        ],
    );
}

/// Only the item at the place that is asked for is asked anything, and the
/// list has to have one there.
#[test]
fn the_place_of_an_item_says_which_is_asked() {
    let source = |expr: &str, one: &str, other: &str| {
        format!(
            "{SEQ}  - {{id: is_one, size: 0, if: {}}}\n  - {{id: is_other, size: 0, if: {}}}\n\
             {TYPES}{INSTANCES}",
            quoted(&format!("({expr}) == {one}")),
            quoted(&format!("({expr}) == {other}"))
        )
    };
    for (expr, one, other) in [
        ("[[neg, 300], [neg, 400]][n][1]", "300", "400"),
        ("[pts[0], pts[1]][n].y", "3", "9"),
        // The other list has no such item.
        ("[[neg, 300, 5], [neg, 400]][n][n == 0 ? 2 : 1]", "5", "400"),
        ("[[s, d], [d, s]][n][0]", "\"AbcA\"", "\"1234\""),
        ("[[1.5, f], [2.5, f]][n][0]", "1.5", "2.5"),
        ("[[[neg, 300]], [[neg, 400]]][n][0][1]", "300", "400"),
    ] {
        let parsers = parsers(&source(expr, one, other)).unwrap_or_else(|why| panic!("{why}"));
        for (n, is) in [
            (0, Some("is_one")),
            (1, Some("is_other")),
            (2, None),
            (65535, None),
        ] {
            let data = read(&parsers, &input(n));
            let found = ["is_one", "is_other"].map(|name| member(&data, name).is_some());
            let wanted = ["is_one", "is_other"].map(|name| is == Some(name));
            assert_eq!(found, wanted, "{expr} at {n}: {data}");
            assert_eq!(data == "no match", is.is_none(), "{expr} at {n}: {data}");
        }
    }
}

/// Kaitai builds a list before it takes anything of it: an element of an
/// array that is in the list has to be there, whichever item is asked for.
#[test]
fn what_is_in_a_list_has_to_be_there() {
    hold(
        "",
        &[
            ("[pts[n-1], pts[0]].size", "2", "2"),
            ("[pts.last, pts.first].size", "2", "2"),
            ("[pts[0], [pts[1], pts[0]][n-1]].size", "2", "2"),
            ("[deeps[1].inner, deeps[0].inner].size", "2", "2"),
            ("[n == 1 ? pts[9] : pts[0], pts[1]].size", "2", "2"),
        ],
    );
    without_value(
        "  none: {pos: 4, type: pt, repeat: expr, repeat-expr: 0}\n",
        &[
            "[none.first, pts[0]].size",
            "[pts[0], none.last].size",
            "[pts[0], pts[1]][n-2].part",
            "[pts[9], pts[0]].size",
            "[pts[0], pts[9]].size",
            "[pts[9], pts[0]][1].x",
            "[pts[0], pts[9]][n-2].x",
            "[pts[n+7], pts[0]].size",
            "[pts[0], [pts[1], pts[9]][0]].size",
            "[pts[0], [pts[1], pts[0]][n]].size",
            "[[pts[9]], [pts[0]]].size",
            "[deeps[9].inner, deeps[0].inner].size",
            "[pts[0], pts[1]][n].x",
            "[pts[0], pts[1]][5].x",
            "[[n, 300], [n, 400]][2][0]",
            "[n == 2 ? pts[9] : pts[0], pts[1]].size",
            "[[arr[9], 300], [n, 400]][1][0]",
        ],
    );
    // A place below zero is none: Python alone counts from the end.
    for item in [
        "[pts[n - 3], pts[0]][1].x",
        "[[n, 300], [n, 400]][n - 3][0]",
        "[pts[0]][-1].x",
    ] {
        let needed = quoted(&format!("{item} != 9"));
        let source = format!("{SEQ}  - {{id: z, type: u1, if: {needed}}}\n{TYPES}{INSTANCES}");
        let parsers = parsers(&source).unwrap();
        assert_eq!(read(&parsers, &input(2)), "no match", "{item}");
    }
}
