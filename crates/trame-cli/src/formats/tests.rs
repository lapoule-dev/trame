//! What a parser of a pack reads is what one of the description reads, and it
//! lowers and compiles nothing.

use std::cell::Cell;

use trame_core::model::Library;
use trame_ksy::import::import;
use trame_testing::command::directory;
use trame_testing::descriptions::{description, file};
use trame_testing::drawn::drawn;
use trame_testing::tag;

use super::make::{Directory, Made, Source, make, pack, syntaxes};
use super::*;
use crate::Relations;

fn library(source: &str) -> Library {
    Library::alone(import(source).unwrap_or_else(|error| panic!("{error}\n{source}")))
}

fn source(name: &str, library: Library) -> Source {
    Source {
        name: name.into(),
        licence: "MIT".into(),
        notices: Vec::new(),
        source: format!("somewhere/{name}.ksy"),
        library,
    }
}

fn formats(made: &Made) -> Formats {
    Formats::of(made.bytes.clone().leak()).unwrap()
}

/// Each of these files as a description, in a directory of its own.
fn made(test: &str, files: &[(&str, &str)]) -> Result<Made, String> {
    let path = directory(test, files);
    let source = "https://example.org/".into();
    make(&[Directory { path, source }])
}

/// All that a parser compiles was in the pack: what reads the fields, what
/// checks, what checks a file that is too deep for that, and what makes a file
/// from its values.
fn compiled_nothing(parser: &Parser) -> bool {
    parser.marks();
    parser.bare();
    let library = parser.described().unwrap();
    let writes = parser
        .scribe
        .code(library, &parser.lowered, &crate::Put::Null);
    assert!(writes.is_some());
    let counts = parser.units.counts();
    counts.compiled == 0 && counts.taken > 0
}

#[tag(drawn, slow)]
#[test]
fn a_description_drawn_reads_the_same_from_a_pack() {
    let (all, read) = (Cell::new(0), Cell::new(0));
    drawn(150, 800, |choices| {
        let inputs = [(); 3].map(|()| file(choices, 80));
        let text = description(choices);
        all.set(all.get() + 1);
        let library = library(&text);
        let Ok(here) = Parser::new(&library, Engine::Compiled) else {
            return;
        };
        let formats = formats(&pack(vec![source("drawn", library)]).unwrap());
        for engine in [Engine::Compiled, Engine::Reference] {
            let known = formats.parser("drawn", engine).unwrap();
            for input in &inputs {
                let said = |parser: &Parser| {
                    let (data, checked) = (parser.data(input), parser.check_told(input));
                    let why = parser.explain(input).map(|why| why.map(|why| why.lines()));
                    (data, checked, why)
                };
                assert_eq!(said(&known), said(&here), "{input:?}\n{text}");
            }
            assert_eq!(known.unread(), here.unread());
            assert_eq!(known.compiled(), engine == Engine::Compiled);
            assert!(engine == Engine::Reference || compiled_nothing(&known));
        }
        read.set(read.get() + 1);
    });
    assert!(read.get() * 10 > all.get() * 7, "{read:?} of {all:?}");
}

