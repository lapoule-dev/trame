//! Floats in machine code, held against the one definition of their
//! arithmetic, `NumOp::apply`, bit for bit: on every pair of edge values,
//! read from the input or written in the plan, on numbers drawn at random,
//! at the bounds of a plan, as text and in a store.

use super::store::Dir;
use super::*;
use crate::Counts;
use trame_core::plan::{MAX_NESTING, NAN, SHALLOW};

const INF: u64 = 0x7ff0_0000_0000_0000;
const MINUS: u64 = 1 << 63;
/// `2^53`, past which not every integer is a float.
const EXACT: u64 = 0x4340_0000_0000_0000;
/// `2^63`, the first float that no integer of 64 bits holds.
const BEYOND: u64 = 0x43e0_0000_0000_0000;
const ONE: u64 = 0x3ff0_0000_0000_0000;

/// Floats of every kind, by their bits: zeros of both signs, numbers that
/// are not normal, the least and the greatest, the infinities, the largest
/// integers a float holds exactly, the first that 64 bits do not hold, and
/// what is not a number written in five ways.
const FLOATS: [u64; 35] = [
    0,
    MINUS,
    ONE,
    ONE | MINUS,
    0x3fe0_0000_0000_0000, // 0.5
    0x3fd0_0000_0000_0000, // 0.25
    0x3ff8_0000_0000_0000, // 1.5
    0xc005_9999_9999_999a, // -2.7
    0x3fb9_9999_9999_999a, // 0.1
    0x3fc9_9999_9999_999a, // 0.2
    0x4008_0000_0000_0000, // 3
    0x0000_0000_0000_0001, // the least above zero, not normal
    0x8000_0000_0000_0001,
    0x0000_0000_0000_0003,
    0x000f_ffff_ffff_ffff, // the greatest that is not normal
    0x0010_0000_0000_0000, // the least that is
    0x7fef_ffff_ffff_ffff, // the greatest
    0xffef_ffff_ffff_ffff,
    INF,
    INF | MINUS,
    EXACT,
    EXACT | MINUS,
    EXACT - 1,
    EXACT + 1,
    BEYOND,
    BEYOND | MINUS,
    BEYOND - 1,
    (BEYOND | MINUS) + 1,
    0x7e37_e43c_8800_759c, // 1e300
    0x402b_cccc_cccc_cccd, // 13.9
    0x7ff8_0000_0000_0000, // what is not a number, as a plan writes it
    0xfff8_0000_0000_0000, // as an x86 writes it for 0 by 0
    0x7ff0_0000_0000_0001, // one that signals
    0xffff_ffff_ffff_ffff,
    0xfff4_0000_dead_beef,
];

/// Integers, and floats of four bytes by their bits, some under bits that
/// a primitive of four bytes does not leave.
const OTHERS: [u64; 24] = [
    2,
    7,
    1_000_000_000_000_000_000,
    (1 << 53) - 1,
    1 << 53,
    (1 << 53) + 1,
    (1 << 53) + 2,
    (1 << 53) + 3,
    ((1 << 53) + 1_u64).wrapping_neg(),
    i64::MAX as u64,
    i64::MAX as u64 - 511,
    i64::MAX as u64 - 512,
    i64::MIN as u64 + 1,
    0x3f00_0000, // 0.5 in four bytes
    0x3f9e_0419, // 1.2345
    0x8000_0000, // -0
    0x007f_ffff, // the greatest that is not normal
    0x7f7f_ffff, // the greatest
    0x7f80_0000, // the infinities
    0xff80_0000,
    0x7fc0_0000, // what is not a number, in three ways
    0xffc0_0000,
    0x7f80_0001,
    0xdead_beef_3f00_0000, // 0.5 under other bits
];

const OF_FLOATS: [NumOp; 4] = [NumOp::FAdd, NumOp::FSub, NumOp::FMul, NumOp::FDiv];
const COMPARISONS: [NumOp; 4] = [NumOp::FEq, NumOp::FNe, NumOp::FLt, NumOp::FLe];
const OF_ONE: [NumOp; 3] = [NumOp::FromInt, NumOp::FromSingle, NumOp::ToInt];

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

