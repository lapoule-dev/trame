//! What is read across streams, by every engine: in decoded bytes from
//! outside them, in the file from inside them, and from one stream of
//! decoded bytes to another. The compiled engine gives the data the
//! reference engine gives, and that data is what the bytes hold.

use std::path::Path;

use trame_cli::{Engine, Parser};
use trame_core::lower::Missing;
use trame_core::model::Library;
use trame_ksy::import::import;

/// The parsers of a description, one for each engine: every instance of it
/// is read.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library {
        roots: vec![import(source).unwrap_or_else(|error| panic!("{error}\n{source}"))],
        imports: vec![Vec::new()],
    };
    Engine::ALL.map(|engine| {
        let parser = Parser::new(&library, engine);
        let parser = parser.unwrap_or_else(|error| panic!("{error}\n{source}"));
        assert_eq!(parser.unread(), [""; 0], "{source}");
        parser
    })
}

/// The data of these bytes and the paths of what was left out of it, each
/// with why, which every engine gives: nothing when the bytes do not
/// match.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<(String, Vec<(String, Missing)>)> {
    let [first, others @ ..] = parsers.each_ref().map(|parser| {
        let data = parser.data(input).unwrap_or_else(|error| panic!("{error}"));
        let told = parser.check_told(input).unwrap();
        let data = data.map(|data| {
            // Checking alone leaves out the same.
            let told = told.as_ref().expect("checked");
            assert_eq!(told.left_out.as_ref(), Ok(&data.left_out), "{input:?}");
            let left = data.left_out.into_iter().map(|left| (left.path, left.why));
            (data.json, left.collect())
        });
        assert!(data.is_some() || told.is_none(), "{input:?}");
        data
    });
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first
}

/// The data of these bytes, with nothing left out of it.
fn data(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    agreed(parsers, input).map(|(json, left)| {
        assert_eq!(left, [], "{input:?}: {json}");
        json
    })
}

fn xored(bytes: &[u8], key: u8) -> Vec<u8> {
    bytes.iter().map(|byte| byte ^ key).collect()
}

/// Two streams one inside the other: eight bytes that are decoded with 1,
/// of which four, from the second, are decoded with 2. A byte is read from
/// the file, from the first and from the second, in each of the three, at
/// the place that the first byte of the file says. Every stream is named
/// from the root, by the structures that are read in it too.
const NESTED: &str = "
meta: {id: t}
seq:
  - {id: at, type: u1}
  - {id: outer, type: outer, size: 8, process: xor(1)}
types:
  outer:
    seq:
      - {id: a, type: u1}
      - {id: inner, type: inner, size: 4, process: xor(2)}
    instances:
      in_file: {io: _root._io, pos: _root.at, type: u1}
      in_outer: {io: _root.outer._io, pos: _root.at, type: u1}
      in_inner: {io: _root.outer.inner._io, pos: _root.at, type: u1}
  inner:
    seq:
      - {id: b, type: u1}
    instances:
      in_file: {io: _root._io, pos: _root.at, type: u1}
      in_outer: {io: _root.outer._io, pos: _root.at, type: u1}
      in_inner: {io: _root.outer.inner._io, pos: _root.at, type: u1}
instances:
  in_file: {pos: at, type: u1}
  in_outer: {io: outer._io, pos: at, type: u1}
  in_inner: {io: outer.inner._io, pos: at, type: u1}
";

