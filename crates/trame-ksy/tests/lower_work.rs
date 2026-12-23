//! The work of a lowering: what bounds it, and what is written once.
//!
//! A description can say in a few lines what a plan once wrote as a power
//! of their number. Conditions that follow one another, each the else side
//! of the one before, are now written once each: they are lowered whatever
//! their number, and read on bytes. What is still written out at each
//! place that names it is counted, in steps, and a lowering that would
//! pass its bound is refused by name.
//!
//! Every lowering here runs apart and is given a time: a test ends on its
//! own, whatever the lowering does.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;
use std::{panic, thread};

use trame_core::lower::{Lowered, MAX_TRY, MAX_WORK, Unsupported, lower_counted};
use trame_core::model::Library;
use trame_core::plan::{self, Plan};
use trame_ksy::import::import;

/// How long a lowering may take before it is said not to end: several
/// times what the one that takes all its steps takes on a busy machine.
const LIMIT: Duration = Duration::from_secs(30);

/// What lowering a description gives, and the steps it took. It runs
/// apart, and is left behind if it has not ended in time.
fn lower_in_time(source: &str) -> (Result<Lowered, Vec<Unsupported>>, usize) {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![vec![]],
    };
    let (done, found) = mpsc::channel();
    let apart = thread::spawn(move || drop(done.send(lower_counted(&library))));
    match found.recv_timeout(LIMIT) {
        Ok(given) => given,
        Err(RecvTimeoutError::Timeout) => panic!("the lowering has not ended after {LIMIT:?}"),
        // It panicked, and so does the test.
        Err(RecvTimeoutError::Disconnected) => panic::resume_unwind(apart.join().unwrap_err()),
    }
}

