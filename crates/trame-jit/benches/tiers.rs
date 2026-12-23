//! When compiling a plan pays, and what the tier rule makes of it.
//!
//! ```sh
//! cargo bench -p trame-jit --bench tiers
//! ```
//!
//! prints three tables in Markdown: what the reference engine is asked and
//! takes for each known plan over its sample, what compiling each plan
//! takes, both next to what `trame_jit::tier` expects, and what the first
//! files cost a plan by when it is compiled.
//!
//! How a time is taken is in `timer`.

use std::sync::Arc;
use trame_core::plan::{Plan, known, run, run_counted};
use trame_jit::{Program, Tiered, Units, tier};

mod timer;
use timer::{Timer, call, pretty_time, sample};

fn plans() -> Vec<(&'static str, Plan, Vec<u8>)> {
    let licence = format!("{}/../../LICENSE", env!("CARGO_MANIFEST_DIR"));
    vec![
        ("PNG, `tiny.png`", known::png(), sample("tiny.png")),
        ("RIFF, `tiny.wav`", known::riff(), sample("tiny.wav")),
        ("JPEG, `tiny.jpg`", known::jpeg(), sample("tiny.jpg")),
        (
            "Base64, `tiny.png.b64`",
            known::base64(),
            sample("tiny.png.b64"),
        ),
        ("JSON, `sample.json`", known::json(), sample("sample.json")),
        ("YAML, `sample.yaml`", known::yaml(), sample("sample.yaml")),
        (
            "Lines of ASCII, `LICENSE`",
            known::ascii_lines(),
            std::fs::read(licence).unwrap(),
        ),
    ]
}

fn ratio(measured: f64, expected: f64) -> String {
    format!("{:.2}", expected / measured)
}

/// What a run asks of the reference engine, what it takes, and what the
/// tier rule expects it to take.
fn reference_table(timer: &Timer, plans: &[(&str, Plan, Vec<u8>)]) {
    println!("## The reference engine\n");
    println!(
        "| Plan and file | Bytes | Operations | Bytes in runs | Time | Expected | Expected / time |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|");
    let mut calls: Vec<_> = plans
        .iter()
        .map(|(_, plan, input)| call(move || run(plan, input).unwrap().map(|parsed| parsed.end)))
        .collect();
    let times = timer.time(&mut calls);
    for ((name, plan, input), time) in plans.iter().zip(times) {
        let (answer, work) = run_counted(plan, input);
        assert!(answer.unwrap().is_some(), "{name} does not match");
        let expected = tier::reference(work, 1).as_nanos() as f64;
        println!(
            "| {name} | {} | {} | {} | {} | {} | {} |",
            input.len(),
            work.ops,
            work.bytes,
            pretty_time(time),
            pretty_time(expected),
            ratio(time, expected)
        );
    }
}

/// What compiling a plan takes, and what the tier rule expects it to take.
fn compiling_table(timer: &Timer, plans: &[(&str, Plan, Vec<u8>)]) {
    println!("\n## Compiling\n");
    println!("| Plan | Units | Their size | Time | Expected | Expected / time |");
    println!("|---|---:|---:|---:|---:|---:|");
    let mut calls: Vec<_> = plans
        .iter()
        .map(|(_, plan, _)| call(move || Units::new().compile(plan).unwrap()))
        .collect();
    let times = timer.time(&mut calls);
    for ((name, plan, _), time) in plans.iter().zip(times) {
        let mut units: Vec<_> = plan.rules.iter().map(|rule| rule.unit()).collect();
        units.sort_by_key(|unit| *unit.key.bytes());
        units.dedup_by_key(|unit| unit.key);
        let expected = Units::new().cost(plan).unwrap().as_nanos() as f64;
        println!(
            "| {} | {} | {} | {} | {} | {} |",
            name.split(',').next().unwrap(),
            units.len(),
            units.iter().map(|unit| unit.size).sum::<usize>(),
            pretty_time(time),
            pretty_time(expected),
            ratio(time, expected)
        );
    }
}

/// The file before which a tiered plan is compiled, counting from one, when
/// it runs over the same file again and again; none within `files`.
fn compiled_before(plan: &Plan, input: &[u8], files: usize, announced: bool) -> Option<usize> {
    let tiered = Tiered::new(plan.clone(), Arc::new(Units::new())).unwrap();
    if announced {
        tiered.expect((files * input.len()) as u64);
    }
    (1..=files).find(|_| {
        tiered.run(input).unwrap();
        tiered.compiled()
    })
}

/// What the first files cost a plan nothing of which is compiled: in the
/// reference engine, compiled before the first file, and by the tier rule.
fn tier_table(timer: &Timer, plans: &[(&str, Plan, Vec<u8>)]) {
    println!("\n## The first files of a plan\n");
    println!("Time for all the files, compiling included, the plan being new.\n");
    println!(
        "| Plan and file | Files | Reference engine | Compiled first | Tiers | Compiled at file | Tiers, files announced | Compiled at file |"
    );
    println!("|---|---:|---:|---:|---:|---:|---:|---:|");
    let counts: &[usize] = if timer.quick {
        &[1, 100]
    } else {
        &[1, 10, 100, 1_000, 10_000]
    };
    let mut names = Vec::new();
    let mut calls = Vec::new();
    for (name, plan, input) in plans {
        for files in counts.iter().copied() {
            names.push((name, plan, input, files));
            calls.push(call(move || {
                (0..files)
                    .map(|_| run(plan, input).unwrap().map_or(0, |parsed| parsed.end))
                    .sum::<usize>()
            }));
            calls.push(call(move || {
                let program = Program::compile(plan).unwrap();
                let (mut spans, mut streams) = (Vec::new(), Vec::new());
                (0..files)
                    .map(|_| {
                        program
                            .run_into(input, &mut spans, &mut streams)
                            .unwrap()
                            .unwrap_or(0)
                    })
                    .sum::<usize>()
            }));
            for announced in [0, files * input.len()] {
                calls.push(call(move || {
                    let tiered = Tiered::new(plan.clone(), Arc::new(Units::new())).unwrap();
                    tiered.expect(announced as u64);
                    let (mut spans, mut streams) = (Vec::new(), Vec::new());
                    (0..files)
                        .map(|_| {
                            tiered
                                .run_into(input, &mut spans, &mut streams)
                                .unwrap()
                                .unwrap_or(0)
                        })
                        .sum::<usize>()
                }));
            }
        }
    }
    let times = timer.time(&mut calls);
    for ((name, plan, input, files), times) in names.iter().zip(times.chunks(4)) {
        // The file a plan is compiled at is the one after the last it ran
        // in the reference engine.
        let at = |announced: bool| match compiled_before(plan, input, *files, announced) {
            Some(file) => file.to_string(),
            None => "never".to_string(),
        };
        println!(
            "| {name} | {files} | {} | {} | {} | {} | {} | {} |",
            pretty_time(times[0]),
            pretty_time(times[1]),
            pretty_time(times[2]),
            at(false),
            pretty_time(times[3]),
            at(true)
        );
    }
}

fn main() {
    let timer = Timer::from_args();
    let plans = plans();
    println!("# Tiers: when compiling a plan pays\n");
    println!(
        "Samples of {} ms, the fastest of {}.\n",
        timer.sample.as_millis(),
        timer.samples
    );
    reference_table(&timer, &plans);
    compiling_table(&timer, &plans);
    let first: Vec<_> = plans
        .into_iter()
        .filter(|(name, _, _)| name.starts_with("JSON") || name.starts_with("PNG"))
        .collect();
    tier_table(&timer, &first);
}
