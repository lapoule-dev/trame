//! Bytes that several elements of a list hold, read as one stream by every
//! engine.

use trame_cli::{Engine, Making, Parser, given};
use trame_codec::sums::{Algorithm, Sum, sum};
use trame_testing::engines::{agreed, parsers, read};
use trame_testing::files::sample;
use trame_testing::lowering::{library, lowered, unread};
use trame_testing::tables::{bytes, table};

use super::layers::under;

/// What is read of these bytes, the same by every engine: the last member of
/// the data, or `none`, then what is left out of it.
#[track_caller]
fn last(parsers: &[Parser; 3], input: &[u8], before: &str) -> String {
    let [first, others @ ..] = parsers.each_ref().map(|parser| {
        let Some(data) = parser.data(input).unwrap() else {
            return "no match".to_string();
        };
        let last = data.json.split_once(before).map(|(_, last)| last);
        let last = last.and_then(|last| last.strip_suffix('}'));
        let last = last.map(|last| last.trim_start_matches(','));
        let last = last.filter(|last| !last.is_empty()).unwrap_or("none");
        let left = data.left_out.iter().map(|left| format!(" / {left}"));
        format!("{last}{}", left.collect::<String>())
    });
    for other in others {
        assert_eq!(other, first);
    }
    first
}

/// The parts that a file has, each with its kind: five of them, that hold
/// `ab`, `X`, nothing, `cde` and `YZ`.
const PARTS: &[u8] = b"\x05\x01\x02ab\x02\x01X\x01\0\x01\x03cde\x02\x02YZ";

/// Holds what is read in the bytes of the parts: each line of the table is
/// the keys of the instance that joins them, with what is said beside it
/// after a `;`, and what comes after the parts in the data. `more` are fields
/// and instances of a part.
#[track_caller]
fn joins(more: &str, lines: &str) {
    table(lines, |cells| {
        let [keys] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let (keys, beside) = keys.split_once(';').unwrap_or((keys, ""));
        let source = format!(
            "{{meta: {{id: t, endian: le, encoding: ASCII}}, \
             seq: [{{id: n, type: u1}}, {{id: parts, type: part, repeat: expr, repeat-expr: n}}], \
             instances: {{all: {{{keys}}}{beside}}}, \
             types: {{part: {{seq: [{{id: kind, type: u1}}, {{id: len, type: u1}}, {more}}}, \
             pair: {{seq: [{{id: a, type: u1}}, {{id: b, type: u1}}]}}}}}}"
        );
        let library = library(&source);
        let parsers = Engine::ALL.map(|engine| Parser::new(&library, engine).unwrap());
        if parsers.iter().any(|parser| !parser.unread().is_empty()) {
            return unread(&lowered(&source)).join(", ");
        }
        last(&parsers, PARTS, "}]")
    });
}

/// A part that holds its bytes whatever its kind is.
const ALWAYS: &str = "{id: data, size: len}]";

