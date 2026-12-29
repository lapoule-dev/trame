//! Bytes that an instance joins, written: what is read among them is
//! changed, and they are cut again over the fields that hold them.
//!
//! - Each field keeps as many bytes as it had while there are some, and the
//!   last one takes what is more. What says how long each is follows.
//! - When the elements change, and nothing in the instance does, it is what
//!   they now make: it is told with what followed.
//! - Under layers, the joined bytes are encoded again first.
//! - Bytes that an expression works out, or that are cut from a field with
//!   an end or a padding, are not written: a change among them is refused,
//!   by what is missing.
//! - A file is made from its values by the bytes of its elements: what is
//!   given of the instance follows from them.

use layered::under;
use trame_cli::{Edit, Engine, Parser, Rewritten, given};
use trame_codec::sums::{Algorithm, Sum, sum};
use trame_codec::{Codec, decode_all};
use trame_core::model::Library;
use trame_core::write::Comes;
use trame_testing::files::sample;
use trame_testing::lowering::library;

mod layered;

/// Parts that each say how long their bytes are, and an instance that
/// reads all their bytes as one stream. `part` is what else a part has
/// before its bytes, and `instance` the keys of the instance.
fn described(part: &str, instance: &str) -> Library {
    library(&format!(
        "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: n, type: u1}}, \
         {{id: parts, type: part, repeat: expr, repeat-expr: n}}, {{id: z, type: u1}}], \
         instances: {{all: {{{instance}}}}}, \
         types: {{part: {{seq: [{part}{{id: len, type: u1}}, {{id: data, size: len}}]}}, \
         p: {{seq: [{{id: x, type: u1}}, {{id: s, type: str, size-eos: true}}]}}, \
         list: {{seq: [{{id: of, type: u1, repeat: eos}}]}}}}}}"
    ))
}

const JOINED: &str = "-join: {of: parts, each: _.data}";

/// The file whose parts hold these bytes, each after what `before` gives
/// for it.
fn file_with(all: &[&[u8]], before: &dyn Fn(usize) -> Vec<u8>) -> Vec<u8> {
    let each = all.iter().enumerate();
    let each = each.map(|(nth, part)| [&before(nth)[..], &[part.len() as u8], part].concat());
    let each: Vec<u8> = each.collect::<Vec<_>>().concat();
    [&[all.len() as u8], &each[..], &[9]].concat()
}

fn file(all: &[&[u8]]) -> Vec<u8> {
    file_with(all, &|_| Vec::new())
}

fn engines(library: &Library) -> Vec<(&'static str, Parser)> {
    let parser = |engine: Engine| (engine.name(), Parser::new(library, engine).unwrap());
    Engine::ALL.map(parser).into()
}

fn set(parser: &Parser, input: &[u8], path: &str, to: &str) -> Rewritten {
    let written = parser.edit(input, &[Edit::Set(path, to)]);
    written.unwrap_or_else(|why| panic!("{path}={to}: {why}"))
}

/// The fields that are told to have followed, by their paths.
fn told(parser: &Parser, written: &Rewritten) -> Vec<String> {
    let path = |field: &usize| parser.path_of(&written.fields, *field);
    written.followed.iter().map(path).collect()
}

fn refused(parser: &Parser, input: &[u8], path: &str, to: &str) -> String {
    let written = parser.edit(input, &[Edit::Set(path, to)]);
    written
        .map(|written| written.bytes)
        .unwrap_err()
        .to_string()
}

