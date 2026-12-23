//! The numbers a rule keeps: [`MAX_SLOTS`] at most.
//!
//! It is a bound that the check holds, an error and never a crash. A rule
//! has as many slots as it says, and one that has many counts for deeper,
//! so that what a run holds stays bounded by its depth.

use super::*;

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

/// Numbers of slots on both sides of what a call keeps on the stack, and of
/// each level that slots count for, up to the bound.
const SLOTS: [usize; 10] = [1, 2, 15, 16, 17, 32, 33, 100, 255, MAX_SLOTS];

#[test]
fn a_rule_has_as_many_slots_as_the_bound_and_no_more() {
    assert_eq!((MAX_SLOTS, LEVEL_SLOTS), (256, 16));
    let refused = |plan: Plan| plan.check().unwrap_err().to_string();
    assert_eq!(rules(vec![(0, MAX_SLOTS, seq([]))]).check(), Ok(()));
    assert_eq!(
        refused(rules(vec![(0, MAX_SLOTS + 1, seq([]))])),
        "rule 0: 257 slots, at most 256"
    );
    // As many parameters.
    let handed = |count: usize| {
        rules(vec![
            (0, 0, call(1, vec![num(1); count])),
            (count, count, seq([])),
        ])
    };
    assert_eq!(handed(MAX_SLOTS).check(), Ok(()));
    assert_eq!(stop(&handed(MAX_SLOTS), b""), Some(0));
    assert_eq!(
        refused(handed(MAX_SLOTS + 1)),
        "rule 1: 257 slots, at most 256"
    );
    // As many numbers given back.
    let giving = |count: usize| {
        let plan = rules(vec![
            (0, 0, call_into(1, [], vec![None; count])),
            (0, 0, seq([])),
        ]);
        gives(plan, 1, vec![num(1); count])
    };
    assert_eq!(giving(MAX_SLOTS).check(), Ok(()));
    assert_eq!(stop(&giving(MAX_SLOTS), b""), Some(0));
    assert_eq!(
        refused(giving(MAX_SLOTS + 1)),
        "rule 1: gives 257 numbers, at most 256"
    );
    // A run refuses what the check does, before it makes room for a slot:
    // however many a rule says it has.
    for slots in [MAX_SLOTS + 1, 1 << 40, usize::MAX] {
        let first = rules(vec![(0, slots, seq([]))]);
        assert!(matches!(run(&first, b""), Err(Error::Plan(_))), "{slots}");
        let called = rules(vec![(0, 0, call(1, [])), (0, slots, seq([]))]);
        assert!(matches!(run(&called, b""), Err(Error::Plan(_))), "{slots}");
        let (answer, stopped) = run_explained(&called, b"");
        assert!(matches!(answer, Err(Error::Plan(_))), "{slots}");
        assert_eq!(stopped, None);
    }
}

/// Sets each of `slots` slots to a number of its own.
fn fill(slots: usize) -> Vec<Op> {
    (0..slots)
        .map(|index| set(index, 1000 + index as i64))
        .collect()
}

/// Checks that each of `slots` slots holds the number of [`fill`].
fn held(slots: usize) -> Vec<Op> {
    let is = |index: usize| check(slot(index).is(1000 + index as i64));
    (0..slots).map(is).collect()
}

#[test]
fn each_slot_is_a_place_of_its_own_however_many_a_rule_has() {
    for slots in SLOTS {
        let body = |between: Vec<Op>| seq([fill(slots), between, held(slots)].concat());
        // In the first rule, and in a rule that is called.
        let first = |between: Vec<Op>| rules(vec![(0, slots, body(between))]);
        let called = |between: Vec<Op>| rules(vec![(0, 0, call(1, [])), (0, slots, body(between))]);
        assert_eq!(stop(&first(vec![]), b""), Some(0), "{slots}");
        assert_eq!(stop(&called(vec![]), b""), Some(0), "{slots}");
        // A slot that holds another number is found out, whichever it is.
        for wrong in [0, slots / 2, slots - 1] {
            assert_eq!(stop(&first(vec![set(wrong, 7)]), b""), None, "{slots}");
            assert_eq!(stop(&called(vec![set(wrong, 7)]), b""), None, "{slots}");
        }
        // A primitive is kept in the slot it names, the last one too.
        let read = seq([keep(Prim::U8, slots - 1), check(slot(slots - 1).is(0x41))]);
        assert_eq!(stop(&rules(vec![(0, slots, read)]), b"A"), Some(1));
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
                assert_eq!(plan.check(), Ok(()), "{params} {slots} {caller}");
                assert_eq!(stop(&plan, b""), Some(0), "{params} {slots} {caller}");
            }
        }
    }
    // What comes back is what the rule gave, each number in its place: one
    // that is another number is found out.
    for slots in SLOTS {
        for wrong in [0, slots / 2, slots - 1] {
            let mut plan = handing(0, slots, slots);
            plan.rules[1].gives[wrong] = num(1);
            assert_eq!(stop(&plan, b""), None, "{slots} {wrong}");
        }
    }
}

