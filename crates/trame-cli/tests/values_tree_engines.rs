//! The values of a file in memory, as a parser gives them: the same
//! whichever engine ran, those that its JSON is written from, and borrowed
//! wherever nothing had to change.

use trame_cli::{Engine, Failed, Found, Functions, Item, Kind, Parser};
use trame_core::contents::Malformed;
use trame_core::model::Library;
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library::alone(import(source).unwrap_or_else(|error| panic!("{error:?}")))
}

fn parser(source: &str, engine: Engine) -> Parser {
    Parser::new(&library(source), engine).unwrap_or_else(|error| panic!("{error}"))
}

/// Fields of every sort, some read at a position, some decoded, some
/// computed and one that is not in every file.
const ALL: &str = "
meta:
  id: all
  endian: le
  encoding: UTF-8
seq:
  - {id: kind, type: u1, enum: kinds}
  - {id: flag, type: b1}
  - {id: rest, type: b7}
  - {id: single, type: f4}
  - {id: sizes, type: u2, repeat: expr, repeat-expr: 2}
  - {id: name, type: strz}
  - {id: raw, size: 2}
  - {id: hidden, size: 6, process: xor(0x20), type: inner}
  - {id: old, type: str, size: 2, encoding: IBM437}
  - {id: unknown, type: str, size: 1, encoding: KOI8-U}
instances:
  twice: {value: kind.to_i * 2}
  far: {pos: 0, type: inner_at}
  past: {pos: 'sizes[1]', type: u1}
  big: {value: 'single > 1 ? [name, \"x\"] : [name]'}
  same: {value: hidden}
types:
  inner:
    seq:
      - {id: word, type: str, size: 4}
      - {id: bytes, size: 2}
  inner_at:
    seq:
      - {id: last, type: u1}
    instances:
      first: {pos: 1, type: u1}
      sum: {value: first + last}
enums:
  kinds: {3: three}
";

fn file() -> Vec<u8> {
    let mut file = vec![3, 0x85];
    file.extend(1.5f32.to_le_bytes());
    file.extend([7, 0, 0xff, 0xff]);
    file.extend("été\0".as_bytes());
    file.extend([0xca, 0xfe]);
    file.extend(b"FAR ab".map(|byte| byte ^ 0x20));
    file.extend([b'a', 0x82, 0xe1]);
    file
}

const DATA: &str = concat!(
    r#"{"kind":{"name":"three","value":3},"flag":true,"rest":5,"single":1.5,"#,
    r#""sizes":[7,65535],"name":"été","raw":"cafe","#,
    r#""hidden":{"word":"FAR ","bytes":"6162"},"old":"aé","#,
    r#""unknown":{"encoding":"KOI8-U","bytes":"e1"},"twice":6,"#,
    r#""far":{"last":3,"first":133,"sum":136},"#,
    r#""big":["été","x"],"same":{"path":"hidden"}}"#
);

#[test]
fn the_values_are_those_of_the_data_whichever_engine_ran() {
    let file = file();
    let reference = parser(ALL, Engine::Reference);
    let fields = reference.fields(&file).unwrap().expect("no match");
    let expected = reference.values(&file, &fields).unwrap();
    for engine in Engine::ALL {
        let parser = parser(ALL, engine);
        let fields = parser.fields(&file).unwrap().expect("no match");
        let values = parser.values(&file, &fields).unwrap();
        assert_eq!(values.contents.to_json(), DATA);
        assert_eq!(values, expected, "{engine:?}");
        let data = parser.data(&file).unwrap().unwrap();
        assert_eq!(data.json, DATA);
        assert_eq!(data.left_out, values.left_out);
        assert_eq!(data.uncomputed, values.uncomputed);
        let left_out: Vec<_> = values.left_out.iter().map(|one| &*one.path).collect();
        assert_eq!(left_out, ["past"]);
    }
}

#[test]
fn a_value_is_found_by_its_name_and_its_number() {
    let file = file();
    let parser = parser(ALL, Engine::Tiered);
    let fields = parser.fields(&file).unwrap().unwrap();
    let values = parser.values(&file, &fields).unwrap();
    let root = values.contents.root();
    let named = Kind::Named {
        name: "three",
        value: 3,
    };
    assert_eq!(root.get("kind").map(Item::kind), Some(named));
    assert_eq!(root.get("flag").and_then(Item::as_bool), Some(true));
    let size = root.get("sizes").and_then(|sizes| sizes.nth(1));
    assert_eq!(size.and_then(Item::as_int), Some(0xffff));
    let word = root.get("hidden").and_then(|hidden| hidden.get("word"));
    assert_eq!(word.and_then(Item::as_str), Some("FAR "));
    let sum = root.get("far").and_then(|far| far.get("sum"));
    assert_eq!(sum.and_then(Item::as_int), Some(136));
    let path = root.get("same").map(Item::kind);
    assert_eq!(path, Some(Kind::Path("hidden")));
}

/// Whether these bytes are some of those, and not a copy.
fn within(these: &[u8], those: &[u8]) -> bool {
    let those = those.as_ptr_range();
    those.contains(&these.as_ptr())
}

#[test]
fn text_and_bytes_are_those_of_the_file_or_of_what_it_decodes_to() {
    let file = file();
    let parser = parser(ALL, Engine::Tiered);
    let fields = parser.fields(&file).unwrap().unwrap();
    let values = parser.values(&file, &fields).unwrap();
    let root = values.contents.root();
    let text = |item: Option<Item>| item.and_then(|item| item.as_str().map(str::to_string));
    let get = |name: &str| root.get(name).unwrap();
    assert!(within(get("name").as_str().unwrap().as_bytes(), &file));
    assert!(within(get("raw").as_bytes().unwrap(), &file));
    let stream = &fields.streams[0].bytes;
    let hidden = |name: &str| get("hidden").get(name).unwrap();
    assert!(within(hidden("word").as_str().unwrap().as_bytes(), stream));
    assert!(within(hidden("bytes").as_bytes().unwrap(), stream));
    // This one is another text once it is decoded.
    assert_eq!(text(root.get("old")).as_deref(), Some("aé"));
    assert!(!within(get("old").as_str().unwrap().as_bytes(), &file));
}