#[test]
fn the_bytes_of_the_elements_are_read_end_to_end_and_in_order() {
    joins(
        ALWAYS,
        r#"
        # All of them, or those of the parts that hold.
        -join: {of: parts, each: _.data}, type: str => "all":"abXcdeYZ"
        -join: {of: parts, each: _.data, if: _.kind == 1}, type: str => "all":"abcde"
        -join: {of: parts, each: _.data, if: _.kind == 2}, type: str => "all":"XYZ"
        -join: {of: parts, each: _.data, if: _.len > 1 and _.kind == 2}, type: str => "all":"YZ"
        # None has one byte or more: there are none to read.
        -join: {of: parts, each: _.data, if: _.kind == 9} => "all":""
        -join: {of: parts, each: _.data, if: _.len == 0} => "all":""
        -join: {of: _root.parts, each: _.data}, type: str => "all":"abXcdeYZ"
        # A constant that is written in any way.
        -join: {of: parts, each: _.data, if: '_.kind == [[1], [2]][1][0]'}, type: str => "all":"XYZ"
        "#,
    );
    // Which parts hold some is said by a value that is given from outside.
    let source = "{meta: {id: t}, params: [{id: k, type: u1}], seq: [{id: parts, size: 1, repeat: eos}], \
        instances: {all: {-join: {of: parts, each: _, if: '_[0] != k'}}}}";
    for engine in Engine::ALL {
        let params = [("k".to_string(), "0x62".into())];
        let parser = Parser::with_params(&library(source), &params, engine).unwrap();
        let data = parser.data(b"abc").unwrap().unwrap();
        assert_eq!(data.json, r#"{"parts":["61","62","63"],"all":"6163"}"#);
    }
    // The elements are the bytes, and nothing stands between them.
    assert_eq!(
        read(
            "{meta: {id: t}, seq: [{id: raw, size: 2, repeat: eos}], instances: {all: {-join: raw, type: rest}}, \
             types: {rest: {seq: [{id: a, size: 1}, {id: b, size: 3}, {id: c, size-eos: true}]}}}",
            b"abcdef"
        ),
        r#"{"raw":["6162","6364","6566"],"all":{"a":"61","b":"626364","c":"6566"}}"#
    );
}

/// The position is one among them, and what is read there has a stream of
/// its own, as long as is said.
#[test]
fn anything_is_read_in_them() {
    joins(
        ALWAYS,
        r#"
        -join: {of: parts, each: _.data}, pos: 1, size: 3, type: str => "all":"bXc"
        -join: {of: parts, each: _.data}, pos: 8 => "all":""
        -join: {of: parts, each: _.data}, pos: 1, type: u2 => "all":22626
        -join: {of: parts, each: _.data}, pos: n - 3, type: u2be => "all":22627
        -join: {of: parts, each: _.data}, terminator: 0x63, type: str => "all":"abX"
        -join: {of: parts, each: _.data}, size: 2, type: u1, repeat: eos => "all":[97,88,100,89]
        -join: {of: parts, each: _.data}, size: 3, type: pair, repeat: expr, repeat-expr: 2 => "all":[{"a":97,"b":98},{"a":99,"b":100}]
        -join: {of: parts, each: _.data}, type: {switch-on: n, cases: {5: pair, _: part}} => "all":{"a":97,"b":98}
        -join: {of: parts, each: _.data}, size: 4, process: xor(1), type: str => "all":"`cYb"
        -join: {of: parts, each: _.data}, if: n == 5, size: 2, type: str => "all":"ab"
        -join: {of: parts, each: _.data}, if: n == 6, size: 2, type: str => none
        # What another works out of it, or reads as it does.
        -join: {of: parts, each: _.data}, type: u1; , more: {value: all + 1} => "all":97,"more":98
        -join: {of: parts, each: _.data}, type: u1; , more: {-join: {of: parts, each: _.data, if: _.kind == 2}, type: u1} => "all":97,"more":88
        # A byte that they do not have.
        -join: {of: parts, each: _.data}, pos: 9, size: 1 => none / all (t/all): its position is not in its stream
        -join: {of: parts, each: _.data}, pos: -1 => none / all (t/all): its position is not in its stream
        -join: {of: parts, each: _.data}, pos: 7, size: 2 => none / all (t/all): the bytes at its position do not match
        -join: {of: parts, each: _.data}, contents: abX, size: 3 => "all":"616258"
        -join: {of: parts, each: _.data}, contents: abc, size: 3 => none / all (t/all): the bytes at its position do not match
        "#,
    );
    // Its stream is what it takes, and its parent what has the list.
    let source = "{meta: {id: t}, seq: [{id: n, type: u1}, {id: raw, size: 2, repeat: eos}], \
        instances: {all: {-join: raw, pos: 1, type: rest}}, \
        types: {rest: {seq: [{id: a, size: 2}, {id: b, size: 0, if: _io.pos == 2 and _io.size == _root.n}], \
         instances: {up: {value: _parent.n}, c: {pos: 1, size: 2}, left: {value: _io.size - _io.pos}}}}}";
    let [with, without] = [5, 6].map(|n| read(source, &[&[n], &b"abcdef"[..]].concat()));
    assert!(
        with.ends_with(r#""all":{"a":"6263","b":"","up":5,"c":"6364","left":3}}"#),
        "{with}"
    );
    assert!(
        without.ends_with(r#""all":{"a":"6263","up":6,"c":"6364","left":3}}"#),
        "{without}"
    );
}

/// What an element holds is what the description makes of it: bytes that
/// are read elsewhere, that are decoded, or that are made.
#[test]
fn what_an_element_holds_is_any_bytes_that_it_has() {
    let part = |more: &str| format!("{{id: data, size: len}}], instances: {{{more}}}");
    joins(
        &part(
            "two: {value: data}, at: {pos: kind, size: 1}, made: {value: 'data.to_s(\"ASCII\").reverse.to_b(\"ASCII\")'}",
        ),
        r#"
        -join: {of: parts, each: _.two}, type: str => "all":"abXcdeYZ"
        -join: {of: parts, each: _.at} => "all":"0102010102"
        -join: {of: parts, each: _.made}, type: str => "all":"baXedcZY"
        "#,
    );
    joins(
        "{id: data, size: len, process: xor(1)}]",
        r#"-join: {of: parts, each: _.data}, type: str => "all":"`cYbedX[""#,
    );
    joins(
        "{id: data, type: {switch-on: kind, cases: {1: one, 2: other}}, size: len}], \
         types: {one: {seq: [{id: a, size-eos: true}]}, other: {seq: [{id: b, size: 1}]}}",
        r#"-join: {of: parts, each: '_.data.as<part::one>.a', if: _.kind == 1}, type: str => "all":"abcde""#,
    );
}

/// One is asked for what it does not have: what reads the bytes is left out
/// of the data, and the parts are read all the same.
#[test]
fn an_element_without_these_bytes_is_for_the_condition_to_leave_out() {
    joins(
        "{id: data, size: len, if: kind == 1}, {id: other, size: len, if: kind != 1}], \
         instances: {big: {value: len, if: kind == 1}, held: {value: data, if: kind == 1}}",
        r#"
        -join: {of: parts, each: _.data, if: _.kind == 1}, type: str => "all":"abcde"
        -join: {of: parts, each: _.held, if: _.kind == 1}, type: str => "all":"abcde"
        -join: {of: parts, each: _.data} => none / all (t/all): its position cannot be worked out
        -join: {of: parts, each: _.held} => none / all (t/all): its position cannot be worked out
        # A value that is not there is equal to none, and is no truth.
        -join: {of: parts, each: _.data, if: _.big == 2}, type: str => "all":"ab"
        -join: {of: parts, each: _.data, if: _.big > 1} => none / all (t/all): its position cannot be worked out
        -join: {of: parts, each: _.data, if: 6 / _.len == 3} => none / all (t/all): its position cannot be worked out
        "#,
    );
    // A condition that cannot be worked out itself leaves no element out.
    let source = "{meta: {id: t}, seq: [{id: parts, type: part, repeat: expr, repeat-expr: 1}], \
        instances: {all: {-join: {of: parts, each: _.data, if: _.far == 1}}}, \
        types: {part: {seq: [{id: data, size: 2}], instances: {far: {pos: 9, type: u1}}}}}";
    assert_eq!(
        last(&parsers(source), b"ab", "}]"),
        "none / parts/0/far (t::part/far): its position is not in its stream \
         / all (t/all): its position cannot be worked out"
    );
    // The list itself is not there, or has no element.
    let source = "{meta: {id: t, encoding: ASCII}, seq: [{id: rows, type: row, repeat: eos}], types: {\
        row: {seq: [{id: n, type: u1}, {id: parts, type: part, if: n != 3, repeat: expr, repeat-expr: n}], \
         instances: {all: {-join: {of: parts, each: _.data}, type: str}}}, \
        part: {seq: [{id: len, type: u1}, {id: data, size: len}]}}}";
    let told = last(
        &parsers(source),
        b"\x02\x01a\x01b\0\x03\x01\x02cd",
        "\"rows\":",
    );
    assert_eq!(
        told,
        r#"[{"n":2,"parts":[{"len":1,"data":"61"},{"len":1,"data":"62"}],"all":"ab"},"#.to_string()
            + r#"{"n":0,"parts":[],"all":""},{"n":3},"#
            + r#"{"n":1,"parts":[{"len":2,"data":"6364"}],"all":"cd"}]"#
            + " / rows/2/all (t::row/all): its position cannot be worked out"
    );
}

/// The field that comes next may take its size from what they say.
#[test]
fn they_are_read_as_soon_as_a_field_asks() {
    let source = "{meta: {id: t}, seq: [\
         {id: parts, size: 1, repeat: expr, repeat-expr: 3}, {id: rest, size: head.len}, {id: z, type: u1}], \
        instances: {head: {-join: parts, type: head}}, \
        types: {head: {seq: [{id: tag, size: 2}, {id: len, type: u1}]}}}";
    assert_eq!(
        read(source, &[7, 8, 2, 5, 6, 9]),
        r#"{"parts":["07","08","02"],"rest":"0506","z":9,"head":{"tag":"0708","len":2}}"#
    );
    assert_eq!(read(source, &[7, 8, 2, 5, 6]), "no match");
    // A structure that stands before the parts asks for what follows them.
    let source = "{meta: {id: t}, seq: [{id: a, type: asks}, {id: parts, size: 2, repeat: eos}], \
        instances: {all: {-join: parts}, at: {value: 'all[0] - 48'}}, \
        types: {asks: {seq: [{id: x, type: u1}], instances: {there: {pos: _parent.at, size: 1}}}}}";
    assert_eq!(
        read(source, b"a1234"),
        r#"{"a":{"x":97,"there":"31"},"parts":["3132","3334"],"all":"31323334","at":1}"#
    );
}

/// A stream that is itself in pieces, in the pieces of another.
#[test]
fn what_is_read_in_them_joins_others() {
    let source = "{meta: {id: t}, seq: [{id: parts, type: part, repeat: eos}], \
        instances: {all: {-join: {of: parts, each: _.data}, type: inner}}, types: {\
        part: {seq: [{id: len, type: u1}, {id: data, size: len}]}, \
        inner: {seq: [{id: parts, type: part, repeat: eos}], instances: {all: {-join: {of: parts, each: _.data}}}}}}";
    let cut = |bytes: &[u8], by: usize| {
        let each = bytes
            .chunks(by)
            .map(|part| [&[part.len() as u8], part].concat());
        each.collect::<Vec<_>>().concat()
    };
    let content = b"the bytes of a file, in pieces";
    let file = cut(&cut(content, 4), 7);
    let data = read(source, &file);
    let hex: String = content.iter().map(|byte| format!("{byte:02x}")).collect();
    assert!(data.ends_with(&format!(r#""all":"{hex}"}}}}"#)), "{data}");
}

#[test]
fn what_a_plan_cannot_join_is_not_read_and_says_why() {
    joins(
        "{id: data, size: len}], instances: {next: {size: 0}, at: {value: _io.pos}}",
        "
        -join: {of: parts, each: 'parts[0].data'} => t/all <- t/all: enrich/join by more than the element
        -join: {of: parts, each: _.data, if: _.len == n} => t/all <- t/all: enrich/join by more than the element
        -join: {of: parts, each: _.data, if: _.at > 2} => t/all <- t/all: enrich/join by where a stream stands
        ",
    );
    let why = |source: &str| unread(&lowered(source));
    let of_another = "enrich/join of what is no array of the same type";
    // An array of another structure, inside this one or around it.
    let source = "{meta: {id: t}, seq: [{id: body, type: body}], \
        instances: {all: {-join: body.parts}}, types: {body: {seq: [{id: parts, size: 1, repeat: eos}]}}}";
    assert_eq!(why(source), [format!("t/all <- t/all: {of_another}")]);
    let source = "{meta: {id: t}, seq: [{id: parts, size: 1, repeat: expr, repeat-expr: 2}, {id: body, type: body}], \
        types: {body: {seq: [{id: own, size: 1, repeat: eos}], instances: {all: {-join: _parent.parts}}}}}";
    assert_eq!(
        why(source),
        [format!("t::body/all <- t::body/all: {of_another}")]
    );
    // An instance with no position stands where the first who asks for it
    // finds the stream: `k` is read before `j`.
    let source = "{meta: {id: t}, seq: [{id: a, type: u1}], instances: {\
        all: {-join: k}, j: {type: u1}, k: {size: 1, repeat: expr, repeat-expr: 2}}}";
    let said = "instance/with no position, one of several and asked for by an expression";
    assert_eq!(
        why(source),
        ["all <- t/k", "j <- t/j", "k <- t/k"].map(|at| format!("t/{at}: {said}"))
    );
}

const PNG: &str = "{meta: {id: png, endian: be}, seq: [\
     {id: magic, contents: [0x89, PNG, 13, 10, 26, 10]}, \
     {id: header, type: chunk}, \
     {id: chunks, type: chunk, repeat: until, repeat-until: '_.type == \"IEND\"'}], \
    instances: {image: {\
     -join: {of: chunks, each: _.body, if: '_.type == \"IDAT\"'}, -layers: [zlib], type: image}}, \
    types: {\
     chunk: {seq: [{id: len, type: u4}, {id: type, size: 4, type: str, encoding: ASCII}, \
      {id: body, size: len}, {id: crc, type: u4, -relation: {checksum: crc32, first: type, last: body}}]}, \
     image: {seq: [{id: lines, type: line, repeat: eos}]}, \
     line: {seq: [{id: filter, type: u1}, {id: samples, size: '3 * _root.header.body[3]'}]}}}";

/// A PNG whose compressed data are cut over several chunks, each with its
/// checksum: they are one stream of zlib once put end to end.
#[test]
fn the_compressed_data_of_a_png_are_read_over_its_chunks() {
    let whole = sample("tiny.png");
    let at = |tag: &[u8]| whole.windows(4).position(|four| four == tag).unwrap() - 4;
    let (start, end) = (at(b"IDAT"), at(b"IEND"));
    let data = &whole[start + 8..end - 4];
    let chunk = |tag: &[u8], body: &[u8]| {
        let said = [tag, body].concat();
        let len = (body.len() as u32).to_be_bytes();
        let Sum::Number(crc) = sum(Algorithm::Crc32, &said) else {
            unreachable!("it is a number");
        };
        [&len[..], &said, &(crc as u32).to_be_bytes()].concat()
    };
    let lines = r#""image":{"lines":[{"filter":0,"samples":"000102030405060708"},{"filter":0,"samples":"090a0b0c0d0e0f1011"}]}}"#;
    let parsers = parsers(PNG);
    for by in [1, 3, 10, data.len()] {
        let mut file = whole[..start].to_vec();
        for part in data.chunks(by) {
            file.extend(chunk(b"IDAT", part));
        }
        // Nothing of it, and what is no part of it.
        file.extend(chunk(b"IDAT", b""));
        file.extend(chunk(b"tEXt", b"by"));
        file.extend(&whole[end..]);
        let read = agreed(&parsers, &file).unwrap();
        assert!(read.ends_with(lines), "{by}: {read}");
        let [parser, ..] = &parsers;
        let fields = parser.fields(&file).unwrap().unwrap();
        assert_eq!(parser.unheld(&file, &fields).unwrap(), [], "{by}");
    }
}

/// The run has room for so many bytes that it makes or decodes: joined again
/// and again, they are more.
#[test]
fn bytes_that_are_joined_too_many_times_are_told() {
    let source = "{meta: {id: t}, seq: [{id: raw, size: 0x8000, repeat: eos}], \
        instances: {all: {-join: raw, type: again}}, \
        types: {again: {seq: [{id: raw, size: 0x8000, repeat: eos}], \
         instances: {all: {-join: raw, type: again}}}}}";
    let input = vec![0; 1 << 20];
    let whys = parsers(source).map(|parser| {
        let data = parser.data(&input).unwrap().unwrap();
        let left = data.left_out.iter().map(ToString::to_string);
        left.collect::<Vec<_>>()
    });
    let [first, others @ ..] = &whys;
    assert!(others.iter().all(|other| other == first));
    let [one] = &first[..] else {
        panic!("{first:?}");
    };
    assert!(one.ends_with("reading it decodes too many bytes"), "{one}");
}

/// Bytes under layers in each element are those that they decode to.
#[test]
fn elements_under_layers_hold_what_they_decode_to() {
    let source = "{meta: {id: t, encoding: ASCII}, seq: [{id: parts, type: part, repeat: eos}], \
        instances: {all: {-join: {of: parts, each: _.data}, type: str}}, types: {part: {seq: [\
         {id: codec, type: u1}, {id: len, type: u1}, \
         {id: data, size: len, -layers: [{switch-on: codec, cases: {0: none, 1: snappy, 2: gzip}}]}]}}}";
    let part = |codec: u8, layers: &str, content: &[u8]| {
        let packed = under(layers, content);
        [&[codec, packed.len() as u8], &packed[..]].concat()
    };
    let file = [
        part(0, "", b"one "),
        part(1, "snappy", b"two "),
        part(2, "gzip", b"three"),
    ];
    let data = read(source, &file.concat());
    assert!(data.ends_with(r#""all":"one two three"}"#), "{data}");
    assert_eq!(read(source, &bytes("00 05 61")), "no match");
}

/// The bytes that it joins are those of other fields, wherever these stand:
/// none of the file is its own, and a file is made with it or without it.
#[test]
fn an_instance_that_joins_is_made_by_its_elements() {
    let source = "{meta: {id: t}, instances: {\
         parts: {pos: 4, type: part, repeat: expr, repeat-expr: 2}, \
         all: {-join: {of: parts, each: _.data}}}, \
        types: {part: {seq: [{id: len, type: u1}, {id: data, size: len}]}}}";
    let input = b"\0\0\0\0\x02ab\x01c";
    for parser in parsers(source) {
        // What is beside the values is what stands before the parts.
        let fields = parser.fields(input).unwrap().unwrap();
        let rest = parser.rest(input, &fields).unwrap();
        assert_eq!((rest.encoded.len(), rest.other), (0, None));
        let data = parser.data(input).unwrap().unwrap().json;
        let values = given::values(&data).unwrap().values;
        assert_eq!(parser.make(&values).unwrap().bytes, input);
        // Not given, it follows from the parts.
        let (parts, _) = data.split_once(r#","all""#).unwrap();
        let values = given::values(&format!("{parts}}}")).unwrap().values;
        assert_eq!(parser.make(&values).unwrap().bytes, input);
        // Given as they do not make it, it is no file.
        let other = data.replace(r#""all":"616263""#, r#""all":"616264""#);
        let values = given::values(&other).unwrap().values;
        let why = parser.make(&values).map(|made| made.bytes);
        assert_eq!(
            why.unwrap_err().to_string(),
            "all: 616264 is given, and 616263 follows from the rest"
        );
        // Unless it is asked to be worked out again, and is told then.
        let how = Making {
            adjust: true,
            ..Making::default()
        };
        let made = parser.make_with(&values, &how).unwrap();
        assert_eq!(made.bytes, input);
        let others = made.others.iter();
        let others: Vec<_> = others.map(|one| (&*one.path, &*one.is)).collect();
        assert_eq!(others, [("all", "616263")]);
    }
}

/// Its position is one among what it joins, and is held against no place of
/// the file. One that is said past the end of the file still is.
#[test]
fn the_position_of_an_instance_that_joins_is_told_of_no_place_of_the_file() {
    let source = "{meta: {id: t}, seq: [{id: at, type: u1}, {id: x, type: u1}, {id: raw, size: 1, repeat: eos}], \
        instances: {all: {-join: raw, pos: 1, -layers: [hex]}, far: {pos: at, size: 0}}}";
    for parser in parsers(source) {
        let written = parser.write(b"\x09\x01xab", &[("x", "5")]).unwrap();
        assert_eq!(written.bytes, b"\x09\x05xab");
        let not_so = written.not_so.iter().map(ToString::to_string);
        assert_eq!(
            not_so.collect::<Vec<_>>(),
            ["far: its position is said to be 9, and is 5"]
        );
    }
}
