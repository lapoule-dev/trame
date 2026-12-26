//! How a bench prints what it timed over one input.

use super::timer::{Call, Timer, call, pretty_time};

/// The times of several parsers over one input, a line each.
pub struct Table<'a> {
    timer: &'a Timer,
    bytes: usize,
    /// What the lines are, and what the first of them is.
    names: [&'a str; 2],
    /// The name of each line and what its parser does.
    rows: Vec<(String, String)>,
    calls: Vec<Call<'a>>,
}

impl<'a> Table<'a> {
    /// Prints the title, and what is known of the input beside its size.
    pub fn new(timer: &'a Timer, title: &str, bytes: usize, found: &str) -> Table<'a> {
        println!("\n### {title}\n\n{bytes} bytes, {found}.\n");
        Table {
            timer,
            bytes,
            names: ["Parser", "compiled"],
            rows: Vec::new(),
            calls: Vec::new(),
        }
    }

    /// What its lines are, and what the first is, when these are not parsers
    /// next to a compiled one.
    #[allow(dead_code)]
    pub fn named(self, names: [&'a str; 2]) -> Table<'a> {
        Table { names, ..self }
    }

    /// A line. The first is what the others are compared with: it is timed
    /// whatever `TRAME_BENCH_ONLY` says.
    pub fn row<T>(&mut self, name: &str, does: &str, work: impl FnMut() -> T + 'a) {
        let skipped = std::env::var("TRAME_BENCH_ONLY").is_ok_and(|only| !name.contains(&only));
        if self.rows.is_empty() || !skipped {
            self.rows.push((name.to_string(), does.to_string()));
            self.calls.push(call(work));
        }
    }

    /// Times every line and prints the table.
    pub fn print(mut self) {
        let times = self.timer.time(&mut self.calls);
        let ours = times[0];
        let [name, first] = self.names;
        println!("| {name} | What it does | Time | MiB/s | Against {first} |");
        println!("|---|---|---:|---:|---:|");
        for ((name, does), nanos) in self.rows.into_iter().zip(times) {
            let rate = self.bytes as f64 / (1 << 20) as f64 / (nanos / 1e9);
            let rate = if rate >= 100_000.0 {
                "—".to_string()
            } else {
                format!("{rate:.0}")
            };
            let against = match nanos / ours {
                ratio if ratio >= 100.0 => format!("{ratio:.0}"),
                ratio if ratio >= 10.0 => format!("{ratio:.1}"),
                ratio if ratio >= 0.1 => format!("{ratio:.2}"),
                ratio => format!("{ratio:.3}"),
            };
            println!(
                "| {name} | {does} | {} | {rate} | ×{against} |",
                pretty_time(nanos)
            );
        }
    }
}
