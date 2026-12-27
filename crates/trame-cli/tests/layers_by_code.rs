//! A file with layers, made from its values by compiled code: the file of
//! the reference, and what the code asked of that one.
//!
//! Code writes a structure that is under layers in a window, as any that
//! stands in bytes of its own, and the layers are encoded where the window
//! is left: the field is not asked of the reference. A field under layers
//! that holds no structure is asked of it, and that is counted.

use std::collections::BTreeMap;

use layered::under;
use trame_cli::{Engine, Parser, given};
use trame_core::model::Library;
use trame_testing::lowering::library;

mod layered;

const CONTENT: &[u8] = b"\x07warp and weft, warp and weft, warp and weft";

/// The structure that is under layers.
const P: &str = "p: {seq: [{id: x, type: u1}, {id: rest, size-eos: true}]}";

/// The values of a file, as the reference reads them.
fn values(library: &Library, input: &[u8]) -> String {
    let reference = Parser::new(library, Engine::Reference).unwrap();
    reference.data(input).unwrap().unwrap().json
}

/// What each engine makes of values: the bytes, or why there are none.
/// With it, the fields that code asked of the reference, and how many times.
fn made(library: &Library, values: &str) -> (Result<Vec<u8>, String>, BTreeMap<String, u64>) {
    let values = given::values(values).unwrap().values;
    let make = |engine: Engine| {
        let parser = Parser::new(library, engine).unwrap();
        let made = parser.make(&values).map(|made| made.bytes);
        (made.map_err(|why| why.to_string()), parser.wrote())
    };
    let (reference, _) = make(Engine::Reference);
    let (by_code, wrote) = make(Engine::Compiled);
    assert_eq!(by_code, reference);
    // Code did not make another file first, which the reference then made
    // again.
    assert_eq!(wrote.gave_up, BTreeMap::new());
    if by_code.is_ok() {
        assert_eq!((wrote.by_code, wrote.by_reference), (1, 0));
    }
    (by_code, wrote.asked)
}

/// The fields that code asked of the reference to make this file again from
/// its values: the file is the one that was read.
fn asked(library: &Library, input: &[u8]) -> BTreeMap<String, u64> {
    let (bytes, asked) = made(library, &values(library, input));
    assert_eq!(bytes.as_deref(), Ok(input));
    asked
}

/// A field under layers, between how many bytes it takes and one more byte.
fn described(field: &str) -> Library {
    library(&format!(
        "{{meta: {{id: t, endian: le}}, seq: [{{id: n, type: u4}}, \
         {{id: a, size: n, {field}}}, {{id: z, type: u1}}], types: {{{P}}}}}"
    ))
}

fn file(packed: &[u8]) -> Vec<u8> {
    let long = (packed.len() as u32).to_le_bytes();
    [&long[..], packed, &[9]].concat()
}

fn nothing() -> BTreeMap<String, u64> {
    BTreeMap::new()
}

#[test]
fn code_writes_a_structure_under_layers_itself() {
    for layers in ["zlib", "hex", "base64, zlib", "gzip, hex, zstd"] {
        let library = described(&format!("type: p, -layers: [{layers}]"));
        let input = file(&under(layers, CONTENT));
        assert_eq!(asked(&library, &input), nothing(), "{layers}");
    }
}

#[test]
fn code_writes_it_under_a_process_and_layers() {
    let library = described("type: p, process: xor(0x5a), -layers: [base64, zlib]");
    let packed = under("base64, zlib", CONTENT);
    let packed: Vec<u8> = packed.iter().map(|byte| byte ^ 0x5a).collect();
    assert_eq!(asked(&library, &file(&packed)), nothing());
}

#[test]
fn a_setting_is_the_one_of_the_encoder_by_code_too() {
    // Lines of eight characters, which no default gives.
    let library = described("type: p, -layers: [{codec: hex, line-width: 8, upper: true}]");
    let hex: Vec<String> = CONTENT.iter().map(|byte| format!("{byte:02X}")).collect();
    let lines: Vec<String> = hex.chunks(4).map(|line| line.concat()).collect();
    let input = file(lines.join("\n").as_bytes());
    assert_eq!(asked(&library, &input), nothing());
}

