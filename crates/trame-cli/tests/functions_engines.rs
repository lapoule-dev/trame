//! What a description hands to a function that it does not define, and the
//! number that a string writes in a radix that is worked out: read by every
//! engine, each giving what the reference engine gives.

use trame_cli::{Arg, Engine, Found, Functions, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// What a function was handed, as text: `said` gives it in place of the
/// bytes that it decodes, and the type `said`, which has no byte, is it.
fn functions() -> Functions {
    fn told(args: &[Arg]) -> String {
        let args: Vec<String> = args.iter().map(|arg| format!("{arg:?}")).collect();
        args.join(" ").replace('"', "'")
    }
    Functions::new()
        .with("said", |args| {
            let told = told(args).into_bytes();
            Ok(Box::new(move |_: &[u8]| Ok(told.clone())))
        })
        .with_type("said", |args| {
            let told = Found::text(&told(args));
            Ok(Box::new(move |_: &[u8]| Ok((0, told.clone()))))
        })
}

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library {
        roots: vec![import(source).unwrap_or_else(|error| panic!("{error}\n{source}"))],
        imports: vec![Vec::new()],
    };
    let functions = functions();
    Engine::ALL.map(|engine| {
        let parser = Parser::new_with(&library, &[], engine, &functions);
        parser.unwrap_or_else(|error| panic!("{error}\n{source}"))
    })
}

/// Whether these bytes match, which every engine says, with the same data.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.parse(input).unwrap());
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first.map(|(_, data)| data)
}

/// What reads `x` as a number in the radix `r` and compares it with `n`:
/// one parser for each way of writing the string and the radix.
fn in_radix(string: &str, radix: &str) -> [Parser; 3] {
    parsers(&format!(
        "
meta: {{id: t, endian: le, encoding: UTF-8}}
seq:
  - {{id: r, type: s1}}
  - {{id: n, type: s8}}
  - {{id: x, type: strz}}
  - {{id: below, type: below}}
instances:
  twice: {{value: x + ''}}
  more: {{value: r + 1}}
types:
  below:
    seq: [{{id: same, size: 0, if: '{string}.to_i({radix}) == _parent.n'}}]
"
    ))
}

/// The bytes of a number, and the radix that it is written in.
fn written(radix: i8, number: i64, text: &str) -> Vec<u8> {
    [
        &[radix as u8][..],
        &number.to_le_bytes(),
        text.as_bytes(),
        &[0],
    ]
    .concat()
}

