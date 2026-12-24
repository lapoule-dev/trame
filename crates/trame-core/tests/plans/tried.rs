//! `Op::Tried`: what a file can do without, and the bounds of a run.

use trame_core::found::Found;
use trame_core::plan::build::*;
use trame_core::plan::{
    Bound, Broken, Codec, Decoder, Error, Functions, Left, MAX_DEPTH, NotRead, Num, Op, Parsed,
    Plan, Reader, Ready, Rule, most_decoded, most_steps, run, run_bounded, run_explained, run_with,
};

/// The fields of these tests: something, then a mark for each bound.
const FIELDS: [&str; 6] = ["a", "b", "depth", "steps", "decoded", "reader"];
const MARKS: [u32; 4] = [2, 3, 4, 5];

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

fn one(slots: usize, body: Op) -> Plan {
    rules(vec![(0, slots, body)])
}

fn nothing() -> Op {
    seq([])
}

/// These ways, and a mark for each bound.
fn marked(ways: impl Into<Vec<Op>>) -> Op {
    tried(ways, MARKS.map(|mark| field(mark, nothing())))
}

fn names(parsed: &Parsed) -> Vec<&'static str> {
    let names = parsed.spans.iter().map(|span| FIELDS[span.field as usize]);
    names.collect()
}

/// Rounds that read nothing, each a step.
fn rounds(count: i64) -> Op {
    times(count, nothing())
}

#[test]
fn it_is_a_choice_where_no_bound_is_passed() {
    let ways = || [field(0, lit(b"a")), field(1, lit(b"b")), lit(b"c")];
    let (this, other) = (one(0, marked(ways())), one(0, choice(ways())));
    for input in [&b"a"[..], b"b", b"c", b"d", b""] {
        let steps = most_steps(input.len());
        assert_eq!(
            run_bounded(&this, input, steps),
            run_bounded(&other, input, steps),
        );
        assert_eq!(run_explained(&this, input), run_explained(&other, input));
    }
    let (this, other) = (one(0, marked([])), one(0, choice([])));
    assert_eq!(run(&this, b""), Ok(None));
    assert_eq!(run_explained(&this, b""), run_explained(&other, b""));
}

/// Parentheses that open, one in the other, where what is inside is tried.
fn nested() -> Plan {
    let inside = marked([call(0, []), nothing()]);
    one(0, field(0, seq([lit(b"("), inside])))
}

#[test]
fn what_would_go_too_deep_is_given_up_where_the_least_is_lost() {
    let plan = nested();
    // A field, a sequence and what is tried stand around each call, which is
    // refused for how deep its rule may go.
    let (each, last) = (4, plan.rules[0].depth());
    assert_eq!(last, 5);
    let most = (MAX_DEPTH - last) / each + 1;
    for count in [1, 2, most - 1] {
        let parsed = run(&plan, &vec![b'('; count]).unwrap().unwrap();
        assert_eq!(names(&parsed), vec!["a"; count], "{count}");
    }
    for count in [most, most + 1, 5000] {
        let parsed = run(&plan, &vec![b'('; count]).unwrap().unwrap();
        let mut expected = vec!["a"; most];
        expected.push("depth");
        assert_eq!(names(&parsed), expected, "{count}");
        assert_eq!(parsed.end, most);
    }
    // Without the mark, it is what ends the run.
    let bare = |op: Op| one(0, seq([lit(b"("), op]));
    let input = vec![b'('; 5000];
    assert_eq!(
        run(&bare(choice([call(0, []), nothing()])), &input),
        Err(Error::TooDeep)
    );
}

