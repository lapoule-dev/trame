//! Layers, written, at each of their levels: which bytes are others when a
//! value under a layer is another, and what is told of them. On bytes that
//! other programs wrote, and with the bounds of what a layer writes.
//!
//! - What did not change under a layer keeps its bytes, at any level.
//! - At the level exact, what changed is encoded with the settings that
//!   the description states, and with those that it says are recorded with
//!   the data, which the bytes of the file tell. When they give the bytes
//!   of the file back for what it held, only what follows from the change
//!   is another, and nothing is told.
//! - At the level frozen, what changed is encoded by default.
//! - At any level, when the settings that are used do not give the bytes of
//!   the file back, all the bytes of the layer may be others, and that is
//!   told ([`Recoded`]).
//! - The level of a tree is that of a syntax: a codec of bytes has none.

use layered::{FILES, at_level, codec, data, recorded, under};
use trame_cli::{Edit, Engine, Making, Parser, Recoded, Rewritten, given};
use trame_codec::{Codec, Settings, decode_all, encode, shown, told};
use trame_core::model::{Knob, Layer, Level, Library, Setting};
use trame_core::write::{DEEPEST_LAYERS, LAYER_MORE, LAYER_TIMES};
use trame_testing::command;
use trame_testing::lowering::library;

mod layered;

/// A structure under a layer, between how many bytes it takes in the file
/// and one more byte.
fn described(layers: &str) -> Library {
    library(&format!(
        "{{meta: {{id: t, endian: le}}, seq: [{{id: n, type: u4}}, \
         {{id: a, size: n, type: p, -layers: [{layers}]}}, {{id: z, type: u1}}], \
         types: {{p: {{seq: [{{id: x, type: u1}}, {{id: rest, size-eos: true}}]}}}}}}"
    ))
}

/// The file of [`described`] that has these bytes under its layer.
fn file(packed: &[u8]) -> Vec<u8> {
    let long = (packed.len() as u32).to_le_bytes();
    [&long[..], packed, &[9]].concat()
}

/// What these bytes decode to.
fn decoded(codec: Codec, packed: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    decode_all(codec, packed, 1 << 24, &mut out).unwrap();
    out
}

fn encoded(codec: Codec, content: &[u8], settings: &Settings<'_>) -> Vec<u8> {
    let mut out = Vec::new();
    encode(codec, content, settings, &mut out).unwrap();
    out
}

/// Every engine, by its name.
fn engines(library: &Library) -> Vec<(&'static str, Parser)> {
    let parser = |engine: Engine| (engine.name(), Parser::new(library, engine).unwrap());
    Engine::ALL.map(parser).into()
}

fn set(parser: &Parser, input: &[u8], path: &str, to: &str) -> Rewritten {
    let written = parser.edit(input, &[Edit::Set(path, to)]);
    written.unwrap_or_else(|why| panic!("{path}={to}: {why}"))
}

/// The one layer of the field `a`.
fn the_layer() -> Vec<Recoded> {
    vec![Recoded {
        path: "a".into(),
        layer: 0,
    }]
}

