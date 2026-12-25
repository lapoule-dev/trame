//! The two limits of a rule in machine code, against the reference engine:
//! the numbers a rule keeps and how deep it nests.
//!
//! A rule has as many slots as it says in both engines, and one that has
//! many, or whose numbers nest deep, is too deep at the same depth in both.

use super::*;
use trame_core::plan::{LEVEL_SLOTS, MAX_NESTING, SHALLOW};
use trame_testing::threads::on_an_ordinary_stack;

/// Numbers of slots on both sides of a level that slots count for, up to
/// the bound.
const SLOTS: [usize; 6] = [1, 2, 16, 17, 33, MAX_SLOTS];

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

#[test]
fn each_slot_is_a_place_of_its_own_however_many_a_rule_has() {
    for slots in SLOTS {
        let fill = (0..slots).map(|index| set(index, 1000 + index as i64));
        let held = (0..slots).map(|index| check(slot(index).is(1000 + index as i64)));
        let body = |between: Vec<Op>| {
            seq(fill
                .clone()
                .chain(between)
                .chain(held.clone())
                .collect::<Vec<_>>())
        };
        // In the first rule, and in a rule that is called.
        let first = |between: Vec<Op>| rules(vec![(0, slots, body(between))]);
        let called = |between: Vec<Op>| rules(vec![(0, 0, call(1, [])), (0, slots, body(between))]);
        assert_eq!(stop(&first(vec![]), b""), Ok(Some(0)), "{slots}");
        assert_eq!(stop(&called(vec![]), b""), Ok(Some(0)), "{slots}");
        // A slot that holds another number is found out, whichever it is.
        for wrong in [0, slots / 2, slots - 1] {
            assert_eq!(stop(&first(vec![set(wrong, 7)]), b""), Ok(None), "{slots}");
            assert_eq!(stop(&called(vec![set(wrong, 7)]), b""), Ok(None), "{slots}");
        }
        // A primitive is kept in the slot it names, the last one too.
        let read = seq([keep(Prim::U8, slots - 1), check(slot(slots - 1).is(0x41))]);
        assert_eq!(stop(&rules(vec![(0, slots, read)]), b"A"), Ok(Some(1)));
    }
}

/// Rule 0, with `caller` slots, calls twice a rule that takes `params`
/// numbers and has `slots` slots. That rule finds each number it is handed
/// in its place and every other slot at zero, both times, and gives back a
/// number for each of its slots. Rule 0 keeps as many of them as it has
/// slots, the first in its last slot, and finds each there.
fn handing(params: usize, slots: usize, caller: usize) -> Plan {
    let value = |index: usize| match index < params {
        true => 10 + index as i64,
        false => 500 + index as i64,
    };
    let args: Vec<Num> = (0..params).map(|index| num(value(index))).collect();
    let starts = (0..slots).map(|index| match index < params {
        true => check(slot(index).is(value(index))),
        false => check(slot(index).is(0)),
    });
    let fills = (params..slots).map(|index| set(index, value(index)));
    let body = seq(starts.chain(fills).collect::<Vec<_>>());
    let given: Vec<Num> = (0..slots).map(|index| slot(index) * 3).collect();
    let kept = caller.min(slots);
    let into: Vec<Option<usize>> = (0..slots)
        .map(|index| (index < kept).then(|| caller - 1 - index))
        .collect();
    let came = (0..kept).map(|index| check(slot(caller - 1 - index).is(3 * value(index))));
    let calls = [
        call_into(1, args.clone(), into.clone()),
        call_into(1, args, into),
    ];
    let first = seq(calls.into_iter().chain(came).collect::<Vec<_>>());
    gives(
        rules(vec![(0, caller, first), (params, slots, body)]),
        1,
        given,
    )
}

