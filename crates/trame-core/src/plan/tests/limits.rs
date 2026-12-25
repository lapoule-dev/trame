//! The two limits of a rule: the numbers it keeps ([`MAX_SLOTS`]) and how
//! deep it nests ([`MAX_NESTING`]).
//!
//! Each is a bound that the check holds, an error and never a crash. A rule
//! has as many slots as it says, and one that has many counts for deeper,
//! so that what a run holds stays bounded by its depth.

use super::*;

/// Numbers of slots on both sides of what a call keeps on the stack, and of
/// each level that slots count for, up to the bound.
const SLOTS: [usize; 10] = [1, 2, 15, 16, 17, 32, 33, 100, 255, MAX_SLOTS];

#[test]
fn a_rule_has_as_many_slots_as_the_bound_and_no_more() {
    assert_eq!((MAX_SLOTS, LEVEL_SLOTS), (256, 16));
    // As many parameters, and as many numbers given back.
    let calling = |count: usize| {
        let first = (0, 0, call_into(1, vec![num(1); count], vec![None; count]));
        let plan = rules(vec![first, (count, count, seq([]))]);
        gives(plan, 1, vec![num(1); count])
    };
    assert_eq!(stop(&calling(MAX_SLOTS), b""), Some(0));
    let error = calling(MAX_SLOTS + 1).check().unwrap_err();
    assert_eq!(error.to_string(), "rule 1: 257 slots, at most 256");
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
        let answers = on_an_ordinary_stack(move || {
            let (most, more) = (nest(slots, deepest), nest(slots, deepest + 1));
            let most = (stop(&most, b""), run_explained(&most, b"").0.is_ok());
            (most, run(&more, b""), run_explained(&more, b"").0)
        });
        let too_deep = Err(Error::TooDeep);
        assert_eq!(answers, ((Some(0), true), too_deep.clone(), too_deep));
    }
}

/// A sum nested `depth` deep, to the left or to the right.
fn sum(depth: usize, left: bool) -> Num {
    (1..depth).fold(num(1), |value, _| match left {
        true => value + 1,
        false => num(1) + value,
    })
}

/// `calls` rules, each of which only calls the next: a call and nothing
/// around it takes the most stack for one level. The last works out a
/// number whose deepest part stands `level` deep, as the check counts.
fn number_under(calls: usize, level: usize, left: bool) -> Plan {
    // The check is one level and the comparison another.
    let height = level - 2;
    let calling = (1..=calls).map(|next| (0, 0, call(next, [])));
    let last = (0, 0, check(sum(height, left).is(height as i64)));
    rules(calling.chain([last]).collect())
}

#[test]
fn the_operations_of_a_number_are_counted_up_to_a_bound() {
    let three = || (slot(0) + num(1)) * (slot(1) - Num::Pos);
    let cases = [(num(7), 0), (slot(0) + num(1), 1), (three(), 3)];
    for (value, all) in cases {
        for most in 0..6 {
            assert_eq!(value.operations(most), all.min(most), "{value:?} {most}");
        }
    }
    let line = sum(200, true);
    assert_eq!((line.operations(1000), line.operations(4)), (199, 4));
}

