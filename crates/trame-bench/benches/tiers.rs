//! What the tier rule expects next to what is measured, over the files of
//! the corpus and the plans of Kaitai's gallery.
//!
//! ```sh
//! cargo bench -p trame-bench --bench tiers -- <store> <descriptions>
//! ```
//!
//! prints one line for the runs of the reference engine and one for
//! compiling: how many were timed, and the expected time over the measured
//! one, for the tenth, the half and nine tenths of them. The rule compares
//! the two times: what matters is that the two lines tell the same thing.
//! Two more lines are of what makes a file from its values: what code saves,
//! over the files of a type together, and compiling it.
//! Each time is the best of several, up to 150 ms. Without the two
//! directories nothing is timed.

use std::collections::BTreeMap;
use std::hint::black_box;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use trame_cli::corpus::{manifest, read, store};
use trame_cli::{Engine, Parser, Put};
use trame_core::lower::lower;
use trame_core::model::Library;
use trame_core::plan::{Functions, Plan, Ready, most_steps};
use trame_core::write::Writer;
use trame_core::write::writing::Writing;
use trame_jit::write::tier::{Tiered, saved};
use trame_jit::{Units, tier};

fn best(mut run: impl FnMut()) -> Duration {
    let (start, mut best) = (Instant::now(), Duration::MAX);
    for _ in 0..200 {
        let from = Instant::now();
        run();
        best = best.min(from.elapsed());
        if start.elapsed() > Duration::from_millis(150) {
            break;
        }
    }
    best
}

fn line(what: &str, mut ratios: Vec<f64>) {
    ratios.sort_by(f64::total_cmp);
    let at = |tenths: usize| ratios[(ratios.len() - 1) * tenths / 10];
    let (low, half, high) = (at(1), at(5), at(9));
    let count = ratios.len();
    println!("| {what} | {count} | {low:.2} | {half:.2} | {high:.2} |");
}

fn main() {
    let args: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| a != "--bench")
        .collect();
    let [files, descriptions] = &args[..] else {
        println!("tiers: give the store of the corpus and the descriptions");
        return;
    };
    let descriptions = Path::new(descriptions);
    let entries = concat!(env!("CARGO_MANIFEST_DIR"), "/../../corpus/manifest.tsv");
    let entries = manifest::parse(&std::fs::read(entries).unwrap()).unwrap();

    let mut plans: BTreeMap<String, Plan> = BTreeMap::new();
    let mut libraries: BTreeMap<String, Library> = BTreeMap::new();
    for path in trame_ksy::gallery::ksy_files(descriptions).unwrap() {
        let kind = path.strip_prefix(descriptions).unwrap().to_string_lossy();
        let Ok(found) = trame_ksy::check::check_from(&path, &[descriptions]) else {
            continue;
        };
        if let Ok(lowered) = lower(&found.library) {
            plans.insert(kind.to_string(), lowered.plan);
            libraries.insert(kind.into_owned(), found.library);
        }
    }
    for entry in &entries {
        let lowered = read::text(&entry.kind).and_then(|(_, library)| lower(&library).ok());
        plans.extend(lowered.map(|lowered| (entry.kind.clone(), lowered.plan)));
    }

    let over = |expected: Duration, took: Duration| expected.as_secs_f64() / took.as_secs_f64();
    let runs = entries.iter().filter_map(|entry| {
        let ready = Ready::new(plans.get(&entry.kind)?.clone()).ok()?;
        let input = std::fs::read(store::place(Path::new(files), entry)).ok()?;
        let run = || ready.run_with(&input, most_steps(input.len()), &Functions::new());
        let work = run().1;
        let took = best(|| drop(black_box(run())));
        Some(over(tier::reference(work, 1), took))
    });
    println!("| | Timed | A tenth | Half | Nine tenths |\n|---|---:|---:|---:|---:|");
    line("a run of the reference engine", runs.collect());
    let compiled = plans.values().filter_map(|plan| {
        let expected = Units::new().cost(plan).ok()?;
        Units::new().compile(plan).ok()?;
        let took = best(|| drop(black_box(Units::new().compile(plan))));
        Some(over(expected, took))
    });
    line("compiling a plan", compiled.collect());
    let (mut saves, mut compiled) = (Vec::new(), Vec::new());
    for (kind, library) in &libraries {
        let lowered = lower(library).unwrap();
        let writing = Arc::new(Writing::of(library, &lowered));
        let compile = |units: Units| units.compile_writing(Arc::clone(&writing));
        let Ok(program) = compile(Units::new()) else {
            continue;
        };
        let expected = Tiered::new(Arc::clone(&writing), Arc::new(Units::new())).cost();
        if expected.is_zero() {
            continue;
        }
        let took = best(|| drop(black_box(compile(Units::new()))));
        compiled.push(over(expected, took));
        let Ok(parser) = Parser::new(library, Engine::Compiled) else {
            continue;
        };
        let writer = Writer::new(library, &lowered, Vec::new());
        let by_code = writer.clone().with_code(&program);
        let (mut values, mut times) = (0, [Duration::ZERO; 2]);
        for entry in entries.iter().filter(|entry| entry.kind == *kind) {
            let input = std::fs::read(store::place(Path::new(files), entry)).unwrap_or_default();
            let Ok(Some(fields)) = parser.fields(&input) else {
                continue;
            };
            let Ok(read) = parser.values(&input, &fields) else {
                continue;
            };
            let data = Put::from(read.contents.root());
            if writer.make(&data, None).is_ok() {
                values += data.count();
                for (time, writer) in times.iter_mut().zip([&writer, &by_code]) {
                    *time += best(|| drop(black_box(writer.make(&data, None))));
                }
            }
        }
        let [reference, code] = times;
        if values > 0 {
            // Without end when it saves nothing.
            saves.push(over(saved(values), reference.saturating_sub(code)));
        }
    }
    line("what code saves of the files of a type", saves);
    line("compiling what writes them", compiled);
}
