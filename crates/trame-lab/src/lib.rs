//! The instrument of the research (`research/README.md`): what a
//! description finds in a file, in a form that a notebook reads at once.
//!
//! It measures nothing and judges nothing. It says where each field of a
//! file is, and gives the bytes that were decoded on the way: the codes,
//! the statistics and the figures are the work of the notebooks.
//!
//! # A record
//!
//! [`record`] gives, for one file:
//!
//! 1. one line of JSON, ended by a line feed:
//!    - `file`: the name that was given for it;
//!    - `len`: how many bytes it has;
//!    - `matches`: whether it is what the description says;
//!    - `error`: why the run gave up, when it did;
//!    - `end`: where the first structure stopped;
//!    - `spans`: how many fields were found;
//!    - `streams`: for each stream that was decoded or made, the address
//!      of its first byte (`start`), how many bytes it has (`len`), and
//!      the addresses of the bytes it was decoded from (`read`);
//!    - `fields`: for each number that a field has in the plan, the `path`
//!      of the first one found, without the numbers of the elements
//!      (`chunks[].len`), its `paths`, that of every place where one was
//!      found, and its `reading`: what the lowering says it is, a
//!      structure, a number of some type, text, bytes. A type that is used
//!      in two places has the same fields in both, and each has two paths.
//!      Numbers of one type that follow one another are one field, a
//!      column.
//! 2. the fields, [`SPAN`] bytes each, in the order of a walk from the
//!    root, the numbers little-endian: where it starts and where it ends,
//!    eight bytes each, then its number in the plan and how many of the
//!    fields that follow are inside it, four bytes each. A field that
//!    holds no other has none inside it.
//! 3. the bytes of the streams, one after the other.
//!
//! An address below `len` is in the file. Any other is in the stream that
//! starts at or before it.

//!
//! # What follows
//!
//! [`follows`] gives, for one file, the values that can be left out of it:
//! the writer works them out again from the rest ([`follows`](mod@follows)).

#![forbid(unsafe_code)]

pub mod follows;

use std::collections::BTreeMap;

pub use follows::follows;

use serde_json::{Map, Value, json};
use trame_cli::Parser;
use trame_core::plan::Parsed;

/// How many bytes a field takes in a record.
pub const SPAN: usize = 24;

/// The path of a field without the numbers of the elements it is in.
fn class(path: &str) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(open) = rest.find('[') {
        let Some(close) = rest[open..].find(']') else {
            break;
        };
        out += &rest[..=open];
        out.push(']');
        rest = &rest[open + close + 1..];
    }
    out + rest
}

/// The path of each field that was found, without the numbers of the
/// elements it is in.
///
/// The path of a field is asked once for each number that a field has in
/// the plan, where the first is found: what it adds to the path of the field
/// it is in is what any other of that number adds, wherever it is.
fn paths(parser: &Parser, parsed: &Parsed) -> Vec<String> {
    let mut adds: BTreeMap<u32, String> = BTreeMap::new();
    // The fields that the one at hand is in: where each ends, and its path.
    let mut around: Vec<(usize, String)> = Vec::new();
    let mut all = Vec::with_capacity(parsed.spans.len());
    for (index, span) in parsed.spans.iter().enumerate() {
        while around.last().is_some_and(|(end, _)| *end <= index) {
            around.pop();
        }
        let above = around.last().map_or("", |(_, path)| path.as_str());
        let path = match adds.get(&span.field) {
            Some(added) => format!("{above}{added}"),
            None => {
                let path = class(&parser.path_of(parsed, index));
                let added = path.strip_prefix(above).unwrap_or(&path);
                adds.insert(span.field, added.to_string());
                path
            }
        };
        if span.inside > 0 {
            around.push((index + 1 + span.inside as usize, path.clone()));
        }
        all.push(path);
    }
    all
}

