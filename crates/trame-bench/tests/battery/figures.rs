//! The figures of the scorer, and how a truth stands to others by each.

use std::num::NonZero;

use trame_bench::battery::figures::{FIGURES, Figures, Stands, median, ranking};
use trame_bench::battery::measure::scored;
use trame_bench::battery::run;
use trame_bench::battery::table::DEVELOPMENT;
use trame_score::Files;

/// Figures by their names.
pub fn figures(all: &[(&str, f64)]) -> Figures {
    Figures(
        all.iter()
            .map(|(name, bits)| (name.to_string(), *bits))
            .collect(),
    )
}

#[test]
fn a_truth_is_above_the_same_as_or_behind_each_of_the_others() {
    let stands = Stands::of([3.0, -1.0, 0.0, 0.5, -8.0, -2.0]);
    assert_eq!((stands.ahead, stands.same, stands.behind), (2, 1, 3));
    // The median of the bits by which it is behind is over those that it
    // is behind only.
    assert_eq!((stands.behind_by, stands.others()), (Some(2.0), 6));
    assert_eq!(Stands::of([1.0]).behind_by, None);
    assert_eq!(Stands::of([]), Stands::default());
    assert_eq!(median(vec![4.0, 1.0, 9.0, 2.0]), Some(3.0));
    assert_eq!(median(vec![]), None);
}

#[test]
fn two_descriptions_are_set_against_one_another_by_the_figures_that_rank() {
    let one = figures(&[
        ("bits, seen", 1e6),
        ("evidence, seen", 12.0),
        ("determined, seen", 9.0),
    ]);
    let other = figures(&[
        // As much, but for the order in which the bits were added.
        ("bits, seen", 1e6 + 1e-6),
        ("evidence, seen", 14.5),
        ("evidence, held", 3.0),
        ("determined, seen", 1.0),
    ]);
    let ahead = figures(&[("bits, seen", 0.0), ("evidence, seen", -2.5)]);
    assert_eq!(one.ahead_of(&other), ahead);
    // Every figure that ranks is told, the ones that nobody has too.
    let all = Stands::all([ahead].iter());
    let names: Vec<&str> = ranking().map(|figure| figure.name).collect();
    assert_eq!(all.len(), names.len());
    assert!(names.iter().all(|name| all.contains_key(*name)));
    assert_eq!(all["bits, seen"].same, 1);
    assert_eq!(all["evidence, seen"].behind, 1);
    assert_eq!(all["evidence, held"].others(), 0);
}

#[test]
fn the_figures_are_those_of_the_scorer_over_all_the_files() {
    let names: std::collections::BTreeSet<&str> =
        FIGURES.iter().map(|figure| figure.name).collect();
    assert_eq!(names.len(), FIGURES.len(), "each has a name of its own");
    let format = DEVELOPMENT[0].format().unwrap();
    let files = format.files(12, NonZero::new(2).unwrap());
    let files: Vec<Vec<u8>> = (files.into_iter())
        .map(|file| file.unwrap().bytes)
        .collect();
    let all: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
    let (seen, real) = all.split_at(8);
    // Two files more are kept out, that the truth refuses.
    let held = [real, &[&b"no"[..], &files[0][..files[0].len() - 1]]].concat();
    let truth = run::measured(&format.truth, format.reader(), seen, &held, &[]);
    let score = scored(&format.truth, &Files { seen, held: &held }).unwrap();
    assert_eq!((score.held.files, score.held.possible), (6, 4));
    let held = &score.held;
    let expected = figures(&[
        (
            "bits, seen",
            score.null_bits - score.data_bits - score.description_bits,
        ),
        ("bits, held", held.null_bits - held.bits),
        ("evidence, seen", score.structure.evidence_bits),
        // Which of all the files kept out it reads, four of six.
        ("evidence, held", held.structure.evidence_bits),
        ("determined, seen", score.structure.determined_bits / 8.0),
        ("determined, held", held.structure.determined_bits / 6.0),
    ]);
    assert_eq!(truth.figures, expected);
    assert_eq!(expected.0.len(), FIGURES.len());
    let determined = held.structure.determined_bits;
    let which = 7f64.log2() + 15f64.log2();
    assert!((held.structure.evidence_bits - (determined - which)).abs() < 1e-9);
    // With no file kept out, nothing is said of them.
    let alone = run::measured(&format.truth, format.reader(), seen, &[], &[]);
    let names: Vec<&String> = alone.figures.0.keys().collect();
    assert_eq!(names, ["bits, seen", "determined, seen", "evidence, seen"]);
}
