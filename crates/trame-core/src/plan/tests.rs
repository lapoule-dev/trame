use super::build::*;
use super::*;

mod decode;
mod limits;
mod tried;
use crate::expr::{BinOp, Env, EvalError, Expr, Value, eval};
use crate::prim::Prim;

const A: u32 = 0;
const B: u32 = 1;

fn one(body: Op) -> Plan {
    rules(vec![(0, 4, body)])
}

fn rules(list: Vec<(usize, usize, Op)>) -> Plan {
    let rules = list
        .into_iter()
        .map(|(params, slots, body)| Rule {
            name: String::new(),
            params,
            slots,
            body,
            gives: Vec::new(),
        })
        .collect();
    Plan {
        rules,
        fields: vec!["a".into(), "b".into()],
    }
}

#[test]
fn a_run_is_counted_for_what_it_asks_whatever_its_answer() {
    let work = |plan: &Plan, input: &[u8]| run_counted(plan, input).1;
    let asked = |ops, bytes| Work { ops, bytes };
    // One operation each, and a sequence one more for itself.
    assert_eq!(work(&one(lit(b"ab")), b"ab"), asked(1, 0));
    assert_eq!(work(&one(seq([lit(b"a"), lit(b"b")])), b"ab"), asked(3, 0));
    // A sequence stops at the first part that fails.
    assert_eq!(work(&one(seq([lit(b"a"), lit(b"b")])), b"xb"), asked(2, 0));
    // A run counts the bytes it goes over, enough of them or not.
    let digits = |min| one(seq([lit(b"a"), Op::Run { set: digit(), min }]));
    assert_eq!(work(&digits(0), b"a123x"), asked(3, 3));
    assert_eq!(work(&digits(5), b"a123x"), asked(3, 3));
    assert_eq!(work(&digits(0), b"ax"), asked(3, 0));
    // Each round of a repetition, the one that fails included.
    assert_eq!(work(&one(many(lit(b"a"))), b"aaab"), asked(5, 0));
    // A call counts, and so does the body of its rule.
    let called = rules(vec![(0, 0, call(1, [])), (0, 0, lit(b"a"))]);
    assert_eq!(work(&called, b"a"), asked(2, 0));

    // The answer is that of `run`, and failures and errors are counted too.
    let forever = one(call(0, []));
    let (answer, deep) = run_counted(&forever, b"");
    assert_eq!(answer, Err(Error::TooDeep));
    assert_eq!(answer, run(&forever, b""));
    assert_eq!(deep, asked(MAX_DEPTH as u64, 0));
    let (answer, some) = run_counted(&digits(5), b"a123x");
    assert_eq!((answer, some), (Ok(None), asked(3, 3)));
    let (answer, found) = run_counted(&digits(3), b"a123x");
    assert_eq!(answer, run(&digits(3), b"a123x"));
    assert_eq!(answer.unwrap().unwrap().end, 4);
    assert_eq!(found, asked(3, 3));
    // A plan that is refused asks nothing.
    let wrong = one(call(3, []));
    let (answer, none) = run_counted(&wrong, b"a");
    assert!(matches!(answer, Err(Error::Plan(_))));
    assert_eq!(none, Work::default());

    // Real files: the same count every time.
    let sample = |name: &str| {
        std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    };
    assert_eq!(work(&known::png(), &sample("tiny.png")), asked(43, 0));
    assert_eq!(
        work(&known::json(), &sample("sample.json")),
        asked(859, 407)
    );
    assert_eq!(work(&known::jpeg(), &sample("tiny.jpg")), asked(184, 1283));
}

/// Where the plan stops, or `None` when the input does not match.
fn stop(plan: &Plan, input: &[u8]) -> Option<usize> {
    run(plan, input).unwrap().map(|parsed| parsed.end)
}

/// The plan with what one of its rules gives back.
fn gives(mut plan: Plan, rule: usize, gives: impl Into<Vec<Num>>) -> Plan {
    plan.rules[rule].gives = gives.into();
    plan
}

/// The spans as `(field, start, end)`.
fn spans(plan: &Plan, input: &[u8]) -> Vec<(u32, u64, u64)> {
    let parsed = run(plan, input).unwrap().expect("no match");
    parsed
        .spans
        .iter()
        .map(|span| (span.field, span.start, span.end))
        .collect()
}

fn digit() -> ByteSet {
    ByteSet::span(b'0', b'9')
}

#[test]
fn a_sequence_matches_each_part_in_turn() {
    let plan = one(seq([lit(b"ab"), byte(digit()), lit(b"c")]));
    assert_eq!(stop(&plan, b"ab7c"), Some(4));
    assert_eq!(stop(&plan, b"ab7cx"), Some(4));
    assert_eq!(stop(&plan, b"ab7"), None);
    assert_eq!(stop(&plan, b"abxc"), None);
    assert_eq!(stop(&one(seq([])), b""), Some(0));
}

#[test]
fn a_choice_takes_the_first_match_and_forgets_failed_tries() {
    let plan = one(choice([
        seq([field(A, lit(b"a")), lit(b"1")]),
        seq([field(B, lit(b"a")), lit(b"2")]),
        lit(b"a"),
    ]));
    assert_eq!(spans(&plan, b"a1"), [(A, 0, 1)]);
    assert_eq!(spans(&plan, b"a2"), [(B, 0, 1)]);
    assert_eq!(spans(&plan, b"a3"), []);
    assert_eq!(stop(&plan, b"a3"), Some(1));
    assert_eq!(stop(&plan, b"b"), None);
    assert_eq!(stop(&one(choice([])), b""), None);
}

#[test]
fn many_repeats_while_the_body_matches_and_moves() {
    let pair = || seq([field(A, byte(digit())), lit(b",")]);
    let plan = one(many(pair()));
    assert_eq!(spans(&plan, b"1,2,3"), [(A, 0, 1), (A, 2, 3)]);
    assert_eq!(stop(&plan, b"1,2,3"), Some(4));
    assert_eq!(stop(&plan, b"x"), Some(0));
    let plan = one(Op::Many {
        min: 2,
        body: Box::new(pair()),
    });
    assert_eq!(stop(&plan, b"1,2,"), Some(4));
    assert_eq!(stop(&plan, b"1,2"), None);
    // A body that matches without moving ends the loop and counts for nothing.
    assert_eq!(stop(&one(many(bytes(digit()))), b"12a"), Some(2));
    assert_eq!(stop(&one(many(bytes(digit()))), b"a"), Some(0));
    assert_eq!(stop(&one(many1(bytes(digit()))), b"a"), None);
    assert_eq!(spans(&one(many(field(A, bytes(digit())))), b"a"), []);
}

#[test]
fn times_repeats_an_exact_number_of_rounds() {
    let plan = one(seq([
        keep(Prim::U8, 0),
        times(slot(0), field(A, prim(Prim::U16Be))),
        end(),
    ]));
    assert_eq!(spans(&plan, &[2, 0, 1, 0, 2]), [(A, 1, 3), (A, 3, 5)]);
    assert_eq!(stop(&plan, &[0]), Some(1));
    assert_eq!(stop(&plan, &[2, 0, 1, 0]), None);
    assert_eq!(stop(&plan, &[1, 0, 1, 0, 2]), None);
    // More rounds than bytes left cannot match, and are not tried.
    assert_eq!(stop(&one(times(num(i64::MAX), lit(b"a"))), b"aaa"), None);
    assert_eq!(stop(&one(times(num(-1), lit(b"a"))), b"aaa"), None);
    assert_eq!(stop(&one(times(num(3), lit(b"a"))), b"aaa"), Some(3));
    assert_eq!(stop(&one(times(num(4), lit(b"a"))), b"aaa"), None);
    assert_eq!(stop(&one(times(num(0), lit(b"a"))), b"aaa"), Some(0));
}

#[test]
fn a_counted_round_may_read_nothing() {
    let a = ByteSet::of(b"a");
    assert_eq!(stop(&one(times(num(1), seq([]))), b"aaa"), Some(0));
    // More rounds than bytes, all of them empty or some.
    assert_eq!(stop(&one(times(num(9), seq([]))), b""), Some(0));
    assert_eq!(spans(&one(times(3, field(A, end()))), b""), [(A, 0, 0); 3]);
    let sized = times(3, seq([keep(Prim::U8, 0), field(A, skip(slot(0)))]));
    let found = spans(&one(sized), b"\x01x\0\x02xy");
    assert_eq!(found, [(A, 1, 2), (A, 3, 3), (A, 4, 6)]);
    assert_eq!(
        spans(&one(times(5, field(A, bytes(a)))), b"aab")[0],
        (A, 0, 2)
    );
    // A round that fails is a failure all the same, and so is a count that
    // is negative.
    assert_eq!(stop(&one(times(num(4), seq([check(0)]))), b"aaa"), None);
    assert_eq!(stop(&one(times(num(-1), seq([]))), b"aaa"), None);
    assert_eq!(stop(&one(times(num(i64::MIN), seq([]))), b"aaa"), None);
    // A huge count ends at the bound on steps, not before.
    let huge = one(times(num(i64::MAX), field(A, seq([]))));
    let most = most_steps(3);
    assert_eq!(run(&huge, b"aaa"), Err(Error::TooManySteps { most }));
    let counted = one(times(num(100), seq([])));
    assert_eq!(steps(&counted, b""), 101);
    assert_eq!(run_bounded(&counted, b"", 101).0.unwrap().unwrap().end, 0);
    let gave_up = Err(Error::TooManySteps { most: 100 });
    assert_eq!(run_bounded(&counted, b"", 100).0, gave_up);
    // One of elements that take a byte at least fails before any round,
    // through a call too. As many rounds as bytes are tried.
    let calls = |count: i64| rules(vec![(0, 0, times(count, call(1, []))), (0, 0, lit(b"a"))]);
    for count in [4, i64::MAX] {
        assert_eq!(run(&calls(count), b"aaa"), Ok(None));
        assert_eq!(steps(&calls(count), b"aaa"), 1);
    }
    assert_eq!(steps(&calls(3), b"aaa"), 7);
    // With no count, every round moves or ends the repetition.
    assert_eq!(stop(&one(many(seq([]))), b"aaa"), Some(0));
    assert_eq!(stop(&one(many1(seq([]))), b"aaa"), None);
    assert_eq!(stop(&one(seq([many(bytes(a)), end()])), b"aab"), None);
}

