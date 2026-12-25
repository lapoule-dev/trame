//! What holds of a run of any plan: the bounds of its work, and that the run
//! that says why an input does not match answers as the plain one.

use std::cell::Cell;

use trame_core::plan::{
    Error, Functions, MAX_SLOTS, Op, Parsed, Plan, RUN_STEP, TRIES, known, most_steps,
    run_explained_with, run_with,
};
use trame_testing::drawn::drawn;
use trame_testing::files::sample;
use trame_testing::plans;
use trame_testing::tag;

/// How many operations the largest rule of a plan has.
fn largest(plan: &Plan) -> usize {
    let size = |body: &Op| {
        let mut count = 0;
        body.each(&mut |_| count += 1);
        count
    };
    let sizes = plan.rules.iter().map(|rule| size(&rule.body));
    sizes.max().unwrap()
}

/// The explaining run answers as the plain one, and tells a place exactly
/// when the input does not match. The answer, and whether a place is told.
#[track_caller]
fn explained(
    plan: &Plan,
    input: &[u8],
    functions: &Functions,
) -> (Result<Option<Parsed>, Error>, bool) {
    let most = most_steps(input.len());
    let (plain, work, steps) = run_with(plan, input, most, functions);
    // The steps bound the rest of the work.
    let what = || format!("{plan:?} on {input:?}: {work:?} in {steps} steps");
    assert!(work.ops <= steps * largest(plan) as u64, "{}", what());
    assert!(work.bytes < RUN_STEP * (steps + work.ops), "{}", what());
    if let (Ok(Some(parsed)), true) = (&plain, plan.moves()[0]) {
        assert!(parsed.end > 0, "{}", what());
    }
    let (answer, stopped) = run_explained_with(plan, input, functions);
    assert_eq!(answer, plain, "{}", what());
    assert_eq!(stopped.is_some(), plain == Ok(None), "{}", what());
    let Some(stopped) = stopped else {
        return (plain, false);
    };
    // In the input, or in the stream that is told with it.
    let (first, last) = match &stopped.stream {
        None => (0, input.len()),
        Some(stream) => {
            let start = stream.start as usize;
            assert!(start > input.len(), "{}", what());
            (start, start + stream.bytes.len())
        }
    };
    assert!((first..=last).contains(&stopped.at), "{}", what());
    assert!((1..=TRIES).contains(&stopped.tries.len()), "{}", what());
    for one in &stopped.tries {
        let mut steps = one.fields.iter().chain(&one.after);
        assert!(steps.all(|step| (step.field as usize) < plan.fields.len()));
    }
    (plain, true)
}

#[tag(drawn)]
#[test]
fn the_explaining_run_answers_as_the_plain_one_on_any_plan() {
    let functions = plans::functions();
    let (matched, told) = (Cell::new(0), Cell::new(0));
    drawn(500, 500, |c| {
        let inputs = [(); 4].map(|()| plans::input(c));
        let plan = plans::plan(c);
        assert_eq!(plan.check(), Ok(()), "{plan:?}");
        for input in &inputs {
            let (answer, place) = explained(&plan, input, &functions);
            matched.set(matched.get() + usize::from(matches!(answer, Ok(Some(_)))));
            told.set(told.get() + usize::from(place));
        }
    });
    let (matched, told) = (matched.get(), told.get());
    assert!(matched > 300 && told > 300, "{matched} {told}");
}

/// Slots that nothing names change nothing but how deep a rule counts for.
#[tag(drawn)]
#[test]
fn a_plan_answers_the_same_with_more_slots_than_it_uses() {
    let functions = plans::functions();
    let same = Cell::new(0);
    drawn(500, 400, |c| {
        let more = [(); 3].map(|()| c.pick(&[0, 17, 18, 32, 33, 100, MAX_SLOTS]));
        let inputs = [(); 4].map(|()| plans::input(c));
        let plan = plans::plan(c);
        let mut wide = plan.clone();
        for (rule, slots) in wide.rules.iter_mut().zip(more) {
            rule.slots = rule.slots.max(slots);
        }
        for input in &inputs {
            let answer = |plan| run_with(plan, input, 5000, &functions);
            let (few, many) = (answer(&plan), answer(&wide));
            let deep = [&few, &many].map(|run| run.0 == Err(Error::TooDeep));
            if plans::goes_on(&plan) || deep.contains(&true) {
                continue;
            }
            assert_eq!(few, many, "{more:?} slots: {plan:?} on {input:?}");
            same.set(same.get() + usize::from(few.0.is_ok_and(|read| read.is_some())));
        }
    });
    assert!(same.get() > 200, "{same:?}");
}

/// The files, whole, cut short or with one byte changed.
#[tag(drawn)]
#[test]
fn the_explaining_run_answers_as_the_plain_one_on_known_plans() {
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
        "compact.json",
        "sample.yaml",
        "tiny.zip",
    ]
    .map(sample);
    let told = Cell::new(0);
    let functions = Functions::new();
    drawn(400, 4, |c| {
        let (plan, sample) = (c.below(plans.len()), c.below(samples.len()));
        // One time in two the plan of the file.
        let plan = &plans[if c.one_in(2) { sample } else { plan }];
        let mut input = samples[sample].clone();
        let at = c.below(input.len());
        match c.below(3) {
            0 => {}
            1 => input.truncate(at),
            _ => input[at] ^= 0x55,
        }
        told.set(told.get() + usize::from(explained(plan, &input, &functions).1));
    });
    assert!(told.get() > 100, "{told:?}");
}
