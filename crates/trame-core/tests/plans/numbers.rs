//! Numbers in a plan: the one definition of their arithmetic, held against
//! the expression language, which works in wider numbers, and against
//! values worked out apart from this crate; what the check says of them,
//! the keys of the units that hold them, and the reference engine.
//!
//! A float is written as its bits, which are those that the `struct` module
//! of Python 3 gives: a float that the machine adds is compared with the
//! float that IEEE 754 says, not with itself.

use std::cell::RefCell;
use std::collections::HashSet;

use trame_core::expr::{BinOp, Env, EvalError, Expr, Value, eval};
use trame_core::plan::build::*;
use trame_core::plan::{Error, NAN, Num, NumOp, Op, float_remainder, run};
use trame_core::prim::Prim;
use trame_testing::drawn::drawn;
use trame_testing::plans::{NUM_OPS, word};

use crate::{one, rule};
use trame_testing::tag;

const INF: u64 = 0x7ff0_0000_0000_0000;
const MINUS: u64 = 1 << 63;
/// `2^53`, past which not every integer is a float.
const EXACT: u64 = 0x4340_0000_0000_0000;
/// `2^63`, the first float that no integer of 64 bits holds.
const BEYOND: u64 = 0x43e0_0000_0000_0000;
/// The least float above zero, and the greatest.
const LEAST: u64 = 1;
const MOST: u64 = 0x7fef_ffff_ffff_ffff;

/// What is not a number, written in several ways: the one of a plan, the
/// one an x86 gives for 0 by 0, one that signals, one with every bit set
/// and one with a payload.
const NANS: [u64; 5] = [
    0x7ff8_0000_0000_0000,
    0xfff8_0000_0000_0000,
    0x7ff0_0000_0000_0001,
    0xffff_ffff_ffff_ffff,
    0xfff4_0000_dead_beef,
];

struct Nothing;

impl Env for Nothing {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        Err(EvalError::UnknownName(name.into()))
    }
}

/// What the expression language makes of two numbers: an integer cut to 64
/// bits, the bits of a float, what is not a number in its one writing.
/// Nothing for a division by zero.
fn said(op: BinOp, a: Expr, b: Expr) -> Option<u64> {
    match eval(&Expr::Binary(op, Box::new(a), Box::new(b)), &Nothing) {
        Ok(Value::Int(value)) => Some(value as u64),
        Ok(Value::Bool(value)) => Some(value.into()),
        Ok(Value::Float(value)) if value.is_nan() => Some(NAN as u64),
        Ok(Value::Float(value)) => Some(value.to_bits()),
        Err(EvalError::DivisionByZero) => None,
        other => panic!("{other:?}"),
    }
}

