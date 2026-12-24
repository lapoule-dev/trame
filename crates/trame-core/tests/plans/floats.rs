//! Floats in a plan: the one definition of their arithmetic, what the check
//! says of them, the key of a unit that holds them, and the reference
//! engine on bytes.
//!
//! The results expected are written as bits, worked out apart from this
//! crate, with the `struct` module of Python 3: a float that the machine
//! adds is compared with the float that IEEE 754 says, not with itself.

use trame_core::expr::{BinOp, Env, EvalError, Expr, Value, eval};
use trame_core::plan::build::*;
use trame_core::plan::{
    Error, MAX_DEPTH, MAX_NESTING, NAN, Num, NumOp, Op, Plan, Rule, SHALLOW, run, run_bounded,
};
use trame_core::prim::Prim;

const FLOATS: [NumOp; 4] = [NumOp::FAdd, NumOp::FSub, NumOp::FMul, NumOp::FDiv];
const COMPARISONS: [NumOp; 4] = [NumOp::FEq, NumOp::FNe, NumOp::FLt, NumOp::FLe];
const OF_ONE: [NumOp; 3] = [NumOp::FromInt, NumOp::FromSingle, NumOp::ToInt];

const INF: u64 = 0x7ff0_0000_0000_0000;
const MINUS: u64 = 1 << 63;
/// `2^53`, past which not every integer is a float.
const EXACT: u64 = 0x4340_0000_0000_0000;
/// `2^63`, the first float that no integer of 64 bits holds.
const BEYOND: u64 = 0x43e0_0000_0000_0000;

/// Floats of every kind, by their bits: zeros of both signs, numbers that
/// are not normal, the least and the greatest, the infinities, the
/// largest integers a float holds exactly and the first that 64 bits do
/// not hold.
const EDGES: [u64; 30] = [
    0,
    MINUS,
    0x3ff0_0000_0000_0000, // 1
    0xbff0_0000_0000_0000, // -1
    0x3fe0_0000_0000_0000, // 0.5
    0x3fd0_0000_0000_0000, // 0.25
    0x3ff8_0000_0000_0000, // 1.5
    0xc005_9999_9999_999a, // -2.7
    0x3fb9_9999_9999_999a, // 0.1
    0x3fc9_9999_9999_999a, // 0.2
    0x4008_0000_0000_0000, // 3
    0x0000_0000_0000_0001, // the least above zero, not normal
    0x8000_0000_0000_0001, // and below
    0x0000_0000_0000_0003, // three times that
    0x000f_ffff_ffff_ffff, // the greatest that is not normal
    0x0010_0000_0000_0000, // the least that is
    0x7fef_ffff_ffff_ffff, // the greatest
    0xffef_ffff_ffff_ffff, // and the lowest
    INF,
    INF | MINUS,
    EXACT,
    EXACT | MINUS,
    EXACT - 1, // 2^53 - 1
    EXACT + 1, // 2^53 + 2
    BEYOND,
    BEYOND | MINUS,        // -2^63, which 64 bits hold
    BEYOND - 1,            // 2^63 - 1024, the greatest they hold
    (BEYOND | MINUS) + 1,  // -2^63 - 2048, the first they do not
    0x7e37_e43c_8800_759c, // 1e300
    0x402b_cccc_cccc_cccd, // 13.9
];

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

fn apply(op: NumOp, a: u64, b: u64) -> u64 {
    op.apply(a as i64, b as i64) as u64
}

fn is_nan(bits: u64) -> bool {
    bits & (u64::MAX >> 1) > INF
}