#[test]
fn what_cannot_match_without_moving_is_known_from_the_plan() {
    let a = || lit(b"a");
    let nothing = || seq([]);
    let any = ByteSet::EMPTY.inverted();
    let moving = [
        a(),
        byte(any),
        prim(Prim::U8),
        keep(Prim::U32Le, 0),
        bytes1(any),
        skip(1),
        seq([nothing(), a(), nothing()]),
        choice([a(), skip(2)]),
        choice([]),
        choice([a(), fail()]),
        many1(nothing()),
        many1(a()),
        times(2, a()),
        sub(1, bytes(any)),
        sub(slot(0), a()),
        switch(slot(0), [case(0, a()), case(1, skip(1))]),
        switch(slot(0), []),
        switch_or(slot(0), [case(0, a())], a()),
        field(A, a()),
    ];
    for op in moving {
        assert!(op.moves(&[]), "{op:?}");
    }
    let staying = [
        nothing(),
        lit(b""),
        bytes(any),
        skip(0),
        skip(-1),
        skip(slot(0)),
        choice([a(), nothing()]),
        choice([nothing(), a()]),
        many(a()),
        times(0, a()),
        times(slot(0), a()),
        times(2, nothing()),
        sub(0, bytes(any)),
        sub(slot(0), bytes(any)),
        switch(slot(0), [case(0, a()), case(1, nothing())]),
        switch_or(slot(0), [case(0, a())], nothing()),
        field(A, nothing()),
        ahead(a()),
        also(a()),
        not(a()),
        at(0, 1, a()),
        set(0, 1),
        check(1),
        check(slot(0)),
        end(),
    ];
    for op in staying {
        assert!(!op.moves(&[]), "{op:?}");
    }
    // Through calls, whichever rule comes first.
    let bodies = [
        call(1, []),
        choice([call(2, []), a()]),
        bytes(any),
        seq([call(2, []), call(4, [])]),
        field(A, call(5, [])),
        a(),
    ];
    let plan = rules(bodies.map(|body| (0, 1, body)).into());
    assert_eq!(plan.moves(), [false, false, false, true, true, true]);
    // Each learns it from the one before, however long the chain.
    let chain = [bytes(any), call(0, []), call(1, []), call(2, [])];
    let plan = rules(chain.map(|body| (0, 0, body)).into());
    assert_eq!(plan.moves(), [false; 4]);
    // A rule that calls itself: what it does when it does not.
    let list = |inner: Op| choice([seq([call(0, []), a()]), inner]);
    assert_eq!(one(list(skip(1))).moves(), [true]);
    assert_eq!(one(list(nothing())).moves(), [false]);
    assert_eq!(one(choice([call(0, []), a()])).moves(), [true]);
    assert_eq!(one(choice([call(0, []), nothing()])).moves(), [false]);
}

#[test]
fn rounds_go_on_as_long_as_a_number_is_not_zero() {
    let digits = || seq([keep(Prim::U8, 0), field(A, skip(slot(0) - i64::from(b'0')))]);
    let until_none = |body: Op| one(seq([set(0, 1), as_long_as(slot(0), body)]));
    let ends = |input: &[u8]| {
        let round = seq([digits(), set(0, slot(0).is_not(i64::from(b'0')))]);
        stop(&until_none(round), input)
    };
    // The last one takes no byte of its own, and is a round all the same.
    assert_eq!(ends(b"1a1b0"), Some(5));
    assert_eq!(ends(b"0"), Some(1));
    // A round that fails fails them all.
    assert_eq!(ends(b"1a2"), None);
    // None: the number is looked at first.
    assert_eq!(stop(&one(as_long_as(0, fail())), b"a"), Some(0));
    // The number is worked out where the round starts.
    let all = |body: Op| one(as_long_as(Num::Left, field(A, body)));
    assert_eq!(spans(&all(skip(1)), b"ab"), [(A, 0, 1), (A, 1, 2)]);
    assert_eq!(stop(&all(skip(2)), b"abc"), None);
    // One that never ends is an error, and its rounds are steps.
    let without_end = run(&all(seq([])), b"a");
    assert!(matches!(without_end, Err(Error::TooManySteps { .. })));
    assert_eq!(steps(&all(skip(1)), b"abc"), 4);
}

#[test]
fn counted_repetitions_come_in_the_order_they_are_written() {
    let round = |index: i64, body: Op| times(1, seq([skip(index), body]));
    let nothing = || seq([]);
    let op = seq([
        round(0, round(1, nothing())),
        choice([many(round(2, nothing())), field(A, round(3, nothing()))]),
        switch_or(0, [case(0, round(4, nothing()))], round(5, nothing())),
        sub(1, round(6, nothing())),
        at(0, 0, round(7, nothing())),
        ahead(round(8, nothing())),
        not(round(9, nothing())),
        also(round(10, nothing())),
        call(0, []),
    ]);
    let found: Vec<i64> = op
        .counted()
        .iter()
        .map(|body| match body {
            Op::Seq(items) => match items[0] {
                Op::Skip(Num::Const(index)) => index,
                _ => panic!("{body:?}"),
            },
            _ => panic!("{body:?}"),
        })
        .collect();
    assert_eq!(found, (0..=10).collect::<Vec<i64>>());
    assert_eq!(times(1, seq([])).counted(), [&seq([])]);
}

#[test]
fn bytes_and_runs_stop_at_the_end_of_the_view() {
    assert_eq!(stop(&one(byte(digit())), b"5"), Some(1));
    assert_eq!(stop(&one(byte(digit())), b""), None);
    assert_eq!(stop(&one(byte(digit())), b"a"), None);
    assert_eq!(stop(&one(bytes(digit())), b"123"), Some(3));
    assert_eq!(stop(&one(bytes(digit())), b""), Some(0));
    assert_eq!(stop(&one(bytes1(digit())), b""), None);
    assert_eq!(
        stop(
            &one(Op::Run {
                set: digit(),
                min: 3
            }),
            b"12a"
        ),
        None
    );
    assert_eq!(
        stop(
            &one(Op::Run {
                set: digit(),
                min: 3
            }),
            b"123a"
        ),
        Some(3)
    );
    assert_eq!(stop(&one(lit(b"")), b""), Some(0));
    assert_eq!(stop(&one(lit(b"abcdefghijk")), b"abcdefghijk"), Some(11));
    assert_eq!(stop(&one(lit(b"abcdefghijk")), b"abcdefghijK"), None);
    assert_eq!(stop(&one(lit(b"abcdefghijk")), b"abcdefghij"), None);
}

#[test]
fn a_primitive_feeds_the_length_of_what_follows() {
    let plan = one(seq([keep(Prim::U16Le, 0), field(A, skip(slot(0))), end()]));
    assert_eq!(spans(&plan, &[3, 0, 7, 8, 9]), [(A, 2, 5)]);
    assert_eq!(stop(&plan, &[4, 0, 7, 8, 9]), None);
    assert_eq!(stop(&plan, &[3]), None);
    // A signed primitive can give a negative length, which never matches.
    let plan = one(seq([keep(Prim::S8, 0), skip(slot(0))]));
    assert_eq!(stop(&plan, &[0xff, 0, 0]), None);
    assert_eq!(stop(&plan, &[1, 0, 0]), Some(2));
    assert_eq!(stop(&one(skip(num(0))), b""), Some(0));
    assert_eq!(stop(&one(skip(num(1))), b""), None);
    assert_eq!(stop(&one(skip(num(i64::MIN))), b"abc"), None);
}

#[test]
fn a_sub_view_bounds_its_body_and_must_be_used_up() {
    let plan = one(seq([
        sub(num(3), seq([field(A, bytes(digit())), end()])),
        field(B, bytes(digit())),
    ]));
    assert_eq!(spans(&plan, b"12345"), [(A, 0, 3), (B, 3, 5)]);
    assert_eq!(stop(&plan, b"12"), None);
    // The body stops short of its view: no match.
    assert_eq!(stop(&one(sub(num(3), lit(b"ab"))), b"abc"), None);
    assert_eq!(stop(&one(sub(num(2), lit(b"ab"))), b"abc"), Some(2));
    // Inside, what is left and what can be peeked are those of the view.
    let plan = one(sub(
        num(2),
        seq([
            check(Num::Left.is(2)),
            check(peek(2).is(-1)),
            skip(Num::Left),
        ]),
    ));
    assert_eq!(stop(&plan, b"abc"), Some(2));
    assert_eq!(stop(&one(sub(num(2), prim(Prim::U32Le))), b"abcdef"), None);
    assert_eq!(stop(&one(sub(num(2), lit(b"abc"))), b"abcdef"), None);
    assert_eq!(
        stop(&one(sub(num(2), byte(ByteSet::of(b"c")))), b"abc"),
        None
    );
}

#[test]
fn nothing_reads_or_moves_past_its_view() {
    // In a view of two bytes, each of these would match if it saw the input
    // that follows the view. It must fail instead, and the next try, which
    // fits, then uses the view up. The view is tried at the start of the
    // input and one byte in: a bound is a position, not a length.
    let any = ByteSet::EMPTY.inverted();
    let past = |start: i64| {
        [
            lit(b"abc"),
            prim(Prim::U32Be),
            skip(num(3)),
            sub(num(3), skip(num(3))),
            times(num(3), byte(any)),
            seq([skip(num(2)), byte(any)]),
            seq([bytes1(any), check(Num::Pos.is(start + 3))]),
            check(Num::Left.is(3)),
            check(peek(2).is_not(-1)),
        ]
    };
    for start in [0, 1] {
        for (index, past) in past(start).into_iter().enumerate() {
            let view = sub(num(2), choice([past, skip(num(2))]));
            let plan = one(seq([skip(num(start)), view]));
            let input = &b"xabcdef"[1 - start as usize..];
            assert_eq!(
                stop(&plan, input),
                Some(start as usize + 2),
                "{index} at {start}"
            );
        }
    }
}

#[test]
fn a_switch_takes_the_first_case_that_holds_the_number() {
    let plan = one(seq([
        keep(Prim::U8, 0),
        switch_or(
            slot(0),
            [
                case(1, lit(b"one")),
                cases(2, 9, lit(b"few")),
                cases(0, 255, lit(b"any")),
            ],
            lit(b"never"),
        ),
    ]));
    assert_eq!(stop(&plan, b"\x01one"), Some(4));
    assert_eq!(stop(&plan, b"\x02few"), Some(4));
    assert_eq!(stop(&plan, b"\x09few"), Some(4));
    assert_eq!(stop(&plan, b"\x0aany"), Some(4));
    assert_eq!(stop(&plan, b"\x01few"), None);
    let plan = one(switch(peek(0), [case(i64::from(b'a'), lit(b"a"))]));
    assert_eq!(stop(&plan, b"a"), Some(1));
    assert_eq!(stop(&plan, b"b"), None);
    let plan = one(switch_or(
        peek(0),
        [case(i64::from(b'a'), lit(b"a"))],
        lit(b"z"),
    ));
    assert_eq!(stop(&plan, b"z"), Some(1));
    let plan = one(switch(
        num(i64::MIN),
        [cases(i64::MIN, i64::MAX, lit(b"a"))],
    ));
    assert_eq!(stop(&plan, b"a"), Some(1));
    let plan = one(switch(
        num(5),
        [cases(-3, 4, lit(b"a")), cases(6, i64::MAX, lit(b"a"))],
    ));
    assert_eq!(stop(&plan, b"a"), None);
}

