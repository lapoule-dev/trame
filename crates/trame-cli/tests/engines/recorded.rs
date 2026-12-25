//! The numbers that a plan works out itself, for who reads the fields that
//! were found and for who only checks a file.

use trame_cli::{Engine, Parser};
use trame_testing::engines::parsers;
use trame_testing::lowering::described;
use trame_testing::tables::bytes;

fn both(rest: &str) -> [Parser; 3] {
    parsers(&described(&format!(
        "
seq: [{{id: one, type: pair}}{rest}]
types:
  pair:
    seq: [{{id: a, type: u1}}, {{id: b, type: u1}}]
    instances: {{sum: {{value: a + b}}, less: {{value: a - b}}}}
"
    )))
}

#[test]
fn a_number_that_is_worked_out_is_no_field_that_is_read() {
    // The sum is where the structure ends.
    let input = bytes("01 01 09");
    for (rest, last, end) in [("", "one/b", 2), (", {id: rest, type: u1}", "rest", 3)] {
        for (parser, engine) in both(rest).iter().zip(Engine::ALL) {
            let fields = parser.fields(&input).unwrap().unwrap();
            let read = parser.last_read(&fields);
            assert_eq!(read, Some((last.into(), end)), "{engine:?}");
            assert_eq!(parser.check(&input), Ok(Some(end as usize)), "{engine:?}");
            let data = parser.data(&input).unwrap().unwrap().json;
            assert!(data.contains(r#""b":1,"sum":2,"less":0}"#), "{data}");
        }
    }
}
