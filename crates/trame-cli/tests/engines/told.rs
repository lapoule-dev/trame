//! The values of a file told one after the other: all those of
//! [`Parser::values`], each once, whether a pass over the fields tells them
//! or they are made first.

use trame_cli::{Column, Engine, Event, Failed, Kind, Parser};
use trame_core::prim::Prim;
use trame_testing::engines::parser;
use trame_testing::tables::bytes;

/// Numbers, one of which may not be worked out, and text.
const PARTS: &str = "
meta: {id: parts, endian: le, encoding: $}
seq:
  - {id: name, type: str, size: 2}
  - {id: parts, type: part, repeat: eos}
types:
  part:
    seq: [{id: a, type: u1}, {id: b, type: u1}]
    instances:
      sum: {value: a + b}
      share: {value: a / b}
";

fn of_parts(encoding: &str) -> Parser {
    parser(&PARTS.replace('$', encoding), Engine::Tiered)
}

/// What is told of a file, twice the same, is what its values tell.
fn told(parser: &Parser, file: &[u8]) -> (String, usize) {
    let fields = parser.fields(file).unwrap().expect("a match");
    let values = parser.values(file, &fields).unwrap();
    let mut expected = Vec::new();
    values.contents.root().tell(|event| expected.push(event));
    let told = parser.told(file, &fields);
    for _ in 0..2 {
        let mut events = Vec::new();
        let uncomputed = told.each(|event| events.push(event)).unwrap();
        assert_eq!(events, expected);
        assert_eq!(uncomputed, values.uncomputed);
    }
    let data = parser.data(file).unwrap().expect("a match");
    assert_eq!(data.json, values.contents.to_json());
    assert_eq!(data.uncomputed, values.uncomputed);
    assert_eq!(data.left_out, values.left_out);
    (data.json, data.uncomputed.len())
}

#[test]
fn each_value_is_told_once_wherever_a_pass_stops() {
    let all = r#"{"name":"ok","parts":[{"a":6,"b":3,"sum":9,"share":2}]}"#;
    // To the end of the file, whatever the encoding.
    let file = bytes("'ok' 06 03");
    assert_eq!(told(&of_parts("ASCII"), &file), (all.into(), 0));
    assert_eq!(told(&of_parts("IBM437"), &file), (all.into(), 0));
    // Up to a number that is none: the others are told after it.
    let some = r#"{"name":"ok","parts":[{"a":6,"b":3,"sum":9,"share":2},"#;
    let less = r#"{"a":1,"b":0,"sum":1},{"a":4,"b":4,"sum":8,"share":1}]}"#;
    let file = bytes("'ok' 06 03 01 00 04 04");
    let all = (format!("{some}{less}"), 1);
    assert_eq!(told(&of_parts("ASCII"), &file), all);
    assert_eq!(told(&of_parts("IBM437"), &file), all);
}

#[test]
fn what_holds_others_is_told_from_its_start_to_its_end() {
    let source = "
meta: {id: t, endian: le}
seq:
  - {id: one, type: some}
  - {id: list, type: some, repeat: expr, repeat-expr: 2}
  - {id: numbers, type: u2, repeat: expr, repeat-expr: 2}
types: {some: {seq: [{id: a, type: u1}]}}
";
    let parser = parser(source, Engine::Tiered);
    let file = bytes("01 02 03 0400 0500");
    let fields = parser.fields(&file).unwrap().expect("a match");
    let key = |name| Event::Key(Kind::Str(name));
    let some = |number| {
        let value = Event::Value(Kind::Int(number));
        [Event::Map, key("a"), value, Event::Close]
    };
    let numbers = Column::new(Prim::U16Le, &file[3..]);
    let expected = [
        &[Event::Map, key("one")][..],
        &some(1),
        &[key("list"), Event::List],
        &some(2),
        &some(3),
        &[Event::Close, key("numbers"), Event::Column(numbers)],
        &[Event::Close],
    ];
    let mut events = Vec::new();
    let told = parser.told(&file, &fields);
    told.each(|event| events.push(event)).unwrap();
    assert_eq!(events, expected.concat());
    let values = parser.values(&file, &fields).unwrap();
    let mut events = Vec::new();
    values.contents.root().tell(|event| events.push(event));
    assert_eq!(events, expected.concat());
}

#[test]
fn what_is_told_is_borrowed_from_the_file() {
    let parser = of_parts("ASCII");
    let file = bytes("'ok' 06 03");
    let fields = parser.fields(&file).unwrap().expect("a match");
    let told = parser.told(&file, &fields);
    let mut names = Vec::new();
    let mut keep = |event| {
        if let Event::Value(Kind::Str(text)) = event {
            names.push(text);
        }
    };
    told.each(&mut keep).unwrap();
    assert_eq!(names[..], ["ok"]);
    assert_eq!(names[0].as_ptr(), file.as_ptr());
}

#[test]
fn an_error_is_that_of_the_values() {
    let parser = of_parts("ASCII");
    let file = bytes("'ok' 06 03 01 02");
    let fields = parser.fields(&file).unwrap().expect("a match");
    let error = parser.values(&file[..5], &fields).unwrap_err();
    assert!(matches!(error, Failed::Fields(_)));
    let mut count = 0;
    let told = parser.told(&file[..5], &fields);
    assert_eq!(told.each(|_| count += 1).unwrap_err(), error);
    // What stood before it was told.
    assert!(count > 0);
}
