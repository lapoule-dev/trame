//! The layers of a field, read by every engine: what each decodes, and what
//! is read in what comes out of the last.

use trame_cli::Engine;
use trame_codec::{Settings, encode};
use trame_ksy::layers::CODECS;
use trame_testing::engines::{parser, read};
use trame_testing::tables::{bytes, table};

/// These bytes under layers, by the names that a description gives them, the
/// outer one first.
pub fn under(layers: &str, content: &[u8]) -> Vec<u8> {
    let mut all = content.to_vec();
    for name in layers.split_whitespace().rev() {
        let codec = CODECS.iter().find(|(known, _)| *known == name);
        let codec = codec.and_then(|(_, codec)| codec.of_bytes());
        let (codec, content) = (codec.expect(name), all.clone());
        encode(codec, &content, &Settings::default(), &mut all).unwrap();
    }
    all
}

/// A field `a` between a byte that says how many it takes and one more. The
/// keys of the field, its layers, what is under them, and what is read.
#[track_caller]
fn holds(lines: &str) {
    table(lines, |cells| {
        let [keys, layers, content] = cells else {
            panic!("so many cells: {cells:?}");
        };
        let (keys, types) = keys.split_once(';').unwrap_or((keys, ""));
        let list = layers.split_whitespace().collect::<Vec<_>>().join(", ");
        let source = format!(
            "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: n, type: u1}}, \
             {{id: a, size: n, -layers: [{list}] {keys}}}, {{id: z, type: u1}}] {types}}}"
        );
        let packed = under(layers, &bytes(content));
        let input = [&[packed.len() as u8], &packed[..], &[7]].concat();
        let data = read(&source, &input);
        let around = |data: &str| {
            let inside = data.strip_prefix(&format!(r#"{{"n":{},"#, packed.len()));
            let inside = inside.and_then(|data| data.strip_suffix(r#""z":7}"#));
            inside.map(|inside| inside.trim_end_matches(',').to_string())
        };
        around(&data).unwrap_or(data)
    });
}

#[test]
fn every_codec_of_bytes_is_a_layer() {
    let text = "77 61 72 70 20 77 61 72 70 20 77 61 72 70";
    let each = CODECS.map(|(name, _)| {
        format!(
            "=> {name} => {text} => \"a\":\"{}\"\n",
            text.replace(' ', "")
        )
    });
    holds(&each.concat());
    // No byte is what each writes of nothing.
    let each = CODECS.map(|(name, _)| format!("=> {name} => => \"a\":\"\"\n"));
    holds(&each.concat());
}

/// The outer one is the first of the list: base64 is text, and gzip is not.
#[test]
fn a_layer_is_over_the_next() {
    holds(
        r#"
        => base64 gzip => 77 61 72 70 => "a":"77617270"
        => gzip base64 => 77 61 72 70 => "a":"77617270"
        => hex base64url lz4-block snappy zstd => 01 02 => "a":"0102"
        "#,
    );
    let wrong_way = "{meta: {id: t}, seq: [{id: a, size-eos: true, -layers: [gzip, base64]}]}";
    assert_eq!(read(wrong_way, &under("base64 gzip", b"warp")), "no match");
}

#[test]
fn anything_is_read_in_what_comes_out() {
    holds(
        r#"
        , type: str => gzip => 77 00 61 => "a":"w\u0000a"
        # The zero that ends the string is one of what comes out.
        , type: strz => base64 zlib => 77 61 00 72 => "a":"wa"
        => base64 zlib => 77 61 => "a":"wa"
        , type: str, encoding: UTF-16LE => hex => 77 00 61 00 => "a":"wa"
        , type: strz, encoding: UTF-16LE => hex => 77 00 61 00 00 00 72 => "a":"wa"
        # A number and a structure need not fill it.
        , type: u2 => gzip => 01 02 03 => "a":513
        => gzip => 01 => no match
        , type: f4 => deflate => 00 00 c0 3f => "a":1.5
        , type: p; , types: {p: {seq: [{id: x, type: u1}, {id: y, type: u2be}]}} => base64 gzip => 01 02 03 04 => "a":{"x":1,"y":515}
        => base64 gzip => 01 02 => no match
        , contents: [1, 2] => zlib => 01 02 => "a":"0102"
        # They are all that comes out.
        => zlib => 01 02 03 => no match
        => zlib => 01 03 => no match
        "#,
    );
}

/// Whatever the case is, and where there is none: a number and a string too,
/// which a `process` leaves as they stand.
#[test]
fn every_case_of_a_choice_is_under_the_layers() {
    let choice = |on: u8| {
        format!(
            "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: k, type: u1}}, \
             {{id: a, size: 'k + 0 * {on}', -layers: [hex], type: {{switch-on: _root.k, cases: {{2: u1, 4: str, 6: p}}}}}}], \
             types: {{p: {{seq: [{{id: x, type: u1}}]}}}}}}"
        )
    };
    let holds = |content: &[u8], expected: &str| {
        let packed = under("hex", content);
        let input = [&[packed.len() as u8], &packed[..], b"and more"].concat();
        let expected = format!(r#"{{"k":{},"a":{expected}}}"#, packed.len());
        assert_eq!(read(&choice(0), &input), expected);
    };
    holds(&[9], "9");
    holds(b"wa", r#""wa""#);
    holds(&[1, 2, 3], r#"{"x":1}"#);
    holds(&[1, 2, 3, 4], r#""01020304""#);
}

#[test]
fn the_size_the_terminator_and_the_padding_are_of_the_bytes_in_the_file() {
    let said = |keys: &str| {
        format!(
            "{{meta: {{id: t, encoding: ASCII}}, seq: [{{id: a, -layers: [base64], {keys}}}, {{id: z, size-eos: true}}]}}"
        )
    };
    for (keys, input, expected) in [
        (
            "terminator: 0x2e",
            "d2FycA==.7",
            r#"{"a":"77617270","z":"37"}"#,
        ),
        (
            "terminator: 0x2e, type: str",
            "d2FycA==.7",
            r#"{"a":"warp","z":"37"}"#,
        ),
        (
            "terminator: 0x2e, consume: false",
            "d2FycA==.7",
            r#"{"a":"77617270","z":"2e37"}"#,
        ),
        // One that is written ends the bytes of the file, and a `strz` ends at
        // a zero of what comes out.
        (
            "terminator: 0x2e, type: strz",
            "d2EAcnA=.7",
            r#"{"a":"wa","z":"37"}"#,
        ),
        (
            "terminator: 0x2e, type: u1",
            "d2E=.7",
            r#"{"a":119,"z":"37"}"#,
        ),
        (
            "size: 10, pad-right: 0x2e",
            "d2FycA==..7",
            r#"{"a":"77617270","z":"37"}"#,
        ),
        (
            "size: 10, terminator: 0x2e",
            "d2FycA==.!7",
            r#"{"a":"77617270","z":"37"}"#,
        ),
        ("size: 10", "d2FycA==..7", "no match"),
    ] {
        assert_eq!(read(&said(keys), input.as_bytes()), expected, "{keys}");
    }
}

/// Each element is a file of its own, with a size of its own.
#[test]
fn each_element_is_decoded() {
    let source = "{meta: {id: t}, seq: [{id: all, type: one, repeat: eos}], \
        types: {one: {seq: [{id: n, type: u1}, {id: a, size: n, -layers: [gzip], type: u1}]}}}";
    let one = |byte: u8| {
        let packed = under("gzip", &[byte]);
        [&[packed.len() as u8], &packed[..]].concat()
    };
    let len = one(0).len() - 1;
    let input = [one(5), one(6)].concat();
    let expected = format!(r#"{{"all":[{{"n":{len},"a":5}},{{"n":{len},"a":6}}]}}"#);
    assert_eq!(read(source, &input), expected);
    let source = format!(
        "{{meta: {{id: t}}, seq: [{{id: a, size: {len}, -layers: [gzip], repeat: expr, repeat-expr: 2}}]}}"
    );
    let input = [&one(5)[1..], &one(6)[1..]].concat();
    assert_eq!(read(&source, &input), r#"{"a":["05","06"]}"#);
}

/// A `process` is undone before the layers.
#[test]
fn a_process_is_over_the_layers() {
    let source = "{meta: {id: t, encoding: ASCII}, seq: [{id: a, size-eos: true, process: xor(0x55), -layers: [base64], type: str}]}";
    let packed: Vec<u8> = under("base64", b"warp")
        .iter()
        .map(|byte| byte ^ 0x55)
        .collect();
    assert_eq!(read(source, &packed), r#"{"a":"warp"}"#);
}

/// What is read there is compared, asked how long it is, and says a size, as
/// if it stood in the file.
#[test]
fn what_comes_out_is_used_by_what_follows() {
    let source = "{meta: {id: t, encoding: ASCII}, seq: [\
        {id: a, size: 4, -layers: [hex], type: str}, \
        {id: b, size: a.length, if: a == \"wa\"}, \
        {id: c, size: 2, -layers: [hex], type: u1, valid: {max: 9}}, \
        {id: d, size: c}, \
        {id: e, size: 4, -layers: [hex], valid: {eq: '[1, 2]'}}], \
        instances: {same: {value: a == \"wa\"}, first: {value: 'e[0]'}}}";
    let read = |input: &[u8]| read(source, input);
    assert_eq!(
        read(b"7761..03---0102"),
        r#"{"a":"wa","b":"2e2e","c":3,"d":"2d2d2d","e":"0102","same":true,"first":1}"#
    );
    assert_eq!(
        read(b"776203---0102"),
        r#"{"a":"wb","c":3,"d":"2d2d2d","e":"0102","same":false,"first":1}"#
    );
    assert_eq!(read(b"77620a----------0102"), "no match");
    assert_eq!(read(b"776203---0103"), "no match");
}

/// Members and frames that follow one another are all read. Anything else
/// after the end of a stream is no match, and nothing is passed over.
#[test]
fn a_layer_covers_all_the_bytes() {
    let of = |layer: &str, input: &[u8]| {
        let source = format!(
            "{{meta: {{id: t, encoding: ASCII}}, seq: [{{id: a, size-eos: true, -layers: [{layer}], type: str}}]}}"
        );
        read(&source, input)
    };
    for layer in ["gzip", "lz4", "zstd", "zlib", "deflate"] {
        let two = [under(layer, b"warp"), under(layer, b"weft")].concat();
        let expected = match layer {
            "zlib" | "deflate" => "no match",
            _ => r#"{"a":"warpweft"}"#,
        };
        assert_eq!(of(layer, &two), expected, "{layer}");
        let more = [&under(layer, b"warp")[..], b"?"].concat();
        assert_eq!(of(layer, &more), "no match", "{layer}");
    }
}

/// The reason is told, and where the bytes stand.
#[test]
fn a_layer_that_does_not_decode_says_why_and_where() {
    let source = "{meta: {id: t}, seq: [{id: h, size: 2}, {id: a, size-eos: true, -layers: [base64, gzip]}]}";
    let why = |content: &[u8]| {
        let parser = parser(source, Engine::ALL[0]);
        parser.explain(content).unwrap().unwrap().to_string()
    };
    let wrong = "at byte 2, after h: what follows cannot be decoded: a byte that is not a digit, \
        at byte 4 of it";
    assert_eq!(why(b"..d2Fy!A=="), wrong);
    let wrong = "at byte 0 of what the bytes 2 to 10 decode to, after h: what follows cannot be \
        decoded: not a header of this codec, at byte 0 of it";
    assert_eq!(why(b"..d2FycA=="), wrong);
    // What follows a member of gzip is another one, or it is no gzip.
    let more = [&under("gzip", b"warp")[..], b"??"].concat();
    let wrong = "at byte 0 of what the bytes 2 to 38 decode to, after h: what follows cannot be \
        decoded: not a header of this codec, at byte 24 of it";
    assert_eq!(why(&[&b".."[..], &under("base64", &more)].concat()), wrong);
    let of = |layer: &str, input: &[u8]| {
        let source =
            format!("{{meta: {{id: t}}, seq: [{{id: a, size-eos: true, -layers: [{layer}]}}]}}");
        let why = parser(&source, Engine::ALL[0]).explain(input).unwrap();
        why.unwrap().to_string()
    };
    let more = [&under("zlib", b"warp")[..], b"??"].concat();
    let wrong = "at byte 0: what follows cannot be decoded: bytes after the end of the stream, \
        at byte 12 of it";
    assert_eq!(of("zlib", &more), wrong);
}

/// A little that decodes to a lot ends the run, and no more is made of it
/// than the run may hold.
#[test]
fn what_layers_decode_to_is_bounded() {
    let bomb = under("gzip gzip", &vec![0; 1 << 23]);
    assert!(bomb.len() < 1 << 8, "{}", bomb.len());
    let source = "{meta: {id: t}, seq: [{id: a, size-eos: true, -layers: [gzip, gzip]}]}";
    assert_eq!(read(source, &bomb), "more than 4196064 bytes decoded");
}

/// Where the stream stands after a field with layers is after the bytes that
/// it has in the file, their terminator included when it is consumed, and
/// not after what they decode to. A computed instance prints it.
#[test]
fn the_stream_stands_after_the_bytes_of_the_file() {
    let stands = |layers: &str, keys: &str, input: &[u8]| {
        let source = format!(
            "{{meta: {{id: t, encoding: ASCII, endian: le}}, seq: [{{id: h, size: 2}}, \
             {{id: a, -layers: [{layers}], {keys}}}], \
             types: {{p: {{seq: [{{id: x, type: u1}}], instances: {{at: {{value: _io.pos}}}}}}, \
             q: {{seq: [{{id: x, type: u1}}, {{id: y, type: u1, if: at == 1}}], \
             instances: {{at: {{value: _io.pos}}, of: {{value: _io.size}}}}}}}}, \
             instances: {{at: {{value: _io.pos}}, of: {{value: _io.size}}}}}}"
        );
        let data = read(&source, &[b"..", input, b"more"].concat());
        let from = data.find(r#""a":"#).unwrap_or(0);
        data[from..].trim_end_matches('}').to_string()
    };
    let base64 = under("base64", b"warp");
    let both = under("base64 gzip", b"warp");
    let (all, end) = (both.len() + 6, both.len() + 2);
    for (layers, keys, input, expected) in [
        (
            "base64",
            "size: 8",
            &base64[..],
            r#""a":"77617270","at":10,"of":14"#.to_string(),
        ),
        (
            "base64",
            "size: 8, type: str",
            &base64,
            r#""a":"warp","at":10,"of":14"#.into(),
        ),
        (
            "base64",
            "size: 8, type: u2",
            &base64,
            r#""a":24951,"at":10,"of":14"#.into(),
        ),
        (
            "base64",
            "size: 8, type: p",
            &base64,
            r#""a":{"x":119,"at":1},"at":10,"of":14"#.into(),
        ),
        (
            "base64, gzip",
            &format!("size: {}", both.len()),
            &both,
            format!(r#""a":"77617270","at":{end},"of":{all}"#),
        ),
        (
            "base64, gzip",
            &format!("size: {}, type: p", both.len()),
            &both,
            format!(r#""a":{{"x":119,"at":1}},"at":{end},"of":{all}"#),
        ),
        (
            "base64",
            "terminator: 0x2e",
            b"d2FycA==.",
            r#""a":"77617270","at":11,"of":15"#.into(),
        ),
        (
            "base64",
            "terminator: 0x2e, type: str",
            b"d2FycA==.",
            r#""a":"warp","at":11,"of":15"#.into(),
        ),
        (
            "base64",
            "terminator: 0x2e, type: u1",
            b"d2FycA==.",
            r#""a":119,"at":11,"of":15"#.into(),
        ),
        (
            "base64",
            "terminator: 0x2e, consume: false, type: u1",
            b"d2FycA==.",
            r#""a":119,"at":10,"of":15"#.into(),
        ),
        // The zero that ends it is one of what comes out.
        (
            "base64",
            "size: 8, type: strz",
            b"d2EAcnA=",
            r#""a":"wa","at":10,"of":14"#.into(),
        ),
        (
            "base64",
            "size: 8, type: {switch-on: 'h[0]', cases: {46: str}}",
            &base64,
            r#""a":"warp","at":10,"of":14"#.into(),
        ),
        (
            "base64",
            "size: 8, type: {switch-on: 'h[0]', cases: {46: u1}}",
            &base64,
            r#""a":119,"at":10,"of":14"#.into(),
        ),
        (
            "base64",
            "process: rol(8), size: 8, type: {switch-on: 'h[0]', cases: {46: u1}}",
            &base64,
            r#""a":119,"at":10,"of":14"#.into(),
        ),
    ] {
        assert_eq!(stands(layers, keys, input), expected, "{layers}: {keys}");
    }
    // Asked while what they decode to is read, of the stream that this is.
    let keys = format!("size: {}, type: q", both.len());
    let expected = format!(r#""a":{{"x":119,"y":97,"at":1,"of":4}},"at":{end},"of":{all}"#);
    assert_eq!(stands("base64, gzip", &keys, &both), expected);
}