#[test]
fn looking_ahead_does_not_move_and_leaves_no_span() {
    let plan = one(seq([ahead(field(A, lit(b"ab"))), field(B, lit(b"a"))]));
    assert_eq!(spans(&plan, b"ab"), [(B, 0, 1)]);
    assert_eq!(stop(&plan, b"ac"), None);
    let plan = one(seq([
        not(seq([field(A, lit(b"a")), lit(b"b")])),
        field(B, lit(b"a")),
    ]));
    assert_eq!(spans(&plan, b"ac"), [(B, 0, 1)]);
    assert_eq!(stop(&plan, b"ab"), None);
    // Slots are not put back: a look ahead can measure.
    let plan = one(seq([
        ahead(seq([bytes(digit()), set(0, Num::Pos)])),
        skip(slot(0)),
        end(),
    ]));
    assert_eq!(stop(&plan, b"123"), Some(3));
    let plan = one(seq([
        choice([seq([set(0, 2), fail()]), seq([])]),
        skip(slot(0)),
        end(),
    ]));
    assert_eq!(stop(&plan, b"ab"), Some(2));
}

#[test]
fn numbers_wrap_and_compare_as_signed() {
    let holds = |value: Num| stop(&one(check(value)), b"") == Some(0);
    assert!(holds((num(i64::MAX) + 1).is(i64::MIN)));
    assert!(holds((num(i64::MIN) - 1).is(i64::MAX)));
    assert!(holds((num(i64::MAX) * 2).is(-2)));
    assert!(holds((num(0b1100) & 0b1010).is(0b1000)));
    assert!(holds((num(0b1100) | 0b1010).is(0b1110)));
    assert!(holds((num(0b1100) ^ 0b1010).is(0b0110)));
    assert!(holds((num(1) << 4).is(16)));
    assert!(holds((num(1) << 64).is(1)));
    assert!(holds((num(1) << 65).is(2)));
    assert!(holds((num(-16) >> 2).is(-4)));
    assert!(holds((num(-16) >> 66).is(-4)));
    assert!(holds(num(-1).below(0)));
    assert!(!holds(num(0).below(0)));
    assert!(holds(num(0).at_most(0)));
    assert!(holds(num(1).above(0)));
    assert!(!holds(num(0).above(0)));
    assert!(holds(num(0).at_least(0)));
    assert!(!holds(num(-1).at_least(0)));
    assert!(holds(num(1).is_not(2)));
    assert!(!holds(num(2).is_not(2)));
    assert!(!holds(num(0)));
    assert!(holds(num(-5)));
}

/// Numbers where a division goes wrong first.
const EDGES: [i64; 14] = [
    0,
    1,
    -1,
    2,
    -2,
    3,
    -3,
    7,
    -7,
    1 << 32,
    i64::MIN,
    i64::MIN + 1,
    i64::MAX,
    i64::MAX - 1,
];

#[test]
fn a_plan_divides_as_the_expression_language_does() {
    struct Nothing;
    impl Env for Nothing {
        fn name(&self, name: &str) -> Result<Value, EvalError> {
            Err(EvalError::UnknownName(name.into()))
        }
    }
    let exact = |op, a: i64, b: i64| {
        let int = |value: i64| Box::new(Expr::Int(value.into()));
        match eval(&Expr::Binary(op, int(a), int(b)), &Nothing) {
            // Its numbers are wider: the one result that does not fit,
            // the lowest number by -1, wraps.
            Ok(Value::Int(value)) => value as i64,
            other => panic!("{a} {op:?} {b}: {other:?}"),
        }
    };
    for a in EDGES {
        // By zero the language fails; a number of a plan never does.
        assert_eq!(
            (NumOp::Div.apply(a, 0), NumOp::Rem.apply(a, 0)),
            (0, 0),
            "{a}"
        );
        for b in EDGES.into_iter().filter(|&b| b != 0) {
            assert_eq!(NumOp::Div.apply(a, b), exact(BinOp::Div, a, b), "{a} / {b}");
            assert_eq!(NumOp::Rem.apply(a, b), exact(BinOp::Rem, a, b), "{a} % {b}");
        }
    }
    assert_eq!(NumOp::Div.apply(i64::MIN, -1), i64::MIN);
    assert_eq!(NumOp::Rem.apply(i64::MIN, -1), 0);
    let holds = |value: Num| stop(&one(check(value)), b"") == Some(0);
    assert!(holds((num(-7) / 2).is(-4)));
    assert!(holds((num(-7) % 2).is(1)));
    assert!(holds((num(7) % -2).is(-1)));
}

#[test]
fn position_and_peek_are_read_where_the_plan_stands() {
    let plan = one(seq([
        lit(b"ab"),
        check(Num::Pos.is(2)),
        check(Num::Left.is(1)),
        check(peek(0).is(i64::from(b'c'))),
    ]));
    assert_eq!(stop(&plan, b"abc"), Some(2));
    let plan = one(seq([
        check(peek(1).is(i64::from(b'b'))),
        check(peek(2).is(-1)),
        check(peek(u32::MAX).is(-1)),
    ]));
    assert_eq!(stop(&plan, b"ab"), Some(0));
    assert_eq!(stop(&one(check(peek(0).is(0xff))), &[0xff]), Some(0));
}

#[test]
fn reading_again_does_not_move_and_keeps_its_spans() {
    let plan = one(seq([also(field(A, lit(b"ab"))), field(B, lit(b"a"))]));
    assert_eq!(spans(&plan, b"ab"), [(A, 0, 2), (B, 0, 1)]);
    assert_eq!(stop(&plan, b"ab"), Some(1));
    // The body must match.
    assert_eq!(stop(&plan, b"ac"), None);
    // What catches a later failure forgets these spans like any other.
    let plan = one(choice([
        seq([also(field(A, lit(b"a"))), lit(b"ab")]),
        field(B, lit(b"a")),
    ]));
    assert_eq!(spans(&plan, b"ab"), [(A, 0, 1)]);
    assert_eq!(spans(&plan, b"ac"), [(B, 0, 1)]);
    // It reads within its view, and slots it sets stay set.
    let boxed = seq([also(seq([field(A, skip(1)), set(0, 1)])), skip(slot(0))]);
    let plan = one(seq([sub(num(1), boxed), field(B, skip(1))]));
    assert_eq!(spans(&plan, b"ab"), [(A, 0, 1), (B, 1, 2)]);
    assert_eq!(stop(&one(sub(num(1), also(skip(2)))), b"ab"), None);
    // A round made of it alone does not move: the rounds end, without it.
    let plan = one(seq([many(also(field(A, skip(1)))), field(B, skip(1))]));
    assert_eq!(spans(&plan, b"a"), [(B, 0, 1)]);
}

#[test]
fn reading_somewhere_else_does_not_move_and_keeps_its_spans() {
    let whole = || Num::Pos + Num::Left;
    let plan = one(seq([
        at(3, whole(), field(A, lit(b"de"))),
        field(B, lit(b"ab")),
    ]));
    assert_eq!(spans(&plan, b"abcde"), [(A, 3, 5), (B, 0, 2)]);
    assert_eq!(stop(&plan, b"abcde"), Some(2));
    // The body must match there.
    assert_eq!(stop(&plan, b"abcdx"), None);
    // Its view ends at `end`, which is also where `End` is, and what is
    // left is counted to there.
    let inside = |end: i64, body: Op| stop(&one(at(3, end, body)), b"abcde");
    assert_eq!(inside(4, lit(b"de")), None);
    assert_eq!(inside(4, lit(b"d")), Some(0));
    assert_eq!(inside(4, seq([skip(1), end()])), Some(0));
    assert_eq!(inside(5, seq([skip(1), end()])), None);
    assert_eq!(
        inside(5, check((Num::Pos * 10 + Num::Left).is(32))),
        Some(0)
    );
    // Where it reads from and to is worked out where it stands.
    let plan = one(seq([
        skip(1),
        at(Num::Pos + 1, whole(), field(A, skip(Num::Left))),
    ]));
    assert_eq!(spans(&plan, b"abcde"), [(A, 2, 5)]);
    // Both are 0 or more, and `end` is at most the length of the input, or
    // it fails. Past `end` nothing is left, as there.
    let placed = |pos: i64, end: i64| stop(&one(at(pos, end, seq([]))), b"abcde");
    assert_eq!(placed(0, 0), Some(0));
    assert_eq!(placed(0, 5), Some(0));
    assert_eq!(placed(5, 5), Some(0));
    assert_eq!(placed(2, 2), Some(0));
    assert_eq!(placed(3, 2), Some(0));
    assert_eq!(placed(9, 2), Some(0));
    let left = check((Num::Pos * 10 + Num::Left).is(20));
    assert_eq!(stop(&one(at(9, 2, left)), b"abcde"), Some(0));
    assert_eq!(stop(&one(at(3, 2, skip(1))), b"abcde"), None);
    assert_eq!(placed(0, 6), None);
    assert_eq!(placed(6, 6), None);
    assert_eq!(placed(-1, 5), None);
    assert_eq!(placed(-2, -1), None);
    assert_eq!(placed(0, -1), None);
    assert_eq!(placed(i64::MIN, i64::MAX), None);
    assert_eq!(placed(0, i64::MAX), None);
    // It reads outside the view it is in, and that view is the same after.
    let out = seq([at(3, 5, field(A, skip(2))), field(B, skip(Num::Left))]);
    let plan = one(seq([sub(2, out), skip(3)]));
    assert_eq!(spans(&plan, b"abcde"), [(A, 3, 5), (B, 0, 2)]);
    // A rule called from there has that view.
    let called = rules(vec![
        (0, 0, at(1, 3, call(1, []))),
        (0, 0, field(A, skip(Num::Left))),
    ]);
    assert_eq!(spans(&called, b"abcde"), [(A, 1, 3)]);
    // What catches a later failure forgets these spans like any other.
    let plan = one(choice([
        seq([at(1, 2, field(A, lit(b"b"))), lit(b"x")]),
        field(B, lit(b"a")),
    ]));
    assert_eq!(spans(&plan, b"ab"), [(B, 0, 1)]);
    // Slots it sets stay set.
    let plan = one(seq([at(1, 2, set(0, 2)), field(A, skip(slot(0)))]));
    assert_eq!(spans(&plan, b"abc"), [(A, 0, 2)]);
    // A round made of it alone does not move: the rounds end, without it.
    let plan = one(seq([many(at(0, 1, field(A, skip(1)))), field(B, skip(1))]));
    assert_eq!(spans(&plan, b"a"), [(B, 0, 1)]);
    // A field found there is inside the field that was being read.
    let plan = one(field(A, seq([skip(1), at(3, 5, field(B, skip(2)))])));
    let parsed = run(&plan, b"abcde").unwrap().unwrap();
    let found: Vec<_> = parsed
        .spans
        .iter()
        .map(|span| (span.field, span.start, span.end, span.inside))
        .collect();
    assert_eq!(found, [(A, 0, 1, 1), (B, 3, 5, 0)]);
    // A rule that reads itself there never moves: it is stopped by depth.
    let forever = one(at(0, 0, call(0, [])));
    assert_eq!(run(&forever, b""), Err(Error::TooDeep));
}