#[test]
fn a_byte_is_read_in_each_stream_from_each_other() {
    let parsers = parsers(NESTED);
    let outer = [10, 21, 22, 23, 24, 15, 16, 17];
    let inner = xored(&outer[1..5], 2);
    for at in 0..12 {
        let file = [&[at][..], &xored(&outer, 1)].concat();
        let streams = [
            ("in_file", &file[..]),
            ("in_outer", &outer),
            ("in_inner", &inner),
        ];
        let (json, left) = agreed(&parsers, &file).expect("no match");
        // The three bytes as each structure has them, or why they are not
        // there: every one is found or left out whatever reads it.
        let mut told = String::new();
        let mut lost = Vec::new();
        for (name, bytes) in streams {
            match bytes.get(usize::from(at)) {
                Some(byte) => told.push_str(&format!(",\"{name}\":{byte}")),
                // The end of a stream is a place of it, with no byte.
                None if usize::from(at) == bytes.len() => lost.push((name, Missing::NoMatch)),
                None => lost.push((name, Missing::Outside)),
            }
        }
        let (a, b) = (outer[0], inner[0]);
        let expected = format!(
            "{{\"at\":{at},\"outer\":{{\"a\":{a},\"inner\":{{\"b\":{b}{told}}}{told}}}{told}}}"
        );
        assert_eq!(json, expected);
        let holders = ["outer/inner/", "outer/", ""];
        let expected: Vec<_> = holders
            .iter()
            .flat_map(|holder| {
                let path = move |(name, why): &(_, _)| (format!("{holder}{name}"), *why);
                lost.iter().map(path)
            })
            .collect();
        assert_eq!(left, expected, "{at}");
    }
}

#[test]
fn what_is_read_across_streams_is_used_by_what_follows() {
    // The count comes from decoded bytes, the bytes that are counted from
    // the file, and the last field is read when the two streams say the
    // same.
    let parsers = parsers(
        "
meta: {id: t}
seq:
  - {id: head, size: 2}
  - {id: body, type: body, size: 3, process: xor(0x20)}
  - {id: rest, size: count}
  - {id: same, type: u1, if: head == body.name}
instances:
  count: {io: body._io, pos: 2, type: u1}
types:
  body:
    seq:
      - {id: name, size: first - 0x60}
    instances:
      first: {io: _root._io, pos: 1, type: u1}
",
    );
    // `name` is as many bytes as the second byte of the file says: `b`, 2.
    let found = data(&parsers, b"abAB\x21-!").unwrap();
    assert_eq!(
        found,
        r#"{"head":"6162","body":{"name":"6162","first":98},"rest":"2d","same":33,"count":1}"#
    );
    let found = data(&parsers, b"abAC\x20!").unwrap();
    assert_eq!(
        found,
        r#"{"head":"6162","body":{"name":"6163","first":98},"rest":"","count":0}"#
    );
    // Three bytes counted where two are left.
    assert_eq!(data(&parsers, b"abAB\x23-!"), None);
}

/// Elements that are decoded, one of which is chosen by a number that is
/// read: `which`, then `n` elements of three bytes.
fn chosen(rest: &str) -> String {
    format!(
        "
meta: {{id: t}}
seq:
  - {{id: which, type: u1}}
  - {{id: n, type: u1}}
  - {{id: parts, type: part, size: 3, process: xor(1 + _index), repeat: expr, repeat-expr: n}}
types:
  part:
    seq:
      - {{id: a, type: u1}}
      - {{id: deep, type: deep, size: 2, process: xor(0x40)}}
  deep:
    seq:
      - {{id: b, type: u1}}
{rest}"
    )
}

/// Such a file: the bytes of each element, once it is decoded.
fn parted(which: u8, parts: &[[u8; 3]]) -> Vec<u8> {
    let mut file = vec![which, parts.len() as u8];
    for (key, part) in (1..).zip(parts) {
        file.extend(xored(part, key));
    }
    file
}