/// What an operation is worth, by the expression language: of integers with
/// a sign, of integers without one, or of floats.
fn wanted(op: NumOp, a: u64, b: u64) -> u64 {
    use NumOp::*;
    let int = |word: u64| Expr::Int((word as i64).into());
    let count = |word: u64| Expr::Int(word.into());
    let float = |word: u64| Expr::Float(f64::from_bits(word));
    let bits = b & 63;
    let zero = || Expr::Float(0.0);
    let ints = |op| said(op, int(a), int(b));
    let counts = |op| said(op, count(a), count(b));
    let floats = |op| said(op, float(a), float(b));
    let value = match op {
        Add => ints(BinOp::Add),
        Sub => ints(BinOp::Sub),
        Mul => ints(BinOp::Mul),
        And => ints(BinOp::BitAnd),
        Or => ints(BinOp::BitOr),
        Xor => ints(BinOp::BitXor),
        // By the low six bits.
        Shl => said(BinOp::Shl, int(a), int(bits)),
        Shr => said(BinOp::Shr, int(a), int(bits)),
        UShr => said(BinOp::Shr, count(a), int(bits)),
        Eq => ints(BinOp::Eq),
        Ne => ints(BinOp::Ne),
        Lt => ints(BinOp::Lt),
        Le => ints(BinOp::Le),
        Div => ints(BinOp::Div),
        Rem => ints(BinOp::Rem),
        ULt => counts(BinOp::Lt),
        ULe => counts(BinOp::Le),
        UDiv => counts(BinOp::Div),
        URem => counts(BinOp::Rem),
        UMulHigh => Some(((u128::from(a) * u128::from(b)) >> 64) as u64),
        FAdd => floats(BinOp::Add),
        FSub => floats(BinOp::Sub),
        FMul => floats(BinOp::Mul),
        FDiv => floats(BinOp::Div),
        FRem => floats(BinOp::Rem),
        FEq => floats(BinOp::Eq),
        FNe => floats(BinOp::Ne),
        FLt => floats(BinOp::Lt),
        FLe => floats(BinOp::Le),
        // Beside a float, an integer is the float nearest to it.
        FromInt => said(BinOp::Add, int(a), zero()),
        FromUnsigned => said(BinOp::Add, count(a), zero()),
        FromSingle => match f32::from_bits(a as u32) {
            float if float.is_nan() => Some(NAN as u64),
            float => Some(f64::from(float).to_bits()),
        },
        ToInt => match eval(&Expr::Member(Box::new(float(a)), "to_i".into()), &Nothing) {
            // As near as 64 bits hold.
            Ok(Value::Int(value)) => Some(value.clamp(i64::MIN.into(), i64::MAX.into()) as u64),
            // The language has no integer for these.
            _ => Some(match f64::from_bits(a) {
                float if float.is_nan() => 0,
                float if float > 0.0 => i64::MAX as u64,
                _ => i64::MIN as u64,
            }),
        },
    };
    // The language has no answer to a division by zero: a plan gives 0, and
    // asks before that the divisor is not.
    value.unwrap_or(0)
}

fn apply(op: NumOp, a: u64, b: u64) -> u64 {
    op.apply(a as i64, b as i64) as u64
}

fn bin(op: NumOp, a: Num, b: Num) -> Num {
    Num::Bin(op, Box::new(a), Box::new(b))
}

#[tag(drawn)]
#[test]
fn a_plan_works_numbers_out_as_the_expression_language_does() {
    let seen = RefCell::new(HashSet::new());
    drawn(6000, 12, |c| {
        let op = c.pick(&NUM_OPS);
        let [a, b] = [(); 2].map(|()| match c.one_in(8) {
            true => c.pick(&NANS),
            false => word(c) as u64,
        });
        let what = || format!("{op:?} of {a:#x} and {b:#x}");
        let value = apply(op, a, b);
        assert_eq!(value, wanted(op, a, b), "{}", what());
        // The reference engine gives the same of two numbers that it read.
        let second = if op.takes_one() { num(0) } else { slot(1) };
        let holds = |value: u64| {
            let of = bin(op, slot(0), second.clone()).is(value as i64);
            let read = [keep(Prim::U64Be, 0), keep(Prim::U64Le, 1), check(of), end()];
            let input = [a.to_be_bytes(), b.to_le_bytes()].concat();
            run(&one(2, seq(read)), &input).unwrap().is_some()
        };
        assert!(holds(value) && !holds(value ^ 1), "{}", what());
        seen.borrow_mut().insert(format!("{op:?} {value}"));
    });
    assert!(seen.borrow().len() > 1000, "{}", seen.borrow().len());
}