#[test]
fn the_four_operations_give_the_nearest_float() {
    use NumOp::{FAdd, FDiv, FMul, FSub};
    let (one, two, three) = (EDGES[2], 0x4000_0000_0000_0000, EDGES[10]);
    let (least, most) = (EDGES[11], EDGES[16]);
    let cases: [(NumOp, u64, u64, u64); 27] = [
        // 0.1 + 0.2 is not 0.3, and 0.25 + 0.05 is.
        (FAdd, EDGES[8], EDGES[9], 0x3fd3_3333_3333_3334),
        (FAdd, EDGES[5], 0x3fa9_9999_9999_999a, 0x3fd3_3333_3333_3333),
        (FDiv, one, three, 0x3fd5_5555_5555_5555),
        (FDiv, 0x401c_0000_0000_0000, two, 0x400c_0000_0000_0000),
        (FSub, one, EDGES[6], 0xbfe0_0000_0000_0000),
        (FMul, EDGES[7], two, 0xc015_9999_9999_999a),
        // Between two floats as near, the one whose last bit is 0.
        (FAdd, EXACT, one, EXACT),
        (FAdd, EXACT, three, EXACT + 2),
        (FAdd, EXACT + 1, one, EXACT + 2),
        (FDiv, least, two, 0),
        (FDiv, EDGES[13], two, 2),
        (FMul, least, EDGES[4], 0),
        // Numbers that are not normal are exact where they can be.
        (FDiv, EDGES[15], two, 0x0008_0000_0000_0000),
        (FAdd, EDGES[14], least, EDGES[15]),
        (FSub, EDGES[15], least, EDGES[14]),
        // Past the greatest float is an infinity.
        (FAdd, most, most, INF),
        (FMul, most, two, INF),
        (FMul, EDGES[17], two, INF | MINUS),
        (FSub, EDGES[17], most, INF | MINUS),
        // By zero: an infinity of the sign of both.
        (FDiv, one, 0, INF),
        (FDiv, one, MINUS, INF | MINUS),
        (FDiv, EDGES[3], 0, INF | MINUS),
        // The zeros keep their signs as IEEE 754 says.
        (FAdd, MINUS, 0, 0),
        (FAdd, MINUS, MINUS, MINUS),
        (FSub, 0, 0, 0),
        (FMul, EDGES[3], 0, MINUS),
        (FMul, MINUS, MINUS, 0),
    ];
    for (op, a, b, wanted) in cases {
        assert_eq!(apply(op, a, b), wanted, "{op:?} {a:#x} {b:#x}");
    }
    // Adding and multiplying do not depend on the order.
    for a in EDGES {
        for b in EDGES {
            assert_eq!(apply(FAdd, a, b), apply(FAdd, b, a), "{a:#x} {b:#x}");
            assert_eq!(apply(FMul, a, b), apply(FMul, b, a), "{a:#x} {b:#x}");
        }
    }
}

#[test]
fn what_is_not_a_number_has_one_writing() {
    assert_eq!(NAN as u64, 0x7ff8_0000_0000_0000);
    use NumOp::{FAdd, FDiv, FMul, FSub};
    let made: [(NumOp, u64, u64); 9] = [
        (FDiv, 0, 0),
        (FDiv, MINUS, 0),
        (FDiv, INF, INF),
        (FDiv, INF | MINUS, INF),
        (FSub, INF, INF),
        (FAdd, INF, INF | MINUS),
        (FAdd, INF | MINUS, INF),
        (FMul, 0, INF),
        (FMul, INF | MINUS, MINUS),
    ];
    for (op, a, b) in made {
        assert_eq!(apply(op, a, b), NAN as u64, "{op:?} {a:#x} {b:#x}");
    }
    // Whatever writing comes in, on either side, and with whatever else.
    for nan in NANS {
        assert!(is_nan(nan));
        for op in FLOATS {
            for other in EDGES.into_iter().chain(NANS) {
                assert_eq!(
                    apply(op, nan, other),
                    NAN as u64,
                    "{op:?} {nan:#x} {other:#x}"
                );
                assert_eq!(
                    apply(op, other, nan),
                    NAN as u64,
                    "{op:?} {other:#x} {nan:#x}"
                );
            }
        }
    }
    // And nothing else is written so: a result is that writing only when
    // it is not a number.
    for op in FLOATS {
        for a in EDGES {
            for b in EDGES {
                let result = apply(op, a, b);
                assert_eq!(is_nan(result), result == NAN as u64, "{op:?} {a:#x} {b:#x}");
            }
        }
    }
}