#[test]
fn an_element_that_is_decoded_is_chosen_by_an_index() {
    let source = chosen(
        "instances:
  far: {io: 'parts[which]._io', pos: 2, type: u1}
  deeper: {io: 'parts[which].deep._io', pos: 1, type: u1}
  size: {value: 'parts[which]._io.size'}
",
    );
    let parsers = parsers(&source);
    let parts = [[5, 6, 7], [8, 9, 10], [11, 12, 13]];
    for which in 0..5 {
        let found = agreed(&parsers, &parted(which, &parts));
        let shown: Vec<_> = parts
            .iter()
            .map(|[a, b, _]| format!("{{\"a\":{a},\"deep\":{{\"b\":{}}}}}", b ^ 0x40))
            .collect();
        let start = format!(
            "{{\"which\":{which},\"n\":3,\"parts\":[{}]",
            shown.join(",")
        );
        let (json, left) = found.expect("no match");
        match parts.get(usize::from(which)) {
            Some([.., last]) => {
                let deeper = last ^ 0x40;
                let read = format!(",\"far\":{last},\"deeper\":{deeper},\"size\":3}}");
                assert_eq!((json, left), (start + &read, Vec::new()), "{which}");
            }
            // No such element: no stream to read in, and no size.
            None => {
                assert_eq!(json, start + "}", "{which}");
                let paths: Vec<_> = left.iter().map(|(path, _)| path.as_str()).collect();
                assert_eq!(paths, ["far", "deeper"], "{which}");
            }
        }
    }
}

#[test]
fn where_a_stream_stands_is_told_in_an_element_that_is_read_again() {
    // `far` is read in the stream of an element chosen by an index: the
    // stream it stands in is that of the element, wherever the engines
    // decoded it.
    let source = chosen(
        "  far:
    seq:
      - {id: skipped, type: u1}
      - {id: at, type: 'told(_io.pos, _io.size, _io.eof)'}
      - {id: last, type: u1}
      - {id: end, type: 'told(_io.pos, _io.size, _io.eof)'}
  told:
    params: [{id: p, type: u1}, {id: s, type: u1}, {id: e, type: bool}]
    instances:
      pos: {value: p}
      size: {value: s}
      eof: {value: e}
instances:
  far: {io: 'parts[which]._io', pos: 1, type: far}
  deeper: {io: 'parts[which].deep._io', pos: 0, type: far}
",
    );
    let parsers = parsers(&source);
    let parts = [[5, 6, 7], [8, 9, 10], [11, 12, 13]];
    let told = |pos: u8, size: u8| {
        let eof = pos == size;
        format!("{{\"pos\":{pos},\"size\":{size},\"eof\":{eof}}}")
    };
    for (which, [_, one, other]) in (0..).zip(parts) {
        let json = data(&parsers, &parted(which, &parts)).expect("no match");
        let (end, last) = (told(3, 3), told(2, 3));
        let far =
            format!("\"far\":{{\"skipped\":{one},\"at\":{last},\"last\":{other},\"end\":{end}}}");
        assert!(json.contains(&far), "{json}\n{far}");
        let (one, other) = (one ^ 0x40, other ^ 0x40);
        let (end, last) = (told(2, 2), told(1, 2));
        let deeper = format!(
            "\"deeper\":{{\"skipped\":{one},\"at\":{last},\"last\":{other},\"end\":{end}}}"
        );
        assert!(json.contains(&deeper), "{json}\n{deeper}");
    }
}

#[test]
fn the_size_and_the_place_of_a_decoded_stream_are_asked_in_conditions() {
    // `z` is as many bytes as its count says, and reads one or two.
    let parsers = parsers(
        "
meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: z, type: sub, size: n, process: xor(1)}
  - {id: three, type: u1, if: z._io.size == 3}
  - {id: two, type: u1, if: z._io.pos == 2}
  - {id: whole, type: u1, if: z._io.eof}
types:
  sub:
    seq:
      - {id: q, type: u1}
      - {id: r, type: u1, if: q == 1}
",
    );
    for n in 0..5u8 {
        for q in [1, 7] {
            let z = xored(&[q, 9, 9, 9, 9][..usize::from(n)], 1);
            let file = [&[n][..], &z, &[31, 32, 33]].concat();
            let reads = 1 + u8::from(q == 1);
            let found = data(&parsers, &file);
            if reads > n {
                assert_eq!(found, None, "{n} {q}");
                continue;
            }
            let mut rest = vec![31, 32, 33].into_iter();
            let r = (q == 1).then(|| ",\"r\":9".to_string());
            let mut expected = format!("{{\"n\":{n},\"z\":{{\"q\":{q}{}}}", r.unwrap_or_default());
            for (name, there) in [
                ("three", n == 3),
                ("two", reads == 2),
                ("whole", reads == n),
            ] {
                if there {
                    let byte = rest.next().unwrap();
                    expected.push_str(&format!(",\"{name}\":{byte}"));
                }
            }
            assert_eq!(found, Some(expected + "}"), "{n} {q}");
        }
    }
}