#[test]
fn what_is_tried_has_as_many_steps_as_the_rest_and_takes_none_of_it() {
    let input = b"";
    let steps = |plan: &Plan, most: u64| {
        let (answer, _, steps) = run_bounded(plan, input, most);
        (answer.map(|parsed| names(&parsed.unwrap())), steps)
    };
    // One step enters the rule. What is tried has 10 others.
    let whole = |tried, after| one(0, seq([marked([rounds(tried)]), rounds(after)]));
    assert_eq!(steps(&whole(10, 9), 10), (Ok(vec![]), 20));
    assert_eq!(steps(&whole(11, 9), 10), (Ok(vec!["steps"]), 20));
    assert_eq!(steps(&whole(5000, 9), 10), (Ok(vec!["steps"]), 20));
    let most = 10;
    assert_eq!(
        steps(&whole(0, 10), 10),
        (Err(Error::TooManySteps { most }), 10)
    );
    assert_eq!(
        steps(&whole(11, 10), 10),
        (Err(Error::TooManySteps { most }), 20)
    );
    // All that is tried has the same ones, whether it is in another or
    // after it. What asks for one more is given up, and what asks for
    // none is not.
    let after = marked([field(1, rounds(1))]);
    let quiet = marked([field(1, nothing())]);
    let plan = |first: i64| {
        one(
            0,
            seq([marked([rounds(first)]), after.clone(), quiet.clone()]),
        )
    };
    assert_eq!(steps(&plan(9), 10), (Ok(vec!["b", "b"]), 11));
    assert_eq!(steps(&plan(10), 10), (Ok(vec!["steps", "b"]), 11));
    // The one inside is given up, and the one around it as soon as it
    // needs a step.
    let around = |more: i64| {
        let inside = marked([field(1, rounds(20))]);
        one(0, marked([field(0, seq([inside, rounds(more)]))]))
    };
    assert_eq!(steps(&around(0), 10), (Ok(vec!["a", "steps"]), 11));
    assert_eq!(steps(&around(1), 10), (Ok(vec!["steps"]), 11));
    // The usual bound is as much for each.
    let most = most_steps(0) as i64;
    let plan = whole(most, most - 1);
    assert_eq!(names(&run(&plan, b"").unwrap().unwrap()), [""; 0]);
    let plan = whole(most + 1, most - 1);
    assert_eq!(names(&run(&plan, b"").unwrap().unwrap()), ["steps"]);
}

#[test]
fn what_was_begun_when_a_bound_is_passed_is_put_back_but_for_the_slots() {
    // It moves, records, narrows its view, goes to another stream, and
    // calls a rule that does the same, before it runs out.
    let begun = |last: Op| {
        let read = seq([field(0, skip(1)), set(0, 7), last]);
        decode(Decoder::Xor(num(1)), read)
    };
    let body = seq([
        lit(b"("),
        marked([seq([field(0, skip(1)), sub(2, seq([begun(call(1, []))]))])]),
        check(slot(0).is(7)),
        check(Num::Pos.is(1)),
        field(1, lit(b"abc")),
        end(),
    ]);
    let plan = rules(vec![(0, 1, body), (0, 1, begun(rounds(1 << 40)))]);
    let parsed = run(&plan, b"(abc").unwrap().unwrap();
    assert_eq!(names(&parsed), ["steps", "b"]);
    assert_eq!((parsed.spans[0].start, parsed.spans[0].end), (1, 1));
    assert_eq!((parsed.spans[1].start, parsed.spans[1].end), (1, 4));
}

#[test]
fn why_a_file_does_not_match_says_nothing_of_what_was_given_up() {
    let read = |tries: Op| {
        let last = field(1, lit(b"x"));
        let plan = one(0, field(0, seq([field(1, skip(1)), tries, last])));
        run_explained(&plan, b"ab")
    };
    let begun = seq([field(1, skip(1)), field(1, nothing()), rounds(1 << 40)]);
    let answer = read(marked([begun]));
    assert_eq!(answer, read(field(3, nothing())));
    assert_eq!((answer.0, answer.1.unwrap().at), (Ok(None), 1));
}