#[test]
fn what_is_read_among_joined_bytes_is_cut_again_over_the_elements() {
    let library = described("", &format!("{JOINED}, type: p"));
    let input = file(&[b"\x07wa", b"", b"rp and weft"]);
    let cases: [(&str, &str, [&[u8]; 3]); 5] = [
        // As many bytes: each element keeps its own.
        ("all.x", "8", [b"\x08wa", b"", b"rp and weft"]),
        ("all.s", "worn and weft", [b"\x07wo", b"", b"rn and weft"]),
        // More: the last one takes them.
        ("all.s", "warp and wefts", [b"\x07wa", b"", b"rp and wefts"]),
        // Fewer: each has as many as it had while there are some.
        ("all.s", "weft", [b"\x07we", b"", b"ft"]),
        ("all.s", "", [b"\x07", b"", b""]),
    ];
    for (engine, parser) in engines(&library) {
        for (path, to, parts) in &cases {
            let written = set(&parser, &input, path, to);
            assert_eq!(written.bytes, file(parts), "{engine}: {path}={to}");
            assert_eq!(written.recoded, [], "{engine}: {path}={to}");
        }
        // What an element holds is changed where it stands, as before.
        let written = set(&parser, &input, "parts[0].data", "0961");
        assert_eq!(
            written.bytes,
            file(&[b"\x09a", b"", b"rp and weft"]),
            "{engine}"
        );
        let values = parser.data(&written.bytes).unwrap().unwrap().json;
        assert!(
            values.contains(r#""all":{"x":9,"s":"arp and weft"}"#),
            "{values}"
        );
    }
}

#[test]
fn joined_bytes_under_layers_are_encoded_again_and_cut() {
    let library = described("", &format!("{JOINED}, -layers: [zlib], type: p"));
    let content = b"\x07warp and weft, warp and weft";
    let packed = under("zlib", content);
    let input = file(&[&packed[..5], &packed[5..9], &packed[9..]]);
    for (engine, parser) in engines(&library) {
        for (path, to, holds) in [
            ("all.x", "8", &b"\x08warp and weft, warp and weft"[..]),
            ("all.s", "weft", b"\x07weft"),
            (
                "all.s",
                "a longer weft than there was before",
                b"\x07a longer weft than there was before",
            ),
        ] {
            let written = set(&parser, &input, path, to);
            // The file is the parts of what these bytes encode to: the first
            // ones as long as they were.
            let packed = under("zlib", holds);
            let (first, second) = (5.min(packed.len()), 9.min(packed.len()));
            let parts = [&packed[..first], &packed[first..second], &packed[second..]];
            assert_eq!(written.bytes, file(&parts), "{engine}: {path}={to}");
            let mut decoded = Vec::new();
            decode_all(Codec::Zlib, &packed, 1 << 16, &mut decoded).unwrap();
            assert_eq!(decoded, holds, "{engine}");
        }
    }
}

#[test]
fn only_the_elements_that_are_joined_are_cut_again() {
    let part = "{id: kind, type: u1}, ";
    let instance = "-join: {of: parts, each: _.data, if: _.kind == 1}, type: p";
    let library = described(part, instance);
    let kinds = [1u8, 0, 1, 0];
    let file = |all: &[&[u8]]| file_with(all, &|nth| vec![kinds[nth]]);
    let input = file(&[b"\x07wa", b"other", b"rp", b"last"]);
    for (engine, parser) in engines(&library) {
        let values = parser.data(&input).unwrap().unwrap().json;
        assert!(values.contains(r#""all":{"x":7,"s":"warp"}"#), "{values}");
        // The last of those that are joined takes what is more.
        let written = set(&parser, &input, "all.s", "warp and weft");
        let longer = file(&[b"\x07wa", b"other", b"rp and weft", b"last"]);
        assert_eq!(written.bytes, longer, "{engine}");
        let written = set(&parser, &input, "all.s", "w");
        assert_eq!(
            written.bytes,
            file(&[b"\x07w", b"other", b"", b"last"]),
            "{engine}"
        );
    }
}

#[test]
fn what_follows_from_the_bytes_of_an_element_follows_when_they_are_cut_again() {
    // A byte after the parts is read where the first byte says, and each
    // part says how long it is.
    let library = library(&format!(
        "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: ofs, type: u1}}, \
         {{id: n, type: u1}}, {{id: parts, type: part, repeat: expr, repeat-expr: n}}], \
         instances: {{all: {{{JOINED}, type: p}}, last: {{pos: ofs, type: u1}}}}, \
         types: {{part: {{seq: [{{id: len, type: u1}}, {{id: data, size: len}}]}}, \
         p: {{seq: [{{id: x, type: u1}}, {{id: s, type: str, size-eos: true}}]}}}}}}"
    ));
    let input = b"\x09\x02\x03\x07wa\x02rp\x2a".to_vec();
    for (engine, parser) in engines(&library) {
        let values = parser.data(&input).unwrap().unwrap().json;
        assert!(values.contains(r#""all":{"x":7,"s":"warp"}"#), "{values}");
        assert!(values.contains(r#""last":42"#), "{values}");
        let written = set(&parser, &input, "all.s", "warp and weft");
        let longer = b"\x12\x02\x03\x07wa\x0brp and weft\x2a".to_vec();
        assert_eq!(written.bytes, longer, "{engine}");
        // The fields whose bytes are others are told, with what followed.
        let told = told(&parser, &written);
        assert_eq!(told, ["ofs", "parts[1].len", "parts[1].data"], "{engine}");
    }
}

#[test]
fn a_change_of_an_element_and_of_what_joins_it_is_a_change_of_the_same_bytes() {
    let library = described("", &format!("{JOINED}, type: p"));
    let input = file(&[b"\x07wa", b"", b"rp and weft"]);
    let refused = |parser: &Parser, both: &[Edit<'_>]| {
        let written = parser.edit(&input, both).map(|written| written.bytes);
        written.unwrap_err().to_string()
    };
    for (engine, parser) in engines(&library) {
        // The same bytes, said twice.
        let both = [
            Edit::Set("all.x", "8"),
            Edit::Set("parts[0].data", "087761"),
        ];
        let written = parser.edit(&input, &both).unwrap();
        let other = file(&[b"\x08wa", b"", b"rp and weft"]);
        assert_eq!(written.bytes, other, "{engine}");
        // Others: neither is taken.
        let both = [
            Edit::Set("all.x", "8"),
            Edit::Set("parts[0].data", "097761"),
        ];
        let said = "parts[0].data: its bytes are also those of another field";
        assert_eq!(refused(&parser, &both), said, "{engine}");
        // An element that the change of the other leaves as it was, too.
        let both = [
            Edit::Set("all.x", "8"),
            Edit::Set("parts[2].data", "00000000000000000000aa"),
        ];
        let said = "parts[2].data: its bytes are also those of another field";
        assert_eq!(refused(&parser, &both), said, "{engine}");
        // With no change of what joins them, the elements are changed as
        // any field is.
        let written = set(&parser, &input, "parts[2].data", "00");
        let other = file(&[b"\x07wa", b"", b"\x00"]);
        assert_eq!(written.bytes, other, "{engine}");
        // It was asked for: what follows from it is told, and what the
        // instance reads in it.
        let told = told(&parser, &written);
        assert_eq!(told, ["parts[2].len", "all.s"], "{engine}");
    }
}

#[test]
fn bytes_that_an_expression_works_out_are_not_cut_again() {
    let worked = "-join: {of: parts, each: '[65, 66].as<bytes>'}, size-eos: true";
    let library = described("", worked);
    let input = file(&[b"a", b"bc"]);
    let why = "all: it joins bytes that an expression works out of the elements: \
               they are no field, and are not written";
    for (engine, parser) in engines(&library) {
        let values = parser.data(&input).unwrap().unwrap().json;
        assert!(values.contains(r#""all":"41424142""#), "{engine}: {values}");
        assert_eq!(parser.write(&input, &[]).unwrap().bytes, input, "{engine}");
        assert_eq!(refused(&parser, &input, "all", "41424143"), why, "{engine}");
        // Another field is changed as before.
        let written = set(&parser, &input, "z", "1");
        assert_eq!(written.bytes[..input.len() - 1], input[..input.len() - 1]);
    }
}

#[test]
fn bytes_that_are_cut_from_a_field_are_not_cut_again() {
    let library = library(&format!(
        "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: n, type: u1}}, \
         {{id: parts, type: part, repeat: expr, repeat-expr: n}}], \
         instances: {{all: {{{JOINED}, size-eos: true}}}}, \
         types: {{part: {{seq: [{{id: data, size: 4, pad-right: 0x2e}}]}}}}}}"
    ));
    let input = b"\x02ab..cde.".to_vec();
    let why = "all: it joins bytes that are not those of a field as they stand in \
               the file: an end or a padding is cut from them";
    for (engine, parser) in engines(&library) {
        let values = parser.data(&input).unwrap().unwrap().json;
        assert!(
            values.contains(r#""all":"6162636465""#),
            "{engine}: {values}"
        );
        assert_eq!(
            refused(&parser, &input, "all", "6162636465ff"),
            why,
            "{engine}"
        );
    }
}

#[test]
fn with_no_element_to_hold_them_joined_bytes_are_refused() {
    let library = described("", &format!("{JOINED}, size-eos: true"));
    let input = file(&[]);
    let why = "all: it joins the bytes of no element: there is none to hold what it has now";
    for (engine, parser) in engines(&library) {
        let values = parser.data(&input).unwrap().unwrap().json;
        assert!(values.contains(r#""all":"""#), "{engine}: {values}");
        assert_eq!(refused(&parser, &input, "all", "41"), why, "{engine}");
    }
}

#[test]
fn a_file_is_made_from_its_values_by_the_bytes_of_its_elements() {
    for instance in [
        format!("{JOINED}, type: p"),
        format!("{JOINED}, -layers: [zlib], type: p"),
    ] {
        let library = described("", &instance);
        let content = b"\x07warp and weft, warp and weft";
        let held = match instance.contains("zlib") {
            true => under("zlib", content),
            false => content.to_vec(),
        };
        let input = file(&[&held[..5], &held[5..9], &held[9..]]);
        for (engine, parser) in engines(&library) {
            let values = parser.data(&input).unwrap().unwrap().json;
            assert!(values.contains(r#""all":{"x":7,"#), "{engine}: {values}");
            let given = given::values(&values).unwrap();
            let made = parser.make(&given.values).unwrap();
            assert_eq!(made.bytes, input, "{engine}: {instance}");
            assert_eq!(parser.wrote().gave_up.len(), 0, "{engine}");
            // It may be left out: it says nothing that the elements do not.
            let (without, _) = values.split_once(r#","all":"#).unwrap();
            let given = given::values(&format!("{without}}}")).unwrap();
            let made = parser.make(&given.values).unwrap();
            assert_eq!(made.bytes, input, "{engine}: {instance}");
            // What is given of the instance is what its elements hold, or
            // the file is not made.
            let other = values.replace(r#""all":{"x":7,"#, r#""all":{"x":8,"#);
            let given = given::values(&other).unwrap();
            let why = parser.make(&given.values).unwrap_err().to_string();
            let said = "all.x: 8 is given, and 7 follows from the rest";
            assert_eq!(why, said, "{engine}: {instance}");
        }
    }
}

#[test]
fn elements_whose_bytes_are_decoded_are_encoded_again_when_they_are_cut() {
    // The bytes of each part are those of the file with a mask.
    let library = library(&format!(
        "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: n, type: u1}}, \
         {{id: parts, type: part, repeat: expr, repeat-expr: n}}], \
         instances: {{all: {{{JOINED}, type: p}}}}, \
         types: {{part: {{seq: [{{id: len, type: u1}}, \
         {{id: data, size: len, process: xor(0x20)}}]}}, \
         p: {{seq: [{{id: x, type: u1}}, {{id: s, type: str, size-eos: true}}]}}}}}}"
    ));
    let masked = |all: &[&[u8]]| -> Vec<u8> {
        let each = all.iter().map(|part| {
            let bytes = part.iter().map(|byte| byte ^ 0x20);
            [vec![part.len() as u8], bytes.collect()].concat()
        });
        [vec![all.len() as u8], each.collect::<Vec<_>>().concat()].concat()
    };
    let input = masked(&[b"\x07wa", b"rp"]);
    for (engine, parser) in engines(&library) {
        let values = parser.data(&input).unwrap().unwrap().json;
        assert!(values.contains(r#""all":{"x":7,"s":"warp"}"#), "{values}");
        let written = set(&parser, &input, "all.s", "weft and warp");
        let other = masked(&[b"\x07we", b"ft and warp"]);
        assert_eq!(written.bytes, other, "{engine}");
    }
}

/// What changes together, as [`set`] does one thing.
fn edit(parser: &Parser, input: &[u8], edits: &[Edit<'_>]) -> Rewritten {
    let written = parser.edit(input, edits);
    written.unwrap_or_else(|why| panic!("{edits:?}: {why}"))
}

fn comes(values: &str) -> Comes {
    let is = given::values(values).unwrap().values;
    let left = Default::default();
    Comes { is, left }
}

fn values(parser: &Parser, file: &[u8]) -> String {
    parser.data(file).unwrap().unwrap().json
}

/// The parts that the cases below join: each has a kind before its length.
const KINDS: [u8; 5] = [1, 2, 1, 1, 2];

fn of_kinds(all: &[&[u8]]) -> Vec<u8> {
    file_with(all, &|nth| vec![KINDS[nth]])
}

const FIVE: [&[u8]; 5] = [b"ab", b"X", b"", b"cde", b"YZ"];

fn kinds(instance: &str) -> Library {
    described("{id: kind, type: u1}, ", instance)
}

#[test]
fn the_list_may_be_named_by_the_structure_that_holds_it() {
    let library = kinds("-join: {of: _root.parts, each: _.data}, type: str");
    for (engine, parser) in engines(&library) {
        let written = set(&parser, &of_kinds(&FIVE), "all", "ABXcdeYZ");
        let other = of_kinds(&[b"AB", b"X", b"", b"cde", b"YZ"]);
        assert_eq!(written.bytes, other, "{engine}");
    }
}

#[test]
fn what_reads_a_part_of_the_joined_bytes_changes_that_part_only() {
    // What the instance is, what is changed in it, and what the parts are
    // then: the bytes before it, and those after it, are what they were.
    let cases: [(&str, &str, &str, [&[u8]; 5]); 6] = [
        (
            "pos: 1, type: u2",
            "all",
            "0x4241",
            [b"aA", b"B", b"", b"cde", b"YZ"],
        ),
        (
            "pos: n - 3, type: u2be",
            "all",
            "0x4142",
            [b"ab", b"A", b"", b"Bde", b"YZ"],
        ),
        (
            "size: 2, type: u1, repeat: eos",
            "all[1]",
            "65",
            [b"ab", b"A", b"", b"cde", b"YZ"],
        ),
        (
            "pos: 1, size: 3, type: str",
            "all",
            "BxC",
            [b"aB", b"x", b"", b"Cde", b"YZ"],
        ),
        (
            "size: 4, process: xor(1), type: str",
            "all",
            "@@@@",
            [b"AA", b"A", b"", b"Ade", b"YZ"],
        ),
        (
            "terminator: 0x64, type: str",
            "all",
            "abXy",
            [b"ab", b"X", b"", b"yde", b"YZ"],
        ),
    ];
    for (keys, path, to, parts) in cases {
        let library = kinds(&format!("{JOINED}, {keys}"));
        for (engine, parser) in engines(&library) {
            let written = set(&parser, &of_kinds(&FIVE), path, to);
            assert_eq!(written.bytes, of_kinds(&parts), "{engine}: {keys}");
        }
    }
}

#[test]
fn a_size_that_the_description_says_is_that_of_what_is_joined_too() {
    let input = of_kinds(&FIVE);
    for keys in ["size: 3, type: str", "pos: 1, size: 3, type: str"] {
        let library = kinds(&format!("{JOINED}, {keys}"));
        for (engine, parser) in engines(&library) {
            let why = "all would take 4 bytes, and its size is 3: no field of the file says it";
            assert_eq!(refused(&parser, &input, "all", "BXCD"), why, "{engine}");
        }
    }
    // What another field says follows, or is refused when it says something
    // else too.
    let library = kinds(&format!("{JOINED}, pos: 1, size: n - 2, type: str"));
    let why = "n is asked to be 5 by the number of elements of parts, and to be something else";
    for (engine, parser) in engines(&library) {
        let said = refused(&parser, &input, "all", "BXCD");
        assert_eq!(said, why, "{engine}");
    }
    let library = described("", &format!("{JOINED}, size: z, type: str"));
    let input = file(&[b"abc", b"defghijkl"]);
    for (engine, parser) in engines(&library) {
        assert!(values(&parser, &input).ends_with(r#""all":"abcdefghi"}"#));
        let written = set(&parser, &input, "all", "ABCDEFGHIJ");
        let mut other = file(&[b"ABC", b"DEFGHIJjkl"]);
        *other.last_mut().unwrap() = 10;
        assert_eq!(written.bytes, other, "{engine}");
        let follow = ["parts[0].data", "parts[1].len", "parts[1].data", "z"];
        assert_eq!(told(&parser, &written), follow, "{engine}");
    }
}

#[test]
fn a_position_that_moves_is_told_and_not_with_other_bytes_there() {
    let library = library(&format!(
        "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: from, type: u1}}, \
         {{id: parts, type: part, repeat: eos}}], \
         instances: {{all: {{{JOINED}, pos: from, size: 2, type: str}}}}, \
         types: {{part: {{seq: [{{id: len, type: u1}}, {{id: data, size: len}}]}}}}}}"
    ));
    let input = b"\x01\x03abc\x02de";
    for (engine, parser) in engines(&library) {
        let written = set(&parser, input, "from", "2");
        assert_eq!(written.bytes, b"\x02\x03abc\x02de", "{engine}");
        assert!(values(&parser, &written.bytes).ends_with(r#""all":"cd"}"#));
        assert_eq!(told(&parser, &written), ["all"], "{engine}");
        // The bytes would be put where it was.
        let both = [Edit::Set("from", "2"), Edit::Set("all", "XY")];
        let why = parser.edit(input, &both).map(|written| written.bytes);
        let said = "with these values the file would be read otherwise, from all on";
        assert_eq!(why.unwrap_err().to_string(), said, "{engine}");
    }
}

#[test]
fn an_instance_is_what_its_elements_become() {
    let one = "-join: {of: parts, each: _.data, if: _.kind == 1}, type: str";
    let library = kinds(one);
    let input = of_kinds(&FIVE);
    let come = comes(r#"{"kind":1,"len":1,"data":"41"}"#);
    let cases: [(&[Edit<'_>], &str, &[&str]); 6] = [
        // One more is joined, or one less.
        (&[Edit::Set("parts[1].kind", "1")], "abXcde", &["all"]),
        (&[Edit::Set("parts[0].kind", "2")], "cde", &["all"]),
        (&[Edit::Add("parts[1]", &come)], "abAcde", &["n", "all"]),
        (&[Edit::Remove("parts[3]")], "ab", &["n", "all"]),
        // One that had no byte.
        (&[Edit::Remove("parts[2]")], "abcde", &["n"]),
        // Its bytes.
        (
            &[Edit::Set("parts[0].data", "414243")],
            "ABCcde",
            &["parts[0].len", "all"],
        ),
    ];
    for (engine, parser) in engines(&library) {
        for (edits, all, follow) in &cases {
            let written = edit(&parser, &input, edits);
            let values = values(&parser, &written.bytes);
            assert!(
                values.ends_with(&format!(r#""all":"{all}"}}"#)),
                "{edits:?}: {values}"
            );
            assert_eq!(told(&parser, &written), *follow, "{engine}: {edits:?}");
        }
        // What it reads is not changed with that: its bytes are of others.
        let why = "all: the elements that it joins are others now: what it reads in them is \
                   not changed at the same time";
        let all = Edit::Set("all", "ABcde");
        let kind = |nth: &'static str, to| Edit::Set(nth, to);
        for others in [
            &[kind("parts[1].kind", "1"), all][..],
            &[Edit::Add("parts[1]", &come), all],
            &[Edit::Remove("parts[3]"), all],
            // As many bytes of others.
            &[kind("parts[0].kind", "2"), kind("parts[4].kind", "1"), all],
        ] {
            let written = parser.edit(&input, others).map(|written| written.bytes);
            assert_eq!(
                written.unwrap_err().to_string(),
                why,
                "{engine}: {others:?}"
            );
        }
        // It is when they hold the same bytes.
        let written = edit(&parser, &input, &[Edit::Remove("parts[2]"), all]);
        let values = values(&parser, &written.bytes);
        assert!(values.ends_with(r#""all":"ABcde"}"#), "{engine}: {values}");
    }
}

#[test]
fn what_is_read_in_an_instance_may_have_other_fields() {
    let library = library(&format!(
        "{{meta: {{id: t, bit-endian: be}}, seq: [{{id: n, type: u1}}, \
         {{id: parts, type: part, repeat: expr, repeat-expr: n}}], \
         instances: {{pairs: {{{JOINED}, size: 2, type: pair, repeat: eos}}, \
          bits: {{{JOINED}, type: bits}}}}, \
         types: {{part: {{seq: [{{id: len, type: u1}}, {{id: data, size: len}}]}}, \
          pair: {{seq: [{{id: a, type: u1}}, {{id: b, type: u1}}]}}, \
          bits: {{seq: [{{id: high, type: b4}}, {{id: low, type: b4}}, \
           {{id: rest, size-eos: true}}]}}}}}}"
    ));
    let input = file(&[b"ab", b"cd"]);
    let input = &input[..input.len() - 1];
    for (engine, parser) in engines(&library) {
        // As many fields: those that are others are told.
        let written = set(&parser, input, "parts[0].data", "7162");
        let follow = ["pairs[0].a", "bits.high"];
        assert_eq!(told(&parser, &written), follow, "{engine}");
        // More of them.
        let written = set(&parser, input, "parts[0].data", "71626364");
        let values = values(&parser, &written.bytes);
        let pairs = r#""pairs":[{"a":113,"b":98},{"a":99,"b":100},{"a":99,"b":100}]"#;
        assert!(values.contains(pairs), "{engine}: {values}");
        let follow = ["parts[0].len", "pairs", "bits.high", "bits.rest"];
        assert_eq!(told(&parser, &written), follow, "{engine}");
        // One that is changed there, and another instance that joins the
        // same bytes.
        let written = set(&parser, input, "pairs[1].b", "101");
        assert_eq!(written.bytes, b"\x02\x02ab\x02ce", "{engine}");
        let follow = ["parts[1].data", "bits.rest"];
        assert_eq!(told(&parser, &written), follow, "{engine}");
        // Elements of an instance are bytes of others.
        let why = parser.edit(input, &[Edit::Remove("pairs[1]")]);
        let why = why.map(|written| written.bytes).unwrap_err().to_string();
        let said = "parts[1].data: its bytes are also those of another field";
        assert_eq!(why, said, "{engine}");
    }
}

#[test]
fn an_element_that_joins_others_comes_and_goes_with_them() {
    let library = library(&format!(
        "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [\
         {{id: rows, type: row, repeat: until, repeat-until: _.n == 1}}, {{id: z, type: u1}}], \
         types: {{row: {{seq: [{{id: n, type: u1}}, \
           {{id: parts, type: part, repeat: expr, repeat-expr: n}}], \
           instances: {{all: {{{JOINED}, -layers: [hex], type: str}}}}}}, \
          part: {{seq: [{{id: len, type: u1}}, {{id: data, size: len}}]}}}}}}"
    ));
    let input = b"\x02\x0261\x0262\x01\x046364\x09".to_vec();
    let row = r#"{"n":2,"parts":[{"len":2,"data":"3431"},{"len":2,"data":"3432"}]"#;
    let more = b"\x02\x0241\x0242";
    for (engine, parser) in engines(&library) {
        let first = values(&parser, &input);
        assert!(first.contains(r#""all":"ab""#), "{engine}: {first}");
        let written = edit(&parser, &input, &[Edit::Remove("rows[0]")]);
        assert_eq!(written.bytes, input[7..], "{engine}");
        // What it joins may be given with it, or not.
        for all in ["", r#","all":"AB""#] {
            let come = comes(&format!("{row}{all}}}"));
            let written = edit(&parser, &input, &[Edit::Add("rows[0]", &come)]);
            assert_eq!(written.bytes, [more, &input[..]].concat(), "{engine}");
            let written = edit(&parser, &input, &[Edit::Put("rows[0]", &come)]);
            assert_eq!(written.bytes, [more, &input[7..]].concat(), "{engine}");
        }
        // It is held to what comes with it.
        let come = comes(&format!(r#"{row},"all":"AC"}}"#));
        let why = parser.edit(&input, &[Edit::Add("rows[0]", &come)]);
        let why = why.map(|written| written.bytes).unwrap_err().to_string();
        assert_eq!(
            why,
            "rows[0].all: AC is given, and AB follows from the rest"
        );
        // Another one is changed as before, with one that goes.
        let both = [Edit::Remove("rows[0]"), Edit::Set("rows[1].all", "cde")];
        let written = edit(&parser, &input, &both);
        assert_eq!(written.bytes, b"\x01\x06636465\x09", "{engine}");
    }
}

#[test]
fn what_is_joined_may_join_others_and_say_a_size() {
    let library = library(&format!(
        "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: n, type: u1}}, \
         {{id: parts, type: part, repeat: expr, repeat-expr: n}}, {{id: rest, size: all.x}}], \
         instances: {{all: {{{JOINED}, type: inner}}}}, \
         types: {{part: {{seq: [{{id: len, type: u1}}, {{id: data, size: len}}]}}, \
          inner: {{seq: [{{id: x, type: u1}}, {{id: parts, type: part, repeat: eos}}], \
           instances: {{all: {{{JOINED}, type: str}}}}}}}}}}"
    ));
    // The bytes of the outer parts are `3, [2, ab], [3, cde]`.
    let input = b"\x02\x04\x03\x02ab\x04\x03cde\x01\x02\x03";
    for (engine, parser) in engines(&library) {
        let written = set(&parser, input, "all.all", "ABcdef");
        let other = b"\x02\x04\x03\x02AB\x05\x04cdef\x01\x02\x03";
        assert_eq!(written.bytes, other, "{engine}");
        let follow = [
            "parts[0].data",
            "parts[1].len",
            "parts[1].data",
            "all.parts[0].data",
            "all.parts[1].len",
            "all.parts[1].data",
        ];
        assert_eq!(told(&parser, &written), follow, "{engine}");
        // The other way: those that are in are told as they are.
        let written = set(&parser, input, "parts[0].data", "03024142");
        let follow = ["all.parts[0].data", "all.all"];
        assert_eq!(told(&parser, &written), follow, "{engine}");
        // A size that it says follows too, down to the element.
        let written = set(&parser, input, "rest", "0102");
        let other = b"\x02\x04\x02\x02ab\x04\x03cde\x01\x02";
        assert_eq!(written.bytes, other, "{engine}");
        let follow = ["parts[0].data", "all.x"];
        assert_eq!(told(&parser, &written), follow, "{engine}");
    }
}

#[test]
fn a_checksum_of_what_is_joined_follows() {
    let keys = ["type: str", "size-eos: true", "-layers: [hex], type: str"];
    for keys in keys {
        let library = library(&format!(
            "{{meta: {{id: t, endian: be, encoding: ASCII}}, seq: [\
             {{id: crc, type: u4, -relation: {{checksum: crc32, field: all}}}}, \
             {{id: parts, type: part, repeat: eos}}], instances: {{all: {{{JOINED}, {keys}}}}}, \
             types: {{part: {{seq: [{{id: len, type: u1}}, {{id: data, size: len}}]}}}}}}"
        ));
        let file = |parts: [&[u8]; 2]| {
            let crc = crc32(&parts.concat());
            let part = |part: &[u8]| [&[part.len() as u8], part].concat();
            [crc.to_vec(), part(parts[0]), part(parts[1])].concat()
        };
        let input = file([b"6162", b"63"]);
        let (all, longer) = match keys {
            "size-eos: true" => ("363136323634", b"6162"),
            "type: str" => ("616264", b"6162"),
            _ => ("abd", b"6162"),
        };
        for (engine, parser) in engines(&library) {
            let fields = parser.fields(&input).unwrap().unwrap();
            assert_eq!(parser.unheld(&input, &fields).unwrap(), [], "{engine}");
            let written = set(&parser, &input, "all", all);
            assert_eq!(written.bytes, file([longer, b"64"]), "{engine}: {keys}");
            assert_eq!(
                told(&parser, &written),
                ["crc", "parts[1].data"],
                "{engine}"
            );
            // The elements by themselves, when it is known what is then read.
            let change = parser.edit(&input, &[Edit::Set("parts[1].data", "363463")]);
            match (keys.contains("hex"), change) {
                (false, written) => {
                    let written = written.unwrap();
                    assert_eq!(written.bytes, file([b"6162", b"64c"]), "{engine}: {keys}");
                    let follow = ["crc", "parts[1].len", "all"];
                    assert_eq!(told(&parser, &written), follow, "{engine}");
                }
                (true, refused) => {
                    let why = refused.map(|written| written.bytes).unwrap_err();
                    let said = "with these values the file would be read otherwise, from all on";
                    assert_eq!(why.to_string(), said, "{engine}");
                }
            }
        }
    }
}

fn crc32(bytes: &[u8]) -> [u8; 4] {
    match sum(Algorithm::Crc32, bytes) {
        Sum::Number(crc) => (crc as u32).to_be_bytes(),
        _ => unreachable!("it is a number"),
    }
}

#[test]
fn elements_that_a_process_decodes_from_no_byte_are_cut_over_too() {
    let library = library(&format!(
        "{{meta: {{id: t, endian: le, encoding: ASCII}}, seq: [{{id: n, type: u1}}, \
         {{id: parts, type: part, repeat: expr, repeat-expr: n}}], \
         instances: {{all: {{{JOINED}, type: str}}}}, \
         types: {{part: {{seq: [{{id: len, type: u1}}, \
          {{id: data, size: len, process: xor(0x20)}}]}}}}}}"
    ));
    for (engine, parser) in engines(&library) {
        let written = set(&parser, b"\x02\x02AB\x00", "all", "xyz");
        assert_eq!(written.bytes, b"\x02\x02XY\x01Z", "{engine}");
        let written = set(&parser, b"\x02\x00\x02AB", "all", "xyz");
        assert_eq!(written.bytes, b"\x02\x00\x03XYZ", "{engine}");
    }
}

const PNG: &str = "{meta: {id: png, endian: be}, seq: [\
     {id: magic, contents: [0x89, PNG, 13, 10, 26, 10]}, \
     {id: chunks, type: chunk, repeat: until, repeat-until: '_.type == \"IEND\"'}], \
    instances: {image: {\
     -join: {of: chunks, each: _.body, if: '_.type == \"IDAT\"'}, -layers: [zlib], type: image}}, \
    types: {\
     chunk: {seq: [{id: len, type: u4}, {id: type, size: 4, type: str, encoding: ASCII}, \
      {id: body, size: len}, {id: crc, type: u4, -relation: {checksum: crc32, first: type, last: body}}]}, \
     image: {seq: [{id: lines, type: line, repeat: eos}]}, \
     line: {seq: [{id: filter, type: u1}, {id: samples, size: '3 * _root.chunks[0].body[3]'}]}}}";

/// The image of a real PNG whose compressed data are cut over chunks: a
/// sample is changed, and each chunk says its new length and checksum.
#[test]
fn a_sample_of_a_png_is_changed_over_its_chunks() {
    let whole = sample("tiny.png");
    let at = |tag: &[u8]| whole.windows(4).position(|four| four == tag).unwrap() - 4;
    let (start, end) = (at(b"IDAT"), at(b"IEND"));
    let data = &whole[start + 8..end - 4];
    let chunk = |tag: &[u8], body: &[u8]| {
        let said = [tag, body].concat();
        [&(body.len() as u32).to_be_bytes()[..], &said, &crc32(&said)].concat()
    };
    let file = |bodies: &[&[u8]]| {
        let mut file = whole[..start].to_vec();
        for (nth, body) in bodies.iter().enumerate() {
            file.extend(chunk(b"IDAT", body));
            if nth == 0 {
                file.extend(chunk(b"tEXt", b"between them"));
            }
        }
        [file, whole[end..].to_vec()].concat()
    };
    let input = file(&[&data[..7], &data[7..10], &data[10..]]);
    let library = library(PNG);
    let mut lines = Vec::new();
    decode_all(Codec::Zlib, data, 1 << 16, &mut lines).unwrap();
    lines[1..10].copy_from_slice(&[255, 0, 1, 254, 2, 3, 253, 4, 5]);
    for (engine, parser) in engines(&library) {
        let samples = "image.lines[0].samples";
        let written = set(&parser, &input, samples, "ff0001fe0203fd0405");
        // The bytes of the chunks are what the lines are compressed to, the
        // first ones as long as they were.
        let fields = parser.fields(&written.bytes).unwrap().unwrap();
        assert_eq!(
            parser.unheld(&written.bytes, &fields).unwrap(),
            [],
            "{engine}"
        );
        let body = |tag: &[u8]| {
            let all = written.bytes.windows(4).enumerate();
            let all = all.filter(|(_, four)| *four == tag).map(|(at, _)| {
                let long = written.bytes[at - 4..at].try_into().unwrap();
                &written.bytes[at + 4..at + 4 + u32::from_be_bytes(long) as usize]
            });
            all.collect::<Vec<_>>()
        };
        let bodies = body(b"IDAT");
        assert_eq!(written.bytes, file(&bodies), "{engine}");
        let long: Vec<usize> = bodies.iter().map(|body| body.len()).collect();
        assert_eq!(long[..2], [7, 3], "{engine}");
        let mut again = Vec::new();
        decode_all(Codec::Zlib, &bodies.concat(), 1 << 16, &mut again).unwrap();
        assert_eq!(again, lines, "{engine}");
        let told = told(&parser, &written);
        let of = |nth: usize| [format!("chunks[{nth}].body"), format!("chunks[{nth}].crc")];
        for path in of(1).iter().chain(&of(3)).chain(&of(4)) {
            let nth = [1, 3, 4]
                .iter()
                .position(|nth| path.contains(&format!("[{nth}]")));
            let old = [&data[..7], &data[7..10], &data[10..]][nth.unwrap()];
            let is_other = bodies[nth.unwrap()] != old;
            assert_eq!(told.contains(path), is_other, "{engine}: {path} {told:?}");
        }
        // Both files are made from their values.
        for file in [&input, &written.bytes] {
            let given = given::values(&values(&parser, file)).unwrap();
            assert_eq!(parser.make(&given.values).unwrap().bytes, *file, "{engine}");
        }
    }
}

/// What is asked of an instance is found there again: neither at another
/// place among the same bytes, nor in other bytes at the same place.
#[test]
fn what_was_asked_is_held_against_what_is_read_again() {
    let types =
        "types: {part: {seq: [{id: k, type: u1}, {id: len, type: u1}, {id: data, size: len}]}}";
    let of = |instance: &str| {
        library(&format!(
            "{{meta: {{id: t, encoding: ASCII}}, seq: [{{id: from, type: u1}}, \
             {{id: parts, type: part, repeat: eos}}], instances: {{all: {{{instance}}}}}, {types}}}"
        ))
    };
    let said = "with these values the file would be read otherwise, from all on";
    // It is read from another place on, and up to the same end.
    let moved = of(&format!("{JOINED}, pos: from, size-eos: true"));
    let input = b"\x01\x01\x03abc\x02\x02de";
    let edits = [Edit::Set("from", "2"), Edit::Set("all", "42434445")];
    for (engine, parser) in engines(&moved) {
        assert!(values(&parser, input).ends_with(r#""all":"62636465"}"#));
        let why = parser.edit(input, &edits).map(|written| written.bytes);
        assert_eq!(why.unwrap_err().to_string(), said, "{engine}");
    }
    // Its own bytes say of an element whether it is joined.
    let other = of("-join: {of: parts, each: _.data, if: '_.data[0] == _.k'}, type: str");
    let input = b"\0\x31\x021a\x33\x022b";
    for (engine, parser) in engines(&other) {
        let first = values(&parser, input);
        assert!(first.ends_with(r#""all":"1a"}"#), "{first}");
        let written = set(&parser, input, "all", "1c");
        assert_eq!(written.bytes, b"\0\x31\x021c\x33\x022b", "{engine}");
        let edits = [Edit::Set("all", "2c")];
        let why = parser.edit(input, &edits).map(|written| written.bytes);
        let said = "all: the elements that it joins are others now: what it reads in them is \
                    not changed at the same time";
        assert_eq!(why.unwrap_err().to_string(), said, "{engine}");
    }
}

/// The elements that are read in an instance under a layer are in bytes of
/// their own: they come and go as any others.
#[test]
fn elements_read_under_the_layer_of_an_instance_come_and_go() {
    let library = kinds("-join: {of: parts, each: _.data}, -layers: [hex], type: list");
    let input = of_kinds(&[b"01", b"0", b"", b"203", b""]);
    for (engine, parser) in engines(&library) {
        assert!(values(&parser, &input).ends_with(r#""all":{"of":[1,2,3]}}"#));
        for (change, parts) in [
            (
                Edit::Remove("all.of[1]"),
                [&b"01"[..], b"0", b"", b"3", b""],
            ),
            (
                Edit::Add("all.of[1]", &comes("9")),
                [b"01", b"0", b"", b"902", b"03"],
            ),
        ] {
            let written = edit(&parser, &input, &[change]);
            assert_eq!(written.bytes, of_kinds(&parts), "{engine}: {change:?}");
        }
    }
}

/// An instance that holds more or fewer elements once a part is another is
/// told as a whole: what it holds stands elsewhere among its fields.
#[test]
fn an_instance_that_holds_other_fields_is_told_as_a_whole() {
    let library = library(&format!(
        "{{meta: {{id: t}}, seq: [{{id: parts, type: part, repeat: eos}}], \
         instances: {{all: {{{JOINED}, type: list}}}}, \
         types: {{part: {{seq: [{{id: len, type: u1}}, {{id: data, size: len}}]}}, \
          list: {{seq: [{{id: n, type: u1}}, \
           {{id: items, type: one, repeat: expr, repeat-expr: n}}, {{id: tail, type: u1}}]}}, \
          one: {{seq: [{{id: v, type: u1}}]}}}}}}"
    ));
    let input = b"\x02\x02\x01\x02\x02\x05";
    for (engine, parser) in engines(&library) {
        assert!(
            values(&parser, input)
                .ends_with(r#""all":{"n":2,"items":[{"v":1},{"v":2}],"tail":5}}"#)
        );
        let tail = set(&parser, input, "parts[1].data", "0206");
        assert_eq!(told(&parser, &tail), ["all.tail"], "{engine}");
        let edits = [
            Edit::Set("parts[0].data", "0101"),
            Edit::Set("parts[1].data", "0206"),
        ];
        let written = edit(&parser, input, &edits);
        assert_eq!(written.bytes, b"\x02\x01\x01\x02\x02\x06", "{engine}");
        let values = values(&parser, &written.bytes);
        assert!(
            values.ends_with(r#""all":{"n":1,"items":[{"v":1}],"tail":2}}"#),
            "{values}"
        );
        assert_eq!(told(&parser, &written), ["all"], "{engine}");
    }
}
