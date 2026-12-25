//! A description read by every engine at once.

use trame_cli::{Engine, Failed, Parser};

use crate::lowering::library;
use crate::tables::{bytes, table};

/// A parser of a description.
pub fn parser(source: &str, engine: Engine) -> Parser {
    Parser::new(&library(source), engine).unwrap_or_else(|error| panic!("{error}\n{source}"))
}

/// A parser of a description for each engine.
pub fn parsers(source: &str) -> [Parser; 3] {
    let library = library(source);
    Engine::ALL.map(|engine| {
        Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}\n{source}"))
    })
}

/// The data that every engine reads, the same, or why each gave up. Nothing
/// for no match.
pub fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let gave_up = |error: Failed| Some((0, error.to_string()));
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.parse(input).unwrap_or_else(gave_up));
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:02x?}");
    }
    first.map(|(_, data)| data)
}

/// The data of these bytes, the same by every engine, or why there is none.
#[track_caller]
pub fn read(source: &str, input: &[u8]) -> String {
    let library = library(source);
    let [first, others @ ..] = Engine::ALL.map(|engine| {
        let parser = Parser::new(&library, engine).map_err(|error| error.to_string())?;
        let data = parser.data(input).map_err(|error| error.to_string())?;
        if let Some(fields) = parser.fields(input).map_err(|error| error.to_string())? {
            let values = parser.values(input, &fields).unwrap();
            let json = data.as_ref().map(|data| &data.json);
            assert_eq!(json, Some(&values.contents.to_json()));
        }
        data.map(|data| data.json).ok_or("no match".to_string())
    });
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?}\n{source}");
    }
    first.unwrap_or_else(|why| why)
}

/// Holds what is read: each line of the table is a description without its
/// `meta`, as the inside of one map, the bytes, and what [`read`] says.
#[track_caller]
pub fn reads(lines: &str) {
    table(lines, |cells| match cells {
        [part, input] => read(&format!("{{meta: {{id: t}}, {part}}}"), &bytes(input)),
        _ => panic!("so many cells: {cells:?}"),
    });
}
