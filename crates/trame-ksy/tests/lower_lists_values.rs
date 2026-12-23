//! Floats, lists of numbers, choices and computed cases, lowered: what a
//! description says with them, read by the reference engine. What each
//! gives was worked out by hand from the bytes.

use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library::alone(import(source).unwrap_or_else(|error| panic!("{error}\n{source}")))
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| {
        let refused: Vec<String> = refused.iter().map(|one| one.to_string()).collect();
        panic!("{refused:?}\n{source}")
    })
}

/// What a description says that no plan holds, by name.
fn refused(source: &str) -> Vec<String> {
    let all = lower(&library(source)).expect_err("refused");
    all.iter().map(|one| one.to_string()).collect()
}

/// The data of an input that a description matches. Nothing when it does
/// not.
fn read(source: &str, input: &[u8]) -> Option<String> {
    let lowered = lowered(source);
    let parsed = plan::run(&lowered.plan, input).unwrap()?;
    Some(json(&lowered, &parsed, input).unwrap())
}

/// The fields `fields`, then a byte that is read when a condition holds.
fn asking(fields: &str, more: &str, cond: &str) -> String {
    let cond = cond.replace('\'', "''");
    format!(
        "meta: {{id: t, endian: le}}\nseq:\n{fields}  - {{id: yes, type: u1, if: '{cond}'}}\n{more}"
    )
}