fn input(words: &[u64]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_le_bytes()).collect()
}

/// Whether the plan matches these words, which both engines say alike.
fn matches(plan: &Plan, program: &Program, words: &[u64]) -> bool {
    let input = input(words);
    agree(plan, program, &input, &|| {
        format!("{plan:?}\non {words:x?}")
    });
    program.run(&input).unwrap().is_some()
}

#[test]
fn compiled_code_works_out_every_pair_of_edge_floats_as_the_definition_does() {
    for op in OF_FLOATS.into_iter().chain(COMPARISONS) {
        let apply = |a: u64, b: u64| op.apply(a as i64, b as i64) as u64;
        // Both read from the input, which the compiler cannot know.
        let both = seq([
            read(0),
            read(1),
            read(2),
            check(bin(op, slot(0), slot(1)).is(slot(2))),
        ]);
        let both = one(3, both);
        let program = Program::compile(&both).unwrap();
        // Both written in the plan, which it may work out itself.
        let mut written = Vec::new();
        for a in FLOATS {
            for b in FLOATS {
                let wanted = apply(a, b);
                written.push(check(bin(op, word(a), word(b)).is(word(wanted))));
                let what = format!("{a:#x} {op:?} {b:#x}");
                assert!(matches(&both, &program, &[a, b, wanted]), "{what}");
                assert!(!matches(&both, &program, &[a, b, wanted ^ 1]), "{what}");
                assert!(!matches(&both, &program, &[a, b, wanted ^ MINUS]), "{what}");
            }
        }
        let written = one(0, seq(written));
        let program = Program::compile(&written).unwrap();
        assert!(matches(&written, &program, &[]), "{op:?}");
        // One written and the other read, on either side: each result is
        // read after the float, and compared as it is worked out.
        for left in [true, false] {
            let each = FLOATS.iter().flat_map(|known| {
                let value = match left {
                    true => bin(op, word(*known), slot(0)),
                    false => bin(op, slot(0), word(*known)),
                };
                [read(1), check(value.is(slot(1)))]
            });
            let half = one(
                2,
                seq([read(0)].into_iter().chain(each).collect::<Vec<_>>()),
            );
            let program = Program::compile(&half).unwrap();
            for (index, other) in FLOATS.into_iter().enumerate() {
                let wanted = FLOATS.map(|known| match left {
                    true => apply(known, other),
                    false => apply(other, known),
                });
                let right = [&[other][..], &wanted].concat();
                assert!(matches(&half, &program, &right), "{op:?} {other:#x}");
                let mut wrong = right;
                wrong[1 + index] ^= 1;
                assert!(!matches(&half, &program, &wrong), "{op:?} {other:#x}");
            }
        }
    }
}

#[test]
fn compiled_code_makes_floats_and_integers_of_every_edge_as_the_definition_does() {
    for op in OF_ONE {
        let of = |a: Num| bin(op, a, num(0));
        let from_input = one(2, seq([read(0), read(1), check(of(slot(0)).is(slot(1)))]));
        let program = Program::compile(&from_input).unwrap();
        let mut written = Vec::new();
        for a in FLOATS.into_iter().chain(OTHERS) {
            let wanted = op.apply(a as i64, 0) as u64;
            written.push(check(of(word(a)).is(word(wanted))));
            let what = format!("{op:?} {a:#x}");
            assert!(matches(&from_input, &program, &[a, wanted]), "{what}");
            assert!(!matches(&from_input, &program, &[a, wanted ^ 1]), "{what}");
            assert!(
                !matches(&from_input, &program, &[a, wanted ^ MINUS]),
                "{what}"
            );
        }
        let written = one(0, seq(written));
        let program = Program::compile(&written).unwrap();
        assert!(matches(&written, &program, &[]), "{op:?}");
    }
}