#[test]
fn a_rule_gives_numbers_back_to_the_call_that_has_slots_for_them() {
    // Rule 1 reads a length. It gives it back, with where it ended and how
    // much is left there.
    let header = || seq([keep(Prim::U8, 0), lit(b":")]);
    let plan = |into: [Option<usize>; 3], body: Op| {
        let first = seq([call_into(1, [], into), body]);
        let plan = rules(vec![(0, 3, first), (0, 1, header())]);
        gives(plan, 1, [slot(0), Num::Pos, Num::Left])
    };
    let sized = plan([Some(0), None, None], seq([field(A, skip(slot(0))), end()]));
    assert_eq!(spans(&sized, b"\x02:ab"), [(A, 2, 4)]);
    assert_eq!(stop(&sized, b"\x03:ab"), None);
    // A number with no place is not kept, and the others go where the call says.
    let placed = plan(
        [None, Some(2), Some(1)],
        seq([
            check(slot(2).is(2)),
            check(slot(1).is(3)),
            check(slot(0).is(0)),
        ]),
    );
    assert_eq!(stop(&placed, b"\x09:abc"), Some(2));
    assert_eq!(stop(&placed, b"\x09:ab"), None);
    // What is left is counted to the end of the view the call stands in.
    let boxed = seq([call_into(1, [], [Some(0)]), skip(1)]);
    let first = seq([sub(num(3), boxed), check(slot(0).is(1))]);
    let plan = gives(rules(vec![(0, 1, first), (0, 0, skip(2))]), 1, [Num::Left]);
    assert_eq!(stop(&plan, b"abcdef"), Some(3));
    // A call that fails leaves the slots as they were.
    let tried = choice([call_into(1, [], [Some(0)]), seq([])]);
    let first = seq([set(0, 4), tried, skip(slot(0))]);
    let plan = gives(rules(vec![(0, 1, first), (0, 0, lit(b"x"))]), 1, [num(1)]);
    assert_eq!(stop(&plan, b"xabcd"), Some(2));
    assert_eq!(stop(&plan, b"abcd"), Some(4));
}

#[test]
fn what_a_rule_gives_back_is_its_own_whatever_it_called() {
    // Rule 2 gives 5 and 8. Rule 1 takes the first, and gives one more, and 9.
    let first = seq([
        call_into(1, [], [Some(0), Some(1)]),
        check(slot(0).is(6)),
        check(slot(1).is(9)),
    ]);
    let plan = rules(vec![
        (0, 2, first),
        (0, 1, call_into(2, [], [Some(0), None])),
        (0, 0, seq([])),
    ]);
    let plan = gives(plan, 1, [slot(0) + 1, num(9)]);
    assert_eq!(stop(&gives(plan, 2, [num(5), num(8)]), b""), Some(0));
    // A rule that calls itself counts on the way back: as many `a` as it
    // read, and then as many `b` are asked for.
    let more = seq([lit(b"a"), call_into(1, [], [Some(0)]), set(0, slot(0) + 1)]);
    let first = seq([
        call_into(1, [], [Some(0)]),
        times(slot(0), lit(b"b")),
        end(),
    ]);
    let plan = rules(vec![(0, 1, first), (0, 1, choice([more, seq([])]))]);
    let plan = gives(plan, 1, [slot(0)]);
    assert_eq!(stop(&plan, b"aaabbb"), Some(6));
    assert_eq!(stop(&plan, b"aaabb"), None);
    assert_eq!(stop(&plan, b"aabbb"), None);
    assert_eq!(stop(&plan, b""), Some(0));
}

#[test]
fn a_span_says_how_many_fields_it_holds() {
    let held = |plan: &Plan, input: &[u8]| -> Vec<(u32, u32)> {
        let parsed = run(plan, input).unwrap().expect("no match");
        let held = |span: &Span| (span.field, span.inside);
        parsed.spans.iter().map(held).collect()
    };
    let plan = one(field(
        A,
        seq([lit(b"("), field(B, bytes(digit())), field(B, lit(b")"))]),
    ));
    assert_eq!(held(&plan, b"(12)"), [(A, 2), (B, 0), (B, 0)]);
    // Fields at every depth count. Two empty fields stand at the same
    // place here, one inside the first field and one after it: only the
    // count tells them apart.
    let inner = seq([field(A, lit(b"a")), field(B, seq([]))]);
    let plan = one(seq([field(A, field(B, inner)), field(B, seq([]))]));
    assert_eq!(spans(&plan, b"a")[3..], [(B, 1, 1), (B, 1, 1)]);
    assert_eq!(held(&plan, b"a"), [(A, 3), (B, 2), (A, 0), (B, 0), (B, 0)]);
    // What was recorded by something that failed is not counted: the
    // first way of a choice, the last round of a repetition, a look ahead.
    let first = seq([field(B, lit(b"a")), field(B, lit(b"b")), lit(b"x")]);
    let plan = one(field(A, choice([first, field(B, lit(b"ab"))])));
    assert_eq!(held(&plan, b"ab"), [(A, 1), (B, 0)]);
    let round = seq([field(B, byte(digit())), lit(b",")]);
    let plan = one(field(A, many(round)));
    assert_eq!(held(&plan, b"1,2,3"), [(A, 2), (B, 0), (B, 0)]);
    let twice = [
        ahead(field(B, lit(b"a"))),
        also(field(B, field(A, lit(b"a")))),
        lit(b"a"),
    ];
    let plan = one(field(A, seq(twice)));
    assert_eq!(held(&plan, b"a"), [(A, 2), (B, 1), (A, 0)]);
    // The fields of a rule that is called are inside the field that calls.
    let called = seq([field(B, lit(b"a")), field(B, lit(b"b"))]);
    let plan = rules(vec![
        (0, 0, seq([field(A, call(1, [])), field(A, lit(b"c"))])),
        (0, 0, called),
    ]);
    assert_eq!(held(&plan, b"abc"), [(A, 2), (B, 0), (B, 0), (A, 0)]);
}

#[test]
fn a_run_records_a_bounded_number_of_fields() {
    let digits = one(seq([many(field(A, byte(digit()))), end()]));
    let within = |plan: &Plan, input: &[u8], room: usize| {
        let bounds = run::Bounds {
            fields: room,
            ..run::Bounds::usual(input)
        };
        let answer = run::run_watched(plan, input, bounds, run::Plain).answer;
        answer.map(|parsed| parsed.map(|parsed| parsed.spans.len()))
    };
    // Room is asked for when a field starts, whatever becomes of it: the
    // round that finds no fourth digit starts a field too.
    assert_eq!(within(&digits, b"123", 4), Ok(Some(3)));
    assert_eq!(within(&digits, b"123", 3), Err(Error::TooManyFields));
    assert_eq!(within(&digits, b"123", 0), Err(Error::TooManyFields));
    assert_eq!(within(&digits, b"12x", 3), Ok(None));
    assert_eq!(within(&one(lit(b"a")), b"a", 0), Ok(Some(0)));
    // A field that was dropped leaves its room to the next.
    let first = seq([field(A, lit(b"a")), field(A, lit(b"b")), fail()]);
    let plan = one(choice([first, field(B, lit(b"ab"))]));
    assert_eq!(within(&plan, b"ab", 2), Ok(Some(1)));
    // No room is not a failure that a choice or a repetition catches.
    assert_eq!(within(&plan, b"ab", 1), Err(Error::TooManyFields));
    let plan = one(choice([field(A, lit(b"a")), seq([])]));
    assert_eq!(within(&plan, b"a", 0), Err(Error::TooManyFields));
    assert_eq!(MAX_FIELDS, u32::MAX as usize);
    assert_eq!(
        Error::TooManyFields.to_string(),
        "more than 4294967295 fields"
    );
}

/// How many steps a run takes, whatever its answer.
fn steps(plan: &Plan, input: &[u8]) -> u64 {
    run_bounded(plan, input, most_steps(input.len())).2
}

#[test]
fn a_run_takes_a_step_for_each_rule_each_round_and_each_sixteen_bytes_of_a_run() {
    // The first rule is entered, and nothing else counts.
    assert_eq!(steps(&one(seq([])), b""), 1);
    assert_eq!(steps(&one(seq([lit(b"a"), skip(1), end()])), b"ab"), 1);
    let inner = choice([field(A, lit(b"b")), sub(1, not(ahead(end())))]);
    assert_eq!(steps(&one(also(inner)), b"a"), 1);
    // A call enters a rule, whether it matches or not.
    let calls = |body| rules(vec![(0, 0, body), (0, 0, lit(b"a"))]);
    let two = || seq([call(1, []), call(1, [])]);
    assert_eq!(steps(&calls(two()), b"aa"), 3);
    assert_eq!(steps(&calls(two()), b"xa"), 2);
    // What was tried and given up stays counted.
    assert_eq!(steps(&calls(choice([two(), call(1, [])])), b"ab"), 4);
    // The round that ends a repetition was begun; a counted one has none.
    assert_eq!(steps(&one(many(lit(b"a"))), b"aaab"), 5);
    assert_eq!(steps(&one(many(seq([]))), b"aaab"), 2);
    assert_eq!(steps(&one(times(3, lit(b"a"))), b"aaab"), 4);
    assert_eq!(steps(&one(times(4, lit(b"a"))), b"aaab"), 5);
    assert_eq!(steps(&one(times(0, lit(b"a"))), b"aaab"), 1);
    // A count that does not fit begins no round.
    assert_eq!(steps(&one(times(5, lit(b"a"))), b"aaab"), 1);
    // Each run by itself, for each sixteen whole bytes, matched or not.
    let run_of = |min, length| {
        let plan = one(Op::Run { set: digit(), min });
        steps(&plan, &vec![b'7'; length]) - 1
    };
    assert_eq!(
        [0, 15, 16, 31, 32].map(|len| run_of(0, len)),
        [0, 0, 1, 1, 2]
    );
    assert_eq!(run_of(100, 48), 3);
    let halves = one(times(2, sub(15, bytes(digit()))));
    assert_eq!(steps(&halves, &[b'7'; 30]), 3);
    // A plan that is refused takes none.
    assert_eq!(steps(&one(call(3, [])), b""), 0);
}