#[test]
fn fields_that_are_not_those_of_the_file_are_an_error() {
    let file = file();
    let parser = parser(ALL, Engine::Reference);
    let fields = parser.fields(&file).unwrap().unwrap();
    let error = parser.values(&file[..4], &fields).unwrap_err();
    let malformed = Malformed {
        span: 3,
        what: "not bytes of the input",
    };
    assert_eq!(error, Failed::Fields(malformed));
}

/// Two types that are not described: the first is read by the parser of
/// another description, the second by a function.
const OPEN: &str = "
meta: {id: open, endian: le, ks-opaque-types: true}
seq:
  - {id: rows, type: row, repeat: expr, repeat-expr: 2}
  - {id: some, type: some}
types:
  row: {seq: [{id: pair, type: pair}]}
instances:
  sum: {value: 'rows[1].pair.sum'}
  part: {value: 'rows[1].pair.whole'}
  kind: {value: some.kind}
  four: {value: some.four}
  list: {value: some.list}
  size: {value: some.raw.size}
";

const PAIR: &str = "
meta: {id: pair, endian: le, encoding: ASCII}
seq: [{id: a, type: u1}, {id: name, type: strz}]
instances: {sum: {value: a + 1}, whole: {value: _root}, late: {pos: 0, type: u1}}
";

fn functions(engine: Engine) -> Functions {
    let pair = Parser::type_of(&library(PAIR), engine, &Functions::new()).unwrap();
    let some = |bytes: &[u8]| {
        let found = Found::structure([
            ("none", Found::null()),
            ("yes", Found::bool(true)),
            ("big", Found::int(1i128 << 64)),
            ("eight", Found::float(0.1)),
            ("four", Found::single(0.1)),
            ("text", Found::text("é")),
            ("raw", Found::bytes(bytes)),
            ("kind", Found::named("few", 3)),
            ("old", Found::undecoded(Some("old"), &bytes[..1])),
            ("there", Found::path("list/0")),
            (
                "list",
                Found::list([Found::structure([]), Found::list([]), Found::int(-1)]),
            ),
        ]);
        Ok((bytes.len(), found))
    };
    Functions::new()
        .with_type("pair", pair)
        .with_type("some", move |_| Ok(Box::new(some)))
}

const OPENED: &str = concat!(
    r#"{"rows":[{"pair":{"a":1,"name":"x","sum":2,"whole":{"path":"rows/0/pair"},"late":1}},"#,
    r#"{"pair":{"a":2,"name":"yz","sum":3,"whole":{"path":"rows/1/pair"},"late":2}}],"#,
    r#""some":{"none":null,"yes":true,"big":18446744073709551616,"eight":0.1,"four":0.1,"#,
    r#""text":"é","raw":"ff00","kind":{"name":"few","value":3},"#,
    r#""old":{"encoding":"old","bytes":"ff"},"there":{"path":"some/list/0"},"#,
    r#""list":[{},[],-1]},"sum":3,"part":{"path":"rows/1/pair"},"#,
    r#""kind":{"name":"few","value":3},"four":0.1,"#,
    r#""list":[{"path":"some/list/0"},[],-1],"size":2}"#
);

#[test]
fn what_a_function_found_of_a_type_is_among_the_values() {
    let file = b"\x01x\0\x02yz\0\xff\0";
    let library = library(OPEN);
    let made = |engine| Parser::new_with(&library, &[], engine, &functions(engine)).unwrap();
    let reference = made(Engine::Reference);
    let fields = reference.fields(file).unwrap().expect("no match");
    let expected = reference.values(file, &fields).unwrap();
    for engine in Engine::ALL {
        let parser = made(engine);
        let fields = parser.fields(file).unwrap().expect("no match");
        let values = parser.values(file, &fields).unwrap();
        assert_eq!(values.contents.to_json(), OPENED, "{engine:?}");
        assert_eq!(values, expected, "{engine:?}");
        assert_eq!(parser.data(file).unwrap().unwrap().json, OPENED);
        assert_eq!((values.left_out, values.uncomputed), (vec![], vec![]));

        let root = values.contents.root();
        let rows = root.get("rows").unwrap();
        let pair = rows.nth(1).and_then(|row| row.get("pair")).unwrap();
        let name = pair.get("name").and_then(Item::as_str).unwrap();
        assert_eq!(name, "yz");
        // It is where the run keeps what was found, and not a copy.
        let kept = |bytes: &[u8]| {
            let mut streams = fields.streams.iter();
            streams.any(|stream| within(bytes, &stream.bytes))
        };
        assert!(kept(name.as_bytes()));
        let some = |name: &str| root.get("some").and_then(|some| some.get(name)).unwrap();
        assert!(kept(some("raw").as_bytes().unwrap()));
        let few = Kind::Named {
            name: "few",
            value: 3,
        };
        assert_eq!(some("kind").kind(), few);
        assert_eq!(some("big").as_int(), Some(1 << 64));
        // What is computed has the kind that it has there.
        assert_eq!(root.get("kind").map(Item::kind), Some(few));
        // A float of four bytes is still one.
        let four = |item: Item| format!("{item:?}");
        assert_eq!(four(some("four")), "0.1f32");
        assert_eq!(root.get("four").map(four).as_deref(), Some("0.1f32"));
    }
}