/// Not through the definition: the bits are written here. A machine has a
/// writing of its own for what is not a number, and what works constants
/// out when the code is compiled may have another.
#[test]
fn what_is_not_a_number_has_one_writing_in_compiled_code() {
    use NumOp::{FAdd, FDiv, FMul, FSub};
    assert_eq!(NAN as u64, 0x7ff8_0000_0000_0000);
    let made: [(NumOp, u64, u64); 8] = [
        (FDiv, 0, 0),
        (FDiv, MINUS, 0),
        (FDiv, INF, INF),
        (FDiv, INF | MINUS, INF),
        (FSub, INF, INF),
        (FAdd, INF, INF | MINUS),
        (FMul, 0, INF),
        (FMul, INF | MINUS, MINUS),
    ];
    let carried = FLOATS[30..].iter().flat_map(|nan| {
        OF_FLOATS
            .into_iter()
            .flat_map(move |op| [(op, *nan, ONE), (op, ONE, *nan), (op, *nan, *nan)])
    });
    for (op, a, b) in made.into_iter().chain(carried) {
        let what = format!("{a:#x} {op:?} {b:#x}");
        for expected in [NAN as u64, NAN as u64 | MINUS, a, b] {
            let holds = expected == NAN as u64;
            let from_input = seq([
                read(0),
                read(1),
                check(bin(op, slot(0), slot(1)).is(word(expected))),
            ]);
            let from_input = one(2, from_input);
            let program = Program::compile(&from_input).unwrap();
            assert_eq!(matches(&from_input, &program, &[a, b]), holds, "{what}");
            let written = one(0, check(bin(op, word(a), word(b)).is(word(expected))));
            let program = Program::compile(&written).unwrap();
            assert_eq!(matches(&written, &program, &[]), holds, "{what}");
        }
    }
    // A float of four bytes that is not a number, whatever its bits.
    let widened = one(1, seq([read(0), check(slot(0).from_single().is(NAN))]));
    let program = Program::compile(&widened).unwrap();
    for single in [0x7fc0_0000, 0xffc0_0000, 0x7f80_0001, 0xffff_ffff] {
        assert!(matches(&widened, &program, &[single]), "{single:#x}");
        let written = one(0, check(word(single).from_single().is(NAN)));
        let program = Program::compile(&written).unwrap();
        assert!(matches(&written, &program, &[]), "{single:#x}");
    }
    assert!(!matches(&widened, &program, &[0x7f80_0000]));
    // Through several operations it stays what it is, compares as it
    // should, and is the integer 0.
    let nan = || slot(0).f_div(slot(1));
    let through = || nan().f_mul(float(-1.0)).f_add(float(1.0)).f_sub(nan());
    let all = seq([
        read(0),
        read(1),
        check(through().is(NAN)),
        check(through().f_is(through()).is(0)),
        check(through().f_is_not(through()).is(1)),
        check(through().f_below(float(0.0)).is(0)),
        check(through().f_at_least(float(0.0)).is(0)),
        check(through().to_int().is(0)),
    ]);
    let all = one(2, all);
    let program = Program::compile(&all).unwrap();
    assert!(matches(&all, &program, &[0, 0]));
    assert!(matches(&all, &program, &[INF, INF | MINUS]));
    assert!(!matches(&all, &program, &[ONE, ONE]));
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

/// A word that is often an edge, a small integer or a float of a few
/// digits, and now and then any 64 bits.
fn drawn_word(rng: &mut Rng) -> u64 {
    match rng.below(8) {
        0 | 1 => rng.pick(&FLOATS),
        2 => rng.pick(&OTHERS),
        3 => rng.below(17) as u64,
        4 => (rng.below(17) as i64 - 8) as u64,
        5 | 6 => ((rng.below(4001) as f64 - 2000.0) / 16.0).to_bits(),
        _ => rng.next(),
    }
}

/// A number over `slots` slots that nests `depth` deep at most, of every
/// operation there is: a float is as often worked out as an integer, and
/// each is often given where the other is expected.
fn drawn_number(rng: &mut Rng, depth: usize, slots: usize) -> Num {
    use NumOp::*;
    const OPS: [NumOp; 25] = [
        Add, Sub, Mul, And, Or, Xor, Shl, Shr, Eq, Ne, Lt, Le, Div, Rem, FAdd, FSub, FMul, FDiv,
        FEq, FNe, FLt, FLe, FromInt, FromSingle, ToInt,
    ];
    if depth == 0 || rng.below(5) == 0 {
        return match rng.below(3) {
            0 => word(drawn_word(rng)),
            _ => slot(rng.below(slots)),
        };
    }
    // Operations of floats more often than their share of the list.
    let op = match rng.below(3) {
        0 => rng.pick(&OPS),
        _ => rng.pick(&OPS[14..]),
    };
    let first = drawn_number(rng, depth - 1, slots);
    match op.takes_one() {
        true => bin(op, first, num(0)),
        false => bin(op, first, drawn_number(rng, depth - 1, slots)),
    }
}

#[test]
fn numbers_drawn_at_random_are_worth_the_same_in_compiled_code() {
    let cases = cases_to_draw(300);
    let mut rng = Rng(0x0066_6c6f_6174);
    let (mut floats, mut not_numbers) = (0, 0);
    for case in 0..cases {
        let (slots, depth) = (1 + rng.below(4), 1 + rng.below(6));
        let value = drawn_number(&mut rng, depth, slots);
        // The slots are read from the input, then what the number is
        // worth, which the plan compares with what it works out.
        let reads: Vec<Op> = (0..=slots).map(read).collect();
        let compared = check(value.clone().is(slot(slots)));
        let plan = one(slots + 1, seq([reads, vec![compared]].concat()));
        assert_eq!(plan.check(), Ok(()), "case {case}: {value:?}");
        let program = Program::compile(&plan).unwrap();
        for _ in 0..12 {
            let mut held: Vec<u64> = (0..slots).map(|_| drawn_word(&mut rng)).collect();
            let wanted = worth(&value, &held);
            floats += usize::from(wanted >> 52 != 0 && wanted >> 52 != 0xfff);
            not_numbers += usize::from(wanted == NAN as u64);
            held.push(wanted);
            assert!(matches(&plan, &program, &held), "case {case}: {value:?}");
            held[slots] ^= 1 << rng.below(64);
            assert!(!matches(&plan, &program, &held), "case {case}: {value:?}");
        }
    }
    // The draw is of floats, and of what is not a number among them: of
    // twelve results, four floats and one that is no number every other
    // case, or about.
    if cases >= 300 {
        assert!(floats > 3 * cases, "{floats} floats in {cases} cases");
        assert!(not_numbers > cases / 2, "{not_numbers} in {cases} cases");
        assert!(not_numbers < 2 * cases, "{not_numbers} in {cases} cases");
    }
}

/// Where both engines stop, which they do with the same fields and the
/// same steps, with the steps of a run, with as many as it takes and with
/// one fewer.
fn stop(plan: &Plan, input: &[u8]) -> Result<Option<usize>, Error> {
    let program = Program::compile(plan).unwrap();
    let what = || format!("{plan:?}\non {input:?}");
    agree_at_the_bound(plan, &program, input, &what);
    let (answer, _) = agree_within(plan, &program, input, most_steps(input.len()), &what);
    answer.map(|parsed| parsed.map(|parsed| parsed.end))
}

/// Runs `work` in the stack of an ordinary thread: 2 MiB.
fn in_a_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = std::thread::Builder::new().stack_size(2 << 20);
    thread.spawn(work).unwrap().join().unwrap()
}