#[test]
fn floats_compare_as_floats_and_not_as_their_bits() {
    use NumOp::{FEq, FLe, FLt, FNe};
    // The edges in the order of the numbers they are, the two zeros
    // together.
    let mut sorted = EDGES.to_vec();
    sorted.sort_by(|a, b| f64::from_bits(*a).total_cmp(&f64::from_bits(*b)));
    let rank = |bits: u64| {
        let at = sorted.iter().position(|one| *one == bits).unwrap();
        // -0 and 0 are one number.
        if bits == 0 { at - 1 } else { at }
    };
    assert_eq!(rank(MINUS), rank(0));
    assert_eq!((sorted[0], sorted[29]), (INF | MINUS, INF));
    for a in EDGES {
        for b in EDGES {
            let (x, y) = (rank(a), rank(b));
            let found = [FEq, FNe, FLt, FLe].map(|op| apply(op, a, b));
            let wanted = [x == y, x != y, x < y, x <= y].map(u64::from);
            assert_eq!(found, wanted, "{a:#x} {b:#x}");
        }
    }
    // As integers, what is below zero is in the other order, and the two
    // zeros differ.
    assert_eq!(apply(FLt, EDGES[3], EDGES[7]), 0);
    assert_eq!(apply(NumOp::Lt, EDGES[3], EDGES[7]), 1);
    assert_eq!((apply(FEq, 0, MINUS), apply(NumOp::Eq, 0, MINUS)), (1, 0));
    // What is not a number is equal to nothing, itself included, and
    // neither below nor above anything.
    for nan in NANS {
        for other in EDGES.into_iter().chain(NANS) {
            for (a, b) in [(nan, other), (other, nan)] {
                let found = [FEq, FNe, FLt, FLe].map(|op| apply(op, a, b));
                assert_eq!(found, [0, 1, 0, 0], "{a:#x} {b:#x}");
            }
        }
    }
}

#[test]
fn an_integer_becomes_the_nearest_float() {
    let cases: [(i64, u64); 16] = [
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
    for (integer, wanted) in cases {
        assert_eq!(NumOp::FromInt.apply(integer, 0) as u64, wanted, "{integer}");
    }
}

#[test]
fn a_float_of_four_bytes_becomes_the_same_float_of_eight() {
    let cases: [(u32, u64); 11] = [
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
    ];
    let widen = |single: u32| NumOp::FromSingle.apply(i64::from(single), 0) as u64;
    for (single, wanted) in cases {
        assert_eq!(widen(single), wanted, "{single:#x}");
    }
    // What is not a number, however four bytes write it.
    for single in [0x7fc0_0000, 0xffc0_0000, 0x7fa0_0001, 0x7f80_0001, u32::MAX] {
        assert_eq!(widen(single), NAN as u64, "{single:#x}");
    }
    // The bits above the low 32 are not looked at: a primitive of four
    // bytes leaves them at zero, and another number may not.
    let above = 0xdead_beef_3f00_0000_u64 as i64;
    assert_eq!(
        NumOp::FromSingle.apply(above, 0) as u64,
        0x3fe0_0000_0000_0000
    );
    // Across all the floats of four bytes, one in 9973: the same number,
    // which four bytes hold again as they held it.
    for single in (0..=u32::MAX).step_by(9973) {
        let wide = f64::from_bits(widen(single));
        if f32::from_bits(single).is_nan() {
            assert_eq!(wide.to_bits(), NAN as u64, "{single:#x}");
        } else {
            assert_eq!((wide as f32).to_bits(), single, "{single:#x}");
            assert_eq!(wide.to_bits(), f64::from(f32::from_bits(single)).to_bits());
        }
    }
}

#[test]
fn a_float_becomes_an_integer_cut_toward_zero_within_64_bits() {
    let cases: [(u64, i64); 19] = [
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
    ];
    for (float, wanted) in cases {
        assert_eq!(NumOp::ToInt.apply(float as i64, 0), wanted, "{float:#x}");
    }
    for nan in NANS {
        assert_eq!(NumOp::ToInt.apply(nan as i64, 0), 0, "{nan:#x}");
    }
}

#[test]
fn what_takes_one_number_does_not_look_at_a_second() {
    for op in OF_ONE {
        assert!(op.takes_one());
        for a in EDGES.into_iter().chain(NANS) {
            for b in [1, u64::MAX, INF, NAN as u64] {
                assert_eq!(apply(op, a, b), apply(op, a, 0), "{op:?} {a:#x} {b:#x}");
            }
        }
    }
    for op in FLOATS.into_iter().chain(COMPARISONS) {
        assert!(!op.takes_one(), "{op:?}");
    }
    assert!(!NumOp::Add.takes_one() && !NumOp::Rem.takes_one());
}

struct Nothing;

impl Env for Nothing {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        Err(EvalError::UnknownName(name.into()))
    }
}

