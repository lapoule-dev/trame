//! Work that runs apart: in a time that is given, or on a stack that is.

use std::panic::resume_unwind;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

/// How long work may take before it is said not to end: far more than any
/// takes, on a busy machine too.
const LIMIT: Duration = Duration::from_secs(300);

/// What this gives. It is left behind if it has not ended in time: a test
/// ends whatever the code does.
#[track_caller]
pub fn in_time<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, found) = mpsc::channel();
    let apart = thread::spawn(move || done.send(work()));
    match found.recv_timeout(LIMIT) {
        Ok(given) => given,
        Err(RecvTimeoutError::Timeout) => panic!("it has not ended after {LIMIT:?}"),
        // It panicked, and so does the test.
        Err(RecvTimeoutError::Disconnected) => resume_unwind(apart.join().unwrap_err()),
    }
}

/// What this gives on a stack of so many bytes. A stack that is too short
/// ends the program: far less than a call for each level would take says
/// that there is none.
pub fn on_a_stack_of<T: Send>(bytes: usize, work: impl FnOnce() -> T + Send) -> T {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(bytes);
        thread.spawn_scoped(scope, work).unwrap().join().unwrap()
    })
}

/// What this gives on the stack of an ordinary thread: 2 MiB is what Rust
/// gives one by default. `TRAME_TEST_STACK`, in bytes, is there to measure
/// how much is really needed.
pub fn on_an_ordinary_stack<T: Send>(work: impl FnOnce() -> T + Send) -> T {
    let asked = std::env::var("TRAME_TEST_STACK").ok();
    let asked = asked.and_then(|size| size.parse().ok());
    on_a_stack_of(asked.unwrap_or(2 << 20), work)
}