/// Floats added `depth` deep, to the left or to the right: `depth` ones.
fn sum(depth: usize, left: bool) -> Num {
    (1..depth).fold(float(1.0), |value, _| match left {
        true => value.f_add(float(1.0)),
        false => float(1.0).f_add(value),
    })
}

/// `calls` rules, each of which only calls the next. The last works out a
/// sum of floats whose deepest part stands `level` deep, as the check
/// counts, and cuts it to the integer it is.
fn floats_under(calls: usize, level: usize, left: bool) -> Plan {
    // The check is one level, the comparison another, the cut a third.
    let height = level - 3;
    let calling = (1..=calls).map(|next| (0, 0, call(next, [])));
    let cut = sum(height, left).to_int().is(height as i64);
    rules(calling.chain([(0, 0, check(cut))]).collect())
}

#[test]
fn floats_that_nest_deep_are_too_deep_at_the_same_depth_in_both_engines() {
    for left in [true, false] {
        for level in [SHALLOW, SHALLOW + 1, 100, MAX_NESTING] {
            let depth = level - (SHALLOW - 1);
            let most = floats_under(MAX_DEPTH - depth, level, left);
            assert_eq!(most.rules[MAX_DEPTH - depth].depth(), depth);
            let more = floats_under(MAX_DEPTH - depth + 1, level, left);
            let answers = in_a_thread(move || (stop(&most, b""), stop(&more, b"")));
            assert_eq!(answers, (Ok(Some(0)), Err(Error::TooDeep)), "{level}");
        }
        // One level more than a number may nest is no plan, for compiled
        // code as for the check: an error, not a crash.
        let deeper = floats_under(0, MAX_NESTING + 1, left);
        let refused = in_a_thread(move || (Program::compile(&deeper).err(), deeper.check()));
        let (Some(CompileError::Plan(error)), Err(checked)) = refused else {
            panic!("{refused:?}");
        };
        assert_eq!(error, checked);
        assert_eq!(error.to_string(), "rule 0: nested more than 256 deep");
    }
    // What takes one number and is given two is no plan either.
    for op in OF_ONE {
        let two = one(1, check(bin(op, slot(0), slot(0))));
        let Err(CompileError::Plan(error)) = Program::compile(&two) else {
            panic!("{op:?} of two numbers is compiled");
        };
        let wanted = format!("rule 0: {op:?} of two numbers, it takes one");
        assert_eq!(error.to_string(), wanted);
        assert!(ir(&two).is_err());
    }
}