/// The two levels that a codec of bytes has, by their names.
fn levels(layers: &str) -> [(&'static str, Library); 2] {
    let frozen = described(layers);
    let exact = at_level(frozen.clone(), &recorded);
    [("frozen", frozen), ("exact", exact)]
}

#[test]
fn what_did_not_change_under_a_layer_keeps_its_bytes() {
    for (name, of) in FILES {
        let input = file(&data(of));
        for (level, library) in levels(name) {
            for (engine, parser) in engines(&library) {
                let said = format!("{of}, {level}, {engine}");
                let again = parser.write(&input, &[]).unwrap();
                assert_eq!(again.bytes, input, "{said}");
                assert_eq!(again.recoded, [], "{said}");
                // A field that is not under the layer is another.
                let written = set(&parser, &input, "z", "1");
                let (last, before) = written.bytes.split_last().unwrap();
                assert_eq!((*last, before), (1, &input[..input.len() - 1]), "{said}");
                assert_eq!(written.recoded, [], "{said}");
                assert_eq!(written.followed, [0usize; 0], "{said}");
            }
        }
    }
}

/// The files whose settings the bytes do not tell, and why.
const UNTOLD: [(&str, &str); 11] = [
    ("base64-76.txt", "a line end after the last line"),
    ("base64-crlf.txt", "a line end after the last line"),
    (
        "zlib-9.bin",
        "another encoder of deflate than ours, at its greatest effort",
    ),
    ("deflate.bin", "another encoder of deflate than ours"),
    ("gzip-name.bin", "a name and a date in the header"),
    ("gzip-stdin.bin", "another encoder of deflate than ours"),
    ("lz4-linked.bin", "blocks that are linked: ours are not"),
    ("lz4-size.bin", "the size of the content in the header"),
    ("lz4-high.bin", "an effort, which our encoder does not have"),
    ("zstd-3.bin", "another encoder of Zstandard than ours"),
    ("zstd-19.bin", "another encoder of Zstandard than ours"),
];

#[test]
fn at_the_level_exact_a_change_is_encoded_as_the_file_was_or_told() {
    let mut untold = Vec::new();
    for (name, of) in FILES {
        let (codec, packed) = (codec(name), data(of));
        let input = file(&packed);
        let content = decoded(codec, &packed);
        let settings = told(
            codec,
            &packed,
            &content,
            &Settings::default(),
            codec.knobs(),
        );
        if settings.is_none() {
            untold.push(of);
        }
        let mut other = content.clone();
        other[0] = 33;
        let library = at_level(described(name), &recorded);
        for (engine, parser) in engines(&library) {
            let said = format!("{of}, {engine}");
            let written = set(&parser, &input, "a.x", "33");
            // The bytes of the layer are those that its encoder writes of
            // what it holds now, with the settings of the file where they
            // are told, and what its bytes show of them where they are not.
            let shown = || {
                shown(
                    codec,
                    &packed,
                    &content,
                    &Settings::default(),
                    codec.knobs(),
                )
            };
            let packed = encoded(codec, &other, &settings.unwrap_or_else(shown));
            assert_eq!(written.bytes, file(&packed), "{said}");
            match settings {
                Some(_) => assert_eq!(written.recoded, [], "{said}"),
                None => assert_eq!(written.recoded, the_layer(), "{said}"),
            }
            // The value that the file had, once more: the bytes of the file
            // where its settings are told.
            let was = content[0].to_string();
            let back = set(&parser, &written.bytes, "a.x", &was);
            assert_eq!(back.bytes == input, settings.is_some(), "{said}");
            assert_eq!(back.recoded, [], "{said}");
        }
    }
    assert_eq!(untold, UNTOLD.map(|(of, _)| of));
}

#[test]
fn a_change_keeps_what_the_bytes_of_the_file_show_of_its_encoder() {
    // The lines of the file are those of 76 characters that a command
    // wrote: only the group that holds the change is another, and the end
    // of the last line, which no setting says, is no more there.
    let input = file(&data("base64-76.txt"));
    let lines = at_level(described("base64"), &recorded);
    for (engine, parser) in engines(&lines) {
        let written = set(&parser, &input, "a.x", "33");
        let under = |file: &[u8]| file[4..file.len() - 1].to_vec();
        let (was, is) = (under(&input), under(&written.bytes));
        assert_ne!(is[..4], was[..4], "{engine}");
        assert_eq!([&is[4..], b"\n"].concat(), was[4..], "{engine}");
        assert_eq!(written.recoded, the_layer(), "{engine}");
    }
    // What another codec wrote shows nothing: a value chooses base64 now.
    let chosen = library(
        "{meta: {id: t}, seq: [{id: kind, type: u1}, {id: a, size-eos: true,          -layers: [{switch-on: kind, cases: {0: hex, _: base64}}]}]}",
    );
    let width = |_: &Layer| {
        let (knob, value) = (Knob::LineWidth, None);
        Level::Exact(vec![Setting { knob, value }])
    };
    for (engine, parser) in engines(&at_level(chosen, &width)) {
        let written = set(&parser, b"\x006162\n6364\n", "kind", "1");
        assert_eq!(written.bytes, b"\x01YWJjZA==", "{engine}");
        let both = [Edit::Set("kind", "1"), Edit::Set("a", "616263646566")];
        let written = parser.edit(b"\x006162\n6364\n", &both).unwrap();
        assert_eq!(written.bytes, b"\x01YWJjZGVm", "{engine}");
    }
}

#[test]
fn at_the_level_frozen_a_change_is_encoded_by_default_and_told() {
    let mut as_by_default = Vec::new();
    for (name, of) in FILES {
        let (codec, packed) = (codec(name), data(of));
        let input = file(&packed);
        let content = decoded(codec, &packed);
        // Nothing is recorded: the bytes are those of the encoder as it is
        // by default, or nothing gives them back.
        let is_default = encoded(codec, &content, &Settings::default()) == packed;
        if is_default {
            as_by_default.push(of);
        }
        let mut other = content.clone();
        other[0] = 33;
        for (engine, parser) in engines(&described(name)) {
            let said = format!("{of}, {engine}");
            let written = set(&parser, &input, "a.x", "33");
            let packed = encoded(codec, &other, &Settings::default());
            assert_eq!(written.bytes, file(&packed), "{said}");
            match is_default {
                true => assert_eq!(written.recoded, [], "{said}"),
                false => assert_eq!(written.recoded, the_layer(), "{said}"),
            }
        }
    }
    assert_eq!(as_by_default, ["base64url.txt", "hex.txt"]);
}

/// A file whose layer was written with these settings, and the same with
/// another value under it.
fn with_settings(name: &str, settings: &Settings<'_>) -> (Vec<u8>, Vec<u8>) {
    let content = b"\x07warp and weft, warp and weft, warp and weft";
    let mut other = content.to_vec();
    other[0] = 33;
    let packed = |content: &[u8]| file(&encoded(codec(name), content, settings));
    (packed(content), packed(&other))
}

#[test]
fn a_setting_that_the_description_states_is_the_one_of_the_encoder() {
    let cases: [(&str, &str, Settings<'_>); 3] = [
        (
            "zlib",
            "{codec: zlib, effort: 1, strategy: 2, window: 9}",
            Settings {
                effort: Some(1),
                strategy: Some(2),
                window: Some(9),
                ..Settings::default()
            },
        ),
        (
            "hex",
            "{codec: hex, upper: true, line-width: 8, line-end: '[13, 10]'}",
            Settings {
                upper: Some(true),
                line_width: Some(8),
                line_end: Some(b"\r\n"),
                ..Settings::default()
            },
        ),
        (
            "base64",
            "{codec: base64, padding: false}",
            Settings {
                padding: Some(false),
                ..Settings::default()
            },
        ),
    ];
    for (name, layer, settings) in cases {
        let (input, other) = with_settings(name, &settings);
        // The same file by the encoder as it is by default is another.
        assert_ne!(
            input,
            with_settings(name, &Settings::default()).0,
            "{layer}"
        );
        for (engine, parser) in engines(&described(layer)) {
            let said = format!("{layer}, {engine}");
            let written = set(&parser, &input, "a.x", "33");
            assert_eq!(written.bytes, other, "{said}");
            assert_eq!(written.recoded, [], "{said}");
            // And a file that is made from its values alone.
            let values = parser.data(&input).unwrap().unwrap().json;
            let values = given::values(&values).unwrap();
            let made = parser.make(&values.values).unwrap();
            assert_eq!(made.bytes, input, "{said}");
        }
    }
}

#[test]
fn a_setting_may_be_what_a_value_of_the_file_says() {
    let source = "{meta: {id: t, endian: le}, seq: [{id: effort, type: u1}, {id: n, type: u4}, \
         {id: a, size: n, type: p, -layers: [{codec: zlib, effort: effort}]}], \
         types: {p: {seq: [{id: x, type: u1}, {id: rest, size-eos: true}]}}}";
    let library = library(source);
    let content = b"\x07warp and weft, warp and weft, warp and weft";
    let file = |effort: u8, content: &[u8]| {
        let settings = Settings {
            effort: Some(effort.into()),
            ..Settings::default()
        };
        let packed = encoded(Codec::Zlib, content, &settings);
        let long = (packed.len() as u32).to_le_bytes();
        [&[effort][..], &long, &packed].concat()
    };
    let mut other = content.to_vec();
    other[0] = 33;
    assert_ne!(file(1, content)[5..], file(9, content)[5..]);
    for (engine, parser) in engines(&library) {
        for effort in [1, 9] {
            let said = format!("{engine}, effort {effort}");
            let input = file(effort, content);
            let written = set(&parser, &input, "a.x", "33");
            assert_eq!(written.bytes, file(effort, &other), "{said}");
            assert_eq!(written.recoded, [], "{said}");
            let values = parser.data(&input).unwrap().unwrap().json;
            let values = given::values(&values).unwrap();
            assert_eq!(parser.make(&values.values).unwrap().bytes, input, "{said}");
        }
        // The value that says the setting is another, and nothing under the
        // layer: its bytes are kept, since a run reads the same in them.
        let input = file(1, content);
        let written = set(&parser, &input, "effort", "9");
        assert_eq!(written.bytes[1..], input[1..], "{engine}");
        // What changes under it with that value is encoded as the value
        // now says. That was asked for: nothing is told.
        let again = parser.edit(&input, &[Edit::Set("effort", "9"), Edit::Set("a.x", "33")]);
        let again = again.unwrap();
        assert_eq!(again.bytes, file(9, &other), "{engine}");
        assert_eq!(again.recoded, [], "{engine}");
    }
}

#[test]
fn a_setting_that_is_stated_and_is_not_that_of_the_file_is_told() {
    // The file was written by the encoder as it is by default.
    let (input, _) = with_settings("zlib", &Settings::default());
    let stated = Settings {
        effort: Some(1),
        ..Settings::default()
    };
    let (_, other) = with_settings("zlib", &stated);
    for (engine, parser) in engines(&described("{codec: zlib, effort: 1}")) {
        assert_eq!(parser.write(&input, &[]).unwrap().bytes, input, "{engine}");
        let written = set(&parser, &input, "a.x", "33");
        assert_eq!(written.bytes, other, "{engine}");
        assert_eq!(written.recoded, the_layer(), "{engine}");
    }
}

#[test]
fn a_setting_that_an_encoder_does_not_have_is_refused_by_its_name() {
    let input = file(&under("zstd", b"\x07warp and weft"));
    for (engine, parser) in engines(&described("{codec: zstd, effort: 19}")) {
        assert_eq!(parser.write(&input, &[]).unwrap().bytes, input, "{engine}");
        let refused = parser.edit(&input, &[Edit::Set("a.x", "33")]).unwrap_err();
        assert_eq!(
            refused.to_string(),
            "a: its layer is not encoded: this encoder has no setting Effort",
            "{engine}"
        );
    }
}

#[test]
fn each_layer_of_a_field_is_told_by_itself() {
    // The outer one is as the encoder writes it by default, and the inner
    // one is not.
    let content = b"\x07warp and weft, warp and weft, warp and weft";
    let effort = Settings {
        effort: Some(9),
        ..Settings::default()
    };
    let inner = encoded(Codec::Zlib, content, &effort);
    assert_ne!(inner, under("zlib", content));
    let input = file(&under("base64", &inner));
    for (engine, parser) in engines(&described("base64, zlib")) {
        let written = set(&parser, &input, "a.x", "33");
        let told = vec![Recoded {
            path: "a".into(),
            layer: 1,
        }];
        assert_eq!(written.recoded, told, "{engine}");
        let mut other = content.to_vec();
        other[0] = 33;
        assert_eq!(
            written.bytes,
            file(&under("base64, zlib", &other)),
            "{engine}"
        );
    }
}

#[test]
fn the_same_bytes_under_two_codecs_are_kept_apart_beside_the_values() {
    // Neither is as its encoder writes it by default: both are kept.
    let source = "{meta: {id: t, endian: le}, seq: [{id: n, type: u4}, \
         {id: a, size: n, -layers: [zlib]}, {id: m, type: u4}, \
         {id: b, size: m, -layers: [gzip]}]}";
    let library = library(source);
    let content = b"warp and weft, warp and weft, warp and weft";
    let effort = Settings {
        effort: Some(1),
        ..Settings::default()
    };
    let part = |codec: Codec| {
        let packed = encoded(codec, content, &effort);
        assert_ne!(packed, encoded(codec, content, &Settings::default()));
        [&(packed.len() as u32).to_le_bytes()[..], &packed].concat()
    };
    let input = [part(Codec::Zlib), part(Codec::Gzip)].concat();
    for (engine, parser) in engines(&library) {
        let fields = parser.fields(&input).unwrap().unwrap();
        let data = parser.data(&input).unwrap().unwrap().json;
        let rest = parser.rest(&input, &fields).unwrap();
        assert_eq!((rest.encoded.len(), &rest.other), (2, &None), "{engine}");
        let text = given::whole(&data, &rest).unwrap();
        let values = given::values(&text).unwrap();
        let how = Making {
            rest: values.rest.as_ref(),
            adjust: false,
        };
        let made = parser.make_with(&values.values, &how).unwrap();
        assert_eq!(made.bytes, input, "{engine}");
    }
}

#[test]
fn the_layers_of_a_field_are_made_from_its_values_by_every_engine() {
    // A `process`, then two layers: what the field holds is written first,
    // then each is encoded into the one before it.
    let source = "{meta: {id: t, endian: le}, seq: [{id: n, type: u4}, \
         {id: a, size: n, type: p, process: xor(0x5a), -layers: [base64, zlib]}, \
         {id: z, type: u1}], \
         types: {p: {seq: [{id: x, type: u1}, {id: rest, size-eos: true}]}}}";
    let library = library(source);
    let content = b"\x07warp and weft, warp and weft, warp and weft";
    let packed = under("base64, zlib", content);
    let packed: Vec<u8> = packed.iter().map(|byte| byte ^ 0x5a).collect();
    let input = file(&packed);
    for (engine, parser) in engines(&library) {
        let values = parser.data(&input).unwrap().unwrap().json;
        let values = given::values(&values).unwrap();
        assert_eq!(
            parser.make(&values.values).unwrap().bytes,
            input,
            "{engine}"
        );
        // Code did not make another file first, which the reference then
        // made again.
        assert_eq!(parser.wrote().gave_up.len(), 0, "{engine}");
    }
}

#[test]
fn a_number_under_a_layer_is_written_under_it() {
    let source = "{meta: {id: t, endian: le}, seq: [\
         {id: a, size: 8, type: u4, -layers: [hex]}, \
         {id: b, size: 4, type: u2, -layers: [hex], repeat: expr, repeat-expr: 2}]}";
    let library = library(source);
    let input = b"0100000002000300";
    for (engine, parser) in engines(&library) {
        let values = parser.data(input).unwrap().unwrap().json;
        assert_eq!(values, r#"{"a":1,"b":[2,3]}"#, "{engine}");
        assert_eq!(parser.write(input, &[]).unwrap().bytes, input, "{engine}");
        let written = set(&parser, input, "a", "258");
        assert_eq!(written.bytes, b"0201000002000300", "{engine}");
        let written = set(&parser, input, "b[1]", "10");
        assert_eq!(written.bytes, b"0100000002000a00", "{engine}");
        let values = given::values(&values).unwrap();
        assert_eq!(
            parser.make(&values.values).unwrap().bytes,
            input,
            "{engine}"
        );
    }
}

#[test]
fn what_follows_a_number_under_its_layer_stays() {
    // The number is the first of the bytes that the layer holds, and
    // nothing reads the others.
    let library = library(
        "{meta: {id: t, endian: le}, seq: [\
         {id: a, size: 6, type: u2, -layers: [hex]}, \
         {id: b, size: 4, type: u1, -layers: [hex], repeat: expr, repeat-expr: 2}]}",
    );
    let input = b"01020301020304".to_vec();
    for (engine, parser) in engines(&library) {
        let values = parser.data(&input).unwrap().unwrap().json;
        assert_eq!(values, r#"{"a":513,"b":[1,3]}"#, "{engine}");
        let written = set(&parser, &input, "a", "1027");
        assert_eq!(written.bytes, b"03040301020304", "{engine}");
        let written = set(&parser, &input, "b[0]", "9");
        assert_eq!(written.bytes, b"01020309020304", "{engine}");
    }
}

#[test]
fn the_size_of_a_number_under_a_layer_is_what_it_is_encoded_to() {
    let library = library(
        "{meta: {id: t, endian: le}, seq: [{id: len, type: u1}, \
         {id: a, size: len, type: u8, -layers: [zlib]}, {id: z, type: u1}]}",
    );
    let file = |number: u64| {
        let packed = under("zlib", &number.to_le_bytes());
        [&[packed.len() as u8][..], &packed, b"z"].concat()
    };
    let (input, other) = (file(0), file(0x0123_4567_89ab_cdef));
    assert_ne!(input.len(), other.len());
    for (engine, parser) in engines(&library) {
        let written = set(&parser, &input, "a", "0x0123456789abcdef");
        assert_eq!(written.bytes, other, "{engine}");
        assert_eq!(written.followed, [0], "{engine}");
        // One that is given and is not so is refused by its name.
        let values = given::values(r#"{"len":3,"a":0,"z":122}"#).unwrap();
        let why = parser.make(&values.values).map(|made| made.bytes);
        let said = format!("len: 3 is given, and {} follows from the rest", input[0]);
        assert_eq!(why.unwrap_err().to_string(), said, "{engine}");
    }
}

#[test]
fn a_field_that_a_process_decoded_from_no_byte_is_written() {
    for (process, stands) in [
        ("xor(0x20)", b"\x03abc"),
        // By what follows from it.
        ("xor(n)", b"\x03BA@"),
        ("rol(1)", b"\x03\xa0\x21\xa1"),
    ] {
        let library = library(&format!(
            "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, \
             {{id: a, size: n, process: {process}}}]}}"
        ));
        for (engine, parser) in engines(&library) {
            let written = set(&parser, b"\0", "a", "414243");
            assert_eq!(written.bytes, stands, "{engine}: {process}");
        }
    }
}

#[test]
fn the_command_tells_a_layer_that_is_not_encoded_as_it_was() {
    let source = "{meta: {id: t, endian: le}, seq: [{id: n, type: u4}, \
         {id: a, size: n, type: p, -layers: [zlib]}, {id: z, type: u1}], \
         types: {p: {seq: [{id: x, type: u1}, {id: rest, size-eos: true}]}}}";
    let packed = data("zlib-9.bin");
    let content = decoded(Codec::Zlib, &packed);
    let files = [("t.ksy", source.as_bytes()), ("of", &file(&packed)[..])];
    let dir = command::directory("layers_written-told", &files);
    let trame = env!("CARGO_BIN_EXE_trame");
    let run = |set: &str| command::run_bytes(trame, &dir, &["write", "--set", set, "t.ksy", "of"]);
    // Nothing under the layer is another: nothing is told.
    let (code, bytes, told) = run("z=1");
    assert_eq!((code, told.as_str()), (Some(0), ""));
    assert_eq!(bytes[..bytes.len() - 1], file(&packed)[..bytes.len() - 1]);
    let (code, bytes, told) = run("a.x=33");
    assert_eq!(code, Some(0), "{told}");
    let mut other = content.clone();
    other[0] = 33;
    assert_eq!(bytes, file(&under("zlib", &other)));
    let told: Vec<&str> = told.lines().collect();
    let layer = "trame: of: not encoded as it was: a, layer 1: \
         no setting that is known gives the bytes that the file had";
    assert!(told.contains(&layer), "{told:?}");
}

#[test]
fn the_level_of_a_tree_is_not_one_of_bytes() {
    let tree = at_level(described("zlib"), &|_| Level::Tree);
    for engine in Engine::ALL {
        let Err(why) = Parser::new(&tree, engine) else {
            panic!("{}: a parser", engine.name());
        };
        assert!(why.to_string().contains("NoTree"), "{why}");
    }
}

// The bounds.

#[test]
fn a_layer_that_would_write_too_much_is_refused_before_it_is_written() {
    // Lines of one digit, each ended by many bytes.
    let end = vec!["10"; 40].join(", ");
    let layer = format!("{{codec: hex, line-width: 1, line-end: '[{end}]'}}");
    let content = vec![7; 200];
    let input = file(&under("hex", &content));
    let room = content.len() * LAYER_TIMES + LAYER_MORE;
    let why = format!(
        "a: its layer would write more than {room} bytes for the 200 that it holds: \
         a layer writes {LAYER_TIMES} for one at most, and {LAYER_MORE}"
    );
    for (engine, parser) in engines(&described(&layer)) {
        // As it is, it is kept.
        assert_eq!(parser.write(&input, &[]).unwrap().bytes, input, "{engine}");
        let refused = parser.edit(&input, &[Edit::Set("a.x", "33")]).unwrap_err();
        assert_eq!(refused.to_string(), why, "{engine}");
        let values = parser.data(&input).unwrap().unwrap().json;
        let values = given::values(&values).unwrap();
        let refused = parser.make(&values.values).unwrap_err();
        assert_eq!(refused.to_string(), why, "{engine}");
    }
    // A few bytes are within what a layer may write whatever it holds.
    let input = file(&under("hex", &[7; 4]));
    for (engine, parser) in engines(&described(&layer)) {
        let written = set(&parser, &input, "a.x", "33");
        // Eight digits, and seven line ends between them.
        assert_eq!(written.bytes.len(), 4 + 8 + 7 * 40 + 1, "{engine}");
    }
}

#[test]
fn layers_in_one_another_have_a_bound() {
    let deep = |layers: usize| vec!["hex"; layers].join(", ");
    let why = format!(
        "a: it is under more than {DEEPEST_LAYERS} layers in one another, \
         and no more are encoded"
    );
    // As many as there may be.
    let most = deep(DEEPEST_LAYERS);
    let input = file(&under(&most, b"\x07warp"));
    for (engine, parser) in engines(&described(&most)) {
        let written = set(&parser, &input, "a.x", "33");
        assert_eq!(written.bytes, file(&under(&most, b"\x21warp")), "{engine}");
    }
    // One more: the file is read, and written as it is.
    let more = deep(DEEPEST_LAYERS + 1);
    let input = file(&under(&more, b"\x07warp"));
    for (engine, parser) in engines(&described(&more)) {
        let values = parser.data(&input).unwrap().unwrap().json;
        assert!(values.contains(r#""x":7"#), "{engine}: {values}");
        assert_eq!(parser.write(&input, &[]).unwrap().bytes, input, "{engine}");
        let written = set(&parser, &input, "z", "1");
        assert_eq!(written.bytes[..input.len() - 1], input[..input.len() - 1]);
        let refused = parser.edit(&input, &[Edit::Set("a.x", "33")]).unwrap_err();
        assert_eq!(refused.to_string(), why, "{engine}");
        let values = given::values(&values).unwrap();
        let refused = parser.make(&values.values).unwrap_err();
        assert_eq!(refused.to_string(), why, "{engine}");
    }
}

#[test]
fn layers_of_structures_in_one_another_have_the_same_bound() {
    // A structure holds itself under a layer, as deep as its values go.
    let source = "{meta: {id: t}, seq: [{id: top, type: node}], types: {node: {seq: [\
         {id: n, type: u2le}, \
         {id: kid, size: n, type: node, -layers: [hex], if: n != 0}]}}}";
    let library = library(source);
    let file = |deep: usize| {
        let mut all = vec![0, 0];
        for _ in 0..deep {
            let packed = under("hex", &all);
            all = [&(packed.len() as u16).to_le_bytes()[..], &packed].concat();
        }
        all
    };
    for (engine, parser) in engines(&library) {
        for deep in [DEEPEST_LAYERS, DEEPEST_LAYERS + 1] {
            let input = file(deep);
            let said = format!("{engine}, {deep} deep");
            assert_eq!(parser.write(&input, &[]).unwrap().bytes, input, "{said}");
            let values = parser.data(&input).unwrap().unwrap().json;
            let values = given::values(&values).unwrap();
            let made = parser.make(&values.values);
            match deep > DEEPEST_LAYERS {
                false => assert_eq!(made.unwrap().bytes, input, "{said}"),
                true => {
                    let why = made.unwrap_err().to_string();
                    let bound = format!("more than {DEEPEST_LAYERS} layers in one another");
                    assert!(why.contains(&bound), "{said}: {why}");
                }
            }
        }
    }
}

#[test]
fn bytes_that_another_codec_would_decode_to_too_many_are_encoded_as_they_are() {
    // The bytes stand as they are, and a value now says that they are
    // under a codec. They happen to be what that codec decodes to a
    // thousand times more: it is not asked for them, and they are what is
    // encoded.
    let source = "{meta: {id: t, endian: le}, seq: [{id: codec, type: u1}, {id: n, type: u4}, \
         {id: a, size: n, -layers: [{switch-on: codec, cases: {0: none, 1: zlib}}]}]}";
    let library = library(source);
    let bomb = under("zlib", &vec![0; 1 << 22]);
    assert!(bomb.len() < 1 << 13);
    let long = (bomb.len() as u32).to_le_bytes();
    let input = [&[0][..], &long, &bomb].concat();
    for (engine, parser) in engines(&library) {
        let written = set(&parser, &input, "codec", "1");
        let packed = under("zlib", &bomb);
        let long = (packed.len() as u32).to_le_bytes();
        assert_eq!(
            written.bytes,
            [&[1][..], &long, &packed].concat(),
            "{engine}"
        );
        assert_eq!(written.recoded, [], "{engine}");
    }
}