#[test]
fn a_call_hands_and_takes_back_as_many_numbers_as_a_rule_has_slots() {
    for slots in SLOTS {
        for params in [0, slots / 2, slots] {
            // A caller with as many slots, and one with few.
            for caller in [slots, 2] {
                let plan = handing(params, slots, caller);
                let what = format!("{params} {slots} {caller}");
                assert_eq!(stop(&plan, b""), Ok(Some(0)), "{what}");
            }
        }
    }
    // What comes back is what the rule gave, each number in its place: one
    // that is another number is found out.
    for slots in [2, 17, MAX_SLOTS] {
        for wrong in [0, slots - 1] {
            let mut plan = handing(0, slots, slots);
            plan.rules[1].gives[wrong] = num(1);
            assert_eq!(stop(&plan, b""), Ok(None), "{slots} {wrong}");
        }
    }
}

/// Rule 1, with `slots` slots, calls itself `calls` more times and finds
/// its last slot as it left it: its call is the third operation down.
fn nest(slots: usize, calls: i64) -> Plan {
    let last = slots - 1;
    let again = choice([
        seq([check(slot(0).above(0)), call(1, [slot(0) - 1])]),
        seq([]),
    ]);
    let body = match slots {
        1 => again,
        _ => seq([
            set(last, slot(0) + 100),
            again,
            check(slot(last).is(slot(0) + 100)),
        ]),
    };
    rules(vec![(0, 0, call(1, [num(calls)])), (1, slots, body)])
}

#[test]
fn a_rule_with_many_slots_is_too_deep_at_the_same_depth() {
    for slots in SLOTS {
        // Each call of rule 1 adds the levels of its slots and its
        // operations to the depth, and the call in rule 0 stands at depth 1.
        let each = nest(slots, 0).rules[1].depth() as i64;
        let levels = slots.saturating_sub(1) / LEVEL_SLOTS;
        let operations = if slots == 1 { 3 } else { 4 };
        assert_eq!(each, levels as i64 + operations, "{slots}");
        let deepest = (MAX_DEPTH as i64 - each - 1) / each;
        assert_eq!(stop(&nest(slots, deepest), b""), Ok(Some(0)), "{slots}");
        let deeper = nest(slots, deepest + 1);
        assert_eq!(stop(&deeper, b""), Err(Error::TooDeep), "{slots}");
        // The slots of the first rule count as those of any other: what it
        // calls is deeper by their levels.
        let first = |calls: i64| {
            let mut plan = nest(1, calls);
            plan.rules[0].slots = slots;
            plan
        };
        let deepest = (MAX_DEPTH - 3 - 1 - levels) as i64 / 3;
        assert_eq!(stop(&first(deepest), b""), Ok(Some(0)), "{slots}");
        let deeper = first(deepest + 1);
        assert_eq!(stop(&deeper, b""), Err(Error::TooDeep), "{slots}");
    }
}

/// `depth` ones added in a nest, to the left or to the right, as integers
/// or as floats.
fn sum(depth: usize, left: bool, floats: bool) -> Num {
    let one = if floats { float(1.0) } else { num(1) };
    let op = if floats { NumOp::FAdd } else { NumOp::Add };
    let add = |a, b| Num::Bin(op, Box::new(a), Box::new(b));
    (1..depth).fold(one.clone(), |value, _| match left {
        true => add(value, one.clone()),
        false => add(one.clone(), value),
    })
}

/// `calls` rules, each of which only calls the next. The last works out a
/// number whose deepest part stands `level` deep, as the check counts.
fn number_under(calls: usize, level: usize, left: bool, floats: bool) -> Plan {
    // The check is one level and the comparison another.
    let height = level - 2;
    let wanted = match floats {
        true => float(height as f64),
        false => num(height as i64),
    };
    let calling = (1..=calls).map(|next| (0, 0, call(next, [])));
    let last = (0, 0, check(sum(height, left, floats).is(wanted)));
    rules(calling.chain([last]).collect())
}