#[test]
fn a_float_is_kept_in_any_slot_a_rule_has_and_in_no_other() {
    // Halves read into the first and the last slot of a rule, which is
    // called with a float and gives back their sum with it.
    let sums = |slots: usize| {
        let last = slots - 1;
        let body = seq([
            keep(Prim::F64Le, 1),
            keep(Prim::F64Be, last),
            check(slot(1).f_is(slot(last))),
        ]);
        let first = seq([
            call_into(1, [float(0.25)], [Some(0)]),
            check(slot(0).is(float(1.25))),
        ]);
        let plan = rules(vec![(0, 1, first), (1, slots, body)]);
        gives(plan, 1, [slot(0).f_add(slot(1)).f_add(slot(last))])
    };
    let halves = [0.5_f64.to_le_bytes(), 0.5_f64.to_be_bytes()].concat();
    for slots in [3, 16, 17, MAX_SLOTS] {
        assert_eq!(stop(&sums(slots), &halves), Ok(Some(16)), "{slots}");
        assert_eq!(stop(&sums(slots), &halves[..15]), Ok(None), "{slots}");
    }
    // One slot more is no plan.
    let more = sums(MAX_SLOTS + 1);
    let Err(CompileError::Plan(error)) = Program::compile(&more) else {
        panic!("a rule of 257 slots is compiled");
    };
    assert_eq!(error.to_string(), "rule 1: 257 slots, at most 256");
    assert!(matches!(run(&more, &halves), Err(Error::Plan(_))));
}

