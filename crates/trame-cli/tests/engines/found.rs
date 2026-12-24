//! What the properties of `drawn` found, each made as small as it can be:
//! a condition that holds of what is read, as the reader that Kaitai writes
//! in Python says, and that a plan did not find so.

use trame_testing::engines::read;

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
