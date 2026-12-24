//! What the properties of `drawn` found, each made as small as it can be:
//! a condition that holds of what is read, as the reader that Kaitai writes
//! in Python says, and that a plan did not find so.

use trame_testing::engines::read;
use trame_testing::inputs::long;

/// Fields, the bytes they are read from, and a condition that holds then.
const HOLD: &[(&str, &[u8], &str)] = &[
    // A string compared in the condition of a value that is compared.
    (
        "{id: a, terminator: 0}",
        &[0],
        r#"("a" == ["", "b"][a.length] ? [1].as<bytes> : a) == [].as<bytes>"#,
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
