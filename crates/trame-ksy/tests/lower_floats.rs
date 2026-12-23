//! Floats lowered: what an expression works out from a float, written as a
//! plan and read by the reference engine.

use std::fs;
use std::path::{Path, PathBuf};

use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;
use trame_ksy::load::load;

fn library(source: &str) -> Library {
    Library::alone(import(source).unwrap())
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| {
        let refused: Vec<String> = refused.iter().map(|one| one.to_string()).collect();
        panic!("{refused:?}\n{source}")
    })
}

fn refused(source: &str) -> Vec<String> {
    let all = lower(&library(source)).expect_err("refused");
    all.iter().map(|one| one.to_string()).collect()
}

/// The data of an input that a description matches whole; or that it does
/// not match.
fn read(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) if parsed.end == input.len() => json(&lowered, &parsed, input).unwrap(),
        _ => "no match".into(),
    }
}

/// How many bytes of an input a description takes: nothing when it does
/// not match.
fn taken(source: &str, input: &[u8]) -> Option<usize> {
    let parsed = plan::run(&lowered(source).plan, input).unwrap();
    parsed.map(|parsed| parsed.end)
}

/// A small number, a float of eight bytes, and as many bytes as an
/// expression says.
fn sized(size: &str) -> String {
    format!(
        "
meta:
  id: t
  endian: le
seq:
  - id: n
    type: s1
  - id: real
    type: f8
  - id: body
    size: '{size}'
"
    )
}

/// What an expression is worth for a number and a float: that many bytes
/// are read after them. Nothing when the bytes do not match.
fn worth(size: &str, n: i8, real: f64) -> Option<usize> {
    let mut input = vec![n as u8];
    input.extend(real.to_le_bytes());
    input.extend([0xaa; 64]);
    taken(&sized(size), &input).map(|end| end - 9)
}

/// Whether a condition holds for a number and a float.
fn holds(cond: &str, n: i8, real: f64) -> bool {
    match worth(&format!("({cond}) ? 1 : 0"), n, real) {
        Some(1) => true,
        Some(0) => false,
        other => panic!("{cond}: {other:?}"),
    }
}

/// What stops a description that sizes bytes by an expression.
fn stops(size: &str) -> Vec<String> {
    refused(&sized(size))
}

/// A float of one type, and as many bytes as it holds whole.
fn of_type(ty: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: real
    type: {ty}
  - id: body
    size: real.to_i
"
    )
}

#[test]
fn a_float_written_out_is_cut_toward_zero() {
    // The numbers of Kaitai's own suite, and what it expects of them.
    for (written, whole) in [
        ("1.234", 1),
        ("1.5", 1),
        ("1.9", 1),
        ("13.9", 13),
        ("0.0", 0),
        ("0.999", 0),
        ("255.0", 255),
    ] {
        let source = format!(
            "
meta:
  id: t
seq:
  - id: body
    size: written.to_i
instances:
  written:
    value: {written}
"
        );
        assert_eq!(taken(&source, &[0xaa; 300]), Some(whole), "{written}");
    }
    // Toward zero below it too: -2.7 is -2, not -3.
    assert_eq!(worth("(0.0 - 2.7).to_i + 5", 0, 0.0), Some(3));
    assert_eq!(worth("(-2.7).to_i + 5", 0, 0.0), Some(3));
    assert_eq!(worth("(-0.5).to_i + 5", 0, 0.0), Some(5));
}

#[test]
fn a_float_that_is_read_is_a_value_whatever_its_size_and_its_order() {
    let cases: [(&str, Vec<u8>); 4] = [
        ("f8le", 2.75_f64.to_le_bytes().to_vec()),
        ("f8be", 2.75_f64.to_be_bytes().to_vec()),
        ("f4le", 2.75_f32.to_le_bytes().to_vec()),
        ("f4be", 2.75_f32.to_be_bytes().to_vec()),
    ];
    for (ty, float) in cases {
        let mut input = float.clone();
        input.extend([1, 2]);
        assert_eq!(
            read(&of_type(ty), &input),
            r#"{"real":2.75,"body":"0102"}"#,
            "{ty}"
        );
        // Not one byte more, nor one less.
        input.push(3);
        assert_eq!(read(&of_type(ty), &input), "no match", "{ty}");
        assert_eq!(taken(&of_type(ty), &input), Some(float.len() + 2), "{ty}");
        assert_eq!(taken(&of_type(ty), &input[..float.len() + 1]), None);
    }
    // The other order is another float: 2.75 read backwards is tiny.
    let mut input = 2.75_f64.to_be_bytes().to_vec();
    input.extend([1, 2]);
    assert_eq!(taken(&of_type("f8le"), &input), Some(8));
}

#[test]
fn a_float_of_four_bytes_is_the_same_float_of_eight() {
    let float = |ty: &str, size: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: real
    type: {ty}
  - id: body
    size: '{size}'
"
        )
    };
    let of = |size: &str, real: f32| {
        let mut input = real.to_le_bytes().to_vec();
        input.extend([0xaa; 8]);
        taken(&float("f4", size), &input).map(|end| end - 4)
    };
    // A half is a half at any size.
    assert_eq!(of("real == 0.5 ? 1 : 0", 0.5), Some(1));
    assert_eq!(of("real + 0.5 == 1.0 ? 1 : 0", 0.5), Some(1));
    // A tenth of four bytes is not the tenth of eight, but the float of
    // eight bytes that has its value.
    assert_eq!(of("real == 0.1 ? 1 : 0", 0.1), Some(0));
    assert_eq!(
        of("real == 0.100000001490116119384765625 ? 1 : 0", 0.1),
        Some(1)
    );
    assert_eq!(of("(real * 1000000000).to_i - 100000000", 0.1), Some(1));
    // The greatest float of four bytes is far below the greatest of eight.
    assert_eq!(of("real * 2 > 6.0e38 ? 1 : 0", f32::MAX), Some(1));
    assert_eq!(of("real < 3.5e38 ? 1 : 0", f32::MAX), Some(1));
    // The smallest one, which a float of eight bytes holds exactly.
    assert_eq!(
        of("real * 2 == 2.8e-45 ? 1 : 0", f32::from_bits(1)),
        Some(0)
    );
    assert_eq!(of("real > 0 ? 1 : 0", f32::from_bits(1)), Some(1));
    assert_eq!(of("real < 1.5e-45 ? 1 : 0", f32::from_bits(1)), Some(1));
    // Infinities, zeros and what is no number keep what they are.
    assert_eq!(of("real > 1.0e308 ? 1 : 0", f32::INFINITY), Some(1));
    assert_eq!(of("real < -1.0e308 ? 1 : 0", f32::NEG_INFINITY), Some(1));
    assert_eq!(of("1 / real < 0 ? 1 : 0", -0.0), Some(1));
    assert_eq!(of("1 / real > 0 ? 1 : 0", 0.0), Some(1));
    assert_eq!(of("real != real ? 1 : 0", f32::NAN), Some(1));
    assert_eq!(of("real != real ? 1 : 0", 1.5), Some(0));
    // The bits of a float of eight bytes are not touched.
    let mut input = 0.1_f64.to_le_bytes().to_vec();
    input.extend([0xaa; 8]);
    assert_eq!(
        taken(&float("f8", "real == 0.1 ? 1 : 0"), &input),
        Some(8 + 1)
    );
}

#[test]
fn floats_and_integers_are_worked_out_together_as_floats() {
    // 3 and a half, each way round.
    assert_eq!(worth("(n + real).to_i", 3, 0.5), Some(3));
    assert_eq!(worth("(real + n).to_i", 3, 0.5), Some(3));
    assert_eq!(worth("(n - real).to_i", 3, 0.5), Some(2));
    assert_eq!(worth("(real - n).to_i + 5", 3, 0.5), Some(3));
    assert_eq!(worth("(n * real).to_i", 3, 0.5), Some(1));
    assert_eq!(worth("(real * n).to_i", 3, 0.5), Some(1));
    assert_eq!(worth("(n / real).to_i", 3, 0.5), Some(6));
    assert_eq!(worth("(real / n * 100).to_i", 3, 0.5), Some(16));
    // Two floats, and floats that are written out.
    assert_eq!(worth("(real + real).to_i", 0, 1.75), Some(3));
    assert_eq!(worth("(real * real).to_i", 0, 1.75), Some(3));
    assert_eq!(worth("(real - 0.25).to_i", 0, 1.75), Some(1));
    assert_eq!(worth("(7.5 / real).to_i", 0, 1.75), Some(4));
    assert_eq!(worth("(1.5 + 2).to_i", 0, 0.0), Some(3));
    // Two integers stay integers: 7 / 2 is 3, and only then a float.
    assert_eq!(worth("(7 / 2 + real).to_i", 0, 0.5), Some(3));
    assert_eq!(worth("(7 / 2.0 + real).to_i", 0, 0.5), Some(4));
    assert_eq!(worth("(n / 2 * real).to_i", 7, 1.0), Some(3));
    // A negative integer is the negative float.
    assert_eq!(worth("(n * real).to_i + 9", -3, 2.5), Some(2));
    // The precision is that of floats: the sum of a tenth and two tenths
    // is above three tenths.
    assert!(holds("real + 0.2 != 0.3", 0, 0.1));
    assert!(holds("real + 0.2 > 0.3", 0, 0.1));
    assert!(holds("real + 0.2 == 0.30000000000000004", 0, 0.1));
    // What the suite of Kaitai expects of its own file.
    assert!(holds("real + 0.05 == 0.3", 0, 0.25));
    assert!(holds("real + 1 == 1.5", 0, 0.5));
}

