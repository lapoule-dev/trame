//! Many files read side by side: what is told, in which order, and that it
//! ends whatever happens to one of them.

use std::cell::RefCell;
use std::num::NonZero;
use std::ops::ControlFlow;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread::{current, sleep, yield_now};
use std::time::Duration;

use trame_cli::batch::{in_order, in_order_after};
use trame_cli::{Engine, Parser};
use trame_testing::drawn::drawn;
use trame_testing::lowering::library;
use trame_testing::tag;
use trame_testing::threads::in_time;

fn threads(count: usize) -> NonZero<usize> {
    NonZero::new(count).unwrap()
}

#[tag(drawn)]
#[test]
fn everything_is_told_once_and_in_order_until_it_is_enough() {
    in_time(|| {
        drawn(200, 80, |c| {
            let (count, jobs) = (c.below(60), 1 + c.below(8));
            let enough = c.below(80);
            // The others start at once, never, or after one that is long.
            let long = Duration::from_millis(1);
            let (alone, late) = (c.pick(&[Duration::ZERO, long, Duration::MAX]), c.below(60));
            let turns: Vec<usize> = (0..count).map(|_| c.below(40)).collect();
            let (told, begun) = (RefCell::new(Vec::new()), AtomicUsize::new(0));
            let work = |at: usize| {
                begun.fetch_add(1, Ordering::SeqCst);
                (0..turns[at]).for_each(|_| yield_now());
                if at == late {
                    sleep(long);
                }
                at * 3
            };
            in_order_after(alone, count, threads(jobs), work, |at, done| {
                assert_eq!(done, at * 3);
                told.borrow_mut().push(at);
                // None is far ahead of what is told: what waits is in memory.
                assert!(begun.load(Ordering::SeqCst) <= at + 1 + 4 * jobs);
                match at == enough {
                    true => ControlFlow::Break(()),
                    false => ControlFlow::Continue(()),
                }
            });
            let all: Vec<usize> = (0..count.min(enough + 1)).collect();
            assert_eq!(told.into_inner(), all);
        });
    });
}

#[test]
fn as_many_are_done_at_the_same_time_as_is_said() {
    in_time(|| {
        let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let work = |_| {
            most.fetch_max(1 + now.fetch_add(1, Ordering::SeqCst), Ordering::SeqCst);
            // Until the three are there: it does not end with fewer.
            while most.load(Ordering::SeqCst) < 3 {
                yield_now();
            }
            now.fetch_sub(1, Ordering::SeqCst);
        };
        let tell = |_, ()| ControlFlow::Continue(());
        in_order_after(Duration::ZERO, 20, threads(3), work, tell);
        assert_eq!(most.into_inner(), 3);
    });
}

/// The thread that calls does it all as long as others are not worth it, and
/// what is left alone whatever is said.
#[test]
fn threads_are_started_when_they_are_worth_it() {
    in_time(|| {
        let here = current().id();
        let elsewhere = |alone, count, jobs| {
            let mut elsewhere = Vec::new();
            let work = |_| current().id() != here;
            in_order_after(alone, count, threads(jobs), work, |at, other| {
                elsewhere.extend(other.then_some(at));
                ControlFlow::Continue(())
            });
            elsewhere
        };
        assert_eq!(elsewhere(Duration::MAX, 20, 3), [0; 0]);
        assert_eq!(elsewhere(Duration::ZERO, 20, 1), [0; 0]);
        assert_eq!(elsewhere(Duration::ZERO, 1, 3), [0; 0]);
        assert_eq!(elsewhere(Duration::ZERO, 5, 3), [0, 1, 2, 3, 4]);
    });
}

#[test]
fn a_panic_ends_it_all_and_leaves_no_thread_waiting() {
    for (at_work, at_tell) in [(Some(5), None), (None, Some(5)), (Some(0), None)] {
        in_time(move || {
            let work = |at: usize| assert_ne!(Some(at), at_work, "in the work");
            let tell = |at: usize, ()| {
                assert_ne!(Some(at), at_tell, "in what is told");
                ControlFlow::Continue(())
            };
            for alone in [Duration::ZERO, Duration::MAX] {
                let all = || in_order_after(alone, 100, threads(3), work, tell);
                assert!(catch_unwind(AssertUnwindSafe(all)).is_err());
            }
        });
    }
}

/// One parser for all the threads: what it compiles, it compiles for all.
#[test]
fn a_parser_reads_the_same_on_many_threads_as_on_one() {
    let source = "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: a, type: u2, repeat: expr, repeat-expr: n}, {id: s, type: strz, encoding: UTF-8}]
instances: {twice: {value: a.size * 2}}
";
    let files: Vec<Vec<u8>> = (0..64u8)
        .map(|n| [vec![n], vec![n; usize::from(n) * 2], b"end\0".to_vec()].concat())
        .collect();
    for engine in Engine::ALL {
        let read = |jobs: usize| {
            let parser = Parser::new(&library(source), engine).unwrap();
            parser.expect(files.iter().map(|file| file.len() as u64).sum());
            let mut all = Vec::new();
            let work = |at: usize| parser.parse(&files[at]).unwrap().expect("a match");
            in_order(files.len(), threads(jobs), work, |_, (end, data)| {
                all.push((end, data));
                ControlFlow::Continue(())
            });
            all
        };
        let one = read(1);
        assert_eq!(one[3].1, r#"{"n":3,"a":[771,771,771],"s":"end","twice":6}"#);
        assert_eq!(read(4), one, "{engine:?}");
    }
}
