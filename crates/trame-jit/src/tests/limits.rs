//! The two limits of a rule in machine code, against the reference engine:
//! the numbers a rule keeps and how deep it nests.
//!
//! A rule has as many slots as it says in both engines, and one that has
//! many, or whose numbers nest deep, is too deep at the same depth in both.

use super::store::Dir;
use super::*;
use trame_core::plan::{LEVEL_SLOTS, MAX_NESTING, MAX_SLOTS, SHALLOW};

/// Runs `work` in the stack of an ordinary thread: 2 MiB is what Rust gives
/// one by default. `TRAME_TEST_STACK`, in bytes, is there to measure how
/// much is really needed.
fn in_a_thread<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let asked = std::env::var("TRAME_TEST_STACK")
        .ok()
        .and_then(|size| size.parse().ok());
    let thread = std::thread::Builder::new().stack_size(asked.unwrap_or(2 << 20));
    thread.spawn(work).unwrap().join().unwrap()
}

/// Numbers of slots on both sides of each level that slots count for, up
/// to the bound.
const SLOTS: [usize; 10] = [1, 2, 15, 16, 17, 32, 33, 100, 255, MAX_SLOTS];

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
        for params in [0, 1, slots / 2, slots] {
            // A caller with as many slots, with few, with the most.
            for caller in [slots, 2, MAX_SLOTS] {
                let plan = handing(params, slots, caller);
                let what = format!("{params} {slots} {caller}");
                assert_eq!(stop(&plan, b""), Ok(Some(0)), "{what}");
            }
        }
    }
    // What comes back is what the rule gave, each number in its place: one
    // that is another number is found out.
    for slots in SLOTS {
        for wrong in [0, slots / 2, slots - 1] {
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

/// A sum nested `depth` deep, to the left or to the right.
fn sum(depth: usize, left: bool) -> Num {
    (1..depth).fold(num(1), |value, _| match left {
        true => value + 1,
        false => num(1) + value,
    })
}

/// `calls` rules, each of which only calls the next. The last works out a
/// number whose deepest part stands `level` deep, as the check counts.
fn number_under(calls: usize, level: usize, left: bool) -> Plan {
    // The check is one level and the comparison another.
    let height = level - 2;
    let calling = (1..=calls).map(|next| (0, 0, call(next, [])));
    let last = (0, 0, check(sum(height, left).is(height as i64)));
    rules(calling.chain([last]).collect())
}

#[test]
fn a_number_that_nests_deep_is_too_deep_at_the_same_depth() {
    // Compiled code works out a number without going any deeper, and still
    // refuses the rule where the reference engine does.
    for left in [true, false] {
        for level in [SHALLOW, SHALLOW + 1, 100, MAX_NESTING] {
            let depth = level - (SHALLOW - 1);
            let most = number_under(MAX_DEPTH - depth, level, left);
            assert_eq!(most.rules[MAX_DEPTH - depth].depth(), depth);
            let more = number_under(MAX_DEPTH - depth + 1, level, left);
            let answers = in_a_thread(move || (stop(&most, b""), stop(&more, b"")));
            assert_eq!(answers, (Ok(Some(0)), Err(Error::TooDeep)), "{level}");
        }
    }
    // A number given back counts as one that an operation holds.
    let giving = |calls: usize| {
        let calling = (1..calls).map(|next| (0, 0, call(next, [])));
        let last = [(0, 0, call_into(calls, [], [None])), (0, 0, seq([]))];
        let plan = rules(calling.chain(last).collect());
        gives(plan, calls, [sum(100, true)])
    };
    // It stands 101 deep, so its rule goes 70 deep.
    let most = giving(MAX_DEPTH - 70);
    assert_eq!(most.rules[MAX_DEPTH - 70].depth(), 70);
    let more = giving(MAX_DEPTH - 69);
    let answers = in_a_thread(move || (stop(&most, b""), stop(&more, b"")));
    assert_eq!(answers, (Ok(Some(0)), Err(Error::TooDeep)));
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
        let (answer, steps) = in_a_thread(move || {
            let (mut spans, mut streams) = (Vec::new(), Vec::new());
            program.run_bounded(b"", &mut spans, &mut streams, most_steps(0))
        });
        assert_eq!(answer, Err(Error::TooDeep), "{slots}");
        let (reference, _, counted) = in_a_thread(move || run_bounded(&plan, b"", most_steps(0)));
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
    let answers = in_a_thread(move || (program.run(b""), run(&plan, b"")));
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
    let numbers = [check(sum(height, true)), check(sum(height, false))];
    one(1, seq([numbers[0].clone(), numbers[1].clone(), op]))
}

#[test]
fn the_deepest_rule_is_compiled_in_the_stack_of_an_ordinary_thread() {
    let plan = deepest_rule();
    assert_eq!(plan.rules[0].body.nesting(), MAX_NESTING);
    assert_eq!(plan.check(), Ok(()));
    let answer = in_a_thread(move || {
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

/// The operation with each slot it names at the place `to` says.
fn moved(op: &Op, to: &dyn Fn(usize) -> usize) -> Op {
    let all = |items: &[Op]| items.iter().map(|item| moved(item, to)).collect();
    let boxed = |body: &Op| Box::new(moved(body, to));
    let value = |value: &Num| moved_num(value, to);
    match op {
        Op::Seq(items) => Op::Seq(all(items)),
        Op::Choice(items) => Op::Choice(all(items)),
        Op::Many { min, body } => Op::Many {
            min: *min,
            body: boxed(body),
        },
        Op::Times { count, body } => Op::Times {
            count: value(count),
            body: boxed(body),
        },
        Op::While { more, body } => Op::While {
            more: value(more),
            body: boxed(body),
        },
        Op::Sub { len, body } => Op::Sub {
            len: value(len),
            body: boxed(body),
        },
        Op::Switch { on, cases, default } => Op::Switch {
            on: value(on),
            cases: (cases.iter())
                .map(|case| Case {
                    body: moved(&case.body, to),
                    ..case.clone()
                })
                .collect(),
            default: default.as_deref().map(boxed),
        },
        Op::Ahead(body) => Op::Ahead(boxed(body)),
        Op::Not(body) => Op::Not(boxed(body)),
        Op::Also(body) => Op::Also(boxed(body)),
        Op::At { pos, end, body } => Op::At {
            pos: value(pos),
            end: value(end),
            body: boxed(body),
        },
        Op::Decode { decoder, body } => {
            let decoder = match decoder {
                Decoder::Xor(key) => Decoder::Xor(value(key)),
                Decoder::Rotate(by) => Decoder::Rotate(value(by)),
                Decoder::XorAt { pos, len } => Decoder::XorAt {
                    pos: value(pos),
                    len: value(len),
                },
                Decoder::XorBytes(_) | Decoder::Codec(_) => decoder.clone(),
                Decoder::Function { .. } | Decoder::Type { .. } => {
                    unreachable!("no plan drawn names one")
                }
            };
            Op::Decode {
                decoder,
                body: boxed(body),
            }
        }
        Op::Call { rule, args, into } => Op::Call {
            rule: *rule,
            args: args.iter().map(value).collect(),
            into: into.iter().map(|kept| kept.map(to)).collect(),
        },
        Op::Field { field, body } => Op::Field {
            field: *field,
            body: boxed(body),
        },
        Op::Prim { prim, into } => Op::Prim {
            prim: *prim,
            into: into.map(to),
        },
        Op::Let { slot, value: set } => Op::Let {
            slot: to(*slot),
            value: value(set),
        },
        Op::Make { .. } => unreachable!("no plan drawn makes bytes"),
        Op::Tried { .. } => unreachable!("only the plans of `tried` go past a bound"),
        Op::Open { .. } | Op::Again { .. } => unreachable!("nor says what it reads"),
        Op::Skip(len) => Op::Skip(value(len)),
        Op::Check(holds) => Op::Check(value(holds)),
        Op::Lit(_) | Op::Byte(_) | Op::Run { .. } | Op::End => op.clone(),
    }
}

fn moved_num(value: &Num, to: &dyn Fn(usize) -> usize) -> Num {
    match value {
        Num::Slot(slot) => Num::Slot(to(*slot)),
        Num::Bin(op, a, b) => Num::Bin(*op, Box::new(moved_num(a, to)), Box::new(moved_num(b, to))),
        Num::Const(_) | Num::Pos | Num::Left | Num::Peek(_) | Num::Found => value.clone(),
    }
}

/// The same rule with `slots` slots: those that are not parameters are
/// moved to the last ones.
fn widened(rule: &Rule, slots: usize) -> Rule {
    let by = slots - rule.slots;
    let to = |slot: usize| match slot < rule.params {
        true => slot,
        false => slot + by,
    };
    Rule {
        slots,
        body: moved(&rule.body, &to),
        gives: rule.gives.iter().map(|give| moved_num(give, &to)).collect(),
        ..rule.clone()
    }
}

#[test]
fn plans_drawn_at_random_agree_with_more_slots_than_they_use() {
    let cases = cases_to_draw(600);
    let mut rng = Rng(0x006c_696d_6974);
    let (mut matched, mut failed, mut too_deep, mut same) = (0, 0, 0, 0);
    // Units are kept in a store, and taken from it by another program.
    let dir = Dir::new();
    for case in 0..cases {
        let plan = drawn_plan(&mut rng);
        // More slots than the reference engine keeps on the stack, in every
        // rule or in some: a rule with few calls one with many, and the
        // other way.
        let some = rng.one_in(2);
        let mut wide = plan.clone();
        for rule in &mut wide.rules {
            let slots = rng.pick(&[17, 18, 32, 33, 100, MAX_SLOTS]);
            if !some || rng.one_in(2) {
                *rule = widened(rule, slots);
            }
        }
        assert_eq!(wide.check(), Ok(()), "case {case}: {wide:?}");
        let program = dir
            .units()
            .compile(&wide)
            .unwrap_or_else(|error| panic!("case {case}: {error}\n{wide:?}"));
        let stored = match case % 10 {
            0 => Some(dir.units().compile(&wide).unwrap()),
            _ => None,
        };
        for _ in 0..6 {
            let input = drawn_input(&mut rng);
            let what = || format!("case {case}, input {input:?}\n{wide:?}");
            agree_at_the_bound(&wide, &program, &input, &what);
            if let Some(stored) = &stored {
                agree(&wide, stored, &input, &what);
            }
            // The plan answers as it did with the slots it uses, unless
            // one of the two is too deep: slots count in the depth.
            let most = most_steps(input.len());
            let (few, many) = (
                run_bounded(&plan, &input, most),
                run_bounded(&wide, &input, most),
            );
            let deep = |answer: &Result<Option<Parsed>, Error>| *answer == Err(Error::TooDeep);
            if !deep(&few.0) && !deep(&many.0) {
                assert_eq!(few, many, "{}", what());
                same += 1;
            }
            match many.0 {
                Ok(Some(_)) => matched += 1,
                Ok(None) => failed += 1,
                Err(_) => too_deep += 1,
            }
        }
    }
    let share = |count: usize| count * 100 / (cases * 6);
    assert!(
        share(matched) >= 10 && share(failed) >= 10 && too_deep > 0,
        "{matched} {failed} {too_deep}"
    );
    assert!(share(same) >= 90, "{same}");
}
