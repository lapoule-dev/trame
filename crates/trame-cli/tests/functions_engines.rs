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