/// What the description finds in a file: see the [crate] documentation.
pub fn record(parser: &Parser, file: &str, input: &[u8]) -> Vec<u8> {
    let mut head = Map::new();
    head.insert("file".into(), json!(file));
    head.insert("len".into(), json!(input.len()));
    let parsed = match parser.fields(input) {
        Ok(parsed) => parsed,
        Err(error) => {
            head.insert("error".into(), json!(error.to_string()));
            None
        }
    };
    head.insert("matches".into(), json!(parsed.is_some()));
    let mut out = Vec::new();
    let mut body = Vec::new();
    if let Some(parsed) = &parsed {
        let mut fields = BTreeMap::new();
        let said = &parser.lowered().fields;
        for (index, path) in paths(parser, parsed).into_iter().enumerate() {
            let span = &parsed.spans[index];
            let told = fields.entry(span.field).or_insert_with(|| {
                let reading = said.get(span.field as usize).map(|field| &field.reading);
                let reading = serde_json::to_value(reading).unwrap_or(Value::Null);
                json!({"path": path, "paths": [], "reading": reading})
            });
            let all = told["paths"].as_array_mut().expect("a list, just above");
            if !all.iter().any(|one| *one == json!(path)) {
                all.push(json!(path));
            }
            body.extend(span.start.to_le_bytes());
            body.extend(span.end.to_le_bytes());
            body.extend(span.field.to_le_bytes());
            body.extend(span.inside.to_le_bytes());
        }
        let streams = parsed.streams.iter().map(|stream| {
            json!({
                "start": stream.start,
                "len": stream.bytes.len(),
                "read": [stream.read.start, stream.read.end],
            })
        });
        head.insert("end".into(), json!(parsed.end));
        head.insert("spans".into(), json!(parsed.spans.len()));
        head.insert("streams".into(), streams.collect());
        let fields = fields
            .into_iter()
            .map(|(field, what)| (field.to_string(), what));
        head.insert("fields".into(), Value::Object(fields.collect()));
        for stream in &parsed.streams {
            body.extend(&stream.bytes);
        }
    }
    out.extend(Value::Object(head).to_string().into_bytes());
    out.push(b'\n');
    out.extend(body);
    out
}

#[cfg(test)]
mod tests {
    use trame_cli::Engine;
    use trame_core::model::Library;

    use super::*;

    fn parser(source: &str) -> Parser {
        let library = Library::alone(trame_ksy::import::import(source).unwrap());
        Parser::new(&library, Engine::Reference).unwrap()
    }

    /// A field as a notebook reads it: the path of its class, where it
    /// starts, where it ends and how many are inside it.
    type Found = (String, u64, u64, u32);

    /// A record read as a notebook reads it: the line, the fields, then
    /// what is left.
    fn read(record: &[u8]) -> (Value, Vec<Found>, Vec<u8>) {
        let line = record.iter().position(|byte| *byte == b'\n').unwrap();
        let head: Value = serde_json::from_slice(&record[..line]).unwrap();
        let count = head.get("spans").and_then(Value::as_u64).unwrap_or(0) as usize;
        let (spans, rest) = record[line + 1..].split_at(SPAN * count);
        let spans = spans.chunks(SPAN).map(|span| {
            let number = |at: usize| u64::from_le_bytes(span[at..at + 8].try_into().unwrap());
            let small = |at: usize| u32::from_le_bytes(span[at..at + 4].try_into().unwrap());
            let path = head["fields"][small(16).to_string()]["path"]
                .as_str()
                .unwrap();
            (path.to_string(), number(0), number(8), small(20))
        });
        (head.clone(), spans.collect(), rest.to_vec())
    }

    const NAMED: &str = "
meta: {id: t, encoding: ASCII}
seq: [{id: size, type: u1}, {id: name, type: str, size: size}]
";

    const TWO_PLACES: &str = "
meta: {id: t, encoding: ASCII}
seq:
  - {id: first, type: row}
  - {id: count, type: u1}
  - {id: rows, type: row, repeat: expr, repeat-expr: count}
types:
  row:
    seq: [{id: size, type: u1}, {id: name, type: str, size: size}]
";

    #[test]
    fn a_type_used_in_two_places_has_the_paths_of_both() {
        let parser = parser(TWO_PLACES);
        let input = b"\x01a\x02\x02bc\x01d";
        let parsed = parser.fields(input).unwrap().unwrap();
        // The path of each field is what the parser says of it.
        let said = (0..parsed.spans.len()).map(|at| class(&parser.path_of(&parsed, at)));
        assert_eq!(paths(&parser, &parsed), said.collect::<Vec<_>>());
        let (head, _, _) = read(&record(&parser, "one", input));
        let fields = head["fields"].as_object().unwrap();
        let of = |path: &str| fields.values().find(|told| told["path"] == json!(path));
        let size = of("first.size").expect("the size of the first row");
        assert_eq!(size["paths"], json!(["first.size", "rows[].size"]));
        assert_eq!(of("count").unwrap()["paths"], json!(["count"]));
    }

