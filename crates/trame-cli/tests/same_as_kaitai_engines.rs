//! What a description that Kaitai accepts gives in trame, by both engines,
//! where trame once gave something else or refused it. The values were
//! worked out by hand from the bytes.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The data a description finds in these bytes, the same by both engines;
/// why there is none otherwise: what is refused, or `no match`.
fn read(description: &str, input: &[u8]) -> String {
    let library = Library::alone(import(description).unwrap_or_else(|error| panic!("{error}")));
    let run = |engine| {
        let parser = Parser::new(&library, engine).map_err(|error| error.to_string())?;
        let data = parser.data(input).map_err(|error| error.to_string())?;
        data.map(|data| data.json).ok_or("no match".to_string())
    };
    let [one, other] = [Engine::Reference, Engine::Compiled].map(run);
    assert_eq!(one, other, "the engines differ: {description}");
    one.unwrap_or_else(|why| why)
}

/// A description of this sequence, in little-endian, with nothing else but
/// these keys.
fn seq(fields: &str, keys: &str) -> String {
    format!("meta: {{id: t, endian: le, bit-endian: be, encoding: ASCII}}\nseq:\n{fields}{keys}")
}

#[test]
fn each_name_of_a_path_of_types_is_looked_for_outwards() {
    // `a` has neither `c` nor `e`: they are those around it.
    let keys = "types:
  a:
    types:
      b: {seq: [{id: v, type: \"a::b::c\"}, {id: w, type: u1, enum: \"a::b::e\"}]}
  c: {seq: [{id: x, type: u1}]}
enums: {e: {7: seven}}
instances: {i: {value: \"a::e::seven.to_i\"}}
";
    let source = seq(
        "  - {id: z, type: \"a::c\"}\n  - {id: y, type: \"a::b\"}\n",
        keys,
    );
    assert_eq!(
        read(&source, &[1, 2, 7]),
        r#"{"z":{"x":1},"y":{"v":{"x":2},"w":{"name":"seven","value":7}},"i":7}"#
    );
}