#[test]
fn what_is_run_past_a_bound_may_fail_and_may_pass_one_itself() {
    let past = |op: Op| {
        let mut past = MARKS.map(|mark| field(mark, nothing()));
        past[Bound::Steps as usize] = op;
        past
    };
    let run = |op: Op| run_bounded(&one(0, op), b"", 10).0;
    let never = || rounds(11);
    assert_eq!(run(tried([never(), nothing()], past(fail()))), Ok(None));
    // It has the steps of what was tried, and there are none.
    assert_eq!(
        run(tried([never()], past(rounds(1)))),
        Err(Error::TooManySteps { most: 10 })
    );
    let inside = tried([never()], past(rounds(1)));
    let answer = run(marked([seq([field(0, nothing()), inside])]));
    assert_eq!(names(&answer.unwrap().unwrap()), ["steps"]);
}

/// Makes bytes, `1 << doubled` times those of the view.
fn doubling(doubled: usize) -> Op {
    let twice = || make([held(slot(0), slot(1)), held(slot(0), slot(1))], [], 0, 1);
    let first = [set(0, Num::Pos), set(1, Num::Left)];
    seq(first
        .into_iter()
        .chain((0..doubled).map(|_| twice()))
        .collect::<Vec<Op>>())
}

#[test]
fn what_is_tried_decodes_as_much_as_the_rest_and_takes_none_of_it() {
    // 1 KiB, doubled: 2 KiB and so on, twice as much in all each time, less
    // the first.
    let input = vec![b'x'; 1 << 10];
    let most = most_decoded(input.len());
    let all = |doubled: usize| ((2u64 << doubled) - 2) << 10;
    let fits = (0..30).take_while(|&count| all(count) <= most).count() - 1;
    assert!(fits > 10 && all(fits) * 2 > most);
    let run = |op: Op| run_bounded(&one(2, op), &input, u64::MAX / 4).0;
    let found = |op: Op| run(op).map(|parsed| names(&parsed.unwrap()));
    let (this, more) = (doubling(fits), doubling(fits + 1));
    assert_eq!(found(this.clone()), Ok(vec![]));
    let too_much = Err(Error::TooMuchDecoded { most });
    assert_eq!(found(more.clone()), too_much);
    assert_eq!(
        found(seq([marked([this.clone()]), this.clone()])),
        Ok(vec![])
    );
    assert_eq!(
        found(seq([marked([more.clone()]), this.clone()])),
        Ok(vec!["decoded"])
    );
    // Two that are tried share it.
    assert_eq!(
        found(seq([marked([this.clone()]), marked([this])])),
        Ok(vec!["decoded"])
    );
}

/// Reads a byte, and gives up when it is `?`.
struct Unsure;

impl Reader for Unsure {
    fn read(&self, _: &[u8]) -> Result<(usize, Found), String> {
        unreachable!("it is asked with what is left")
    }

    fn read_within(&self, bytes: &[u8], _: &mut Left) -> Result<(usize, Found), NotRead> {
        match bytes.first() {
            Some(b'?') => Err(NotRead::GaveUp("it is not sure".into())),
            Some(b'!') => panic!("never"),
            Some(_) => Ok((1, Found::null())),
            None => Err(NotRead::No("nothing is there".into())),
        }
    }
}

fn of_type(name: &str) -> Op {
    let decoder = Decoder::Type {
        name: name.into(),
        args: Vec::new(),
        asked: Vec::new(),
    };
    decode(decoder, skip(Num::Left))
}

#[test]
fn a_reader_that_gives_up_is_one_bound_and_one_that_breaks_is_none() {
    let functions = Functions::new().with_type("unsure", |_| Ok(Box::new(Unsure)));
    let run = |op: Op, input: &[u8]| run_with(&one(0, op), input, 100, &functions).0;
    let read = || seq([field(0, nothing()), of_type("unsure")]);
    let plan = seq([marked([read(), nothing()]), field(1, skip(Num::Left))]);
    let found = |input: &[u8]| {
        let parsed = run(plan.clone(), input).unwrap().unwrap();
        (names(&parsed), parsed.spans[1].start)
    };
    assert_eq!(found(b"ab"), (vec!["a", "b"], 1));
    assert_eq!(found(b"?b"), (vec!["reader", "b"], 0));
    let gave_up = Broken::GaveUp {
        name: "unsure".into(),
        why: "it is not sure".into(),
    };
    assert_eq!(run(read(), b"?"), Err(Error::Function(gave_up)));
    let ends = |answer| matches!(answer, Err(Error::Function(Broken::Panicked { .. })));
    assert!(ends(run(marked([read()]), b"!")));
    let answer = run(marked([of_type("unknown")]), b"a");
    let missing = Broken::TypeNotGiven("unknown".into());
    assert_eq!(answer, Err(Error::Function(missing)));
}