    #[test]
    fn a_record_says_where_each_field_is() {
        let (head, spans, rest) = read(&record(&parser(NAMED), "one", b"\x03abc!"));
        assert_eq!(head["file"], "one");
        assert_eq!((&head["len"], &head["end"]), (&json!(5), &json!(4)));
        assert_eq!(head["matches"], true);
        let leaves: Vec<_> = spans.iter().filter(|span| span.3 == 0).collect();
        let size = ("size".to_string(), 0, 1, 0);
        let name = ("name".to_string(), 1, 4, 0);
        assert_eq!(leaves, [&size, &name]);
        assert!(rest.is_empty() && head["streams"] == json!([]));
    }

    #[test]
    fn the_elements_of_a_list_are_fields_of_one_class() {
        let source = "
meta: {id: t}
seq: [{id: rows, type: row, repeat: expr, repeat-expr: 3}]
types:
  row:
    seq: [{id: a, type: u1}, {id: b, type: u1}]
";
        let (head, spans, _) = read(&record(&parser(source), "", &[1, 0, 2, 0, 3, 0]));
        let firsts: Vec<_> = spans.iter().filter(|span| span.0 == "rows[].a").collect();
        let places: Vec<_> = firsts.iter().map(|span| (span.1, span.2)).collect();
        assert_eq!(places, [(0, 1), (2, 3), (4, 5)]);
        // One class, whatever the element.
        let classes = head["fields"].as_object().unwrap();
        let named = |path: &str| {
            classes
                .values()
                .filter(|class| class["path"] == path)
                .count()
        };
        assert_eq!(
            (named("rows[].a"), named("rows[].b"), named("rows[]")),
            (1, 1, 1)
        );
    }

    #[test]
    fn numbers_that_follow_one_another_are_one_field_that_says_what_each_is() {
        let source = "
meta: {id: t, endian: le}
seq: [{id: sizes, type: u2, repeat: expr, repeat-expr: 3}, {id: last, type: u4}]
";
        let input = [1, 0, 2, 0, 3, 0, 9, 0, 0, 0];
        let (head, spans, _) = read(&record(&parser(source), "", &input));
        let leaves: Vec<_> = spans.iter().filter(|span| span.3 == 0).collect();
        assert_eq!(
            leaves,
            [&("sizes".into(), 0, 6, 0), &("last".into(), 6, 10, 0)]
        );
        let reading = |path: &str| {
            let classes = head["fields"].as_object().unwrap();
            let class = classes
                .values()
                .find(|class| class["path"] == path)
                .unwrap();
            class["reading"].to_string()
        };
        // Sixteen bits each, the low byte first; and one number of 32.
        assert!(
            reading("sizes").starts_with(r#"{"Column":{"#),
            "{}",
            reading("sizes")
        );
        assert!(
            reading("sizes").contains(r#""of":"U16Le""#),
            "{}",
            reading("sizes")
        );
        assert_eq!(reading("last"), r#"{"Number":"U32Le"}"#);
    }

    #[test]
    fn a_file_that_is_not_of_the_format_has_a_line_and_nothing_else() {
        let record = record(&parser(NAMED), "short", b"\x03ab");
        let (head, spans, rest) = read(&record);
        assert_eq!(head["matches"], false);
        assert_eq!(head["len"], 3);
        assert!(head.get("spans").is_none() && spans.is_empty() && rest.is_empty());
        assert_eq!(record.last(), Some(&b'\n'));
    }

    #[test]
    fn the_bytes_that_were_decoded_follow_the_fields() {
        let source = "
meta: {id: t}
seq: [{id: body, size: 3, process: xor(0x20), type: inner}]
types:
  inner:
    seq: [{id: text, size-eos: true}]
";
        let (head, spans, rest) = read(&record(&parser(source), "", b"ABC"));
        assert_eq!(rest, b"abc");
        let stream = &head["streams"][0];
        assert_eq!(
            (&stream["len"], &stream["read"]),
            (&json!(3), &json!([0, 3]))
        );
        // The field that is read in what was decoded is at its addresses.
        let start = stream["start"].as_u64().unwrap();
        let text = spans.iter().find(|span| span.0 == "body.text").unwrap();
        assert_eq!((text.1, text.2), (start, start + 3));
        assert!(start >= 3);
    }

    #[test]
    fn the_numbers_of_the_elements_leave_a_path() {
        assert_eq!(class("a[12].b[0][3].c"), "a[].b[][].c");
        assert_eq!(class("plain"), "plain");
    }
}