#[test]
fn a_run_gives_up_when_it_is_to_take_more_steps_than_its_bound() {
    let within = |plan: &Plan, input: &[u8], most| {
        let (answer, _, steps) = run_bounded(plan, input, most);
        (answer.map(|parsed| parsed.map(|parsed| parsed.end)), steps)
    };
    // One that gives up took every step it had.
    let gave_up = |most| (Err(Error::TooManySteps { most }), most);
    // Three rounds, the one that ends them, and the rule.
    let digits = one(many(byte(digit())));
    assert_eq!(within(&digits, b"123", 5), (Ok(Some(3)), 5));
    assert_eq!(within(&digits, b"123", 4), gave_up(4));
    assert_eq!(within(&digits, b"123", 0), gave_up(0));
    // An input that does not match is said not to, with steps enough.
    let plan = one(seq([many(byte(digit())), lit(b"x")]));
    assert_eq!(within(&plan, b"123", 5), (Ok(None), 5));
    assert_eq!(within(&plan, b"123", 4), gave_up(4));
    // Those of a run of bytes too, though it asks for them at once.
    let long = one(bytes(digit()));
    assert_eq!(within(&long, &[b'7'; 48], 4), (Ok(Some(48)), 4));
    assert_eq!(within(&long, &[b'7'; 48], 3), gave_up(3));
    // A call too deep is refused before it is counted.
    let forever = one(call(0, []));
    let deepest = MAX_DEPTH as u64;
    assert_eq!(
        within(&forever, b"", deepest),
        (Err(Error::TooDeep), deepest)
    );
    assert_eq!(within(&forever, b"", deepest - 1), gave_up(deepest - 1));
    // Giving up is not a failure that something catches.
    let catchers = [
        choice([call(1, []), seq([])]),
        many(call(1, [])),
        not(call(1, [])),
        ahead(call(1, [])),
        also(call(1, [])),
        at(0, 3, call(1, [])),
    ];
    for catcher in catchers {
        let plan = rules(vec![(0, 0, catcher), (0, 0, many(skip(1)))]);
        assert_eq!(within(&plan, b"abc", 4), gave_up(4), "{plan:?}");
    }
    let error = Error::TooManySteps { most: 7 };
    assert_eq!(error.to_string(), "more than 7 steps");
}

/// `levels` rules that call the next one twice each, and one that reads
/// nothing.
fn doubling(levels: usize) -> Plan {
    let twice = |next| (0, 0, seq([call(next, []), call(next, [])]));
    let mut list: Vec<_> = (1..=levels).map(twice).collect();
    list.push((0, 0, seq([])));
    rules(list)
}

#[test]
fn work_that_doubles_at_each_level_ends_at_the_bound() {
    // Ten levels are run through: 2047 rules entered.
    let ten = doubling(10);
    assert_eq!(steps(&ten, b""), 2047);
    assert!(run(&ten, b"").unwrap().is_some());
    // Forty would enter two million million.
    let forty = doubling(40);
    for input in [&b""[..], b"21 bytes, as it was ."] {
        let most = 262_144 + 16 * input.len() as u64;
        assert_eq!(most_steps(input.len()), most);
        let gave_up = Err(Error::TooManySteps { most });
        assert_eq!(run(&forty, input), gave_up);
        assert_eq!(run_explained(&forty, input), (gave_up.clone(), None));
        let (answer, work, steps) = run_bounded(&forty, input, most);
        assert_eq!((answer, steps), (gave_up, most));
        assert!(work.ops <= 3 * most, "{work:?}");
    }
    // A caller that has less to spend stops sooner.
    let (answer, _, steps) = run_bounded(&forty, b"", 100);
    assert_eq!(
        (answer, steps),
        (Err(Error::TooManySteps { most: 100 }), 100)
    );
    assert_eq!(most_steps(usize::MAX), u64::MAX);
}

#[test]
fn a_bare_plan_matches_the_same_and_records_nothing() {
    // A field in every place an operation holds others.
    let digits = || bytes1(digit());
    let inner = seq([
        field(1, digits()),
        choice([field(2, lit(b"a")), field(3, lit(b"b"))]),
        many(field(4, lit(b","))),
        times(2, field(5, lit(b"z"))),
        sub(2, field(6, skip(2))),
        switch_or(
            peek(0),
            [case(i64::from(b'x'), field(7, skip(1)))],
            field(8, skip(1)),
        ),
        ahead(field(9, lit(b"!"))),
        not(field(10, lit(b"?"))),
        also(field(11, skip(1))),
        at(0, 1, field(15, skip(1))),
        field(12, field(13, lit(b"!"))),
        call(1, []),
        end(),
    ]);
    let mut plan = rules(vec![(0, 0, field(0, inner)), (0, 0, field(14, seq([])))]);
    plan.fields = (0..16).map(|field| format!("f{field}")).collect();
    let expected = seq([
        digits(),
        choice([lit(b"a"), lit(b"b")]),
        many(lit(b",")),
        times(2, lit(b"z")),
        sub(2, skip(2)),
        switch_or(peek(0), [case(i64::from(b'x'), skip(1))], skip(1)),
        ahead(lit(b"!")),
        not(lit(b"?")),
        also(skip(1)),
        at(0, 1, skip(1)),
        lit(b"!"),
        call(1, []),
        end(),
    ]);
    let bare = plan.bare();
    assert_eq!(bare.rules[0].body, expected);
    assert_eq!(bare.rules[1].body, seq([]));
    assert!(bare.fields.is_empty());
    assert_eq!(bare.check(), Ok(()));
    // Rules keep their name, their slots and what they give back.
    let mut given = gives(rules(vec![(0, 3, field(0, skip(1)))]), 0, [slot(2)]);
    given.rules[0].name = "r".into();
    let mut kept = given.clone();
    kept.rules[0].body = skip(1);
    kept.fields.clear();
    assert_eq!(given.bare(), kept);

    // Both ways through the choices, then inputs that do not match.
    // Where each stops and how many fields it records.
    type Found = Option<(usize, usize)>;
    let inputs: [(&[u8], Found); 6] = [
        (b"12a,,zzyyx!", Some((11, 14))),
        (b"7bzzqqw!", Some((8, 12))),
        (b"12a,,zzyyx?", None),
        (b"12a,,zzyyx!!", None),
        (b"12c", None),
        (b"", None),
    ];
    for (input, found) in inputs {
        let with = run(&plan, input).unwrap();
        let fields = with.map(|parsed| (parsed.end, parsed.spans.len()));
        assert_eq!(fields, found, "{input:?}");
        let without = run(&bare, input).unwrap();
        let bare = without.map(|parsed| (parsed.end, parsed.spans.len()));
        assert_eq!(bare, found.map(|(end, _)| (end, 0)), "{input:?}");
    }
}

#[test]
fn spans_come_parents_first() {
    let plan = one(field(
        A,
        seq([lit(b"("), field(B, bytes(digit())), field(B, lit(b")"))]),
    ));
    assert_eq!(spans(&plan, b"(12)"), [(A, 0, 4), (B, 1, 3), (B, 3, 4)]);
}

#[test]
fn a_call_passes_arguments_and_starts_the_other_slots_at_zero() {
    // Rule 1 matches `n` digits then calls itself with `n - 1`.
    let plan = rules(vec![
        (0, 1, seq([set(0, 9), call(1, [num(3)]), end()])),
        (
            1,
            2,
            seq([
                check(slot(1).is(0)),
                set(1, 7),
                field(A, times(slot(0), byte(digit()))),
                choice([
                    seq([check(slot(0).above(1)), call(1, [slot(0) - 1])]),
                    seq([]),
                ]),
            ]),
        ),
    ]);
    assert_eq!(spans(&plan, b"123456"), [(A, 0, 3), (A, 3, 5), (A, 5, 6)]);
    // The last call fails after recording a span: the choice drops it.
    assert_eq!(spans(&plan, b"12345"), [(A, 0, 3), (A, 3, 5)]);
    assert_eq!(stop(&plan, b"1234"), None);
}

#[test]
fn nesting_too_deep_at_run_time_is_an_error() {
    // Rule 1 calls itself `n` more times. Its call is the third operation
    // down (choice, seq, call), so each call adds three to the depth, and
    // the call in rule 0 stands at depth 1.
    let nest = |calls: i64| {
        rules(vec![
            (0, 0, call(1, [num(calls)])),
            (
                1,
                1,
                choice([
                    seq([check(slot(0).above(0)), call(1, [slot(0) - 1])]),
                    seq([]),
                ]),
            ),
        ])
    };
    assert_eq!(nest(0).rules[1].body.nesting(), 3);
    // A call at depth d is allowed while d + 3 stays within the bound, and
    // the calls stand at depths 1, 4, 7, ...
    let deepest = (MAX_DEPTH as i64 - 3 - 1) / 3;
    assert_eq!(stop(&nest(deepest), b""), Some(0));
    assert_eq!(run(&nest(deepest + 1), b""), Err(Error::TooDeep));
    // A rule that calls itself without moving never ends by itself.
    assert_eq!(run(&one(call(0, [])), b"abc"), Err(Error::TooDeep));
    assert_eq!(
        Error::TooDeep.to_string(),
        "operations nested more than 1024 deep"
    );
    // The error is not a failure: nothing that catches failures hides it.
    let forever = || (0, 0, call(1, []));
    assert_eq!(
        run(
            &rules(vec![(0, 0, choice([call(1, []), seq([])])), forever()]),
            b""
        ),
        Err(Error::TooDeep)
    );
    assert_eq!(
        run(&rules(vec![(0, 0, not(call(1, []))), forever()]), b""),
        Err(Error::TooDeep)
    );
    assert_eq!(
        run(&rules(vec![(0, 0, many(call(1, []))), forever()]), b""),
        Err(Error::TooDeep)
    );
    assert_eq!(
        run(&rules(vec![(0, 0, ahead(call(1, []))), forever()]), b""),
        Err(Error::TooDeep)
    );
}

#[test]
fn a_call_is_refused_for_the_depth_its_rule_could_reach() {
    // Rule 2 matches at once, but holds operations nested 30 deep that no
    // input reaches. Rule 1 climbs, then calls it.
    let unreached = (2..30).fold(fail(), |op, _| seq([op]));
    let shallow = choice([seq([]), unreached]);
    assert_eq!(shallow.nesting(), 30);
    let climb = |calls: i64| {
        rules(vec![
            (0, 0, call(1, [num(calls)])),
            (
                1,
                1,
                choice([
                    seq([check(slot(0).above(0)), call(1, [slot(0) - 1])]),
                    call(2, []),
                ]),
            ),
            (0, 0, shallow.clone()),
        ])
    };
    // After `calls` rounds rule 1 stands called at depth 1 + 3 * calls; its
    // call to rule 2 is two operations down.
    let deepest = (MAX_DEPTH as i64 - 30 - 3) / 3;
    assert_eq!(stop(&climb(deepest), b""), Some(0));
    assert_eq!(run(&climb(deepest + 1), b""), Err(Error::TooDeep));
}

