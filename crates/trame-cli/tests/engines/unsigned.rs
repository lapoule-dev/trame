//! Numbers of eight bytes without a sign in every engine, where what they
//! are is known: past `2^63`, and in files of Kaitai's suite.

use trame_testing::agreement::{kaitai, of_suite, source as bytes_of, whole};
use trame_testing::engines::parsers;

#[test]
fn every_engine_gives_the_answer_that_is_expected_past_the_sign() {
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: a
    type: u8
  - id: more
    size: 'a > 5 ? 1 : 0'
  - id: half
    size: 'a / 2 == 9223372036854775807 ? 1 : 0'
  - id: last
    size: 'a % 10 == 5 ? 1 : 0'
  - id: text
    size: 'a.to_s == \"18446744073709551615\" ? 1 : 0'
  - id: under
    size: '-a < -5 ? 1 : 0'
";
    let parsers = parsers(source);
    let of = |value: u64| {
        let input = [&value.to_le_bytes()[..], b"abcde"].concat();
        whole(&parsers, &input).unwrap()
    };
    assert_eq!(
        of(u64::MAX),
        (
            13,
            r#"{"a":18446744073709551615,"more":"61","half":"62","last":"63","text":"64","under":"65"}"#
                .into()
        )
    );
    assert_eq!(of(25).0, 8 + 3);
    assert_eq!(of(4).0, 8);
}

#[test]
fn every_engine_reads_the_greatest_numbers_of_the_suite() {
    let Some(kaitai) = kaitai() else { return };
    let read = |name: &str| of_suite(&kaitai, name, &format!("{name}.bin"));
    let named = read("enum_long_range_u").expect("a match");
    assert!(
        named.contains(r#"{"name":"long_max","value":18446744073709551615}"#),
        "{named}"
    );
    let named = read("enum_long_range_s").expect("a match");
    assert!(
        named.contains(r#""value":-9223372036854775808}"#),
        "{named}"
    );

    // The greatest number of each size in a file of the suite, and the
    // least and the greatest with a sign after them: each is asked for as
    // what it is, and a byte that the file does not have is wanted when it
    // is not.
    let input = bytes_of(&kaitai, "integers_min_max.bin");
    let source = |asked: &[&str]| {
        let mut source = String::from("meta:\n  id: t\nseq:\n");
        for (name, sign) in [("low", 'u'), ("high", 'u'), ("least", 's'), ("most", 's')] {
            for (size, order) in [
                (1, ""),
                (2, "le"),
                (4, "le"),
                (8, "le"),
                (2, "be"),
                (4, "be"),
                (8, "be"),
            ] {
                source += &format!("  - id: {name}{size}{order}\n    type: {sign}{size}{order}\n");
            }
        }
        for (index, asked) in asked.iter().enumerate() {
            source += &format!("  - id: v{index}\n    size: '({asked}) ? 0 : 1'\n");
        }
        source
    };
    let asked = [
        "high8le == 18446744073709551615",
        "high8le > high4le",
        "high8le > most8le",
        "high8be / 2 == most8be",
        "high8be % 10 == 5",
        "high8le >> 1 == most8le",
        "high8le != least1",
        "least8le < low8le",
        "least8be == -9223372036854775808",
        "high8le + least8le == most8le",
        "high8be - most8be - 1 == most8be",
        "high8le.to_s == \"18446744073709551615\"",
    ];
    let read = whole(&parsers(&source(&asked)), &input);
    assert_eq!(read.map(|(end, _)| end), Some(input.len()));
    // Each of them is looked at.
    for index in 0..asked.len() {
        let not = format!("not ({})", asked[index]);
        let mut other = asked;
        other[index] = &not;
        assert_eq!(whole(&parsers(&source(&other)), &input), None, "{not}");
    }
}
