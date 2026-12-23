//! The remainder of floats in machine code, which the host works out: held
//! against the one definition, `NumOp::apply`, bit for bit, wherever a
//! number may stand, on numbers drawn at random, and in a store.

use super::store::Dir;
use super::*;

const INF: u64 = 0x7ff0_0000_0000_0000;
const MINUS: u64 = 1 << 63;

/// Floats of every kind, by their bits.
fn edges() -> Vec<u64> {
    let above = [
        0.0,
        1.0,
        0.5,
        0.1,
        2.7,
        3.0,
        1e300,
        13.9,
        f64::from_bits(1),
        f64::MIN_POSITIVE,
        f64::MAX,
        9_007_199_254_740_992.0,
        f64::INFINITY,
    ];
    let above = above.map(f64::to_bits);
    let below = above.map(|bits| bits | MINUS);
    let none = [0x7ff8_0000_0000_0000, INF | 1, 0xfff4_0000_dead_beef];
    [&above[..], &below, &none].concat()
}

/// What the reference engine makes of two words.
fn left(a: u64, b: u64) -> u64 {
    NumOp::FRem.apply(a as i64, b as i64) as u64
}

fn word(bits: u64) -> Num {
    num(bits as i64)
}

/// Whether the plan matches these words, which both engines say alike.
fn matches(plan: &Plan, program: &Program, words: &[u64]) -> bool {
    let input: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    agree(plan, program, &input, &|| {
        format!("{plan:?}\non {words:x?}")
    });
    program.run(&input).unwrap().is_some()
}

fn read(into: usize) -> Op {
    keep(Prim::U64Le, into)
}

#[test]
fn compiled_code_works_out_every_remainder_of_edge_floats_as_the_definition_does() {
    let both = one(
        3,
        seq([
            read(0),
            read(1),
            read(2),
            check(slot(0).f_rem(slot(1)).is(slot(2))),
        ]),
    );
    let program = Program::compile(&both).unwrap();
    let mut written = Vec::new();
    for a in edges() {
        for b in edges() {
            let wanted = left(a, b);
            written.push(check(word(a).f_rem(word(b)).is(word(wanted))));
            let what = format!("{a:#x} % {b:#x}");
            assert!(matches(&both, &program, &[a, b, wanted]), "{what}");
            assert!(!matches(&both, &program, &[a, b, wanted ^ 1]), "{what}");
            assert!(!matches(&both, &program, &[a, b, wanted ^ MINUS]), "{what}");
        }
    }
    let written = one(0, seq(written));
    let program = Program::compile(&written).unwrap();
    assert!(matches(&written, &program, &[]));
}

/// The host is called in the middle of whatever works a number out: what
/// was read before is still there, and so is what was already given back or
/// handed on.
#[test]
fn a_remainder_may_be_worked_out_wherever_a_number_is() {
    let whole = |value: Num| value.f_rem(float(1.0));
    // Given back between two numbers that are not worked out by the host,
    // then handed on in the same way.
    let gives = Rule {
        name: String::new(),
        params: 1,
        slots: 1,
        body: seq([]),
        gives: vec![slot(0), whole(slot(0)), slot(0) + 1, whole(slot(0) + 0)],
    };
    let takes = Rule {
        name: String::new(),
        params: 4,
        slots: 4,
        body: check(slot(0).f_sub(slot(1)).is(slot(3))),
        gives: Vec::new(),
    };
    let first = seq([
        read(0),
        call_into(1, [slot(0)], [Some(1), Some(2), Some(3), Some(4)]),
        check(slot(1).is(slot(0))),
        check(slot(2).is(float(0.25)) & slot(4).is(float(0.25))),
        check(slot(3).is(slot(0) + 1)),
        call(
            2,
            [slot(0), whole(slot(0)), num(7), slot(0).f_sub(float(0.25))],
        ),
        // In a repetition, on either side of an operation, in a stream
        // that was decoded, and as a length once cut to an integer.
        times(
            2,
            seq([
                read(0),
                check((slot(0) - whole(slot(0))).is_not(whole(slot(0)) - slot(0))),
            ]),
        ),
        decode(
            Decoder::Xor(whole(float(3.0))),
            field(
                0,
                seq([
                    skip(whole(float(-0.25)).f_mul(float(4.0)).to_int()),
                    skip(5),
                    end(),
                ]),
            ),
        ),
    ]);
    let mut plan = rules(vec![(0, 5, first)]);
    plan.rules.extend([gives, takes]);
    let program = Program::compile(&plan).unwrap();
    let words = [13.25, -2.5, 1e300, 0.125].map(f64::to_bits);
    assert!(matches(&plan, &program, &words));
    let words = [13.5, -2.5, 1e300, 0.125].map(f64::to_bits);
    assert!(!matches(&plan, &program, &words));
}

