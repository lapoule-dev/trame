//! The remainder of floats in a plan: its one definition, held against
//! results worked out apart from this crate, against the remainder of
//! integers and against the expression language; the key of a unit that
//! holds it; and the reference engine on bytes.

use trame_core::expr::{BinOp, Env, EvalError, Expr, Value, eval};
use trame_core::plan::build::*;
use trame_core::plan::{NAN, NumOp, Op, Plan, Rule, float_remainder, run};
use trame_core::prim::Prim;

const INF: f64 = f64::INFINITY;
/// The least float above zero.
const LEAST: f64 = f64::from_bits(1);

fn apply(a: f64, b: f64) -> u64 {
    let bits = |float: f64| float.to_bits() as i64;
    NumOp::FRem.apply(bits(a), bits(b)) as u64
}

/// What Python 3 gives for `a % b`, written by its `struct` module: it
/// rounds the quotient down, for floats as for integers.
#[test]
fn the_remainder_of_floats_is_what_is_left_once_the_quotient_is_rounded_down() {
    let cases: [(f64, f64, u64); 34] = [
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
        (-LEAST, 1.0, 0x3ff0_0000_0000_0000),
        (LEAST, -1.0, 0xbff0_0000_0000_0000),
        (-0.1, 1e300, 0x7e37_e43c_8800_759c),
        // Far apart, what is left is still exact.
        (1e300, 3.0, 0),
        (-1e300, 3.0, 0),
        (1e300, 0.1, 0x3f1d_66e8_1bc3_7800), // 0.00011215964963492975
        (f64::MAX, LEAST, 0),
        (f64::MIN_POSITIVE, -3.0 * LEAST, 0x8000_0000_0000_0002),
        // By an infinity.
        (1.0, INF, 0x3ff0_0000_0000_0000),
        (1.0, -INF, 0xfff0_0000_0000_0000),
        (-1.0, INF, 0x7ff0_0000_0000_0000),
        (-1.0, -INF, 0xbff0_0000_0000_0000),
        (0.0, -INF, 1 << 63),
        (-0.0, INF, 0),
        (9_007_199_254_740_992.0, 2.0, 0),
        (9.223_372_036_854_776e18, 1e10, 0x41f9_8939_4000_0000), // 6854775808
    ];
    for (a, b, bits) in cases {
        assert_eq!(apply(a, b), bits, "{a} % {b}: {:#018x}", apply(a, b));
        assert_eq!(float_remainder(a, b).to_bits(), bits, "{a} % {b}");
    }
}

#[test]
fn a_remainder_that_is_not_a_number_has_the_one_writing_of_it() {
    let odd = f64::from_bits(0xfff4_0000_dead_beef);
    for (a, b) in [
        (1.5, 0.0),
        (1.5, -0.0),
        (0.0, 0.0),
        (INF, 2.0),
        (-INF, 2.0),
        (INF, INF),
        (INF, 0.0),
        (odd, 2.0),
        (2.0, odd),
        (odd, odd),
        (odd, -INF),
    ] {
        assert_eq!(apply(a, b), NAN as u64, "{a} % {b}");
    }
}

/// Sixteenths are exact in a float: what is left of so many of them is what
/// is left of the integers.
#[test]
fn the_remainder_of_floats_rounds_as_that_of_integers() {
    for a in -100..=100_i64 {
        for b in (-40..=40_i64).filter(|b| *b != 0) {
            let sixteenths = |value: i64| value as f64 / 16.0;
            let left = f64::from_bits(apply(sixteenths(a), sixteenths(b)));
            assert_eq!(left * 16.0, NumOp::Rem.apply(a, b) as f64, "{a} % {b}");
        }
    }
}

struct Nothing;

impl Env for Nothing {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        Err(EvalError::UnknownName(name.into()))
    }
}

#[test]
fn the_expression_language_leaves_the_same_of_a_float() {
    let left = |a: Expr, b: Expr| {
        let rem = Expr::Binary(BinOp::Rem, Box::new(a), Box::new(b));
        match eval(&rem, &Nothing) {
            Ok(Value::Float(left)) if left.is_nan() => NAN as u64,
            Ok(Value::Float(left)) => left.to_bits(),
            other => panic!("{other:?}"),
        }
    };
    let above = [0.0, 1.0, 0.1, 2.5, 7.0, 1e300, LEAST, INF];
    let floats = above.into_iter().chain(above.map(|float| -float));
    let floats: Vec<f64> = floats.chain([f64::NAN]).collect();
    for a in &floats {
        for b in &floats {
            let said = left(Expr::Float(*a), Expr::Float(*b));
            assert_eq!(said, apply(*a, *b), "{a} % {b}");
        }
        // An integer beside a float is the float nearest to it, 0 too.
        for integer in [-7_i32, 0, 3] {
            let float = f64::from(integer);
            let int = || Expr::Int(integer.into());
            assert_eq!(left(int(), Expr::Float(*a)), apply(float, *a));
            assert_eq!(left(Expr::Float(*a), int()), apply(*a, float));
        }
    }
    // Two integers have the remainder of integers, and none by zero.
    let rem = |a, b| Expr::Binary(BinOp::Rem, Box::new(Expr::Int(a)), Box::new(Expr::Int(b)));
    assert_eq!(eval(&rem(-7, 3), &Nothing), Ok(Value::Int(2)));
    assert_eq!(eval(&rem(7, 0), &Nothing), Err(EvalError::DivisionByZero));
}

fn rule(op: NumOp) -> Rule {
    let value = trame_core::plan::Num::Bin(op, Box::new(slot(0)), Box::new(num(0)));
    Rule {
        name: String::new(),
        params: 0,
        slots: 1,
        body: check(value),
        gives: Vec::new(),
    }
}

/// A key names code in caches that outlive a process: this one is written
/// down, and is that of no operation there was before.
#[test]
fn the_remainder_of_floats_has_a_key_of_its_own() {
    use NumOp::*;
    let before = [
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
    ];
    let key = rule(FRem).unit().key;
    for op in before {
        assert_ne!(rule(op).unit().key, key, "{op:?}");
    }
    assert_eq!(
        key.to_string(),
        "b5c2dd5eaa4a88e1192ad62b609025f524e09c52ff671504271d81c422599ab3"
    );
    assert!(!FRem.takes_one());
}

fn one(slots: usize, body: Op) -> Plan {
    let rule = Rule {
        slots,
        body,
        ..rule(NumOp::FRem)
    };
    Plan {
        rules: vec![rule],
        fields: Vec::new(),
    }
}

#[test]
fn the_reference_engine_reads_what_is_left_of_a_float() {
    let left = |by: f64, wanted: f64| {
        seq([
            keep(Prim::F64Le, 0),
            check(slot(0).f_rem(float(by)).f_is(float(wanted))),
            end(),
        ])
    };
    let holds = |plan: &Plan, value: f64| {
        let found = run(plan, &value.to_le_bytes()).unwrap();
        found.is_some()
    };
    let plan = one(1, left(1.0, 0.25));
    assert!(holds(&plan, 13.25));
    assert!(holds(&plan, -13.75));
    assert!(!holds(&plan, -13.25));
    assert!(!holds(&plan, 13.0));
    let plan = one(1, left(-1.0, -0.25));
    assert!(holds(&plan, 13.75));
    assert!(holds(&plan, -13.25));
    // No answer is no error, and is equal to nothing.
    assert!(!holds(&one(1, left(0.0, 0.0)), 1.0));
}