/// What a condition is on these bytes: nothing when they are no match.
#[track_caller]
fn holds(fields: &str, more: &str, cond: &str, input: &[u8]) -> Option<bool> {
    let mut input = input.to_vec();
    input.push(0x77);
    let data = read(&asking(fields, more, cond), &input)?;
    Some(data.contains(r#""yes":119"#))
}

/// Holds each condition to what it is on these bytes.
#[track_caller]
fn all_hold(fields: &str, more: &str, input: &[u8], conds: &[(&str, Option<bool>)]) {
    for (cond, wanted) in conds {
        assert_eq!(holds(fields, more, cond, input), *wanted, "{cond}");
    }
}

/// The bytes of these floats, of four bytes each.
fn singles(floats: &[f32]) -> Vec<u8> {
    floats.iter().flat_map(|one| one.to_le_bytes()).collect()
}

const SINGLES: &str = "  - {id: n, type: u1}
  - {id: a, type: f4, repeat: expr, repeat-expr: n}
";

/// How many floats there are, and these floats.
fn counted(floats: &[f32]) -> Vec<u8> {
    let count = [floats.len() as u8];
    [&count[..], &singles(floats)].concat()
}

#[test]
fn the_least_and_the_greatest_of_an_array_of_floats() {
    let input = counted(&[1.5, -2.25, 8.0, 3.0]);
    all_hold(
        SINGLES,
        "",
        &input,
        &[
            ("a.max == 8", Some(true)),
            ("a.max > 8", Some(false)),
            ("a.min == -2.25", Some(true)),
            ("a.max - a.min == 10.25", Some(true)),
            ("a.max.to_i == 8 and a.min.to_i == -2", Some(true)),
            ("a.first == 1.5 and a.last == 3", Some(true)),
            ("a[n - 2] == a.max", Some(true)),
        ],
    );
    // The two of one element are that element, whatever it is.
    let alone = |float: f32, cond: &str| holds(SINGLES, "", cond, &counted(&[float]));
    assert_eq!(alone(2.5, "a.min == 2.5 and a.max == 2.5"), Some(true));
    assert_eq!(alone(f32::NAN, "a.max == a.max"), Some(false));
    // An array of none has neither, only where it is asked for.
    assert_eq!(holds(SINGLES, "", "a.max > 1", &[0]), None);
    assert_eq!(holds(SINGLES, "", "n > 0 and a.max > 1", &[0]), Some(false));
}

#[test]
fn what_is_not_a_number_is_neither_the_least_nor_the_greatest() {
    for floats in [
        [f32::NAN, 1.0, 2.0],
        [1.0, f32::NAN, 2.0],
        [1.0, 2.0, f32::NAN],
    ] {
        let input = counted(&floats);
        for cond in ["a.max > 0", "a.min > 0"] {
            assert_eq!(holds(SINGLES, "", cond, &input), None, "{cond} {floats:?}");
        }
        // Not asked for, it stops nothing.
        assert_eq!(
            holds(SINGLES, "", "n == 2 and a.max > 0", &input),
            Some(false)
        );
    }
    // Infinities have their place, and the two zeros one.
    let wide = counted(&[f32::INFINITY, 1.0, f32::NEG_INFINITY]);
    assert_eq!(
        holds(SINGLES, "", "a.max > 1.0e300 and a.min < -1.0e300", &wide),
        Some(true)
    );
    let zeros = counted(&[-0.0, 0.0]);
    assert_eq!(
        holds(SINGLES, "", "a.max == 0 and a.min == 0", &zeros),
        Some(true)
    );
}

/// The greatest so far, asked while the array is read, and by a structure
/// that reads it for another.
#[test]
fn the_greatest_of_floats_is_kept_as_they_are_read() {
    let until = "  - {id: a, type: f8, repeat: until, repeat-until: 'a.max >= 4'}\n";
    let bytes =
        |floats: &[f64]| -> Vec<u8> { floats.iter().flat_map(|one| one.to_le_bytes()).collect() };
    let input = bytes(&[1.0, 3.5, 4.0]);
    assert_eq!(
        holds(until, "", "a.size == 3 and a.max == 4", &input),
        Some(true)
    );
    let inside = "  - {id: s, type: part}\n";
    let part =
        "types:\n  part:\n    seq:\n      - {id: a, type: f8, repeat: expr, repeat-expr: 2}\n";
    let input = bytes(&[1.0, 3.5]);
    all_hold(
        inside,
        part,
        &input,
        &[
            ("s.a.max == 3.5", Some(true)),
            ("s.a.min + s.a.max == 4.5", Some(true)),
        ],
    );
}

const HEAD: &str = "  - {id: n, type: s1}\n  - {id: f, type: f4}\n";

/// A small number and a float.
fn head(n: i8, f: f32) -> Vec<u8> {
    [&[n as u8][..], &f.to_le_bytes()].concat()
}

#[test]
fn a_list_of_floats_written_out_is_asked_as_any_list() {
    all_hold(
        HEAD,
        "instances:\n  l: {value: '[f, 0.5, n]'}\n",
        &head(3, 1.5),
        &[
            ("[1.5, 2.5].max == 2.5", Some(true)),
            ("[1.5, 2.5].min == 1.5", Some(true)),
            ("[1.5, 2.5].first == 1.5", Some(true)),
            ("[1.5, 2.5].last == 2.5", Some(true)),
            ("[1.5, 2.5][1] == 2.5", Some(true)),
            ("[1.5, 2.5][n - 2] == 2.5", Some(true)),
            ("[1.5, 2.5][n] == 2.5", None),
            ("[1.5, 2.5][2] == 2.5", None),
            ("[1.5, 2.5][-1] == 2.5", None),
            ("[1.5, 2.5].size == 2", Some(true)),
            ("[f, 2.5].size == 2", Some(true)),
            // An integer beside a float is a float.
            ("[f, 0.5, n].max == 3", Some(true)),
            ("[f, 0.5, n].max / 2 == 1.5", Some(true)),
            ("[f, 0.5, n].last / 2 == 1.5", Some(true)),
            ("[3, f].first / 2 == 1.5", Some(true)),
            ("[3, f][n - 3] / 2 == 1.5", Some(true)),
            ("[2, 1.5].max / 4 == 0.5", Some(true)),
            ("[f, 0.5, n].min == 0.5", Some(true)),
            ("[f, 0.5, n].max.to_i == 3", Some(true)),
            // By a name.
            ("l.max == 3 and l.min == 0.5", Some(true)),
            ("l[n - 3] == f and l.last == n", Some(true)),
        ],
    );
    // What is not a number has no place among others.
    let wrong = head(1, f32::NAN);
    all_hold(
        HEAD,
        "",
        &wrong,
        &[
            ("[f, 0.5].max == 0.5", None),
            ("[0.5, f].min == 0.5", None),
            ("[f].max == f", Some(false)),
            ("[0.5, f].first == 0.5", Some(true)),
            ("[0.5, f][0] == 0.5", Some(true)),
            ("n == 2 and [0.5, f].min == 0.5", Some(false)),
        ],
    );
}

#[test]
fn a_list_of_floats_is_built_before_it_is_asked() {
    for list in ["[f, 6 / n]", "[f, 6 % n]", "[f, [1, 2, 3][n]]"] {
        for asked in [
            ".first == f",
            "[0] == f",
            ".size == 2",
            ".min <= f",
            "[n - n] == f",
        ] {
            let cond = format!("{list}{asked}");
            let there = match list.contains("[n]") {
                true => 1,
                false => 6,
            };
            assert_eq!(
                holds(HEAD, "", &cond, &head(there, 1.5)),
                Some(true),
                "{cond}"
            );
            let lost = match list.contains("[n]") {
                true => 3,
                false => 0,
            };
            assert_eq!(holds(HEAD, "", &cond, &head(lost, 1.5)), None, "{cond}");
        }
    }
}

/// Where an integer is wanted, the least of floats is refused as any float.
#[test]
fn a_float_of_a_list_is_no_integer() {
    for size in ["a.max", "[1.5, n].max", "[1.5, n][0]", "[1.5, n].first"] {
        let source = format!(
            "meta: {{id: t, endian: le}}\nseq:\n{SINGLES}  - {{id: body, size: '{size}'}}\n"
        );
        assert_eq!(
            refused(&source),
            ["t/body: expr/a float where an integer is wanted"],
            "{size}"
        );
    }
}