#[test]
fn an_operation_of_floats_gives_the_nearest_float() {
    use NumOp::{FAdd, FDiv, FEq, FLt, FMul, FRem, FSub};
    let [one, two, three] = [1.0, 2.0, 3.0].map(f64::to_bits);
    for (op, a, b, wanted) in [
        // 0.1 + 0.2 is not 0.3, and 0.25 + 0.05 is.
        (
            FAdd,
            0x3fb9_9999_9999_999a,
            0x3fc9_9999_9999_999a,
            0x3fd3_3333_3333_3334,
        ),
        (
            FAdd,
            0x3fd0_0000_0000_0000,
            0x3fa9_9999_9999_999a,
            0x3fd3_3333_3333_3333,
        ),
        (FDiv, one, three, 0x3fd5_5555_5555_5555),
        (FDiv, 0x401c_0000_0000_0000, two, 0x400c_0000_0000_0000),
        (FSub, one, 0x3ff8_0000_0000_0000, 0xbfe0_0000_0000_0000),
        (FMul, 0xc005_9999_9999_999a, two, 0xc015_9999_9999_999a),
        // Between two floats as near, the one whose last bit is 0.
        (FAdd, EXACT, one, EXACT),
        (FAdd, EXACT, three, EXACT + 2),
        (FAdd, EXACT + 1, one, EXACT + 2),
        (FDiv, LEAST, two, 0),
        (FDiv, 0x0000_0000_0000_0003, two, 2),
        (FMul, LEAST, 0x3fe0_0000_0000_0000, 0),
        // Numbers that are not normal are exact where they can be.
        (FDiv, 0x0010_0000_0000_0000, two, 0x0008_0000_0000_0000),
        (FAdd, 0x000f_ffff_ffff_ffff, LEAST, 0x0010_0000_0000_0000),
        (FSub, 0x0010_0000_0000_0000, LEAST, 0x000f_ffff_ffff_ffff),
        // Past the greatest float is an infinity.
        (FAdd, MOST, MOST, INF),
        (FMul, MOST, two, INF),
        (FMul, 0xffef_ffff_ffff_ffff, two, INF | MINUS),
        (FSub, 0xffef_ffff_ffff_ffff, MOST, INF | MINUS),
        // By zero: an infinity of the sign of both.
        (FDiv, one, 0, INF),
        (FDiv, one, MINUS, INF | MINUS),
        (FDiv, 0xbff0_0000_0000_0000, 0, INF | MINUS),
        // The zeros keep their signs as IEEE 754 says.
        (FAdd, MINUS, 0, 0),
        (FAdd, MINUS, MINUS, MINUS),
        (FSub, 0, 0, 0),
        (FMul, 0xbff0_0000_0000_0000, 0, MINUS),
        (FMul, MINUS, MINUS, 0),
        // The zeros of both signs are one float, and two integers; below
        // zero the bits are in the other order.
        (FEq, MINUS, 0, 1),
        (NumOp::Eq, MINUS, 0, 0),
        (FLt, 0xbff0_0000_0000_0000, 0xc005_9999_9999_999a, 0),
        (NumOp::Lt, 0xbff0_0000_0000_0000, 0xc005_9999_9999_999a, 1),
        // What is not a number has one writing.
        (FDiv, 0, 0, 0x7ff8_0000_0000_0000),
        (FSub, INF, INF, 0x7ff8_0000_0000_0000),
        (FMul, INF | MINUS, MINUS, 0x7ff8_0000_0000_0000),
        (FRem, one, 0, 0x7ff8_0000_0000_0000),
    ] {
        assert_eq!(apply(op, a, b), wanted, "{op:?} {a:#x} {b:#x}");
    }
}