#[test]
fn a_plan_works_floats_out_as_the_expression_language_does() {
    let float = |bits: u64| Box::new(Expr::Float(f64::from_bits(bits)));
    let both = |op, a: Box<Expr>, b: Box<Expr>| eval(&Expr::Binary(op, a, b), &Nothing);
    let pairs = [
        (BinOp::Add, NumOp::FAdd),
        (BinOp::Sub, NumOp::FSub),
        (BinOp::Mul, NumOp::FMul),
        (BinOp::Div, NumOp::FDiv),
    ];
    let said = |value: Result<Value, EvalError>| match value {
        Ok(Value::Float(value)) if value.is_nan() => NAN as u64,
        Ok(Value::Float(value)) => value.to_bits(),
        Ok(Value::Bool(value)) => u64::from(value),
        other => panic!("{other:?}"),
    };
    let integers = [0, 1, -1, 7, (1 << 53) + 1, i64::MAX, i64::MIN];
    for b in EDGES {
        for a in EDGES {
            for (written, op) in pairs {
                let wanted = said(both(written, float(a), float(b)));
                assert_eq!(apply(op, a, b), wanted, "{a:#x} {op:?} {b:#x}");
            }
            let compared = [
                (BinOp::Eq, NumOp::FEq),
                (BinOp::Ne, NumOp::FNe),
                (BinOp::Lt, NumOp::FLt),
                (BinOp::Le, NumOp::FLe),
            ];
            for (written, op) in compared {
                let wanted = said(both(written, float(a), float(b)));
                assert_eq!(apply(op, a, b), wanted, "{a:#x} {op:?} {b:#x}");
            }
        }
        // An integer beside a float is the float nearest to it.
        for integer in integers {
            let as_float = NumOp::FromInt.apply(integer, 0) as u64;
            for (written, op) in pairs {
                let int = Box::new(Expr::Int(integer.into()));
                let wanted = said(both(written, int, float(b)));
                assert_eq!(apply(op, as_float, b), wanted, "{integer} {op:?} {b:#x}");
            }
        }
        // `to_i`, where the language has an integer for it and 64 bits
        // hold it.
        let cut = eval(&Expr::Member(float(b), "to_i".into()), &Nothing);
        if let Ok(Value::Int(wanted)) = cut
            && let Ok(wanted) = i64::try_from(wanted)
        {
            assert_eq!(NumOp::ToInt.apply(b as i64, 0), wanted, "{b:#x}");
        }
    }
}

fn rule(slots: usize, body: Op) -> Rule {
    Rule {
        name: String::new(),
        params: 0,
        slots,
        body,
        gives: Vec::new(),
    }
}

fn one(slots: usize, body: Op) -> Plan {
    Plan {
        rules: vec![rule(slots, body)],
        fields: Vec::new(),
    }
}

fn bin(op: NumOp, a: Num, b: Num) -> Num {
    Num::Bin(op, Box::new(a), Box::new(b))
}