#[test]
fn a_number_that_nests_deep_counts_in_the_depth_of_its_rule() {
    // A number counts once it stands deeper than this.
    assert_eq!(SHALLOW, 32);
    // What holds a number, with the operations it nests itself.
    type Hold = fn(Num) -> Op;
    let holders: [(&str, Hold, usize); 14] = [
        ("times", |value| times(value, seq([])), 2),
        ("sub", |value| sub(value, seq([])), 2),
        ("at", |value| at(value, 0, seq([])), 2),
        ("to", |value| at(0, value, seq([])), 2),
        ("xor", |value| decode(Decoder::Xor(value), seq([])), 2),
        ("rotate", |value| decode(Decoder::Rotate(value), seq([])), 2),
        (
            "xor at",
            |pos| decode(Decoder::XorAt { pos, len: num(1) }, seq([])),
            2,
        ),
        (
            "xor of",
            |len| decode(Decoder::XorAt { pos: num(0), len }, seq([])),
            2,
        ),
        ("switch", |value| switch(value, [case(0, seq([]))]), 2),
        ("default", |value| switch_or(value, [], seq([])), 2),
        ("call", |value| call(1, [value]), 1),
        ("let", |value| set(0, value), 1),
        ("skip", skip, 1),
        ("check", check, 1),
    ];
    for (name, hold, nests) in holders {
        for around in [0, 1, 5] {
            for height in [1, 2, 30, 31, 32, 33, 100, 200] {
                let held = hold(sum(height, height % 2 == 0));
                assert_eq!(held.nesting(), nests, "{name}");
                let body = (0..around).fold(held, |op, _| seq([op]));
                let plan = rules(vec![(0, 1, body), (1, 1, seq([]))]);
                // The number stands below what holds it, which stands
                // below what is around it.
                let stands = around + 1 + height;
                let expected = (around + nests).max(stands.saturating_sub(31));
                let what = format!("{name}: {height} under {around}");
                assert_eq!(plan.rules[0].depth(), expected, "{what}");
                assert_eq!(plan.depths(), Ok(vec![expected, 1]), "{what}");
            }
        }
    }
    // Inside what an operation holds, and under each part of a number:
    // each of these numbers stands 102 deep.
    let deep = || sum(100, true);
    let inside: [Op; 9] = [
        choice([fail(), check(deep())]),
        many(check(deep())),
        ahead(check(deep())),
        not(check(deep())),
        also(check(deep())),
        field(A, check(deep())),
        switch(num(0), [case(0, seq([])), case(1, check(deep()))]),
        check(num(1) + (sum(99, true) + 1)),
        check((sum(99, false) + 1) + 1),
    ];
    for (index, op) in inside.into_iter().enumerate() {
        let plan = one(op);
        assert_eq!(plan.rules[0].depth(), 102 - 31, "{index}");
        assert_eq!(plan.depths(), Ok(vec![102 - 31]), "{index}");
    }
    // A number given back stands as one held by an operation of the rule,
    // and the slots of the rule count besides.
    for (slots, levels) in [(1, 0), (17, 1), (MAX_SLOTS, 15)] {
        for height in [1, 31, 32, 100] {
            let giving = rules(vec![
                (0, 0, call_into(1, [], [None, None])),
                (0, slots, seq([])),
            ]);
            let plan = gives(giving, 1, [num(1), sum(height, true)]);
            let expected = levels + (height + 1).saturating_sub(31).max(1);
            assert_eq!(plan.rules[1].depth(), expected, "{slots} {height}");
            assert_eq!(plan.depths(), Ok(vec![1, expected]), "{slots} {height}");
        }
    }
}

#[test]
fn the_deepest_number_under_the_deepest_calls_runs_in_the_stack_of_an_ordinary_thread() {
    for left in [true, false] {
        // Numbers that stand no deeper than this count for nothing: under
        // as many calls as a run goes deep.
        let shallow = number_under(MAX_DEPTH - 1, SHALLOW, left);
        assert_eq!(shallow.rules[MAX_DEPTH - 1].depth(), 1);
        // One level more is a level of depth.
        let counted = number_under(MAX_DEPTH - 1, SHALLOW + 1, left);
        assert_eq!(counted.rules[MAX_DEPTH - 1].depth(), 2);
        let fewer = number_under(MAX_DEPTH - 2, SHALLOW + 1, left);
        // As deep as the check allows, a number takes as many calls from
        // the deepest run.
        let deepest = MAX_NESTING - (SHALLOW - 1);
        let most = number_under(MAX_DEPTH - deepest, MAX_NESTING, left);
        assert_eq!(most.check(), Ok(()));
        assert_eq!(most.rules[MAX_DEPTH - deepest].depth(), deepest);
        let more = number_under(MAX_DEPTH - deepest + 1, MAX_NESTING, left);
        // One level more of the number is refused.
        let refused = number_under(0, MAX_NESTING + 1, left);
        let answers = on_an_ordinary_stack(move || {
            let ran = |plan: &Plan| (stop(plan, b""), run_explained(plan, b"").0.is_ok());
            let too_deep = |plan: &Plan| (run(plan, b""), run_explained(plan, b"").0);
            let ran = [ran(&shallow), ran(&fewer), ran(&most)];
            (ran, too_deep(&counted), too_deep(&more), run(&refused, b""))
        });
        assert_eq!(answers.0, [(Some(0), true); 3]);
        let too_deep = (Err(Error::TooDeep), Err(Error::TooDeep));
        assert_eq!(answers.1, too_deep);
        assert_eq!(answers.2, too_deep);
        let Err(Error::Plan(error)) = answers.3 else {
            panic!("{:?}", answers.3);
        };
        assert_eq!(error.to_string(), "rule 0: nested more than 256 deep");
    }
}