/// What Python 3 gives for `a % b`: it rounds the quotient down, for floats
/// as for integers.
#[test]
fn the_remainder_of_floats_is_what_is_left_once_the_quotient_is_rounded_down() {
    let (least, inf) = (f64::from_bits(LEAST), f64::INFINITY);
    for (a, b, bits) in [
        (7.5, 2.0, 0x3ff8_0000_0000_0000),   // 1.5
        (-7.5, 2.0, 0x3fe0_0000_0000_0000),  // 0.5
        (7.5, -2.0, 0xbfe0_0000_0000_0000),  // -0.5
        (-7.5, -2.0, 0xbff8_0000_0000_0000), // -1.5
        (5.0, 3.0, 0x4000_0000_0000_0000),   // 2
        (-5.0, 3.0, 0x3ff0_0000_0000_0000),  // 1
        (1.5, 1.0, 0x3fe0_0000_0000_0000),   // 0.5
        (-1.5, 1.0, 0x3fe0_0000_0000_0000),  // 0.5
        (0.1, 1.0, 0x3fb9_9999_9999_999a),   // 0.1
        (-2.7, 1.0, 0x3fd3_3333_3333_3330),  // 0.2999999999999998
        // Nothing left is a zero of the sign of the divisor.
        (6.0, 3.0, 0),
        (-6.0, 3.0, 0),
        (6.0, -3.0, 1 << 63),
        (0.0, 3.0, 0),
        (-0.0, 3.0, 0),
        (0.0, -3.0, 1 << 63),
        // No float is 0.1: what is left says so.
        (1.0, 0.1, 0x3fb9_9999_9999_9996), // 0.09999999999999995
        (0.3, 0.1, 0x3fb9_9999_9999_9998), // 0.09999999999999998
        // The nearest float to what is left is the divisor.
        (-least, 1.0, 0x3ff0_0000_0000_0000),
        (least, -1.0, 0xbff0_0000_0000_0000),
        (-0.1, 1e300, 0x7e37_e43c_8800_759c),
        // Far apart, what is left is still exact.
        (1e300, 3.0, 0),
        (-1e300, 3.0, 0),
        (1e300, 0.1, 0x3f1d_66e8_1bc3_7800), // 0.00011215964963492975
        (f64::MAX, least, 0),
        (f64::MIN_POSITIVE, -3.0 * least, 0x8000_0000_0000_0002),
        // By an infinity.
        (1.0, inf, 0x3ff0_0000_0000_0000),
        (1.0, -inf, 0xfff0_0000_0000_0000),
        (-1.0, inf, 0x7ff0_0000_0000_0000),
        (-1.0, -inf, 0xbff0_0000_0000_0000),
        (0.0, -inf, 1 << 63),
        (-0.0, inf, 0),
        (9_007_199_254_740_992.0, 2.0, 0),
        (9.223_372_036_854_776e18, 1e10, 0x41f9_8939_4000_0000), // 6854775808
    ] {
        let value = NumOp::FRem.apply(a.to_bits() as i64, b.to_bits() as i64) as u64;
        assert_eq!(value, bits, "{a} % {b}: {value:#018x}");
        assert_eq!(float_remainder(a, b).to_bits(), bits, "{a} % {b}");
    }
}