#[test]
fn floats_are_compared_as_floats_with_floats_and_with_integers() {
    for (cond, n, real, expected) in [
        ("real < n", 1, 0.5, true),
        ("real < n", 0, 0.5, false),
        ("real <= n", 1, 1.0, true),
        ("real <= n", 0, 0.5, false),
        ("real > n", 0, 0.5, true),
        ("real > n", 1, 0.5, false),
        ("real >= n", 1, 1.0, true),
        ("real >= n", 1, 0.5, false),
        ("real == n", 2, 2.0, true),
        ("real == n", 2, 2.5, false),
        ("real != n", 2, 2.5, true),
        ("real != n", 2, 2.0, false),
        ("n < real", 0, 0.5, true),
        ("n < real", 1, 0.5, false),
        ("n > real", 1, 0.5, true),
        ("n > real", 0, 0.5, false),
        ("n >= real", 1, 1.0, true),
        ("n <= real", 1, 1.0, true),
        ("n <= real", 2, 1.0, false),
        ("n == real", -2, -2.0, true),
        ("real < 0.75", 0, 0.5, true),
        ("real < 0.5", 0, 0.5, false),
        ("real <= 0.5", 0, 0.5, true),
        ("real > 0.25", 0, 0.5, true),
        ("real > 0.5", 0, 0.5, false),
        ("real >= 0.5", 0, 0.5, true),
        ("real >= 0.75", 0, 0.5, false),
        ("0.75 > real", 0, 0.5, true),
        ("0.25 >= real", 0, 0.5, false),
        // Below zero the order is that of the numbers, not of their bits.
        ("real < -1.5", 0, -2.5, true),
        ("real > -1.5", 0, -2.5, false),
        ("real < n", -2, -2.5, true),
        ("real < 1.5", 0, -2.5, true),
        // The two zeros are one number.
        ("real == 0", 0, -0.0, true),
        ("real == 0.0", 0, -0.0, true),
        ("real < 0", 0, -0.0, false),
        ("real >= 0", 0, -0.0, true),
        // An infinity is beyond every number.
        ("real > 1.0e308", 0, f64::INFINITY, true),
        ("real < -1.0e308", 0, f64::NEG_INFINITY, true),
        ("real == real", 0, f64::INFINITY, true),
    ] {
        assert_eq!(holds(cond, n, real), expected, "{cond} {n} {real}");
    }
    // What is no number is not equal to itself, and in no order.
    for (cond, expected) in [
        ("real == real", false),
        ("real != real", true),
        ("real < real", false),
        ("real <= real", false),
        ("real > real", false),
        ("real >= real", false),
        ("real == 0", false),
        ("real != 0", true),
        ("real < 1.5", false),
        ("real > 1.5", false),
        ("n >= real", false),
        ("n <= real", false),
    ] {
        assert_eq!(holds(cond, 0, f64::NAN), expected, "{cond}");
        assert_eq!(holds(cond, 0, -f64::NAN), expected, "{cond}");
    }
    // A comparison is a condition like any other.
    assert!(holds("real > 0.25 and real < 0.75", 0, 0.5));
    assert!(!holds("real > 0.25 and real < 0.75", 0, 0.75));
    assert!(holds("real < 0.25 or n == 1", 1, 0.5));
    assert!(holds("not (real < 0.25)", 0, 0.5));
    assert_eq!(worth("(real < 0.75).to_i + 2", 0, 0.5), Some(3));
}

#[test]
fn an_integer_that_meets_a_float_is_the_nearest_float() {
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: wide
    type: s8
  - id: real
    type: f8
  - id: body
    size: 'wide == real ? 1 : 0'
  - id: more
    size: 'wide + 0.0 == wide - 1 ? 1 : 0'
";
    let of = |wide: i64, real: f64| {
        let mut input = wide.to_le_bytes().to_vec();
        input.extend(real.to_le_bytes());
        input.extend([0xaa; 4]);
        taken(source, &input).map(|end| end - 16)
    };
    let exact = 1_i64 << 53;
    // Up to 53 bits an integer is a float, and one more is not the same.
    assert_eq!(of(exact, exact as f64), Some(1));
    assert_eq!(of(exact - 1, exact as f64), Some(0));
    // Past that, the float next to it: 2^53 + 1 is 2^53 as a float, and so
    // is equal to it, and to itself less one.
    assert_eq!(of(exact + 1, exact as f64), Some(2));
    assert_eq!(of(exact + 2, (exact + 2) as f64), Some(1));
    assert_eq!(of(i64::MAX, 9_223_372_036_854_775_808.0), Some(2));
    assert_eq!(of(i64::MIN, -9_223_372_036_854_775_808.0), Some(1));
    assert_eq!(of(-exact - 1, -(exact as f64)), Some(1));
}

#[test]
fn a_float_is_negated_with_its_sign() {
    assert_eq!(worth("(-real).to_i", 0, -2.5), Some(2));
    assert_eq!(worth("(-real).to_i + 5", 0, 2.5), Some(3));
    assert_eq!(worth("(-(real + n)).to_i + 9", 3, 2.5), Some(4));
    assert!(holds("-real == 0 - real", 0, 1.25));
    assert!(holds("-real < 0", 0, 1.25));
    // The negative of zero is the negative zero, which no subtraction
    // from zero gives: one divided by it is below every number.
    assert!(holds("1 / -real < -1.0e308", 0, 0.0));
    assert!(holds("1 / (0 - real) > 1.0e308", 0, 0.0));
    assert!(holds("1 / -real > 1.0e308", 0, -0.0));
    // Written out, as the suite of Kaitai writes it.
    assert!(holds("-0.0 == 0.0", 0, 0.0));
    assert!(holds("1 / -0.0 < -1.0e308", 0, 0.0));
    assert!(holds("(true ? -0.0 : -2.72) == -0.0", 0, 0.0));
    assert!(holds("(false ? -0.0 : -2.72) == -2.72", 0, 0.0));
    // An infinity changes sides.
    assert!(holds("-real < -1.0e308", 0, f64::INFINITY));
}

#[test]
fn dividing_a_float_by_zero_is_no_error() {
    // An infinity on the side of the number divided.
    assert!(holds("real / 0 > 1.0e308", 0, 1.5));
    assert!(holds("real / 0 < -1.0e308", 0, -1.5));
    assert!(holds("real / n > 1.0e308", 0, 1.5));
    assert!(holds("real / 0.0 > 1.0e308", 0, 1.5));
    assert!(holds("n / real > 1.0e308", 1, 0.0));
    assert!(holds("n / real < -1.0e308", 1, -0.0));
    // Zero by zero is no number.
    assert!(holds("real / 0 != real / 0", 0, 0.0));
    assert!(holds("0.0 / 0 != 0.0 / 0", 0, 0.0));
    // The division of integers still fails: the bytes do not match.
    assert_eq!(worth("(real < 9.5 ? 1 : 0) / n", 0, 1.5), None);
    assert_eq!(worth("(real < 9.5 ? 1 : 0) / n", 1, 1.5), Some(1));
    // Past the greatest float is an infinity too, and less than the
    // smallest is zero.
    assert!(holds("real * 10 > 1.0e308", 0, f64::MAX));
    assert!(holds("real * 10 == real * 100", 0, f64::MAX));
    assert!(holds("real / 4 == 0", 0, f64::from_bits(1)));
}