#[test]
fn a_stream_is_handed_to_a_type_that_reads_in_it() {
    // The stream of the file, and that of decoded bytes, handed to one
    // type: from outside decoded bytes, and to one that is itself read in
    // decoded bytes, from one level to the next.
    let parsers = parsers(
        "
meta: {id: t}
seq:
  - {id: one, type: sub, size: 3, process: xor(1)}
  - {id: far, type: far(one._io)}
  - {id: near, type: far(_io)}
  - {id: two, type: 'mid(one._io, _io)', size: 2, process: xor(2)}
types:
  sub: {seq: [{id: q, type: u1}]}
  far:
    params: [{id: st, type: io}]
    instances:
      v: {io: st, pos: 2, type: u1}
      left: {value: st.size}
  mid:
    params: [{id: a, type: io}, {id: b, type: io}]
    seq:
      - {id: x, type: far(a)}
      - {id: y, type: low(b), size: 1, process: xor(3)}
      - {id: z, type: far(b)}
  low:
    params: [{id: st, type: io}]
    instances:
      own: {pos: 0, type: u1}
      out: {io: st, pos: 1, type: u1}
",
    );
    let file = [10, 11, 12, 13, 14];
    assert_eq!(
        data(&parsers, &file).unwrap(),
        concat!(
            r#"{"one":{"q":11},"far":{"v":13,"left":3},"near":{"v":12,"left":5},"#,
            r#""two":{"x":{"v":13,"left":3},"y":{"own":12,"out":11},"z":{"v":12,"left":5}}}"#
        )
    );
}

#[test]
fn bytes_of_two_streams_are_compared() {
    // Bytes of the file, decoded bytes, and bytes that a structure reads
    // in decoded bytes, each against each, in every order of two letters.
    let parsers = parsers(
        "
meta: {id: t}
seq:
  - {id: a, size: 2}
  - {id: b, size: 2, process: xor(1)}
  - {id: s, type: sub, size: 2, process: xor(2)}
  - {id: ab, size: 0, if: a == b}
  - {id: bs, size: 0, if: b < s.c}
  - {id: sa, size: 0, if: s.c >= a}
  - {id: first, size: 0, if: 'b[a[0] % 2] == s.c.last'}
types:
  sub:
    seq:
      - {id: c, size: 2}
      - {id: up, size: 0, if: c == _root.a}
",
    );
    let words: Vec<[u8; 2]> = (0..4).map(|at| [b'x' + at / 2, b'x' + at % 2]).collect();
    for a in &words {
        for b in &words {
            for c in &words {
                let file = [&a[..], &xored(b, 1), &xored(c, 2)].concat();
                let found = data(&parsers, &file).expect("no match");
                for (name, there) in [
                    ("up", c == a),
                    ("ab", a == b),
                    ("bs", b < c),
                    ("sa", c >= a),
                    ("first", b[usize::from(a[0] % 2)] == c[1]),
                ] {
                    let shown = found.contains(&format!("\"{name}\":\"\""));
                    assert_eq!(shown, there, "{name}: {a:?} {b:?} {c:?}: {found}");
                }
            }
        }
    }
}