#[test]
fn a_loop_of_floats_takes_the_same_steps_in_both_engines() {
    // A tenth added a thousand times, each sum rounded: the bits are
    // those of the same sums made elsewhere, by the `struct` module of
    // Python 3.
    let body = |total: u64| {
        seq([
            times(num(1000), set(0, slot(0).f_add(float(0.1)))),
            check(slot(0).is(word(total))),
            check(slot(0).to_int().is(99)),
        ])
    };
    let plan = one(1, body(0x4058_ffff_ffff_ff9d));
    let program = Program::compile(&plan).unwrap();
    assert_eq!(program.run(b"").unwrap().map(|parsed| parsed.end), Some(0));
    // One step for the rule and one for each round, and one fewer is an
    // error in both engines.
    let steps = agree_at_the_bound(&plan, &program, b"", &|| "a tenth".into());
    assert_eq!(steps, 1001);
    // A hundred is not what it comes to.
    assert_eq!(stop(&one(1, body(100.0_f64.to_bits())), b""), Ok(None));
}

/// Floats as bytes hold them: 0.5 in four bytes and 0.25 in eight, low
/// byte first, the same two high byte first, then 1.2345 in four bytes.
/// These are the numbers of the file that the test suite of Kaitai Struct
/// reads its floats from.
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

/// Reads the five floats of [`packed`] and holds them to what the suite
/// expects of them, then goes over as many bytes as two of them say.
fn of_packed() -> Plan {
    let single = |index: usize| slot(index).from_single();
    let body = seq([
        keep(Prim::F32Le, 0),
        keep(Prim::F64Le, 1),
        keep(Prim::F32Be, 2),
        keep(Prim::F64Be, 3),
        keep(Prim::F32Le, 4),
        check(single(0).f_is(single(2)) & slot(1).f_is(slot(3))),
        check(single(0).f_add(num(1).from_int()).f_is(float(1.5))),
        check(single(0).f_add(float(0.5)).f_is(float(1.0))),
        check(slot(1).f_add(float(0.05)).f_is(float(0.3))),
        check(single(0).to_int().is(0) & slot(1).to_int().is(0)),
        check(single(4).is(float(1.234_500_050_544_738_8))),
        check(single(4).f_above(float(1.2345))),
        // 1234 thousandths and 4 quarters: 1238 bytes more.
        field(0, skip(single(4).f_mul(float(1000.0)).to_int())),
        field(1, skip(single(4).f_div(slot(1)).to_int())),
        end(),
    ]);
    one(5, body)
}

#[test]
fn floats_read_from_bytes_are_worked_out_the_same_by_both_engines() {
    let plan = of_packed();
    let program = Program::compile(&plan).unwrap();
    let whole = [packed(), vec![0xa5; 1238]].concat();
    assert_eq!(packed().len(), 28);
    let parsed = program.run(&whole).unwrap().expect("its own bytes match");
    assert_eq!((parsed.end, parsed.spans.len()), (28 + 1238, 2));
    agree(&plan, &program, &whole, &|| "whole".into());
    // Cut anywhere, and with any one byte of the floats changed.
    for len in (0..28).chain([28 + 1233, 28 + 1237]) {
        assert_eq!(program.run(&whole[..len]), Ok(None), "{len}");
        agree(&plan, &program, &whole[..len], &|| format!("cut at {len}"));
    }
    for at in 0..28 {
        for bit in 0..8 {
            let mut changed = whole.clone();
            changed[at] ^= 1 << bit;
            agree(&plan, &program, &changed, &|| {
                format!("byte {at}, bit {bit}")
            });
        }
    }
    // The file of the suite itself, where it is there.
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../kaitai/tests/src/floating_points.bin"
    );
    let Ok(real) = std::fs::read(path) else {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return;
    };
    assert_eq!(real, packed());
    let real = [real, vec![0; 1238]].concat();
    assert!(program.run(&real).unwrap().is_some());
    agree(&plan, &program, &real, &|| "the file of the suite".into());
}

