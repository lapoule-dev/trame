//! Numbers without a sign in a plan: the one definition of their
//! arithmetic, held against the expression language, which works in wider
//! numbers; what the check says of them, the key of a unit that holds
//! them, and the reference engine on bytes.

use trame_core::expr::{BinOp, Env, EvalError, Expr, Value, eval};
use trame_core::plan::build::*;
use trame_core::plan::{Error, Num, NumOp, Op, Plan, Rule, run};
use trame_core::prim::Prim;

/// The operations that read both numbers without a sign.
const OF_TWO: [NumOp; 6] = [
    NumOp::ULt,
    NumOp::ULe,
    NumOp::UDiv,
    NumOp::URem,
    NumOp::UShr,
    NumOp::UMulHigh,
];

/// The edges of 64 bits read either way, those of half as many bits, and a
/// few numbers between them.
const EDGES: [u64; 20] = [
    0,
    1,
    2,
    3,
    7,
    10,
    63,
    64,
    65,
    (1 << 32) - 1,
    1 << 32,
    (1 << 53) + 1,
    (1 << 63) - 1,
    1 << 63,
    (1 << 63) + 1,
    (1 << 63) + 1024, // halfway between two floats
    (1 << 63) + 1025,
    u64::MAX / 3,
    u64::MAX - 1,
    u64::MAX,
];

struct Nothing;

impl Env for Nothing {
    fn name(&self, name: &str) -> Result<Value, EvalError> {
        Err(EvalError::UnknownName(name.into()))
    }
}

fn apply(op: NumOp, a: u64, b: u64) -> u64 {
    op.apply(a as i64, b as i64) as u64
}

/// What the expression language makes of two numbers without a sign.
fn said(op: BinOp, a: Expr, b: Expr) -> Result<Value, EvalError> {
    eval(&Expr::Binary(op, Box::new(a), Box::new(b)), &Nothing)
}

#[test]
fn a_plan_works_numbers_without_a_sign_out_as_the_expression_language_does() {
    let int = |value: u64| Expr::Int(value.into());
    let bits = |value: Value| match value {
        Value::Bool(value) => u64::from(value),
        Value::Int(value) => u64::try_from(value).unwrap(),
        other => panic!("{other:?}"),
    };
    for a in EDGES {
        for b in EDGES {
            let pairs = [
                (BinOp::Lt, NumOp::ULt),
                (BinOp::Le, NumOp::ULe),
                (BinOp::Div, NumOp::UDiv),
                (BinOp::Rem, NumOp::URem),
            ];
            for (written, op) in pairs {
                // The language has no answer to a division by zero: a plan
                // gives 0, and asks before that the divisor is not.
                let wanted = match (written, b) {
                    (BinOp::Div | BinOp::Rem, 0) => 0,
                    _ => bits(said(written, int(a), int(b)).unwrap()),
                };
                assert_eq!(apply(op, a, b), wanted, "{a:#x} {op:?} {b:#x}");
            }
            // The two halves of a product are the product.
            let product = u128::from(a) * u128::from(b);
            let halves = [apply(NumOp::UMulHigh, a, b), apply(NumOp::Mul, a, b)];
            assert_eq!(halves, [(product >> 64) as u64, product as u64]);
        }
        for by in 0..64 {
            let wanted = bits(said(BinOp::Shr, int(a), int(by)).unwrap());
            assert_eq!(apply(NumOp::UShr, a, by), wanted, "{a:#x} >> {by}");
            // The low six bits of what it is shifted by, as `Shr`.
            assert_eq!(apply(NumOp::UShr, a, by + 64), wanted);
            assert_eq!(apply(NumOp::UShr, a, by.wrapping_sub(64)), wanted);
        }
        // Beside a float, an integer is the float nearest to it.
        let Ok(Value::Float(wanted)) = said(BinOp::Add, int(a), Expr::Float(0.0)) else {
            panic!("{a:#x} is no float");
        };
        let float = apply(NumOp::FromUnsigned, a, 0);
        assert_eq!(float, wanted.to_bits(), "{a:#x}");
    }
}