#[test]
fn decoded_bytes_are_asked_what_any_bytes_are() {
    // Of the value once it is decoded: up to its terminator, or without
    // its padding, as it stands in the file.
    let parsers = parsers(
        "
meta: {id: t}
seq:
  - {id: z, size: 5, terminator: 0, process: xor(1)}
  - {id: size, size: 0, if: z.size == 3}
  - {id: last, size: 0, if: z.last == 0x63}
  - {id: least, size: 0, if: z.min == 0x61}
  - {id: most, size: 0, if: z.max == 0x65}
  - {id: second, size: 0, if: 'z[1] == 0x65'}
",
    );
    let shown = |file: &[u8]| {
        let found = data(&parsers, file).expect("no match");
        let names = ["size", "last", "least", "most", "second"];
        names.map(|name| found.contains(&format!("\"{name}\":\"\"")))
    };
    // `aec`, then what the terminator cuts.
    assert_eq!(shown(b"`db\0~"), [true; 5]);
    assert_eq!(shown(b"`dbb\0"), [false, true, true, true, true]);
    assert_eq!(shown(b"`bd\0`"), [true, false, true, true, false]);
    // No byte has no last one.
    assert_eq!(data(&parsers, b"\0dbb`"), None);
}

#[test]
fn an_element_that_is_always_there_is_asked_as_any_other() {
    // How many there are and the place are constants. One that is past
    // the end is not there, whatever the bytes are, and neither is one of
    // an array that was not read.
    let source = |index: u8, cond: &str| {
        format!(
            "
meta: {{id: t}}
seq:
  - {{id: flag, type: u1}}
  - {{id: parts, type: part, size: 1, process: xor(1), repeat: expr, repeat-expr: 2{cond}}}
  - {{id: v, size: 'parts[{index}].a'}}
types:
  part: {{seq: [{{id: a, type: u1}}]}}
"
        )
    };
    let parts = "\"parts\":[{\"a\":1},{\"a\":2}]";
    for (index, size) in [(0, 1), (1, 2)] {
        let v = "ee".repeat(size);
        let expected = format!("{{\"flag\":0,{parts},\"v\":\"{v}\"}}");
        let parsers = parsers(&source(index, ""));
        assert_eq!(data(&parsers, b"\0\0\x03\xee\xee\xee"), Some(expected));
    }
    assert_eq!(
        data(&parsers(&source(2, "")), b"\0\0\x03\xee\xee\xee"),
        None
    );
    let parsers = parsers(&source(1, ", if: flag == 1"));
    let expected = format!("{{\"flag\":1,{parts},\"v\":\"eeee\"}}");
    assert_eq!(data(&parsers, b"\x01\0\x03\xee\xee\xee"), Some(expected));
    assert_eq!(data(&parsers, b"\0\0\x03\xee\xee\xee"), None);
    // An array of a structure that was not read, or of an element that is
    // not there.
    let source = |named: &str| {
        format!(
            "
meta: {{id: t}}
seq:
  - {{id: flag, type: u1}}
  - {{id: holds, type: hold, repeat: expr, repeat-expr: 2}}
  - {{id: v, size: '{named}.parts[1].a'}}
types:
  hold: {{seq: [{{id: maybe, type: some, if: _root.flag == 1}}, {{id: some, type: some}}]}}
  some: {{seq: [{{id: parts, type: part, size: 1, process: xor(1), repeat: expr, repeat-expr: 2}}]}}
  part: {{seq: [{{id: a, type: u1}}]}}
"
        )
    };
    let read = |named: &str, flag: u8| {
        let file = [&[flag][..], &[2, 0, 2, 3, 2, 3, 2, 3], b"------"].concat();
        let found = data(&self::parsers(&source(named)), &file)?;
        let (_, v) = found.split_once(",\"v\":").unwrap();
        Some(v.len() / 2 - 1)
    };
    assert_eq!(read("holds[0].some", 0), Some(1));
    assert_eq!(read("holds[1].some", 0), Some(2));
    assert_eq!(read("holds[2].some", 0), None);
    assert_eq!(read("holds[1].maybe", 1), Some(2));
    assert_eq!(read("holds[1].maybe", 0), None);
    assert_eq!(read("holds[flag].maybe", 1), Some(2));
    assert_eq!(read("holds[flag + 1].some", 1), None);
}

