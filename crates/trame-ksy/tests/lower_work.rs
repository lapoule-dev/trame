//! What a description says in a few lines and a plan once wrote as a power
//! of their number: conditions that follow one another, each the else side
//! of the one before. They are lowered whatever their number, and read on
//! bytes.
//!
//! Every lowering here runs apart and is given a time: a test ends on its
//! own, whatever the lowering does.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;
use std::{panic, thread};

use trame_core::lower::{Lowered, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan::{self, Plan};
use trame_ksy::import::import;

/// How long a lowering may take before it is said not to end: many times
/// what the longest one here takes on a busy machine.
const LIMIT: Duration = Duration::from_secs(30);

/// What lowering a description gives. It runs apart, and is left behind
/// if it has not ended in time.
fn lower_in_time(source: &str) -> Result<Lowered, Vec<Unsupported>> {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![vec![]],
    };
    let (done, found) = mpsc::channel();
    let apart = thread::spawn(move || drop(done.send(lower(&library))));
    match found.recv_timeout(LIMIT) {
        Ok(given) => given,
        Err(RecvTimeoutError::Timeout) => panic!("the lowering has not ended after {LIMIT:?}"),
        // It panicked, and so does the test.
        Err(RecvTimeoutError::Disconnected) => panic::resume_unwind(apart.join().unwrap_err()),
    }
}

fn lowered(source: &str) -> Lowered {
    lower_in_time(source).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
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