#[test]
fn a_float_that_no_integer_holds_has_no_whole_part() {
    let whole = |real: f64| worth("real.to_i > 100 ? 2 : 1", 0, real);
    assert_eq!(whole(100.9), Some(1));
    assert_eq!(whole(101.0), Some(2));
    assert_eq!(whole(-1.0e18), Some(1));
    // The greatest float below 2^63 and the least that an integer holds.
    assert_eq!(whole(9_223_372_036_854_774_784.0), Some(2));
    assert_eq!(whole(-9_223_372_036_854_775_808.0), Some(1));
    assert!(holds(
        "real.to_i == -9223372036854775807 - 1",
        0,
        -9_223_372_036_854_775_808.0
    ));
    assert!(holds(
        "real.to_i == 9223372036854774784",
        0,
        9_223_372_036_854_774_784.0
    ));
    // The next ones each way: the bytes do not match.
    assert_eq!(whole(9_223_372_036_854_775_808.0), None);
    assert_eq!(whole(-9_223_372_036_854_777_856.0), None);
    assert_eq!(whole(1.0e300), None);
    assert_eq!(whole(-1.0e300), None);
    assert_eq!(whole(f64::INFINITY), None);
    assert_eq!(whole(f64::NEG_INFINITY), None);
    assert_eq!(whole(f64::NAN), None);
    assert_eq!(whole(-f64::NAN), None);
    // Written out, it is known when the plan is written.
    assert_eq!(worth("(1.0e300).to_i > 100 ? 2 : 1", 0, 0.0), None);
    assert_eq!(worth("(0.0 / 0).to_i > 100 ? 2 : 1", 0, 0.0), None);
    assert_eq!(worth("(1.0e18).to_i > 100 ? 2 : 1", 0, 0.0), Some(2));
    // Worked out before it is cut: twice a float that fits may not.
    assert_eq!(worth("(real * 2).to_i > 100 ? 2 : 1", 0, 6.0e18), None);
    assert_eq!(worth("(real * 2).to_i > 100 ? 2 : 1", 0, 4.0e18), Some(2));
    assert_eq!(worth("(real / 2).to_i > 100 ? 2 : 1", 0, 1.2e19), Some(2));
}

