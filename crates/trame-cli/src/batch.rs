//! Many files read side by side, by one parser: a file for each core.
//!
//! A [`Parser`](crate::Parser) is shared by the threads that use it: what it
//! compiles is compiled once for all of them, and none waits while it is.
//! What each file gives is told in the order of the files, whatever ends
//! first, so that a batch says the same on any number of cores.

use std::num::NonZero;
use std::ops::ControlFlow;
use std::sync::mpsc::channel;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// How many files a thread may be ahead of the one that is told next, on
/// average. What they give is in memory until then, so this bounds it.
const AHEAD: usize = 4;

/// How long a batch is worked on by the thread that calls before others are
/// started: about what it takes to start them. A batch that ends before is
/// not slowed down by them, and one that does not has lost no more than
/// that.
const ALONE: Duration = Duration::from_micros(100);

/// How many files are read at the same time when nothing says it: as many as
/// there are cores.
pub fn cores() -> NonZero<usize> {
    thread::available_parallelism().unwrap_or(NonZero::<usize>::MIN)
}

/// Where the threads are.
struct Turn {
    /// What is done next.
    next: usize,
    /// What is told next.
    told: usize,
    /// Nothing more is to be done.
    stopped: bool,
}

struct Turns {
    turn: Mutex<Turn>,
    moved: Condvar,
    count: usize,
    ahead: usize,
}

impl Turns {
    /// A thread that panics leaves three numbers that hold as they are.
    fn turn(&self) -> MutexGuard<'_, Turn> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The next one to do, once it is not too far ahead; none at the end.
    fn take(&self) -> Option<usize> {
        let far = |turn: &mut Turn| {
            !turn.stopped && turn.next < self.count && turn.next - turn.told >= self.ahead
        };
        let turn = self.moved.wait_while(self.turn(), far);
        let mut turn = turn.unwrap_or_else(PoisonError::into_inner);
        let at = turn.next;
        let some = !turn.stopped && at < self.count;
        turn.next += usize::from(some);
        some.then_some(at)
    }

    fn told(&self, count: usize) {
        self.turn().told = count;
        self.moved.notify_all();
    }

    fn stop(&self) {
        self.turn().stopped = true;
        self.moved.notify_all();
    }
}

/// Stops the threads when it goes, so that none waits for one that panicked.
struct Stops<'a>(&'a Turns);

impl Drop for Stops<'_> {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// Does `work` for each number below `count`, on at most so many threads,
/// and tells what each gave to `tell`, in the order of the numbers and on
/// the thread that calls. Nothing more is begun once `tell` breaks.
///
/// Threads are started when there is work for more than the time that this
/// takes. Until then the thread that calls does it: no work may wait for
/// another.
///
/// ```
/// use std::num::NonZero;
/// use std::ops::ControlFlow;
///
/// let mut squares = Vec::new();
/// let threads = NonZero::new(4).unwrap();
/// trame_cli::batch::in_order(5, threads, |n| n * n, |_, square| {
///     squares.push(square);
///     ControlFlow::Continue(())
/// });
/// assert_eq!(squares, [0, 1, 4, 9, 16]);
/// ```
///
/// # Panics
///
/// When `work` or `tell` does, or when the system gives no thread, once
/// every thread has ended.
pub fn in_order<T: Send>(
    count: usize,
    threads: NonZero<usize>,
    work: impl Fn(usize) -> T + Sync,
    tell: impl FnMut(usize, T) -> ControlFlow<()>,
) {
    in_order_after(ALONE, count, threads, work, tell);
}

/// [`in_order`], with the threads started once this has been spent: at once
/// when it is nothing.
pub fn in_order_after<T: Send>(
    alone: Duration,
    count: usize,
    threads: NonZero<usize>,
    work: impl Fn(usize) -> T + Sync,
    mut tell: impl FnMut(usize, T) -> ControlFlow<()>,
) {
    let begun = Instant::now();
    let mut told = 0;
    // One that is left alone needs no other thread.
    while told < count && (threads.get().min(count - told) == 1 || begun.elapsed() < alone) {
        if tell(told, work(told)).is_break() {
            return;
        }
        told += 1;
    }
    let threads = threads.get().min(count - told);
    let turns = Turns {
        turn: Mutex::new(Turn {
            next: told,
            told,
            stopped: false,
        }),
        moved: Condvar::new(),
        count,
        ahead: threads * AHEAD,
    };
    let (turns, work) = (&turns, &work);
    thread::scope(|scope| {
        // Whatever ends this, the others are told to end.
        let _stops = Stops(turns);
        let (gives, given) = channel();
        for _ in 0..threads {
            let gives = gives.clone();
            scope.spawn(move || {
                while let Some(at) = turns.take() {
                    let stops = Stops(turns);
                    let done = work(at);
                    std::mem::forget(stops);
                    // Nobody listens any more.
                    if gives.send((at, done)).is_err() {
                        return;
                    }
                }
            });
        }
        drop(gives);
        let mut waiting: Vec<Option<T>> = Vec::new();
        waiting.resize_with(turns.ahead, || None);
        for (at, done) in given {
            waiting[at % turns.ahead] = Some(done);
            while let Some(done) = waiting[told % turns.ahead].take() {
                if tell(told, done).is_break() {
                    return;
                }
                told += 1;
                turns.told(told);
            }
        }
    });
}
