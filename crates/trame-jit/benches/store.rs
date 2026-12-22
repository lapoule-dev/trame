//! What a store on disk saves, and what it takes on disk.
//!
//! ```sh
//! cargo bench -p trame-jit --bench store
//! ```
//!
//! prints one table in Markdown: the time to make the program of each known
//! plan without a store, with an empty one and with a full one, with the
//! number and the size of the entries. The last row makes the programs of
//! all the plans through one `Units`.
//!
//! Each time is that of the fastest of `TRAME_BENCH_SAMPLES` rounds
//! (default 25). One call is timed at a time, since a store is empty only
//! once. The directory is under the temporary directory of the system.

use std::path::Path;
use std::time::{Duration, Instant};
use trame_core::plan::{Plan, known};
use trame_jit::{Counts, Units};

/// Makes the programs of `plans`, and says how long it took.
fn time(units: impl FnOnce() -> Units, plans: &[Plan], expected: Counts) -> Duration {
    let start = Instant::now();
    let units = units();
    let programs: Vec<_> = plans
        .iter()
        .map(|plan| units.compile(plan).unwrap())
        .collect();
    let time = start.elapsed();
    assert_eq!(units.counts(), expected);
    drop(programs);
    time
}

fn row(name: &str, plans: &[Plan], dir: &Path, rounds: usize) {
    let mut keys: Vec<_> = (plans.iter().flat_map(|plan| &plan.rules))
        .map(|rule| rule.unit().key)
        .collect();
    keys.sort();
    keys.dedup();
    let count = keys.len() as u64;
    let (mut compiled, mut taken) = (Counts::default(), Counts::default());
    (compiled.compiled, taken.taken) = (count, count);
    let mut best = [Duration::MAX; 3];
    for _ in 0..rounds {
        let _ = std::fs::remove_dir_all(dir);
        let stored = || Units::with_store(dir).unwrap();
        let times = [
            time(Units::new, plans, compiled),
            time(stored, plans, compiled),
            time(stored, plans, taken),
        ];
        for (best, time) in best.iter_mut().zip(times) {
            *best = time.min(*best);
        }
    }
    let size: u64 = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().metadata().unwrap().len())
        .sum();
    println!(
        "| {name} | {count} | {size} | {:.1?} | {:.1?} | {:.1?} | {:.1?} |",
        best[0],
        best[1],
        best[2],
        best[2] / count as u32,
    );
    std::fs::remove_dir_all(dir).unwrap();
}

fn main() {
    // `cargo test --benches` does not pass `--bench`: one round is enough
    // to know that everything still runs.
    let measured = std::env::args().any(|arg| arg == "--bench");
    let asked = std::env::var("TRAME_BENCH_SAMPLES").ok();
    let rounds = match measured {
        true => asked.and_then(|count| count.parse().ok()).unwrap_or(25),
        false => 1,
    };
    let dir = std::env::temp_dir().join(format!("trame-bench-store-{}", std::process::id()));
    let plans = [
        ("PNG", known::png()),
        ("RIFF", known::riff()),
        ("JPEG", known::jpeg()),
        ("Base64", known::base64()),
        ("JSON", known::json()),
        ("YAML", known::yaml()),
        ("Lines of ASCII", known::ascii_lines()),
        ("ZIP", known::zip()),
    ];
    println!("# Compiled units on disk\n");
    println!("The fastest of {rounds} rounds.\n");
    println!(
        "| Plan | Units | Bytes on disk | No store | Empty store | Full store | Full store, a unit |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|");
    for (name, plan) in &plans {
        row(name, std::slice::from_ref(plan), &dir, rounds);
    }
    let all = plans.map(|(_, plan)| plan);
    row("All of them", &all, &dir, rounds);
}