#[test]
fn a_number_that_nests_deep_is_too_deep_at_the_same_depth() {
    // Compiled code works out a number without going any deeper, and still
    // refuses the rule where the reference engine does.
    for (left, floats) in [(true, false), (false, false), (true, true), (false, true)] {
        for level in [SHALLOW, SHALLOW + 1, MAX_NESTING] {
            let depth = level - (SHALLOW - 1);
            let most = number_under(MAX_DEPTH - depth, level, left, floats);
            assert_eq!(most.rules[MAX_DEPTH - depth].depth(), depth);
            let more = number_under(MAX_DEPTH - depth + 1, level, left, floats);
            let answers = on_an_ordinary_stack(move || (stop(&most, b""), stop(&more, b"")));
            assert_eq!(answers, (Ok(Some(0)), Err(Error::TooDeep)), "{level}");
        }
    }
    // A number given back counts as one that an operation holds.
    let giving = |calls: usize| {
        let calling = (1..calls).map(|next| (0, 0, call(next, [])));
        let last = [(0, 0, call_into(calls, [], [None])), (0, 0, seq([]))];
        let plan = rules(calling.chain(last).collect());
        gives(plan, calls, [sum(100, true, false)])
    };
    // It stands 101 deep, so its rule goes 70 deep.
    let most = giving(MAX_DEPTH - 70);
    assert_eq!(most.rules[MAX_DEPTH - 70].depth(), 70);
    let more = giving(MAX_DEPTH - 69);
    let answers = on_an_ordinary_stack(move || (stop(&most, b""), stop(&more, b"")));
    assert_eq!(answers, (Ok(Some(0)), Err(Error::TooDeep)));
}

/// The sum of these numbers, added two by two so that it does not nest as
/// deep as there are numbers.
fn total(mut terms: Vec<Num>) -> Num {
    while terms.len() > 1 {
        let pairs = terms.chunks(2).map(|pair| match pair {
            [a, b] => a.clone() + b.clone(),
            _ => pair[0].clone(),
        });
        terms = pairs.collect();
    }
    terms.pop().unwrap_or(num(0))
}

/// The plan with what one of its rules gives back.
fn gives(mut plan: Plan, rule: usize, gives: impl Into<Vec<Num>>) -> Plan {
    plan.rules[rule].gives = gives.into();
    plan
}

/// A rule with every slot in use on both sides of a call to itself, called
/// until it is too deep: the largest frames, the most of them.
fn recursion(slots: usize) -> Plan {
    let args: Vec<Num> = (0..slots).map(|index| slot(index) + 1).collect();
    let sum = total((0..slots).map(slot).collect());
    let body = seq([call(1, args), check(sum.above(0))]);
    let start: Vec<Num> = (0..slots).map(|index| num(index as i64)).collect();
    rules(vec![(0, 0, call(1, start)), (slots, slots, body)])
}

#[test]
fn the_deepest_recursion_runs_in_the_stack_of_an_ordinary_thread_whatever_a_rule_keeps() {
    // The most slots that count for no level, for one, for two, and the
    // most there may be.
    for slots in [
        LEVEL_SLOTS,
        LEVEL_SLOTS + 1,
        2 * LEVEL_SLOTS,
        2 * LEVEL_SLOTS + 1,
        MAX_SLOTS,
    ] {
        let plan = recursion(slots);
        let program = Program::compile(&plan).unwrap();
        // It ends when it is too deep, after as many calls as the depth
        // allows: each is a step.
        let each = plan.rules[1].depth();
        let calls = (MAX_DEPTH - 1) / each;
        let (answer, steps) = on_an_ordinary_stack(move || {
            let (mut spans, mut streams) = (Vec::new(), Vec::new());
            program.run_bounded(b"", &mut spans, &mut streams, most_steps(0))
        });
        assert_eq!(answer, Err(Error::TooDeep), "{slots}");
        let (reference, _, counted) =
            on_an_ordinary_stack(move || run_bounded(&plan, b"", most_steps(0)));
        assert_eq!(reference, Err(Error::TooDeep), "{slots}");
        assert_eq!((steps, counted), (calls as u64 + 1, calls as u64 + 1));
    }
}

