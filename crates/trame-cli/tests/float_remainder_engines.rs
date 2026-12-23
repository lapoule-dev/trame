//! The remainder of floats (`f % 1`), as every engine gives it: what is
//! computed from what was read.

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library::alone(import(source).unwrap());
    Engine::ALL
        .map(|engine| Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}")))
}

/// The data of these bytes, which every engine gives: nothing when they do
/// not match.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.parse(input).unwrap());
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first.map(|(_, data)| data)
}

/// Two floats, the first of four bytes, then a whole number.
fn input(single: f32, double: f64, whole: i16) -> Vec<u8> {
    let (single, double) = (single.to_le_bytes(), double.to_le_bytes());
    [&single[..], &double, &whole.to_le_bytes()].concat()
}

const FIELDS: &str = "
meta: {id: t, endian: le}
seq:
  - {id: a, type: f4}
  - {id: b, type: f8}
  - {id: n, type: s2}
";

#[test]
fn what_is_computed_from_a_remainder_of_floats_has_the_sign_of_the_divisor() {
    let source = format!(
        "{FIELDS}
instances:
  point: {{value: a % 1}}
  below: {{value: a % -1}}
  both: {{value: a % b}}
  left: {{value: n % b}}
  right: {{value: b % n}}
  whole: {{value: (b % n).to_i}}
"
    );
    let parsers = parsers(&source);
    let computed = |a, b, n| {
        let data = agreed(&parsers, &input(a, b, n)).unwrap();
        let from = data.find(r#""point""#).unwrap();
        data[from..].trim_end_matches('}').to_string()
    };
    assert_eq!(
        computed(1.5, 0.75, 4),
        r#""point":0.5,"below":-0.5,"both":0,"left":0.25,"right":0.75,"whole":0"#
    );
    assert_eq!(
        computed(-2.75, 6.5, 4),
        r#""point":0.25,"below":-0.75,"both":3.75,"left":4,"right":2.5,"whole":2"#
    );
    assert_eq!(
        computed(2.75, 6.5, -4),
        r#""point":0.75,"below":-0.25,"both":2.75,"left":2.5,"right":-1.5,"whole":-1"#
    );
}