#[test]
fn a_number_becomes_another_as_it_is_written_here() {
    let integers: [(i64, u64); 16] = [
        (0, 0),
        (1, 0x3ff0_0000_0000_0000),
        (-1, 0xbff0_0000_0000_0000),
        (1_000_000_000_000_000_000, 0x43ab_c16d_674e_c800),
        // Every integer up to 2^53 is a float; past it, the nearest, and
        // of two as near the one whose last bit is 0.
        ((1 << 53) - 1, EXACT - 1),
        (1 << 53, EXACT),
        ((1 << 53) + 1, EXACT),
        ((1 << 53) + 2, EXACT + 1),
        ((1 << 53) + 3, EXACT + 2),
        (-(1 << 53) - 1, EXACT | MINUS),
        (i64::MAX, BEYOND),
        (i64::MAX - 511, BEYOND),
        (i64::MAX - 512, BEYOND - 1),
        (i64::MAX - 1023, BEYOND - 1),
        (i64::MIN, BEYOND | MINUS),
        (i64::MIN + 1, BEYOND | MINUS),
    ];
    let singles: [(u32, u64); 16] = [
        (0x0000_0000, 0),
        (0x8000_0000, MINUS),
        (0x3f00_0000, 0x3fe0_0000_0000_0000), // 0.5
        (0x3f9e_0419, 0x3ff3_c083_2000_0000), // 1.2345 as four bytes hold it
        (0x4049_0fdb, 0x4009_21fb_6000_0000), // pi, likewise
        (0x0000_0001, 0x36a0_0000_0000_0000), // the least above zero
        (0x007f_ffff, 0x380f_ffff_c000_0000), // the greatest not normal
        (0x0080_0000, 0x3810_0000_0000_0000), // the least that is
        (0x7f7f_ffff, 0x47ef_ffff_e000_0000), // the greatest
        (0x7f80_0000, INF),
        (0xff80_0000, INF | MINUS),
        // What is not a number, however four bytes write it.
        (0x7fc0_0000, NAN as u64),
        (0xffc0_0000, NAN as u64),
        (0x7fa0_0001, NAN as u64),
        (0x7f80_0001, NAN as u64),
        (u32::MAX, NAN as u64),
    ];
    let cut: [(u64, i64); 20] = [
        (0, 0),
        (MINUS, 0),
        (0x3fe0_0000_0000_0000, 0),  // 0.5
        (0xbfe0_0000_0000_0000, 0),  // -0.5
        (0x3ff3_be76_c8b4_3958, 1),  // 1.234
        (0x3ff8_0000_0000_0000, 1),  // 1.5
        (0x3ffe_6666_6666_6666, 1),  // 1.9
        (0xc005_9999_9999_999a, -2), // -2.7
        (0x402b_cccc_cccc_cccd, 13), // 13.9
        (0x0000_0000_0000_0001, 0),
        (EXACT, 1 << 53),
        (EXACT | MINUS, -(1 << 53)),
        // The greatest float that 64 bits hold, and the first they do not.
        (BEYOND - 1, i64::MAX - 1023),
        (BEYOND, i64::MAX),
        (0x7e37_e43c_8800_759c, i64::MAX),
        (INF, i64::MAX),
        (BEYOND | MINUS, i64::MIN),
        ((BEYOND | MINUS) + 1, i64::MIN),
        (INF | MINUS, i64::MIN),
        (NAN as u64, 0),
    ];
    // Without a sign. Of two floats as near, the one whose last bit is 0.
    let counts: [(u64, u64); 6] = [
        (u64::MAX, 0x43f0_0000_0000_0000),
        (1 << 63, BEYOND),
        ((1 << 63) + 1024, BEYOND),
        ((1 << 63) + 1025, BEYOND + 1),
        ((1 << 53) + 1, EXACT),
        (0, 0),
    ];
    let integers = integers.map(|(from, to)| (NumOp::FromInt, from as u64, to));
    let singles = singles.map(|(from, to)| (NumOp::FromSingle, from.into(), to));
    let cut = cut.map(|(from, to)| (NumOp::ToInt, from, to as u64));
    let counts = counts.map(|(from, to)| (NumOp::FromUnsigned, from, to));
    for (op, from, to) in [&integers[..], &singles, &cut, &counts].concat() {
        assert_eq!(apply(op, from, 0), to, "{op:?} {from:#x}");
    }
}

#[test]
fn a_number_without_a_sign_is_what_64_bits_count() {
    let top = u64::MAX;
    for (op, a, b, wanted) in [
        (NumOp::ULt, 5, top, 1),
        (NumOp::ULt, top, 5, 0),
        (NumOp::ULe, top, top, 1),
        (NumOp::UDiv, top, 10, 1_844_674_407_370_955_161),
        (NumOp::URem, top, 10, 5),
        (NumOp::UDiv, top, 0, 0),
        (NumOp::URem, top, 0, 0),
        (NumOp::UShr, top, 63, 1),
        (NumOp::UShr, top, 64, top),
        (NumOp::UMulHigh, top, top, top - 1),
        (NumOp::UMulHigh, 1 << 32, (1 << 32) - 1, 0),
        // With a sign, rounded down, and what does not fit goes round.
        (NumOp::Div, -7_i64 as u64, 2, -4_i64 as u64),
        (NumOp::Rem, -7_i64 as u64, 2, 1),
        (NumOp::Div, MINUS, top, MINUS),
    ] {
        assert_eq!(apply(op, a, b), wanted, "{op:?} {a:#x} {b:#x}");
    }
}