/// Written here, and not worked out.
#[test]
fn a_number_without_a_sign_is_what_64_bits_count() {
    let top = u64::MAX;
    assert_eq!(apply(NumOp::ULt, 5, top), 1);
    assert_eq!(apply(NumOp::ULt, top, 5), 0);
    assert_eq!(apply(NumOp::ULt, top, top), 0);
    assert_eq!(apply(NumOp::ULe, top, top), 1);
    assert_eq!(apply(NumOp::ULe, top, top - 1), 0);
    assert_eq!(apply(NumOp::UDiv, top, 2), 9_223_372_036_854_775_807);
    assert_eq!(apply(NumOp::UDiv, top, 10), 1_844_674_407_370_955_161);
    assert_eq!(apply(NumOp::URem, top, 10), 5);
    assert_eq!(apply(NumOp::UDiv, 5, top), 0);
    assert_eq!(apply(NumOp::URem, 5, top), 5);
    assert_eq!(apply(NumOp::UDiv, top, 0), 0);
    assert_eq!(apply(NumOp::URem, top, 0), 0);
    assert_eq!(apply(NumOp::UShr, top, 63), 1);
    assert_eq!(apply(NumOp::UShr, top, 64), top);
    assert_eq!(apply(NumOp::UMulHigh, top, top), top - 1);
    assert_eq!(apply(NumOp::UMulHigh, 1 << 32, 1 << 32), 1);
    assert_eq!(apply(NumOp::UMulHigh, 1 << 32, (1 << 32) - 1), 0);
    // 2^64, 2^63, and one of the two floats around 2^63 + 1024, the one
    // whose last bit is 0: the bits are those of the `struct` module of
    // Python 3.
    for (number, float) in [
        (top, 0x43f0_0000_0000_0000),
        (1 << 63, 0x43e0_0000_0000_0000),
        ((1 << 63) + 1024, 0x43e0_0000_0000_0000),
        ((1 << 63) + 1025, 0x43e0_0000_0000_0001),
        ((1 << 53) + 1, 0x4340_0000_0000_0000),
        (0, 0),
    ] {
        assert_eq!(apply(NumOp::FromUnsigned, number, 0), float, "{number:#x}");
        // The second number is not looked at.
        assert_eq!(apply(NumOp::FromUnsigned, number, 7), float);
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

#[test]
fn what_takes_one_number_is_refused_a_second_by_the_check() {
    let of = |second: Num| one(1, check(bin(NumOp::FromUnsigned, slot(0), second)));
    assert!(NumOp::FromUnsigned.takes_one());
    assert_eq!(of(num(0)).check(), Ok(()));
    for second in [num(1), slot(0), Num::Pos] {
        let error = of(second.clone()).check().unwrap_err();
        let wanted = "rule 0: FromUnsigned of two numbers, it takes one";
        assert_eq!(error.to_string(), wanted);
        assert!(matches!(run(&of(second), b""), Err(Error::Plan(_))));
    }
    for op in OF_TWO {
        assert!(!op.takes_one(), "{op:?}");
        assert_eq!(one(1, check(bin(op, slot(0), Num::Pos))).check(), Ok(()));
    }
    // The builders write these operations.
    let built = [
        slot(0).u_below(slot(1)),
        slot(0).u_at_most(slot(1)),
        slot(0).u_div(slot(1)),
        slot(0).u_rem(slot(1)),
        slot(0).u_shr(slot(1)),
        slot(0).u_mul_high(slot(1)),
    ];
    for (value, op) in built.into_iter().zip(OF_TWO) {
        assert_eq!(value, bin(op, slot(0), slot(1)));
    }
    let made = slot(0).from_unsigned();
    assert_eq!(made, bin(NumOp::FromUnsigned, slot(0), num(0)));
}

#[test]
fn the_reference_engine_reads_the_numbers_of_bytes_without_a_sign() {
    let holds = |value: Num, bytes: &[u8]| {
        let plan = one(
            2,
            seq([keep(Prim::U64Be, 0), keep(Prim::U64Be, 1), check(value)]),
        );
        run(&plan, bytes).unwrap().is_some()
    };
    let bytes = [[0xff; 8], [0, 0, 0, 0, 0, 0, 0, 10]].concat();
    let (great, ten) = (|| slot(0), || slot(1));
    assert!(holds(ten().u_below(great()), &bytes));
    assert!(!holds(great().u_below(ten()), &bytes));
    assert!(holds(great().u_at_most(great()), &bytes));
    assert!(holds(
        great().u_div(ten()).is(1_844_674_407_370_955_161),
        &bytes
    ));
    assert!(holds(great().u_rem(ten()).is(5), &bytes));
    assert!(holds(great().u_shr(60).is(15), &bytes));
    assert!(holds(great().u_mul_high(ten()).is(9), &bytes));
    let float = float(18_446_744_073_709_551_616.0);
    assert!(holds(great().from_unsigned().is(float), &bytes));
    // With a sign, the same bytes are -1.
    assert!(holds(great().below(ten()), &bytes));
}

/// A rule for each operation of numbers, in the order of their codes.
fn every_operation() -> Vec<Rule> {
    use NumOp::*;
    let before = [
        Add, Sub, Mul, And, Or, Xor, Shl, Shr, Eq, Ne, Lt, Le, Div, Rem, FAdd, FSub, FMul, FDiv,
        FEq, FNe, FLt, FLe, FromInt, FromSingle, ToInt,
    ];
    let all = before.into_iter().chain(OF_TWO).chain([FromUnsigned]);
    all.map(|op| rule(1, check(bin(op, slot(0), num(0)))))
        .collect()
}

/// A key names code in caches that outlive a process: the rules that were
/// written before have the keys they had.
#[test]
fn rules_without_these_operations_keep_their_keys() {
    let rules = every_operation();
    assert_eq!(rules.len(), 32);
    for (i, one) in rules.iter().enumerate() {
        for other in &rules[i + 1..] {
            assert_ne!(one.unit().key, other.unit().key);
        }
    }
    let checks = |rules: &[Rule]| {
        let bodies = rules.iter().map(|rule| rule.body.clone());
        let all = rule(1, seq(bodies.collect::<Vec<_>>()));
        all.unit().key.to_string()
    };
    // The two keys that the tests of floats hold, from before.
    assert_eq!(
        checks(&rules[..14]),
        "af9bcbb5ab10f6c2d5e0a482fa9a769e11d291838a7ad0b34a27c8006cfbb7ce"
    );
    assert_eq!(
        checks(&rules[..25]),
        "036b6b2edc5792a61e330b5d066a58ab5ccec4e935897655b4b9a20423d12995"
    );
    assert_eq!(
        checks(&rules),
        "e78b9e8c4a39ced923d59b60a37c1975be834cef7c6c215173ab702e200d7283"
    );
}