#[test]
fn each_call_of_a_rule_has_slots_of_its_own() {
    // Rule 1 keeps in its last slot what it was handed, calls itself with
    // one less, and finds its last slot as it left it.
    for slots in SLOTS.into_iter().filter(|slots| *slots >= 2) {
        let last = slots - 1;
        let again = choice([
            seq([check(slot(0).above(0)), call(1, [slot(0) - 1])]),
            seq([]),
        ]);
        let body = seq([
            check(slot(last).is(0)),
            set(last, slot(0) + 100),
            again,
            check(slot(last).is(slot(0) + 100)),
        ]);
        let plan = rules(vec![(0, 0, call(1, [num(20)])), (1, slots, body)]);
        assert_eq!(stop(&plan, b""), Some(0), "{slots}");
    }
}

/// Rule 1, with `slots` slots, calls itself `calls` more times, as in
/// `nesting_too_deep_at_run_time_is_an_error`: its call is the third
/// operation down.
fn nest(slots: usize, calls: i64) -> Plan {
    let body = choice([
        seq([check(slot(0).above(0)), call(1, [slot(0) - 1])]),
        seq([]),
    ]);
    rules(vec![(0, 0, call(1, [num(calls)])), (1, slots, body)])
}

#[test]
fn a_rule_with_many_slots_counts_for_deeper() {
    let levels = |slots: usize| rules(vec![(0, slots, seq([]))]).rules[0].levels();
    let table = [
        (0, 0),
        (1, 0),
        (16, 0),
        (17, 1),
        (32, 1),
        (33, 2),
        (48, 2),
        (49, 3),
        (255, 15),
        (256, 15),
    ];
    for (slots, expected) in table {
        assert_eq!(levels(slots), expected, "{slots}");
        // A sequence of nothing is one operation deep.
        let rule = &rules(vec![(0, slots, seq([]))]).rules[0];
        assert_eq!(rule.depth(), expected + 1, "{slots}");
    }
    // The operations of a rule stand below the levels of its slots: each
    // call of rule 1 adds those levels and its three operations to the
    // depth, and the call in rule 0 stands at depth 1.
    for slots in SLOTS {
        let each = 3 + levels(slots) as i64;
        assert_eq!(nest(slots, 0).rules[1].depth() as i64, each);
        let deepest = (MAX_DEPTH as i64 - each - 1) / each;
        assert_eq!(stop(&nest(slots, deepest), b""), Some(0), "{slots}");
        let deeper = nest(slots, deepest + 1);
        assert_eq!(run(&deeper, b""), Err(Error::TooDeep), "{slots}");
        assert_eq!(run_explained(&deeper, b"").0, Err(Error::TooDeep));
    }
    // The slots of the first rule count as those of any other: what it
    // calls is deeper by their levels.
    for slots in SLOTS {
        let first = |calls: i64| {
            let mut plan = nest(1, calls);
            plan.rules[0].slots = slots;
            plan
        };
        let deepest = (MAX_DEPTH - 3 - 1 - levels(slots)) as i64 / 3;
        assert_eq!(stop(&first(deepest), b""), Some(0), "{slots}");
        assert_eq!(run(&first(deepest + 1), b""), Err(Error::TooDeep));
    }
}

#[test]
fn the_deepest_calls_of_the_widest_rule_run_in_the_stack_of_an_ordinary_thread() {
    for slots in [LEVEL_SLOTS + 1, MAX_SLOTS] {
        let each = nest(slots, 0).rules[1].depth() as i64;
        let deepest = (MAX_DEPTH as i64 - each - 1) / each;
        let answers = in_a_thread(move || {
            let (most, more) = (nest(slots, deepest), nest(slots, deepest + 1));
            let most = (stop(&most, b""), run_explained(&most, b"").0.is_ok());
            (most, run(&more, b""), run_explained(&more, b"").0)
        });
        let too_deep = Err(Error::TooDeep);
        assert_eq!(answers, ((Some(0), true), too_deep.clone(), too_deep));
    }
}