/// A radix that is read says the number that the standard library says of
/// the same digits; any other radix than those it has is no match, and so is
/// a digit that it lacks.
#[test]
fn a_string_is_a_number_in_a_radix_that_is_read() {
    let texts = [
        "0",
        "1",
        "10",
        "-101",
        "+7",
        "12",
        "77",
        "9",
        "89a",
        "ff",
        "-Ff",
        "zZ",
        "G",
        "z",
        "",
        "-",
        "+-1",
        " 1",
        "1 ",
        "1_0",
        "0x1",
        "é",
        "/",
        ":",
        "@",
        "[",
        "`",
        "{",
        "999999999999",
        "-zz9",
    ];
    for (string, radix) in [
        ("_parent.x", "_parent.r"),
        ("_parent.twice", "_parent.r"),
        ("_parent.x", "_parent.more - 1"),
        ("(_parent.x + _parent.x.substring(0, 0))", "_parent.r"),
        (
            "_parent.x.reverse.reverse",
            "(_parent.r > 0 ? _parent.r : 0)",
        ),
    ] {
        let parsers = in_radix(string, radix);
        for radix in [-128, -10, -1, 0, 1, 2, 3, 8, 9, 10, 11, 16, 35, 36, 37, 127] {
            for text in texts {
                // The standard library refuses such a radix by a panic.
                let is = (2..=36)
                    .contains(&radix)
                    .then(|| i64::from_str_radix(text, radix as u32).ok())
                    .flatten();
                let said = agreed(&parsers, &written(radix, is.unwrap_or(0), text));
                let (what, there) = (format!("{text:?} in {radix}: {said:?}"), is.is_some());
                assert_eq!(said.is_some(), there, "{what}");
                if there {
                    assert!(said.unwrap().contains(r#""same":"""#), "{what}");
                    let other = agreed(&parsers, &written(radix, is.unwrap() ^ 1, text));
                    assert!(!other.unwrap().contains("same"), "{what}");
                }
            }
        }
    }
}

/// A radix that the description writes and that is none is no match, only
/// where the number is asked for.
#[test]
fn a_radix_that_is_none_is_no_match_where_it_is_asked_for() {
    for radix in ["1", "37", "0", "-10", "256 + 16"] {
        let parsers = parsers(&format!(
            "
meta: {{id: t, endian: le, encoding: UTF-8}}
seq:
  - {{id: n, type: u1}}
  - {{id: x, type: strz}}
  - {{id: same, size: 0, if: 'n == 1 and x.to_i({radix}) != 1'}}
"
        ));
        assert_eq!(agreed(&parsers, b"\x0110\0"), None, "{radix}");
        assert!(agreed(&parsers, b"\x0210\0").is_some(), "{radix}");
    }
}

/// A file with one of everything that a function may be handed a part of.
/// `n` says which conditions hold.
fn file(n: u8) -> Vec<u8> {
    let mut file = vec![n];
    file.extend(b"weft\0");
    file.extend([1, 2, 0xff]);
    file.extend("w\u{e9}".encode_utf16().flat_map(u16::to_le_bytes));
    file.extend(b"`c");
    file.extend(b"to\0the\0loom\0");
    file.extend([2, 7, b'u', b'v', 3, 8, b'x', b'y', b'z']);
    file.extend(b"?end");
    file
}

/// What reads [`file`], and hands these arguments to a function and to a
/// type that are not in the description.
fn handing(args: &str) -> [Parser; 3] {
    parsers(&format!(
        "
meta: {{id: t, endian: le, encoding: UTF-8, ks-opaque-types: true}}
seq:
  - {{id: n, type: u1}}
  - {{id: s, type: strz}}
  - {{id: b, size: 3}}
  - {{id: w, type: str, size: 4, encoding: UTF-16LE}}
  - {{id: k, size: 2, process: xor(1)}}
  - {{id: v, type: strz, repeat: expr, repeat-expr: 3}}
  - {{id: e, type: one, repeat: expr, repeat-expr: 2}}
  - {{id: m, size: 1, if: n == 9}}
  - {{id: x, size: 1, type: words, process: 'said({args})'}}
  - {{id: y, type: 'said({args})'}}
instances:
  far: {{pos: _io.size - 3, type: str, size-eos: true}}
  up: {{value: 's.reverse + v[n % 3]'}}
  same: {{value: b}}
  may: {{value: s, if: n > 1}}
  one_of: {{value: 'n == 2 ? b : k'}}
types:
  words: {{seq: [{{id: said, type: str, size-eos: true}}]}}
  one:
    seq:
      - {{id: len, type: u1}}
      - {{id: a, type: u1}}
      - {{id: name, type: str, size: len}}
"
    ))
}

/// What the function and the type of [`handing`] were handed, which is the
/// same, or nothing for a file that does not match.
fn handed(args: &str, file: &[u8]) -> Option<String> {
    let data = agreed(&handing(args), file)?;
    let (_, said) = data.split_once(r#""x":{"said":""#).expect("the field `x`");
    let (said, rest) = said.split_once(r#""},"y":""#).expect("the field `y`");
    assert!(rest.starts_with(&format!("{said}\"")), "{data}");
    Some(said.replace(r"\\", r"\"))
}

/// A string of the file is text, whatever its encoding, and bytes are
/// those that stand there: read, decoded or made, wherever they are read.
#[test]
fn a_function_is_handed_strings_and_bytes_that_are_read_or_made() {
    let expected = [
        ("s", "Str('weft')"),
        ("b", "Bytes([1, 2, 255])"),
        ("w", "Str('w\u{e9}')"),
        ("k", "Bytes([97, 98])"),
        ("k.to_s(\"ASCII\")", "Str('ab')"),
        ("s + v[n]", "Str('weftloom')"),
        ("s.reverse", "Str('tfew')"),
        ("w.substring(1, 2)", "Str('\u{e9}')"),
        ("s.substring(2, 2)", "Str('')"),
        ("n.to_s", "Str('2')"),
        ("f\"{s}-{n}\"", "Str('weft-2')"),
        ("w.to_b(\"UTF-8\")", "Bytes([119, 195, 169])"),
        ("n == 2 ? s : w", "Str('weft')"),
        ("n == 3 ? \"none\" : w", "Str('w\u{e9}')"),
        ("n == 9 ? m : b", "Bytes([1, 2, 255])"),
        ("v.first", "Str('to')"),
        ("v[n - 1]", "Str('the')"),
        ("v.last", "Str('loom')"),
        ("v.max", "Str('to')"),
        ("[s, w, v[1]][n]", "Str('the')"),
        ("e[1].name", "Str('xyz')"),
        ("e[n - 2].name", "Str('uv')"),
        ("far", "Str('end')"),
        ("up", "Str('tfewloom')"),
        ("same", "Bytes([1, 2, 255])"),
        ("may", "Str('weft')"),
        ("one_of", "Bytes([1, 2, 255])"),
        (
            "n, s, k, 1.5, \"a\", n == 2, b",
            "Int(2) Str('weft') Bytes([97, 98]) \
          Float(1.5) Str('a') Bool(true) Bytes([1, 2, 255])",
        ),
    ];
    for (args, expected) in expected {
        let said = handed(args, &file(2));
        assert_eq!(said.as_deref(), Some(expected), "{args}");
    }
}

/// What is not read, or is no text, is no match, only where it is handed.
#[test]
fn what_is_not_there_is_no_match_where_it_is_handed() {
    for (args, not_there, there) in [
        ("m", 2, 9),
        ("n, m", 2, 9),
        ("may", 1, 2),
        ("n == 2 ? m : b", 2, 3),
        ("n == 2 ? s : may", 1, 2),
        ("v[n]", 3, 2),
        ("v[n - 2]", 1, 2),
        ("e[n - 1].name", 3, 2),
        ("w.substring(n, 2)", 3, 2),
    ] {
        let parsers = handing(args);
        assert_eq!(agreed(&parsers, &file(not_there)), None, "{args}");
        assert!(agreed(&parsers, &file(there)).is_some(), "{args}");
    }
    assert_eq!(handed("b.to_s(\"ASCII\")", &file(2)), None);
    // Bytes that are no text where the description says that they are.
    let mut file = file(2);
    file[2] = 0xe9;
    assert_eq!(handed("s", &file), None);
    assert_eq!(handed("n, s", &file), None);
    assert!(handed("w", &file).is_some());
    assert_eq!(handed("s.length", &file).as_deref(), Some("Int(4)"));
}

/// The reason is told with the name of the function and the place of what
/// is not there.
#[test]
fn why_a_function_is_not_handed_something_is_told() {
    let why = |args: &str, file: &[u8]| {
        let [parser, ..] = handing(args);
        parser.explain(file).unwrap().unwrap().to_string()
    };
    let said = why("n, m", &file(2));
    assert!(
        said.contains("the argument 2 of `said` is not there"),
        "{said}"
    );
    let mut file = file(2);
    file[2] = 0xe9;
    let said = why("s", &file);
    assert!(
        said.contains("the argument 1 of `said` is not text"),
        "{said}"
    );
}

/// What a structure hands is named from wherever it stands: a parameter,
/// the structure above, the first one, or a field of a structure.
#[test]
fn what_is_handed_is_found_from_any_structure() {
    let source = |args: &str| {
        format!(
            "
meta: {{id: t, endian: le, encoding: UTF-16LE, ks-opaque-types: true}}
seq:
  - {{id: s, type: str, size: 4}}
  - {{id: n, type: u1}}
  - {{id: a, type: 'one(s, n)'}}
types:
  one:
    params: [{{id: p, type: str}}, {{id: q, type: u1}}]
    seq:
      - {{id: b, size: q}}
      - {{id: c, type: two(b)}}
  two:
    params: [{{id: d}}]
    seq:
      - {{id: x, type: 'said({args})'}}
"
        )
    };
    let file = b"w\0e\0\x02\x05\x06";
    for (args, expected) in [
        ("d", "Bytes([5, 6])"),
        ("_parent.b", "Bytes([5, 6])"),
        ("_parent.p", "Str('we')"),
        ("_root.s", "Str('we')"),
        ("_root.s + _root.n.to_s", "Str('we2')"),
        ("_root.a.b, _parent._parent.s", "Bytes([5, 6]) Str('we')"),
    ] {
        let data = agreed(&parsers(&source(args)), file).expect("no match");
        assert!(
            data.contains(&format!(r#""x":"{expected}""#)),
            "{args}: {data}"
        );
    }
}

/// Where the stream is when Kaitai makes what it hands: past the bytes that
/// are decoded.
#[test]
fn what_is_made_from_the_place_is_made_past_the_bytes() {
    let parsers = parsers(
        "
meta: {id: t, encoding: ASCII, ks-opaque-types: true}
seq:
  - {id: a, size: 1}
  - {id: x, size: 2, type: words, process: 'said(_io.pos, _io.pos.to_s)'}
  - {id: y, size: 1, type: 'said(_io.pos, _io.pos.to_s)'}
types:
  words: {seq: [{id: said, type: str, size-eos: true}]}
",
    );
    let data = agreed(&parsers, b"abcd").unwrap();
    assert!(data.contains(r#""x":{"said":"Int(3) Str('3')"}"#), "{data}");
    assert!(data.contains(r#""y":"Int(4) Str('4')""#), "{data}");
}

/// What reads lists of every sort, and hands these arguments: to a function
/// after them, and to one that a structure below names.
fn listing(args: &str) -> [Parser; 3] {
    parsers(&format!(
        "
meta: {{id: t, endian: le, encoding: UTF-8, ks-opaque-types: true}}
seq:
  - {{id: n, type: u1}}
  - {{id: u, type: u2, repeat: expr, repeat-expr: n}}
  - {{id: f, type: f4, repeat: expr, repeat-expr: 2}}
  - {{id: b, type: b1, repeat: expr, repeat-expr: 3}}
  - {{id: c, type: b5}}
  - {{id: s, type: strz, repeat: until, repeat-until: '_ == \"loom\"'}}
  - {{id: w, type: str, size: 2, encoding: UTF-16LE, repeat: expr, repeat-expr: n}}
  - {{id: d, size: 2, process: xor(1), repeat: expr, repeat-expr: 2}}
  - {{id: m, contents: 'ab', repeat: expr, repeat-expr: 2}}
  - {{id: o, type: u1, repeat: expr, repeat-expr: 2, if: n == 9}}
  - {{id: e, type: one, repeat: expr, repeat-expr: 2}}
  - {{id: x, size: 1, type: words, process: 'said({args})'}}
  - {{id: y, type: 'said({args})'}}
  - {{id: rest, type: s1, repeat: eos}}
instances:
  far: {{pos: _io.size - 2, type: s1, repeat: eos}}
  two: {{value: '[n, u[0]]'}}
  same: {{value: u}}
  may: {{value: u, if: n > 1}}
  nest: {{value: '[[n + 0, 1], [u[0]]]'}}
types:
  words: {{seq: [{{id: said, type: str, size-eos: true}}]}}
  one:
    seq:
      - {{id: len, type: u1}}
      - {{id: a, type: u1, repeat: expr, repeat-expr: len}}
    instances:
      may: {{value: '[len + 0, 300]', if: len == 2}}
"
    ))
}

/// A file for [`listing`], that `n` elements stand in twice.
fn lists(n: u8) -> Vec<u8> {
    let mut file = vec![n];
    file.extend((0..u16::from(n)).flat_map(|i| (300 + i).to_le_bytes()));
    file.extend([1.5f32, -2.0].into_iter().flat_map(f32::to_le_bytes));
    file.push(0b101_00011);
    file.extend(b"to\0the\0loom\0");
    file.extend((0..u16::from(n)).flat_map(|i| (0xe9 + i).to_le_bytes()));
    file.extend(b"`c`eabab");
    file.extend([2, 7, 8, 1, 9]);
    file.extend([b'?', 1, 0xff, 0xfe]);
    file
}

fn listed(args: &str, file: &[u8]) -> Option<String> {
    let data = agreed(&listing(args), file)?;
    let (_, said) = data.split_once(r#""x":{"said":""#).expect("the field `x`");
    let (said, rest) = said.split_once(r#""},"y":""#).expect("the field `y`");
    assert!(rest.starts_with(&format!("{said}\"")), "{data}");
    Some(said.replace(r"\\", r"\"))
}

#[test]
fn a_function_is_handed_lists_that_are_read_or_made() {
    let expected = [
        ("u", "List([Int(300), Int(301)])"),
        ("f", "List([Float(1.5), Float(-2.0)])"),
        ("b", "List([Bool(true), Bool(false), Bool(true)])"),
        ("s", "List([Str('to'), Str('the'), Str('loom')])"),
        ("w", "List([Str('\u{e9}'), Str('\u{ea}')])"),
        ("d", "List([Bytes([97, 98]), Bytes([97, 100])])"),
        ("m", "List([Bytes([97, 98]), Bytes([97, 98])])"),
        ("e[0].a", "List([Int(7), Int(8)])"),
        ("e[n - 1].a", "List([Int(9)])"),
        ("e.last.a", "List([Int(9)])"),
        ("far", "List([Int(-1), Int(-2)])"),
        ("two", "List([Int(2), Int(300)])"),
        ("same", "List([Int(300), Int(301)])"),
        ("may", "List([Int(300), Int(301)])"),
        ("n == 2 ? u : same", "List([Int(300), Int(301)])"),
        ("n == 3 ? [256] : u", "List([Int(300), Int(301)])"),
        ("n == 3 ? u : [256]", "List([Int(256)])"),
        ("nest", "List([List([Int(2), Int(1)]), List([Int(300)])])"),
        ("nest[1]", "List([Int(300)])"),
        ("nest[n - 1]", "List([Int(300)])"),
        ("nest.first", "List([Int(2), Int(1)])"),
        ("nest.last", "List([Int(300)])"),
        ("e[0].may", "List([Int(2), Int(300)])"),
        ("[e[0].may, u][n - 2]", "List([Int(2), Int(300)])"),
        ("[e[1].may, u][n - 1]", "List([Int(300), Int(301)])"),
        ("[two, u][1]", "List([Int(300), Int(301)])"),
        ("[[300 / (n - 1)], u][1]", "List([Int(300), Int(301)])"),
        ("[1, 256]", "List([Int(1), Int(256)])"),
        ("[].as<u2[]>", "List([])"),
        ("[].as<bytes>", "Bytes([])"),
        ("n == 2 ? [].as<u2[]> : u", "List([])"),
        (
            "n == 3 ? [].as<f4[]> : f",
            "List([Float(1.5), Float(-2.0)])",
        ),
        (
            "n == 3 ? [].as<bool[]> : b",
            "List([Bool(true), Bool(false), Bool(true)])",
        ),
        (
            "[[].as<str[]>, [\"a\"]]",
            "List([List([]), List([Str('a')])])",
        ),
        (
            "[[].as<bytes[]>, d]",
            "List([List([]), List([Bytes([97, 98]), Bytes([97, 100])])])",
        ),
        ("[n, 1.5]", "List([Float(2.0), Float(1.5)])"),
        ("[n == 2, b[1]]", "List([Bool(true), Bool(false)])"),
        (
            "[\"a\", s[1], n.to_s]",
            "List([Str('a'), Str('the'), Str('2')])",
        ),
        ("[d[0], [n]]", "List([Bytes([97, 98]), Bytes([2])])"),
        (
            "[u, two]",
            "List([List([Int(300), Int(301)]), List([Int(2), Int(300)])])",
        ),
        (
            "u, n, s, [n + 0]",
            "List([Int(300), Int(301)]) Int(2) \
          List([Str('to'), Str('the'), Str('loom')]) List([Int(2)])",
        ),
        ("u.size, u.max", "Int(2) Int(301)"),
    ];
    for (args, expected) in expected {
        let said = listed(args, &lists(2));
        assert_eq!(said.as_deref(), Some(expected), "{args}");
    }
}

/// A list that is not read, or that has something that is not there, is no
/// match where it is handed; one of no element is a list.
#[test]
fn a_list_that_is_not_there_is_no_match_where_it_is_handed() {
    for args in [
        "o",
        "n, o",
        "may",
        "[o, u]",
        "nest[n + 1]",
        "[u[n]]",
        "[n / (n - 1)]",
        "nest[2]",
        "e[n].may",
        "e.last.may",
        "[e.last.may, u][n - 1]",
        "[[300 / (n - 1)], u][1]",
        "[[300 / (n - 1)], u].last",
    ] {
        let parsers = listing(args);
        let not = if args == "o" { 2 } else { 1 };
        assert_eq!(agreed(&parsers, &lists(not)), None, "{args}");
    }
    assert_eq!(listed("o", &lists(9)), None);
    assert_eq!(
        listed("u, w, e[0].a", &lists(0)).as_deref(),
        Some("List([]) List([]) List([Int(7), Int(8)])")
    );
    assert_eq!(
        listed("n == 0 ? u : o", &lists(0)).as_deref(),
        Some("List([])")
    );
    // One that is no text among strings.
    let mut file = lists(2);
    let at = file.iter().position(|byte| *byte == b't').unwrap();
    file[at] = 0xff;
    assert_eq!(listed("s", &file), None);
    assert!(listed("u", &file).is_some());
}

/// Which list is bytes, and which is an array, is said by what its items
/// are: Kaitai looks at their types.
#[test]
fn a_list_is_bytes_when_each_item_is_a_number_of_one_byte() {
    let source = |arg: &str| {
        format!(
            "
meta: {{id: t, endian: le, encoding: ASCII, ks-opaque-types: true}}
seq:
  - {{id: a, type: u1}}
  - {{id: b, type: s1}}
  - {{id: c, type: u2}}
  - {{id: d, type: b4}}
  - {{id: e, type: b1}}
  - {{id: g, type: b3}}
  - {{id: v, type: u1, enum: some}}
  - {{id: l, type: u1, repeat: expr, repeat-expr: 2}}
  - {{id: r, size: 2}}
  - {{id: s, type: 'sub(a, l, v)'}}
instances:
  alias: {{value: a}}
  bytes: {{value: '[a, 3]'}}
  same: {{value: bytes}}
types:
  sub:
    params:
      - {{id: h, type: u1}}
      - {{id: many, type: 'u1[]'}}
      - {{id: k, type: u1, enum: some}}
    seq:
      - {{id: x, type: 'said({arg})'}}
enums: {{some: {{1: one}}}}
"
        )
    };
    let file = [7, 8, 1, 0, 0x5a, 1, 4, 5, b'a', b'b'];
    for (arg, expected) in [
        ("[1, 2]", "Bytes([1, 2])"),
        ("[0, 255]", "Bytes([0, 255])"),
        ("[0, 256]", "List([Int(0), Int(256)])"),
        ("[-1]", "List([Int(-1)])"),
        ("[1, 2].as<u1[]>", "List([Int(1), Int(2)])"),
        ("[_root.a, 2]", "Bytes([7, 2])"),
        ("[_root.a, 2].as<u1[]>", "List([Int(7), Int(2)])"),
        ("[_root.b]", "Bytes([8])"),
        ("[_root.c]", "List([Int(1)])"),
        ("[_root.a, _root.c]", "List([Int(7), Int(1)])"),
        ("[_root.d]", "List([Int(5)])"),
        ("[_root.e]", "List([Bool(true)])"),
        ("[_root.v]", "List([Int(1)])"),
        ("[_root.a + 0]", "List([Int(7)])"),
        ("[_root.c.as<u1>]", "Bytes([1])"),
        ("[_root.c.as<s1>]", "Bytes([1])"),
        ("[k]", "List([Int(1)])"),
        ("[many]", "List([List([Int(4), Int(5)])])"),
        ("[_root.l]", "List([List([Int(4), Int(5)])])"),
        ("[_root.alias]", "Bytes([7])"),
        ("[_root.l[0], _root.l.last]", "Bytes([4, 5])"),
        ("[_root.r[0], _root.r.last]", "Bytes([97, 98])"),
        ("[_root.r.size]", "List([Int(2)])"),
        ("[h, 1]", "Bytes([7, 1])"),
        ("[many[1]]", "Bytes([5])"),
        ("[h > 1 ? h : 3]", "Bytes([7])"),
        ("[h > 1 ? h : 300]", "List([Int(7)])"),
        ("many", "List([Int(4), Int(5)])"),
        ("_root.bytes", "Bytes([7, 3])"),
        ("_root.same", "Bytes([7, 3])"),
        ("h == 7 ? [h] : _root.r", "Bytes([7])"),
        ("h == 8 ? [h] : _root.r", "Bytes([97, 98])"),
        ("[[h], _root.r]", "List([Bytes([7]), Bytes([97, 98])])"),
        ("[[h], _root.r][many[0] - 3]", "Bytes([97, 98])"),
    ] {
        let data = agreed(&parsers(&source(arg)), &file).expect("no match");
        assert!(
            data.contains(&format!(r#""x":"{expected}""#)),
            "{arg}: {data}"
        );
    }
}

/// Why a description has no parser.
fn refused(source: &str) -> String {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    let parser = Parser::new_with(&library, &[], Engine::Reference, &functions());
    parser.map(|_| ()).expect_err(source).to_string()
}

/// Nothing says what a list of nothing holds, but a type that it is seen as.
#[test]
fn a_list_of_nothing_that_is_not_cast_is_refused() {
    for arg in ["[]", "n == 1 ? [] : []", "[[], [n]]", "none", "[none]"] {
        let source = format!(
            "
meta: {{id: t, ks-opaque-types: true}}
seq:
  - {{id: n, type: u1}}
  - {{id: x, type: 'said({arg})'}}
instances:
  none: {{value: '[]'}}"
        );
        let said = refused(&source);
        assert!(
            said.contains("t/x: type/argument that is an empty list"),
            "{arg}: {said}"
        );
    }
}

/// What is looked at to say what is handed is bounded, whatever the
/// description names.
#[test]
fn what_cannot_be_looked_through_is_refused() {
    let source = |arg: &str, instances: &str| {
        format!(
            "
meta: {{id: t, ks-opaque-types: true}}
seq:
  - {{id: n, type: u2le}}
  - {{id: x, type: 'said({arg})'}}
instances:
  last: {{value: n}}
{instances}"
        )
    };
    let chain = |next: &dyn Fn(String) -> String| -> String {
        let link = |i: usize| {
            let to = if i == 0 {
                "last".into()
            } else {
                format!("a{}", i - 1)
            };
            format!("  a{i}: {{value: '{}'}}\n", next(to))
        };
        (0..60).map(link).collect()
    };
    let twice = chain(&|to| format!("n == 1 ? {to} : {to}"));
    let long = "made of more expressions than are looked at";
    let deep = "a list inside more others than a plan hands";
    let nested = |lists: usize| format!("{}n{}", "[".repeat(lists), "]".repeat(lists));
    let many = |count: usize| format!("[{}]", vec!["n"; count].join(", "));
    for (arg, instances, why) in [
        ("a59", &twice, long),
        ("[a59]", &twice, long),
        (&nested(17), &twice, deep),
        (&many(20_000), &twice, long),
    ] {
        let said = refused(&source(arg, instances));
        assert!(
            said.contains(&format!("t/x: type/argument that is {why}")),
            "{said}"
        );
    }
    let circle = "  a: {value: b}\n  b: {value: a}\n";
    for arg in ["a", "[a]", "n == 1 ? a : b", "a[0]"] {
        let said = refused(&source(arg, circle));
        assert!(
            said.contains("t/x") || said.contains("/instances/"),
            "{arg}: {said}"
        );
    }
    for arg in ["a30", "[a30, a29]", &nested(12), &many(300)] {
        let parsers = parsers(&source(arg, &chain(&|to| to)));
        assert!(agreed(&parsers, &[1, 1]).is_some());
    }
}

/// An array is handed as far as it was read, by its own elements too, and
/// from any structure that names it.
#[test]
fn an_array_is_handed_as_far_as_it_was_read() {
    let found = |source: &str, file: &[u8]| agreed(&parsers(source), file).expect("no match");
    let head = "
meta: {id: t, encoding: ASCII, ks-opaque-types: true}
seq:
  - {id: n, type: u1}
";
    // Kaitai adds an element to the array once it is decoded.
    let own = format!(
        "{head}  - {{id: v, size: 1, process: 'said(v, v.size)', repeat: expr, repeat-expr: n}}\n"
    );
    let data = found(&own, b"\x03abc");
    let hex = |text: &str| -> String { text.bytes().map(|byte| format!("{byte:02x}")).collect() };
    let none = "List([]) Int(0)";
    let one = format!("List([Bytes({:?})]) Int(1)", none.as_bytes());
    assert!(
        data.contains(&hex(none)) && data.contains(&hex(&one)),
        "{data}"
    );

    let below = format!(
        "{head}  - {{id: v, type: u2le, repeat: expr, repeat-expr: n}}
  - {{id: r, type: row(v), repeat: expr, repeat-expr: 2}}
  - {{id: end, type: 'said(r[0].w, r[1].w, r.last.w, last.w, last.v)'}}
types:
  row:
    params: [{{id: p, type: 'u2[]'}}]
    seq:
      - {{id: k, type: u1}}
      - {{id: w, type: s1, repeat: until, repeat-until: _ == 0}}
      - {{id: x, type: 'said(p, _parent.v, _root.v, w, _parent.r.size)'}}
      - {{id: y, type: 'said(_parent.last.v)'}}
  far:
    seq:
      - {{id: w, type: u1, repeat: eos}}
    instances:
      v: {{pos: 0, type: strz, repeat: eos}}
instances:
  last: {{pos: _io.size - 4, size: 4, type: far}}
"
    );
    let file = b"\x02\x05\x01\x06\x01\x01\xff\0\x02\x07\x08\0ab\0\0";
    let data = found(&below, file);
    let v = "List([Int(261), Int(262)])";
    let far = "List([Str('ab'), Str('')])";
    for wanted in [
        format!(r#""w":[-1,0],"x":"{v} {v} {v} List([Int(-1), Int(0)]) Int(0)","y":"{far}""#),
        format!(r#""w":[7,8,0],"x":"{v} {v} {v} List([Int(7), Int(8), Int(0)]) Int(1)""#),
        format!(
            r#""end":"List([Int(-1), Int(0)]) List([Int(7), Int(8), Int(0)]) \
               List([Int(7), Int(8), Int(0)]) List([Int(97), Int(98), Int(0), Int(0)]) {far}""#
        ),
    ] {
        let wanted = wanted
            .split("\\\n")
            .map(str::trim_start)
            .collect::<String>();
        assert!(data.contains(&wanted), "{wanted}\n{data}");
    }
}

/// A list that a computed instance makes from where the stream is has the
/// items that it had where it was first asked for.
#[test]
fn a_list_that_depends_on_the_place_is_kept_as_it_was() {
    let source = "
meta: {id: t, encoding: ASCII, ks-opaque-types: true}
seq:
  - {id: a, type: u1}
  - {id: b, type: 'said(here, there)'}
  - {id: c, type: u2le}
  - {id: d, type: 'said(here, [here, [_io.pos]], there)'}
instances:
  here: {value: '[_io.pos, 300 + c]'}
  there: {value: '[_io.pos].as<bytes>'}
";
    let source = source.replace("300 + c", "300 + a");
    let data = agreed(&parsers(&source), b"\x01\x02\x03").expect("no match");
    let here = "List([Int(1), Int(301)])";
    assert!(
        data.contains(&format!(r#""b":"{here} Bytes([1])""#)),
        "{data}"
    );
    let wanted = format!(r#""d":"{here} List([{here}, List([Int(3)])]) Bytes([1])""#);
    assert!(data.contains(&wanted), "{data}");
}

/// A field that is read when a list has two items, which `n` tells of.
fn two_items(list: &str, more: &str) -> String {
    format!(
        "
meta: {{id: t, endian: le, encoding: ASCII}}
seq:
  - {{id: n, type: u1}}
  - {{id: u, type: u2, repeat: expr, repeat-expr: 2}}
  - {{id: q, type: p}}
  - {{id: r, type: p}}
  - {{id: z, type: u1, if: '{list}.size == 2'}}
instances:
  two: {{value: '[n, u[0]]'}}
  by: {{value: '[300 / (n - 1), 5]'}}
  may: {{value: '[300 / (n - 1), 5]', if: n != 1}}
  nest: {{value: '[[n + 0, 1], [n + 5, 2]]'}}
  same: {{value: u}}
  both: {{value: '[q, r]'}}
  one: {{value: q}}
{more}
types:
  p:
    seq: [{{id: a, type: u1}}]
    instances:
      two: {{value: '[a, 300]'}}
      by: {{value: '[300 / (_root.n - 1), 5]'}}
      may: {{value: '[300 / (_root.n - 1), 5]', if: _root.n != 1}}
      same: {{value: _root.u}}
      both: {{value: '[_root.q, _root.r]'}}
"
    )
}

/// Kaitai makes a list before anything is asked of it, with the lists that
/// it is made of: one that cannot be worked out is no match, asked for or
/// not.
#[test]
fn a_list_is_worked_out_with_the_lists_that_it_is_made_of() {
    let file = |n: u8| [n, 44, 1, 45, 1, 7, 8, b'z'];
    for (list, with_one) in [
        ("[two, u]", true),
        ("[u, two]", true),
        ("[same, u]", true),
        ("[two.as<u4[]>, u]", true),
        ("[nest, nest]", true),
        ("[nest[n - 1], nest[0]]", true),
        ("[both, both]", true),
        ("[one, q]", true),
        ("[q.two, u]", true),
        ("[q.same, u]", true),
        ("[q.both, both]", true),
        ("[[two, u], [u, u]]", true),
        // The division is by nothing where `n` is 1.
        ("[by, u]", false),
        ("[u, by]", false),
        ("[[300 / (n - 1)], u]", false),
        ("[[by], [u]]", false),
        ("[nest[2 - n], u]", true),
        ("[nest[n * 3 - 5 + (n == 1 ? 2 : 0)], u]", true),
        ("[nest[n == 1 ? 2 : 0], u]", false),
        ("[u, nest[n - 2]]", false),
        ("[q.by, u]", false),
        // Nothing is worked out of what is not there, or not chosen.
        ("[may, u]", true),
        ("[q.may, u]", true),
        ("[n == 1 ? u : by, u]", true),
        ("[n == 1 ? by : u, u]", false),
        ("[300 / (n - 1) == 300 ? q : r, q]", false),
    ] {
        let parsers = parsers(&two_items(list, ""));
        let read = |n| agreed(&parsers, &file(n)).is_some_and(|data| data.contains("\"z\":122"));
        assert!(read(2), "{list}");
        assert_eq!(read(1), with_one, "{list}");
    }
}

/// What a list is made of is looked through to a bound.
#[test]
fn a_list_inside_too_many_others_is_refused() {
    let chain = |links: usize, next: &dyn Fn(&str) -> String| -> String {
        let link = |i: usize| match i {
            0 => "  a0: {value: two}\n".into(),
            i => format!("  a{i}: {{value: '{}'}}\n", next(&format!("a{}", i - 1))),
        };
        (0..links).map(link).collect()
    };
    let same = |to: &str| to.to_string();
    let inside = |to: &str| format!("[{to}]");
    let twice = |to: &str| format!("[{to}, {to}]");
    let deep = "expr/nested more than 64 deep";
    // What is not looked through to its end is not known to be a list.
    let unknown = "expr/array";
    for (last, more, why) in [
        ("a1999", chain(2000, &same), deep),
        ("a1999", chain(2000, &inside), deep),
        ("a1999", chain(2000, &twice), unknown),
        (
            "a",
            "  a: {value: '[b, b]'}\n  b: {value: '[a, a]'}\n".into(),
            unknown,
        ),
        (
            "a",
            "  a: {value: b}\n  b: {value: a}\n".into(),
            "instance/defined by itself",
        ),
    ] {
        let said = refused(&two_items(&format!("[{last}, {last}]"), &more));
        assert!(said.contains(&format!("t/z: {why}")), "{said}");
    }
    for (last, more) in [
        ("a30", chain(31, &same)),
        ("a20", chain(21, &inside)),
        ("a9", chain(10, &twice)),
    ] {
        let parsers = parsers(&two_items(&format!("[{last}, {last}]"), &more));
        assert!(agreed(&parsers, &[2, 44, 1, 45, 1, 7, 8, b'z']).is_some());
    }
}