#[test]
fn what_takes_one_number_is_refused_a_second_by_the_check() {
    for op in NUM_OPS {
        let of_one = matches!(
            op,
            NumOp::FromInt | NumOp::FromSingle | NumOp::ToInt | NumOp::FromUnsigned
        );
        assert_eq!(op.takes_one(), of_one, "{op:?}");
        let of = |second: Num| bin(op, slot(0), second);
        assert_eq!(one(1, check(of(num(0)))).check(), Ok(()), "{op:?}");
        for second in [num(1), slot(0), Num::Pos] {
            // Wherever the number stands: alone, under another, and in what
            // a rule gives back.
            let under = one(1, check(of(second.clone()).f_add(float(1.0))));
            let mut giving = one(1, seq([]));
            giving.rules[0].gives = vec![of(second.clone())];
            for plan in [one(1, check(of(second))), under, giving] {
                let wanted = format!("rule 0: {op:?} of two numbers, it takes one");
                let error = plan.check().map_err(|error| error.to_string());
                assert_eq!(error, if of_one { Err(wanted) } else { Ok(()) });
                // And by a run, before anything is read.
                let refused = matches!(run(&plan, b""), Err(Error::Plan(_)));
                assert_eq!(refused, of_one, "{op:?}");
            }
        }
    }
}

#[test]
fn the_builders_write_the_operations_they_name() {
    use NumOp::*;
    let (a, b) = (|| slot(0), || slot(1));
    for (built, op) in [
        (a().f_add(b()), FAdd),
        (a().f_sub(b()), FSub),
        (a().f_mul(b()), FMul),
        (a().f_div(b()), FDiv),
        (a().f_rem(b()), FRem),
        (a().f_is(b()), FEq),
        (a().f_is_not(b()), FNe),
        (a().f_below(b()), FLt),
        (a().f_at_most(b()), FLe),
        (a().u_below(b()), ULt),
        (a().u_at_most(b()), ULe),
        (a().u_div(b()), UDiv),
        (a().u_rem(b()), URem),
        (a().u_shr(b()), UShr),
        (a().u_mul_high(b()), UMulHigh),
    ] {
        assert_eq!(built, bin(op, slot(0), slot(1)));
    }
    assert_eq!(a().f_above(b()), bin(FLt, slot(1), slot(0)));
    assert_eq!(a().f_at_least(b()), bin(FLe, slot(1), slot(0)));
    for (built, op) in [
        (a().from_int(), FromInt),
        (a().from_single(), FromSingle),
        (a().to_int(), ToInt),
        (a().from_unsigned(), FromUnsigned),
    ] {
        assert_eq!(built, bin(op, slot(0), num(0)));
    }
}