/// The operation with each slot it names at the place `to` says. With
/// `hand`, each call hands the second slot and keeps the first of the two
/// numbers it is given back in the first slot.
fn moved(op: &Op, to: &dyn Fn(usize) -> usize, hand: bool) -> Op {
    let all = |items: &[Op]| items.iter().map(|item| moved(item, to, hand)).collect();
    let boxed = |body: &Op| Box::new(moved(body, to, hand));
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
        Op::Sub { len, body } => Op::Sub {
            len: value(len),
            body: boxed(body),
        },
        Op::Switch { on, cases, default } => Op::Switch {
            on: value(on),
            cases: (cases.iter())
                .map(|case| Case {
                    body: moved(&case.body, to, hand),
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
            };
            Op::Decode {
                decoder,
                body: boxed(body),
            }
        }
        Op::Call { rule, args, into } => {
            let (args, into) = match hand {
                true => (vec![slot(1)], vec![Some(0), None]),
                false => (args.clone(), into.clone()),
            };
            Op::Call {
                rule: *rule,
                args: args.iter().map(value).collect(),
                into: into.iter().map(|kept| kept.map(to)).collect(),
            }
        }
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
        Op::Skip(len) => Op::Skip(value(len)),
        Op::Check(holds) => Op::Check(value(holds)),
        Op::Lit(_) | Op::Byte(_) | Op::Run { .. } | Op::End => op.clone(),
    }
}

fn moved_num(value: &Num, to: &dyn Fn(usize) -> usize) -> Num {
    match value {
        Num::Slot(slot) => Num::Slot(to(*slot)),
        Num::Bin(op, a, b) => Num::Bin(*op, Box::new(moved_num(a, to)), Box::new(moved_num(b, to))),
        Num::Const(_) | Num::Pos | Num::Left | Num::Peek(_) => value.clone(),
    }
}

/// A plan drawn with two slots a rule and calls that hand nothing, with
/// calls that hand a number and are given two back: every rule but the
/// first takes its first slot as a parameter.
fn handed(plan: &Plan) -> Plan {
    let hand = |(index, rule): (usize, &Rule)| Rule {
        params: usize::from(index > 0),
        body: moved(&rule.body, &|slot| slot, true),
        gives: match index {
            0 => Vec::new(),
            _ => vec![slot(0) + slot(1), slot(1)],
        },
        ..rule.clone()
    };
    Plan {
        rules: plan.rules.iter().enumerate().map(hand).collect(),
        fields: plan.fields.clone(),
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
        body: moved(&rule.body, &to, false),
        gives: rule.gives.iter().map(|give| moved_num(give, &to)).collect(),
        ..rule.clone()
    }
}

#[test]
fn plans_drawn_at_random_answer_the_same_with_more_slots_than_they_use() {
    let mut draw = Draw(0x006c_696d_6974);
    let (mut matched, mut missed, mut called) = (0, 0, 0);
    for case in 0..1500 {
        let count = 1 + draw.below(3) as usize;
        let drawn = rules(
            (0..count)
                .map(|rule| (0, 2, draw.op(3, rule, count)))
                .collect(),
        );
        let plan = handed(&drawn);
        assert_eq!(plan.check(), Ok(()));
        // More slots than a call keeps on the stack, in every rule or in
        // some: a rule with few calls one with many, and the other way.
        let some = draw.below(2) == 0;
        let mut wide = plan.clone();
        for rule in &mut wide.rules {
            let slots = [17, 18, 32, 33, 100, MAX_SLOTS][draw.below(6) as usize];
            if !some || draw.below(2) == 0 {
                *rule = widened(rule, slots);
            }
        }
        for _ in 0..6 {
            let input: Vec<u8> = (0..draw.below(7))
                .map(|_| b"aab0\x01"[draw.below(5) as usize])
                .collect();
            let most = most_steps(input.len());
            let few = run_bounded(&plan, &input, most);
            let many = run_bounded(&wide, &input, most);
            assert_eq!(few, many, "case {case}: {plan:?} on {input:?}");
            assert!(few.0.is_ok(), "case {case}: {plan:?} on {input:?}");
            called += usize::from(few.2 > 1);
            match agrees(&wide, &input) {
                Some(_) => missed += 1,
                None => matched += 1,
            }
        }
    }
    assert!(matched > 1000 && missed > 1000, "{matched} {missed}");
    assert!(called > 1000, "{called}");
}