/// Where the first rule stops, or nothing when the input does not match.
fn stop(plan: &Plan, input: &[u8]) -> Option<usize> {
    run(plan, input).unwrap().map(|parsed| parsed.end)
}

#[test]
fn what_takes_one_number_is_refused_a_second_by_the_check() {
    for op in OF_ONE {
        let written = |second: Num| one(1, check(bin(op, slot(0), second)));
        assert_eq!(written(num(0)).check(), Ok(()), "{op:?}");
        for second in [num(1), slot(0), Num::Pos, float(0.0).f_add(float(0.0))] {
            let error = written(second).check().unwrap_err();
            let wanted = format!("rule 0: {op:?} of two numbers, it takes one");
            assert_eq!(error.to_string(), wanted);
            // And by a run, before anything is read.
            let ran = run(&one(1, check(bin(op, slot(0), num(1)))), b"");
            assert!(matches!(ran, Err(Error::Plan(_))), "{op:?}");
        }
        // Wherever the number stands: under another, and in what a rule
        // gives back.
        let under = one(1, check(bin(op, slot(0), num(2)).f_add(float(1.0))));
        assert!(under.check().is_err(), "{op:?}");
        let mut giving = one(1, seq([]));
        giving.rules[0].gives = vec![bin(op, slot(0), num(2))];
        assert!(giving.check().is_err(), "{op:?}");
    }
    // The builders write what the check asks for.
    let built = [slot(0).from_int(), slot(0).from_single(), slot(0).to_int()];
    for (value, op) in built.into_iter().zip(OF_ONE) {
        assert_eq!(value, bin(op, slot(0), num(0)));
    }
    // An operation of two floats takes any two numbers.
    for op in FLOATS.into_iter().chain(COMPARISONS) {
        assert_eq!(one(1, check(bin(op, slot(0), Num::Pos))).check(), Ok(()));
    }
}

/// Floats as bytes hold them: 0.5 in four bytes and 0.25 in eight, low
/// byte first, the same two high byte first, then 1.2345 in four bytes,
/// low byte first. They are the numbers of the file that the test suite of
/// Kaitai Struct reads its floats from.
fn packed() -> Vec<u8> {
    [
        &0.5_f32.to_le_bytes()[..],
        &0.25_f64.to_le_bytes(),
        &0.5_f32.to_be_bytes(),
        &0.25_f64.to_be_bytes(),
        &1.2345_f32.to_le_bytes(),
    ]
    .concat()
}

/// The file of the suite itself, where it is there.
fn of_the_suite() -> Option<Vec<u8>> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../kaitai/tests/src/floating_points.bin"
    );
    let read = std::fs::read(path).ok();
    if read.is_none() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
    }
    read
}

/// Reads the five floats of [`packed`] into the first five slots.
fn reads() -> Vec<Op> {
    vec![
        keep(Prim::F32Le, 0),
        keep(Prim::F64Le, 1),
        keep(Prim::F32Be, 2),
        keep(Prim::F64Be, 3),
        keep(Prim::F32Le, 4),
    ]
}