#[test]
fn a_float_is_cut_only_where_kaitai_looks_for_it() {
    let huge = 1.0e300;
    // The side of a choice that is not taken.
    assert_eq!(worth("n == 1 ? real.to_i : 3", 0, huge), Some(3));
    assert_eq!(worth("n == 1 ? real.to_i : 3", 1, huge), None);
    assert_eq!(worth("n == 1 ? 3 : real.to_i", 1, huge), Some(3));
    assert_eq!(worth("n == 1 ? 3 : real.to_i", 0, huge), None);
    assert_eq!(worth("n == 1 ? real.to_i : 3", 1, 2.5), Some(2));
    // What `and` and `or` leave aside.
    assert_eq!(
        worth("(n == 1 and real.to_i == 2) ? 1 : 3", 0, huge),
        Some(3)
    );
    assert_eq!(worth("(n == 1 and real.to_i == 2) ? 1 : 3", 1, huge), None);
    assert_eq!(
        worth("(n == 1 or real.to_i == 2) ? 1 : 3", 1, huge),
        Some(1)
    );
    assert_eq!(worth("(n == 1 or real.to_i == 2) ? 1 : 3", 0, huge), None);
    assert_eq!(worth("(n == 1 or real.to_i == 2) ? 1 : 3", 0, 2.5), Some(1));
    // A field that its condition leaves out.
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: n
    type: u1
  - id: real
    type: f8
  - id: body
    size: real.to_i
    if: n == 1
  - id: last
    type: u1
";
    let file = |n: u8, real: f64, rest: usize| {
        let mut input = vec![n];
        input.extend(real.to_le_bytes());
        input.extend(vec![7; rest]);
        read(source, &input)
    };
    let without = file(0, huge, 1);
    assert!(
        without.starts_with(r#"{"n":0,"real":1"#) && without.ends_with(r#"0,"last":7}"#),
        "{without}"
    );
    assert_eq!(file(1, huge, 1), "no match");
    assert_eq!(
        file(1, 2.5, 3),
        r#"{"n":1,"real":2.5,"body":"0707","last":7}"#
    );
    // A computed instance that its own condition leaves out.
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: n
    type: u1
  - id: real
    type: f8
  - id: body
    size: 'n == 1 ? whole : 1'
instances:
  whole:
    value: real.to_i
    if: n == 1
";
    let file = |n: u8, real: f64| {
        let mut input = vec![n];
        input.extend(real.to_le_bytes());
        input.extend([7; 8]);
        taken(source, &input).map(|end| end - 9)
    };
    assert_eq!(file(0, huge), Some(1));
    assert_eq!(file(1, huge), None);
    assert_eq!(file(1, 2.5), Some(2));
}

#[test]
fn a_choice_between_two_numbers_is_a_float_when_either_is() {
    // Two floats.
    assert_eq!(worth("(n == 1 ? real : 1.5).to_i", 1, 2.5), Some(2));
    assert_eq!(worth("(n == 1 ? real : 1.5).to_i", 0, 2.5), Some(1));
    // A float and an integer, each way: the integer is then a float.
    assert_eq!(worth("(n == 1 ? 7 : 1.5).to_i", 1, 0.0), Some(7));
    assert_eq!(worth("(n == 1 ? 7 : 1.5).to_i", 0, 0.0), Some(1));
    assert_eq!(worth("(n == 1 ? real : n).to_i", 3, 9.5), Some(3));
    assert_eq!(worth("(n == 1 ? real : n).to_i", 1, 9.5), Some(9));
    assert!(holds("(n == 1 ? 7 : 1.5) / 2 == 3.5", 1, 0.0));
    assert!(holds("(n == 1 ? 7 : 1.5) / 2 == 0.75", 0, 0.0));
    // The bits of the side that is taken, whatever they are.
    assert!(holds(
        "(n == 1 ? real : 1.5) != (n == 1 ? real : 1.5)",
        1,
        f64::NAN
    ));
    assert!(holds("1 / (n == 1 ? real : 1.5) < 0", 1, -0.0));
    // A condition that a comparison of floats gives.
    assert_eq!(worth("(real > 1.5 ? real : 1.5).to_i", 0, 9.75), Some(9));
    assert_eq!(worth("(real > 1.5 ? real : 1.5).to_i", 0, 0.75), Some(1));
    // One inside another.
    let nested = "(n == 1 ? real : n == 2 ? 2.5 : 3).to_i";
    assert_eq!(worth(nested, 1, 9.5), Some(9));
    assert_eq!(worth(nested, 2, 9.5), Some(2));
    assert_eq!(worth(nested, 0, 9.5), Some(3));
    // Only the side that is taken is worked out: a division by zero or
    // a float that no integer holds, in the other, stops nothing.
    for (size, n, whole) in [
        ("(n == 0 ? 1.5 : 7 / n + 0.5).to_i", 0, Some(1)),
        ("(n == 0 ? 1.5 : 7 / n + 0.5).to_i", 2, Some(3)),
        ("(n != 0 ? 7 / n + 0.5 : 1.5).to_i", 0, Some(1)),
        ("(n != 0 ? 7 / n + 0.5 : 1.5).to_i", 2, Some(3)),
        ("(n == 0 ? 1.5 : 7 / (n - 2) + 0.5).to_i", 2, None),
        ("(n != 0 ? 7 / (n - 2) + 0.5 : 1.5).to_i", 2, None),
    ] {
        assert_eq!(worth(size, n, 0.0), whole, "{size} {n}");
    }
    for (size, n, whole) in [
        ("(n == 0 ? 1.5 : real.to_i + 0.5).to_i", 0, Some(1)),
        ("(n == 0 ? 1.5 : real.to_i + 0.5).to_i", 1, None),
        ("(n == 0 ? real.to_i + 0.5 : 1.5).to_i", 1, Some(1)),
        ("(n == 0 ? real.to_i + 0.5 : 1.5).to_i", 0, None),
    ] {
        assert_eq!(worth(size, n, 1e300), whole, "{size} {n}");
        assert_eq!(
            worth(size, n, 2.5),
            Some(if whole.is_some() { 1 } else { 2 })
        );
    }
}

/// A float, and a structure that is handed a value and reads as many
/// bytes as an expression of it says.
fn handing(arg: &str, ty: &str, size: &str) -> String {
    format!(
        "
meta:
  id: t
  endian: le
seq:
  - id: n
    type: u1
  - id: real
    type: f8
  - id: sub
    type: 'sub({arg})'
types:
  sub:
    params:
      - id: p
        type: {ty}
    seq:
      - id: body
        size: '{size}'
"
    )
}

#[test]
fn a_float_is_handed_to_a_structure() {
    let of = |source: &str, n: u8, real: f64| {
        let mut input = vec![n];
        input.extend(real.to_le_bytes());
        input.extend([0xaa; 16]);
        taken(source, &input).map(|end| end - 9)
    };
    // A float that is read, one that is worked out, one written out.
    assert_eq!(of(&handing("real", "f8", "p.to_i"), 0, 2.5), Some(2));
    assert_eq!(of(&handing("real * 3", "f8", "p.to_i"), 0, 2.5), Some(7));
    assert_eq!(of(&handing("2.9", "f8", "p.to_i"), 0, 0.0), Some(2));
    assert_eq!(
        of(&handing("n == 1 ? real : 4.5", "f8", "p.to_i"), 0, 2.5),
        Some(4)
    );
    // It is a float there in every way.
    assert_eq!(
        of(&handing("real", "f8", "(p + _parent.n).to_i"), 0, 2.5),
        Some(2)
    );
    assert_eq!(
        of(&handing("real", "f8", "p > 2.25 ? 1 : 0"), 0, 2.5),
        Some(1)
    );
    assert_eq!(of(&handing("real", "f8", "(-p).to_i"), 0, -2.5), Some(2));
    // An integer handed for a float is that float.
    assert_eq!(of(&handing("n", "f8", "(p / 2).to_i"), 7, 0.0), Some(3));
    assert_eq!(
        of(&handing("n", "f8", "p / 2 == 3.5 ? 1 : 0"), 7, 0.0),
        Some(1)
    );
    assert_eq!(
        of(&handing("n + 1", "f4", "p / 2 == 4 ? 1 : 0"), 7, 0.0),
        Some(1)
    );
    // A float handed for a float of four bytes is not rounded to one.
    assert_eq!(
        of(&handing("0.1", "f4", "p == 0.1 ? 1 : 0"), 0, 0.0),
        Some(1)
    );
    assert_eq!(
        of(&handing("real", "f4", "p == 0.1 ? 1 : 0"), 0, 0.1),
        Some(1)
    );
    // Handed on to a third.
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: real
    type: f4
  - id: mid
    type: mid(real)
types:
  mid:
    params:
      - id: p
        type: f8
    seq:
      - id: leaf
        type: leaf(p + 0.5, p)
  leaf:
    params:
      - id: q
        type: f8
      - id: r
        type: f8
    seq:
      - id: body
        size: (q + r).to_i
";
    let mut input = 2.25_f32.to_le_bytes().to_vec();
    input.extend([1, 2, 3, 4, 5]);
    assert_eq!(
        read(source, &input),
        r#"{"real":2.25,"mid":{"leaf":{"body":"0102030405"}}}"#
    );
    // A float is no integer, and is not handed for one.
    for ty in ["u1", "s8", "b3", "bool"] {
        assert_eq!(
            refused(&handing("real", ty, "p")),
            ["t/sub: expr/a float where an integer is wanted"],
            "{ty}"
        );
    }
    assert_eq!(
        refused(&handing("real", "f8", "p")),
        ["t::sub/body: expr/a float where an integer is wanted"]
    );
}

/// A structure that holds a float, and what the first type reads after it.
fn holding(ty: &str, size: &str) -> String {
    format!(
        "
meta:
  id: t
  endian: le
seq:
  - id: sub
    type: sub
  - id: body
    size: '{size}'
types:
  sub:
    seq:
      - id: real
        type: {ty}
    instances:
      twice:
        value: real * 2
      whole:
        value: real.to_i
      above:
        value: real > 2.25
"
    )
}

#[test]
fn a_float_is_given_back_by_a_structure() {
    let of = |ty: &str, size: &str, float: &[u8]| {
        let mut input = float.to_vec();
        input.extend([0xaa; 16]);
        taken(&holding(ty, size), &input).map(|end| end - float.len())
    };
    let wide = 2.5_f64.to_le_bytes();
    let narrow = 2.5_f32.to_le_bytes();
    // A field of it, and what it works out from that field.
    assert_eq!(of("f8", "sub.real.to_i", &wide), Some(2));
    assert_eq!(of("f8", "sub.twice.to_i", &wide), Some(5));
    assert_eq!(of("f8", "(sub.real + sub.twice).to_i", &wide), Some(7));
    assert_eq!(of("f8", "sub.real > 2.25 ? 1 : 0", &wide), Some(1));
    assert_eq!(of("f8", "sub.twice == 5 ? 1 : 0", &wide), Some(1));
    // The float of four bytes is given as the float of eight.
    assert_eq!(of("f4", "sub.real.to_i", &narrow), Some(2));
    assert_eq!(of("f4", "sub.twice.to_i", &narrow), Some(5));
    assert_eq!(
        of("f4", "sub.real == 0.1 ? 1 : 0", &0.1_f32.to_le_bytes()),
        Some(0)
    );
    assert_eq!(
        of(
            "f4",
            "sub.twice == 0.20000000298023223876953125 ? 1 : 0",
            &0.1_f32.to_le_bytes()
        ),
        Some(1)
    );
    // What it works out to an integer or to a condition is one.
    assert_eq!(of("f8", "sub.whole + 1", &wide), Some(3));
    assert_eq!(of("f8", "sub.above ? 1 : 0", &wide), Some(1));
    assert_eq!(
        of("f8", "sub.above ? 1 : 0", &2.0_f64.to_le_bytes()),
        Some(0)
    );
    // It is no integer for whoever asks.
    assert_eq!(
        refused(&holding("f8", "sub.real")),
        ["t/body: expr/a float where an integer is wanted"]
    );
    assert_eq!(
        refused(&holding("f8", "sub.twice")),
        ["t/body: expr/a float where an integer is wanted"]
    );
}

/// A structure that holds a float and one that holds an integer under the
/// same name, and a third that is handed one of them whole: it reads two
/// runs of bytes, each as long as an expression says.
fn handed_whole(arg: &str, ty: &str, first: &str, second: &str) -> String {
    format!(
        "
meta:
  id: t
  endian: le
seq:
  - id: sub
    type: real
  - id: other
    type: whole
  - id: taker
    type: taker({arg})
types:
  real:
    seq:
      - id: x
        type: f8
  whole:
    seq:
      - id: x
        type: u8
  taker:
    params:
      - id: p
        type: {ty}
    seq:
      - id: one
        size: '{first}'
      - id: two
        size: '{second}'
"
    )
}

#[test]
fn a_value_handed_under_two_names_is_a_float_under_both_or_is_refused() {
    let of = |source: &str| {
        let mut input = 2.0_f64.to_le_bytes().to_vec();
        input.extend(3_u64.to_le_bytes());
        input.extend([0xaa; 16]);
        taken(source, &input).map(|end| end - 16)
    };
    // The float of the structure above, by the name the structure has
    // there and by the parameter: it is worked out once, and is a float
    // for both, whichever asks first.
    let above = "_parent.sub.x.to_i";
    for (first, second) in [(above, "(p.x * 2).to_i"), ("(p.x * 2).to_i", above)] {
        let source = handed_whole("sub", "real", first, second);
        assert_eq!(of(&source), Some(6), "{first}, {second}");
    }
    // Of a structure whose type is not said, nothing is known to be a
    // float: its whole part is asked for as one number, which is an
    // integer.
    let source = handed_whole("sub", "struct", above, "p.x.to_i");
    assert_eq!(of(&source), Some(4));
    // The float itself is taken for an integer there. It is not handed
    // for one, even when it was worked out as a float for another name.
    for (first, second) in [
        (above, "p.x"),
        ("p.x", above),
        (above, "p.x > 1 ? 1 : 2"),
        ("p.x > 1 ? 1 : 2", above),
    ] {
        assert_eq!(
            refused(&handed_whole("sub", "struct", first, second)),
            ["t/taker: expr/a float where an integer is wanted"],
            "{first}, {second}"
        );
    }
    // Nor is an integer handed for a float: the structure that is handed
    // is not of the type that the parameter says.
    for (first, second) in [("1", "p.x.to_i"), ("_parent.other.x", "p.x.to_i")] {
        assert_eq!(
            refused(&handed_whole("other", "real", first, second)),
            ["t/taker: expr/an integer handed where a float is taken"],
            "{first}, {second}"
        );
    }
    // The integer is one when it is taken for one.
    let source = handed_whole("other", "whole", "_parent.other.x", "p.x - 1");
    assert_eq!(of(&source), Some(5));
}

#[test]
fn a_float_is_asked_of_the_structure_above_and_of_the_first() {
    let source = |size: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: real
    type: f4
  - id: mid
    type: mid
instances:
  twice:
    value: real * 2
types:
  mid:
    seq:
      - id: more
        type: f8
      - id: leaf
        type: leaf
  leaf:
    seq:
      - id: body
        size: '{size}'
"
        )
    };
    let of = |size: &str, real: f32, more: f64| {
        let mut input = real.to_le_bytes().to_vec();
        input.extend(more.to_le_bytes());
        input.extend([0xaa; 16]);
        taken(&source(size), &input).map(|end| end - 12)
    };
    assert_eq!(of("_parent.more.to_i", 0.0, 3.5), Some(3));
    assert_eq!(of("_root.real.to_i", 2.5, 0.0), Some(2));
    assert_eq!(of("_parent._parent.real.to_i", 2.5, 0.0), Some(2));
    assert_eq!(of("_root.twice.to_i", 2.5, 0.0), Some(5));
    assert_eq!(of("(_root.real + _parent.more).to_i", 2.5, 3.75), Some(6));
    assert_eq!(of("_root.real < _parent.more ? 1 : 0", 2.5, 3.75), Some(1));
    assert_eq!(of("_root.real < _parent.more ? 1 : 0", 4.5, 3.75), Some(0));
    assert_eq!(of("_root.mid.more.to_i", 0.0, 3.5), Some(3));
    assert_eq!(
        refused(&source("_parent.more")),
        ["t::leaf/body: expr/a float where an integer is wanted"]
    );
}