/// Floats as bytes hold them, those of the file that the test suite of
/// Kaitai Struct reads its floats from: 0.5 in four bytes and 0.25 in
/// eight, low byte first, the same two high byte first, then 1.2345 in four
/// bytes, low byte first.
#[test]
fn the_reference_engine_works_out_floats_read_from_bytes() {
    let bytes = [
        &[0, 0, 0, 0x3f][..],
        &[0, 0, 0, 0, 0, 0, 0xd0, 0x3f],
        &[0x3f, 0, 0, 0],
        &[0x3f, 0xd0, 0, 0, 0, 0, 0, 0],
        &[0x19, 0x04, 0x9e, 0x3f],
    ]
    .concat();
    let reads = [
        Prim::F32Le,
        Prim::F64Le,
        Prim::F32Be,
        Prim::F64Be,
        Prim::F32Le,
    ];
    let reads: Vec<Op> = (0..)
        .zip(reads)
        .map(|(into, prim)| keep(prim, into))
        .collect();
    let single = |index: usize| slot(index).from_single();
    // What the suite of Kaitai Struct expects of these numbers. Four bytes
    // hold the float nearest to 1.2345.
    for value in [
        single(0).f_is(single(2)),
        slot(1).f_is(slot(3)),
        single(0).f_add(num(1).from_int()).f_is(float(1.5)),
        slot(1).f_add(float(0.05)).f_is(float(0.3)),
        single(4).is(float(1.234_500_050_544_738_8)),
        single(4).f_mul(float(1000.0)).to_int().is(1234),
        single(4).f_rem(float(1.0)).f_below(float(0.2346)),
    ] {
        let plan = one(5, seq([reads.clone(), vec![check(value), end()]].concat()));
        assert!(run(&plan, &bytes).unwrap().is_some(), "{plan:?}");
    }
    // A float decides what is read: how many bytes, how many rounds. A
    // tenth added so many times is not a tenth of that: each sum is rounded.
    let sum = times(slot(0).to_int(), set(1, slot(1).f_add(float(0.1))));
    let sum = seq([sum, check(slot(1).is(0x4058_ffff_ffff_ff9d))]);
    for (float, op, input, reads) in [
        (2.9, skip(slot(0).to_int()), &b"ab"[..], true),
        (3.0, skip(slot(0).to_int()), b"ab", false),
        (-1.5, skip(slot(0).to_int()), b"", false),
        (f64::INFINITY, skip(slot(0).to_int()), b"", false),
        (1000.0, sum, b"", true),
    ] {
        let plan = one(2, seq([keep(Prim::F64Be, 0), op, end()]));
        let input = [&f64::to_be_bytes(float)[..], input].concat();
        assert_eq!(run(&plan, &input).unwrap().is_some(), reads, "{float}");
    }
}

/// A key names code in caches that outlive a process: the rules that were
/// written before an operation came have the keys they had.
#[test]
fn rules_keep_the_keys_they_had() {
    use NumOp::*;
    // In the order of their codes.
    let every = [
        Add,
        Sub,
        Mul,
        And,
        Or,
        Xor,
        Shl,
        Shr,
        Eq,
        Ne,
        Lt,
        Le,
        Div,
        Rem,
        FAdd,
        FSub,
        FMul,
        FDiv,
        FEq,
        FNe,
        FLt,
        FLe,
        FromInt,
        FromSingle,
        ToInt,
        ULt,
        ULe,
        UDiv,
        URem,
        UShr,
        UMulHigh,
        FromUnsigned,
        FRem,
    ];
    let of = |op: &NumOp| check(bin(*op, slot(0), num(0)));
    let key = |slots: usize, body: Op| rule(slots, body).unit().key.to_string();
    let keys: HashSet<String> = every.iter().map(|op| key(1, of(op))).collect();
    assert_eq!(keys.len(), NUM_OPS.len());
    for (found, kept) in [
        (
            key(1, seq(every[..14].iter().map(of).collect::<Vec<_>>())),
            "af9bcbb5ab10f6c2d5e0a482fa9a769e11d291838a7ad0b34a27c8006cfbb7ce",
        ),
        (
            key(1, seq(every[..25].iter().map(of).collect::<Vec<_>>())),
            "036b6b2edc5792a61e330b5d066a58ab5ccec4e935897655b4b9a20423d12995",
        ),
        (
            key(1, seq(every[..32].iter().map(of).collect::<Vec<_>>())),
            "e78b9e8c4a39ced923d59b60a37c1975be834cef7c6c215173ab702e200d7283",
        ),
        (
            key(1, of(&FRem)),
            "b5c2dd5eaa4a88e1192ad62b609025f524e09c52ff671504271d81c422599ab3",
        ),
        // A float written out is a number: its bits.
        (
            key(0, check(float(1.5))),
            &key(0, check(num(0x3ff8_0000_0000_0000))),
        ),
    ] {
        assert_eq!(found, kept);
    }
    assert_ne!(key(0, check(float(0.0))), key(0, check(float(-0.0))));
}