#[test]
fn the_reference_engine_works_out_floats_read_from_bytes() {
    // The bytes are those of the suite, where its file is there: the
    // low bytes of a float first, 00 00 00 3f for a half in four bytes.
    let bytes = packed();
    assert_eq!(bytes[..4], [0x00, 0x00, 0x00, 0x3f]);
    assert_eq!(bytes[12..16], [0x3f, 0x00, 0x00, 0x00]);
    assert_eq!(bytes[24..], [0x19, 0x04, 0x9e, 0x3f]);
    if let Some(real) = of_the_suite() {
        assert_eq!(real, bytes);
    }
    let holds = |value: Num| {
        let plan = one(5, seq([reads(), vec![check(value), end()]].concat()));
        stop(&plan, &bytes) == Some(28)
    };
    let single = |index: usize| slot(index).from_single();
    // A float of four bytes is kept as its 32 bits, and one of eight is
    // the number itself.
    assert!(holds(slot(0).is(0x3f00_0000)));
    assert!(holds(slot(1).is(float(0.25))));
    assert!(holds(single(0).is(float(0.5))));
    assert!(holds(single(0).f_is(single(2))));
    assert!(holds(slot(1).f_is(slot(3))));
    // What the suite of Kaitai Struct expects of these numbers.
    assert!(holds(single(0).f_add(num(1).from_int()).f_is(float(1.5))));
    assert!(holds(single(0).f_add(float(0.5)).f_is(float(1.0))));
    assert!(holds(slot(1).f_add(float(0.05)).f_is(float(0.3))));
    assert!(holds(single(0).to_int().is(0) & slot(1).to_int().is(0)));
    // Four bytes do not hold 1.2345: they hold the float nearest to it.
    assert!(holds(single(4).f_is_not(float(1.2345))));
    assert!(holds(single(4).is(float(1.234_500_050_544_738_8))));
    assert!(holds(single(4).f_above(float(1.2345))));
    assert!(holds(single(4).f_at_least(float(1.2345))));
    assert!(holds(float(1.2345).f_below(single(4))));
    assert!(holds(float(1.2345).f_at_most(single(4))));
    assert!(holds(single(4).f_sub(float(1.2345)).f_below(float(1e-7))));
    assert!(holds(single(4).f_mul(float(1000.0)).to_int().is(1234)));
    assert!(holds(single(4).f_div(slot(1)).to_int().is(4)));
    // At the float itself: at least and at most, neither above nor below.
    let quarter = || float(0.25);
    assert!(holds(
        slot(1).f_at_least(quarter()) & slot(1).f_at_most(quarter())
    ));
    assert!(!holds(slot(1).f_above(quarter())));
    assert!(!holds(slot(1).f_below(quarter())));
    // The zeros of both signs are one float, and two integers.
    let zeros = || (float(0.0), float(-0.0));
    assert!(holds(
        zeros().0.f_is(zeros().1) & zeros().0.is_not(zeros().1)
    ));
    assert!(!holds(zeros().0.f_is_not(zeros().1)));
    // Each of these fails when the float is another.
    assert!(!holds(single(0).f_is(slot(1))));
    assert!(!holds(slot(1).f_add(float(0.05)).f_is_not(float(0.3))));
    assert!(!holds(single(4).f_below(float(1.2345))));
    // A float decides what is read: how many bytes, which case, how many
    // rounds.
    let reads = |op: Op, input: &[u8]| {
        let plan = one(1, seq([keep(Prim::F64Be, 0), op, end()]));
        stop(&plan, input).is_some()
    };
    let with = |float: f64, rest: &[u8]| [&float.to_be_bytes()[..], rest].concat();
    let cut = || slot(0).to_int();
    assert!(reads(skip(cut()), &with(2.9, b"ab")));
    assert!(!reads(skip(cut()), &with(3.0, b"ab")));
    assert!(!reads(skip(cut()), &with(-1.5, b"")));
    assert!(reads(skip(cut()), &with(-0.5, b"")));
    assert!(reads(times(cut(), lit(b"a")), &with(3.99, b"aaa")));
    let chosen = switch(cut(), [case(0, lit(b"zero")), case(-2, lit(b"two"))]);
    assert!(reads(chosen.clone(), &with(0.75, b"zero")));
    assert!(reads(chosen.clone(), &with(-2.7, b"two")));
    assert!(!reads(chosen, &with(1.0, b"zero")));
    // What no integer holds is not a length that can be read.
    for beyond in [f64::INFINITY, f64::NEG_INFINITY, 1e300, f64::NAN] {
        assert_eq!(reads(skip(cut()), &with(beyond, b"")), beyond.is_nan());
    }
}

/// Floats added `depth` deep, to the left or to the right: `depth` ones.
fn sum(depth: usize, left: bool) -> Num {
    (1..depth).fold(float(1.0), |value, _| match left {
        true => value.f_add(float(1.0)),
        false => float(1.0).f_add(value),
    })
}