#[test]
fn a_plan_that_points_nowhere_is_refused() {
    let refused = |plan: Plan| match run(&plan, b"") {
        Err(Error::Plan(error)) => error.to_string(),
        other => panic!("accepted: {other:?}"),
    };
    assert_eq!(
        refused(Plan {
            rules: Vec::new(),
            fields: Vec::new()
        }),
        "rule 0: a plan needs at least one rule"
    );
    assert_eq!(
        refused(rules(vec![(1, 1, seq([]))])),
        "rule 0: the first rule takes no argument"
    );
    assert_eq!(
        refused(rules(vec![(0, MAX_SLOTS + 1, seq([]))])),
        "rule 0: 257 slots, at most 256"
    );
    let full = rules(vec![(0, MAX_SLOTS, set(MAX_SLOTS - 1, 7))]);
    assert_eq!(stop(&full, b""), Some(0));
    assert_eq!(
        refused(rules(vec![(0, 0, seq([])), (2, 1, seq([]))])),
        "rule 1: more parameters than slots"
    );
    assert_eq!(refused(one(set(4, 0))), "rule 0: slot 4 of 4");
    assert_eq!(refused(one(keep(Prim::U8, 4))), "rule 0: slot 4 of 4");
    assert_eq!(refused(one(skip(slot(4)))), "rule 0: slot 4 of 4");
    assert_eq!(refused(one(at(slot(4), 0, seq([])))), "rule 0: slot 4 of 4");
    assert_eq!(refused(one(at(0, slot(5), seq([])))), "rule 0: slot 5 of 4");
    assert_eq!(refused(one(at(0, 0, set(6, 0)))), "rule 0: slot 6 of 4");
    assert_eq!(
        refused(one(check(slot(0) + slot(9)))),
        "rule 0: slot 9 of 4"
    );
    assert_eq!(refused(one(call(1, []))), "rule 0: call to rule 1 of 1");
    // What a rule gives back, and the places a call has for it.
    let giving = |gives: Vec<Num>, into: Vec<Option<usize>>| {
        let mut plan = rules(vec![(0, 2, call_into(1, [], into)), (0, 1, seq([]))]);
        plan.rules[1].gives = gives;
        plan
    };
    assert_eq!(giving(vec![slot(0)], vec![Some(1)]).check(), Ok(()));
    let most = giving(vec![num(1); MAX_SLOTS], vec![None; MAX_SLOTS]);
    assert_eq!(most.check(), Ok(()));
    assert_eq!(
        refused(giving(
            vec![num(1); MAX_SLOTS + 1],
            vec![None; MAX_SLOTS + 1]
        )),
        "rule 1: gives 257 numbers, at most 256"
    );
    assert_eq!(
        refused(giving(vec![num(1)], vec![])),
        "rule 0: rule 1 gives 1 numbers, the call has places for 0"
    );
    assert_eq!(
        refused(giving(vec![], vec![None])),
        "rule 0: rule 1 gives 0 numbers, the call has places for 1"
    );
    assert_eq!(
        refused(giving(vec![num(1)], vec![Some(2)])),
        "rule 0: slot 2 of 2"
    );
    assert_eq!(
        refused(giving(vec![slot(1)], vec![None])),
        "rule 1: slot 1 of 1"
    );
    assert_eq!(
        refused(rules(vec![(0, 0, call(1, [])), (1, 1, seq([]))])),
        "rule 0: rule 1 called with 0 arguments, takes 1"
    );
    assert_eq!(
        refused(one(call(0, [slot(7)]))),
        "rule 0: rule 0 called with 1 arguments, takes 0"
    );
    assert_eq!(
        refused(rules(vec![(0, 2, call(1, [slot(2)])), (1, 1, seq([]))])),
        "rule 0: slot 2 of 2"
    );
    assert_eq!(refused(one(field(2, seq([])))), "rule 0: field 2 of 2");
    assert_eq!(
        refused(one(switch(num(0), [cases(2, 1, seq([]))]))),
        "rule 0: case from 2 to 1"
    );
    assert_eq!(refused(one(switch(slot(5), []))), "rule 0: slot 5 of 4");
    assert_eq!(
        refused(one(switch_or(num(0), [], set(5, 0)))),
        "rule 0: slot 5 of 4"
    );
    assert_eq!(refused(one(times(slot(5), seq([])))), "rule 0: slot 5 of 4");
    assert_eq!(refused(one(sub(num(0), set(5, 0)))), "rule 0: slot 5 of 4");
    assert_eq!(
        refused(one(many(not(ahead(choice([set(5, 0)])))))),
        "rule 0: slot 5 of 4"
    );
}

#[test]
fn nesting_has_a_bound() {
    let nested = |depth: usize| (1..depth).fold(seq([]), |op, _| seq([op]));
    assert!(one(nested(MAX_NESTING)).check().is_ok());
    let error = one(nested(MAX_NESTING + 1)).check().unwrap_err();
    assert_eq!(error.to_string(), "rule 0: nested more than 256 deep");
    // The bound holds through every operation that contains another.
    type Wrap = fn(Op) -> Op;
    let wrappers: [(&str, Wrap); 12] = [
        ("seq", |op| seq([op])),
        ("choice", |op| choice([op])),
        ("many", many),
        ("times", |op| times(num(1), op)),
        ("sub", |op| sub(num(0), op)),
        ("case", |op| switch(num(0), [case(0, op)])),
        ("default", |op| switch_or(num(0), [], op)),
        ("ahead", ahead),
        ("not", not),
        ("also", also),
        ("at", |op| at(0, 0, op)),
        ("field", |op| field(A, op)),
    ];
    for (name, wrap) in wrappers {
        let nested = |depth: usize| (1..depth).fold(seq([]), |op, _| wrap(op));
        assert_eq!(nested(MAX_NESTING).nesting(), MAX_NESTING, "{name}");
        assert_eq!(one(nested(MAX_NESTING)).check(), Ok(()), "{name}");
        assert!(one(nested(MAX_NESTING + 1)).check().is_err(), "{name}");
    }
    // Numbers count from the operation that holds them, on both sides.
    let left = |depth: usize| (2..depth).fold(num(1), |value, _| value + 1);
    let right = |depth: usize| (2..depth).fold(num(1), |value, _| num(1) + value);
    for sum in [left, right] {
        assert_eq!(one(check(sum(MAX_NESTING))).check(), Ok(()));
        assert!(one(check(sum(MAX_NESTING + 1))).check().is_err());
        assert!(one(seq([check(sum(MAX_NESTING))])).check().is_err());
        // A number given back counts as one held by an operation.
        assert_eq!(gives(one(seq([])), 0, [sum(MAX_NESTING)]).check(), Ok(()));
        assert!(
            gives(one(seq([])), 0, [sum(MAX_NESTING + 1)])
                .check()
                .is_err()
        );
    }
    // The depth of an operation is that of its deepest part, wherever it is.
    let three = || seq([seq([fail()])]);
    assert_eq!(three().nesting(), 3);
    assert_eq!(
        switch(num(0), [case(0, three()), case(1, fail())]).nesting(),
        4
    );
    assert_eq!(switch_or(num(0), [case(0, fail())], three()).nesting(), 4);
    assert_eq!(choice([fail(), three()]).nesting(), 4);
    assert_eq!(
        many(not(ahead(field(A, times(num(1), three()))))).nesting(),
        8
    );
    // Far deeper than the bound: refused before anything recurses over it at run time.
    assert!(run(&one(nested(5_000)), b"").is_err());
}

#[test]
fn byte_sets_hold_what_they_were_given() {
    let set = ByteSet::span(b'a', b'c')
        .and_bytes(b"xz")
        .and_span(0xfe, 0xff);
    for byte in 0..=255u8 {
        let expected = matches!(byte, b'a'..=b'c' | b'x' | b'z' | 0xfe..=0xff);
        assert_eq!(set.has(byte), expected, "{byte}");
        assert_eq!(set.inverted().has(byte), !expected, "{byte}");
        assert_eq!(set.table()[byte as usize], u8::from(expected));
    }
    assert_eq!(set.len(), 7);
    assert_eq!(format!("{set:?}"), "[61-63 78 7a fe-ff]");
    assert_eq!(format!("{:?}", ByteSet::of(&[0x00, 0xff])), "[00 ff]");
    assert_eq!(format!("{:?}", ByteSet::of(&[0x00, 0x01])), "[00-01]");
    assert_eq!(format!("{:?}", ByteSet::EMPTY), "[]");
    assert_eq!(format!("{:?}", ByteSet::EMPTY.inverted()), "[00-ff]");
    assert!(ByteSet::EMPTY.is_empty() && !set.is_empty());
    assert_eq!(ByteSet::EMPTY.inverted().len(), 256);
    assert_eq!(ByteSet::span(3, 9).as_span(), Some((3, 9)));
    assert_eq!(ByteSet::of(&[7]).as_span(), Some((7, 7)));
    assert_eq!(ByteSet::EMPTY.inverted().as_span(), Some((0, 255)));
    assert_eq!(ByteSet::EMPTY.as_span(), None);
    assert_eq!(set.as_span(), None);
    assert_eq!(ByteSet::of(&[1, 3]).as_span(), None);
}

/// The plan that uses the most stack: a rule nested as deep as the check
/// allows that calls itself until the bound on depth stops it.
fn deepest_plan(calls: i64) -> Plan {
    // The numbers of the call nest two deeper than the call itself.
    let again = choice([
        seq([check(slot(0).above(0)), call(1, [slot(0) - 1])]),
        seq([]),
    ]);
    let body = (5..MAX_NESTING).fold(again, |op, _| seq([op]));
    rules(vec![(0, 0, call(1, [num(calls)])), (1, 1, body)])
}

#[test]
fn the_deepest_plan_runs_in_the_stack_of_an_ordinary_thread() {
    let per_call = MAX_NESTING - 2;
    let calls = ((MAX_DEPTH - 1 - per_call) / per_call) as i64;
    let plan = deepest_plan(calls);
    assert_eq!(plan.check(), Ok(()));
    assert_eq!(plan.rules[1].body.nesting(), per_call);
    assert_eq!(run(&deepest_plan(calls + 1), b""), Err(Error::TooDeep));
    // 2 MiB is what Rust gives a thread by default. TRAME_TEST_STACK, in
    // bytes, is there to measure how much is really needed.
    let stack = std::env::var("TRAME_TEST_STACK")
        .ok()
        .and_then(|size| size.parse().ok())
        .unwrap_or(2 << 20);
    let thread = std::thread::Builder::new().stack_size(stack);
    let result = thread
        .spawn(move || run(&plan, b""))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(result.unwrap().map(|parsed| parsed.end), Some(0));
}

/// A call and nothing around it takes the most stack for one level.
#[test]
fn calls_alone_are_refused_for_their_depth_in_the_stack_of_an_ordinary_thread() {
    let stack = std::env::var("TRAME_TEST_STACK")
        .ok()
        .and_then(|size| size.parse().ok())
        .unwrap_or(2 << 20);
    let forever = one(call(0, []));
    let thread = std::thread::Builder::new().stack_size(stack);
    let answers = thread
        .spawn(move || (run(&forever, b""), run_explained(&forever, b"").0))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(answers, (Err(Error::TooDeep), Err(Error::TooDeep)));
}

