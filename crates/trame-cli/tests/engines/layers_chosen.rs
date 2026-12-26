//! Layers whose codec is chosen by a value of the file, read by every
//! engine.

use trame_cli::Engine;
use trame_testing::engines::{parser, read};
use trame_testing::lowering::{lowered, unread};

use super::layers::under;

/// Pages of one file, each with the number of what it is compressed by:
/// none, Snappy, gzip or Zstandard.
#[test]
fn the_pages_of_one_file_are_compressed_in_more_than_one_way() {
    let source = "{meta: {id: t, encoding: ASCII, endian: le}, \
        seq: [{id: pages, type: page, repeat: eos}], \
        types: {page: {seq: [\
            {id: codec, type: u1, enum: codec}, {id: len, type: u2}, \
            {id: values, size: len, type: values, \
             -layers: [{switch-on: codec, cases: {codec::none: none, codec::snappy: snappy, codec::gzip: gzip, codec::zstd: zstd}}]}]}, \
         values: {seq: [{id: all, type: u2, repeat: eos}]}}, \
        enums: {codec: {0: none, 1: snappy, 2: gzip, 6: zstd}}}";
    let values = [1, 0, 2, 0, 3, 0];
    let page = |number: u8, packed: &[u8]| {
        let len = (packed.len() as u16).to_le_bytes();
        [&[number], &len[..], packed].concat()
    };
    let pages = |all: &[(u8, &str)]| {
        let each = all
            .iter()
            .map(|(number, layers)| page(*number, &under(layers, &values)));
        each.collect::<Vec<_>>().concat()
    };
    let shown = |number: u8, layers: &str| {
        let len = under(layers, &values).len();
        let name = if layers.is_empty() { "none" } else { layers };
        let codec = format!(r#"{{"name":"{name}","value":{number}}}"#);
        format!(r#"{{"codec":{codec},"len":{len},"values":{{"all":[1,2,3]}}}}"#)
    };
    let all = [
        (0, ""),
        (1, "snappy"),
        (2, "gzip"),
        (6, "zstd"),
        (0, ""),
        (1, "snappy"),
    ];
    let each: Vec<String> = all
        .iter()
        .map(|(number, layers)| shown(*number, layers))
        .collect();
    let expected = format!(r#"{{"pages":[{}]}}"#, each.join(","));
    assert_eq!(read(source, &pages(&all)), expected);

    // The page of another codec, and one that says a codec that is no case.
    for wrong in [(1, "gzip"), (2, "snappy"), (6, ""), (3, "gzip"), (7, "")] {
        assert_eq!(
            read(source, &pages(&[(1, "snappy"), wrong])),
            "no match",
            "{wrong:?}"
        );
    }
    let why = |input: &[u8]| {
        parser(source, Engine::ALL[0])
            .explain(input)
            .unwrap()
            .unwrap()
            .to_string()
    };
    let of_no_case = "at byte 3, in pages/0, after pages/0/len: nothing says which codec what follows \
        is in: no case has the value that chooses it";
    assert_eq!(why(&pages(&[(3, "gzip")])), of_no_case);
}

/// Blocks as Avro writes them: the codec is said once, in the metadata at
/// the start of the file, and by its name.
#[test]
fn blocks_are_compressed_as_the_metadata_say() {
    let choice = "-layers: [{switch-on: _root.metadata.codec, \
        cases: {'\"null\"': none, '\"deflate\"': deflate, '\"snappy\"': snappy, '\"zstandard\"': zstd}}]";
    let source = format!(
        "{{meta: {{id: t, encoding: ASCII}}, \
         seq: [{{id: metadata, type: metadata}}, {{id: blocks, type: block, repeat: eos}}], \
         types: {{metadata: {{seq: [{{id: len, type: u1}}, {{id: codec, type: str, size: len}}]}}, \
          block: {{seq: [{{id: count, type: u1}}, {{id: len, type: u1}}, \
           {{id: items, size: len, type: items(count), {choice}}}]}}, \
          items: {{params: [{{id: count, type: u1}}], \
           seq: [{{id: all, type: strz, repeat: expr, repeat-expr: count}}]}}}}}}"
    );
    for (name, layers) in [
        ("null", ""),
        ("deflate", "deflate"),
        ("snappy", "snappy"),
        ("zstandard", "zstd"),
    ] {
        let block = |count: u8, items: &[u8]| {
            let packed = under(layers, items);
            [&[count, packed.len() as u8], &packed[..]].concat()
        };
        let (one, two) = (block(1, b"warp\0"), block(2, b"weft\0weave\0"));
        let input = [&[name.len() as u8], name.as_bytes(), &one, &two].concat();
        let expected = format!(
            r#"{{"metadata":{{"len":{},"codec":"{name}"}},"blocks":[{{"count":1,"len":{},"items":{{"all":["warp"]}}}},{{"count":2,"len":{},"items":{{"all":["weft","weave"]}}}}]}}"#,
            name.len(),
            one.len() - 2,
            two.len() - 2,
        );
        assert_eq!(read(&source, &input), expected, "{name}");
    }
    let input = [&b"\x05bzip2\x01\x05"[..], b"warp\0"].concat();
    assert_eq!(read(&source, &input), "no match");
}

/// What a value that no case names is under is said by `_`: a codec, or
/// none.
#[test]
fn any_other_value_has_the_codec_of_the_default() {
    let of = |cases: &str, input: &[u8]| {
        let source = format!(
            "{{meta: {{id: t, encoding: ASCII}}, seq: [{{id: k, type: u1}}, \
             {{id: a, size-eos: true, type: str, -layers: [{{switch-on: k, cases: {{{cases}}}}}]}}]}}"
        );
        read(&source, input)
    };
    assert_eq!(of("1: hex, _: none", b"\x017761"), r#"{"k":1,"a":"wa"}"#);
    assert_eq!(of("1: hex, _: none", b"\x027761"), r#"{"k":2,"a":"7761"}"#);
    assert_eq!(of("1: none, _: hex", b"\x027761"), r#"{"k":2,"a":"wa"}"#);
    assert_eq!(of("_: hex", b"\x027761"), r#"{"k":2,"a":"wa"}"#);
    assert_eq!(of("1: hex", b"\x027761"), "no match");
    // The first of the cases that are equal, as for a type.
    assert_eq!(of("1: hex, 1: none", b"\x017761"), r#"{"k":1,"a":"wa"}"#);
}

/// Each layer is chosen by itself, over or under one that is fixed, and a
/// `process` is undone first.
#[test]
fn each_layer_is_chosen_by_itself() {
    let source = "{meta: {id: t, encoding: ASCII}, seq: [{id: outer, type: u1}, {id: inner, type: u1}, \
        {id: a, size-eos: true, process: xor(0x55), type: str, -layers: [\
         {switch-on: outer, cases: {0: none, 1: base64}}, zlib, \
         {switch-on: inner == 1, cases: {true: hex, false: none}}]}]}";
    for (outer, inner, layers) in [
        (0, 0, "zlib"),
        (1, 0, "base64 zlib"),
        (0, 1, "zlib hex"),
        (1, 1, "base64 zlib hex"),
    ] {
        let packed = under(layers, b"warp")
            .iter()
            .map(|byte| byte ^ 0x55)
            .collect::<Vec<_>>();
        let input = [&[outer, inner], &packed[..]].concat();
        let expected = format!(r#"{{"outer":{outer},"inner":{inner},"a":"warp"}}"#);
        assert_eq!(read(source, &input), expected, "{layers}");
    }
}

/// The value may be one that a parameter hands, one computed, one of each
/// element, or one that stands further in the file.
#[test]
fn the_codec_is_chosen_by_any_value() {
    for (source, input, expected) in [
        (
            "seq: [{id: k, type: u1}, {id: a, type: p(k)}], types: {p: {params: [{id: k, type: u1}], seq: [{id: b, size: 4, type: str, -layers: [CHOICE]}]}}",
            &b"\x017761"[..],
            r#"{"k":1,"a":{"b":"wa"}}"#,
        ),
        (
            "seq: [{id: a, type: p(true)}], types: {p: {params: [{id: h, type: bool}], seq: [{id: b, size: 4, type: str, -layers: [{switch-on: h, cases: {true: hex, false: none}}]}]}}",
            b"7761",
            r#"{"a":{"b":"wa"}}"#,
        ),
        (
            "seq: [{id: a, size: 4, type: str, -layers: [CHOICE]}, {id: z, type: u1}], instances: {k: {pos: 4, type: u1}}",
            b"7761\x01",
            r#"{"a":"wa","z":1,"k":1}"#,
        ),
        (
            "seq: [{id: z, type: u1}, {id: a, size: 4, type: str, -layers: [CHOICE]}], instances: {k: {value: z - 1}}",
            b"\x027761",
            r#"{"z":2,"a":"wa","k":1}"#,
        ),
        (
            "seq: [{id: n, type: u1, repeat: expr, repeat-expr: 2}, {id: a, size: 4, type: str, repeat: expr, repeat-expr: 2, -layers: [{switch-on: 'n[_index]', cases: {0: none, 1: hex}}]}]",
            b"\x01\x0077617761",
            r#"{"n":[1,0],"a":["wa","7761"]}"#,
        ),
        (
            "seq: [{id: a, size: 4, type: str, -layers: [CHOICE]}, {id: z, type: u1}], instances: {k: {value: _io.pos - 3}}",
            b"7761\x05",
            r#"{"a":"wa","z":5,"k":1}"#,
        ),
        (
            "seq: [{id: a, size: k + 4, type: u2le, -layers: [hex]}, {id: z, type: u1}], instances: {k: {value: _io.pos}}",
            b"7761\x05",
            r#"{"a":24951,"z":5,"k":0}"#,
        ),
        (
            "seq: [{id: h, type: u1}, {id: a, size: 4, type: str, -layers: [{switch-on: _io.pos, cases: {5: hex}}]}]",
            b"\x007761",
            r#"{"h":0,"a":"wa"}"#,
        ),
        (
            "seq: [{id: a, size: 4, type: str, -layers: [{switch-on: '[[1], [0]][0][0]', cases: {1: hex}}]}]",
            b"7761",
            r#"{"a":"wa"}"#,
        ),
        (
            "seq: [{id: a, size: 4, type: q}], types: {q: {seq: [{id: x, type: p(_root._io)}]}, p: {params: [{id: s, type: io}], seq: [{id: b, size: 4, type: str, -layers: [{switch-on: s.pos, cases: {4: hex}}]}]}}",
            b"7761",
            r#"{"a":{"x":{"b":"wa"}}}"#,
        ),
        (
            "seq: [{id: h, type: u1}, {id: a, size: 4, type: str, -layers: [CHOICE]}], instances: {k: {value: 1, if: h == 0}}",
            b"\x007761",
            r#"{"h":0,"a":"wa","k":1}"#,
        ),
        (
            "seq: [{id: h, type: u1}, {id: a, size: 4, type: str, -layers: [CHOICE]}], instances: {k: {value: 1, if: h == 1}}",
            b"\x007761",
            "no match",
        ),
    ] {
        let source = source.replace("CHOICE", "{switch-on: k, cases: {0: none, 1: hex}}");
        let source = format!("{{meta: {{id: t, encoding: ASCII}}, {source}}}");
        assert_eq!(read(&source, input), expected, "{source}");
    }
}

/// An instance with no position stands where the first who asks for it finds
/// the stream, and a choice of codec asks as anything else does: `k` is read
/// before `j`, which nothing knows how to say yet.
#[test]
fn what_the_codec_is_chosen_by_is_asked_for() {
    let source = "{meta: {id: t}, seq: [{id: h, type: u1}], instances: {\
        a: {pos: 0, size: 1, -layers: [{switch-on: k, cases: {_: none}}]}, j: {type: u1}, k: {type: u1}}}";
    assert_eq!(
        unread(&lowered(source)),
        [
            "t/a <- t/k: instance/with no position, one of several and asked for by an expression",
            "t/j <- t/j: instance/with no position, one of several and asked for by an expression",
            "t/k <- t/k: instance/with no position, one of several and asked for by an expression"
        ]
    );
}