/// The same sum of integers.
fn whole(depth: usize) -> Num {
    (1..depth).fold(num(1), |value, _| value + 1)
}

/// Runs `work` in the stack of an ordinary thread: 2 MiB.
fn in_a_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = std::thread::Builder::new().stack_size(2 << 20);
    thread.spawn(work).unwrap().join().unwrap()
}

#[test]
fn floats_nest_as_deep_as_any_number_and_no_deeper() {
    assert_eq!(MAX_NESTING, 256);
    for left in [true, false] {
        // The check is one level and the comparison another: the deepest
        // float of the sum stands at the bound.
        let height = MAX_NESTING - 2;
        let deepest = one(0, check(sum(height, left).f_is(float(height as f64))));
        assert_eq!(deepest.check(), Ok(()));
        let wrong = one(0, check(sum(height, left).f_is(float(height as f64 + 1.0))));
        let deeper = one(0, check(sum(height + 1, left).f_is(float(0.0))));
        let error = deeper.check().unwrap_err();
        assert_eq!(error.to_string(), "rule 0: nested more than 256 deep");
        // What takes one number is a level as any operation of two.
        let cut = sum(height - 1, left).to_int().is(height as i64 - 1);
        assert_eq!(one(0, check(cut)).check(), Ok(()));
        let cut = sum(height, left).to_int().is(height as i64);
        assert!(one(0, check(cut)).check().is_err());
        // The deepest runs, and a run refuses one level more as the check
        // does: an error, not a crash.
        let answers =
            in_a_thread(move || (stop(&deepest, b""), stop(&wrong, b""), run(&deeper, b"")));
        assert_eq!((answers.0, answers.1), (Some(0), None));
        assert!(matches!(answers.2, Err(Error::Plan(_))));
    }
}

#[test]
fn floats_that_nest_deep_count_in_the_depth_of_their_rule_as_integers_do() {
    for height in [1, 2, 30, 31, 32, 100, 200, MAX_NESTING - 2] {
        let of_floats = rule(0, check(sum(height, true).f_is(float(0.0))));
        let of_integers = rule(0, check(whole(height).is(0)));
        // The check is one level and the comparison another.
        let wanted = (height + 2).saturating_sub(SHALLOW - 1).max(1);
        assert_eq!(of_floats.depth(), wanted, "{height}");
        assert_eq!(of_floats.depth(), of_integers.depth(), "{height}");
        let right = rule(0, check(sum(height, false).f_is(float(0.0))));
        assert_eq!(right.depth(), wanted, "{height}");
    }
    // A rule that calls itself is too deep once there is no room left for
    // all of its depth: sooner when its floats nest deep, and where it is
    // for integers nested as deep. Each call stands two levels below the
    // one before, the rule and its sequence, and is a step.
    let calls = |value: Num| {
        let plan = one(0, seq([check(value), call(0, [])]));
        let depth = plan.rules[0].depth();
        let (answer, _, steps) = in_a_thread(move || run_bounded(&plan, b"", u64::MAX));
        assert_eq!(answer, Err(Error::TooDeep));
        (steps, depth)
    };
    let shallow = calls(sum(2, true).f_is(float(2.0)));
    assert_eq!(shallow, (MAX_DEPTH as u64 / 2, 2));
    for height in [100, MAX_NESTING - 3] {
        let of_floats = calls(sum(height, true).f_is(float(height as f64)));
        // The check is one level, the comparison another, and the
        // sequence around them a third.
        let depth = height + 3 - (SHALLOW - 1);
        let steps = (MAX_DEPTH - depth) / 2 + 1;
        assert_eq!(of_floats, (steps as u64, depth), "{height}");
        assert_eq!(
            of_floats,
            calls(whole(height).is(height as i64)),
            "{height}"
        );
        assert!(of_floats.0 < shallow.0);
    }
}