#[test]
fn a_float_of_a_structure_above_that_may_be_of_two_types_is_not_known_to_be_one() {
    // The leaf is read by the first type, where `real` is a float, and
    // by another, where it is an integer.
    let source = |size: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: real
    type: f8
  - id: mid
    type: mid
  - id: leaf
    type: leaf
types:
  mid:
    seq:
      - id: real
        type: u1
      - id: leaf
        type: leaf
  leaf:
    seq:
      - id: body
        size: '{size}'
"
        )
    };
    let mut input = 2.5_f64.to_le_bytes().to_vec();
    input.extend([3, 1, 2, 3, 4, 5]);
    // Its whole part is asked for as one number: each structure above
    // works it out from what it has.
    assert_eq!(
        read(&source("_parent.real.to_i"), &input),
        r#"{"real":2.5,"mid":{"real":3,"leaf":{"body":"010203"}},"leaf":{"body":"0405"}}"#
    );
    // The float itself is taken for an integer, and not handed for one.
    for size in [
        "_parent.real",
        "_parent.real + 1",
        "_parent.real > 1 ? 1 : 0",
    ] {
        assert_eq!(
            refused(&source(size)),
            ["t/leaf: expr/a float where an integer is wanted"],
            "{size}"
        );
    }
}

#[test]
fn a_float_of_a_structure_chosen_among_several_is_a_float_once_the_type_is_said() {
    let source = |size: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: n
    type: u1
  - id: either
    type:
      switch-on: n
      cases:
        0: wide
        1: small
  - id: leaf
    type: leaf
types:
  wide:
    seq:
      - id: x
        type: f8
  small:
    seq:
      - id: x
        type: u1
  leaf:
    seq:
      - id: body
        size: '{size}'
"
        )
    };
    let of = |size: &str, input: &[u8]| {
        let mut input = input.to_vec();
        let before = input.len();
        input.extend([0xaa; 16]);
        taken(&source(size), &input).map(|end| end - before)
    };
    let mut wide = vec![0];
    wide.extend(2.5_f64.to_le_bytes());
    for (size, whole) in [
        ("_parent.either.as<wide>.x.to_i", 2),
        ("(_parent.either.as<wide>.x * 2).to_i", 5),
        ("_parent.either.as<wide>.x > 2.25 ? 1 : 0", 1),
        ("_root.either.as<wide>.x.to_i", 2),
    ] {
        assert_eq!(of(size, &wide), Some(whole), "{size}");
        // It is not of that type: there is no such float.
        assert_eq!(of(size, &[1, 7]), None, "{size}");
    }
    // Seen as the other type, the same name is an integer.
    assert_eq!(of("_parent.either.as<small>.x", &[1, 7]), Some(7));
    assert_eq!(
        refused(&source("_parent.either.as<wide>.x")),
        ["t::leaf/body: expr/a float where an integer is wanted"]
    );
    // While the type is not said, it is no value at all.
    assert_eq!(
        refused(&source("_parent.either.x.to_i")),
        ["t/leaf: expr/field of a choice of types"]
    );
}

#[test]
fn a_float_is_asked_for_once_everything_is_read() {
    // An instance that nothing names is read once everything is: what
    // it asks of the structure above may be a float that comes later.
    let after = |size: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: sub
    type: sub
  - id: real
    type: f8
types:
  sub:
    instances:
      tail:
        pos: 0
        size: '{size}'
"
        )
    };
    let input = 2.5_f64.to_le_bytes();
    for (size, tail) in [
        ("_parent.real.to_i", "0000"),
        ("(_parent.real * 2).to_i", "0000000000"),
        ("_parent.real > 2 ? 3 : 4", "000000"),
    ] {
        assert_eq!(
            read(&after(size), &input),
            format!(r#"{{"sub":{{"tail":"{tail}"}},"real":2.5}}"#),
            "{size}"
        );
    }
    // A float is no size there either: the instance is left unread.
    let left = lowered(&after("_parent.real"));
    assert_eq!(left.unread, ["t::sub/tail"]);
    let why: Vec<String> = left.why_unread[0]
        .iter()
        .map(|one| one.to_string())
        .collect();
    assert_eq!(
        why,
        ["t::sub/tail: expr/a float where an integer is wanted"]
    );

    // An element asks of the array it is in: where its sequence is read,
    // the float of the element before it, and in an instance, the float
    // of the last one once the array is read. It is the same name.
    let both = |pad: &str, tail: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: subs
    type: sub
    repeat: expr
    repeat-expr: 2
types:
  sub:
    seq:
      - id: real
        type: f8
      - id: pad
        size: '{pad}'
    instances:
      tail:
        pos: 0
        size: '{tail}'
"
        )
    };
    let mut input = 2.0_f64.to_le_bytes().to_vec();
    input.extend(3.5_f64.to_le_bytes());
    assert_eq!(
        read(&both("0", "_parent.subs.last.real.to_i"), &input),
        r#"{"subs":[{"real":2,"pad":"","tail":"000000"},{"real":3.5,"pad":"","tail":"000000"}]}"#
    );
    assert_eq!(
        read(&both("0", "(_parent.subs.last.real + real).to_i"), &input),
        r#"{"subs":[{"real":2,"pad":"","tail":"0000000000"},{"real":3.5,"pad":"","tail":"00000000000000"}]}"#
    );
    input.extend([0xbb, 0xbb]);
    let so_far = "_parent.subs.size > 0 ? _parent.subs.last.real.to_i : 0";
    assert_eq!(
        read(&both(so_far, "_parent.subs.last.real.to_i"), &input),
        r#"{"subs":[{"real":2,"pad":"","tail":"000000"},{"real":3.5,"pad":"bbbb","tail":"000000"}]}"#
    );
}

/// A small number, floats of one type that an expression counts, and as
/// many bytes as another says.
fn listed(ty: &str, size: &str) -> String {
    format!(
        "
meta:
  id: t
  endian: le
seq:
  - id: n
    type: u1
  - id: reals
    type: {ty}
    repeat: expr
    repeat-expr: 3
  - id: body
    size: '{size}'
"
    )
}