/// A float of a few digits, an integer, or any 64 bits.
fn drawn(rng: &mut Rng) -> u64 {
    match rng.below(4) {
        0 => rng.next(),
        1 => rng.pick(&edges()),
        2 => rng.below(17) as u64,
        _ => ((rng.below(4001) as f64 - 2000.0) / 16.0).to_bits(),
    }
}

/// A number over two slots with remainders in it.
fn number(rng: &mut Rng, depth: usize) -> Num {
    use NumOp::*;
    if depth == 0 || rng.one_in(6) {
        return match rng.one_in(3) {
            true => word(drawn(rng)),
            false => slot(rng.below(2)),
        };
    }
    let op = match rng.one_in(2) {
        true => FRem,
        false => rng.pick(&[FAdd, FSub, FMul, FDiv, FLt, Add, Xor, Rem]),
    };
    let (a, b) = (number(rng, depth - 1), number(rng, depth - 1));
    Num::Bin(op, Box::new(a), Box::new(b))
}

fn worth(value: &Num, held: &[u64]) -> u64 {
    match value {
        Num::Const(bits) => *bits as u64,
        Num::Slot(slot) => held[*slot],
        Num::Bin(op, a, b) => op.apply(worth(a, held) as i64, worth(b, held) as i64) as u64,
        other => unreachable!("{other:?}"),
    }
}

#[test]
fn remainders_drawn_at_random_are_worth_the_same_in_compiled_code() {
    let cases = cases_to_draw(200);
    let mut rng = Rng(0x0025_6672_656d);
    let mut numbers = 0;
    for case in 0..cases {
        let depth = 1 + rng.below(4);
        let value = number(&mut rng, depth);
        let plan = seq([read(0), read(1), read(2), check(value.clone().is(slot(2)))]);
        let plan = one(3, plan);
        let program = Program::compile(&plan).unwrap();
        for _ in 0..8 {
            let held = [drawn(&mut rng), drawn(&mut rng)];
            let wanted = worth(&value, &held);
            numbers += usize::from(!f64::from_bits(wanted).is_nan());
            let what = || format!("case {case}: {value:?} on {held:x?}");
            let [a, b] = held;
            assert!(matches(&plan, &program, &[a, b, wanted]), "{}", what());
            let wrong = wanted ^ (1 << rng.below(64));
            assert!(!matches(&plan, &program, &[a, b, wrong]), "{}", what());
        }
    }
    // Most are numbers: not a number is the answer to few of them.
    assert!(numbers * 2 > cases * 8, "{numbers} of {}", cases * 8);
}

/// The code of a unit names nothing outside itself: one that another
/// process compiled finds the remainder of this one.
#[test]
fn a_unit_from_a_store_works_out_a_remainder() {
    let dir = Dir::new();
    let plan = one(
        1,
        seq([read(0), check(slot(0).f_rem(float(1.0)).is(float(0.25)))]),
    );
    let words = |float: f64| [float.to_bits()];
    for stored in [false, true] {
        let units = dir.units();
        let program = units.compile(&plan).unwrap();
        assert_eq!(units.counts().taken == 1, stored);
        assert!(matches(&plan, &program, &words(-0.75)));
        assert!(!matches(&plan, &program, &words(0.75)));
    }
}
