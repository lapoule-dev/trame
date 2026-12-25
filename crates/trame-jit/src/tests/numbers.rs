//! Numbers in machine code, held against the one definition of their
//! arithmetic, `NumOp::apply`, bit for bit: every operation on every pair of
//! edge values, read from the input or written in the plan, however the code
//! came. What `apply` gives is held to values in the tests of `trame-core`.

use cranelift_codegen::Context as Compiling;
use cranelift_codegen::control::ControlPlane;
use trame_testing::plans::NUM_OPS;

use super::store::Dir;
use super::*;
use crate::{emit, machine};

/// The edges of integers, with a sign and without one, then those of floats
/// by their bits: zeros, numbers that are not normal, the least and the
/// greatest, the infinities, the largest integers that a float holds, and
/// what is not a number written in several ways.
const EDGES: [i64; 64] = [
    0,
    1,
    -1,
    2,
    -2,
    3,
    -3,
    7,
    -7,
    10,
    63,
    64,
    65,
    (1 << 32) - 1,
    1 << 32,
    1_000_000_000_000_000_000,
    (1 << 53) - 1,
    1 << 53,
    (1 << 53) + 1,
    (1 << 53) + 2,
    (1 << 53) + 3,
    -(1 << 53) - 1,
    i64::MIN,
    i64::MIN + 1,
    i64::MIN + 1024, // without a sign, halfway between two floats
    i64::MIN + 1025,
    i64::MAX,
    i64::MAX - 1,
    i64::MAX - 511,
    i64::MAX - 512,
    0x5555_5555_5555_5555,
    0x3ff0_0000_0000_0000, // 1
    0xbff0_0000_0000_0000_u64 as i64,
    0x3fe0_0000_0000_0000,            // 0.5
    0x3ff8_0000_0000_0000,            // 1.5
    0xc005_9999_9999_999a_u64 as i64, // -2.7
    0x3fb9_9999_9999_999a,            // 0.1
    0x3fc9_9999_9999_999a,            // 0.2
    0x402b_cccc_cccc_cccd,            // 13.9
    0x7e37_e43c_8800_759c,            // 1e300
    0x000f_ffff_ffff_ffff,            // the greatest that is not normal
    0x0010_0000_0000_0000,            // the least that is
    0x7fef_ffff_ffff_ffff,            // the greatest
    0xffef_ffff_ffff_ffff_u64 as i64,
    0x7ff0_0000_0000_0000, // the infinities
    0xfff0_0000_0000_0000_u64 as i64,
    0x4340_0000_0000_0000,            // 2^53
    0x43e0_0000_0000_0000,            // 2^63, which 64 bits do not hold
    0x43df_ffff_ffff_ffff,            // the float before it
    0xc3e0_0000_0000_0001_u64 as i64, // the one after its opposite
    0x7ff8_0000_0000_0000,            // no number, as a plan writes it
    0xfff8_0000_0000_0000_u64 as i64, // as an x86 writes it for 0 by 0
    0x7ff0_0000_0000_0001,            // one that signals
    0xfff4_0000_dead_beef_u64 as i64,
    0x3f00_0000, // in four bytes, 0.5
    0x8000_0000, // -0
    0x007f_ffff, // the greatest that is not normal
    0x7f7f_ffff, // the greatest
    0x7f80_0000, // the infinities
    0xff80_0000,
    0x7fc0_0000, // no number, in three ways
    0xffc0_0000,
    0x7f80_0001,
    0xdead_beef_3f00_0000_u64 as i64, // 0.5 under other bits
];

/// Those written in a plan, which the compiler may work out itself.
const WRITTEN: [usize; 12] = [0, 1, 2, 12, 22, 26, 31, 35, 44, 47, 50, 63];

/// Whether an operation of these two is the number of a slot.
fn holds(op: NumOp, a: Num, b: Num, wanted: impl Into<Num>) -> Op {
    let b = if op.takes_one() { num(0) } else { b };
    check(Num::Bin(op, Box::new(a), Box::new(b)).is(wanted))
}

