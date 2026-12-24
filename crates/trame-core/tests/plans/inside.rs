//! A plan run inside another run, by what reads a type with a plan of its
//! own: the steps it takes, how deep it may go, and what making it for its
//! arguments costs.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use trame_core::found::Found;
use trame_core::plan::build::*;
use trame_core::plan::{
    Broken, Error, Functions, Given, Left, MAX_DEPTH, MOST_MADE, Num, Op, Plan, Reader, Ready,
    Rule, most_steps, run_explained_with, run_with,
};

fn one(body: Op) -> Plan {
    let rule = Rule {
        name: "rule".into(),
        params: 0,
        slots: 1,
        body,
        gives: Vec::new(),
    };
    Plan {
        rules: vec![rule],
        fields: vec!["a".into()],
    }
}

/// Parentheses inside one another, and nothing else.
fn nests() -> Plan {
    let inside = seq([lit(b"("), call(0, []), lit(b")")]);
    one(field(0, choice([inside, seq([])])))
}

fn nested(deep: usize) -> Vec<u8> {
    [vec![b'('; deep], vec![b')'; deep]].concat()
}

#[test]
fn a_run_inside_another_is_the_same_run_within_what_is_left() {
    let ready = Ready::new(nests()).unwrap();
    assert_eq!(ready.plan(), &nests());
    let none = Functions::new();
    for input in [&nested(20)[..], b"(()", b"", b"()(", b")"] {
        let (answer, work, steps) = run_with(&nests(), input, most_steps(input.len()), &none);
        let again = ready.run_with(input, most_steps(input.len()), &none);
        assert_eq!(again, (answer.clone(), work, steps));
        // As many steps as it takes, and one more or one fewer.
        for more in [0, 1] {
            let mut left = Left {
                steps: steps + more,
                levels: MAX_DEPTH,
            };
            let inside = ready.run_inside(input, &none, &mut left);
            assert_eq!(inside, (answer.clone(), work));
            assert_eq!((left.steps, left.levels), (more, MAX_DEPTH));
        }
        let mut left = Left {
            steps: steps - 1,
            levels: MAX_DEPTH,
        };
        let (inside, _) = ready.run_inside(input, &none, &mut left);
        assert_eq!(inside, Err(Error::TooManySteps { most: steps - 1 }));
        assert_eq!(left.steps, 0);
        // And where it stopped.
        let mut left = Left {
            steps,
            levels: MAX_DEPTH,
        };
        let told = ready.run_explained_inside(input, &none, &mut left);
        assert_eq!(told, run_explained_with(&nests(), input, &none));
        assert_eq!(left.steps, 0);
    }
    let wrong = one(call(1, []));
    let refused = run_with(&wrong, b"", 9, &none).0;
    assert_eq!(Err(Error::Plan(Ready::new(wrong).unwrap_err())), refused);
}

#[test]
fn a_run_inside_another_starts_as_deep_as_that_one_is() {
    let ready = Ready::new(nests()).unwrap();
    // The fewest levels that so many parentheses need.
    let needs = |deep: usize| {
        let enough = |levels: &usize| {
            let steps = 1 << 20;
            let mut left = Left {
                steps,
                levels: *levels,
            };
            let run = ready.run_inside(&nested(deep), &Functions::new(), &mut left);
            match run.0 {
                Ok(Some(_)) => true,
                Err(Error::TooDeep) => false,
                other => panic!("{other:?}"),
            }
        };
        (0..=MAX_DEPTH).find(enough)
    };
    let (none, one) = (needs(0).unwrap(), needs(1).unwrap());
    assert_eq!(none, ready.plan().rules[0].depth());
    assert!(one > none && none > 0);
    let deepest = (MAX_DEPTH - none) / (one - none);
    assert_eq!(needs(7), Some(none + 7 * (one - none)));
    assert_eq!(needs(deepest), Some(none + deepest * (one - none)));
    assert_eq!(needs(deepest + 1), None);
    let whole = |deep: usize| run_with(&nests(), &nested(deep), 1 << 20, &Functions::new()).0;
    assert!(matches!(whole(deepest), Ok(Some(_))));
    assert_eq!(whole(deepest + 1), Err(Error::TooDeep));
}

/// Takes 100 steps to make, and reads a byte that is not `x`.
struct Made;

