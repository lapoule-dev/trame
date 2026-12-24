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
const LIMIT: Duration = Duration::from_secs(300);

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

/// Each value is the next one five times over: five times as many numbers
/// to write it out.
const FIVE: &str = "V + V + V + V + V";
/// Each value is the next one, named three times and five.
const SAME: &str = "V + V - V";
const XOR: &str = "V ^ V ^ V ^ V ^ V";
/// Each value names the next one four times and divides by it: nothing
/// is there to work out where the next one is zero, so it is written out
/// at each place, and is 2 wherever `n` is not zero.
const DIVIDED: &str = "V / V + V / V";

/// The instances `v0` to `v{length - 1}`, each written as `shape` with
/// the next one for `V`, and the field `n` in the last.
fn values(length: usize, shape: &str) -> String {
    let mut source = String::new();
    for at in 0..length {
        let next = match at + 1 == length {
            true => "n".to_string(),
            false => format!("v{}", at + 1),
        };
        source += &format!("  v{at}:\n    value: '{}'\n", shape.replace('V', &next));
    }
    source
}

/// A field whose length is the first of a chain of [`values`].
fn chain(length: usize, shape: &str) -> String {
    format!("{}instances:\n{}", sized("v0"), values(length, shape))
}

/// `count` instances read at the start of the file, each of a length that
/// is the first of a chain of [`values`], after one field.
fn placed(count: usize, length: usize, shape: &str) -> String {
    let mut source = String::from("meta:\n  id: t\nseq:\n  - id: n\n    type: u1\ninstances:\n");
    source += &values(length, shape);
    for at in 0..count {
        source += &format!("  at{at}:\n    pos: 0\n    size: v0\n");
    }
    source
}

/// The slots of the rule of the first type.
fn slots(source: &str) -> usize {
    let plan = lowered(source).plan;
    plan.rules
        .iter()
        .find(|rule| rule.name == "t")
        .unwrap()
        .slots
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
    // Twelve values, each the next four times over: 4^12 times the field.
    assert_eq!(
        refused(&chain(12, DIVIDED)),
        [format!("t/x: {}", one_try())]
    );
    // It took the steps of one try, and no more.
    assert_eq!(steps(&chain(12, DIVIDED)), MAX_TRY);
}

#[test]
fn an_instance_past_the_bound_is_left_unread_for_it() {
    // The field is read, and the instance alone is given up: the bound is
    // of one try, and the next try starts again from all of it.
    let lowered = lowered(&placed(1, 12, DIVIDED));
    assert_eq!(unread(&lowered), [format!("t/at0: t/at0: {}", one_try())]);
    assert_eq!(read(&lowered.plan, b"\x02xx"), "1: t/n 0..1");
}

#[test]
fn instances_past_the_bound_end_on_the_bound_of_the_lowering() {
    // Each instance takes a whole try alone, and so do they together and
    // by halves: eight tries take all a lowering may, and the instances
    // that were not tried by then are left unread without a try.
    let count = 12;
    let (lowered, steps) = lower_in_time(&placed(count, 12, DIVIDED));
    let lowered = lowered.unwrap();
    let unread = unread(&lowered);
    assert_eq!(unread.len(), count);
    let alone = unread.iter().filter(|why| why.ends_with(&one_try()));
    let untried = unread.iter().filter(|why| why.ends_with(&in_all()));
    let (alone, untried) = (alone.count(), untried.count());
    assert_eq!(alone + untried, count, "{unread:?}");
    assert!(alone > 0 && untried > 0, "{unread:?}");
    assert_eq!(steps, MAX_WORK);
    assert_eq!(read(&lowered.plan, b"\x02xx"), "1: t/n 0..1");
}