#[test]
fn what_stops_across_streams_is_told_where_it_was_looked_for() {
    let parsers = parsers(
        "
meta: {id: t}
seq:
  - {id: at, type: u1}
  - {id: body, type: body, size: 4, process: xor(1)}
  - {id: n, size: far}
instances:
  far: {io: body._io, pos: at, type: u1}
types:
  body:
    seq:
      - {id: up, type: u1}
      - {id: m, size: out}
    instances:
      out: {io: _root._io, pos: up, type: u1}
",
    );
    let why = |input: &[u8]| {
        assert_eq!(data(&parsers, input), None);
        let why = parsers
            .each_ref()
            .map(|parser| parser.explain(input).unwrap());
        let [first, others @ ..] = why.map(|why| why.expect("a reason").to_string());
        assert!(others.iter().all(|other| *other == first));
        first
    };
    // `up` is 9, and the file has 7 bytes.
    let far = why(b"\x05\x08\x01\x01\x01--");
    assert!(
        far.ends_with("out is read at byte 9, past the end of the file at byte 7"),
        "{far}"
    );
    // `up` is 2, where the file says 1; `at` is 5, and `body` has 4 bytes.
    let far = why(b"\x05\x03\x01\x01\x01--");
    assert!(
        far.ends_with("far is read at byte 5, past the end of the decoded bytes at byte 4"),
        "{far}"
    );
}

#[test]
fn streams_that_read_one_another_end_where_they_come_back() {
    // The first byte of the file is read in decoded bytes, which are
    // decoded from it, and so on: what is read of the file is then the same
    // structure, whatever the bytes that name it were decoded from.
    let parsers = parsers(
        "
meta: {id: t}
seq:
  - {id: a, type: body, size: 1, process: xor(1)}
types:
  body:
    seq: [{id: b, type: u1}]
    instances:
      again: {io: _root._io, pos: 0, type: whole}
  whole:
    seq:
      - {id: a, type: body, size: 1, process: xor(1)}
",
    );
    let data = r#"{"a":{"b":121,"again":{"a":{"b":121,"again":{"path":"a/again"}}}}}"#;
    for parser in &parsers {
        assert_eq!(parser.parse(b"x"), Ok(Some((1, data.to_string()))));
    }
}

#[test]
fn the_lines_of_a_png_are_found_with_the_size_that_the_file_says() {
    // Three pixels by two, in three colours. The lines are in compressed
    // bytes: how long they are is in the header, which they read from
    // inside, and the last byte of each is read from the file.
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../trame-core/tests/data");
    let png = std::fs::read(data_dir.join("tiny.png")).unwrap();
    let parsers = parsers(
        "
meta: {id: t, endian: be}
seq:
  - {id: head, size: 33}
  - {id: len, type: u4}
  - {id: kind, size: 4}
  - {id: lines, type: lines, size: len, process: zlib}
  - {id: rest, size-eos: true}
instances:
  width: {pos: 16, type: u4}
  last: {io: lines._io, pos: 'lines._io.size - 3', size: 3}
types:
  lines:
    seq:
      - {id: line, type: line, repeat: expr, repeat-expr: height}
    instances:
      height: {io: _root._io, pos: 20, type: u4}
  line:
    seq:
      - {id: filter, type: u1}
      - {id: pixels, size: _root.width * 3}
",
    );
    let found = data(&parsers, &png).expect("no match");
    let fields = parsers[0].fields(&png).unwrap().unwrap();
    let [stream] = &fields.streams[..] else {
        panic!("{} streams", fields.streams.len());
    };
    let hex = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:02x}")).collect() };
    let pixels = &stream.bytes;
    assert_eq!(pixels.len(), 20);
    let lines = format!(
        "\"lines\":{{\"line\":[{{\"filter\":0,\"pixels\":\"{}\"}},{{\"filter\":0,\"pixels\":\"{}\"}}],\"height\":2}}",
        hex(&pixels[1..10]),
        hex(&pixels[11..20]),
    );
    assert!(found.contains(&lines), "{found}\n{lines}");
    let last = format!("\"width\":3,\"last\":\"{}\"}}", hex(&pixels[17..]));
    assert!(found.ends_with(&last), "{found}\n{last}");
}
