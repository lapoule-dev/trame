//! What the benches of this crate share: how a time is taken and printed.
//!
//! Each time is that of the fastest sample: what else runs on the machine
//! only ever adds to a time. `TRAME_BENCH_MS` sets how long a sample lasts
//! (default 20) and `TRAME_BENCH_SAMPLES` how many are taken (default 25).
//! The calls timed together are sampled in turn, one sample of each per
//! round, so that a busy moment of the machine does not fall on one alone.

use std::hint::black_box;
use std::time::{Duration, Instant};

pub struct Timer {
    pub sample: Duration,
    pub samples: usize,
    /// One quick pass, to know that everything still runs.
    pub quick: bool,
}

impl Timer {
    /// The timer of a bench. `cargo bench` passes `--bench`; `cargo test
    /// --benches` does not, and then one quick pass is enough.
    pub fn from_args() -> Timer {
        match std::env::args().any(|arg| arg == "--bench") {
            true => Timer::from_env(),
            false => Timer {
                sample: Duration::ZERO,
                samples: 1,
                quick: true,
            },
        }
    }

    fn from_env() -> Timer {
        let number = |name: &str, default: u64| {
            std::env::var(name)
                .ok()
                .and_then(|text| text.parse().ok())
                .unwrap_or(default)
        };
        Timer {
            sample: Duration::from_millis(number("TRAME_BENCH_MS", 20)),
            samples: number("TRAME_BENCH_SAMPLES", 25) as usize,
            quick: false,
        }
    }

    /// The time of one call of each of `calls`, in nanoseconds: that of its
    /// fastest sample. Samples are taken in turn, one of each per round.
    pub fn time(&self, calls: &mut [Call<'_>]) -> Vec<f64> {
        let batch = |call: &mut Call<'_>, count: u64| {
            let start = Instant::now();
            for _ in 0..count {
                call();
            }
            start.elapsed()
        };
        // For each, as many calls as fill one sample.
        let counts: Vec<u64> = calls
            .iter_mut()
            .map(|call| {
                let mut count = 1;
                while batch(call, count) < self.sample && count < 1 << 30 {
                    count *= 2;
                }
                count
            })
            .collect();
        let mut best = vec![f64::INFINITY; calls.len()];
        for _ in 0..self.samples {
            for (index, call) in calls.iter_mut().enumerate() {
                let nanos = batch(call, counts[index]).as_nanos() as f64 / counts[index] as f64;
                best[index] = best[index].min(nanos);
            }
        }
        best
    }
}

/// Something to time.
pub type Call<'a> = Box<dyn FnMut() + 'a>;

pub fn call<'a, T>(mut work: impl FnMut() -> T + 'a) -> Call<'a> {
    Box::new(move || {
        black_box(work());
    })
}

pub fn pretty_time(nanos: f64) -> String {
    match nanos {
        n if n < 1e3 => format!("{n:.0} ns"),
        n if n < 1e6 => format!("{:.1} µs", n / 1e3),
        n => format!("{:.2} ms", n / 1e6),
    }
}

/// A sample file of `crates/trame-core/tests/data`.
pub fn sample(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../trame-core/tests/data/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(&path).unwrap_or_else(|error| panic!("{path}: {error}"))
}
