//! The remainder of floats (`f % 1`), as every engine gives it: what is
//! computed from what was read, and what is read by what it says.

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

#[test]
fn what_is_read_by_a_remainder_of_floats_is_the_same_for_every_engine() {
    // A condition, a size cut from it, one handed to a structure as a
    // float, and one that an array ends on.
    let source = format!(
        "{FIELDS}
  - {{id: half, size: 1, if: a % 1 == 0.5}}
  - {{id: sized, size: (b % n).to_i}}
  - {{id: handed, type: takes(b % 1)}}
  - {{id: until, type: f4, repeat: until, repeat-until: _ % 1 != 0}}
types:
  takes:
    params: [{{id: p, type: f8}}]
    seq: [{{id: v, size: (p * 4).to_i}}]
"
    );
    let parsers = parsers(&source);
    let after = [&[0xee; 1][..], &[0xaa; 3], &[0xbb; 1]].concat();
    let floats = [4.0_f32, -2.0, -2.25, 9.0].map(f32::to_le_bytes).concat();
    let input = [&input(-2.5, 7.25, 4)[..], &after, &floats].concat();
    let parsed = agreed(&parsers, &input).unwrap();
    let from = parsed.find(r#""half""#).unwrap();
    assert_eq!(
        &parsed[from..],
        r#""half":"ee","sized":"aaaaaa","handed":{"v":"bb"},"until":[4,-2,-2.25]}"#
    );
    // 7.25 by -8 leaves -0.75, which is 0 once cut: a size of nothing.
    let input = [&self::input(-2.25, 7.25, -8)[..], &[0xbb; 1], &floats].concat();
    let parsed = agreed(&parsers, &input).unwrap();
    let from = parsed.find(r#""sized""#).unwrap();
    assert!(!parsed.contains("half"), "{parsed}");
    assert_eq!(
        &parsed[from..],
        r#""sized":"","handed":{"v":"bb"},"until":[4,-2,-2.25]}"#
    );
    // By zero what is left is no number, and no size: no match.
    let input = [&self::input(-2.25, 7.25, 0)[..], &[0xbb; 40]].concat();
    assert_eq!(agreed(&parsers, &input), None);
}

/// Where an integer is wanted a remainder of floats is refused as any float
/// is, and where a float is it is a float.
#[test]
fn a_remainder_of_floats_is_a_float_wherever_it_stands() {
    let refused = |size: &str| {
        let source = format!("{FIELDS}  - {{id: body, size: '{size}'}}\n");
        let library = Library::alone(import(&source).unwrap());
        match Parser::new(&library, Engine::Reference) {
            Ok(_) => "none".to_string(),
            Err(error) => error.to_string(),
        }
    };
    for size in ["a % 2", "n % b", "7.5 % 2", "(a % 2) + 1"] {
        let why = refused(size);
        let wanted = "/seq/3/size: a whole number is wanted, and this is a float";
        assert!(why.contains(wanted), "{size}: {why}");
    }
    for size in ["(a % 2).to_i", "(n % b + 1).to_i", "a % 2 > 1 ? 1 : 0"] {
        assert_eq!(refused(size), "none", "{size}");
    }
}
