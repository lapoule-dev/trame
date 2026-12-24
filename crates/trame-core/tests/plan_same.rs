//! `Op::Open` and `Op::Again`: what is being read, and what comes back to it.

use trame_core::plan::build::*;
use trame_core::plan::{
    Decoder, Error, MAX_DEPTH, MAX_NESTING, MAX_SLOTS, Num, Op, Plan, Reason, Rule, most_steps,
    run, run_bounded, run_explained,
};
use trame_core::prim::Prim;

const FIELDS: [&str; 4] = ["a", "same", "new", "mark"];
const SAME: u32 = 1;
const NEW: u32 = 2;
const MARK: u32 = 3;

fn rules(list: Vec<(usize, usize, Op)>) -> Plan {
    let rule = |(params, slots, body)| Rule {
        name: String::new(),
        params,
        slots,
        body,
        gives: Vec::new(),
    };
    Plan {
        rules: list.into_iter().map(rule).collect(),
        fields: FIELDS.map(String::from).to_vec(),
    }
}

fn nothing() -> Op {
    seq([])
}

/// The fields a run finds, in their order, and for `same` the number that
/// was found: the plans below make it the length of that field.
fn found(plan: &Plan, input: &[u8]) -> Vec<(&'static str, u64)> {
    let parsed = run(plan, input).unwrap().expect("no match");
    let one = |span: &trame_core::plan::Span| {
        let number = match span.field {
            SAME => span.end - span.start,
            _ => 0,
        };
        (FIELDS[span.field as usize], number)
    };
    parsed.spans.iter().map(one).collect()
}

/// `same` over as many bytes of the input as the slot says, when what is
/// asked for is being read; `new` otherwise.
fn asks(rule: usize, numbers: impl Into<Vec<Num>>, into: usize) -> Op {
    let told = at(0, slot(into), field(SAME, skip(Num::Left)));
    choice([
        seq([again(rule, numbers, into), told]),
        field(NEW, nothing()),
    ])
}

/// What follows reads somewhere else and does not move.
fn first_then_all(first: Op) -> Op {
    seq([first, skip(Num::Left)])
}

/// A node is a byte: where the next one is. A node that is being read is
/// not read again, and one that is not in the input is none.
fn nodes() -> Plan {
    let told = at(0, slot(1), field(SAME, skip(Num::Left)));
    let next = choice([
        seq([again(1, [], 1), told, skip(Num::Left)]),
        field(0, call(1, [])),
    ]);
    let end = Num::Pos + Num::Left;
    let inside = check(slot(0).at_most(end.clone()));
    let there = choice([seq([inside, at(slot(0), end, next)]), nothing()]);
    let node = seq([keep(Prim::U8, 0), there, skip(Num::Left)]);
    rules(vec![
        (0, 0, field(0, call(1, []))),
        (0, 2, open(1, [], node)),
    ])
}

#[test]
fn what_comes_back_on_itself_is_found_and_not_read_again() {
    let (a, same) = (("a", 0), |number| ("same", number));
    let plan = nodes();
    // A node has the fields before it, and its own, when it starts.
    assert_eq!(found(&plan, &[0]), [a, same(1)]);
    assert_eq!(found(&plan, &[1, 2, 0]), [a, a, a, same(1)]);
    assert_eq!(found(&plan, &[1, 2, 1]), [a, a, a, same(2)]);
    assert_eq!(found(&plan, &[1, 2, 2]), [a, a, a, same(3)]);
    assert_eq!(found(&plan, &[2, 9, 1]), [a, a, a]);
    // One that asks nothing goes on to the depth of a run.
    let mut endless = nodes();
    endless.rules[1].body = open(1, [], at(0, 0, call(1, [])));
    assert_eq!(run(&endless, &[0]), Err(Error::TooDeep));
}

#[test]
fn it_is_the_same_only_in_the_same_view_with_the_same_numbers() {
    // Two bytes: where the next node is, and how long.
    let next = at(
        slot(0),
        slot(0) + slot(1),
        choice([
            seq([
                again(1, [], 2),
                at(0, slot(2), field(SAME, skip(Num::Left))),
                skip(Num::Left),
            ]),
            field(0, call(1, [])),
        ]),
    );
    let read = [keep(Prim::U8, 0), keep(Prim::U8, 1), next, skip(Num::Left)];
    let plan = rules(vec![
        (0, 0, field(0, call(1, []))),
        (0, 3, open(1, [], seq(read))),
    ]);
    let (a, same) = (("a", 0), |number| ("same", number));
    assert_eq!(found(&plan, &[0, 2]), [a, same(1)]);
    assert_eq!(found(&plan, &[0, 2, 9, 9]), [a, a, same(2)]);
    assert_eq!(found(&plan, &[2, 2, 0, 4]), [a, a, same(1)]);
    assert_eq!(found(&plan, &[2, 2, 0, 2]), [a, a, a, same(2)]);

    // A rule that is handed a number, and hands on the next of three.
    let next = (slot(0) + 1) % 3;
    let told = at(0, slot(1), field(SAME, skip(Num::Left)));
    let body = choice([
        seq([again(1, [next.clone()], 1), told]),
        field(0, call(1, [next])),
    ]);
    let plan = |numbers: Vec<Num>| {
        rules(vec![
            (0, 0, first_then_all(field(0, call(1, [num(0)])))),
            (1, 2, open(1, numbers, also(body.clone()))),
        ])
    };
    assert_eq!(found(&plan(vec![slot(0)]), b"abcd"), [a, a, a, same(1)]);
    // The numbers are those of where the rule starts.
    let kept = vec![Num::Slot(0), num(1)];
    assert_eq!(run(&plan(kept), b"abcd"), Err(Error::TooDeep));
}

