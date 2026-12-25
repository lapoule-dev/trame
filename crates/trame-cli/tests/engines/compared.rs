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
  has:
    seq:
      - {id: list, type: {switch-on: _root.n, cases: {2: u8, 3: s8}}, repeat: expr, repeat-expr: 1}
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
    let functions = Functions::new()
        .with("same", |_| Ok(Box::new(|bytes: &[u8]| Ok(bytes.to_vec()))))
        .with("said", |args| {
            let said: Vec<String> = args.iter().map(|arg| format!("{arg:?}")).collect();
            Ok(Box::new(move |_: &[u8]| Ok(said.join(" ").into_bytes())))
        });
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
    hold_in("", more, cases);
}

/// The same with more types.
fn hold_in(types: &str, more: &str, cases: &[(&str, &str, &str)]) {
    // A few in each description: to compile one takes longer than to read.
    for cases in cases.chunks(3) {
        let (mut fields, mut values) = (String::new(), String::new());
        for (at, (expr, _, same)) in cases.iter().enumerate() {
            let holds = quoted(&format!("({expr}) == {same}"));
            fields += &format!("  - {{id: z{at}, size: 0, if: {holds}}}\n");
            values += &format!("  w{at}: {{value: {}}}\n", quoted(expr));
        }
        let source = format!("{SEQ}{fields}{TYPES}{types}{INSTANCES}{more}{values}");
        let parsers = parsers(&source).unwrap_or_else(|why| panic!("{cases:?}: {why}"));
        let data = read(&parsers, &input(2));
        for (at, (expr, value, _)) in cases.iter().enumerate() {
            let [z, w] = ["z", "w"].map(|name| member(&data, &format!("{name}{at}")));
            assert_eq!(w, Some(*value), "{expr}: {data}");
            assert_eq!(z, Some("\"\""), "{expr}: {data}");
        }
    }
}

/// Holds each expression to having no value: none in the data, and no match
/// where a plan needs it.
fn without_value(more: &str, cases: &[&str]) {
    without_value_in("", more, cases);
}