/// Operations nested as deep as the check allows, through every operation
/// that holds another and that goes into what it holds whatever the input,
/// with how many of them are counted repetitions. The first operation
/// holds a number that nests as deep as the check allows.
fn deepest_rule() -> (Plan, usize) {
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
        |op| field(A, op),
        |op| not(not(op)),
        |op| decode(Decoder::Xor(num(1)), op),
    ];
    // One level is kept for the sequence around it all.
    let (mut op, mut counted) = (seq([]), 0);
    for (index, wrap) in wrappers.iter().enumerate().cycle() {
        let wrapped = wrap(op.clone());
        if wrapped.nesting() + 1 > MAX_NESTING {
            break;
        }
        counted += usize::from(index == 3);
        op = wrapped;
    }
    while op.nesting() + 1 < MAX_NESTING {
        op = seq([op]);
    }
    // The sequence is one level, the check another.
    let number = check(sum(MAX_NESTING - 2, true));
    (one(seq([number, op])), counted)
}

#[test]
fn the_deepest_rule_is_gone_through_in_the_stack_of_an_ordinary_thread() {
    let (plan, counted) = deepest_rule();
    assert_eq!(plan.rules[0].body.nesting(), MAX_NESTING);
    assert!(counted >= MAX_NESTING / 16, "{counted}");
    // Everything that goes through a plan, before a run and in one.
    let (checked, bare, answer) = on_an_ordinary_stack(move || {
        let checked = plan.check();
        let unit = plan.rules[0].unit();
        assert!(unit.size > MAX_NESTING);
        assert_eq!(plan.moves(), [false]);
        assert_eq!(plan.rules[0].body.counted().len(), counted);
        let bare = plan.bare();
        let answer = (
            run(&plan, b""),
            run_explained(&plan, b"").0,
            run(&bare, b""),
        );
        (checked, bare.rules[0].body.nesting(), answer)
    });
    assert_eq!(checked, Ok(()));
    // A field is one level: a plan without them is less deep.
    assert!(bare < MAX_NESTING, "{bare}");
    let (plain, explained, without) = answer;
    let parsed = plain.unwrap().expect("no match");
    assert_eq!(parsed.end, 0);
    assert_eq!(explained, Ok(Some(parsed)));
    assert_eq!(without.unwrap().map(|parsed| parsed.end), Some(0));
    // One level more, of an operation or of the number, is refused.
    let refused = "rule 0: nested more than 256 deep";
    let (mut deeper, _) = deepest_rule();
    deeper.rules[0].body = seq([deeper.rules[0].body.clone()]);
    let error = deeper.check().unwrap_err();
    assert_eq!(error.to_string(), refused);
    assert_eq!(run(&deeper, b""), Err(Error::Plan(error)));
    let (mut deeper, _) = deepest_rule();
    let Op::Seq(items) = &mut deeper.rules[0].body else {
        panic!("not a sequence");
    };
    items[0] = check(sum(MAX_NESTING - 1, true));
    assert_eq!(deeper.check().unwrap_err().to_string(), refused);
}