#[test]
fn a_run_inside_another_has_one_count_for_all_it_does() {
    let plan = one(0, seq([marked([rounds(5)]), rounds(3)]));
    let ready = Ready::new(plan).unwrap();
    let none = Functions::new();
    let inside = |steps: u64| {
        let mut left = Left {
            steps,
            levels: MAX_DEPTH,
        };
        let answer = ready.run_inside(b"", &none, &mut left).0;
        (answer.map(|parsed| names(&parsed.unwrap())), left.steps)
    };
    assert_eq!(inside(10), (Ok(vec![]), 1));
    assert_eq!(inside(9), (Ok(vec![]), 0));
    let gave_up = |most| (Err(Error::TooManySteps { most }), 0);
    assert_eq!(inside(8), gave_up(8));
    // What it tries has nothing of its own: it takes all there is.
    assert_eq!(inside(4), gave_up(4));
    let alone = Ready::new(one(0, marked([rounds(5)]))).unwrap();
    let mut left = Left {
        steps: 4,
        levels: MAX_DEPTH,
    };
    let parsed = alone.run_inside(b"", &none, &mut left).0.unwrap().unwrap();
    assert_eq!((names(&parsed), left.steps), (vec!["steps"], 0));
}

#[test]
fn a_plan_that_tries_is_checked_and_counted_whole() {
    let refused = |op: Op| one(1, op).check().unwrap_err().what;
    let past = |op: Op| [nothing(), nothing(), nothing(), op];
    assert_eq!(refused(tried([set(1, 0)], past(nothing()))), "slot 1 of 1");
    assert_eq!(refused(tried([], past(set(2, 0)))), "slot 2 of 1");
    // As deep as the deepest of what it holds, and its numbers too.
    let depth = |op: Op| one(1, op).rules[0].depth();
    assert_eq!(depth(tried([end()], past(end()))), 2);
    assert_eq!(depth(tried([seq([end()])], past(end()))), 3);
    assert_eq!(depth(tried([end()], past(seq([seq([end()])])))), 4);
    let deep = (0..60).fold(num(1), |sum, _| sum + 1);
    assert_eq!(depth(tried([end()], past(check(deep.clone())))), 32);
    assert_eq!(depth(tried([check(deep)], past(end()))), 32);
    // It moves when all that it may do does.
    let moves = |op: Op| op.moves(&[]);
    let all = |op: Op| [op.clone(), op.clone(), op.clone(), op];
    assert!(moves(tried([skip(1)], all(skip(1)))));
    assert!(!moves(tried([skip(1)], past(skip(1)))));
    assert!(!moves(tried([skip(0)], all(skip(1)))));
    let counted = tried([times(1, skip(1))], past(times(2, skip(2))));
    assert_eq!(counted.counted(), [&skip(1), &skip(2)]);
    // Without its fields.
    let bare = one(0, marked([field(0, skip(1))])).bare();
    let expected = tried([skip(1)], [nothing(), nothing(), nothing(), nothing()]);
    assert_eq!(bare.rules[0].body, expected);
    // What it calls that is not in the plan.
    let codec = decode(Decoder::Codec(Codec::Zlib), end());
    let plan = one(
        0,
        tried([codec, of_type("a")], past(field(1, of_type("b")))),
    );
    let called: Vec<(&str, Option<u32>)> = (plan.types().iter())
        .map(|called| (called.function, called.field))
        .collect();
    assert_eq!(called, [("a", None), ("b", Some(1))]);
}
