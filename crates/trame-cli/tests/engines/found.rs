//! What the properties of `drawn` found, each made as small as it can be:
//! a condition that holds of what is read, as the reader that Kaitai writes
//! in Python says, and that a plan did not find so. And values where no
//! property would see that all engines, a plan and the data are wrong alike.

use trame_testing::agreement::{json, whole};
use trame_testing::engines::{parsers, read};
use trame_testing::inputs::long;

/// Fields, the bytes they are read from, and a condition that holds then.
const HOLD: &[(&str, &[u8], &str)] = &[
    // A string compared in the condition of a value that is compared.
    (
        "{id: a, terminator: 0}",
        &[0],
        r#"("a" == ["", "b"][a.length] ? [1].as<bytes> : a) == [].as<bytes>"#,
    ),
    // Bits that go round to the right and to the left.
    (
        "{id: n, type: u1}
  - {id: a, size: 1, process: ror(n)}
  - {id: b, size: 1, process: ror(3)}
  - {id: c, size: 1, process: rol(3)}",
        &[3, 1, 1, 1],
        "a == [0x20].as<bytes> and b == [0x20].as<bytes> and c == [8].as<bytes>",
    ),
    // The end of a list, and a text that is written backwards.
    (
        "{id: a, type: u1, repeat: expr, repeat-expr: 3}
  - {id: s, type: strz}",
        b"\x01\x02\x03ba\0",
        r#"a.last == 3 and [a[0], 2].last == 2 and s == "ab".reverse"#,
    ),
];

#[test]
fn a_plan_finds_what_the_data_says() {
    for (fields, input, cond) in HOLD {
        let source = format!(
            "meta: {{id: t, endian: le, encoding: ASCII}}
seq:
  - {fields}
  - {{id: there, size: 0, if: '{cond}'}}
  - {{id: not_there, size: 0, if: 'not ({cond})'}}
instances: {{said: {{value: '{cond}'}}}}
"
        );
        let data = read(&source, input);
        let holds = data.ends_with(r#","there":"","said":true}"#);
        assert!(holds, "{cond}\n{data}");
    }
}

#[test]
fn a_text_that_writes_more_than_64_bits_hold_is_no_number_of_a_plan() {
    // Each radix, whether it is known before a file or not. The data gives
    // the number, and the plan that asks for it does not take the file.
    let read_by = |radix: &str, text: &str| {
        let source = format!(
            "meta: {{id: t, encoding: ASCII}}
seq:
  - {{id: v, type: strz}}
  - {{id: there, size: 0, if: 'v.to_i({radix}) != 1'}}
"
        );
        read(&source, format!("{text}\0").as_bytes()) != "no match"
    };
    for (radix, most, past) in [
        (10, "9223372036854775807", "9223372036854775808"),
        (16, "7fffffffffffffff", "8000000000000000"),
        (36, "1y2p0ij32e8e7", "1y2p0ij32e8e8"),
    ] {
        for radix in [format!("{radix}"), format!("v.length * 0 + {radix}")] {
            assert!(read_by(&radix, most), "{radix}");
            assert!(read_by(&radix, &format!("-{most}")), "{radix}");
            assert!(read_by(&radix, &format!("{}{most}", "0".repeat(30))));
            assert!(!read_by(&radix, past), "{radix}");
            assert!(!read_by(&radix, &format!("-{past}0")), "{radix}");
            assert!(!read_by(&radix, &"1".repeat(65)), "{radix}");
        }
    }
}

#[test]
fn a_byte_is_asked_for_inside_of_its_bytes_only() {
    let source = "
meta: {id: t}
seq:
  - {id: n, type: s1}
  - {id: b, size: 2}
  - {id: there, size: 0, if: 'b[n] != 300'}
";
    let held = |at: &i8| read(source, &[*at as u8, 1, 2, 3]) != "no match";
    let found: Vec<i8> = (-2..5).filter(held).collect();
    assert_eq!(found, [0, 1]);
}

#[test]
fn a_number_is_held_to_each_thing_that_valid_says() {
    for (valid, kept) in [
        ("5", &[5][..]),
        ("{min: 5}", &[5, 6, 7]),
        ("{max: 5}", &[3, 4, 5]),
        ("{min: 4, max: 5}", &[4, 5]),
        ("{any-of: [4, 6, 3]}", &[3, 4, 6]),
        ("{expr: _ != 5}", &[3, 4, 6, 7]),
    ] {
        for ty in ["u1", "s8", "u8"] {
            let source = format!(
                "{{meta: {{id: t, endian: le}}, seq: [{{id: v, type: {ty}, valid: {valid}}}]}}"
            );
            let held = |value: &u8| read(&source, &long(&[*value])) != "no match";
            let found: Vec<u8> = (3..8).filter(held).collect();
            assert_eq!(found, kept, "{source}");
        }
    }
}

#[test]
fn a_quotient_is_rounded_down_in_a_plan_and_in_the_data() {
    let parsers = parsers(
        "
meta: {id: t}
seq:
  - {id: a, type: s1}
  - {id: b, type: s1}
  - {id: q, type: s1}
  - {id: r, type: s1}
  - {id: there, size: 0, if: a / b == q and a % b == r}
instances: {quotient: {value: a / b}, rest: {value: a % b}}
",
    );
    for a in -7..8_i8 {
        for b in [-3, -2, -1, 1, 2, 3_i8] {
            let q = (f32::from(a) / f32::from(b)).floor() as i8;
            let r = a - b * q;
            let data = json(&parsers, &[a, b, q, r].map(|one| one as u8)).unwrap();
            let said = format!(r#""there":"","quotient":{q},"rest":{r}}}"#);
            assert!(data.ends_with(&said), "{data}");
        }
    }
}

#[test]
fn of_the_cases_that_are_the_value_the_first_is_taken() {
    let parsers = parsers(
        "
meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: a, type: u1}
  - {id: b, type: u1}
  - {id: c, type: u1}
  - id: v
    type: {switch-on: n, cases: {a: one, _: other, b: two, c: three}}
types:
  one: {seq: [{id: at, size: 1}]}
  two: {seq: [{id: at, size: 2}]}
  three: {seq: [{id: at, size: 3}]}
  other: {seq: [{id: at, size: 0}]}
",
    );
    for drawn in 0..8_u8 {
        let case = |at: u8| 5 + (drawn >> at & 1);
        let input = [5, case(0), case(1), case(2), 1, 2, 3];
        let first = input[1..4].iter().zip(1..).find(|(case, _)| **case == 5);
        let first = first.map_or(0, |(_, at)| at);
        let (end, _) = whole(&parsers, &input).unwrap();
        assert_eq!(end, 4 + first, "{input:?}");
    }
}
