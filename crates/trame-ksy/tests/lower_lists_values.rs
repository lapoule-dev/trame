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
        "meta: {{id: t, endian: le}}\nseq:\n{fields}  - {{id: 'yes', type: u1, if: '{cond}'}}\n{more}"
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

/// What a field chosen by its type is on these bytes, as JSON. Nothing
/// when they are no match.
#[track_caller]
fn chosen(fields: &str, on: &str, cases: &str, more: &str, input: &[u8]) -> Option<String> {
    let source = format!(
        "meta: {{id: t, endian: le}}\nseq:\n{fields}  - {{id: z, type: {{switch-on: '{on}', cases: {{{cases}}}}}}}\n{more}"
    );
    let data = read(&source, input)?;
    let at = data.find(r#""z":"#).map(|at| at + 4);
    Some(at.map_or(String::new(), |at| {
        let rest = &data[at..];
        let end = rest.find([',', '}']).unwrap_or(rest.len());
        rest[..end].to_string()
    }))
}

#[test]
fn a_choice_made_on_a_float_compares_floats() {
    let z = |f: f32, cases: &str| {
        let input = [&f.to_le_bytes()[..], &[1, 2, 3, 4]].concat();
        chosen("  - {id: f, type: f4}\n", "f", cases, "", &input).unwrap()
    };
    const CASES: &str = "1.5: u1, 2: u2, -0.5: u4, 0: s1";
    assert_eq!(z(1.5, CASES), "1");
    assert_eq!(z(2.0, CASES), "513");
    assert_eq!(z(-0.5, CASES), "67305985");
    // The two zeros are one number.
    assert_eq!(z(0.0, CASES), "1");
    assert_eq!(z(-0.0, CASES), "1");
    assert_eq!(z(-0.0, "-0.0: u2"), "513");
    assert_eq!(z(0.0, "-0.0: u2"), "513");
    // Neither of them: nothing is read, or the default.
    for none in [2.5, f32::NAN, f32::INFINITY] {
        assert_eq!(z(none, CASES), "", "{none}");
        assert_eq!(z(none, "_: u1, 1.5: u2"), "1", "{none}");
    }
    assert_eq!(z(1.5, "_: u1, 1.5: u2"), "513");
    // A case beside the float that the four bytes hold is not that float.
    assert_eq!(z(0.1, "0.1: u2, _: u1"), "1");
}

#[test]
fn a_choice_with_a_case_that_is_a_float_is_one_of_floats() {
    let fields = "  - {id: n, type: u1}\n";
    let z = |n: u8, cases: &str| chosen(fields, "n", cases, "", &[n, 1, 2]).unwrap();
    assert_eq!(z(2, "1.5: u1, 2.0: u2"), "513");
    assert_eq!(z(1, "1.5: u1, 2.0: u2"), "");
    assert_eq!(z(2, "1.5: u1, n / 1.0: u2"), "513");
    assert_eq!(z(2, "n - 0.5: u1, n: u2"), "513");
}

const THREE: &str = "  - {id: n, type: u1}\n  - {id: a, type: u1}\n  - {id: b, type: u1}\n";

#[test]
fn a_case_may_be_worked_out() {
    let more = "instances:\n  one: {value: a + 1}\n  two: {value: b * 2}\n";
    let z = |head: [u8; 3], on: &str, cases: &str| {
        chosen(THREE, on, cases, more, &[&head[..], &[1, 2, 3, 4]].concat())
    };
    let some = |text: &str| Some(text.to_string());
    const CASES: &str = "a: u1, b: u2, _: u4";
    assert_eq!(z([5, 5, 6], "n", CASES), some("1"));
    assert_eq!(z([5, 6, 5], "n", CASES), some("513"));
    assert_eq!(z([5, 6, 7], "n", CASES), some("67305985"));
    // Two that are the same: the first of them is the one.
    assert_eq!(z([5, 5, 5], "n", CASES), some("1"));
    // The default is last wherever it is written.
    assert_eq!(z([5, 6, 5], "n", "_: u4, b: u2"), some("513"));
    // With none, nothing is read.
    assert_eq!(z([5, 6, 7], "n", "a: u1, b: u2"), some(""));
    // Beside cases that are written, through instances, and by a sum.
    assert_eq!(z([5, 4, 0], "n", "one: u1, two: u2, 9: u4"), some("1"));
    assert_eq!(z([8, 4, 4], "n", "one: u1, two: u2, 9: u4"), some("513"));
    assert_eq!(
        z([9, 4, 0], "n", "one: u1, two: u2, 9: u4"),
        some("67305985")
    );
    assert_eq!(z([4, 2, 1], "n - 1", "a + b: u1, a: u2"), some("1"));
    // Conditions.
    let bools = "a == b: u1, n == 5: u2";
    assert_eq!(z([5, 1, 1], "n < 7", bools), some("1"));
    assert_eq!(z([5, 1, 2], "n < 7", bools), some("513"));
    assert_eq!(z([9, 1, 2], "n < 7", bools), some("1"));
    assert_eq!(z([9, 1, 1], "n < 7", bools), some("513"));
}

/// Kaitai compares with a case only once those before it were not the one.
#[test]
fn a_case_is_worked_out_only_when_it_is_reached() {
    let z = |head: [u8; 3], cases: &str| {
        chosen(THREE, "n", cases, "", &[&head[..], &[1, 2, 3, 4]].concat())
    };
    let some = |text: &str| Some(text.to_string());
    const CASES: &str = "a: u1, 10 / b: u2, 3: u4";
    assert_eq!(z([5, 5, 0], CASES), some("1"));
    assert_eq!(z([5, 4, 2], CASES), some("513"));
    assert_eq!(z([3, 4, 2], CASES), some("67305985"));
    // What cannot be worked out is no match, where it is.
    assert_eq!(z([3, 4, 0], CASES), None);
    assert_eq!(z([3, 4, 0], "3: u4, 10 / b: u2"), some("67305985"));
    const PLACE: &str = "a: u1, '[7, 8][b]': u2, _: u4";
    assert_eq!(z([5, 5, 2], PLACE), some("1"));
    assert_eq!(z([8, 5, 1], PLACE), some("513"));
    assert_eq!(z([8, 5, 0], PLACE), some("67305985"));
    assert_eq!(z([8, 5, 2], PLACE), None);
}

#[test]
fn a_case_may_be_an_enum_or_a_number_without_a_sign() {
    let source = "meta: {id: t, endian: le}
seq:
  - {id: k, type: u1, enum: kind}
  - {id: l, type: u1, enum: kind}
  - {id: z, type: {switch-on: k, cases: {'l': u1, 'kind::two': u2, _: u4}}}
enums:
  kind: {1: one, 2: two}
";
    let z = |head: [u8; 2]| read(source, &[&head[..], &[1, 2, 3, 4]].concat()).unwrap();
    assert!(z([1, 1]).ends_with(r#""z":1}"#), "{}", z([1, 1]));
    assert!(z([2, 1]).ends_with(r#""z":513}"#));
    assert!(z([2, 2]).ends_with(r#""z":1}"#));
    assert!(z([3, 1]).ends_with(r#""z":67305985}"#));
    let fields = "  - {id: w, type: u8}\n  - {id: v, type: s8}\n";
    let wide = |w: u64, v: i64, cases: &str| {
        let input = [&w.to_le_bytes()[..], &v.to_le_bytes(), &[1, 2, 3, 4]].concat();
        chosen(fields, "w", cases, "", &input).unwrap()
    };
    // The same 64 bits, and not the same number.
    assert_eq!(wide(u64::MAX, -1, "v: u1, _: u2"), "513");
    assert_eq!(wide(7, 7, "v: u1, _: u2"), "1");
    assert_eq!(wide(u64::MAX, -1, "w - 0: u1, _: u2"), "1");
    assert_eq!(
        wide(u64::MAX, 0, "v: u1, 0xffffffffffffffff: u2, _: u4"),
        "513"
    );
}

/// The order of the bytes is a choice as well.
#[test]
fn the_byte_order_may_be_chosen_by_a_case_that_is_worked_out() {
    let source = "meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: f, type: f4}
  - {id: s, type: sub}
types:
  sub:
    meta: {endian: {switch-on: ON, cases: {A: le, B: be}}}
    seq: [{id: v, type: u2}]
";
    let v = |on: &str, a: &str, b: &str, n: u8, f: f32| {
        let source = source.replace("ON", on).replace("A:", &format!("{a}:"));
        let source = source.replace("B:", &format!("{b}:"));
        read(&source, &[&[n][..], &f.to_le_bytes(), &[1, 2]].concat())
    };
    let ends = |data: Option<String>, v: &str| {
        data.is_some_and(|data| data.ends_with(&format!(r#""s":{{"v":{v}}}}}"#)))
    };
    assert!(ends(v("_root.n", "'_root.f.to_i'", "2", 3, 3.0), "513"));
    assert!(ends(v("_root.n", "'_root.f.to_i'", "2", 2, 3.0), "258"));
    assert!(ends(v("_root.f", "1.5", "2", 0, 1.5), "513"));
    assert!(ends(v("_root.f", "1.5", "2", 0, 2.0), "258"));
}

/// Each element of a repeated field chooses, and what each compares with
/// may change from one to the next.
#[test]
fn each_element_chooses_among_cases_that_are_worked_out() {
    let source = "meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: z, type: {switch-on: n, cases: {'_index': u2, 'n + 1': u4, _: u1}}, repeat: expr, repeat-expr: 3}
";
    assert_eq!(
        read(source, &[1, 9, 1, 2, 8]).unwrap(),
        r#"{"n":1,"z":[9,513,8]}"#
    );
}

/// A choice with bit fields is made once for all the elements.
#[test]
fn bits_may_be_chosen_by_a_case_that_is_worked_out() {
    let source = |on: &str| {
        format!(
            "meta: {{id: t, endian: le, bit-endian: be}}
seq:
  - {{id: n, type: u1}}
  - {{id: f, type: f4}}
  - {{id: z, type: {{switch-on: {on}, cases: {{'n * 2': b4, 1.5: b12, _: u1}}}}, repeat: expr, repeat-expr: 2}}
"
        )
    };
    let z = |on: &str, n: u8, f: f32| {
        let input = [&[n][..], &f.to_le_bytes(), &[0x12, 0x34, 0x56]].concat();
        let data = read(&source(on), &input).unwrap();
        data[data.find("[").unwrap()..].to_string()
    };
    assert_eq!(z("f", 1, 2.0), "[1,2]}");
    assert_eq!(z("f", 1, 1.5), "[291,1110]}");
    assert_eq!(z("f", 1, 1.0), "[18,52]}");
    assert_eq!(z("n", 0, 1.0), "[1,2]}");
    assert_eq!(z("n", 1, 1.0), "[18,52]}");
}

/// Strings and bytes have cases that are worked out as numbers have.
#[test]
fn a_case_may_be_a_string_or_bytes_that_are_read() {
    let fields = "  - {id: s, type: str, size: 2, encoding: ASCII}
  - {id: d, type: str, size: 2, encoding: ASCII}
  - {id: b, size: 2}
";
    let z = |head: &[u8; 6], on: &str, cases: &str| {
        chosen(fields, on, cases, "", &[&head[..], &[1, 2, 3, 4]].concat()).unwrap()
    };
    const CASES: &str = "'\"ab\"': u1, d: u2, _: u4";
    assert_eq!(z(b"abab--", "s", CASES), "1");
    assert_eq!(z(b"cdcd--", "s", CASES), "513");
    assert_eq!(z(b"cdce--", "s", CASES), "67305985");
    const BYTES: &str = "'[0x61, 0x62]': u1, b: u2, _: u4";
    assert_eq!(z(b"--xyxy", "b", BYTES), "513");
    assert_eq!(z(b"--xyab", "b", BYTES), "1");
}

/// A number of a choice is read from the stream of the field, whatever the
/// field says of its bytes: Kaitai looks at neither.
#[test]
fn a_number_of_a_choice_is_read_as_if_its_field_had_no_size() {
    let source = |said: &str, more: &str| {
        format!(
            "meta: {{id: t, endian: le, bit-endian: be}}
seq:
  - {{id: n, type: u1}}
  - {{id: z, {said}, type: {{switch-on: n, cases: {{1: u1, 2: s2, 3: b4, 4: f4, 5: pair}}}}}}
  - {{id: after, type: u1}}
{more}types:
  pair: {{seq: [{{id: a, type: u1}}]}}
"
        )
    };
    let of = |said: &str, input: &[u8]| read(&source(said, ""), input);
    let some = |text: &str| Some(text.to_string());
    let sized = "size: 3";
    // The byte after it is the next field.
    assert_eq!(of(sized, &[1, 7, 8]), some(r#"{"n":1,"z":7,"after":8}"#));
    assert_eq!(
        of(sized, &[2, 255, 255, 8]),
        some(r#"{"n":2,"z":-1,"after":8}"#)
    );
    assert_eq!(of(sized, &[3, 0x7f, 8]), some(r#"{"n":3,"z":7,"after":8}"#));
    // More bytes than the size says, or a size that is no number.
    let float = [4, 0, 0, 0x80, 0x3f, 8];
    for said in ["size: 1", "size: 9", "size: 6 / (n - 4)", "size-eos: true"] {
        let data = of(said, &float).unwrap();
        assert!(data.ends_with(r#""after":8}"#), "{said}: {data}");
    }
    // A structure and what no case names have the size.
    assert_eq!(
        of(sized, &[5, 7, 1, 1, 8]),
        some(r#"{"n":5,"z":{"a":7},"after":8}"#)
    );
    assert_eq!(
        of(sized, &[6, 7, 1, 1, 8]),
        some(r#"{"n":6,"z":"070101","after":8}"#)
    );
    assert_eq!(of("size: 6 / (n - 5)", &[5, 7, 8]), None);
    // Neither decoded, nor ended by a byte.
    let decoded = "size: 1, process: xor(0xff)";
    assert_eq!(of(decoded, &[1, 7, 8]), some(r#"{"n":1,"z":7,"after":8}"#));
    assert_eq!(
        of(decoded, &[5, 7, 8]),
        some(r#"{"n":5,"z":{"a":248},"after":8}"#)
    );
    assert_eq!(
        of("terminator: 8", &[1, 7, 8]),
        some(r#"{"n":1,"z":7,"after":8}"#)
    );
}

/// Where such an array has its elements, and where the stream stands
/// after one, is found as they are read.
#[test]
fn the_elements_of_such_a_choice_are_where_they_were_read() {
    let source = "meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: z, size: 2, type: {switch-on: '_index', cases: {0: u1, 1: pair}}, repeat: expr, repeat-expr: n}
  - {id: at, size: 0, if: '_io.pos == 6 and z[1].as<pair>.a == 7'}
  - {id: after, type: u1}
types:
  pair: {seq: [{id: a, type: u1}]}
";
    assert_eq!(
        read(source, &[3, 1, 7, 2, 3, 4, 5]),
        Some(r#"{"n":3,"z":[1,{"a":7},"0304"],"at":"","after":5}"#.into())
    );
}

#[test]
fn bits_of_a_choice_are_repeated_as_if_their_field_had_no_size() {
    let source = |repeat: &str| {
        format!(
            "meta: {{id: t, bit-endian: be}}
seq:
  - {{id: n, type: u1}}
  - {{id: z, size: 1, type: {{switch-on: n, cases: {{1: b4, 2: pair}}}}, {repeat}}}
types:
  pair: {{seq: [{{id: a, type: b4}}, {{id: b, type: b4}}]}}
"
        )
    };
    let times = source("repeat: expr, repeat-expr: 3");
    let some = |text: &str| Some(text.to_string());
    assert_eq!(
        read(&times, &[1, 0x12, 0x34]),
        some(r#"{"n":1,"z":[1,2,3]}"#)
    );
    assert_eq!(
        read(&times, &[2, 0x12, 0x34, 0x56]),
        some(r#"{"n":2,"z":[{"a":1,"b":2},{"a":3,"b":4},{"a":5,"b":6}]}"#)
    );
    // What no case names is bytes, as many as the size says.
    assert_eq!(
        read(&times, &[9, 0x12, 0x34, 0x56]),
        some(r#"{"n":9,"z":["12","34","56"]}"#)
    );
    let to_end = source("repeat: eos");
    assert_eq!(
        read(&to_end, &[1, 0x12, 0x34]),
        some(r#"{"n":1,"z":[1,2,3,4]}"#)
    );
    assert_eq!(
        read(&to_end, &[9, 0x12, 0x34]),
        some(r#"{"n":9,"z":["12","34"]}"#)
    );
}

/// Such a choice has no size of its own: a number may be of another.
#[test]
fn a_choice_that_may_be_a_number_has_no_size() {
    let source = |cases: &str| {
        format!(
            "meta: {{id: t, endian: le}}
seq:
  - {{id: n, type: u1}}
  - {{id: z, size: 2, type: {{switch-on: n, cases: {{{cases}}}}}}}
  - {{id: there, size: 0, if: z._sizeof == 2}}
types:
  pair: {{seq: [{{id: a, type: u1}}]}}
"
        )
    };
    assert_eq!(
        read(&source("1: pair"), &[1, 7, 8]),
        Some(r#"{"n":1,"z":{"a":7},"there":""}"#.into())
    );
    assert_eq!(
        refused(&source("1: pair, 2: u1")),
        ["t/there: expr/_sizeof of what has no fixed size"]
    );
}

/// An instance with no position is read where the stream stands: what a
/// choice takes there is a number, whatever size the instance has, and the
/// size of a choice is not asked for by a number.
#[test]
fn such_a_choice_moves_the_stream_by_its_number() {
    let source = "meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
instances:
  x: {size: 0, type: {switch-on: n, cases: {1: u1, 2: u2}}}
  y: {type: u1}
";
    let some = |text: &str| Some(text.to_string());
    assert_eq!(read(source, &[1, 7, 8]), some(r#"{"n":1,"x":7,"y":8}"#));
    assert_eq!(
        read(source, &[2, 7, 8, 9]),
        some(r#"{"n":2,"x":2055,"y":9}"#)
    );
    assert_eq!(read(source, &[3, 7, 8]), some(r#"{"n":3,"x":"","y":7}"#));
    let asked = "meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: z, size: len, type: {switch-on: n, cases: {1: u1}}}
instances:
  len: {type: u1}
";
    assert_eq!(
        refused(asked),
        ["t/len: instance/with no position, asked for by a field that may not ask"]
    );
}

const TWO: &str = "  - {id: n, type: u1}\n  - {id: m, type: s2}\n";

/// Two lists are compared item by item: by the first that differ, and by
/// their sizes when the shorter has none that does.
#[test]
fn two_lists_of_numbers_are_compared_and_put_in_order() {
    let more = "instances:
  mine: {value: '[n, 300]'}
  same: {value: mine}
  fixed: {value: '[2, 3]'}
";
    let input = [2, 0xFE, 0xFF];
    let conds = [
        ("[n, 3] == [2, 3]", Some(true)),
        ("[n, 3] == [3, 3]", Some(false)),
        ("[n, 3] == [2, 4]", Some(false)),
        ("[n, 3] != [2, 3]", Some(false)),
        ("[n, 3] != [2, 4]", Some(true)),
        ("[n, 3] == fixed", Some(true)),
        ("fixed == [3, n]", Some(false)),
        // Larger numbers, and numbers below zero.
        ("[300, n] == [300, 2]", Some(true)),
        ("[300, n] == [300, 3]", Some(false)),
        ("[m, n] < [n, m]", Some(true)),
        ("[n, m] < [m, n]", Some(false)),
        ("mine == same", Some(true)),
        ("mine < [2, 301]", Some(true)),
        // The first items that differ say, whatever comes after.
        ("[n, 9] < [3, 1]", Some(true)),
        ("[n, 9] > [3, 1]", Some(false)),
        ("[n, 9] <= [3, 1]", Some(true)),
        ("[n, 9] >= [3, 1]", Some(false)),
        ("[n, 9] < [2, 10]", Some(true)),
        ("[n, 9] < [2, 9]", Some(false)),
        ("[n, 9] > [2, 9]", Some(false)),
        ("[n, 9] <= [2, 9]", Some(true)),
        ("[n, 9] >= [2, 9]", Some(true)),
        // Of two that are the same as far as the shorter goes, it is the
        // first.
        ("[n] == [2, 3]", Some(false)),
        ("[n] != [2, 3]", Some(true)),
        ("[n] < [2, 3]", Some(true)),
        ("[n] <= [2, 3]", Some(true)),
        ("[n] > [2, 3]", Some(false)),
        ("[n] >= [2, 3]", Some(false)),
        ("[n, 3] < [2]", Some(false)),
        ("[n, 3] >= [2]", Some(true)),
        ("[n, 3] > [2]", Some(true)),
        ("[n+1] > [2, 3]", Some(true)),
        ("[] == [n]", Some(false)),
        ("[] < [n]", Some(true)),
        // Every item is worked out, those that the other list has nothing
        // beside included.
        ("[n, 1 / (n - 2)] == [3, 1]", None),
        ("[n, 1 / (n - 2)] == [2]", None),
        ("[2] < [n, 1 / (n - 2)]", None),
        ("[n, 1 / (n - 1)] == [2, 1]", Some(true)),
    ];
    all_hold(TWO, more, &input, &conds);
}

#[test]
fn lists_of_floats_are_compared_as_floats() {
    let fields = "  - {id: n, type: u1}\n  - {id: x, type: f4}\n";
    let mut input = vec![2];
    input.extend(1.5_f32.to_le_bytes());
    let conds = [
        ("[n, x] == [2.0, 1.5]", Some(true)),
        ("[n, x] == [2, 1]", Some(false)),
        ("[n, x] < [2, 2]", Some(true)),
        ("[x, n] > [1, n]", Some(true)),
        ("[n, 3] < [2, 3.5]", Some(true)),
        // What is the same as nothing is before nothing either.
        ("[n, x % 0] == [2, x % 0]", Some(false)),
        ("[n, x % 0] != [2, x % 0]", Some(true)),
        ("[n, x % 0] <= [2, x % 0]", Some(false)),
        ("[n, x % 0] >= [2, x % 0]", Some(false)),
        ("[n, x % 0] < [3, x % 0]", Some(true)),
    ];
    all_hold(fields, "", &input, &conds);
    // Beside a float an integer is the nearest float, whichever item it is.
    let wide = "  - {id: w, type: u8}\n";
    let input = 9_007_199_254_740_993_u64.to_le_bytes();
    let conds = [
        ("[w, 1] == [9007199254740992, 1]", Some(false)),
        ("[w, 1.0] == [9007199254740992, 1]", Some(true)),
        ("[w, 1] == [9007199254740992, 1.0]", Some(true)),
        ("[w, 1] > [9007199254740992, 1]", Some(true)),
        ("[w, 1.0] > [9007199254740992, 1]", Some(false)),
    ];
    all_hold(wide, "", &input, &conds);
}

/// Numbers of eight bytes without a sign are those they are.
#[test]
fn lists_of_wide_numbers_are_compared_as_those_they_are() {
    let fields = "  - {id: n, type: u1}\n  - {id: w, type: u8}\n";
    let mut input = vec![2];
    input.extend(u64::MAX.to_le_bytes());
    let conds = [
        ("[n, w] == [2, 0xffffffffffffffff]", Some(true)),
        ("[n, w] > [2, 1]", Some(true)),
        ("[n, w] < [2, 1]", Some(false)),
        ("[w] == [n - 3]", Some(false)),
    ];
    all_hold(fields, "", &input, &conds);
}

/// Strings and bytes in lists are compared as they are alone, and refused
/// by the same names.
#[test]
fn lists_of_other_than_numbers_are_compared_as_what_they_are() {
    let fields = "  - {id: n, type: u1}\n  - {id: s, type: str, size: 2, encoding: ASCII}\n";
    let conds = [
        ("[s] == [\"ab\"]", Some(true)),
        ("[s] == [\"ac\"]", Some(false)),
        ("[s, \"x\"] == [\"ab\", \"x\"]", Some(true)),
        ("[[n, 1], [2, n]] == [[2, 1], [2, 2]]", Some(true)),
        ("[[n, 1], [2, n]] < [[2, 1], [2, 3]]", Some(true)),
    ];
    all_hold(fields, "", &[2, b'a', b'b'], &conds);
    assert_eq!(
        refused(&asking(fields, "", "[n] == [s]")),
        ["t/yes: expr/a string compared with no constant"]
    );
}

#[test]
fn the_place_of_a_byte_is_looked_for_in_bytes() {
    let fields = "  - {id: n, type: u1}
  - {id: b, size: 5}
  - {id: none, size: 0}
  - {id: q, type: held}
  - {id: marked, contents: [7, 8]}
  - {id: gone, size: 1, if: n == 9}
  - {id: some, size: 2, repeat: expr, repeat-expr: 2}
  - {id: s, type: str, size: 1, encoding: ASCII}
";
    let more = "types:
  held: {seq: [{id: b, size: 2}, {id: k, type: u1}]}
instances:
  named: {value: b}
  apart: {pos: 1, size: 3}
";
    let input = [2, 5, 2, 255, 2, 0, 4, 6, 6, 7, 8, 1, 2, 3, 4, b'a'];
    let conds = [
        ("b.index_of(5) == 0", Some(true)),
        // The first of two.
        ("b.index_of(2) == 1", Some(true)),
        ("b.index_of(255) == 2", Some(true)),
        ("b.index_of(0) == 4", Some(true)),
        ("b.index_of(77) == -1", Some(true)),
        ("b.index_of(77) == 0", Some(false)),
        // What no byte holds is nowhere.
        ("b.index_of(-1) == -1", Some(true)),
        ("b.index_of(258) == -1", Some(true)),
        ("none.index_of(5) == -1", Some(true)),
        // A number that is read, and one that is worked out.
        ("b.index_of(n) == 1", Some(true)),
        ("b.index_of(n * 2 + 1) == 0", Some(true)),
        ("b.index_of(b[3]) + b.index_of(b.last) == 5", Some(true)),
        ("named.index_of(0) == 4", Some(true)),
        ("apart.index_of(255) == 2", Some(true)),
        // In the bytes of another structure.
        ("q.b.index_of(6) == 1", Some(true)),
        ("q.b.index_of(q.k) == 1", Some(true)),
        ("q.b.index_of(5) == -1", Some(true)),
        ("marked.index_of(8) == 1", Some(true)),
        ("marked.index_of(n) == -1", Some(true)),
        ("some.last.index_of(4) == 1", Some(true)),
        // Bytes that were not read are asked nothing, only where they are.
        ("n == 9 and gone.index_of(1) == 0", Some(false)),
        ("gone.index_of(1) == -1", None),
        // Bytes that a list is.
        ("[7, 9, 9].index_of(9) == 1", Some(true)),
        ("[7, 9].index_of(n) == -1", Some(true)),
        ("[7, n, 2].index_of(2) == 1", Some(true)),
        ("[7, n, 2].index_of(n - 2) == -1", Some(true)),
        ("[7, n].index_of(1 / (n - 2)) == -1", None),
        (
            "[b[0], q.b[1], some.last.first].index_of(6) == 1",
            Some(true),
        ),
        ("[n < 9 ? b[0] : n, 6].index_of(5) == 0", Some(true)),
        ("[].as<bytes>.index_of(1) == -1", Some(true)),
        ("[].as<bytes>.length == 0", Some(true)),
        ("[].as<bytes>.size == 0", Some(true)),
        ("[7, n].length == 2", Some(true)),
    ];
    all_hold(fields, more, &input, &conds);
    // Nothing else is asked for a place.
    for asked in [
        "s.index_of(1)",
        "some.index_of(1)",
        "[300, n].index_of(1)",
        "[n + 1, 2].index_of(1)",
        "n.index_of(1)",
        "[].index_of(1)",
        "[n, 2].as<u1[]>.index_of(1)",
        "[[n], [1]].index_of(1)",
        "[n < 9 ? b[0] : 300, 2].index_of(1)",
        "b.index_of(1, 2)",
    ] {
        let why = refused(&asking(fields, more, &format!("{asked} == 0")));
        assert_eq!(why, ["t/yes: expr/method: index_of"], "{asked}");
    }
}

/// The byte is looked for in the bytes as they are once decoded, and in a
/// stream of their own.
#[test]
fn a_byte_is_looked_for_in_bytes_that_are_decoded() {
    let fields = "  - {id: b, size: 3, process: xor(1)}
  - {id: q, size: 3, type: held, process: xor(2)}
";
    let more = "types:
  held: {seq: [{id: a, type: u1}, {id: b, size-eos: true}]}
";
    let conds = [
        ("b.index_of(6) == 2", Some(true)),
        ("b.index_of(7) == 1", Some(true)),
        ("b.index_of(5) == -1", Some(true)),
        ("q.b.index_of(12) == 1", Some(true)),
        ("q.b.index_of(9) == -1", Some(true)),
    ];
    all_hold(fields, more, &[5, 6, 7, 8, 9, 14], &conds);
}

/// A structure, two arrays of numbers, two of structures, bytes and two
/// arrays of floats: enough to choose between two of each.
const SIDES: &str = "  - {id: n, type: u1}
  - {id: a, type: u1, repeat: expr, repeat-expr: 3}
  - {id: w, type: s2, repeat: expr, repeat-expr: 2}
  - {id: p, type: pt}
  - {id: q, type: pt}
  - {id: ps, type: pt, repeat: expr, repeat-expr: 2}
  - {id: b, size: 2}
  - {id: f, type: f4, repeat: expr, repeat-expr: 2}
";

const OF_SIDES: &str = "types:
  pt: {seq: [{id: x, type: u1}, {id: l, type: u1, repeat: expr, repeat-expr: 2}, {id: g, type: f4}]}
instances:
  one: {value: 'n == 2 ? a : w'}
  again: {value: one}
  held: {value: 'n == 2 ? p : q'}
  under: {value: 'n == 2 ? a : w', if: 'a[0] == 5'}
  list: {value: 'n == 2 ? [n, 7] : [n]'}
";

/// The bytes that [`SIDES`] reads, the first being `n`.
fn sides(n: u8) -> Vec<u8> {
    let mut input = vec![n, 5, 6, 7];
    input.extend([300_i16, -3].iter().flat_map(|item| item.to_le_bytes()));
    for (x, g) in [(10, 0.5_f32), (20, 1.5), (30, 2.5), (40, 3.5)] {
        input.extend([x, x + 1, x + 2]);
        input.extend(g.to_le_bytes());
    }
    input.extend([8, 9]);
    input.extend([0.25_f32, -4.0].iter().flat_map(|item| item.to_le_bytes()));
    input
}

/// What is asked of a choice is asked of the side that is taken.
#[test]
fn a_choice_between_two_things_is_asked_as_the_one_it_takes() {
    let conds = [
        // Arrays, at a place that is written, read or neither.
        ("(n == 2 ? a : w)[1] == (n == 2 ? 6 : -3)", Some(true)),
        ("(n == 2 ? a : w)[n - n] == (n == 2 ? 5 : 300)", Some(true)),
        ("(n == 2 ? a : w).first == (n == 2 ? 5 : 300)", Some(true)),
        ("(n == 2 ? a : w).last == (n == 2 ? 7 : -3)", Some(true)),
        ("(n == 2 ? a : w).size == (n == 2 ? 3 : 2)", Some(true)),
        ("(n == 2 ? a : w).max == (n == 2 ? 7 : 300)", Some(true)),
        ("(n == 2 ? a : w).min == (n == 2 ? 5 : -3)", Some(true)),
        ("(n == 2 ? f : f)[1] == -4.0", Some(true)),
        (
            "(n == 2 ? f : f)[n % 2] * 4 == (n == 2 ? 1 : -16)",
            Some(true),
        ),
        ("(n == 2 ? f : f).max == 0.25", Some(true)),
        // Structures, and arrays of them.
        ("(n == 2 ? p : q).x == (n == 2 ? 10 : 20)", Some(true)),
        ("(n == 2 ? p : q).g == (n == 2 ? 0.5 : 1.5)", Some(true)),
        ("(n == 2 ? p : q).l[1] == (n == 2 ? 12 : 22)", Some(true)),
        ("(n == 2 ? p : ps[1]).x == (n == 2 ? 10 : 40)", Some(true)),
        ("(n == 2 ? ps : ps)[1].x == 40", Some(true)),
        (
            "(n == 2 ? ps : ps)[n % 2].l[0] == (n == 2 ? 31 : 41)",
            Some(true),
        ),
        ("(n == 2 ? ps : ps).last.g == 3.5", Some(true)),
        (
            "(n == 2 ? p : q).as<pt>.l[1] == (n == 2 ? 12 : 22)",
            Some(true),
        ),
        // Bytes, a stream, and lists that are written.
        ("(n == 2 ? b : [n, 1])[1] == (n == 2 ? 9 : 1)", Some(true)),
        (
            "(n == 2 ? b : [n, 1]).index_of(9) == (n == 2 ? 1 : -1)",
            Some(true),
        ),
        ("(n == 2 ? p : q)._io.size == _io.size", Some(true)),
        (
            "(n == 2 ? [n, 8] : [9, 7, n]).last == (n == 2 ? 8 : n)",
            Some(true),
        ),
        // A choice in a choice.
        (
            "(n == 2 ? a : n == 3 ? w : a)[1] == (n == 2 ? 6 : -3)",
            Some(true),
        ),
        (
            "(n == 2 ? (n < 9 ? p : q) : q).x == (n == 2 ? 10 : 20)",
            Some(true),
        ),
        // A computed instance that is one.
        ("one[1] == (n == 2 ? 6 : -3)", Some(true)),
        ("one[n - n] == (n == 2 ? 5 : 300)", Some(true)),
        ("again[1] == one[1] and again.size == one.size", Some(true)),
        ("held.l[1] == (n == 2 ? 12 : 22)", Some(true)),
        ("held.x == (n == 2 ? 10 : 20)", Some(true)),
        ("under[1] == one[1]", Some(true)),
        // The place that one side has may be none of the other.
        ("(n == 2 ? a : w)[2] == 7", None),
    ];
    for n in [2, 3] {
        let input = sides(n);
        let all = conds.len() - 1;
        all_hold(SIDES, OF_SIDES, &input, &conds[..all]);
        let there = holds(SIDES, OF_SIDES, conds[all].0, &input);
        assert_eq!(there, (n == 2).then_some(true));
    }
}

#[test]
fn a_choice_between_two_lists_is_compared_as_the_one_it_takes() {
    let conds = [
        ("(n == 2 ? [n, 7] : [n]) == [2, 7]", [true, false]),
        ("[3] == (n == 2 ? [n, 7] : [n])", [false, true]),
        ("(n == 2 ? [n, 7] : [n]) < [3]", [true, false]),
        ("[3] <= (n == 2 ? [n, 7] : [n])", [false, true]),
        ("list == [2, 7]", [true, false]),
        ("list != (n == 2 ? [n] : [n])", [true, false]),
        (
            "(n == 2 ? [n, 7] : n == 3 ? [n] : [1]) == [3]",
            [false, true],
        ),
    ];
    for (n, place) in [(2, 0), (3, 1)] {
        for (cond, wanted) in conds {
            let held = holds(SIDES, OF_SIDES, cond, &sides(n));
            assert_eq!(held, Some(wanted[place]), "{cond} with {n}");
        }
    }
}

/// What a choice is not asked, neither side is.
#[test]
fn what_a_choice_is_not_asked_is_refused_by_name() {
    let refusals = [
        ("(n == 2 ? a : w) == a", "expr/an array as a value"),
        ("(n == 2 ? a : n)[0] == 1", "expr/element of an array"),
        ("(n == 2 ? p : q).none == 1", "expr/name not found"),
        ("around[1] == 1", "instance/defined by itself"),
    ];
    let more = format!("{OF_SIDES}  around: {{value: 'n == 2 ? around : a'}}\n");
    for (cond, construct) in refusals {
        let why = refused(&asking(SIDES, &more, cond));
        assert!(why[0].ends_with(construct), "{cond}: {why:?}");
    }
}

/// A stream chosen between those of two structures.
#[test]
fn an_instance_is_read_in_the_stream_of_the_side_that_is_taken() {
    let source = "meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: p, size: 3, type: held}
  - {id: q, size: 2, type: held}
  - {id: long, size: 0, if: '(n == 2 ? p : q)._io.size == 3'}
types:
  held: {seq: [{id: x, type: u1}]}
instances:
  there: {io: '(n == 2 ? p : q)._io', pos: 1, type: u1}
";
    let read = |n| read(source, &[n, 1, 2, 3, 4, 5]).unwrap();
    let held = r#""p":{"x":1},"q":{"x":4}"#;
    assert_eq!(read(2), format!(r#"{{"n":2,{held},"long":"","there":2}}"#));
    assert_eq!(read(3), format!(r#"{{"n":3,{held},"there":5}}"#));
}

/// The element of either is the number it is in its own array.
#[test]
fn a_choice_between_arrays_of_two_sorts_of_numbers_keeps_what_each_is() {
    let fields = "  - {id: n, type: u1}
  - {id: a, type: u1, repeat: expr, repeat-expr: 1}
  - {id: w, type: u8, repeat: expr, repeat-expr: 1}
  - {id: s, type: s8, repeat: expr, repeat-expr: 1}
";
    let mut input = vec![3, 7];
    input.extend([0xFF; 16]);
    let conds = [
        ("(n == 2 ? a : w)[0] > 7", Some(true)),
        ("(n == 2 ? a : w)[0] == 0xffffffffffffffff", Some(true)),
        ("(n == 2 ? a : s)[0] < 0", Some(true)),
        ("(n == 2 ? s : w)[0] > 7", Some(true)),
        ("(n == 3 ? s : w)[0] < 0", Some(true)),
        ("(n == 3 ? s : w).last < 0", Some(true)),
    ];
    all_hold(fields, "", &input, &conds);
}

/// Four bytes that are decoded with a key, after what the key names.
fn keyed(key: &str, more: &str) -> String {
    format!(
        "meta: {{id: t, endian: le}}
seq:
  - {{id: n, type: u1}}
  - {{id: salt, size: 2}}
  - {{id: ended, terminator: 0}}
  - {{id: p, type: held}}
  - {{id: gone, size: 1, if: n == 9}}
  - {{id: name, type: str, size: 1, encoding: ASCII}}
  - {{id: fixed, contents: [6, 7]}}
  - {{id: z, size: 4, process: 'xor({key})'{more}}}
types:
  held: {{seq: [{{id: k, size: 3}}]}}
  two: {{seq: [{{id: a, type: u1}}, {{id: b, type: u2}}]}}
instances:
  list: {{value: '[n, 3]'}}
  either: {{value: 'n == 2 ? salt : [n]'}}
"
    )
}

/// What `z` is with such a key: nothing when there is no match.
#[track_caller]
fn unlocked(key: &str, n: u8) -> Option<[u8; 4]> {
    let mut input = vec![n, 0x10, 0x20, 0x31, 0x41, 0x51, 0, 0x02, 0x12, 0x22];
    input.extend((n == 9).then_some(0x77));
    input.extend([b'a', 6, 7, 0, 0, 0, 0]);
    let data = read(&keyed(key, ""), &input)?;
    let at = data.find(r#""z":""#).unwrap() + 5;
    let byte = |at| u8::from_str_radix(&data[at..at + 2], 16).unwrap();
    Some([0, 2, 4, 6].map(|more| byte(at + more)))
}

/// The bytes that are decoded are zeros: what is found is the key, used
/// again from its start.
#[test]
fn a_key_may_be_made_of_bytes_that_are_read() {
    for (key, wanted) in [
        ("[n, 3]", [2, 3, 2, 3]),
        ("[3, n, 4]", [3, 2, 4, 3]),
        ("[n]", [2; 4]),
        ("[1, 2, n, 5, 6]", [1, 2, 2, 5]),
        (
            "[salt[1], p.k.last, ended[n], fixed[1]]",
            [0x20, 0x22, 0x51, 7],
        ),
        ("[n, 300 & 255].as<bytes>", [2, 44, 2, 44]),
        ("list", [2, 3, 2, 3]),
        // Numbers that may be none of a byte, and are.
        ("[n + 1, n * 100]", [3, 200, 3, 200]),
        ("[_io.pos, 1]", [17, 1, 17, 1]),
    ] {
        assert_eq!(unlocked(key, 2), Some(wanted), "{key}");
    }
    // One that is no byte in the file is no key.
    assert_eq!(unlocked("[n * 100, 1]", 3), None);
    assert_eq!(unlocked("[2 - n, 1]", 3), None);
    assert_eq!(unlocked("[2 - n, 1]", 2), Some([0, 1, 0, 1]));
    // Nor is there one where an item is not there.
    assert_eq!(unlocked("[1, salt[n - 1]]", 2), Some([1, 0x20, 1, 0x20]));
    assert_eq!(unlocked("[1, salt[n - 1]]", 3), None);
}

#[test]
fn a_key_may_be_one_of_two() {
    let salt = [0x10, 0x20, 0x10, 0x20];
    for (key, two, three) in [
        ("n == 2 ? salt : [1, 2]", salt, [1, 2, 1, 2]),
        ("n == 3 ? [n, 1] : salt", salt, [3, 1, 3, 1]),
        ("n == 2 ? [7].as<bytes> : [n]", [7; 4], [3; 4]),
        ("either", salt, [3; 4]),
        // Bytes that are not as they stand, of another structure, and
        // those that the description says.
        (
            "n == 2 ? ended : p.k",
            [0x31, 0x41, 0x51, 0x31],
            [0x02, 0x12, 0x22, 0x02],
        ),
        ("n == 2 ? fixed : salt", [6, 7, 6, 7], salt),
        // One of three.
        ("n == 2 ? [n, 1] : n == 3 ? salt : [9]", [2, 1, 2, 1], salt),
        ("n == 2 ? (n < 1 ? [9] : [n, 1]) : salt", [2, 1, 2, 1], salt),
        // Where the stream is once the bytes are read.
        ("_io.pos == 17 ? salt : [n]", salt, salt),
        ("_io.pos == 13 ? salt : [n]", [2; 4], [3; 4]),
    ] {
        assert_eq!(unlocked(key, 2), Some(two), "{key}");
        assert_eq!(unlocked(key, 3), Some(three), "{key}");
    }
    // What the side that is not taken would need is not looked for.
    for key in [
        "n == 3 ? salt : [salt[n - 1]]",
        "n == 2 ? [salt[n - 1]] : n == 3 ? salt : [salt[n - 1]]",
    ] {
        assert_eq!(unlocked(key, 2), Some([0x20; 4]), "{key}");
        assert_eq!(unlocked(key, 3), Some(salt), "{key}");
        assert_eq!(unlocked(key, 9), None, "{key}");
    }
    // Bytes that were not read are no key, nor are none.
    assert_eq!(unlocked("n > 2 ? gone : salt", 2), Some(salt));
    assert_eq!(unlocked("n > 2 ? gone : salt", 3), None);
    assert_eq!(unlocked("n > 2 ? gone : salt", 9), Some([0x77; 4]));
}

/// A type is read in what such a key gives, each element of a field that is
/// repeated has the key made again, and so does an instance.
#[test]
fn what_is_decoded_with_a_key_that_is_made_is_read_as_any_bytes() {
    let source = "meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: z, size: 3, process: 'xor([n, 1])', type: two}
  - {id: s, size: 1, process: 'xor([n + 0 == 2 ? n : s.last[0]])', repeat: expr, repeat-expr: 2}
types:
  two: {seq: [{id: a, type: u1}, {id: b, type: u2}]}
instances:
  x: {pos: 1, size: 2, process: 'xor([n, z.a])'}
";
    assert_eq!(
        read(source, &[2, 7, 1, 2, 8, 9]),
        Some(r#"{"n":2,"z":{"a":5,"b":0},"s":["0a","0b"],"x":"0504"}"#.into())
    );
}

#[test]
fn a_key_that_no_plan_makes_is_refused_by_name() {
    let long = vec!["n, 1"; 33].join(", ");
    for (key, construct) in [
        ("[300, n]", "key that is a list of other than bytes"),
        ("[n, -1]", "key that is a list of other than bytes"),
        ("[n, name]", "key that is a list of other than bytes"),
        ("[n, salt]", "key that is a list of other than bytes"),
        ("[n, 1.5]", "key that is a list of other than bytes"),
        ("[[n], [1]]", "key that is a list of other than bytes"),
        ("n == 2 ? salt : name", "key that is a string"),
        ("n == 2 ? salt : [].as<bytes>", "key of no byte"),
        ("n == 2 ? salt : 5", "key that is bytes or something else"),
        (
            "n == 2 ? [300, n] : salt",
            "key that is a list of other than bytes",
        ),
        (&format!("[{long}]"), "key of more bytes than a plan makes"),
    ] {
        assert_eq!(
            refused(&keyed(key, "")),
            [format!("t/z: process/{construct}")],
            "{key}"
        );
    }
    let most = vec!["n, 1"; 32].join(", ");
    assert_eq!(unlocked(&format!("[{most}]"), 2), Some([2, 1, 2, 1]));
}

/// The place in a choice is written for each side, so a choice in the place
/// of a choice is written twice as often as the one around it: the work is
/// bounded, and what is past it is refused.
#[test]
fn choices_in_the_place_of_a_choice_are_written_so_many_times_at_most() {
    let nested = |deep: usize| {
        let around = |at: String, _| format!("(n == 2 ? a : w)[{at}]");
        (0..deep).fold("0".to_string(), around)
    };
    let fields = "  - {id: n, type: u1}
  - {id: a, type: u1, repeat: expr, repeat-expr: 2}
  - {id: w, type: u1, repeat: expr, repeat-expr: 2}
";
    let cond = format!("{} == 1", nested(3));
    assert_eq!(holds(fields, "", &cond, &[2, 1, 0, 9, 9]), Some(true));
    assert_eq!(holds(fields, "", &cond, &[3, 9, 9, 0, 1]), Some(false));
    let why = refused(&asking(fields, "", &format!("{} == 1", nested(30))));
    assert!(
        why.iter()
            .any(|why| why.contains("expr/more than 32 elements read again for one")),
        "{why:?}"
    );
}

/// `flag` and `at`, a field that needs what `far` holds or not, by its
/// lines, and what the file has: the data, up to the instances.
fn reaching(lines: &str, instances: &str, flag: u8, at: u8) -> Option<String> {
    let source = format!(
        "meta: {{id: t, endian: le}}
seq:
  - {{id: flag, type: u1}}
  - {{id: at, type: u1}}
{lines}instances:
  parts: {{pos: at, type: pair, repeat: expr, repeat-expr: 2}}
  far: {{pos: at, type: u1}}
{instances}types:
  pair: {{seq: [{{id: a, type: u1}}, {{id: b, type: u1}}]}}
  sized: {{params: [{{id: n, type: u1}}], seq: [{{id: got, size: n}}]}}
"
    );
    let input = [flag, at, 7, 8, 9, 1, 2, 1, 4];
    let data = read(&source, &input)?;
    let ends = [r#","parts""#, r#","far""#, r#","other""#];
    let end = ends.iter().filter_map(|name| data.find(name)).min();
    Some(data[..end.unwrap_or(data.len() - 1)].to_string())
}

/// What is not reached is not asked for: a file where it cannot be read
/// matches. Where it is reached it must be there.
#[test]
fn an_expression_reads_only_what_it_reaches() {
    let when = |cond: &str| format!("  - {{id: x, type: u1, if: '{cond}'}}\n");
    let field = |keys: &str| format!("  - {{id: x, {keys}}}\n");
    // Each with an instance more, the flag that leaves `far` or `parts`
    // alone, and one that reaches it.
    let cases = [
        (when("flag == 1 and parts[1].a == 2"), "", 0, 1),
        (when("flag == 0 or parts[1].a == 2"), "", 0, 1),
        (when("flag == 1 and parts.size == 2"), "", 0, 1),
        (when("flag == 1 and parts.last.b == 1"), "", 0, 1),
        (when("flag == 1 and parts[flag].b == 1"), "", 0, 1),
        (when("flag == 1 and far == 1"), "", 0, 1),
        (when("flag == 0 ? true : far == 1"), "", 0, 1),
        (when("flag == 1 ? far == 1 : false"), "", 0, 1),
        (when("(flag == 1 ? far * 0.5 : 0.5) == 0.5"), "", 0, 1),
        (field("size: 'flag == 0 ? 1 : far'"), "", 0, 1),
        // What a field asks for once its condition holds.
        (field("size: far, if: flag == 1"), "", 0, 1),
        (
            field("size: 1, repeat: expr, repeat-expr: far, if: flag == 1"),
            "",
            0,
            1,
        ),
        (field("type: sized(far), if: flag == 1"), "", 0, 1),
        // What the elements ask for, where there is one.
        (
            field("size: far, repeat: expr, repeat-expr: flag"),
            "",
            0,
            1,
        ),
        // What a case asks for, in what it reads and in what it is.
        (
            field("type: {switch-on: flag, cases: {1: sized(far), 2: u1, _: sized(1)}}"),
            "",
            2,
            1,
        ),
        (
            field("size: far, type: {switch-on: flag, cases: {1: pair, 2: u1}}"),
            "",
            2,
            3,
        ),
        (
            field("size: far, type: {switch-on: flag, cases: {2: u1}}"),
            "",
            2,
            3,
        ),
        (
            field("type: {switch-on: flag, cases: {at * 0 + 2: u1, far: pair, _: u1}}"),
            "",
            2,
            1,
        ),
        (field("type: u1, valid: {any-of: [flag, far]}"), "", 7, 8),
        // A computed instance under its own condition, and one that asks
        // for others.
        (
            when("half == 0"),
            "  half: {value: far * 2, if: flag == 1}\n",
            0,
            1,
        ),
        (
            when("flag == 1 and half == 2"),
            "  half: {value: far * 2}\n",
            0,
            1,
        ),
        // An instance that needs another, by its place or its condition.
        (
            when("flag == 1 and other == 1"),
            "  other: {pos: far * 5, type: u1}\n",
            0,
            1,
        ),
        (
            when("other == 0"),
            "  other: {pos: far, type: u1, if: flag == 1}\n",
            0,
            1,
        ),
    ];
    for (lines, instances, alone, reached) in &cases {
        let read = |flag, at| reaching(lines, instances, flag, at);
        // `any-of` holds with the first that is the number, or `far`.
        let near = if lines.contains("any-of") { 2 } else { 5 };
        for flag in [*alone, *reached] {
            assert!(read(flag, near).is_some(), "{lines}{instances}{flag}");
        }
        assert!(read(*alone, 90).is_some(), "{lines}{instances}");
        assert_eq!(
            read(*alone, 90).map(|data| data.replace("90", "5")),
            read(*alone, 5).map(|data| data.replace("90", "5")),
            "{lines}{instances}"
        );
        assert_eq!(read(*reached, 90), None, "{lines}{instances}");
    }
    // What is asked for first where it may not be reached must be there
    // once it is.
    let both = when("flag == 1 and far == 1") + "  - {id: y, size: far}\n";
    assert!(reaching(&both, "", 0, 5).is_some());
    assert_eq!(reaching(&both, "", 0, 90), None);
    for size in ["parts.size", "parts.max", "parts[0]"] {
        let first = when(&format!("flag == 1 and {size} == 1"));
        let both = first + &field(&format!("size: '{size}'")).replace("id: x", "id: y");
        let numbers = both.replace("parts", "numbers");
        let more = "  numbers: {pos: at, type: u1, repeat: expr, repeat-expr: 2}\n";
        assert!(reaching(&numbers, more, 0, 5).is_some(), "{size}");
        assert_eq!(reaching(&numbers, more, 0, 90), None, "{size}");
    }
    // And the other way round: nothing says twice that it is there.
    let both = "  - {id: y, size: far}\n".to_string() + &when("flag == 1 and far == 1");
    assert!(reaching(&both, "", 1, 5).is_some());
    assert_eq!(reaching(&both, "", 0, 90), None);
    // Only what may not be reached costs a number that says it is there.
    let slots = |count: &str| {
        let source = format!(
            "meta: {{id: t}}
seq:
  - {{id: n, type: u1}}
  - {{id: x, size: far, repeat: expr, repeat-expr: {count}}}
instances:
  far: {{pos: 5, type: u1}}
"
        );
        let rules = lowered(&source).plan.rules;
        rules.iter().map(|rule| rule.slots).max().unwrap()
    };
    assert_eq!(slots("0"), slots("2") + 1);
}

/// An array that was left out has no element for whoever may ask for one,
/// wherever that is, and reading one is no reason for a file not to match.
#[test]
fn an_array_that_is_left_out_is_not_there_for_who_reaches_it() {
    let source = |repeat: &str, of: &str, asked: &str| {
        format!(
            "meta: {{id: t, endian: le}}
seq:
  - {{id: flag, type: u1}}
  - {{id: at, type: u1}}
  - {{id: x, type: part}}
instances:
  parts: {{pos: at, type: {of}, {repeat}}}
types:
  one: {{seq: [{{id: a, type: u1}}]}}
  long: {{seq: [{{id: a, type: u1}}, {{id: rest, size: a}}]}}
  part:
    seq:
      - {{id: got, type: u1, if: '_parent.flag == 1 and {asked} == 2'}}
      - {{id: end, size: 0}}
"
        )
    };
    // The bytes at 3 are 2, 1, 2 and 9: three elements of a byte, or one
    // that says how long it is.
    let three = "repeat: expr, repeat-expr: 3";
    let cases = [
        (three, "one", "_parent.parts[1].a", 4, 5),
        (three, "one", "_parent.parts.last.a", 3, 6),
        (three, "u1", "_parent.parts[2]", 3, 5),
        (three, "u1", "_parent.parts.max", 3, 90),
        (
            "repeat: expr, repeat-expr: at - 2",
            "one",
            "_parent.parts[0].a",
            3,
            90,
        ),
        (
            "repeat: expr, repeat-expr: 1",
            "long",
            "_parent.parts[0].a",
            3,
            6,
        ),
        (
            "repeat: until, repeat-until: _.a == 1",
            "one",
            "_parent.parts[0].a",
            3,
            7,
        ),
    ];
    for (repeat, of, asked, there, left) in cases {
        let source = source(repeat, of, asked);
        let read = |flag, at| read(&source, &[flag, at, 5, 2, 1, 2, 9]);
        let got = |data: Option<String>| data.map(|data| data.contains("got"));
        assert_eq!(got(read(0, there)), Some(false), "{source}");
        assert_eq!(got(read(0, left)), Some(false), "{source}");
        assert_eq!(got(read(1, there)), Some(true), "{source}");
        assert_eq!(read(1, left), None, "{source}");
    }
}

/// An instance that depends on where the stream is has the value it has
/// where something first asks for it, and not where something might have.
#[test]
fn an_instance_is_worked_out_where_it_is_first_reached() {
    let source = |first: &str, value: &str, last: &str| {
        format!(
            "meta: {{id: t, endian: le}}
seq:
  - {{id: flag, type: u1}}
  - {{id: wide, type: u8}}
  - {{id: x, type: u1, {first}}}
  - {{id: w, size: 2}}
  - {{id: y, {last}}}
  - {{id: z, size: q & 1}}
instances:
  q: {{value: '{value}'}}
  under: {{value: q + 1}}
  far: {{pos: _io.pos, type: u1}}
  by: {{pos: far, type: u1}}
"
        )
    };
    let input = |flag: u8, wide: u64| {
        let wide = wide.to_le_bytes();
        [&[flag][..], &wide, &[3, 4, 5, 6, 7, 8, 9]].concat()
    };
    let y_of = |source: &str, input: &[u8]| {
        let data = read(source, input)?;
        let from = data.find(r#""y":""#)? + 5;
        Some(data[from..].find('"').unwrap() / 2)
    };
    // Where `x` asks it is 9 there: two bytes of `y` where `q` is that, and
    // one where it is not.
    let size = "size: 'q == 9 ? 2 : q > 10 ? 1 : 3'";
    for (first, flags) in [
        ("if: 'flag == 1 and q == 9'", [1, 0]),
        ("if: 'flag == 1 and under == 10'", [1, 0]),
        ("if: 'flag == 0 or q == 9'", [1, 0]),
        ("if: '(flag == 1 ? q : 9) == 9'", [1, 0]),
        ("valid: {expr: 'flag == 1 ? q > 0 : true'}", [2, 2]),
        ("valid: {any-of: [3, q]}", [2, 2]),
    ] {
        let source = source(first, "_io.pos", size);
        for (flag, asks) in flags.into_iter().zip([true, false]) {
            let wanted = if asks && flag == 1 { 2 } else { 1 };
            assert_eq!(y_of(&source, &input(flag, 0)), Some(wanted), "{source}");
        }
    }
    // Both parts of a number without a sign are of the same place.
    let high = source(
        "if: 'flag == 1 and q > 3'",
        "wide - _io.pos",
        "size: 'q == 0xfffffffffffffff6 ? 2 : 1'",
    );
    assert_eq!(y_of(&high, &input(1, u64::MAX)), Some(2));
    assert_eq!(y_of(&high, &input(0, u64::MAX)), Some(1));
    let sign = high.replace("q == 0xfffffffffffffff6", "q > 0");
    assert_eq!(y_of(&sign, &input(1, 13)), Some(2));
    assert_eq!(y_of(&sign, &input(1, 10)), Some(2));
    assert_eq!(y_of(&sign, &input(0, 10)), Some(1));
    // It divides, and looks for what it needs, only where it is reached.
    let divided = source("if: 'flag == 1 and q > 0'", "_io.pos / wide", "size: 1");
    let divided = divided.replace("  - {id: z, size: q & 1}\n", "");
    assert!(read(&divided, &input(0, 0)).is_some());
    assert_eq!(read(&divided, &input(1, 0)), None);
    // One that is read is read in any case: where, for another field, is
    // not known.
    let unsettled = "instance/that depends on where the stream is, asked for before by a field \
                     that may not ask";
    for asked in ["far == 3", "by == 3"] {
        let of = |first: &str, last: &str| {
            let source = source(first, "wide", last);
            source.replace("size: q & 1", "size: 0")
        };
        let when = format!("if: 'flag == 1 and {asked}'");
        for last in ["size: far", "size: by"] {
            // It is `by` that asks for the other, where `y` first names it.
            let at = if (asked, last) == ("far == 3", "size: by") {
                "by"
            } else {
                "y"
            };
            assert_eq!(refused(&of(&when, last)), [format!("t/{at}: {unsettled}")]);
            // One that the first field asks for in any case is known.
            lowered(&of(&format!("if: '{asked}'"), last));
        }
        // So is one whose own size alone asks where the stream is, as that
        // is where it is itself.
        let still = of("if: 'flag == 1 and sized.k == 3'", "size: sized.k");
        let sized = "  sized: {pos: 9, size: _io.size - _io.pos, type: held}
types:
  held: {seq: [{id: k, type: u1}]}
";
        let found = read(&(still + sized), &input(0, 0)).unwrap();
        assert!(found.contains(r#""y":"050607""#), "{found}");
        // So is one that no other field asks for.
        lowered(&of(&when, "size: 1"));
    }
}

/// The size of a field is worked out before what its type is handed, which
/// is past its bytes: an instance that both ask for is what it was for the
/// size, whether something else may have asked for it or not.
#[test]
fn a_size_asks_for_an_instance_before_what_is_handed() {
    let source = "meta: {id: t, endian: le}
seq:
  - {id: flag, type: u1}
  - {id: x, size: 1, if: 'flag == 1 and q == 1'}
  - {id: y, size: q + 1, type: held(q)}
  - {id: z, size: q}
instances:
  q: {value: _io.pos}
types:
  held: {params: [{id: p, type: u1}], seq: [{id: a, size: p}]}
";
    let held = |flag: u8| read(source, &[flag, 2, 3, 4, 5, 6]).unwrap();
    assert!(
        held(0).contains(r#""y":{"a":"02"},"z":"04""#),
        "{}",
        held(0)
    );
    assert!(
        held(1).contains(r#""x":"02","y":{"a":"03"},"z":"05""#),
        "{}",
        held(1)
    );
}