#[test]
fn the_keys_that_a_rule_writes_out_take_no_stack_from_its_calls() {
    // The longest keys, no two the same, and a call past them all.
    let key = |first: u8| (0..=255).map(move |byte: u8| byte.wrapping_add(first));
    let keys = |first| Decoder::XorBytes(key(first).collect());
    let decodes = (0..100).map(|first| sub(num(0), decode(keys(first), seq([]))));
    let body = seq(decodes.chain([call(0, [])]).collect::<Vec<Op>>());
    let plan = one(0, body);
    let each = plan.rules[0].depth();
    let program = Program::compile(&plan).unwrap();
    let answers = on_an_ordinary_stack(move || (program.run(b""), run(&plan, b"")));
    assert_eq!(answers, (Err(Error::TooDeep), Err(Error::TooDeep)));
    // It is deep only by its calls.
    assert_eq!(each, 4);
}

/// Operations nested as deep as the check allows, through every operation
/// that holds another and that goes into what it holds whatever the input.
/// The first operation holds a number that nests as deep as the check
/// allows, to the left and to the right.
fn deepest_rule() -> Plan {
    type Wrap = fn(Op) -> Op;
    let wrappers: [Wrap; 13] = [
        |op| seq([op]),
        |op| choice([op]),
        many,
        |op| times(num(1), op),
        |op| sub(num(0), op),
        |op| switch(num(0), [case(0, op)]),
        |op| switch_or(num(1), [case(0, fail())], op),
        ahead,
        also,
        |op| at(Num::Pos, Num::Pos, op),
        |op| field(0, op),
        |op| not(not(op)),
        |op| decode(Decoder::Xor(num(1)), op),
    ];
    // One level is kept for the sequence around it all.
    let mut op = seq([]);
    for wrap in wrappers.iter().cycle() {
        let wrapped = wrap(op.clone());
        if wrapped.nesting() + 1 > MAX_NESTING {
            break;
        }
        op = wrapped;
    }
    while op.nesting() + 1 < MAX_NESTING {
        op = seq([op]);
    }
    // The sequence is one level, the check another.
    let height = MAX_NESTING - 2;
    let numbers = [true, false].map(|left| check(sum(height, left, false)));
    one(1, seq([numbers[0].clone(), numbers[1].clone(), op]))
}

#[test]
fn the_deepest_rule_is_compiled_in_the_stack_of_an_ordinary_thread() {
    let plan = deepest_rule();
    assert_eq!(plan.rules[0].body.nesting(), MAX_NESTING);
    assert_eq!(plan.check(), Ok(()));
    let answer = on_an_ordinary_stack(move || {
        let texts = ir(&plan).unwrap();
        assert_eq!(texts.len(), 1);
        stop(&plan, b"")
    });
    assert_eq!(answer, Ok(Some(0)));
    // One level more is refused, and not compiled.
    let mut deeper = deepest_rule();
    deeper.rules[0].body = seq([deeper.rules[0].body.clone()]);
    let Err(CompileError::Plan(error)) = Program::compile(&deeper) else {
        panic!("compiled");
    };
    assert_eq!(error.to_string(), "rule 0: nested more than 256 deep");
    // As are more slots than a rule may have, and more numbers given back.
    let wide = one(MAX_SLOTS + 1, seq([]));
    let Err(CompileError::Plan(error)) = Program::compile(&wide) else {
        panic!("compiled");
    };
    assert_eq!(error.to_string(), "rule 0: 257 slots, at most 256");
    let giving = rules(vec![
        (0, 0, call_into(1, [], vec![None; MAX_SLOTS + 1])),
        (0, 0, seq([])),
    ]);
    let giving = gives(giving, 1, vec![num(1); MAX_SLOTS + 1]);
    let Err(CompileError::Plan(error)) = Program::compile(&giving) else {
        panic!("compiled");
    };
    assert_eq!(error.to_string(), "rule 1: gives 257 numbers, at most 256");
}
