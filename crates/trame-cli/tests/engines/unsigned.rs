//! Numbers of eight bytes without a sign in every engine, where what they
//! are is known: past `2^63`, and in files of Kaitai's suite.

use std::cmp::Ordering;

use trame_testing::agreement::{json, kaitai, source as bytes_of, whole};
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
fn numbers_with_and_without_a_sign_are_in_the_order_of_what_they_are() {
    // Read as they are, and with a number added that 64 bits do not hold
    // with every one of them.
    type Holds = fn(Ordering) -> bool;
    const HOLD: [(&str, Holds); 6] = [
        ("<", Ordering::is_lt),
        ("<=", Ordering::is_le),
        ("==", Ordering::is_eq),
        ("!=", Ordering::is_ne),
        (">=", Ordering::is_ge),
        (">", Ordering::is_gt),
    ];
    let edge = 1_i128 << 63;
    let edges = |ty| match ty {
        "u8" => [0, 1, edge - 1, edge, 2 * edge - 1],
        _ => [-edge, -1, 0, 1, edge - 1],
    };
    for (one, other) in [("u8", "u8"), ("u8", "s8"), ("s8", "u8"), ("s8", "s8")] {
        for added in [0, 1] {
            let ops: String = (HOLD.iter().zip(0..))
                .map(|((op, _), at)| {
                    format!("  - {{id: v{at}, size: 0, if: 'a + {added} {op} b'}}\n")
                })
                .collect();
            let parsers = parsers(&format!(
                "meta: {{id: t, endian: le}}\nseq:\n  - {{id: a, type: {one}}}\n  - {{id: b, type: {other}}}\n{ops}"
            ));
            for (a, b) in edges(one)
                .into_iter()
                .flat_map(|a| edges(other).map(|b| (a, b)))
            {
                let input = [a as u64, b as u64].map(u64::to_le_bytes).concat();
                let data = json(&parsers, &input).expect("two numbers");
                for ((op, holds), at) in HOLD.iter().zip(0..) {
                    let found = data.contains(&format!("\"v{at}\":"));
                    assert_eq!(found, holds((a + added).cmp(&b)), "{a} + {added} {op} {b}");
                }
            }
        }
    }
}

#[test]
fn every_engine_reads_the_greatest_numbers_of_the_suite() {
    let Some(kaitai) = kaitai() else { return };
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