#[test]
fn a_syntax_is_a_format() {
    let formats = formats(&pack(syntaxes().into()).unwrap());
    let read = |name: &str, input: &[u8]| {
        let parser = formats.parser(name, Engine::Compiled).unwrap();
        let data = parser.parse(input).unwrap().expect("a match").1;
        assert!(compiled_nothing(&parser), "{name}");
        data
    };
    let names: Vec<&str> = formats.list().iter().map(|one| &one.name[..]).collect();
    assert_eq!(names, ["json", "lines", "yaml"]);
    assert_eq!(read("json", br#"{"a": [1, true]}"#), r#"{"a":[1,true]}"#);
    assert_eq!(read("yaml", b"a: 1\nb: two\n"), r#"{"a":1,"b":"two"}"#);
    assert!(read("lines", b"one\ntwo\n").contains("two"));
    let ours = &formats.list()[0];
    assert_eq!(ours.licence, "MIT");
}

const NUMBER: &str = "meta: {id: number, license: MIT}\nseq: [{id: a, type: u1}]";

#[test]
fn a_directory_gives_what_may_be_carried_and_reads_by_itself() {
    let importing = |licence: &str, import: &str| {
        let import = format!("imports: [{import}]");
        format!("meta: {{id: t, license: {licence}, {import}}}\nseq: [{{id: n, type: number}}]")
    };
    let gnu = NUMBER.replace("MIT", "GPL-3.0-or-later");
    let files = [
        ("top.ksy", NUMBER.replace("number", "top")),
        ("in/side/number.ksy", NUMBER.into()),
        ("in/both.ksy", importing("CC0-1.0", "side/number")),
        ("in/absolute.ksy", importing("MIT", "/in/side/number")),
        ("gnu/number.ksy", gnu.clone()),
        ("gnu/imports.ksy", importing("MIT", "number")),
        ("gnu/lesser.ksy", NUMBER.replace("MIT", "LGPL-2.1")),
        (
            "gnu/one_of.ksy",
            NUMBER.replace("MIT", "MIT OR GPL-2.0-only"),
        ),
        (
            "gnu/documentation.ksy",
            NUMBER.replace("MIT", "GFDL-1.3-or-later"),
        ),
        ("none.ksy", NUMBER.replace(", license: MIT", "")),
        ("unheard.ksy", NUMBER.replace("MIT", "Some-Terms")),
        ("own.ksy", NUMBER.replace("MIT", "LicenseRef-Own")),
        ("wrong.ksy", NUMBER.replace("u1", "nowhere")),
        (
            "given.ksy",
            format!("{NUMBER}\nparams: [{{id: p, type: u1}}]"),
        ),
        (
            "decoded.ksy",
            NUMBER.replace("type: u1", "size: 1, process: my.own"),
        ),
        (
            "not_yet.ksy",
            NUMBER.replace(
                "type: u1}",
                "type: str, size: 1, encoding: KOI8-U}, {id: z, size: a.to_i}",
            ),
        ),
        ("read.me", "nothing to read here".into()),
    ];
    let files = files.each_ref().map(|(name, text)| (*name, &text[..]));
    let made = made("formats_directory", &files).unwrap();
    let formats = formats(&made);
    let list: Vec<[&str; 3]> = (formats.list().iter())
        .map(|one| [&one.name[..], &one.licence, &one.source])
        .filter(|[name, ..]| !["json", "lines", "parquet/thrift_compact", "yaml"].contains(name))
        .collect();
    let expected = [
        ["in/absolute", "MIT", "https://example.org/in/absolute.ksy"],
        [
            "in/both",
            "CC0-1.0 AND MIT",
            "https://example.org/in/both.ksy",
        ],
        [
            "in/side/number",
            "MIT",
            "https://example.org/in/side/number.ksy",
        ],
        ["top", "MIT", "https://example.org/top.ksy"],
    ];
    assert_eq!(list, expected);
    let why = |name: &str| {
        let found = made.left_out.iter().find(|(one, _)| one == name);
        &found.unwrap_or_else(|| panic!("{name} is not left out")).1[..]
    };
    assert_eq!(made.left_out.len(), 12);
    for name in ["number", "imports"] {
        let why = why(&format!("gnu/{name}"));
        assert_eq!(why, "its licence: GPL-3.0-or-later");
    }
    assert_eq!(why("gnu/lesser"), "its licence: LGPL-2.1");
    assert_eq!(why("gnu/one_of"), "its licence: MIT OR GPL-2.0-only");
    assert_eq!(why("gnu/documentation"), "its licence: GFDL-1.3-or-later");
    assert_eq!(why("none"), "no licence is stated");
    for (name, licence) in [("unheard", "Some-Terms"), ("own", "LicenseRef-Own")] {
        let said = format!("its licence is not one of SPDX: {licence}");
        assert_eq!(why(name), said);
    }
    assert!(why("wrong").contains("nowhere"), "{}", why("wrong"));
    assert!(why("given").contains("parameters"), "{}", why("given"));
    assert!(why("decoded").contains("my.own"), "{}", why("decoded"));
    assert!(why("not_yet").contains("KOI8-U"), "{}", why("not_yet"));
    let parser = formats.parser("in/both", Engine::Compiled).unwrap();
    assert_eq!(
        parser.parse(b"\x07").unwrap().unwrap().1,
        r#"{"n":{"a":7}}"#
    );
    assert!(compiled_nothing(&parser));
    // The same again gives the same bytes, wherever the directory is.
    let again = self::made("formats_directory_again", &files).unwrap();
    assert_eq!(again.bytes, made.bytes);
}

#[test]
fn the_texts_of_the_licences_go_with_the_formats() {
    let notice = "Copyright (c) 2004 Someone";
    let of = |licence: &str| NUMBER.replace("MIT", licence);
    let importing = "meta: {id: t, license: CC0-1.0, imports: [a]}\nseq: [{id: n, type: number}]";
    let files = [
        ("a.ksy", format!("# {notice}\n{NUMBER}")),
        ("b.ksy", importing.into()),
        ("c.ksy", of("Apache-2.0 WITH LLVM-exception OR MIT")),
        // It is not in the pack, nor is what it says.
        (
            "d.ksy",
            format!("# Copyright 2005 Nobody\n{}", of("GPL-2.0-only")),
        ),
        (
            "e.ksy",
            format!(
                "# Copyright 2006 Nobody\n{}",
                of("Zlib").replace("type: u1", "size: 1, process: my.own")
            ),
        ),
    ];
    let files = files.each_ref().map(|(name, text)| (*name, &text[..]));
    let formats = formats(&made("formats_licences", &files).unwrap());
    let found = formats.licences().unwrap();
    let under: Vec<(&str, String)> = (found.licences.iter())
        .map(|one| (&one.name[..], one.formats.join(" ")))
        .collect();
    let mine = "json lines parquet/thrift_compact yaml";
    let expected = [
        ("Apache-2.0", "c".to_string()),
        ("CC0-1.0", "b".into()),
        ("LLVM-exception", "c".into()),
        ("MIT", format!("a b c {mine}")),
    ];
    assert_eq!(under, expected);
    let said: Vec<(&str, String)> = (found.notices.iter())
        .map(|one| (&one.text[..], one.formats.join(" ")))
        .collect();
    let expected = [
        (notice, "a b".to_string()),
        ("Copyright (c) 2026 lapoule.dev", mine.into()),
    ];
    assert_eq!(said, expected);
    // Written out, nothing is missing.
    let text = found.to_string();
    for part in [
        "=== a, b\n\nCopyright (c) 2004 Someone\n\n",
        "=== CC0-1.0: b\n\n",
        "Permission is hereby granted, free of charge",
        "Grant of Patent License",
        "Statement of Purpose",
        "\n\n=== LLVM-exception: c\n\n",
    ] {
        assert!(text.contains(part), "{part}");
    }
    let nothing = super::Formats::carried().unwrap();
    if nothing.list().is_empty() {
        assert_eq!(nothing.licences(), Ok(Licences::default()));
    }
}

#[test]
fn licences_that_are_damaged_are_told() {
    let whole = two();
    let formats = Formats::of(whole.clone().leak()).unwrap();
    let start = whole.len() - formats.held.len() + formats.licences.at as usize;
    let read = |bytes: Vec<u8>| Formats::of(bytes.leak()).unwrap().licences();
    assert!(read(whole.clone()).is_ok());
    for at in (start..start + formats.licences.len as usize).step_by(7) {
        let mut spoilt = whole.clone();
        spoilt[at] ^= 1;
        assert_eq!(read(spoilt), Err(Damaged), "{at}");
    }
}

#[test]
fn two_formats_have_two_names() {
    let twice = vec![source("a", library(NUMBER)), source("a", library(NUMBER))];
    let why = pack(twice).unwrap_err();
    assert_eq!(why, "two formats have the name a");
    let why = made("formats_twice", &[("json.ksy", NUMBER)]).unwrap_err();
    assert_eq!(why, "two formats have the name json");
    // One that needs no pack.
    let one = made("formats_known", &[("parquet.ksy", NUMBER)]).unwrap();
    let why = "trame reads this format without a description";
    assert_eq!(one.left_out, [("parquet".into(), why.into())]);
    let formats = Formats::of(one.bytes.leak()).unwrap();
    assert!(formats.list().iter().all(|one| one.name != "parquet"));
}

#[test]
fn what_is_not_known_says_how_to_know() {
    let known = formats(&pack(vec![source("a/b", library(NUMBER))]).unwrap());
    for name in ["a", "a/b.ksy", "a/bc", ""] {
        let Err(error) = known.parser(name, Engine::Compiled) else {
            panic!("a parser of {name}");
        };
        assert!(matches!(&error, Error::NotKnown(of) if of == name));
        assert!(error.to_string().contains("trame formats"), "{error}");
    }
    let Err(error) = Parser::known("no/such/format") else {
        panic!("a parser");
    };
    assert!(matches!(error, Error::NotKnown(_)));
    // Compiled is what a name alone gives.
    let carried = Formats::carried().unwrap();
    if let Some(first) = carried.list().first() {
        assert!(Parser::known(&first.name).unwrap().compiled());
    }
}

/// Two formats that compute, so that all there is in a pack is there.
fn two() -> Vec<u8> {
    let computes = format!("{NUMBER}\ninstances: {{b: {{value: a + 1}}}}");
    let other = "meta: {id: o}\nseq: [{id: word, size: 2}]";
    let two = vec![
        source("one", library(&computes)),
        source("two", library(other)),
    ];
    pack(two).unwrap().bytes
}

/// What the first format reads from a pack that was changed: its data, or
/// nothing when it says that it is damaged.
fn reads(bytes: Vec<u8>, name: &str) -> Option<String> {
    let formats = Formats::of(bytes.leak()).ok()?;
    match formats.parser(name, Engine::Compiled) {
        Ok(parser) => Some(parser.parse(b"\x07\x08").unwrap().unwrap().1),
        Err(Error::Carried(Damaged)) => None,
        Err(error) => panic!("{error}"),
    }
}

#[test]
fn a_pack_cut_or_changed_anywhere_is_told_or_reads_the_same() {
    let whole = two();
    let right = r#"{"a":7,"b":8}"#;
    assert_eq!(reads(whole.clone(), "one").as_deref(), Some(right));
    let (mut damaged, mut compiled) = (0, 0);
    let mut held = |bytes: Vec<u8>, what: &str| match reads(bytes, "one") {
        Some(data) => {
            assert_eq!(data, right, "{what}");
            compiled += 1;
        }
        None => damaged += 1,
    };
    for at in 0..whole.len() {
        let mut spoilt = whole.clone();
        spoilt[at] ^= 1 << (at % 8);
        held(spoilt, &format!("byte {at}"));
        held(whole[..at].to_vec(), &format!("{at} bytes"));
    }
    assert!(damaged > 200 && compiled > 200, "{damaged} {compiled}");
}

/// What is wrong in one format is no matter of another: it is not read.
#[test]
fn reading_a_format_reads_nothing_of_another() {
    let whole = two();
    let formats = Formats::of(whole.clone().leak()).unwrap();
    let start = whole.len() - formats.held.len();
    for (at, other) in [(0, 1), (1, 0)] {
        let held = formats.list[at].held;
        let mut spoilt = whole.clone();
        let from = start + held.at as usize;
        spoilt[from..from + held.len as usize].fill(0);
        let name = |at: usize| &formats.list[at].name[..];
        assert_eq!(reads(spoilt.clone(), name(at)), None);
        assert!(reads(spoilt, name(other)).is_some());
    }
}

/// A right hash over what no pack says: each part is asked for within what
/// there is.
#[test]
fn an_index_that_leads_nowhere_is_damage() {
    let whole = two();
    let changed = |change: fn(&mut Index)| {
        let formats = Formats::of(whole.clone().leak()).unwrap();
        let units = (formats.held.len() - formats.units.len()) as u64;
        let mut index = Index {
            formats: formats.list,
            licences: formats.licences,
            units,
        };
        change(&mut index);
        let index = postcard::to_allocvec(&index).unwrap();
        let (len, hash) = ((index.len() as u64).to_le_bytes(), Hash::of(&index));
        let parts = [VERSION, &len, hash.bytes(), &index, formats.held];
        reads(parts.concat(), "one")
    };
    assert!(changed(|_| {}).is_some());
    assert_eq!(changed(|index| index.units = u64::MAX), None);
    assert_eq!(changed(|index| index.formats[0].held.at = u64::MAX), None);
    assert_eq!(changed(|index| index.formats[0].held.len = u64::MAX), None);
    assert_eq!(changed(|index| index.formats[0].held.len = 4), None);
}

/// A PNG, as far as the relations that are known of it go.
const PNG: &str = "\
meta: {id: png, license: MIT, endian: be}
seq:
  - {id: magic, size: 12}
  - {id: ihdr_type, size: 4}
  - {id: ihdr, type: ihdr}
  - {id: ihdr_crc, type: u4}
  - {id: chunks, type: chunk, repeat: eos}
types:
  ihdr: {seq: [{id: width, type: u4}, {id: rest, size: 9}]}
  chunk: {seq: [{id: len, type: u4}, {id: type_raw, size: 4}, {id: body, size: len}, {id: crc, type: u4}]}
";

/// What `formats/relations.tsv` says of a format is held in its files, and
/// followed when they change.
#[test]
fn a_format_has_the_relations_that_are_known_of_it() {
    let made = made("known", &[("image/png.ksy", PNG)]).unwrap();
    assert!(made.left_out.is_empty(), "{:?}", made.left_out);
    let input = include_bytes!("../../../trame-core/tests/data/tiny.png");
    for engine in [Engine::Reference, Engine::Compiled] {
        let parser = formats(&made).parser("image/png", engine).unwrap();
        let relations = |input: &[u8]| {
            let parsed = parser.fields(input).unwrap().unwrap();
            parser.relations(input, &parsed).unwrap()
        };
        let all = Relations {
            held: 3,
            unheld: Vec::new(),
        };
        assert_eq!(relations(input), all);
        let changes = [("ihdr.width", "4"), ("chunks[0].body", "00")];
        let written = parser.write(input, &changes).unwrap().bytes;
        assert_eq!(relations(&written), all);
        // The two checksums by zlib.
        assert_eq!(written[29..33], [0xf0, 0xca, 0xea, 0x34]);
        assert_eq!(written[33..46], *b"\0\0\0\x01IDAT\0\x28\x38\x7d\xe8");
    }
}

/// A format that they do not fit is left out, and why is told.
#[test]
fn a_format_that_its_known_relations_do_not_fit_is_left_out() {
    let png = PNG.replace("id: crc, ", "id: sum, ");
    let made = made("unfit", &[("image/png.ksy", &png), ("other.ksy", PNG)]).unwrap();
    let [(name, why)] = &made.left_out[..] else {
        panic!("{:?}", made.left_out);
    };
    assert_eq!(name, "image/png");
    assert!(
        why.ends_with("image/png: chunk.crc: the description has no such field"),
        "{why}"
    );
    assert!(formats(&made).parser("other", Engine::Reference).is_ok());
}