fn lowered(source: &str) -> Lowered {
    let (lowered, _) = lower_in_time(source);
    lowered.unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

fn refused(source: &str) -> Vec<String> {
    match lower_in_time(source).0 {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// The steps that lowering a description takes.
fn steps(source: &str) -> usize {
    lower_in_time(source).1
}

/// Where a plan stops in these bytes and the fields it finds, as
/// `end: field start..end, ...`; `no match` when it does not match.
fn read(plan: &Plan, input: &[u8]) -> String {
    let Some(parsed) = plan::run(plan, input).unwrap() else {
        return "no match".into();
    };
    let spans = parsed.spans.iter().map(|span| {
        let name = &plan.fields[span.field as usize];
        format!("{name} {}..{}", span.start, span.end)
    });
    let spans: Vec<String> = spans.collect();
    format!("{}: {}", parsed.end, spans.join(", "))
}

/// One type that reads a byte `n`, then as many bytes as this expression
/// says.
fn sized(size: &str) -> String {
    format!("meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: x\n    size: '{size}'\n")
}

/// Checks that a plan reads `size(n)` bytes after each first byte `n`, and
/// nothing when one of them is missing.
fn reads(plan: &Plan, size: impl Fn(usize) -> usize, what: &str) {
    for n in 0..=255 {
        let end = 1 + size(n);
        let mut input = vec![b'x'; end + 1];
        input[0] = n as u8;
        let expected = format!("{end}: t/n 0..1, t/x 1..{end}");
        assert_eq!(read(plan, &input), expected, "{what}: {n}");
        assert_eq!(read(plan, &input[..end]), expected, "{what}: {n}");
        if end > 1 {
            assert_eq!(read(plan, &input[..end - 1]), "no match", "{what}: {n}");
        }
    }
}

/// A length chosen by `count` conditions, each the else side of the one
/// before: `n == 1 ? 2 : n == 2 ? 3 : ... : count + 2`.
fn else_ifs(count: usize) -> String {
    let mut size = String::new();
    for at in 1..=count {
        size += &format!("n == {at} ? {} : ", at + 1);
    }
    sized(&format!("{size}{}", count + 2))
}

/// What [`else_ifs`] says the length is.
fn chosen(count: usize, n: usize) -> usize {
    match (1..=count).contains(&n) {
        true => n + 1,
        false => count + 2,
    }
}

/// The most conditions that follow one another in an expression that is
/// read: each nests the expression two deeper, and one that nests more
/// than sixty-four deep is not read.
const MOST: usize = 31;

#[test]
fn conditions_that_follow_one_another_are_lowered_whatever_their_number() {
    // Eight were a plan of a few thousand numbers, and thirty one of as
    // many thousand millions: each doubled what the next ones took.
    for count in [1, 2, 3, 8, 16, 30, MOST] {
        let plan = lowered(&else_ifs(count)).plan;
        assert_eq!(plan.check(), Ok(()), "{count}");
        reads(&plan, |n| chosen(count, n), &format!("{count} conditions"));
    }
    assert!(import(&else_ifs(MOST + 1)).is_err());
}

#[test]
fn a_conditional_is_the_same_number_whichever_side_is_the_heavy_one() {
    // The else side is a number, a sum as heavy as the condition, a
    // heavier one; then the same on the other side, and in the condition.
    type Length = fn(usize) -> usize;
    let cases: [(&str, Length); 8] = [
        ("n == 3 ? 2 : 5", |n| if n == 3 { 2 } else { 5 }),
        ("n == 3 ? 2 : n + 1", |n| if n == 3 { 2 } else { n + 1 }),
        ("n == 3 ? 2 : n + 1 + 1", |n| if n == 3 { 2 } else { n + 2 }),
        ("n == 3 ? 2 : (n & 3) * 5 + (n >> 6) + 1", |n| {
            if n == 3 {
                2
            } else {
                (n & 3) * 5 + (n >> 6) + 1
            }
        }),
        ("n != 3 ? n + 1 + 1 : 2", |n| if n != 3 { n + 2 } else { 2 }),
        ("(n & 1) + (n & 2) + (n & 4) == 7 ? 2 : n", |n| {
            if n & 7 == 7 { 2 } else { n }
        }),
        (
            "(n > 9 ? n < 20 : n == 4) ? (n > 15 ? 1 : 2) : (n > 100 ? n - 100 : 3)",
            |n| match (n > 9 && n < 20 || n == 4, n > 15, n > 100) {
                (true, true, _) => 1,
                (true, false, _) => 2,
                (false, _, true) => n - 100,
                (false, _, false) => 3,
            },
        ),
        (
            "n == 0 ? 0 : (n == 1 ? 7 : n == 2 ? 6 : 5) + (n == 3 ? 1 : n == 4 ? 2 : n & 1)",
            |n| {
                let first = [7, 6].get(n.wrapping_sub(1)).copied().unwrap_or(5);
                let second = [1, 2].get(n.wrapping_sub(3)).copied().unwrap_or(n & 1);
                if n == 0 { 0 } else { first + second }
            },
        ),
    ];
    for (size, expected) in cases {
        reads(&lowered(&sized(size)).plan, expected, size);
    }
}

#[test]
fn conditions_nested_on_every_side_are_lowered() {
    // Each side of each condition is a chain of conditions: what is
    // written grows with what the description says, not as a power of it.
    let chain = |from: usize| {
        let ifs = |at: usize| format!("n == {} ? {} : ", from + at, at + 1);
        format!("({}9)", (0..12).map(ifs).collect::<String>())
    };
    let size = format!("{} == 9 ? {} : {}", chain(0), chain(20), chain(40));
    let expected = |n: usize| match n {
        // The first chain says other than 9: the last one is the length.
        0..=11 => 9,
        20..=31 => n - 19,
        _ => 9,
    };
    reads(&lowered(&sized(&size)).plan, expected, "nested");
}

/// How much there is of a plan: the length of what it prints as.
fn weight(source: &str) -> usize {
    format!("{:?}", lowered(source).plan).len()
}

#[test]
fn the_plan_of_conditions_grows_as_their_number() {
    // Each condition more is as much more of the plan, whether it is the
    // else side of the one before or its condition.
    let after = [8, 16, MOST].map(|count| weight(&else_ifs(count)));
    assert!(
        after[1] < 2 * after[0] && after[2] < 2 * after[1],
        "{after:?}"
    );
    let within = |count: usize| {
        let mut cond = String::from("n == 1");
        for at in 0..count {
            cond = format!("({cond} ? n == {} : n == {})", at + 2, at + 3);
        }
        sized(&format!("{cond} ? 1 : 2"))
    };
    let within = [5, 10, 15].map(|count| weight(&within(count)));
    assert!(
        within[1] < 2 * within[0] && within[2] < 2 * within[1],
        "{within:?}"
    );
}

#[test]
fn a_condition_that_is_neither_0_nor_1_is_one_number_however_it_is_written() {
    // Nothing in a plan says that a condition is 0 or 1. With a number in
    // its place, a conditional whose else side is the heavy one is what
    // it is with the same else side written as one number.
    let (heavy, light) = ("n ? 10 : 2 + 1 + 1", "n ? 10 : 4");
    let (heavy, light) = (lowered(&sized(heavy)).plan, lowered(&sized(light)).plan);
    assert_ne!(format!("{heavy:?}").len(), format!("{light:?}").len());
    let mut lengths = Vec::new();
    for n in 0..=255 {
        let mut input = vec![b'x'; 2048];
        input[0] = n;
        assert_eq!(read(&heavy, &input), read(&light, &input), "{n}");
        lengths.push(read(&heavy, &input));
    }
    lengths.dedup();
    assert_eq!(lengths.len(), 256);
}

/// The instances a lowering left unread, each as `name: why`.
fn unread(lowered: &Lowered) -> Vec<String> {
    let each = lowered.unread.iter().zip(&lowered.why_unread);
    let why = |(name, why): (&String, &Vec<Unsupported>)| {
        let why: Vec<String> = why.iter().map(Unsupported::to_string).collect();
        format!("{name}: {}", why.join(", "))
    };
    each.map(why).collect()
}

fn one_try() -> String {
    format!("work/more than {MAX_TRY} steps in one try")
}

fn in_all() -> String {
    format!("work/more than {MAX_WORK} steps in all")
}

/// The instances `v0` to `v{length - 1}`, each the next one `wide` times
/// over, joined by `op`; the last is the field `a` as many times.
fn values(length: usize, wide: usize, op: &str) -> String {
    let mut source = String::new();
    for at in 0..length {
        let named = match at + 1 == length {
            true => "a".to_string(),
            false => format!("v{}", at + 1),
        };
        let value = vec![named; wide].join(op);
        source += &format!("  v{at}:\n    value: '{value}'\n");
    }
    source
}

/// A field whose length is the first of a chain of [`values`].
fn chain(length: usize, wide: usize) -> String {
    let values = values(length, wide, " + ");
    format!(
        "meta:\n  id: t\nseq:\n  - id: a\n    type: u1\n  - id: x\n    size: v0\ninstances:\n{values}"
    )
}

/// `count` instances read at the start of the file, each of a length that
/// is the first of a chain of [`values`], after one field.
fn placed(count: usize, length: usize, wide: usize) -> String {
    let mut source = String::from("meta:\n  id: t\nseq:\n  - id: a\n    type: u1\ninstances:\n");
    source += &values(length, wide, " + ");
    for at in 0..count {
        source += &format!("  at{at}:\n    pos: 0\n    size: v0\n");
    }
    source
}

#[test]
fn the_bounds_are_what_is_said_of_them() {
    // A try may take an eighth of what a lowering may: the numbers in the
    // names of the refusals.
    assert_eq!(MAX_WORK, 1 << 22);
    assert_eq!(MAX_TRY * 8, MAX_WORK);
    assert_eq!(one_try(), "work/more than 524288 steps in one try");
    assert_eq!(in_all(), "work/more than 4194304 steps in all");
}

#[test]
fn a_chain_of_values_written_out_past_the_bound_is_refused_by_name() {
    // Twelve values, each the next five times over: 5^12 times the field.
    assert_eq!(refused(&chain(12, 5)), [format!("t/x: {}", one_try())]);
}

#[test]
fn an_instance_past_the_bound_is_left_unread_for_it() {
    // The field is read, and the instance alone is given up: the bound is
    // of one try, and the next try starts again from all of it.
    let lowered = lowered(&placed(1, 12, 5));
    assert_eq!(unread(&lowered), [format!("t/at0: t/at0: {}", one_try())]);
    assert_eq!(read(&lowered.plan, b"\x02xx"), "1: t/a 0..1");
}

#[test]
fn instances_past_the_bound_end_on_the_bound_of_the_lowering() {
    // Each instance takes a whole try alone, and so do they together and
    // by halves: eight tries take all a lowering may, and the instances
    // that were not tried by then are left unread without a try.
    let count = 12;
    let (lowered, steps) = lower_in_time(&placed(count, 12, 5));
    let lowered = lowered.unwrap();
    let unread = unread(&lowered);
    assert_eq!(unread.len(), count);
    let alone = unread.iter().filter(|why| why.ends_with(&one_try()));
    let untried = unread.iter().filter(|why| why.ends_with(&in_all()));
    let (alone, untried) = (alone.count(), untried.count());
    assert_eq!(alone + untried, count, "{unread:?}");
    assert!(alone > 0 && untried > 0, "{unread:?}");
    assert_eq!(steps, MAX_WORK);
    assert_eq!(read(&lowered.plan, b"\x02xx"), "1: t/a 0..1");
}

#[test]
fn a_chain_of_values_within_the_bound_is_lowered() {
    // Short of the bound, the same chain is a plan that reads: four
    // values, each the next five times over, are 625 times the field.
    let plan = lowered(&chain(4, 5)).plan;
    let none = [&[0][..], &[b'x'; 4]].concat();
    assert_eq!(read(&plan, &none), "1: t/a 0..1, t/x 1..1");
    let input = [&[1][..], &[b'x'; 625]].concat();
    assert_eq!(read(&plan, &input), "626: t/a 0..1, t/x 1..626");
    assert_eq!(read(&plan, &input[..625]), "no match");
}

/// The steps of lowering one type that reads a byte `n`, then as many
/// bytes as this expression says.
fn steps_of(size: &str) -> usize {
    steps(&sized(size))
}

#[test]
fn a_step_is_counted_for_each_rule_and_each_field() {
    let fields = |count: usize| {
        let mut source = String::from("meta:\n  id: t\nseq:\n");
        for at in 0..count {
            source += &format!("  - id: f{at}\n    type: u1\n");
        }
        source
    };
    for count in [1, 2, 3, 40] {
        assert_eq!(steps(&fields(count)), 1 + count);
    }
    // A type that a field reads is a rule more, and its field a field
    // more.
    let nested =
        "seq:\n  - id: a\n    type: s\ntypes:\n  s:\n    seq:\n      - id: b\n        type: u1\n";
    assert_eq!(steps(&format!("meta:\n  id: t\n{nested}")), 4);
}

#[test]
fn a_step_is_counted_for_each_expression_and_each_number_written() {
    // The rule and its two fields, then the expression `n` and the number
    // it is written as; all of it twice, since the plan is written again
    // once the first writing has found that `n` is to be kept.
    assert_eq!(steps_of("n"), 2 * (3 + 2));
    // Two expressions more, and a number for each: `1`, and the sum.
    assert_eq!(steps_of("n + 1"), 2 * (3 + 6));
    assert_eq!(steps_of("n + 1 + 1"), 2 * (3 + 10));
    assert_eq!(steps_of("n + 1 + 1 + 1"), 2 * (3 + 14));
}

#[test]
fn a_number_written_twice_is_counted_twice() {
    // The condition is six steps and each side two; the conditional is
    // one, and four for the numbers that join them: the else side once
    // more among them.
    assert_eq!(steps_of("n == 1 ? 2 : 3"), 2 * (3 + 6 + 2 + 2 + 1 + 4));
    // An else side of two numbers more is four steps more, as anywhere,
    // and two for the second time it is written: it is no heavier than
    // the condition.
    assert_eq!(steps_of("n == 1 ? 2 : n + 1"), 2 * (3 + 6 + 2 + 6 + 1 + 6));
    // On the other side they are written once.
    assert_eq!(steps_of("n == 1 ? n + 1 : 3"), 2 * (3 + 6 + 6 + 2 + 1 + 4));
    // A heavier else side is written once, and the condition twice: eight
    // numbers join them, however heavy it is.
    assert_eq!(
        steps_of("n == 1 ? 2 : n + 1 + 1"),
        2 * (3 + 6 + 2 + 10 + 1 + 8)
    );
    assert_eq!(
        steps_of("n == 1 ? 2 : n + 1 + 1 + 1"),
        2 * (3 + 6 + 2 + 14 + 1 + 8)
    );
}

#[test]
fn the_steps_of_conditions_grow_as_their_number() {
    // Each condition more is as many steps more.
    let taken: Vec<usize> = (MOST - 3..=MOST)
        .map(|count| steps(&else_ifs(count)))
        .collect();
    let more: Vec<usize> = taken.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert_eq!(more, [more[0]; 3]);
    assert!(taken[3] < 2000, "{taken:?}");
}

#[test]
fn a_step_is_counted_for_each_instance_read() {
    // Each instance is a try more, which writes everything again, and in
    // each try a step for each instance it reads.
    let taken = |count: usize| steps(&placed(count, 1, 1));
    assert_eq!([taken(1), taken(2), taken(3)], [18, 30, 42]);
}

#[test]
fn the_steps_of_what_is_written_out_grow_as_what_is_written() {
    // A chain one value longer is five times the numbers: the steps say
    // what the plan costs, where the description is a line longer.
    let taken: Vec<usize> = (2..=5).map(|length| steps(&chain(length, 5))).collect();
    assert_eq!(taken, [214, 1064, 5314, 26564]);
}
