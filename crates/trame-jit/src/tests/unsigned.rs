//! Numbers without a sign in machine code, held against the one
//! definition of their arithmetic, `NumOp::apply`: on every pair of edge
//! values, read from the input or written in the plan, and on numbers
//! drawn at random.

use super::*;

/// The operations that read both numbers without a sign.
const OF_TWO: [NumOp; 6] = [
    NumOp::ULt,
    NumOp::ULe,
    NumOp::UDiv,
    NumOp::URem,
    NumOp::UShr,
    NumOp::UMulHigh,
];

const EDGES: [u64; 18] = [
    0,
    1,
    2,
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
    (1 << 63) + 1024, // halfway between two floats
    (1 << 63) + 1025,
    u64::MAX / 3,
    u64::MAX - 1,
    u64::MAX,
];

fn bin(op: NumOp, a: Num, b: Num) -> Num {
    Num::Bin(op, Box::new(a), Box::new(b))
}

/// A word written in a plan.
fn word(bits: u64) -> Num {
    num(bits as i64)
}

/// Reads eight bytes into a slot, as they are.
fn read(into: usize) -> Op {
    keep(Prim::U64Le, into)
}

/// Whether the plan matches these words, which both engines say alike.
fn matches(plan: &Plan, program: &Program, words: &[u64]) -> bool {
    let input: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
    agree(plan, program, &input, &|| {
        format!("{plan:?}\non {words:x?}")
    });
    program.run(&input).unwrap().is_some()
}

#[test]
fn compiled_code_works_out_every_pair_of_edges_as_the_definition_does() {
    let of_one = [NumOp::FromUnsigned];
    for op in OF_TWO.into_iter().chain(of_one) {
        let seconds = match op.takes_one() {
            true => &[0][..],
            false => &EDGES[..],
        };
        // Both read from the input, which the compiler cannot know.
        let second = match op.takes_one() {
            true => num(0),
            false => slot(1),
        };
        let both = check(bin(op, slot(0), second).is(slot(2)));
        let both = one(3, seq([read(0), read(1), read(2), both]));
        let program = Program::compile(&both).unwrap();
        for a in EDGES {
            for &b in seconds {
                let wanted = op.apply(a as i64, b as i64) as u64;
                let what = format!("{a:#x} {op:?} {b:#x}");
                assert!(matches(&both, &program, &[a, b, wanted]), "{what}");
                assert!(!matches(&both, &program, &[a, b, wanted ^ 1]), "{what}");
                assert!(
                    !matches(&both, &program, &[a, b, wanted ^ (1 << 63)]),
                    "{what}"
                );
            }
        }
        // Both written in the plan, which it may work out itself, and one
        // written with the other read, on either side.
        for &b in seconds {
            let written = EDGES.map(|a| {
                let wanted = op.apply(a as i64, b as i64) as u64;
                check(bin(op, word(a), word(b)).is(word(wanted)))
            });
            let written = one(0, seq(written.to_vec()));
            let program = Program::compile(&written).unwrap();
            assert!(matches(&written, &program, &[]), "{op:?} {b:#x}");
            let half = seq([
                read(0),
                read(1),
                read(2),
                check(bin(op, slot(0), word(b)).is(slot(1))),
                match op.takes_one() {
                    true => seq([]),
                    false => check(bin(op, word(b), slot(0)).is(slot(2))),
                },
            ]);
            let half = one(3, half);
            let program = Program::compile(&half).unwrap();
            for a in EDGES {
                let left = op.apply(a as i64, b as i64) as u64;
                let right = op.apply(b as i64, a as i64) as u64;
                let what = format!("{a:#x} {op:?} {b:#x}");
                assert!(matches(&half, &program, &[a, left, right]), "{what}");
                assert!(!matches(&half, &program, &[a, !left, right]), "{what}");
                assert_eq!(
                    matches(&half, &program, &[a, left, !right]),
                    op.takes_one(),
                    "{what}"
                );
            }
        }
    }
}

/// What a number is worth when the slots hold these: the definition,
/// applied here.
fn worth(value: &Num, slots: &[u64]) -> u64 {
    match value {
        Num::Const(value) => *value as u64,
        Num::Slot(index) => slots[*index],
        Num::Bin(op, a, b) => op.apply(worth(a, slots) as i64, worth(b, slots) as i64) as u64,
        other => unreachable!("{other:?}"),
    }
}

fn drawn_word(rng: &mut Rng) -> u64 {
    match rng.below(4) {
        0 | 1 => rng.pick(&EDGES),
        2 => rng.below(17) as u64,
        _ => rng.next(),
    }
}

/// A number over `slots` slots that nests `depth` deep at most: of these
/// operations, and of those of integers that it is worked out beside.
fn drawn_number(rng: &mut Rng, depth: usize, slots: usize) -> Num {
    use NumOp::*;
    const OTHERS: [NumOp; 12] = [Add, Sub, Mul, And, Or, Xor, Shl, Shr, Eq, Lt, Div, Rem];
    if depth == 0 || rng.below(5) == 0 {
        return match rng.below(3) {
            0 => word(drawn_word(rng)),
            _ => slot(rng.below(slots)),
        };
    }
    let first = drawn_number(rng, depth - 1, slots);
    let op = match rng.below(9) {
        0..=2 => rng.pick(&OTHERS),
        3 => return first.from_unsigned(),
        _ => rng.pick(&OF_TWO),
    };
    bin(op, first, drawn_number(rng, depth - 1, slots))
}

#[test]
fn numbers_drawn_at_random_are_worth_the_same_in_compiled_code() {
    let cases = cases_to_draw(200);
    let mut rng = Rng(0x0075_6e73_6967);
    for case in 0..cases {
        let (slots, depth) = (1 + rng.below(4), 1 + rng.below(6));
        let value = drawn_number(&mut rng, depth, slots);
        let reads: Vec<Op> = (0..=slots).map(read).collect();
        let compared = check(value.clone().is(slot(slots)));
        let plan = one(slots + 1, seq([reads, vec![compared]].concat()));
        let program = Program::compile(&plan).unwrap();
        for _ in 0..12 {
            let mut held: Vec<u64> = (0..slots).map(|_| drawn_word(&mut rng)).collect();
            held.push(worth(&value, &held));
            assert!(matches(&plan, &program, &held), "case {case}: {value:?}");
            held[slots] ^= 1 << rng.below(64);
            assert!(!matches(&plan, &program, &held), "case {case}: {value:?}");
        }
    }
}
