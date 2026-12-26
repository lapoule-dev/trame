//! The structures that are written by hand in the model, on real bytes: each
//! is read by every engine, and written back from what it is worth.

use trame_cli::{Engine, Making, Parser, given};
use trame_core::model::{Library, known};
use trame_testing::files::sample;
use trame_testing::model::refused;
use trame_testing::tables::bytes;

/// A structure, by its name.
fn structure(name: &str) -> Library {
    let mut all = known::all().into_iter();
    all.find(|(known, _)| *known == name).expect(name).1
}

/// What every engine reads in a file, the same. Each writes the file again
/// from the data and what is beside them, to the last byte.
#[track_caller]
fn read_and_written(name: &str, input: &[u8]) -> String {
    let library = structure(name);
    let [first, others @ ..] = Engine::ALL.map(|engine| {
        let parser = Parser::new(&library, engine).unwrap();
        let data = parser.data(input).unwrap();
        let data = data.unwrap_or_else(|| panic!("{name}: no match"));
        let fields = parser.fields(input).unwrap().unwrap();
        assert_eq!(parser.unheld(input, &fields).unwrap(), [], "{name}");
        let rest = parser.rest(input, &fields).unwrap();
        let values = given::values(&given::whole(&data.json, &rest).unwrap()).unwrap();
        let how = Making {
            rest: values.rest.as_ref(),
            ..Making::default()
        };
        let made = parser.make_with(&values.values, &how).unwrap();
        assert!(made.bytes == input, "{name} by {engine:?}");
        let told = data.unexplained.iter().map(|one| format!(" / {one}"));
        data.json + &told.collect::<String>()
    });
    for other in others {
        assert_eq!(other, first, "{name}");
    }
    first
}

/// The compressed data of a PNG are what they decode to: two lines of three
/// pixels, each after its filter.
#[test]
fn a_png_is_read_down_to_its_pixels() {
    let input = sample("tiny.png");
    assert_eq!(
        read_and_written("png", &input),
        r#"{"signature":"89504e470d0a1a0a","chunks":["#.to_string()
            + r#"{"length":13,"type":"IHDR","data":"00000003000000020802000000","crc":303493453},"#
            + r#"{"length":28,"type":"IDAT","data":{"pixels":"00000102030405060708"#
            + r#"00090a0b0c0d0e0f1011"},"crc":4238922739},"#
            + r#"{"length":0,"type":"IEND","data":"","crc":2923585666}]}"#
    );
    // One byte of them is another.
    let mut spoilt = input;
    spoilt[53] ^= 1;
    let library = structure("png");
    for engine in Engine::ALL {
        let parser = Parser::new(&library, engine).unwrap();
        assert!(parser.data(&spoilt).unwrap().is_none());
        let why = parser.explain(&spoilt).unwrap().unwrap().to_string();
        assert_eq!(
            why,
            "at byte 41, in chunks/1/data: what follows cannot be decoded: \
             wrong checksum, at byte 24 of it"
        );
    }
}

/// Bytes that nothing explains stand between two numbers that are known.
#[test]
fn a_file_that_is_known_in_part_is_read_and_says_so() {
    let input = bytes("02 00 'twelve bytes' 03 00");
    assert_eq!(
        read_and_written("part known", &input),
        r#"{"version":2,"_unnamed1":"7477656c7665206279746573","count":3} / _unnamed1: 12 bytes"#
    );
}

#[test]
fn composites_are_read() {
    let two = |name: &str, input: &str| read_and_written(name, &bytes(input));
    assert_eq!(
        two("names", "02 00 'ab' 05 00 'cde'"),
        r#"{"first":{"length":2,"text":"ab"},"second":{"length":5,"text":"cde"}}"#
    );
    assert_eq!(
        two("lists", "02 00 00 00 00 07 00 00 00 08 01 00 01 00 'a'"),
        r#"{"numbers":{"count":2,"items":[7,8]},"strings":{"count":1,"items":[{"length":1,"text":"a"}]}}"#
    );
    assert_eq!(
        two(
            "records",
            "01 08 00 05 00 00 00 06 00 00 00 02 04 00 02 00 'ab'"
        ),
        r#"{"point":{"tag":1,"length":8,"value":{"x":5,"y":6}},"#.to_string()
            + r#""bytes":{"tag":2,"length":4,"value":{"count":2,"items":[97,98]}}}"#
    );
}

/// The texts are read and written with the texts (`making_texts`). A layer
/// that is a syntax gives a tree and no bytes: nothing reads one yet.
#[test]
fn the_only_one_that_no_engine_reads_has_a_syntax_for_a_layer() {
    let read = ["png", "part known", "names", "lists", "records"];
    let texts = ["json", "yaml", "lines"];
    for (name, library) in known::all() {
        match name {
            "record in json" => assert_eq!(
                refused(&library),
                ["record_in_json/document: enrich/layer that is json"]
            ),
            name => assert!(read.contains(&name) || texts.contains(&name), "{name}"),
        }
    }
}