#[test]
fn an_element_of_an_array_of_floats_is_a_float() {
    let of = |ty: &str, size: &str, n: u8| {
        let mut input = vec![n];
        for real in [1.5_f32, 2.5, 4.75] {
            match ty {
                "f4" => input.extend(real.to_le_bytes()),
                _ => input.extend(f64::from(real).to_le_bytes()),
            }
        }
        let floats = input.len();
        input.extend([0xaa; 16]);
        taken(&listed(ty, size), &input).map(|end| end - floats)
    };
    for ty in ["f8", "f4"] {
        assert_eq!(of(ty, "reals[0].to_i", 0), Some(1), "{ty}");
        assert_eq!(of(ty, "reals[1].to_i", 0), Some(2), "{ty}");
        assert_eq!(of(ty, "reals[2].to_i", 0), Some(4), "{ty}");
        assert_eq!(of(ty, "reals.first.to_i", 0), Some(1), "{ty}");
        assert_eq!(of(ty, "reals.last.to_i", 0), Some(4), "{ty}");
        // At a place that is worked out.
        assert_eq!(of(ty, "reals[n].to_i", 1), Some(2), "{ty}");
        assert_eq!(of(ty, "reals[n].to_i", 2), Some(4), "{ty}");
        assert_eq!(of(ty, "reals[n].to_i", 3), None, "{ty}");
        // In any operation of floats.
        assert_eq!(of(ty, "(reals[0] + reals[2]).to_i", 0), Some(6), "{ty}");
        assert_eq!(of(ty, "reals[1] == 2.5 ? 1 : 0", 0), Some(1), "{ty}");
        assert_eq!(of(ty, "reals.last > reals[n] ? 1 : 0", 1), Some(1));
        assert_eq!(of(ty, "reals.last > reals[n] ? 1 : 0", 2), Some(0));
        assert_eq!(of(ty, "(reals.last * n).to_i", 2), Some(9), "{ty}");
        // It is no integer.
        assert_eq!(
            refused(&listed(ty, "reals[0]")),
            ["t/body: expr/a float where an integer is wanted"]
        );
        assert_eq!(
            refused(&listed(ty, "reals.last")),
            ["t/body: expr/a float where an integer is wanted"]
        );
        // Nor for what takes an element without asking what it is: a
        // number is written as text from an integer.
        for size in ["reals[0].to_s.length", "reals.last.to_s.length"] {
            assert_eq!(
                refused(&listed(ty, size)),
                ["t/body: expr/element that is a float"],
                "{ty} {size}"
            );
        }
    }
    // The array itself is still no value, and its least and its greatest
    // element are refused by name.
    assert_eq!(
        refused(&listed("f8", "reals")),
        ["t/body: expr/an array as a value"]
    );
    assert_eq!(
        refused(&listed("f8", "reals.min.to_i")),
        ["t/body: expr/array: min of floats"]
    );
    assert_eq!(
        refused(&listed("f8", "reals.max.to_i")),
        ["t/body: expr/array: max of floats"]
    );
}

#[test]
fn a_float_of_an_element_that_is_a_structure_is_a_float() {
    let source = |size: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: n
    type: u1
  - id: subs
    type: sub
    repeat: expr
    repeat-expr: 2
  - id: body
    size: '{size}'
types:
  sub:
    seq:
      - id: real
        type: f4
    instances:
      twice:
        value: real * 2
"
        )
    };
    let of = |size: &str, n: u8| {
        let mut input = vec![n];
        input.extend(1.5_f32.to_le_bytes());
        input.extend(2.5_f32.to_le_bytes());
        input.extend([0xaa; 16]);
        taken(&source(size), &input).map(|end| end - 9)
    };
    assert_eq!(of("subs[0].real.to_i", 0), Some(1));
    assert_eq!(of("subs[1].real.to_i", 0), Some(2));
    assert_eq!(of("subs[n].real.to_i", 1), Some(2));
    assert_eq!(of("subs.first.real.to_i", 0), Some(1));
    assert_eq!(of("subs.last.real.to_i", 0), Some(2));
    assert_eq!(of("subs[0].twice.to_i", 0), Some(3));
    assert_eq!(of("subs[1].twice.to_i", 0), Some(5));
    assert_eq!(of("(subs[0].real + subs[1].twice).to_i", 0), Some(6));
    assert_eq!(
        refused(&source("subs[0].real")),
        ["t/body: expr/a float where an integer is wanted"]
    );
}

#[test]
fn floats_are_read_until_one_says_so() {
    for ty in ["f8", "f4"] {
        let source = |until: &str| {
            format!(
                "
meta:
  id: t
  endian: le
seq:
  - id: reals
    type: {ty}
    repeat: until
    repeat-until: '{until}'
  - id: last
    type: u1
"
            )
        };
        let file = |floats: &[f32]| {
            let mut input = Vec::new();
            for real in floats {
                match ty {
                    "f4" => input.extend(real.to_le_bytes()),
                    _ => input.extend(f64::from(*real).to_le_bytes()),
                }
            }
            input.push(7);
            input
        };
        assert_eq!(
            read(&source("_ > 1.0"), &file(&[0.5, 1.0, 1.5])),
            r#"{"reals":[0.5,1,1.5],"last":7}"#
        );
        assert_eq!(
            read(&source("_ >= 1.0"), &file(&[0.5, 1.0])),
            r#"{"reals":[0.5,1],"last":7}"#
        );
        // One more float is not read, and the end must come.
        assert_eq!(
            read(&source("_ >= 1.0"), &file(&[0.5, 1.0, 1.5])),
            "no match"
        );
        assert_eq!(read(&source("_ > 1.0"), &file(&[0.5, 1.0])), "no match");
        assert_eq!(
            read(&source("_.to_i == 2"), &file(&[0.5, 2.75])),
            r#"{"reals":[0.5,2.75],"last":7}"#
        );
        assert_eq!(
            read(&source("_ * 2 == _index"), &file(&[9.0, 9.0, 1.0])),
            r#"{"reals":[9,9,1],"last":7}"#
        );
        // The float just read is no integer.
        assert_eq!(
            refused(&source("_")),
            ["t/reals: expr/a float where an integer is wanted"]
        );
    }
    // A field without a name keeps no float.
    let source = "
meta:
  id: t
  endian: le
seq:
  - type: f8
    repeat: until
    repeat-until: _ > 1.0
";
    assert_eq!(
        refused(source),
        ["t/_unnamed0: expr/a float that has no name as a value"]
    );
}

#[test]
fn what_is_checked_of_a_float_may_be_an_expression() {
    let source = |ty: &str, valid: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: real
    type: {ty}
    valid:
{valid}
  - id: body
    size: real.to_i
"
        )
    };
    let wide = |real: f64| {
        let mut input = real.to_le_bytes().to_vec();
        input.extend([0xaa; 8]);
        input
    };
    let narrow = |real: f32| {
        let mut input = real.to_le_bytes().to_vec();
        input.extend([0xaa; 8]);
        input
    };
    let said = source("f8", "      expr: _ > 0.5 and _ < 2.5");
    assert_eq!(taken(&said, &wide(0.75)), Some(8));
    assert_eq!(taken(&said, &wide(2.25)), Some(10));
    assert_eq!(taken(&said, &wide(0.5)), None);
    assert_eq!(taken(&said, &wide(2.5)), None);
    assert_eq!(taken(&said, &wide(f64::NAN)), None);
    let said = source("f4", "      expr: _ * 10 > 1");
    assert_eq!(taken(&said, &narrow(0.1)), Some(4));
    assert_eq!(taken(&said, &narrow(0.0999)), None);
    let said = source("f8", "      expr: _.to_i == 3");
    assert_eq!(taken(&said, &wide(3.5)), Some(11));
    assert_eq!(taken(&said, &wide(4.0)), None);
    // What is said with numbers written out still holds for a float that
    // an expression names: of four bytes, it is compared as it was read.
    let said = source("f4", "      min: 0.1\n      max: 2.5");
    assert_eq!(taken(&said, &narrow(0.1)), Some(4));
    assert_eq!(taken(&said, &narrow(2.5)), Some(6));
    assert_eq!(taken(&said, &narrow(0.099_999_99)), None);
    assert_eq!(taken(&said, &narrow(2.500_000_2)), None);
    let said = source("f4", "      any-of: [0.5, 1.5]");
    assert_eq!(taken(&said, &narrow(0.5)), Some(4));
    assert_eq!(taken(&said, &narrow(1.5)), Some(5));
    assert_eq!(taken(&said, &narrow(1.25)), None);
    // A tenth of eight bytes is no float of four: none is equal to it.
    let said = source("f4", "      eq: 0.1");
    assert_eq!(taken(&said, &narrow(0.1)), None);
    let said = source("f8", "      eq: 2.5");
    assert_eq!(taken(&said, &wide(2.5)), Some(10));
    assert_eq!(taken(&said, &wide(2.25)), None);
    // Each element of an array is checked as it is read.
    let each = "
meta:
  id: t
  endian: le
seq:
  - id: reals
    type: f4
    repeat: expr
    repeat-expr: 2
    valid:
      expr: _ > 0.5
";
    let two = |a: f32, b: f32| [a.to_le_bytes(), b.to_le_bytes()].concat();
    assert_eq!(read(each, &two(0.75, 0.85)), r#"{"reals":[0.75,0.85]}"#);
    assert_eq!(read(each, &two(0.75, 0.25)), "no match");
    assert_eq!(read(each, &two(0.25, 0.75)), "no match");
}