#[test]
fn a_chain_of_values_within_the_bound_is_lowered() {
    // Four values, each the next five times over, are 625 times the field.
    let plan = lowered(&chain(4, FIVE)).plan;
    let none = [&[0][..], &[b'x'; 4]].concat();
    assert_eq!(read(&plan, &none), "1: t/n 0..1, t/x 1..1");
    let input = [&[1][..], &[b'x'; 625]].concat();
    assert_eq!(read(&plan, &input), "626: t/n 0..1, t/x 1..626");
    assert_eq!(read(&plan, &input[..625]), "no match");
    // Values that are written out at each place: 2 where the field is
    // not zero, and nothing to read where it is.
    let plan = lowered(&chain(4, DIVIDED)).plan;
    for n in 1..=255 {
        assert_eq!(read(&plan, &[n, 0, 0]), "3: t/n 0..1, t/x 1..3", "{n}");
    }
    assert_eq!(read(&plan, &[0, 0, 0]), "no match");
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
    // The instances are read in one try, which writes the plan twice. An
    // instance is 12 steps there, one of them each time it is read, and
    // one more each time it finds where its stream starts among what the
    // rule is given: the first one read asks for it, and has nothing to
    // compare it with.
    let taken = |count: usize| steps(&placed(count, 1, "V"));
    assert_eq!([taken(1), taken(2), taken(3)], [19, 33, 47]);
}

/// A structure that takes `count` values of the one that holds it, and
/// names each `times` times.
fn handed(count: usize, times: usize) -> String {
    let mut source = "meta:\n  id: t\nseq:\n".to_string();
    for at in 0..count {
        source += &format!("  - id: a{at}\n    type: u1\n");
    }
    source += "  - id: inner\n    type: s\ntypes:\n  s:\n    seq:\n";
    for _ in 0..times {
        for at in 0..count {
            source += &format!("      - size: _root.a{at}\n");
        }
    }
    source
}

#[test]
fn a_step_is_counted_for_each_value_that_one_handed_is_compared_with() {
    // The steps that the `count`th value adds, for 2 values to 6.
    let more = |times: usize| -> Vec<usize> {
        let taken: Vec<usize> = (1..=6).map(|count| steps(&handed(count, times))).collect();
        taken.windows(2).map(|pair| pair[1] - pair[0]).collect()
    };
    // The plan is written three times. A value more is 18 steps whatever
    // their number. The first time, the structure asks for it, and
    // compares it with the others: `count - 1` steps. Each of the two
    // other times, it finds it among those it is given, after `count` of
    // them, and the structure that holds it hands it: a step, and one for
    // each of those handed before it.
    let once: Vec<usize> = (2..=6).map(|count| 18 + (count - 1) + 4 * count).collect();
    assert_eq!(more(1), once);
    assert_eq!(more(1), [27, 32, 37, 42, 47]);
    // Named once more, it is a field more, 3 steps each time, and is
    // found once more each time among those the structure is given.
    let again: Vec<usize> = (2..=6).map(|count| 9 + 3 * count).collect();
    let twice: Vec<usize> = more(2)
        .iter()
        .zip(once)
        .map(|(two, one)| two - one)
        .collect();
    assert_eq!(twice, again);
}

/// A structure that takes two values of the one that holds it: the value
/// `q`, which is written so, and a field. It names `q` first, or last.
fn taken_with(q: &str, first: bool) -> String {
    let head = "meta:\n  id: t\nseq:\n  - id: a0\n    type: u1\n  - id: a1\n    type: u1\n";
    let inner = "  - id: inner\n    type: s\n";
    let fields = match first {
        true => "      - size: _root.q\n      - size: _root.a1\n",
        false => "      - size: _root.a1\n      - size: _root.q\n",
    };
    format!("{head}{inner}instances:\n  q:\n    value: '{q}'\ntypes:\n  s:\n    seq:\n{fields}")
}

#[test]
fn a_value_handed_is_compared_with_those_before_it_and_no_more() {
    // A value that divides is handed with whether it is there, which is
    // looked for as the value is and found where it is: after one
    // comparison when the value was handed first, after two when it was
    // the second.
    let (first, last) = (taken_with("8 / a0", true), taken_with("8 / a0", false));
    assert_eq!([steps(&first), steps(&last)], [83, 84]);
    // One that is always there is handed alone, in whichever order.
    let (first, last) = (taken_with("a0 + 1", true), taken_with("a0 + 1", false));
    assert_eq!(steps(&first), steps(&last));
}