/// What an operation gives, the second number of one that takes one left
/// out.
fn given(op: NumOp, a: i64, b: i64) -> i64 {
    op.apply(a, if op.takes_one() { 0 } else { b })
}

fn read(into: usize) -> Op {
    keep(Prim::S64Le, into)
}

/// Whether the plan matches these words, which both engines say alike.
fn matches(plan: &Plan, program: &Program, words: &[i64]) -> bool {
    let input: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    let usual = most_steps(input.len());
    let what = || format!("{plan:?}\non {words:x?}");
    let (answer, _) = agree_within(plan, program, &input, usual, &what);
    answer.unwrap().is_some()
}

#[test]
fn every_operation_is_the_same_on_every_pair_of_edges_however_its_code_came() {
    // Two numbers, then what each operation gives of them. A rule for each
    // of two halves, so that one of them is called.
    let compared = |op: &NumOp| [read(2), holds(*op, slot(0), slot(1), slot(2))];
    let first = [read(0), read(1), call(1, [slot(0), slot(1)])];
    let first: Vec<Op> = (first.into_iter())
        .chain(NUM_OPS[..20].iter().flat_map(compared))
        .collect();
    let second: Vec<Op> = NUM_OPS[20..].iter().flat_map(compared).collect();
    let plan = rules(vec![(0, 3, seq(first)), (2, 3, seq(second))]);
    let order = || NUM_OPS[20..].iter().chain(&NUM_OPS[..20]);
    let words = |a: i64, b: i64| -> Vec<i64> {
        let given = order().map(|op| given(*op, a, b));
        [a, b].into_iter().chain(given).collect()
    };

    let compiled = Program::compile(&plan).unwrap();
    for a in EDGES {
        for b in EDGES {
            let right = matches(&plan, &compiled, &words(a, b));
            assert!(right, "{a:#x} and {b:#x}, given {:x?}", words(a, b));
        }
    }
    // What is another number by one bit is told, for each operation.
    for (turn, a) in EDGES.into_iter().enumerate() {
        for (at, op) in order().enumerate() {
            let b = EDGES[(turn + at) % EDGES.len()];
            let mut wrong = words(a, b);
            wrong[2 + at] ^= 1 << [0, 63, 52, 31][(turn + at) % 4];
            assert!(!matches(&plan, &compiled, &wrong), "{a:#x} {op:?} {b:#x}");
        }
    }

    // As text, kept in a store and taken from it.
    let (dir, texts) = (Dir::new(), ir(&plan).unwrap());
    let kept = dir.units().compile(&plan).unwrap();
    let units = dir.units();
    let taken = units.compile(&plan).unwrap();
    assert_eq!((units.counts().taken, units.counts().compiled), (2, 0));
    for program in [Program::from_ir(&plan, &texts).unwrap(), kept, taken] {
        for a in WRITTEN.map(|at| EDGES[at]) {
            for b in EDGES {
                let right = matches(&plan, &program, &words(a, b));
                assert!(right, "{a:#x} and {b:#x}");
            }
        }
    }
}

#[test]
fn every_operation_is_the_same_on_edges_that_are_written_in_the_plan() {
    let written = WRITTEN.map(|at| EDGES[at]);
    for op in NUM_OPS {
        // Both written, then one, on either side.
        let both = written.iter().flat_map(|a| {
            let each = move |b: &i64| holds(op, num(*a), num(*b), given(op, *a, *b));
            written.iter().map(each)
        });
        let half = written.iter().flat_map(|known| {
            let left = holds(op, num(*known), slot(0), slot(1));
            let right = holds(op, slot(0), num(*known), slot(1));
            [read(1), left, read(1), right]
        });
        let body: Vec<Op> = both.chain([read(0)]).chain(half).collect();
        let plan = one(2, seq(body));
        let program = Program::compile(&plan).unwrap();
        for other in EDGES {
            let results = written
                .iter()
                .flat_map(|known| [given(op, *known, other), given(op, other, *known)]);
            let words: Vec<i64> = [other].into_iter().chain(results).collect();
            assert!(matches(&plan, &program, &words), "{op:?} {other:#x}");
        }
    }
}