// Where a run stopped.

/// Where a run that does not match stopped.
fn stopped(plan: &Plan, input: &[u8]) -> Stopped {
    let (answer, stopped) = run_explained(plan, input);
    assert_eq!(answer, Ok(None), "{input:?}");
    stopped.expect("no place told")
}

/// The one failure told, as its place and itself.
fn told(plan: &Plan, input: &[u8]) -> (usize, Try) {
    let mut stopped = stopped(plan, input);
    assert_eq!(stopped.tries.len(), 1, "{:?}", stopped.tries);
    (stopped.at, stopped.tries.remove(0))
}

/// The place and the reason of the one failure told.
fn why(plan: &Plan, input: &[u8]) -> (usize, Reason) {
    let (at, one) = told(plan, input);
    (at, one.why)
}

fn short(wanted: u64, left: u64) -> Reason {
    Reason::Short { wanted, left }
}

fn outside(pos: i64, end: i64, field: Option<u32>) -> Reason {
    Reason::Outside { pos, end, field }
}

fn step(field: u32, nth: usize) -> Step {
    Step { field, nth }
}

#[test]
fn each_reason_is_told_where_the_operation_stands() {
    let after = |op: Op| one(seq([lit(b"."), op]));
    let not_bytes = |bytes: &[u8]| Reason::NotBytes(bytes.to_vec());
    let digits = |min| after(Op::Run { set: digit(), min });
    let cases: [(Plan, &[u8], usize, Reason); 22] = [
        (after(lit(b"ab")), b".ax", 1, not_bytes(b"ab")),
        (after(lit(b"ab")), b".x", 1, not_bytes(b"ab")),
        // What there is of the constant is right: the input ends.
        (after(lit(b"ab")), b".a", 1, short(2, 1)),
        (after(byte(digit())), b".x", 1, Reason::NotInSet(digit())),
        (after(byte(digit())), b".", 1, short(1, 0)),
        // A run is stopped by a byte, told where it is, or by the end.
        (digits(3), b".12x", 3, Reason::NotInSet(digit())),
        (digits(3), b".12", 1, short(3, 2)),
        (after(prim(Prim::U32Le)), b".123", 1, short(4, 3)),
        (after(skip(3)), b".12", 1, short(3, 2)),
        (after(skip(-1)), b".12", 1, Reason::BadLength(-1)),
        (
            after(times(3, lit(b"1"))),
            b".11",
            1,
            Reason::Rounds { rounds: 3, left: 2 },
        ),
        (after(sub(2, lit(b"1"))), b".1", 1, short(2, 1)),
        // A view that is not used up: where the body stopped.
        (after(sub(3, lit(b"1"))), b".1xx", 2, Reason::Left(2)),
        (after(end()), b".xy", 1, Reason::Left(2)),
        (after(check(0)), b".x", 1, Reason::Check),
        (after(choice([])), b".x", 1, Reason::Check),
        (
            after(switch(7, [case(1, seq([]))])),
            b".x",
            1,
            Reason::NoCase(7),
        ),
        (after(many1(seq([]))), b".x", 1, Reason::Stuck),
        (after(at(3, 9, seq([]))), b".12", 1, outside(3, 9, None)),
        (after(at(-1, 2, seq([]))), b".12", 1, outside(-1, 2, None)),
        (after(at(2, 1, skip(1))), b".12", 1, outside(2, 1, None)),
        (after(not(lit(b"x"))), b".x", 1, Reason::Excluded),
    ];
    for (plan, input, at, reason) in cases {
        assert_eq!(why(&plan, input), (at, reason), "{plan:?} on {input:?}");
    }
}

#[test]
fn what_is_outside_the_input_is_named_by_the_first_field_read_there() {
    let named = |body: Op| why(&one(at(5, 6, body)), b"a").1;
    let cases = [
        (field(B, skip(1)), Some(B)),
        (
            seq([set(0, 1), field(B, skip(1)), field(A, skip(1))]),
            Some(B),
        ),
        (seq([seq([]), seq([field(A, skip(1))])]), Some(A)),
        (also(field(B, skip(1))), Some(B)),
        // A field that may not be read is not named.
        (choice([field(B, skip(1))]), None),
        (skip(1), None),
    ];
    for (body, field) in cases {
        assert_eq!(named(body.clone()), outside(5, 6, field), "{body:?}");
    }
}

#[test]
fn a_run_that_matches_or_gives_up_has_no_place_to_tell() {
    let plan = one(lit(b"a"));
    let (answer, stopped) = run_explained(&plan, b"ab");
    assert_eq!(answer.unwrap().unwrap().end, 1);
    assert_eq!(stopped, None);
    for plan in [one(call(0, [])), one(call(3, []))] {
        let (answer, stopped) = run_explained(&plan, b"a");
        assert_eq!(answer, run(&plan, b"a"));
        assert!(answer.is_err());
        assert_eq!(stopped, None);
    }
}

#[test]
fn the_furthest_of_the_failures_met_is_told() {
    let abc = one(choice([
        seq([lit(b"a"), lit(b"x")]),
        seq([lit(b"ab"), lit(b"y")]),
        lit(b"z"),
    ]));
    assert_eq!(why(&abc, b"abq"), (2, Reason::NotBytes(b"y".to_vec())));
    // All those at the same place, each once, in the order met.
    let same = one(choice([lit(b"x"), lit(b"y"), lit(b"x")]));
    let stopped_at = stopped(&same, b"q");
    let reasons: Vec<_> = stopped_at.tries.iter().map(|one| &one.why).collect();
    assert_eq!(stopped_at.at, 0);
    assert_eq!(
        reasons,
        [
            &Reason::NotBytes(b"x".to_vec()),
            &Reason::NotBytes(b"y".to_vec())
        ]
    );
    // A bounded number of them.
    let many_ways = |count: u8| {
        let ways: Vec<Op> = (0..count).map(|byte| lit(&[byte])).collect();
        stopped(&one(choice(ways)), b"q").tries.len()
    };
    assert_eq!(many_ways(TRIES as u8), TRIES);
    assert_eq!(many_ways(TRIES as u8 + 3), TRIES);
    // One further on takes the place of all of them.
    let mut ways: Vec<Op> = (0..12).map(|byte| lit(&[byte])).collect();
    ways.push(seq([lit(b"q"), lit(b"r")]));
    assert_eq!(why(&one(choice(ways)), b"qq").0, 1);
    // What failed in a repetition that went on is told when nothing went
    // further.
    let repeated = one(seq([many(seq([lit(b"ab"), lit(b"c")])), end()]));
    assert_eq!(
        why(&repeated, b"abcabx"),
        (5, Reason::NotBytes(b"c".to_vec()))
    );
}

#[test]
fn a_repetition_that_does_not_move_is_said_to() {
    let plan = one(seq([lit(b"a"), many(seq([])), end()]));
    let stopped = stopped(&plan, b"abc");
    let reasons: Vec<_> = stopped.tries.iter().map(|one| one.why.clone()).collect();
    assert_eq!(stopped.at, 1);
    assert_eq!(reasons, [Reason::Stuck, Reason::Left(2)]);
    // One that matches nothing and fails is not stuck.
    let plan = one(seq([many(lit(b"a")), end()]));
    assert_eq!(
        stopped_reasons(&plan, b"ab"),
        [Reason::NotBytes(b"a".to_vec()), Reason::Left(1)]
    );
}

fn stopped_reasons(plan: &Plan, input: &[u8]) -> Vec<Reason> {
    let tries = stopped(plan, input).tries;
    tries.into_iter().map(|one| one.why).collect()
}

#[test]
fn what_fails_under_not_does_not_count_and_under_ahead_does() {
    // Not matches because its body fails far on: that is not a failure.
    let plan = one(seq([
        not(seq([lit(b"aaa"), lit(b"b")])),
        lit(b"a"),
        lit(b"x"),
    ]));
    assert_eq!(why(&plan, b"aaaa"), (1, Reason::NotBytes(b"x".to_vec())));
    // Nor what is under a Not inside it.
    let plan = one(seq([not(not(seq([lit(b"aa"), lit(b"b")]))), end()]));
    assert_eq!(why(&plan, b"aaaa"), (0, Reason::Excluded));
    // What fails under Ahead and Also counts where it is.
    for looking in [ahead, also] {
        let looked = looking(seq([lit(b"aaa"), lit(b"b")]));
        let plan = one(choice([looked, lit(b"x")]));
        assert_eq!(why(&plan, b"aaaa"), (3, Reason::NotBytes(b"b".to_vec())));
    }
}

#[test]
fn what_fails_where_an_at_reads_is_told_for_what_it_is() {
    let not_bytes = |bytes: &[u8]| Reason::NotBytes(bytes.to_vec());
    // An At that fails, near the start: told though the run went further.
    let plan = one(seq([
        choice([seq([lit(b"abc"), lit(b"x")]), lit(b"abc")]),
        at(1, 6, lit(b"q")),
    ]));
    assert_eq!(why(&plan, b"abcdef"), (1, not_bytes(b"q")));
    // And nothing met after it takes its place, however far.
    let plan = one(seq([
        choice([at(1, 6, lit(b"q")), lit(b"abcd")]),
        lit(b"z"),
    ]));
    assert_eq!(why(&plan, b"abcdef"), (1, not_bytes(b"q")));
    // Two that fail: the further of the two, and both at one place.
    let both = |second: i64| one(choice([at(2, 6, lit(b"q")), at(second, 6, lit(b"r"))]));
    assert_eq!(why(&both(4), b"abcdef"), (4, not_bytes(b"r")));
    assert_eq!(why(&both(1), b"abcdef"), (2, not_bytes(b"q")));
    assert_eq!(stopped_reasons(&both(2), b"abcdef").len(), 2);
    // What was caught in an At that matched is forgotten, however far.
    let far = choice([lit(b"q"), seq([])]);
    let plan = one(seq([at(5, 6, far), lit(b"z")]));
    assert_eq!(why(&plan, b"abcdef"), (0, not_bytes(b"z")));
    // At in At.
    let plan = one(at(3, 6, seq([at(1, 6, lit(b"q")), lit(b"d")])));
    assert_eq!(why(&plan, b"abcdef"), (1, not_bytes(b"q")));
}