#[test]
fn the_steps_of_what_is_written_out_grow_as_what_is_written() {
    // A chain one value longer is four times the numbers: the steps say
    // what the plan costs, where the description is a line longer.
    let taken: Vec<usize> = (2..=5)
        .map(|length| steps(&chain(length, DIVIDED)))
        .collect();
    assert_eq!(taken, [140, 556, 2220, 8876]);
}

/// What stops a chain of values that is not written out: an expression
/// is followed sixty-four deep through the values it names.
const DEEP: [&str; 1] = ["t/x: expr/nested more than 64 deep"];

#[test]
fn a_chain_of_values_is_lowered_whatever_its_length() {
    // Each value names the next several times and is the same number: the
    // first one is the field, however long the chain.
    for (shape, most) in [(SAME, 21), (XOR, 12)] {
        for length in [1, 2, 4, 5, 9, most] {
            let plan = lowered(&chain(length, shape)).plan;
            assert_eq!(plan.check(), Ok(()), "{shape}: {length}");
            reads(&plan, |n| n, &format!("{shape}: {length}"));
        }
        assert_eq!(refused(&chain(most + 1, shape)), DEEP, "{shape}");
    }
    // Twelve values, each the next five times over, are 5^12 times the
    // field: nothing where it is 0, and more than any file elsewhere.
    let plan = lowered(&chain(12, FIVE)).plan;
    assert_eq!(read(&plan, &[0, 9]), "1: t/n 0..1, t/x 1..1");
    assert_eq!(read(&plan, &[1, 9]), "no match");
    assert_eq!(refused(&chain(13, FIVE)), DEEP);
}

#[test]
fn the_steps_of_a_chain_of_values_grow_as_its_length() {
    // A value is kept at each fourth of those that name the next five
    // times, and at each fifth of those that name it three times: as
    // many values more are then as many steps more, and a slot.
    for (shape, each) in [(FIVE, 4), (XOR, 4), (SAME, 5)] {
        let taken = [1, 2, 3].map(|times| steps(&chain(times * each, shape)));
        assert_eq!(taken[1] - taken[0], taken[2] - taken[1], "{shape}");
        assert!(taken[2] < 20_000, "{shape}: {taken:?}");
        let kept = [1, 2, 3].map(|times| slots(&chain(times * each, shape)));
        assert_eq!(kept, [2, 3, 4], "{shape}");
        // One value fewer than the first that is kept: the field alone.
        assert_eq!(slots(&chain(each - 1, shape)), 1, "{shape}");
    }
}

/// `count` times this, as a sum that nests no deeper than it must.
fn sum(of: &str, count: usize) -> String {
    match count {
        1 => of.to_string(),
        _ => format!("({} + {})", sum(of, count / 2), sum(of, count - count / 2)),
    }
}

/// A value of 259 numbers, the lightest that is kept: 65 times the low
/// two bits of `n`.
fn heavy() -> String {
    sum("(n & 3)", 65)
}

#[test]
fn a_value_is_kept_from_256_numbers_on() {
    // Each term is three numbers, and a sum joins them: 64 terms are 255
    // numbers, written out where they are named, and 65 are 259.
    for (terms, kept) in [(1, 1), (64, 1), (65, 2), (66, 2)] {
        let value = sum("(n & 3)", terms);
        let source = format!("{}instances:\n  w:\n    value: '{value}'\n", sized("w"));
        assert_eq!(slots(&source), kept, "{terms}");
        let plan = lowered(&source).plan;
        reads(&plan, |n| terms * (n & 3), &format!("{terms} terms"));
    }
}

/// One type that reads a byte `n`, then these fields, with the value `w`
/// of [`heavy`] and these other instances.
fn with_heavy(seq: &str, instances: &str) -> String {
    let w = format!("  w:\n    value: '{}'\n", heavy());
    format!("meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n{seq}instances:\n{w}{instances}")
}

/// A first byte and four hundred more.
fn file(n: u8) -> Vec<u8> {
    [&[n][..], &[b'x'; 400]].concat()
}