/// Each operation of floats is an instruction of the machine, and what is
/// not a number is asked for after each that may give it. A plan that holds
/// no float has none of them.
#[test]
fn operations_of_floats_are_instructions_and_only_where_there_are_floats() {
    let floats = NUM_OPS[21..].iter().filter(|op| **op != NumOp::FRem);
    let checks = floats.map(|op| holds(*op, slot(0), slot(1), 0));
    let text_of = text(&one(2, seq(checks.collect::<Vec<Op>>())));
    let count = |what: &str| text_of.matches(what).count();
    let instructions = "fadd fsub fmul fdiv fcvt_from_uint.f64 fpromote.f64 fcvt_to_sint_sat.i64";
    for instruction in instructions.split(' ') {
        assert_eq!(count(&format!(" {instruction} ")), 1, "{text_of}");
    }
    for how in ["eq", "ne", "lt", "le"] {
        assert_eq!(count(&format!(" fcmp {how} ")), 1, "{text_of}");
    }
    for asked in [
        " fcmp uno ",
        " iconst.i64 0x7ff8_0000_0000_0000",
        " select ",
    ] {
        assert_eq!(count(asked), 5, "{asked}\n{text_of}");
    }
    // Nothing is called: the code of a unit refers to nothing outside.
    assert_eq!(count("call"), 0, "{text_of}");
    for (plan, _) in known_plans() {
        let text = text(&plan);
        for word in [" f", "bitcast", "f64", "f32", "0x7ff8"] {
            let name = &plan.rules[0].name;
            assert!(!text.contains(word), "{name}: {word}");
        }
    }
}

/// Kept in the first slot of a rule and in the last one it may have: what
/// is read is the word that `Prim::read` gives, which follows.
#[test]
fn every_primitive_is_the_same_wherever_it_is_kept() {
    for prim in Prim::ALL {
        for kept in [1, MAX_SLOTS - 1] {
            let body = [keep(*prim, kept), read(0), check(slot(kept).is(slot(0)))];
            let plan = one(MAX_SLOTS, seq(body));
            let program = Program::compile(&plan).unwrap();
            for byte in [0x00, 0x01, 0x7f, 0x80, 0xff] {
                let bytes: Vec<u8> = (0..prim.size() as u8).map(|at| byte ^ at).collect();
                let word = prim.read(&bytes).unwrap();
                let input = [&bytes[..], &word.to_le_bytes()].concat();
                let what = || format!("{prim:?} of {bytes:x?}");
                agree(&plan, &program, &input, &what);
                let read = program.run(&input).unwrap();
                assert!(read.is_some(), "{}", what());
                // One byte short of it.
                agree(&plan, &program, &bytes[1..], &what);
            }
        }
    }
}

/// A number that a slot takes and that two branches use. Neither comes before
/// the other: left to itself, Cranelift works the number out in each.
#[test]
fn a_long_number_is_worked_out_once_whoever_uses_it() {
    let short = || slot(0) ^ num(3);
    let long = || (short() + slot(0)) * num(5) + num(1);
    for (value, times) in [(short(), 2), (long(), 1)] {
        let used = |field| {
            switch_or(
                slot(0),
                [case(field, seq([]))],
                worth(field as u32, slot(1)),
            )
        };
        let plan = one(2, seq([keep(Prim::U8, 0), set(1, value), used(0), used(1)]));
        let machine = machine().unwrap();
        let rule = &plan.rules[0];
        let (function, _) = emit::function(rule, &rule.unit(), machine.as_ref());
        let mut compiling = Compiling::for_function(function);
        let planned = compiling.optimize(machine.as_ref(), &mut ControlPlane::default());
        planned.unwrap();
        let text = compiling.func.display().to_string();
        assert_eq!(text.matches(" bxor").count(), times, "{text}");
        let program = Program::compile(&plan).unwrap();
        for byte in 0..=3 {
            agree(&plan, &program, &[byte], &|| byte.to_string());
        }
    }
}