impl Reader for Made {
    fn read(&self, bytes: &[u8]) -> Result<(usize, Found), String> {
        match bytes.first() {
            Some(b'x') => Err("it is x".into()),
            _ => Ok((1, Found::null())),
        }
    }

    fn making(&self) -> u64 {
        100
    }
}

#[test]
fn what_takes_steps_to_make_is_counted_once_for_its_arguments() {
    let functions = Functions::new()
        .with_type("made", |_| Ok(Box::new(Made)))
        .with_type("other", |_| Ok(Box::new(Made)))
        .with_type("free", |_| Ok(Box::new(|_: &[u8]| Ok((1, Found::null())))));
    let read = |name: &str, arg: Num| typed(name, [Given::Int(arg)], [], skip(Num::Left));
    let ran = |body: Op, input: &[u8], most: u64| {
        let (answer, _, steps) = run_with(&one(body), input, most, &functions);
        (answer.map(|parsed| parsed.is_some()), steps)
    };
    let steps = |body: Op| {
        let (answer, steps) = ran(body, b"abcd", 1 << 20);
        assert_eq!(answer, Ok(true));
        steps
    };
    let four = |name: &str| seq([0, 0, 0, 0].map(|arg| read(name, num(arg))));
    let free = steps(four("free"));
    assert_eq!(steps(four("made")), free + 100);
    // Again for each list of arguments, which the file may give.
    let each = |name: &str| seq([0, 1, 0, 2].map(|arg| read(name, num(arg))));
    assert_eq!(steps(each("made")), free + 300);
    // It is asked at the end too, where there is none.
    let places = |name: &str| many(read(name, Num::Pos));
    assert_eq!(steps(places("made")), steps(places("free")) + 500);
    // And for each type.
    let two = seq(["made", "other", "made", "other"].map(|name| read(name, num(0))));
    assert_eq!(steps(two), free + 200);
    // Whether the bytes are the type or not, and whatever is tried after.
    let tried = || choice([read("made", num(0)), read("free", num(0))]);
    assert_eq!(ran(tried(), b"x", 1 << 20), (Ok(true), 103));
    let twice = seq([ahead(tried()), ahead(tried())]);
    assert_eq!(ran(twice, b"x", 1 << 20), (Ok(true), 105));

    // A run without so many gives up as any other.
    let most = steps(four("made"));
    assert_eq!(ran(four("made"), b"abcd", most), (Ok(true), most));
    for most in [2, 60, 100, most - 1] {
        let gave_up = Err(Error::TooManySteps { most });
        assert_eq!(ran(four("made"), b"abcd", most), (gave_up, most));
    }
    // Even when nothing else would have been asked of it.
    let last = || read("made", num(0));
    assert_eq!(ran(last(), b"a", 102), (Ok(true), 102));
    let gave_up = Err(Error::TooManySteps { most: 101 });
    assert_eq!(ran(last(), b"a", 101), (gave_up, 101));
    let gone = run_with(&one(read("gone", num(0))), b"a", 9, &functions).0;
    let missing = Broken::TypeNotGiven("gone".into());
    assert_eq!(gone, Err(Error::Function(missing)));
}

#[test]
fn what_takes_steps_to_make_is_kept_by_the_run_up_to_a_bound() {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    let functions = Functions::new().with_type("made", move |_| {
        count.fetch_add(1, Ordering::Relaxed);
        Ok(Box::new(Made))
    });
    // A type for each byte, handed where it stands among so many of them.
    let ran = |among: usize, times: usize| {
        let at = Num::Pos % num(among as i64);
        let read = many(typed("made", [Given::Int(at)], [], skip(Num::Left)));
        asked.store(0, Ordering::Relaxed);
        let input = vec![0; times];
        let (answer, _, steps) = run_with(&one(read), &input, 1 << 20, &functions);
        assert_eq!(answer.unwrap().unwrap().end, times);
        (asked.load(Ordering::Relaxed), steps)
    };
    let times = 3 * MOST_MADE;
    // Each is made once, for the run: another makes it again.
    let (made, once) = ran(1, times);
    assert_eq!((made, ran(1, times)), (1, (1, once)));
    let more = |made: usize| once + 100 * (made as u64 - 1);
    assert_eq!(ran(MOST_MADE, times), (MOST_MADE, more(MOST_MADE)));
    // One more, and each is gone when it is asked for again: it is made
    // again, and counted again. It is asked at the end too.
    assert_eq!(ran(MOST_MADE + 1, times), (times + 1, more(times + 1)));
}