#[test]
fn what_another_stream_holds_is_never_the_same() {
    // The same bytes, decoded each time: as many streams, and no end.
    let inside = |body: Op| decode(Decoder::Xor(num(0)), body);
    let next = |around: &dyn Fn(Op) -> Op| {
        let asked = seq([again(1, [], 0), field(SAME, nothing()), skip(Num::Left)]);
        around(choice([asked, call(1, [])]))
    };
    let plan = |body: Op| rules(vec![(0, 0, call(1, [])), (0, 1, open(1, [], body))]);
    assert_eq!(run(&plan(next(&inside)), b"ab"), Err(Error::TooDeep));
    assert_eq!(found(&plan(next(&|body| body)), b"ab"), [("same", 0)]);
    // Back in the input from a stream, it is.
    let back = next(&|body| inside(first_then_all(at(0, 2, body))));
    assert_eq!(found(&plan(back), b"ab"), [("same", 0)]);
}

#[test]
fn a_rule_may_say_that_it_reads_what_another_does() {
    let plan = |said: usize| {
        let again = also(asks(1, [num(7)], 0));
        rules(vec![
            (0, 1, open(said, [num(7)], first_then_all(again))),
            (0, 0, nothing()),
        ])
    };
    assert_eq!(found(&plan(1), b"ab"), [("same", 0)]);
    assert_eq!(found(&plan(0), b"ab"), [("new", 0)]);
}

#[test]
fn what_is_over_is_not_being_read() {
    // Rule 1 reads two bytes here, however it ends.
    let after = |first: Op, body: Op| {
        let asked = asks(1, [], 0);
        rules(vec![
            (0, 1, seq([first, asked, skip(Num::Left)])),
            (0, 1, open(1, [], body)),
        ])
    };
    let calls = || call(1, []);
    let inside = seq([also(asks(1, [], 0)), skip(Num::Left)]);
    let plan = after(also(calls()), inside);
    assert_eq!(found(&plan, b"ab"), [("same", 0), ("new", 0)]);
    let failing = seq([skip(1), fail()]);
    let plan = after(choice([calls(), nothing()]), failing.clone());
    assert_eq!(found(&plan, b"ab"), [("new", 0)]);
    let plan = after(not(calls()), failing);
    assert_eq!(found(&plan, b"ab"), [("new", 0)]);
    let marks = [MARK; 4].map(|mark| field(mark, nothing()));
    let plan = after(tried([calls()], marks), times(1 << 40, nothing()));
    assert_eq!(found(&plan, b"ab"), [("mark", 0), ("new", 0)]);
}

#[test]
fn asking_takes_a_step_and_one_for_each_sixteen_that_are_being_read() {
    // Each node is the byte after the one before it, and the last has none.
    let input = |count: usize| -> Vec<u8> { (1..count as u8).chain([255]).collect() };
    let steps = |count: usize| {
        let (answer, _, steps) = run_bounded(&nodes(), &input(count), most_steps(count));
        assert_eq!(answer.unwrap().unwrap().spans.len(), count);
        steps
    };
    // The rules, then one asking for each node but the last.
    let asked = |count: usize| (1..count).map(|read| 1 + read as u64 / 16).sum::<u64>();
    for count in [1, 2, 16, 17, 18, 33, 100] {
        assert_eq!(steps(count), 1 + count as u64 + asked(count), "{count}");
    }
    let most = steps(40) - 1;
    let answer = run_bounded(&nodes(), &input(40), most).0;
    assert_eq!(answer, Err(Error::TooManySteps { most }));
}