#[test]
fn a_value_that_is_kept_is_the_same_wherever_it_is_named() {
    // Two fields name it: it is worked out before the first, once.
    let two = with_heavy("  - id: x\n    size: w\n  - id: y\n    size: w\n", "");
    assert_eq!(slots(&two), 2);
    let plan = lowered(&two).plan;
    assert_eq!(read(&plan, &file(0)), "1: t/n 0..1, t/x 1..1, t/y 1..1");
    assert_eq!(
        read(&plan, &file(1)),
        "131: t/n 0..1, t/x 1..66, t/y 66..131"
    );
    assert_eq!(
        read(&plan, &file(7)),
        "391: t/n 0..1, t/x 1..196, t/y 196..391"
    );
    assert_eq!(read(&plan, &file(7)[..390]), "no match");
    // The first field that names it is not read: the next one finds it.
    let absent = "  - id: x\n    size: w\n    if: n > 200\n  - id: y\n    size: w\n";
    let plan = lowered(&with_heavy(absent, "")).plan;
    assert_eq!(read(&plan, &file(1)), "66: t/n 0..1, t/y 1..66");
    assert_eq!(
        read(&plan, &file(201)),
        "131: t/n 0..1, t/x 1..66, t/y 66..131"
    );
    // A condition, a number of elements and a length name it.
    let all = "    size: w - 64\n    if: w == 65\n    repeat: expr\n    repeat-expr: w - 63\n";
    let plan = lowered(&with_heavy(&format!("  - id: x\n{all}"), "")).plan;
    assert_eq!(read(&plan, &file(2)), "1: t/n 0..1");
    let twice = "3: t/n 0..1, t/x 1..3, t/x 1..2, t/x 2..3";
    assert_eq!(read(&plan, &file(1)), twice);
    // An instance read at a position names it first, and another after.
    let placed = "  at:\n    pos: w - 64\n    size: w\n  next:\n    pos: 1\n    size: w\n";
    let plan = lowered(&with_heavy("", placed)).plan;
    assert_eq!(
        read(&plan, &file(1)),
        "1: t/n 0..1, t/at 1..66, t/next 1..66"
    );
    assert_eq!(
        read(&plan, &file(3)),
        "1: t/n 0..1, t/at 131..326, t/next 1..196"
    );
}

#[test]
fn a_value_is_written_out_where_keeping_it_would_be_another_number() {
    // What is checked of a field names the field: a value of it cannot
    // be worked out before the field is read.
    let own = format!("  own:\n    value: '{}'\n", sum("(x & 3)", 65));
    let checked = "  - id: x\n    type: u1\n    valid:\n      expr: own == 130\n";
    let plan = lowered(&with_heavy(checked, &own)).plan;
    assert_eq!(read(&plan, &[0, 2]), "2: t/n 0..1, t/x 1..2");
    assert_eq!(read(&plan, &[2, 6]), "2: t/n 0..1, t/x 1..2");
    assert_eq!(read(&plan, &[2, 1]), "no match");
    // A value that depends on where the stream is, named where an
    // instance is read: it is worked out there, not before.
    let here = format!("  p:\n    value: '{}'\n", sum("(_io.pos & 3)", 65));
    let placed = format!("{here}  at:\n    pos: 6\n    size: p\n");
    let plan = lowered(&with_heavy("", &placed)).plan;
    assert_eq!(read(&plan, &file(0)), "1: t/n 0..1, t/at 6..136");
    // A value that divides by what may be zero is worked out only where
    // it is used: a file in which the field is not read matches.
    let divided = format!("  d:\n    value: '{}'\n", sum("(6 / n)", 65));
    let used = "  - id: x\n    size: d\n    if: n != 0\n";
    let plan = lowered(&with_heavy(used, &divided)).plan;
    assert_eq!(read(&plan, &file(0)), "1: t/n 0..1");
    assert_eq!(read(&plan, &file(1)), "391: t/n 0..1, t/x 1..391");
    assert_eq!(read(&plan, &file(4)), "66: t/n 0..1, t/x 1..66");
    assert_eq!(read(&plan, &file(7)), "1: t/n 0..1, t/x 1..1");
}