#[test]
fn a_codec_that_a_value_chooses_is_worked_out_where_the_window_is_opened() {
    let library = library(&format!(
        "{{meta: {{id: t, endian: le}}, seq: [{{id: tag, type: u1}}, {{id: n, type: u4}}, \
         {{id: a, size: n, type: p, \
         -layers: [{{switch-on: tag, cases: {{0: none, 1: zlib, 2: hex, _: snappy}}}}]}}], \
         types: {{{P}}}}}"
    ));
    let file = |tag: u8, packed: &[u8]| {
        let long = (packed.len() as u32).to_le_bytes();
        [&[tag][..], &long, packed].concat()
    };
    let all = [(0, ""), (1, "zlib"), (2, "hex"), (3, "snappy")];
    for (tag, codec) in all {
        let input = file(tag, &under(codec, CONTENT));
        assert_eq!(asked(&library, &input), nothing(), "{codec}");
    }
    // The values of one, with the codec of another: its bytes are those of
    // that one, and they are not as many.
    let (zlib, hex) = (under("zlib", CONTENT), under("hex", CONTENT));
    let given = values(&library, &file(1, &zlib));
    let other = given.replace(r#""tag":1"#, r#""tag":2"#);
    assert_ne!(other, given);
    let (refused, _) = made(&library, &other);
    let why = format!(
        "n: {} is given, and {} follows from the rest",
        zlib.len(),
        hex.len()
    );
    assert_eq!(refused, Err(why));
    let free = other.replace(&format!(r#""n":{},"#, zlib.len()), "");
    assert_ne!(free, other);
    let (bytes, asked) = made(&library, &free);
    assert_eq!(bytes, Ok(file(2, &hex)));
    assert_eq!(asked, nothing());
}

#[test]
fn structures_under_layers_in_one_another_are_written_by_code() {
    let library = library(&format!(
        "{{meta: {{id: t, endian: le}}, seq: [{{id: n, type: u4}}, \
         {{id: a, size: n, type: q, -layers: [zlib]}}], \
         types: {{q: {{seq: [{{id: m, type: u1}}, \
         {{id: b, size: m, type: p, -layers: [hex]}}, {{id: after, type: u1}}]}}, {P}}}}}"
    ));
    let inner = under("hex", b"\x07warp");
    let held = [&[inner.len() as u8][..], &inner, &[3]].concat();
    let packed = under("zlib", &held);
    let long = (packed.len() as u32).to_le_bytes();
    let input = [&long[..], &packed].concat();
    assert_eq!(asked(&library, &input), nothing());
}

#[test]
fn each_structure_of_a_list_is_written_under_its_layer_by_code() {
    let library = library(&format!(
        "{{meta: {{id: t, endian: le}}, seq: [{{id: n, type: u1}}, \
         {{id: pages, type: page, repeat: expr, repeat-expr: n}}], \
         types: {{page: {{seq: [{{id: len, type: u1}}, \
         {{id: values, size: len, type: p, -layers: [zlib]}}]}}, {P}}}}}"
    ));
    let page = |content: &[u8]| {
        let packed = under("zlib", content);
        [&[packed.len() as u8][..], &packed].concat()
    };
    let pages = [page(b"\x01warp"), page(b"\x02weft"), page(b"\x03")];
    let input = [&[3u8][..], &pages.concat()].concat();
    assert_eq!(asked(&library, &input), nothing());
}

#[test]
fn a_type_that_a_value_chooses_is_written_under_its_layer_by_code() {
    let library = library(&format!(
        "{{meta: {{id: t, endian: le}}, seq: [{{id: tag, type: u1}}, {{id: n, type: u4}}, \
         {{id: a, size: n, -layers: [zlib], \
         type: {{switch-on: tag, cases: {{1: p, 2: q, 4: u2}}}}}}], \
         types: {{q: {{seq: [{{id: wide, type: u2}}]}}, {P}}}}}"
    ));
    let file = |tag: u8, content: &[u8]| {
        let packed = under("zlib", content);
        let long = (packed.len() as u32).to_le_bytes();
        [&[tag][..], &long, &packed].concat()
    };
    assert_eq!(asked(&library, &file(1, CONTENT)), nothing());
    assert_eq!(asked(&library, &file(2, &[1, 2])), nothing());
    // A number, and with no case the bytes under the layer: the reference
    // writes them.
    for (tag, content) in [(4, &[1, 2][..]), (3, CONTENT)] {
        let asked_of = asked(&library, &file(tag, content));
        assert_eq!(asked_of.into_keys().collect::<Vec<_>>(), ["t/a"], "{tag}");
    }
}

#[test]
fn what_holds_no_structure_under_a_layer_is_asked_of_the_reference() {
    let once = BTreeMap::from([("t/a".to_string(), 1)]);
    let bytes = described("-layers: [zlib]");
    assert_eq!(asked(&bytes, &file(&under("zlib", CONTENT))), once);
    let text = described("type: str, encoding: ASCII, -layers: [hex]");
    assert_eq!(asked(&text, &file(&under("hex", b"warp"))), once);
    let number = described("type: u2, -layers: [hex]");
    assert_eq!(asked(&number, &file(&under("hex", &[1, 2]))), once);
}

#[test]
fn what_the_reference_refuses_under_a_layer_code_refuses_in_its_words() {
    let library = library(&format!(
        "{{meta: {{id: t, endian: le}}, seq: [{{id: tag, type: u1}}, {{id: n, type: u4}}, \
         {{id: a, size: n, type: p, \
         -layers: [{{switch-on: tag, cases: {{0: none, 1: zlib}}}}]}}], types: {{{P}}}}}"
    ));
    let packed = under("zlib", CONTENT);
    let long = (packed.len() as u32).to_le_bytes();
    let input = [&[1][..], &long, &packed].concat();
    let given = values(&library, &input);
    let other = given.replace(r#""tag":1"#, r#""tag":7"#);
    assert_ne!(other, given);
    let (refused, _) = made(&library, &other);
    let why = "a: the value that chooses the codec of its layer is no case of it";
    assert_eq!(refused, Err(why.to_string()));
}

#[test]
fn a_window_under_layers_is_as_long_as_what_is_read_in_it_takes() {
    // An instance stands past the fields of the structure: its window is
    // made longer, the one of the structure and not one of its layers.
    for layers in ["hex", "hex, zlib", "base64, hex, zlib"] {
        let library = library(&format!(
            "{{meta: {{id: t, endian: le}}, seq: [{{id: n, type: u4}}, \
             {{id: a, size: n, type: q, -layers: [{layers}]}}, {{id: z, type: u1}}], \
             types: {{q: {{seq: [{{id: x, type: u1}}], \
             instances: {{far: {{pos: 5, type: u1}}}}}}}}}}"
        ));
        let input = file(&under(layers, &[7, 0, 0, 0, 0, 9]));
        assert!(values(&library, &input).contains(r#""far":9"#));
        // The reference writes instances: the structure is code's.
        let asked_of = asked(&library, &input);
        let asked_of: Vec<String> = asked_of.into_keys().collect();
        assert_eq!(asked_of, ["t::q/instances"], "{layers}");
    }
}

#[test]
fn numbers_that_follow_one_another_under_layers_are_asked_of_the_reference() {
    let library = library(
        "{meta: {id: t, endian: le}, seq: [{id: n, type: u1}, \
         {id: a, size: n, type: u2, repeat: expr, repeat-expr: 2, -layers: [hex]}]}",
    );
    let (one, other) = (under("hex", &[1, 2]), under("hex", &[3, 4]));
    let input = [&[one.len() as u8][..], &one, &other].concat();
    let asked_of = asked(&library, &input);
    assert_eq!(asked_of.into_keys().collect::<Vec<_>>(), ["t/a"]);
}

#[test]
fn what_is_read_later_in_the_bytes_under_layers_is_refused_by_code_too() {
    // An instance of the file stands in what the layers of a field decode
    // to, past what the structure reads there: when it is written, these
    // bytes are encoded already. A window that stands in others is made
    // again with room for it; one whose bytes are encoded is not.
    for layers in ["hex", "hex, zlib"] {
        let library = library(&format!(
            "{{meta: {{id: t, endian: le}}, seq: [{{id: n, type: u4}}, \
             {{id: a, size: n, type: q, -layers: [{layers}]}}, {{id: z, type: u1}}], \
             instances: {{far: {{io: a._io, pos: 5, type: u1}}}}, \
             types: {{q: {{seq: [{{id: x, type: u1}}]}}}}}}"
        ));
        let input = file(&under(layers, &[7, 0, 0, 0, 0, 9]));
        let values = values(&library, &input);
        assert!(values.contains(r#""far":9"#), "{values}");
        let (made, _) = made(&library, &values);
        let why = "far: it stands in bytes that are encoded already";
        assert_eq!(made, Err(why.into()), "{layers}");
    }
}