#[test]
fn saying_what_is_read_is_no_level_of_depth() {
    let deep = |levels: usize| (1..levels).fold(end(), |body, _| seq([body]));
    let depth = |op: Op| rules(vec![(1, 1, op)]).rules[0].depth();
    assert_eq!(depth(deep(7)), 7);
    assert_eq!(depth(open(0, [slot(0)], deep(7))), 7);
    // Its numbers stand as those of an operation of the rule do.
    let sum = (0..60).fold(num(1), |sum, _| sum + 1);
    assert_eq!(
        depth(open(0, [sum.clone()], end())),
        depth(check(sum.clone()))
    );
    assert_eq!(
        depth(seq([again(0, [sum.clone()], 0)])),
        1 + depth(check(sum))
    );

    // So a run goes as deep with it: a call and what is tried each time.
    let deepest = |said: bool| {
        let marks = [MARK; 4].map(|mark| field(mark, nothing()));
        let body = field(0, tried([call(0, [])], marks));
        let body = match said {
            true => open(0, [], body),
            false => body,
        };
        let parsed = run(&rules(vec![(0, 0, body)]), b"").unwrap().unwrap();
        parsed.spans.len()
    };
    assert_eq!(deepest(true), deepest(false));
    assert!(deepest(true) > MAX_DEPTH / 4);
    // The deepest list there may be, in the stack of an ordinary thread.
    let marks = [MARK; 4].map(|mark| field(mark, nothing()));
    let plan = rules(vec![(0, 0, open(0, [], tried([call(0, [])], marks)))]);
    let ran = std::thread::spawn(move || run(&plan, b"").unwrap().unwrap().spans.len());
    assert_eq!(ran.join().unwrap(), 1);
}

#[test]
fn what_is_not_found_is_no_reason_of_a_file_that_does_not_match() {
    let plan = |first: Op| {
        let ways = choice([first, lit(b"xy")]);
        rules(vec![(0, 1, seq([lit(b"a"), at(1, 2, ways), end()]))])
    };
    let answer = run_explained(&plan(again(0, [], 0)), b"abc");
    assert_eq!(answer, run_explained(&plan(lit(b"xy")), b"abc"));
    let tries = answer.1.unwrap().tries;
    assert_eq!(tries.len(), 1);
    assert!(matches!(tries[0].why, Reason::NotBytes(_)), "{tries:?}");
}

#[test]
fn a_plan_that_says_what_it_reads_is_checked_and_counted_whole() {
    let refused = |op: Op| rules(vec![(1, 2, op)]).check_error();
    trait Checked {
        fn check_error(&self) -> String;
    }
    impl Checked for Plan {
        fn check_error(&self) -> String {
            // The first rule takes no argument.
            let mut plan = self.clone();
            plan.rules[0].params = 0;
            plan.check().unwrap_err().what
        }
    }
    let many = vec![num(0); MAX_SLOTS + 1];
    for same in [
        |rule: usize, numbers: Vec<Num>| open(rule, numbers, end()),
        |rule: usize, numbers: Vec<Num>| seq([again(rule, numbers, 0)]),
    ] {
        assert_eq!(refused(same(1, vec![])), "what rule 1 of 1 reads");
        assert_eq!(refused(same(0, vec![slot(2)])), "slot 2 of 2");
        let what = "read with 257 numbers, at most 256";
        assert_eq!(refused(same(0, many.clone())), what);
        let mut fits = rules(vec![(0, 2, same(0, many[1..].to_vec()))]);
        assert_eq!(fits.check(), Ok(()));
        let deep = (1..MAX_NESTING).fold(num(1), |sum, _| sum + 1);
        fits.rules[0].body = same(0, vec![deep]);
        assert!(fits.check().unwrap_err().what.starts_with("nested more"));
    }
    assert_eq!(refused(again(0, [], 2)), "slot 2 of 2");
    // It is the whole body of a rule, or nothing is.
    let inside = "what is read is said inside a rule";
    assert_eq!(refused(seq([open(0, [], end())])), inside);
    assert_eq!(refused(open(0, [], open(0, [], end()))), inside);
    // What it holds is checked, as deep as elsewhere.
    assert_eq!(refused(open(0, [], check(slot(2)))), "slot 2 of 2");
    let deep = |levels: usize| (1..levels).fold(end(), |body, _| seq([body]));
    let plan = |levels: usize| rules(vec![(0, 0, open(0, [], deep(levels)))]);
    assert_eq!(plan(MAX_NESTING).check(), Ok(()));
    assert!(plan(MAX_NESTING + 1).check().is_err());

    // It moves when what it holds does; asking does not.
    assert!(open(0, [], skip(1)).moves(&[]));
    assert!(!open(0, [], skip(0)).moves(&[]));
    assert!(!again(0, [], 0).moves(&[]));
    let counted = open(0, [], times(1, skip(1)));
    assert_eq!(counted.counted(), [&skip(1)]);
    let bare = rules(vec![(0, 1, open(0, [num(1)], field(0, skip(1))))]).bare();
    assert_eq!(bare.rules[0].body, open(0, [num(1)], skip(1)));
}