/// A rule for every operation of floats, each over what was read.
fn every_operation() -> Plan {
    let all = OF_FLOATS.into_iter().chain(COMPARISONS).chain(OF_ONE);
    let checks = all.map(|op| match op.takes_one() {
        true => bin(op, slot(0), num(0)),
        false => bin(op, slot(0), slot(1)),
    });
    let total = checks.reduce(|sum, value| sum ^ value).unwrap();
    one(
        3,
        seq([read(0), read(1), read(2), check(total.is(slot(2)))]),
    )
}

#[test]
fn a_unit_of_floats_travels_as_text_and_is_kept_in_a_store() {
    let plan = every_operation();
    let total = |a: u64, b: u64| worth(&bin_of(&plan), &[a, b]);
    let texts = ir(&plan).unwrap();
    assert_eq!(texts.len(), 1);
    let text = &texts[0].1;
    // Each operation is the instruction of the machine, and what is not
    // a number is asked for after each of the five that may give it.
    let count = |what: &str| text.matches(what).count();
    for instruction in [
        " fadd ",
        " fsub ",
        " fmul ",
        " fdiv ",
        " fcmp eq ",
        " fcmp ne ",
        " fcmp lt ",
        " fcmp le ",
        " fcvt_from_sint.f64 ",
        " fpromote.f64 ",
        " fcvt_to_sint_sat.i64 ",
    ] {
        assert_eq!(count(instruction), 1, "{instruction}\n{text}");
    }
    assert_eq!(count(" fcmp uno "), 5, "{text}");
    assert_eq!(count(" iconst.i64 0x7ff8_0000_0000_0000"), 5, "{text}");
    assert_eq!(count(" select "), 5, "{text}");
    // Nothing is called: the code of a unit refers to nothing outside.
    assert_eq!(count("call"), 0, "{text}");
    let inputs: Vec<[u64; 3]> = FLOATS
        .iter()
        .flat_map(|a| OTHERS.iter().map(|b| [*a, *b, total(*a, *b)]))
        .collect();
    let same = |program: &Program, what: &str| {
        for words in &inputs {
            assert!(matches(&plan, program, words), "{what}: {words:x?}");
            let wrong = [words[0], words[1], words[2] ^ 1];
            assert!(!matches(&plan, program, &wrong), "{what}: {words:x?}");
        }
    };
    same(&Program::compile(&plan).unwrap(), "compiled");
    // From its text.
    same(&Program::from_ir(&plan, &texts).unwrap(), "from the text");
    // From a store: compiled and kept by one, taken by another.
    let counts = |compiled, taken| Counts {
        compiled,
        taken,
        damaged: 0,
        unsaved: 0,
    };
    let dir = Dir::new();
    let first = dir.units();
    same(&first.compile(&plan).unwrap(), "stored");
    assert_eq!(first.counts(), counts(1, 0));
    let second = dir.units();
    same(&second.compile(&plan).unwrap(), "taken");
    assert_eq!(second.counts(), counts(0, 1));
}

/// The number that the one check of [`every_operation`] compares.
fn bin_of(plan: &Plan) -> Num {
    let Op::Seq(items) = &plan.rules[0].body else {
        unreachable!()
    };
    let Some(Op::Check(Num::Bin(NumOp::Eq, total, _))) = items.last() else {
        unreachable!()
    };
    (**total).clone()
}

/// A plan that holds no float is compiled as it was before there were
/// any: no instruction of floats is in its text.
#[test]
fn a_plan_without_floats_has_no_instruction_of_floats() {
    for (plan, _) in known_plans() {
        let text = text(&plan);
        for word in [" f", "bitcast", "f64", "f32", "0x7ff8"] {
            let name = &plan.rules[0].name;
            assert!(!text.contains(word), "{name}: {word}");
        }
    }
    // And one that holds some has them only where its floats are.
    let integers = one(2, seq([read(0), read(1), check(slot(0) + slot(1))]));
    let floats = one(2, seq([read(0), read(1), check(slot(0).f_add(slot(1)))]));
    assert!(!text(&integers).contains("fadd") && text(&floats).contains("fadd"));
    assert_ne!(ir(&integers).unwrap()[0].0, ir(&floats).unwrap()[0].0);
}