#[test]
fn a_value_given_back_to_what_reads_the_structure_is_the_same() {
    // The value is worked out where the rule of its type ends, for the
    // type that reads it: nothing is put before a field there.
    let seq = "seq:\n      - id: n\n        type: u1\n";
    let w = format!("instances:\n      w:\n        value: '{}'\n", heavy());
    let header = format!("types:\n  header:\n    {seq}    {w}");
    let fields = "seq:\n  - id: h\n    type: header\n  - id: x\n    size: h.w\n";
    let plan = lowered(&format!("meta:\n  id: t\n{fields}{header}")).plan;
    for n in 0..=255usize {
        let end = 1 + 65 * (n & 3);
        let input = file(n as u8);
        let found = read(&plan, &input);
        assert!(found.starts_with(&format!("{end}: ")), "{n}: {found}");
        assert!(found.ends_with(&format!("t/x 1..{end}")), "{n}: {found}");
        if end > 1 {
            assert_eq!(read(&plan, &input[..end - 1]), "no match", "{n}");
        }
    }
}

/// What a plan reads of a file of these first bytes, and many more.
fn read_of(plan: &Plan, first: &[u8]) -> String {
    read(plan, &[first, &[b'x'; 800]].concat())
}

#[test]
fn a_value_kept_is_that_of_its_own_structure() {
    let (of_n, of_m) = (sum("(n & 3)", 65), sum("(m & 3)", 65));
    let head = "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: inner\n    type: s\n";
    let own = format!("instances:\n  w:\n    value: '{of_n}'\n");
    let inner = format!("    instances:\n      w:\n        value: '{of_m}'\n");
    // Two structures have a heavy value of the same name. The one that
    // holds the other names both: each is its own.
    let fields = "  - id: x\n    size: inner.w\n  - id: y\n    size: w\n";
    let seq = "    seq:\n      - id: m\n        type: u1\n";
    let plan = lowered(&format!("{head}{fields}{own}types:\n  s:\n{seq}{inner}")).plan;
    for (n, m) in [(1, 2), (2, 1), (0, 3), (3, 0)] {
        let (x, y) = (2 + 65 * m as usize, 2 + 65 * (m + n) as usize);
        let expected =
            format!("{y}: t/n 0..1, t/inner 1..2, t::s/m 1..2, t/x 2..{x}, t/y {x}..{y}");
        assert_eq!(read_of(&plan, &[n, m]), expected);
    }
    // The one that is held names both, its own after the other's.
    let seq =
        format!("{seq}      - id: x\n        size: _root.w\n      - id: z\n        size: w\n");
    let fields = "  - id: y\n    size: w\n";
    let plan = lowered(&format!("{head}{fields}{own}types:\n  s:\n{seq}{inner}")).plan;
    for (n, m) in [(1, 2), (2, 1), (0, 3), (3, 0)] {
        let x = 2 + 65 * n as usize;
        let z = x + 65 * m as usize;
        let y = z + 65 * n as usize;
        let inside = format!("t/inner 1..{z}, t::s/m 1..2, t::s/x 2..{x}, t::s/z {x}..{z}");
        assert_eq!(
            read_of(&plan, &[n, m]),
            format!("{y}: t/n 0..1, {inside}, t/y {z}..{y}")
        );
    }
}

#[test]
fn a_value_that_reads_an_element_again_is_written_out() {
    // A heavy value that names an element of a repeated field: the
    // element is read again before the field that names the value, and
    // the value is that of the element.
    let w = format!("(arr[1] & 3) + {}", sum("(n & 3)", 65));
    let arr = "  - id: arr\n    type: u1\n    repeat: expr\n    repeat-expr: 2\n";
    let fields = "  - id: x\n    size: w\n  - id: y\n    size: w\n";
    let source = format!(
        "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n{arr}{fields}instances:\n  w:\n    value: '{w}'\n"
    );
    let plan = lowered(&source).plan;
    for (n, a) in [(0, 0), (0, 3), (1, 2), (3, 1)] {
        let w = (a + 65 * n) as usize;
        let expected = format!(
            "{}: t/n 0..1, t/arr 1..3, t/arr 1..2, t/arr 2..3, t/x 3..{}, t/y {}..{}",
            3 + 2 * w,
            3 + w,
            3 + w,
            3 + 2 * w
        );
        assert_eq!(read_of(&plan, &[n, 7, a]), expected);
    }
}