#[test]
fn a_run_of_floats_takes_the_steps_of_its_rounds_and_gives_up_past_its_bound() {
    // A tenth added a thousand times is not a hundred: each sum is
    // rounded, and the bits are those of the same sums made elsewhere.
    let body = seq([
        times(num(1000), set(0, slot(0).f_add(float(0.1)))),
        check(slot(0).is(0x4058_ffff_ffff_ff9d)),
        check(slot(0).f_below(float(100.0))),
        check(slot(0).to_int().is(99)),
    ]);
    let plan = one(1, body);
    // One step for the rule and one for each round: an operation of
    // floats is no step of its own.
    let (answer, _, steps) = run_bounded(&plan, b"", u64::MAX);
    assert_eq!(
        (answer.unwrap().map(|parsed| parsed.end), steps),
        (Some(0), 1001)
    );
    let (exact, _, taken) = run_bounded(&plan, b"", steps);
    assert_eq!(
        (exact.unwrap().map(|parsed| parsed.end), taken),
        (Some(0), 1001)
    );
    // One step fewer is an error, at the round that has none left.
    let (short, _, taken) = run_bounded(&plan, b"", steps - 1);
    assert_eq!(short, Err(Error::TooManySteps { most: 1000 }));
    assert_eq!(taken, 1000);
}

/// A rule for each operation of numbers, old and new.
fn every_operation() -> Vec<(NumOp, Rule)> {
    use NumOp::*;
    let old = [
        Add, Sub, Mul, And, Or, Xor, Shl, Shr, Eq, Ne, Lt, Le, Div, Rem,
    ];
    let all = old
        .into_iter()
        .chain(FLOATS)
        .chain(COMPARISONS)
        .chain(OF_ONE);
    all.map(|op| (op, rule(1, check(bin(op, slot(0), num(0))))))
        .collect()
}

#[test]
fn rules_of_floats_have_keys_of_their_own() {
    let rules = every_operation();
    assert_eq!(rules.len(), 25);
    for (i, (first, one)) in rules.iter().enumerate() {
        for (second, other) in &rules[i + 1..] {
            assert_ne!(one.unit().key, other.unit().key, "{first:?} {second:?}");
        }
    }
    // A float written out is a constant: its bits are in the key.
    let written = |value: f64| rule(0, check(float(value))).unit().key;
    assert_ne!(written(0.0), written(-0.0));
    assert_eq!(
        written(1.5),
        rule(0, check(num(0x3ff8_0000_0000_0000))).unit().key
    );
    // Which side a float is on, and what a conversion is of.
    let sides = |a: Num, b: Num| rule(2, check(a.f_sub(b))).unit().key;
    assert_ne!(sides(slot(0), slot(1)), sides(slot(1), slot(0)));
    let cut = |of: Num| rule(2, check(of.to_int())).unit().key;
    assert_ne!(cut(slot(0)), cut(slot(1)));
}

/// A key names code in caches that outlive a process. Rules without floats
/// have the keys they had before a plan had floats, and the writing of
/// floats changes only on purpose.
#[test]
fn the_writing_of_floats_is_frozen_and_changes_no_other() {
    // The key that the tests of units hold for divisions, from before.
    let divided = seq([check(num(1) / 2), check(num(1) % 2)]);
    assert_eq!(
        rule(0, divided).unit().key.to_string(),
        "8ccb4f8708c166b9c54f3b5c8e6c0e7ccb6b6fa8c7ec13bbcae602ed6cca538d"
    );
    // The fourteen operations of integers, one after the other.
    let rules = every_operation();
    let checks = |rules: &[(NumOp, Rule)]| {
        let bodies = rules.iter().map(|(_, rule)| rule.body.clone());
        rule(1, seq(bodies.collect::<Vec<_>>()))
            .unit()
            .key
            .to_string()
    };
    assert_eq!(
        checks(&rules[..14]),
        "af9bcbb5ab10f6c2d5e0a482fa9a769e11d291838a7ad0b34a27c8006cfbb7ce"
    );
    assert_eq!(
        checks(&rules),
        "036b6b2edc5792a61e330b5d066a58ab5ccec4e935897655b4b9a20423d12995"
    );
}