#[test]
fn a_computed_instance_is_a_float_when_its_value_is() {
    let source = |size: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: n
    type: u1
  - id: real
    type: f8
  - id: body
    size: '{size}'
instances:
  more:
    value: real + 1
  twice:
    value: more * 2
  same:
    value: twice
  whole:
    value: same.to_i
  either:
    value: 'n == 1 ? twice : n'
  half:
    value: 0.5
  count:
    value: n * 2
"
        )
    };
    let of = |size: &str, n: u8, real: f64| {
        let mut input = vec![n];
        input.extend(real.to_le_bytes());
        input.extend([0xaa; 32]);
        taken(&source(size), &input).map(|end| end - 9)
    };
    assert_eq!(of("more.to_i", 0, 0.75), Some(1));
    assert_eq!(of("twice.to_i", 0, 0.75), Some(3));
    assert_eq!(of("same.to_i", 0, 0.75), Some(3));
    assert_eq!(of("whole", 0, 0.75), Some(3));
    assert_eq!(of("whole + count", 2, 0.75), Some(7));
    assert_eq!(of("either.to_i", 1, 0.75), Some(3));
    assert_eq!(of("either.to_i", 4, 0.75), Some(4));
    assert_eq!(of("(either / 8).to_i", 20, 0.75), Some(2));
    assert_eq!(of("(half + half + count).to_i", 3, 0.0), Some(7));
    assert_eq!(of("(same - more * 2).to_i + twice.to_i", 0, 0.75), Some(3));
    // One that is an integer stays one, among floats.
    assert_eq!(of("count / 3", 5, 0.75), Some(3));
    assert_eq!(of("(count / 3 + half).to_i", 5, 0.75), Some(3));
    assert_eq!(of("(count / 3.0 + half).to_i", 5, 0.75), Some(3));
    assert_eq!(of("(count / 4 + half).to_i", 5, 0.75), Some(2));
    assert_eq!(of("(count / 4.0 + half).to_i", 5, 0.75), Some(3));
    for float in ["more", "twice", "same", "either", "half"] {
        assert_eq!(
            refused(&source(float)),
            ["t/body: expr/a float where an integer is wanted"],
            "{float}"
        );
    }
}

#[test]
fn a_float_is_looked_for_wherever_a_description_may_have_one() {
    // The only float is a parameter.
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: sub
    type: sub(n)
types:
  sub:
    params:
      - id: p
        type: f8
    seq:
      - id: body
        size: (p / 2 * 2).to_i
";
    assert_eq!(taken(source, &[7; 16]), Some(8));
    // It is an instance read at a position.
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: skipped
    size: 8
  - id: body
    size: (real * 2).to_i
instances:
  real:
    pos: 0
    type: f8
";
    let mut input = 2.5_f64.to_le_bytes().to_vec();
    input.extend([0xaa; 16]);
    assert_eq!(taken(source, &input), Some(13));
    // It is written out in an instance.
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: body
    size: (n * half).to_i
instances:
  half:
    value: 0.5
";
    assert_eq!(taken(source, &[7; 16]), Some(4));
    // It is written out where a field is sized, and nowhere else.
    let source = |size: &str| {
        format!(
            "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: body
    size: '{size}'
"
        )
    };
    assert_eq!(taken(&source("(n * 1.5).to_i"), &[7; 16]), Some(11));
    assert_eq!(taken(&source("n > 6.5 ? 2 : 3"), &[7; 16]), Some(3));
    assert_eq!(
        refused(&source("n * 1.5")),
        ["t/body: expr/a float where an integer is wanted"]
    );
    assert_eq!(
        refused(&source("1.5")),
        ["t/body: expr/a float where an integer is wanted"]
    );
}

#[test]
fn a_float_is_no_condition_and_no_place_of_an_instance() {
    let source = |value: &str, cond: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: n
    type: u1
  - id: real
    type: f8
  - id: body
    size: inst.to_i
instances:
  inst:
    value: '{value}'
    if: '{cond}'
"
        )
    };
    let mut input = vec![1];
    input.extend(2.0_f64.to_le_bytes());
    input.extend([0xaa; 16]);
    // The value is a float, and is the one float that is let through:
    // the condition, which is looked at because the value divides, is
    // not let through after it.
    assert_eq!(taken(&source("(7 / n) * real", "n == 1"), &input), Some(23));
    assert_eq!(
        taken(&source("(7 / n) * real", "real > 1"), &input),
        Some(23)
    );
    assert_eq!(
        refused(&source("(7 / n) * real", "real")),
        ["t/body: expr/a float where an integer is wanted"]
    );
    // Where an instance is read is no float either: the instance is
    // left unread, and a field that names it is refused.
    let placed = |place: &str, size: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: real
    type: f8
  - id: body
    size: {size}
instances:
  tail:
    pos: '{place}'
    type: u1
"
        )
    };
    let input = 2.0_f64.to_le_bytes();
    assert_eq!(
        read(&placed("real.to_i", "0"), &input),
        r#"{"real":2,"body":"","tail":0}"#
    );
    for place in ["real", "real * 1", "-real"] {
        let left = lowered(&placed(place, "0"));
        assert_eq!(left.unread, ["t/tail"], "{place}");
        let why: Vec<String> = left.why_unread[0]
            .iter()
            .map(|one| one.to_string())
            .collect();
        assert_eq!(
            why,
            ["t/tail: expr/a float where an integer is wanted"],
            "{place}"
        );
        assert_eq!(
            refused(&placed(place, "tail")),
            ["t/tail: expr/a float where an integer is wanted"],
            "{place}"
        );
    }
}

#[test]
fn a_float_is_refused_by_name_where_an_integer_is_wanted() {
    let wanted = ["t/body: expr/a float where an integer is wanted".to_string()];
    for size in [
        "real",
        "1.5",
        "real + 1",
        "n + 0.5",
        "n * real",
        "-real",
        "n == 1 ? real : 2",
        "n == 1 ? 2 : 1.5",
        "real.to_i + 1.5",
        "real ? 1 : 0",
        "n == 1 ? (real ? 1 : 0) : 2",
    ] {
        assert_eq!(stops(size), wanted, "{size}");
    }
    // Wherever an integer is wanted of a field.
    let field = |lines: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: real
    type: f8
  - id: x
{lines}
"
        )
    };
    for lines in [
        "    size: 1\n    if: real",
        "    type: u1\n    repeat: expr\n    repeat-expr: real",
        "    type: u1\n    repeat: expr\n    repeat-expr: real * 2",
        "    type: u1\n    repeat: until\n    repeat-until: real",
        "    type:\n      switch-on: real\n      cases:\n        1: u1",
        "    type: u1\n    valid:\n      expr: real",
    ] {
        assert_eq!(
            refused(&field(lines)),
            ["t/x: expr/a float where an integer is wanted"],
            "{lines}"
        );
    }
    // Where an instance is.
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: real
    type: f8
  - id: body
    size: far
instances:
  far:
    pos: real
    type: u1
";
    assert_eq!(
        refused(source),
        ["t/far: expr/a float where an integer is wanted"]
    );
    // Which element of an array, and which of the elements of an array of
    // structures.
    let source = |size: &str| {
        format!(
            "
meta:
  id: t
  endian: le
seq:
  - id: real
    type: f8
  - id: ns
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: subs
    type: sub
    repeat: expr
    repeat-expr: 2
  - id: body
    size: '{size}'
types:
  sub:
    seq:
      - id: more
        type: f8
"
        )
    };
    for size in ["ns[real]", "ns[real * 0]", "subs[real].more.to_i"] {
        assert_eq!(refused(&source(size)), wanted, "{size}");
    }
    // Cut to an integer, a float says which.
    let mut input = 1.0_f64.to_le_bytes().to_vec();
    input.extend([0, 0]);
    input.extend(5.5_f64.to_le_bytes());
    input.extend(3.5_f64.to_le_bytes());
    input.extend([0xaa; 8]);
    assert_eq!(
        taken(&source("subs[real.to_i].more.to_i"), &input),
        Some(8 + 2 + 16 + 3)
    );
}