/// The same with more types.
fn without_value_in(types: &str, more: &str, cases: &[&str]) {
    for expr in cases {
        let data = format!(
            "{SEQ}{TYPES}{types}{INSTANCES}{more}  w: {{value: {}}}\n",
            quoted(expr)
        );
        let parsers = parsers(&data).unwrap_or_else(|why| panic!("{expr}: {why}"));
        let data = read(&parsers, &input(2));
        assert_eq!(member(&data, "w"), None, "{expr}: {data}");
        let needed = quoted(&format!("({expr}) == ({expr})"));
        let plan =
            format!("{SEQ}  - {{id: z, type: u1, if: {needed}}}\n{TYPES}{types}{INSTANCES}{more}");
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

/// A list that is seen as bytes is bytes, wherever bytes are taken: put
/// beside others, in a list, on a side of a condition, read as text.
#[test]
fn a_list_seen_as_bytes_is_bytes() {
    hold(
        "  l: {value: \"[n, 3].as<bytes>\"}\n",
        &[
            ("[sb.q, 3, 1, 9].as<bytes> == b", "true", "true"),
            ("[sb.q, 3].as<bytes> != b", "true", "true"),
            ("[sb.q, 3].as<bytes> == [5, 3]", "true", "true"),
            ("[sb.q, 3].as<bytes> == [n, 3].as<bytes>", "false", "false"),
            ("[sb.q, 3].as<bytes> < b", "true", "true"),
            ("b <= [n, 3].as<bytes>", "false", "false"),
            ("[b, [n].as<bytes>][1] == [2]", "true", "true"),
            ("[b, [n].as<bytes>][n-1]", "\"02\"", "[2]"),
            ("[b, [n, 7].as<bytes>][n-1][1]", "7", "7"),
            ("[b, [n].as<bytes>][n-1].size", "1", "1"),
            ("[b, [n].as<bytes>].min", "\"02\"", "[2]"),
            ("[b, [n].as<bytes>].max", "\"05030109\"", "[5, 3, 1, 9]"),
            (
                "[[n].as<bytes>, [n, 1].as<bytes>].max",
                "\"0201\"",
                "[2, 1]",
            ),
            ("(n == 1 ? b : [n].as<bytes>)", "\"02\"", "[2]"),
            ("[n+63, 66].as<bytes>.to_s('ASCII')", "\"AB\"", "\"AB\""),
            (
                "[n+63, 66].as<bytes>.to_s('ASCII').reverse + s",
                "\"BAAbcA\"",
                "\"BAAbcA\"",
            ),
            ("[].as<bytes> == b", "false", "false"),
            ("[].as<bytes> < b", "true", "true"),
            ("[].as<bytes>.to_s('ASCII')", "\"\"", "\"\""),
            ("[5, 3, 1, 9].as<bytes> == b", "true", "true"),
            ("[5, 3, 1].as<bytes> == b", "false", "false"),
            ("[n == 2 ? 1 : 3, 4].as<bytes>", "\"0104\"", "[1, 4]"),
            ("l", "\"0203\"", "[2, 3]"),
            ("[l, b].min == l", "true", "true"),
            ("l[n-1] + l.size", "5", "5"),
        ],
    );
    // Each of its numbers has to be one that a byte holds.
    without_value(
        "",
        &[
            "[neg, 3].as<bytes> == b",
            "[n, 300].as<bytes> < b",
            "[b[0], b[7]].as<bytes> == b",
            "[b, [n * 200, 3].as<bytes>].min",
        ],
    );
}

/// `valid` holds bytes to a list that is bytes, as to bytes.
#[test]
fn bytes_have_to_be_what_a_list_says() {
    let source = |valid: &str| {
        format!(
            "{SEQ}  - {{id: z, size: 2, valid: {valid}}}\n{TYPES}{INSTANCES}  \
             w: {{pos: 4, size: 2, valid: {valid}}}\n"
        )
    };
    let file = |z: [u8; 2]| {
        let mut bytes = input(2);
        bytes[4..6].copy_from_slice(&z);
        bytes[20..22].copy_from_slice(&z);
        bytes
    };
    for (valid, right, wrong) in [
        ("'[n, 3].as<bytes>'", [2, 3], [2, 4]),
        ("'[sb.q, 3]'", [2, 3], [2, 4]),
        ("{min: '[n, 3].as<bytes>'}", [2, 3], [2, 2]),
        ("{max: '[n, 3].as<bytes>'}", [2, 3], [2, 4]),
        (
            "{min: '[n].as<bytes>', max: '[n, 200].as<bytes>'}",
            [2, 0],
            [3, 0],
        ),
        ("{any-of: ['[n, 3].as<bytes>', '[7, 7]']}", [2, 3], [3, 7]),
        ("{any-of: ['[sb.q, 3]', '[7, 7]']}", [7, 7], [7, 4]),
        ("{expr: '_ == [n, 3].as<bytes>'}", [2, 3], [4, 3]),
    ] {
        let parsers = parsers(&source(valid)).unwrap_or_else(|why| panic!("{valid}: {why}"));
        let found = read(&parsers, &file(right));
        let is = format!("\"{:02x}{:02x}\"", right[0], right[1]);
        assert_eq!(member(&found, "z"), Some(&*is), "{valid}: {found}");
        assert_eq!(member(&found, "w"), Some(&*is), "{valid}: {found}");
        assert_eq!(read(&parsers, &file(wrong)), "no match", "{valid}");
    }
}

/// The size of what an expression names is that of its type: nothing is read
/// for it, and what is named need not be there.
#[test]
fn a_size_is_that_of_the_type_of_what_is_named() {
    hold(
        "  sc: {pos: 4, type: sub, size: 4}
  one: {pos: 4, type: u1}
  signed: {pos: 4, type: s1}
  swapped: {pos: 4, type: u2be}
  wide: {pos: 4, type: u4}
  long: {pos: 4, type: f8}
  four: {pos: 0, type: b4}
  m: {pos: 0, contents: \"Ab\"}
  many: {pos: 0, type: pt, size: 3, repeat: expr, repeat-expr: 2}
  words: {pos: 0, size: 2, repeat: expr, repeat-expr: 2}
  left: {pos: 0, type: pt, if: 'n == 9'}
  same: {pos: 0, type: {switch-on: n, cases: {2: pt, 3: pt}}}
  mixed: {pos: 0, type: {switch-on: n, cases: {2: u1, 3: u2}}}
  chosen: {value: \"pts[1]\"}
  asked: {value: n, if: \"n == 9\"}
",
        &[
            ("pts[1]._sizeof", "2", "2"),
            ("pts[1].x._sizeof", "1", "1"),
            ("pts[9]._sizeof", "2", "2"),
            ("pts.last._sizeof", "2", "2"),
            ("arr.first._sizeof", "1", "1"),
            ("arr.max._sizeof", "1", "1"),
            ("strs[0]._sizeof", "2", "2"),
            ("strs.min._sizeof", "2", "2"),
            ("flts[0]._sizeof", "4", "4"),
            ("flts.max._sizeof", "4", "4"),
            ("b[0]._sizeof", "1", "1"),
            ("b.last._sizeof", "1", "1"),
            ("m._sizeof", "2", "2"),
            ("m[0]._sizeof", "1", "1"),
            ("words[0]._sizeof", "2", "2"),
            // A structure takes the bytes that are cut for it, and as a type
            // what the type takes.
            ("many[0]._sizeof", "3", "3"),
            ("many[0].as<pt>._sizeof", "2", "2"),
            ("sb.as<sub>._sizeof", "1", "1"),
            ("many[0].x._sizeof", "1", "1"),
            // The first of several of one type says what they take.
            ("[sb, sc][n - 1]._sizeof", "3", "3"),
            ("[sc, sb][n - 1]._sizeof", "4", "4"),
            ("(n == 2 ? sb : sc)._sizeof", "3", "3"),
            ("[pts, pts][0][1]._sizeof", "2", "2"),
            // The widest of several numbers.
            ("[one, n][0]._sizeof", "2", "2"),
            ("[n, wide][0]._sizeof", "4", "4"),
            ("[neg, one][0]._sizeof", "2", "2"),
            ("[one, 200][0]._sizeof", "1", "1"),
            ("(n == 2 ? n : n)._sizeof", "2", "2"),
            ("1._sizeof", "1", "1"),
            ("[f, f][0]._sizeof", "4", "4"),
            ("[four, four][0]._sizeof", "1", "1"),
            ("[b, b][0]._sizeof", "4", "4"),
            ("n.as<u1>._sizeof", "1", "1"),
            ("n.as<f4>._sizeof", "4", "4"),
            ("n.as<b4>._sizeof", "1", "1"),
            ("same._sizeof", "2", "2"),
            ("mixed._sizeof", "2", "2"),
            ("left._sizeof", "2", "2"),
            ("chosen._sizeof", "2", "2"),
            ("chosen.y._sizeof", "1", "1"),
            ("asked._sizeof", "2", "2"),
            ("asked._sizeof.to_s.length", "1", "1"),
        ],
    );
}

/// What was not read keeps its place in a list, and is nothing there.
#[test]
fn a_list_may_hold_what_was_not_read() {
    let more = "  pl: {value: \"pts[1]\", if: n == 9}
  sl: {value: s, if: n == 9}
  nl: {value: n, if: n == 9}
  al: {value: arr, if: n == 9}
";
    hold(
        more,
        &[
            ("[pl, pts[1]].size", "2", "2"),
            ("[pl, pts[1]][1].x", "1", "1"),
            ("[sl, s][1]", "\"AbcA\"", "\"AbcA\""),
            ("[nl, 300].size", "2", "2"),
            ("[nl, 300].last", "300", "300"),
            ("[al, arr][1][0]", "5", "5"),
            ("[[nl, 300], [n, 400]][0][1]", "300", "300"),
        ],
    );
    let lists = [
        ("[nl, 300]", "[null,300]"),
        ("[sl, s]", "[null,\"AbcA\"]"),
        ("[nl, 300][0]", ""),
        ("[pl, pts[1]].first.x", ""),
    ];
    for (expr, value) in lists {
        let source = format!(
            "{SEQ}{TYPES}{INSTANCES}{more}  w: {{value: {}}}\n",
            quoted(expr)
        );
        let data = read(&parsers(&source).unwrap(), &input(2));
        assert_eq!(member(&data, "w").unwrap_or_default(), value, "{expr}");
    }
}

/// What `valid` says of a float may be a number that is worked out, or one
/// that no float is.
#[test]
fn a_float_has_to_be_what_a_number_says() {
    let lets_pass = |valid: &str, float: f32| {
        let source = format!(
            "{SEQ}  - {{id: x, type: f4, valid: {valid}}}\n{TYPES}{INSTANCES}  \
             v: {{value: f * 2}}\n"
        );
        let mut input = input(2);
        input[20..24].copy_from_slice(&float.to_le_bytes());
        read(&parsers(&source).unwrap(), &input) != "no match"
    };
    // `f` is 1.5 and `n` is 2.
    for (valid, passes, others) in [
        ("f", &[1.5][..], &[1.25, -1.5, f32::NAN][..]),
        ("{min: f}", &[1.5, 9.0, f32::INFINITY], &[1.25, f32::NAN]),
        ("{max: n}", &[1.5, 2.0, f32::NEG_INFINITY], &[2.5, f32::NAN]),
        ("{min: neg, max: v}", &[-1.0, 3.0], &[-300.0, 3.5]),
        ("{min: 1, max: n}", &[1.0, 2.0], &[0.5, 2.5]),
        ("{any-of: [n, f, 7]}", &[1.5, 2.0, 7.0], &[0.0, f32::NAN]),
        // The first that is the float is enough.
        ("{any-of: [n, 1 / (n - 2)]}", &[2.0], &[1.5]),
        (
            "{min: 0x20000000000001}",
            &[9_007_199_254_740_992.0, 1e20],
            &[1.5, 9_007_198_717_870_080.0],
        ),
        ("{max: -0x20000000000001}", &[-1e20], &[1.5]),
        // An expression says alone what passes.
        ("{expr: _ != f}", &[1.25, f32::NAN], &[1.5]),
        ("{expr: _ > f}", &[2.0], &[1.5, f32::NAN]),
    ] {
        for float in passes {
            assert!(lets_pass(valid, *float), "{valid}: {float}");
        }
        for float in others {
            assert!(!lets_pass(valid, *float), "{valid}: {float}");
        }
    }
}

/// A float is asked for while it is read, whether its field has a name or
/// not.
#[test]
fn a_float_that_has_no_name_is_asked_for_as_it_is_read() {
    for (field, matches) in [
        ("{type: f4, repeat: until, repeat-until: _ > f}", true),
        ("{type: f4, valid: {expr: _ > f}}", true),
        ("{type: f4, valid: {expr: _ < f}}", false),
        ("{type: f8, valid: {expr: _ > f and _ != 2.5}}", true),
    ] {
        let source = format!("{SEQ}  - {field}\n{TYPES}{INSTANCES}");
        let read = read(&parsers(&source).unwrap(), &input(2));
        assert_eq!(read != "no match", matches, "{field}: {read}");
    }
}

/// What is decoded may be `contents`, which is then what the bytes decode
/// to, and a choice between strings and what is decoded.
#[test]
fn contents_are_decoded_and_a_string_of_a_choice_is_not() {
    let z = |field: &str| {
        let source = format!("{SEQ}  - {{id: z, {field}}}\n{TYPES}{INSTANCES}");
        let read = read(&parsers(&source).unwrap(), &input(2));
        match (&*read, member(&read, "z")) {
            ("no match", _) => read,
            (_, value) => value.unwrap_or("no value").to_string(),
        }
    };
    // The bytes are `zyxw`.
    for (field, value) in [
        ("contents: [0x7b, 0x78], process: xor(1)", "\"7b78\""),
        ("contents: [0x7b, 0x79], process: xor(1)", "no match"),
        ("contents: 'zy', process: xor(1)", "no match"),
        ("contents: 'zyxw', process: same", "\"7a797877\""),
        // It is all that they decode to.
        ("contents: 'Int(1)', process: said(1)", "\"496e74283129\""),
        ("contents: 'Int(1', process: said(1)", "no match"),
        ("contents: [0x7b], process: xor(1), if: n == 3", "no value"),
        (
            "contents: [0x7b], process: xor(1 + _index), repeat: expr, repeat-expr: 2",
            "[\"7b\",\"7b\"]",
        ),
        (
            "size: 2, process: xor(1), type: {switch-on: n, cases: {2: str, _: sub}}",
            "\"zy\"",
        ),
        (
            "size: 2, process: xor(1), type: {switch-on: n, cases: {3: str, _: sub}}",
            "{\"q\":123,\"pe\":124}",
        ),
        (
            "size: 2, process: xor(1), type: {switch-on: n, cases: {3: str, 4: sub}}",
            "\"7b78\"",
        ),
        (
            "size: 4, terminator: 0x78, process: xor(1), \
             type: {switch-on: n, cases: {2: strz, _: sub}}",
            "\"zy\"",
        ),
    ] {
        assert_eq!(z(field), value, "{field}");
    }
}

/// A list of integers that may stand where one of floats does is handed as
/// one: each is the nearest float.
#[test]
fn integers_beside_floats_are_handed_as_floats() {
    let said = |arg: &str| {
        let source = format!(
            "{SEQ}  - {{id: z, size: 1, process: {}}}\n{TYPES}  \
             reads: {{seq: [{{id: ints, type: s2, repeat: expr, repeat-expr: 2}}]}}\n\
             {INSTANCES}  \
             other: {{pos: 18, type: reads}}\n  \
             great: {{pos: 12, type: u8, repeat: expr, repeat-expr: 1}}\n  \
             either: {{pos: 12, type: {{switch-on: n, cases: {{2: u8, 3: s8}}}}, \
             repeat: expr, repeat-expr: 1}}\n  \
             below: {{pos: 12, type: {{switch-on: n, cases: {{3: u8, 2: s8}}}}, \
             repeat: expr, repeat-expr: 1}}\n  \
             chosen: {{value: 'n == 2 ? arr : flts'}}\n",
            quoted(&format!("said({arg})"))
        );
        let read = read(&parsers(&source).unwrap(), &input(2));
        let hex = member(&read, "z").unwrap_or_else(|| panic!("{read}"));
        let byte = |at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap();
        String::from_utf8((1..hex.len() - 1).step_by(2).map(byte).collect()).unwrap()
    };
    for (arg, handed) in [
        (
            "n == 2 ? arr : flts",
            "List([Float(5.0), Float(3.0), Float(1.0), Float(9.0)])",
        ),
        ("n == 3 ? arr : flts", "List([Float(1.5)])"),
        (
            "chosen",
            "List([Float(5.0), Float(3.0), Float(1.0), Float(9.0)])",
        ),
        (
            "n == 2 ? other.ints : flts",
            "List([Float(-257.0), Float(31098.0)])",
        ),
        // Without a sign, with one, and a choice that read one or the other.
        (
            "n == 2 ? great : flts",
            "List([Float(1.8374405014160617e19)])",
        ),
        (
            "n == 2 ? either : flts",
            "List([Float(1.8374405014160617e19)])",
        ),
        (
            "n == 2 ? below : flts",
            "List([Float(-7.233905954893358e16)])",
        ),
        ("[arr, flts][1]", "List([Float(1.5)])"),
        (
            "[arr, flts]",
            "List([List([Float(5.0), Float(3.0), Float(1.0), Float(9.0)]), List([Float(1.5)])])",
        ),
        // The same array as what it is, and as floats.
        (
            "arr, n == 2 ? arr : flts",
            "List([Int(5), Int(3), Int(1), Int(9)]) List([Float(5.0), Float(3.0), Float(1.0), Float(9.0)])",
        ),
    ] {
        assert_eq!(said(arg), handed, "{arg}");
    }
}

/// Numbers of eight bytes some of which have a sign and some of which have
/// none, by what each element of an array was read as.
#[test]
fn which_numbers_of_an_array_have_a_sign_is_kept() {
    // The first is below zero with a sign, and the second is not.
    let more = "  both: {pos: 12, type: {switch-on: _index, cases: {0: s8, 1: u8}}, \
                repeat: expr, repeat-expr: 2}
  apart: {pos: 12, type: {switch-on: _index, cases: {0: u8, 1: s8}}, \
                repeat: expr, repeat-expr: 2}
  chosen: {pos: 12, type: {switch-on: n, cases: {2: u8, 3: s8}}, \
                repeat: expr, repeat-expr: 1}
  told: {pos: 4, type: {switch-on: \"_index == 0 ? 0 : told[_index - 1] > 5 ? 1 : 2\", \
                cases: {0: s8, 1: u8, 2: s8}}, repeat: expr, repeat-expr: 3}
  having: {pos: 12, type: has}
  great: {value: chosen.max}
";
    hold(
        more,
        &[
            ("both.max", "8608764254616058234", "8608764254616058234"),
            ("both.min", "-72339059548933583", "-72339059548933583"),
            ("both.last", "8608764254616058234", "8608764254616058234"),
            ("both[n - 2]", "-72339059548933583", "-72339059548933583"),
            ("apart.max", "18374405014160618033", "18374405014160618033"),
            ("apart.min", "8608764254616058234", "8608764254616058234"),
            (
                "apart.first",
                "18374405014160618033",
                "18374405014160618033",
            ),
            (
                "apart[n - 2]",
                "18374405014160618033",
                "18374405014160618033",
            ),
            ("apart[n - 1]", "8608764254616058234", "8608764254616058234"),
            (
                "told[n - 1]",
                "18374405014160618033",
                "18374405014160618033",
            ),
            ("told.max", "18374405014160618033", "18374405014160618033"),
            ("told.min", "4593671620068967173", "4593671620068967173"),
            ("great", "18374405014160618033", "18374405014160618033"),
            (
                "having.list.max",
                "18374405014160618033",
                "18374405014160618033",
            ),
            (
                "having.list[n - 2]",
                "18374405014160618033",
                "18374405014160618033",
            ),
            (
                "[both[0], both[1]].min",
                "-72339059548933583",
                "-72339059548933583",
            ),
            ("both[0] < both[n - 1]", "true", "true"),
            ("both[n - 2] < 0", "true", "true"),
            ("apart[n - 2] > apart.last", "true", "true"),
            ("apart.max > apart[1]", "true", "true"),
            ("chosen.max > 5", "true", "true"),
            ("chosen[n - 2] > 5", "true", "true"),
            ("great > 5", "true", "true"),
            ("having.list[0] > 5", "true", "true"),
            ("having.list.last > 5", "true", "true"),
        ],
    );
}

/// A constant with a character that an encoding cannot write is a string
/// that no bytes are in it, and the character that stands for what is no
/// text is one like the others.
#[test]
fn a_constant_that_an_encoding_cannot_write_is_compared() {
    hold(
        "  wide: {pos: 4, size: 2, type: str, encoding: UTF-16LE}
  many: {pos: 0, size: 2, type: str, encoding: SJIS}
  written: {value: '[0xef, 0xbf, 0xbd].as<bytes>.to_s(\"UTF-8\")'}
",
        &[
            ("b.to_s(\"ASCII\") != \"\u{fffd}\"", "true", "true"),
            ("b.to_s(\"ASCII\") < \"\u{fffd}\"", "true", "true"),
            ("s == \"\u{fffd}\"", "false", "false"),
            ("s < \"\u{fffd}\"", "true", "true"),
            ("[s, \"\u{fffd}\"].min", "\"AbcA\"", "\"AbcA\""),
            ("[\"\u{fffd}\", s][n - 1]", "\"AbcA\"", "\"AbcA\""),
            ("wide == \"\u{fffd}\"", "false", "false"),
            ("wide < \"\u{fffd}\"", "true", "true"),
            ("many != \"\u{fffd}\"", "true", "true"),
            ("many < \"\u{e9}\"", "true", "true"),
            ("written == \"\u{fffd}\"", "true", "true"),
        ],
    );
}

/// Structures that compute lists.
const MAKERS: &str = "  p:
    seq: [{id: a, type: u1}, {id: c, type: u1}]
    instances:
      l: {value: \"[a, 300]\"}
      ls: {value: \"['zy', c.to_s]\"}
      lb: {value: \"[[a, c].as<bytes>, _root.b]\"}
      lf: {value: \"[1.5, _root.f * 2]\"}
      lp: {value: \"[me, _root.other]\"}
      me: {pos: 0, type: v}
      ll: {value: \"[[a, 300], [c, 400]]\"}
      lu: {value: \"[u, 5]\"}
      u: {pos: 0, type: u8}
      ar: {pos: 0, type: u2, repeat: expr, repeat-expr: 2}
      lr: {value: ar}
      lt: {value: \"a > 1 ? l : ll[1]\"}
  v:
    seq: [{id: v, type: u1}, {id: o, type: u1}]
    instances: {ln: {value: \"[v, o, 700]\"}}
  holds: {seq: [{id: xs, type: p, repeat: expr, repeat-expr: 2}, {id: one, type: p}]}
  told: {seq: [{id: v, size-eos: true}], instances: {l: {value: \"[v[0], v.size + 300]\"}}}
";
const MADE: &str = "  x: {pos: 6, type: p}
  xs: {pos: 4, type: p, repeat: expr, repeat-expr: 2}
  ys: {pos: 4, type: {switch-on: _index, cases: {0: v, 1: p}}, repeat: expr, repeat-expr: 2}
  none: {pos: 4, type: p, repeat: expr, repeat-expr: n - 2}
  other: {pos: 5, type: v}
  held: {pos: 8, type: holds}
  first: {pos: 4, type: v, repeat: until, repeat-until: \"_.ln[0] == 1\"}
  second: {pos: 4, type: v, repeat: until, repeat-until: \"_.ln[n - 2] == 1\"}
  third: {pos: 4, type: v, repeat: until, repeat-until: \"_index > 0 and third[_index - 1].ln[1] == 3\"}
  sized: {pos: 4, type: told, size: \"_index == 0 ? 1 : sized[_index - 1].l[n - 1] - 299\", \
          repeat: expr, repeat-expr: 3}
";

/// An element of a list that another structure computes, at a place that is
/// worked out where it is asked for.
#[test]
fn an_element_of_a_list_of_another_structure_is_found_at_any_place() {
    hold_in(
        MAKERS,
        MADE,
        &[
            ("x.l[n - 1]", "300", "300"),
            ("x.l[n - 2]", "1", "1"),
            ("x.l[1 + 0]", "300", "300"),
            ("x.ls[n - 2]", "\"zy\"", "\"zy\""),
            ("x.ls[n - 1].length", "1", "1"),
            ("x.ls[n - 1].to_i(16)", "9", "9"),
            ("x.ls[1].to_i(16)", "9", "9"),
            ("x.lb[n - 1]", "\"05030109\"", "[5, 3, 1, 9]"),
            ("x.lb[n - 2][n - 1]", "9", "9"),
            ("x.lf[n - 1]", "3", "3.0"),
            ("x.lp[n - 1].o", "1", "1"),
            ("x.lp[n - 1].ln[n]", "700", "700"),
            ("x.ll[n - 1][n - 1]", "400", "400"),
            ("x.ll[n - 1].size", "2", "2"),
            ("x.ll.last[n - 1]", "400", "400"),
            ("x.ll.first[n - 1]", "300", "300"),
            ("x.ll[n - 2].max", "300", "300"),
            ("x.lu[n - 2] > 5", "true", "true"),
            ("x.lr[n - 1]", "16739", "16739"),
            ("x.lt[n - 1]", "400", "400"),
            ("held.one.l[n - 1]", "300", "300"),
            // An element that was just read, or the one before it.
            ("first.size", "2", "2"),
            ("second.size", "2", "2"),
            ("third.size", "2", "2"),
            ("sized[n].v.size", "3", "3"),
        ],
    );
}

/// The same of a structure that is an element of an array: it is read again
/// for that.
#[test]
fn an_element_of_an_array_gives_those_of_its_lists() {
    hold_in(
        MAKERS,
        MADE,
        &[
            ("xs[1].l[0]", "1", "1"),
            ("xs[1].l[n - 1]", "300", "300"),
            ("xs[n - 2].l[0]", "5", "5"),
            ("xs.last.l[n - 2]", "1", "1"),
            ("xs[1].ls[0]", "\"zy\"", "\"zy\""),
            ("xs[1].ls[1].to_i(16)", "9", "9"),
            ("xs[1].ls[n - 1].length", "1", "1"),
            ("xs[1].lb[0][1]", "9", "9"),
            ("xs[1].lb[1][n - 2]", "5", "5"),
            ("xs[1].lf[1]", "3", "3.0"),
            ("xs[1].lf[n - 1]", "3", "3.0"),
            ("xs[1].lp[0].o", "98", "98"),
            ("xs[1].lp[n - 1].ln[n]", "700", "700"),
            ("xs[1].ll[1][0]", "9", "9"),
            ("xs[n - 1].ll[n - 1][n - 1]", "400", "400"),
            ("xs[n - 1].lu[0] > 5", "true", "true"),
            ("xs[0].lr[1]", "16739", "16739"),
            ("xs[0].lt[n - 1]", "300", "300"),
            // Of one of two types: the one that it is seen as.
            ("ys[1].as<p>.l[0]", "1", "1"),
            ("ys[1].as<p>.l[n - 1]", "300", "300"),
            ("held.xs[1].l[1]", "300", "300"),
            ("held.xs[1].l[n - 1]", "300", "300"),
            ("held.xs[n - 1].ll[n - 1][0]", "63", "63"),
        ],
    );
    // An array that has no element, or none there.
    without_value_in(
        MAKERS,
        MADE,
        &[
            "none.last.l[0]",
            "none.last.l[n - 1]",
            "xs[n].l[0]",
            "xs[1].l[n]",
        ],
    );
}

/// Holds what a type asks of the list `p` that it is handed, beside the
/// number `i`, which is 1: the byte that it reads itself is 122.
fn handed(more: &str, cases: &[(&str, &str, &str, &str, &str)]) {
    for (ty, list, asked, value, same) in cases {
        let types = format!(
            "  pa: {{params: [{{id: p, type: {}}}, {{id: i, type: u1}}], \
             seq: [{{id: own, type: u1}}], instances: {{r: {{value: {}}}}}}}\n",
            quoted(ty),
            quoted(asked)
        );
        let list = quoted(&format!("pa({list}, n - 1)"));
        let more = format!("{more}  k: {{pos: 20, type: {list}}}\n");
        hold_in(&types, &more, &[("k.r", value, same)]);
    }
}

/// An element of a list that a type is handed, at a place that whoever hands
/// the list knows, or at one that the type alone does.
#[test]
fn an_element_of_a_list_that_is_handed_is_found_at_any_place() {
    handed(
        "  four: {pos: 4, type: u2, repeat: expr, repeat-expr: 4}
  some: {pos: 4, type: u1, repeat: expr, repeat-expr: n + 2}\n",
        &[
            // Of an array, by a number of the structure above or by another
            // that is handed.
            ("u1[]", "arr", "p[_root.n]", "1", "1"),
            ("u1[]", "arr", "p[_parent.n - 1] * 2", "6", "6"),
            ("u1[]", "arr", "p[i + 1]", "1", "1"),
            ("u1[]", "arr", "p[i > 0 ? 3 : 0]", "9", "9"),
            // How long the array is only a field says.
            ("u1[]", "some", "p[i > 0 ? 3 : 0]", "9", "9"),
            ("u1[]", "some", "p[_root.n - i]", "3", "3"),
            ("f4[]", "flts", "p[_root.n - 2]", "1.5", "1.5"),
            ("str[]", "strs", "p[_root.n - 1]", "\"cA\"", "\"cA\""),
            ("str[]", "strs", "p[i].length", "2", "2"),
            ("str[]", "strs", "p[_root.n - 2].to_i(16)", "171", "171"),
            ("bytes[]", "[b, [n, 3].as<bytes>]", "p[i][0]", "2", "2"),
            ("pt[]", "pts", "p[_root.n - 1].y", "9", "9"),
            // By one that the type reads: the list says how long it is.
            ("u2[]", "[n, 300]", "p[own - 121]", "300", "300"),
            ("f8[]", "[1.5, f, n * 1.0]", "p[own - 120]", "2", "2.0"),
            (
                "str[]",
                "[\"x\", s]",
                "p[own - 121]",
                "\"AbcA\"",
                "\"AbcA\"",
            ),
            (
                "bytes[]",
                "[b, [n, 3].as<bytes>]",
                "p[own - 121][own - 122]",
                "2",
                "2",
            ),
            ("pt[]", "[pts[1], pts[0]]", "p[own - 121].y", "3", "3"),
            ("u1[]", "arr", "p[own - 119]", "9", "9"),
            (
                "u2[]",
                "four",
                "p[own - 121] + p[own - 120]",
                "2305",
                "2305",
            ),
        ],
    );
}

/// `_parent` in the place of an element is the structure that the field
/// gives as the parent, not the one that has the field.
#[test]
fn the_parent_that_a_field_gives_says_which_element_is_handed() {
    hold_in(
        "  pa: {params: [{id: p, type: 'u1[]'}], instances: {r: {value: 'p[_parent.q - 3]'}}}
  hs: {seq: [{id: s, type: sub}]}
  pc:
    params: [{id: p, type: 'u1[]'}]
    seq: [{id: own, type: u1}, {id: v, type: u1, if: 'p[_root._io.pos - 21] == 5'}]
  pb: {params: [{id: p, type: 'u1[]'}], instances: {r: {value: 'p[_parent.o - 121]'}}}
  other: {seq: [{id: o, type: u1}, {id: j, type: pb(_root.arr)}]}
",
        "  k: {pos: 0, type: pa(arr), parent: sb}
  k2: {pos: 20, type: other}
  k4: {pos: 20, type: pc(arr)}
  k3: {pos: 5, type: pa(arr), parent: held_sub.s}
  held_sub: {pos: 5, type: hs}
",
        &[
            ("k.r", "1", "1"),
            ("k2.j.r", "3", "3"),
            ("k3.r", "5", "5"),
            // Where the stream is differs from where the list was handed.
            ("k4.v", "121", "121"),
        ],
    );
}