#[test]
fn the_fields_being_read_are_told_outermost_first() {
    // A field holding a repeated field of pairs.
    let pair = field(2, seq([field(0, lit(b"k")), field(1, byte(digit()))]));
    let body = field(
        3,
        seq([field(0, lit(b"[")), field(4, seq([many(pair), end()]))]),
    );
    let mut plan = one(body);
    plan.fields = ["kind", "value", "pair", "top", "pairs"]
        .map(String::from)
        .to_vec();
    let (at, one_try) = told(&plan, b"[k1k2kx");
    assert_eq!(at, 6);
    assert_eq!(
        one_try,
        Try {
            fields: vec![step(3, 0), step(4, 1), step(2, 2), step(1, 1)],
            after: None,
            why: Reason::NotInSet(digit()),
        }
    );
    // Between two fields: the one read before.
    let checked = one(field(
        0,
        seq([field(1, lit(b"a")), field(1, lit(b"b")), check(0)]),
    ));
    let (at, one_try) = told(&checked, b"ab");
    assert_eq!(at, 2);
    assert_eq!(one_try.fields, [step(0, 0)]);
    assert_eq!(one_try.after, Some(step(1, 1)));
    // A field of what was given up, or only looked at, is not counted.
    let given_up = [
        choice([seq([field(1, lit(b"a")), lit(b"x")]), seq([])]),
        ahead(field(1, lit(b"a"))),
        many(seq([field(1, lit(b"a")), lit(b"x")])),
        many(field(1, seq([]))),
        choice([not(field(1, lit(b"a"))), seq([])]),
        not(seq([field(1, lit(b"a")), lit(b"x")])),
    ];
    for tried in given_up {
        let plan = one(seq([tried.clone(), check(0)]));
        let stopped = stopped(&plan, b"a");
        let checks = stopped.tries.iter().filter(|one| one.why == Reason::Check);
        let afters: Vec<_> = checks.map(|one| one.after).collect();
        // Told unless something went further on.
        assert!(afters.iter().all(Option::is_none), "{tried:?}: {afters:?}");
    }
    let plan = one(seq([ahead(field(1, lit(b"a"))), field(0, check(0))]));
    assert_eq!(told(&plan, b"a").1.fields, [step(0, 0)]);
}

#[test]
fn what_a_run_gives_says_the_way_to_a_field_and_which_was_last() {
    let pair = field(2, seq([field(0, lit(b"k")), field(1, byte(digit()))]));
    let mut plan = one(seq([field(4, many(pair)), at(0, 9, field(1, skip(2)))]));
    plan.fields = vec!["f".into(); 5];
    let parsed = run(&plan, b"k1k2.....").unwrap().unwrap();
    assert_eq!(parsed.end, 4);
    assert_eq!(parsed.path(0), [step(4, 0)]);
    assert_eq!(parsed.path(3), [step(4, 0), step(2, 0), step(1, 1)]);
    assert_eq!(parsed.path(4), [step(4, 0), step(2, 1)]);
    assert_eq!(parsed.path(6), [step(4, 0), step(2, 1), step(1, 1)]);
    assert_eq!(parsed.path(7), [step(1, 1)]);
    assert_eq!(parsed.path(8), []);
    assert_eq!(parsed.last(), Some(6));
    // What is read further on by position does not count, what ends at the
    // same place does, the last in the list first.
    let far = one(seq([field(0, lit(b"ab")), at(4, 6, field(1, skip(2)))]));
    assert_eq!(run(&far, b"abcdef").unwrap().unwrap().last(), Some(0));
    let near = one(seq([field(0, lit(b"ab")), at(0, 2, field(1, skip(2)))]));
    assert_eq!(run(&near, b"ab").unwrap().unwrap().last(), Some(1));
    // The furthest end, not the last in the list.
    assert_eq!(
        run(
            &one(seq([field(0, lit(b"ab")), at(0, 2, field(1, skip(1)))])),
            b"ab"
        )
        .unwrap()
        .unwrap()
        .last(),
        Some(0)
    );
    assert_eq!(run(&one(seq([])), b"").unwrap().unwrap().last(), None);
}

#[test]
fn the_deepest_plan_is_explained_in_the_stack_of_an_ordinary_thread() {
    let per_call = MAX_NESTING - 2;
    let calls = ((MAX_DEPTH - 1 - per_call) / per_call) as i64;
    let plan = deepest_plan(calls);
    let thread = std::thread::Builder::new().stack_size(2 << 20);
    let (answer, _) = thread
        .spawn(move || run_explained(&plan, b""))
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(answer.unwrap().map(|parsed| parsed.end), Some(0));
}

/// How many operations there are in one, itself included.
fn size(op: &Op) -> usize {
    let all = |items: &[Op]| items.iter().map(size).sum::<usize>();
    1 + match op {
        Op::Seq(items) | Op::Choice(items) => all(items),
        Op::Many { body, .. } | Op::Times { body, .. } | Op::Sub { body, .. } => size(body),
        Op::Ahead(body) | Op::Not(body) | Op::Also(body) => size(body),
        Op::Field { body, .. } | Op::At { body, .. } => size(body),
        Op::Decode { body, .. } => size(body),
        Op::Switch { cases, default, .. } => {
            let cases = cases.iter().map(|case| size(&case.body)).sum::<usize>();
            cases + default.as_deref().map_or(0, size)
        }
        _ => 0,
    }
}

/// The explaining run answers as the plain one, and tells a place exactly
/// when the input does not match.
fn agrees(plan: &Plan, input: &[u8]) -> Option<usize> {
    let (plain, work, steps) = run_bounded(plan, input, most_steps(input.len()));
    // The steps bound the rest of the work.
    let largest = plan.rules.iter().map(|rule| size(&rule.body)).max();
    assert!(work.ops <= steps * largest.unwrap() as u64, "{plan:?}");
    assert!(work.bytes < RUN_STEP * (steps + work.ops), "{plan:?}");
    if let (Ok(Some(parsed)), true) = (&plain, plan.moves()[0]) {
        assert!(parsed.end > 0, "{plan:?} on {input:?}");
    }
    let (answer, stopped) = run_explained(plan, input);
    assert_eq!(answer, plain, "{plan:?} on {input:?}");
    assert_eq!(
        stopped.is_some(),
        plain == Ok(None),
        "{plan:?} on {input:?}"
    );
    let stopped = stopped?;
    // In the input, or in the stream that is told with it.
    let (first, last) = match &stopped.stream {
        None => (0, input.len()),
        Some(stream) => {
            let start = stream.start as usize;
            assert!(start > input.len(), "{plan:?} on {input:?}");
            (start, start + stream.bytes.len())
        }
    };
    let within = first <= stopped.at && stopped.at <= last;
    assert!(within, "{plan:?} on {input:?}");
    let count = stopped.tries.len();
    assert!((1..=TRIES).contains(&count), "{plan:?} on {input:?}");
    for one in &stopped.tries {
        let mut steps = one.fields.iter().chain(&one.after);
        assert!(steps.all(|step| (step.field as usize) < plan.fields.len()));
    }
    Some(stopped.at)
}

#[test]
fn the_explaining_run_answers_as_the_plain_one_on_known_plans() {
    let sample = |name: &str| {
        std::fs::read(format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
    };
    let plans = [
        known::png(),
        known::riff(),
        known::jpeg(),
        known::base64(),
        known::json(),
        known::yaml(),
        known::zip(),
        known::ascii_lines(),
    ];
    let samples = [
        "tiny.png",
        "tiny.wav",
        "tiny.jpg",
        "tiny.png.b64",
        "sample.json",
        "compact.json",
        "sample.yaml",
        "tiny.zip",
    ];
    let mut told = 0;
    for name in samples {
        let input = sample(name);
        for plan in &plans {
            told += usize::from(agrees(plan, &input).is_some());
            // The file cut short, and with one byte changed, here and there.
            for place in (0..input.len()).step_by(input.len() / 40 + 1) {
                told += usize::from(agrees(plan, &input[..place]).is_some());
                let mut changed = input.clone();
                changed[place] ^= 0x55;
                told += usize::from(agrees(plan, &changed).is_some());
            }
        }
    }
    assert!(told > 1000, "{told}");
}

/// xorshift64*, from a fixed seed: the plans drawn are the same every time.
struct Draw(u64);

impl Draw {
    fn below(&mut self, bound: u64) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11) % bound
    }

    fn number(&mut self) -> Num {
        match self.below(6) {
            0 => slot(self.below(2) as usize),
            1 => num(self.below(3) as i64) - num(self.below(2) as i64),
            2 => peek(0) - num(i64::from(b'a')),
            3 => Num::Left,
            4 => Num::Pos,
            _ => num(self.below(4) as i64),
        }
    }

    /// An operation of rule `rule` of `rules`: it calls later rules only,
    /// so a run ends.
    fn op(&mut self, depth: usize, rule: usize, rules: usize) -> Op {
        let kinds = if depth == 0 { 9 } else { 23 };
        let next = |draw: &mut Draw| draw.op(depth - 1, rule, rules);
        match self.below(kinds) {
            0 => lit([&b"a"[..], b"b", b"ab", b"aa"][self.below(4) as usize]),
            1 => byte(ByteSet::of(b"a0")),
            2 => Op::Run {
                set: ByteSet::of(b"a"),
                min: self.below(3) as u32,
            },
            3 => keep(Prim::U8, self.below(2) as usize),
            4 => skip(self.number()),
            5 => set(self.below(2) as usize, self.number()),
            6 => check(self.number()),
            7 => end(),
            8 => prim(Prim::U16Le),
            9 => seq([next(self), next(self), next(self)]),
            10 => seq([next(self), next(self)]),
            11 => choice([next(self), next(self)]),
            12 => many(next(self)),
            13 => times(self.number(), next(self)),
            14 => sub(self.number(), next(self)),
            15 => switch(self.number(), [case(0, next(self)), case(1, next(self))]),
            16 => ahead(next(self)),
            17 => not(next(self)),
            18 => also(next(self)),
            19 => at(self.number(), self.number(), next(self)),
            20 => field(self.below(2) as u32, next(self)),
            21 => {
                let decoder = match self.below(4) {
                    0 => Decoder::Xor(self.number()),
                    1 => Decoder::Rotate(self.number()),
                    2 => Decoder::Codec(Codec::Hex),
                    _ => Decoder::XorAt {
                        pos: self.number(),
                        len: self.number(),
                    },
                };
                decode(decoder, next(self))
            }
            _ if rule + 1 < rules => {
                let to = rule + 1 + self.below((rules - rule - 1) as u64) as usize;
                call(to, [])
            }
            _ => opt(next(self)),
        }
    }
}

#[test]
fn the_explaining_run_answers_as_the_plain_one_on_plans_drawn_at_random() {
    let mut draw = Draw(0x0074_7261_6d65);
    let (mut matched, mut missed) = (0, 0);
    for _ in 0..4000 {
        let count = 1 + draw.below(3) as usize;
        let plan = rules(
            (0..count)
                .map(|rule| (0, 2, draw.op(3, rule, count)))
                .collect(),
        );
        assert_eq!(plan.check(), Ok(()));
        for _ in 0..8 {
            let input: Vec<u8> = (0..draw.below(7))
                .map(|_| b"aab0\x01"[draw.below(5) as usize])
                .collect();
            match agrees(&plan, &input) {
                Some(_) => missed += 1,
                None => matched += 1,
            }
        }
    }
    assert!(matched > 3000 && missed > 3000, "{matched} {missed}");
}