#[test]
fn what_is_not_done_with_a_float_is_refused_by_name() {
    for (size, construct) in [
        ("real % 2", "expr/remainder of a float"),
        ("n % real", "expr/remainder of a float"),
        ("(real % 2).to_i", "expr/remainder of a float"),
        ("7.5 % 2", "expr/remainder of a float"),
        ("real & 1", "expr/bits or logic on a float"),
        ("n | real", "expr/bits or logic on a float"),
        ("real ^ real", "expr/bits or logic on a float"),
        ("real << 1", "expr/bits or logic on a float"),
        ("n >> real", "expr/bits or logic on a float"),
        ("(real and n == 1) ? 1 : 0", "expr/bits or logic on a float"),
        ("(n == 1 or real) ? 1 : 0", "expr/bits or logic on a float"),
        ("(not real) ? 1 : 0", "expr/bits or logic on a float"),
        ("~real", "expr/bits or logic on a float"),
        ("real.as<u4>", "expr/cast of a float"),
        ("real.as<f4>.to_i", "expr/cast of a float"),
        ("(real + 1).as<s8>", "expr/cast of a float"),
        ("real.floor", "expr/method: floor"),
        ("real.to_s.length", "expr/method: to_s"),
        ("n.as<f8>.to_i", "expr/cast to a float"),
        (
            "[1.5, real][n].to_i",
            "expr/element of a list of floats written out",
        ),
        (
            "[1.5, 2.5].first.to_i",
            "expr/element of a list of floats written out",
        ),
        ("[1.5, 2.5][n]", "expr/a float where an integer is wanted"),
        (
            r#"real == "a" ? 1 : 0"#,
            "expr/a float compared with a string",
        ),
    ] {
        assert_eq!(stops(size), [format!("t/body: {construct}")], "{size}");
    }
    // A choice between types one of which is a float is still no value.
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: n
    type: u1
  - id: x
    type:
      switch-on: n
      cases:
        0: f4
        1: u4
  - id: body
    size: 'x > 1 ? 1 : 0'
";
    assert_eq!(refused(source), ["t/body: expr/a structure as a value"]);
}

/// A float written out, and then as many instances as asked, each worked
/// out from the one before it.
fn chained(instances: usize) -> String {
    let mut source = String::from(
        "
meta:
  id: t
seq:
  - id: body
    size: last.to_i
instances:
  x0:
    value: 1.5
",
    );
    for index in 1..=instances {
        let before = index - 1;
        source += &format!("  x{index}:\n    value: x{before} + 1\n");
    }
    source += &format!("  last:\n    value: x{instances}\n");
    source
}

#[test]
fn what_is_too_much_for_a_plan_is_refused_when_it_is_floats() {
    // A chain of instances that is worked out: 1.5 and one for each.
    assert_eq!(taken(&chained(5), &[0xaa; 300]), Some(6));
    assert_eq!(taken(&chained(20), &[0xaa; 300]), Some(21));
    // A longer one is nested too deep for an expression, however long: it
    // is refused, and nothing overflows while it is looked through.
    for instances in [40, 70, 150, 400, 3000] {
        assert_eq!(
            refused(&chained(instances)),
            ["t/body: expr/nested more than 64 deep"],
            "{instances}"
        );
    }
    // One that is worked out from itself.
    let source = "
meta:
  id: t
seq:
  - id: body
    size: a.to_i
instances:
  a:
    value: b + 0.5
  b:
    value: a * 2
";
    assert_eq!(
        refused(source),
        ["t/body: expr/a float where an integer is wanted"]
    );
    // As many floats as a rule keeps values, and one more.
    let many = |floats: usize| {
        let mut source = String::from("\nmeta:\n  id: t\n  endian: be\nseq:\n");
        for index in 0..floats {
            source += &format!("  - id: r{index}\n    type: f8\n");
        }
        let sum: Vec<String> = (0..floats).map(|index| format!("r{index}")).collect();
        source + &format!("  - id: body\n    size: ({}).to_i\n", sum.join(" + "))
    };
    let mut input = Vec::new();
    for _ in 0..31 {
        input.extend(0.25_f64.to_be_bytes());
    }
    input.extend([0xaa; 16]);
    assert_eq!(taken(&many(31), &input), Some(31 * 8 + 7));
    assert_eq!(refused(&many(40)), ["t: type/more than 32 values kept"]);
}

#[test]
fn a_plan_without_a_float_is_the_plan_it_was() {
    // A description that names no float, beside the same with a float
    // that nothing names: the float is read and kept nowhere.
    let plain = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: body
    size: n * 2
";
    let with = "
meta:
  id: t
  endian: be
seq:
  - id: n
    type: u1
  - id: body
    size: n * 2
  - id: real
    type: f8
";
    let (plain, with) = (lowered(plain), lowered(with));
    let ops = |lowered: &Lowered| format!("{:?}", lowered.plan);
    assert!(!ops(&plain).contains("FromSingle") && !ops(&plain).contains("FromInt"));
    assert!(!ops(&with).contains("FromSingle") && !ops(&with).contains("FromInt"));
    assert!(
        ops(&with).contains("prim: F64Be, into: None"),
        "{}",
        ops(&with)
    );
    // A float of four bytes that nothing names is not made one of eight.
    let unnamed = "
meta:
  id: t
  endian: be
seq:
  - id: real
    type: f4
    valid:
      min: 0.5
";
    assert!(!ops(&lowered(unnamed)).contains("FromSingle"));
    // Named, it is: once, where it is read.
    let named = "
meta:
  id: t
  endian: be
seq:
  - id: real
    type: f4
    valid:
      min: 0.5
  - id: body
    size: (real + real).to_i
";
    assert_eq!(ops(&lowered(named)).matches("FromSingle").count(), 1);
}

/// Kaitai's own suite, when its submodule is there.
fn kaitai() -> Option<PathBuf> {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    if !suite.join("formats").is_dir() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return None;
    }
    Some(suite)
}

#[test]
fn the_descriptions_of_the_suite_that_work_floats_out_are_lowered() {
    let Some(suite) = kaitai() else { return };
    let input = fs::read(suite.join("src/floating_points.bin")).unwrap();
    for (description, expected) in [
        (
            "float_to_i.ksy",
            r#"{"single_value":0.5,"double_value":0.25,"single_value_if":0.5,"double_value_if":0.25}"#,
        ),
        (
            "floating_points.ksy",
            concat!(
                r#"{"single_value":0.5,"double_value":0.25,"single_value_be":0.5,"#,
                r#""double_value_be":0.25,"approximate_value":1.2345}"#
            ),
        ),
    ] {
        let path = suite.join("formats").join(description);
        let library = load(&path, &suite.join("formats")).unwrap_or_else(|error| panic!("{error}"));
        let lowered = lower(&library).unwrap_or_else(|refused| {
            let refused: Vec<String> = refused.iter().map(|one| one.to_string()).collect();
            panic!("{description}: {refused:?}")
        });
        let parsed = plan::run(&lowered.plan, &input).unwrap().unwrap();
        assert_eq!(json(&lowered, &parsed, &input).unwrap(), expected);
    }
    // Neither names a float in what it reads, so neither keeps one.
    for description in ["expr_ops_parens.ksy", "type_ternary_2nd_falsy.ksy"] {
        let path = suite.join("formats").join(description);
        let library = load(&path, &suite.join("formats")).unwrap_or_else(|error| panic!("{error}"));
        assert!(lower(&library).is_ok(), "{description}");
    }
}

#[test]
fn the_values_of_the_suite_are_worked_out_from_its_own_file() {
    let Some(suite) = kaitai() else { return };
    let input = fs::read(suite.join("src/floating_points.bin")).unwrap();
    // The fields of `floating_points.ksy` and of `float_to_i.ksy`, and one
    // byte for each value that the suite expects of them, read where the
    // file ends when the value is the expected one.
    let source = |values: &[(&str, &str)]| {
        let mut source = String::from(
            "
meta:
  id: t
  endian: le
seq:
  - id: single_value
    type: f4
  - id: double_value
    type: f8
  - id: single_value_be
    type: f4be
  - id: double_value_be
    type: f8be
  - id: approximate_value
    type: f4
",
        );
        for (index, (actual, expected)) in values.iter().enumerate() {
            source +=
                &format!("  - id: v{index}\n    size: '({actual}) == ({expected}) ? 0 : 1'\n");
        }
        source
    };
    let expected = [
        ("single_value + 1", "1.5"),
        ("single_value + 0.5", "1.0"),
        ("double_value + 0.05", "0.3"),
        ("single_value.to_i", "0"),
        ("double_value.to_i", "0"),
        ("single_value_be.to_i", "0"),
        ("double_value_be.to_i", "0"),
        ("single_value", "0.5"),
        ("double_value_be", "0.25"),
        ("approximate_value.to_i", "1"),
        ("(approximate_value * 10000).to_i", "12345"),
    ];
    assert_eq!(taken(&source(&expected), &input), Some(input.len()));
    // Each of them decides: with another value expected, a byte is wanted
    // that the file does not have.
    for index in 0..expected.len() {
        let mut other = expected;
        other[index].1 = "7";
        assert_eq!(taken(&source(&other), &input), None, "{:?}", other[index]);
    }
    // The float of four bytes is not the float of eight written the same.
    let other = [("approximate_value", "1.2345")];
    assert_eq!(taken(&source(&other), &input), None);
    let same = [("approximate_value", "1.2345000505447388")];
    assert_eq!(taken(&source(&same), &input), Some(input.len()));
}
