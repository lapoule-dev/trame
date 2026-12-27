//! The measures, each on cases written by hand, and the run of a search on
//! a battery that was written.

use std::io::Write;
use std::num::NonZero;
use std::process::{Command, Stdio};

use trame_bench::battery::families::Family;
use trame_bench::battery::figures::{Figures, Stands};
use trame_bench::battery::format::{Format, Made, parser, read};
use trame_bench::battery::labels::{Inside, Part};
use trame_bench::battery::measure::{
    Boundaries, Lack, NoScore, Reach, Searched, TIME, TIME_LIMIT, best_of, each, limits, saved,
    scored, searched, share, told_apart,
};
use trame_bench::battery::none;
use trame_bench::battery::rng::Rng;
use trame_bench::battery::run::{
    self, Against, Asked, Document, Failed, GaveUp, Measured, Of, OfNone, Over, Run, bodies, mean,
    means, unpriced,
};
use trame_bench::battery::say::{constant, named, num, to_end, ty};
use trame_bench::battery::table::{Battery, DEVELOPMENT, Entry};
use trame_bench::battery::written;
use trame_cli::Parser;
use trame_core::model::{Attr, Library, What};
use trame_score::set::Set;
use trame_testing::tag;

use crate::command::{Scratch, battery};
use crate::figures::figures;
use crate::leaves::endless;

/// Fields that follow one another from the first byte, by where each ends.
fn fields(ends: &[usize]) -> Vec<Part> {
    let mut start = 0;
    let mut parts = Vec::new();
    for (leaf, end) in ends.iter().enumerate() {
        parts.push(Part {
            start,
            end: *end,
            leaf: Some(leaf),
            inside: Inside::Whole,
        });
        start = *end;
    }
    parts
}

fn counted(truth: &[usize], candidate: &[usize]) -> Boundaries {
    let mut counts = Boundaries::default();
    counts.add(&fields(truth), &fields(candidate));
    counts
}

fn close(one: f64, other: f64) -> bool {
    (one - other).abs() < 1e-12
}

#[test]
fn reading_every_file_or_none_tells_nothing_apart() {
    let apart = |read: u64, refused: u64| told_apart(share(read, 100), share(refused, 40));
    // The truth: every held file read, every wrong one refused.
    assert_eq!(apart(100, 40), Some(1.0));
    // The null reads everything, and a candidate that overfits nothing:
    // each has one share at its best, and both are at 0.
    assert_eq!(apart(100, 0), Some(0.0));
    assert_eq!(apart(0, 40), Some(0.0));
    assert_eq!(apart(50, 30), Some(0.25));
    // Refusing its own files and reading the others is below nothing.
    assert_eq!(apart(0, 0), Some(-1.0));
    // No held file, or no wrong one: nothing to tell apart.
    assert_eq!(told_apart(share(0, 0), share(40, 40)), None);
    assert_eq!(told_apart(share(100, 100), share(0, 0)), None);
    let format = of("a_1_1", "a", Vec::new());
    assert_eq!(run::apart(&format, &measured(50, 0.1)), Some(-0.25));
}

#[test]
fn the_bits_saved_are_a_share_of_those_of_the_null() {
    assert_eq!(saved(50.0, 100.0), Some(0.5));
    assert_eq!(saved(100.0, 100.0), Some(0.0));
    assert_eq!(saved(0.0, 100.0), Some(1.0));
    // A description that takes more than the null saves less than nothing.
    assert_eq!(saved(150.0, 100.0), Some(-0.5));
    // No file: nothing to save a share of.
    assert_eq!(saved(0.0, 0.0), None);
    assert_eq!(saved(10.0, 0.0), None);
}

#[test]
fn a_candidate_that_is_the_truth_has_every_boundary_and_every_field() {
    // Three fields of 4, 2 and 4 bytes.
    let counts = counted(&[4, 6, 10], &[4, 6, 10]);
    let exact = Boundaries {
        proposed: 2,
        real: 2,
        common: 2,
        fields: 3,
        exact: 3,
    };
    assert_eq!(counts, exact);
    assert_eq!(
        (counts.precision(), counts.recall()),
        (Some(1.0), Some(1.0))
    );
    assert_eq!((counts.f1(), counts.exact_share()), (Some(1.0), Some(1.0)));
}

#[test]
fn a_candidate_that_cuts_a_field_in_two_has_a_boundary_that_is_not_real() {
    // The field of 2 bytes is cut after its first.
    let counts = counted(&[4, 6, 10], &[4, 5, 6, 10]);
    let cut = Boundaries {
        proposed: 3,
        real: 2,
        common: 2,
        fields: 3,
        exact: 2,
    };
    assert_eq!(counts, cut);
    assert!(close(counts.precision().unwrap(), 2.0 / 3.0));
    assert_eq!(counts.recall(), Some(1.0));
    assert!(close(counts.f1().unwrap(), 0.8));
    assert!(close(counts.exact_share().unwrap(), 2.0 / 3.0));
}

#[test]
fn a_candidate_that_merges_two_fields_misses_a_boundary() {
    // The first two fields are one.
    let counts = counted(&[4, 6, 10], &[6, 10]);
    let merged = Boundaries {
        proposed: 1,
        real: 2,
        common: 1,
        fields: 3,
        exact: 1,
    };
    assert_eq!(counts, merged);
    assert_eq!(
        (counts.precision(), counts.recall()),
        (Some(1.0), Some(0.5))
    );
    assert!(close(counts.f1().unwrap(), 2.0 / 3.0));
    assert!(close(counts.exact_share().unwrap(), 1.0 / 3.0));
}

#[test]
fn a_candidate_that_is_one_field_for_the_file_finds_nothing() {
    let counts = counted(&[4, 6, 10], &[10]);
    let one = Boundaries {
        proposed: 0,
        real: 2,
        common: 0,
        fields: 3,
        exact: 0,
    };
    assert_eq!(counts, one);
    // It proposes no boundary: it is not precise, it has no precision.
    assert_eq!((counts.precision(), counts.recall()), (None, Some(0.0)));
    assert_eq!((counts.f1(), counts.exact_share()), (Some(0.0), Some(0.0)));
    // When the truth is one field too, there is no boundary to find or
    // to propose, and the one field is found.
    let counts = counted(&[10], &[10]);
    assert_eq!((counts.precision(), counts.recall()), (None, None));
    assert_eq!((counts.f1(), counts.exact_share()), (None, Some(1.0)));
    // A boundary where the truth has none is wrong, and nothing is
    // missed.
    let counts = counted(&[10], &[4, 10]);
    assert_eq!((counts.precision(), counts.recall()), (Some(0.0), None));
    assert_eq!((counts.f1(), counts.exact_share()), (Some(0.0), Some(0.0)));
}

#[test]
fn boundaries_that_are_all_elsewhere_are_all_wrong() {
    let counts = counted(&[4, 6, 10], &[3, 7, 10]);
    assert_eq!((counts.common, counts.exact), (0, 0));
    assert_eq!(
        (counts.precision(), counts.recall(), counts.f1()),
        (Some(0.0), Some(0.0), Some(0.0))
    );
    // The start of a file is no boundary, and its end none either: a
    // candidate is not credited with them.
    assert_eq!(counts.proposed, 2);
    // The ends of a field are found, but not as those of one field.
    let counts = counted(&[4, 10], &[2, 4, 10]);
    assert_eq!((counts.common, counts.exact, counts.fields), (1, 1, 2));
}

#[test]
fn no_boundary_is_judged_inside_an_encoded_body() {
    // Two bytes, a length of two, a body of sixteen under a layer, and
    // two bytes after it.
    let mut truth = fields(&[2, 4, 20, 22]);
    truth[2].inside = Inside::Encoded;
    assert!(truth[2].unjudged(5) && truth[2].unjudged(19));
    assert!(!truth[2].unjudged(4) && !truth[2].unjudged(20));
    assert!(!truth[1].unjudged(3));
    let all = Boundaries {
        proposed: 3,
        real: 3,
        common: 3,
        fields: 4,
        exact: 4,
    };
    let counted = |candidate: &[usize]| {
        let mut counts = Boundaries::default();
        counts.add(&truth, &fields(candidate));
        counts
    };
    assert_eq!(counted(&[2, 4, 20, 22]), all);
    // A candidate that cuts the body is not wrong there, and has the body
    // whole: what it says of the inside is not judged, well or badly.
    assert_eq!(counted(&[2, 4, 8, 12, 20, 22]), all);
    // The ends of the body are judged as any other: one that reads the
    // body with what follows it misses a boundary and two fields.
    let to_the_end = Boundaries {
        proposed: 2,
        common: 2,
        exact: 2,
        ..all
    };
    assert_eq!(counted(&[2, 4, 22]), to_the_end);
    // And a cut in a field that is not encoded is wrong as before.
    let cut = Boundaries {
        proposed: 4,
        exact: 3,
        ..all
    };
    assert_eq!(counted(&[1, 2, 4, 9, 20, 22]), cut);
    // Under a truth with no encoded body, the same cuts are all counted.
    let plain = fields(&[2, 4, 20, 22]);
    let mut counts = Boundaries::default();
    counts.add(&plain, &fields(&[2, 4, 8, 12, 20, 22]));
    assert_eq!((counts.proposed, counts.exact), (5, 3));
}

#[test]
fn a_boundary_between_the_numbers_of_an_array_is_not_judged() {
    // Two bytes, an array of three numbers of two bytes, and a byte.
    let mut truth = fields(&[2, 8, 9]);
    truth[1].inside = Inside::Elements(2);
    let all = Boundaries {
        proposed: 2,
        real: 2,
        common: 2,
        fields: 3,
        exact: 3,
    };
    let counted = |candidate: &[usize]| {
        let mut counts = Boundaries::default();
        counts.add(&truth, &fields(candidate));
        counts
    };
    assert_eq!(counted(&[2, 8, 9]), all);
    // A candidate that reads the three numbers as three fields is not
    // wrong, and has the array: the boundaries between the numbers are
    // neither asked for nor counted against it.
    assert_eq!(counted(&[2, 4, 6, 8, 9]), all);
    assert_eq!(counted(&[2, 6, 8, 9]), all);
    // One that cuts a number in two is wrong there, and has not the
    // array.
    let cut = Boundaries {
        proposed: 3,
        exact: 2,
        ..all
    };
    assert_eq!(counted(&[2, 5, 8, 9]), cut);
    // One that takes the first number with what is before it misses the
    // start of the array.
    let merged = Boundaries {
        proposed: 1,
        common: 1,
        exact: 1,
        ..all
    };
    assert_eq!(counted(&[4, 8, 9]), merged);
    // The other way: where the truth has three fields, a candidate that
    // reads them as an array of numbers has one field, and misses the
    // two boundaries, whichever way it reads the array.
    let apart = fields(&[2, 4, 6, 8, 9]);
    let mut array = fields(&[2, 8, 9]);
    array[1].inside = Inside::Elements(2);
    let mut counts = Boundaries::default();
    counts.add(&apart, &array);
    assert_eq!((counts.real, counts.common, counts.exact), (4, 2, 2));
}

#[test]
fn boundaries_are_counted_over_files_and_not_averaged_file_by_file() {
    let mut counts = Boundaries::default();
    // Nothing was counted: a share of nothing has no value.
    assert_eq!((counts.precision(), counts.recall()), (None, None));
    assert_eq!((counts.f1(), counts.exact_share()), (None, None));
    assert_eq!((share(0, 0), share(3, 0)), (None, None));
    assert_eq!((share(0, 4), share(3, 4)), (Some(0.0), Some(0.75)));
    // A file with one boundary, found, and one with nine, of which one.
    counts.add(&fields(&[4, 8]), &fields(&[4, 8]));
    let nine: Vec<usize> = (1..=10).collect();
    counts.add(&fields(&nine), &fields(&[1, 10]));
    let both = Boundaries {
        proposed: 2,
        real: 10,
        common: 2,
        fields: 12,
        exact: 3,
    };
    assert_eq!(counts, both);
    assert_eq!(
        (counts.precision(), counts.recall()),
        (Some(1.0), Some(0.2))
    );
    assert_eq!(counts.exact_share(), Some(0.25));
}

/// The cell of a table of a run at a column: of the table whose first
/// column has this name, in the line that starts with these cells.
fn cell_of(table: &str, first: &str, line: &[&str], column: &str) -> String {
    let cells = |line: &str| -> Vec<String> {
        let inner = line.trim().trim_start_matches('|').trim_end_matches('|');
        inner
            .split(" | ")
            .map(|cell| cell.trim().to_string())
            .collect()
    };
    let mut lines = table.lines().skip_while(|line| cells(line)[0] != first);
    let head = cells(
        lines
            .next()
            .unwrap_or_else(|| panic!("no table of {first}")),
    );
    let at = head.iter().position(|name| name == column);
    let at = at.unwrap_or_else(|| panic!("no column {column} in {head:?}"));
    let found = lines
        .take_while(|line| line.starts_with('|'))
        .map(cells)
        .find(|cells| cells.iter().zip(line).all(|(cell, asked)| cell == asked));
    let found = found.unwrap_or_else(|| panic!("no line {line:?} in\n{table}"));
    found[at].clone()
}

/// The cells of a line at these columns.
fn cells_of(table: &str, first: &str, line: &[&str], columns: &[&str]) -> Vec<String> {
    let cell = |column: &&str| cell_of(table, first, line, column);
    columns.iter().map(cell).collect()
}

fn measured(held_read: usize, saved: f64) -> Measured {
    Measured {
        held_read,
        saved_seen: Some(saved),
        description_bits: Some(1000.0 * saved),
        // A file that is not read saves nothing.
        saved_held: Some(if held_read > 0 { saved / 2.0 } else { 0.0 }),
        figures: figures(&[
            ("bits, held", 500.0 * saved),
            ("evidence, seen", 100.0 - 100.0 * saved),
            ("determined, seen", 10.0 * saved),
        ]),
        wrong_refused: 10,
        gave_up: GaveUp::default(),
        no_score: None,
        lack: None,
    }
}

fn a_run(seen: usize, held_read: usize, saved: f64, f1: f64) -> Run {
    Run {
        seen,
        stopped: "nothing left".into(),
        verified: 3,
        possible: 2,
        is_null: held_read == 100,
        outline: "f0: bytes [to the end]\n".into(),
        candidate: measured(held_read, saved),
        boundaries: Against {
            // A candidate that reads no held file proposes nothing.
            precision: (held_read > 0).then_some(1.0),
            recall: Some(f1),
            f1: Some(f1),
            exact: Some(f1 / 2.0),
            counts: Boundaries::default(),
        },
        truth: Measured {
            wrong_refused: 40,
            ..measured(100, 0.5)
        },
    }
}

fn of(format: &str, family: &str, runs: Vec<Run>) -> Of {
    Of {
        format: format.into(),
        family: family.into(),
        level: 1,
        held: 100,
        wrong: 40,
        encoded: false,
        runs,
    }
}

pub fn document() -> Document {
    let formats = vec![
        of(
            "b_1_1",
            "b",
            vec![a_run(1, 0, 0.2, 0.0), a_run(5, 100, 0.4, 1.0)],
        ),
        of(
            "a_1_1",
            "a",
            vec![a_run(1, 50, 0.1, 0.5), a_run(5, 50, 0.1, 0.5)],
        ),
        of(
            "b_2_2",
            "b",
            vec![a_run(1, 50, 0.4, 0.5), a_run(5, 0, 0.0, 0.0)],
        ),
    ];
    Document {
        battery: "development".into(),
        sealed_opened: false,
        budget: 30,
        each: 6,
        time_limit_seconds: 1800,
        seen: vec![1, 5],
        means: means(&formats),
        encoded: Vec::new(),
        formats,
        none: Vec::new(),
        unpriced: Vec::new(),
        failed: Vec::new(),
    }
}

#[test]
fn the_means_are_by_family_and_by_count_of_files_seen() {
    assert_eq!(mean(&[]), None);
    assert_eq!(mean(&[1.0, 2.0, 6.0]), Some(3.0));
    let document = document();
    let told: Vec<(&str, usize, usize)> = (document.means.iter())
        .map(|mean| (mean.family.as_str(), mean.seen, mean.formats))
        .collect();
    // The families in the order of the formats, each at each count, then
    // all the formats together.
    let families = [("b", 1, 2), ("b", 5, 2), ("a", 1, 1), ("a", 5, 1)];
    assert_eq!(told[..4], families);
    assert_eq!(told[4..], [("all", 1, 3), ("all", 5, 3)]);
    let all = &document.means[4];
    assert!(close(all.held_read.mean.unwrap(), 1.0 / 3.0) && all.held_read.formats == 3);
    assert!(close(all.saved_seen.mean.unwrap(), 0.7 / 3.0));
    let both = |mean: f64| Over {
        mean: Some(mean),
        formats: 2,
    };
    let first = &document.means[0];
    assert_eq!(first.held_read, both(0.25));
    assert!(close(first.saved_seen.mean.unwrap(), 0.3));
    // Every mean is over the two formats of the family: the one of which
    // no held file is read saves nothing there and finds no boundary, and
    // it counts as much as the other.
    assert_eq!(first.saved_held, both(0.1));
    assert_eq!((first.f1, first.recall), (both(0.25), both(0.25)));
    assert_eq!(first.exact, both(0.125));
    // The precision is that of the one candidate that proposes something.
    let one = Over {
        mean: Some(1.0),
        formats: 1,
    };
    assert_eq!(first.precision, one);
    assert_eq!(first.wrong_refused, both(0.25));
    // One candidate reads no held file and refuses a wrong file in four,
    // the other reads half: told apart, -0.75 and -0.25.
    assert_eq!(first.told_apart, both(-0.5));
    assert_eq!(first.truth_saved_seen, both(0.5));
    assert_eq!(first.truth_saved_held, both(0.25));
    // The bits of the descriptions are a mean of bits, not of shares.
    assert!(close(first.described.mean.unwrap(), 300.0));
    assert_eq!(first.truth_described, both(500.0));
    assert_eq!(document.means[1].held_read, both(0.5));
    // A family of three formats, of which two candidates read no held
    // file and the third finds nine boundaries in ten: the mean is over
    // the three, not the nine in ten of the one that reads.
    let three = [
        of("c_1_1", "c", vec![a_run(1, 0, 0.2, 0.0)]),
        of("c_2_2", "c", vec![a_run(1, 0, 0.2, 0.0)]),
        of("c_3_3", "c", vec![a_run(1, 100, 0.2, 0.9)]),
    ];
    let mean = &means(&three)[0];
    assert_eq!(mean.formats, 3);
    assert!(close(mean.f1.mean.unwrap(), 0.3) && mean.f1.formats == 3);
    assert!(close(mean.saved_held.mean.unwrap(), 0.1 / 3.0));
    // A value that a format does not have is in no mean, and the mean
    // says how many formats it is over.
    let mut some = three.clone();
    some[0].runs[0].candidate.saved_seen = None;
    some[0].runs[0].truth.saved_held = None;
    some[1].runs[0].truth.saved_held = None;
    some[2].runs[0].truth.saved_held = None;
    let mean = &means(&some)[0];
    assert!(close(mean.saved_seen.mean.unwrap(), 0.2) && mean.saved_seen.formats == 2);
    let none = Over {
        mean: None,
        formats: 0,
    };
    assert_eq!(mean.truth_saved_held, none);
    let some = Over::of([Some(1.0), None, Some(2.0)].into_iter());
    assert_eq!((some.mean, some.formats), (Some(1.5), 2));
    // A format with no wrong file has none refused, which is not all of
    // them, and is not told apart from anything.
    let mut bare = three.clone();
    bare[0].wrong = 0;
    bare[0].runs[0].candidate.wrong_refused = 0;
    let mean = &means(&bare)[0];
    let two = |mean: f64| Over {
        mean: Some(mean),
        formats: 2,
    };
    assert_eq!(mean.wrong_refused, two(0.25));
    assert_eq!(mean.told_apart, two(-0.25));
    assert_eq!(mean.held_read.formats, 3);
}

#[test]
fn the_boundaries_of_a_format_with_an_encoded_body_are_apart_from_the_means() {
    let mut formats = vec![
        of("c_1_1", "c", vec![a_run(1, 100, 0.2, 0.2)]),
        of("c_2_2", "c", vec![a_run(1, 100, 0.2, 1.0)]),
        of("d_1_1", "d", vec![a_run(1, 100, 0.2, 0.8)]),
    ];
    assert_eq!(bodies(&formats), []);
    formats[1].encoded = true;
    formats[2].encoded = true;
    let over = |mean: Option<f64>, formats: usize| Over { mean, formats };
    let means = means(&formats);
    // The mean of the family is of the one format whose boundaries are
    // all judged, and says so; its other means are over both.
    assert_eq!((means[0].family.as_str(), means[0].formats), ("c", 2));
    assert_eq!(means[0].f1, over(Some(0.2), 1));
    assert_eq!(means[0].exact, over(Some(0.1), 1));
    assert_eq!(means[0].saved_seen.formats, 2);
    assert_eq!(means[1].f1, over(None, 0));
    // Those of the two formats with an encoded body are apart.
    let apart = bodies(&formats);
    assert_eq!(apart.len(), 1);
    assert_eq!((apart[0].seen, apart[0].formats), (1, 2));
    assert!(close(apart[0].f1.mean.unwrap(), 0.9) && apart[0].f1.formats == 2);
    assert!(close(apart[0].exact.mean.unwrap(), 0.45));
    let document = Document {
        means,
        encoded: apart,
        formats,
        ..document()
    };
    let text = serde_json::to_string(&document).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), document);
    let table = document.table();
    // The table names them, says why, and gives their boundaries apart.
    assert!(table.contains("Formats with an encoded body: c_2_2, d_1_1."));
    assert!(table.contains("in no mean above"), "{table}");
    let body = |format: &str| cell_of(&table, "Format", &[format, "1"], "Encoded body");
    assert_eq!(
        (body("c_1_1"), body("c_2_2")),
        (String::new(), "yes".into())
    );
    let mean = ["c", "2", "1"];
    let edges = ["F1", "Fields exact", "Saved, seen"];
    assert_eq!(
        cells_of(&table, "Family", &mean, &edges),
        ["20.0 (1 of 2)", "10.0 (1 of 2)", "20.0"]
    );
    assert_eq!(
        cell_of(&table, "Family", &["d", "1", "1"], "F1"),
        "- (0 of 1)"
    );
    assert_eq!(
        cells_of(&table, "Seen", &["1", "2"], &["F1", "Fields exact"]),
        ["90.0", "45.0"]
    );
    // A document without such a format says nothing of it.
    let plain = self::document();
    assert!(!plain.table().contains("encoded body:"));
    assert!(!serde_json::to_string(&plain).unwrap().contains("encoded"));
}

#[test]
fn a_document_is_read_again_and_its_table_has_a_line_for_each_run() {
    let document = document();
    let text = serde_json::to_string(&document).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), document);
    assert!(!text.contains("sealed"));
    // To the bit, whatever the number: a mean is seldom a round one.
    let mut thirds = document.clone();
    for (place, mean) in thirds.means.iter_mut().enumerate() {
        let third = |of: f64| Over {
            mean: Some(of / 3.0 + place as f64),
            formats: 3,
        };
        (mean.described, mean.saved_seen) = (third(700.0), third(0.7));
        (mean.saved_held, mean.f1) = (third(0.1), third(2.0));
    }
    let text = serde_json::to_string(&thirds).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), thirds);
    let table = document.table();
    let lines: Vec<&str> = table.lines().collect();
    let of_format = lines
        .iter()
        .filter(|line| line.starts_with("| b_") || line.starts_with("| a_"));
    // One of its measures, and one of the figures of the scorer.
    assert_eq!(of_format.count(), 6 + 6);
    let bits = ["Saved, seen", "Saved, held"];
    let truth = ["Truth saved, seen", "Truth saved, held", "Truth refuses"];
    let edges = ["Recall", "F1", "Fields exact"];
    let read = ["Held read", "Wrong refused", "Best is null", "Stopped by"];
    let run = ["b_1_1", "5"];
    let of_run = |columns: &[&str]| cells_of(&table, "Format", &run, columns);
    assert_eq!(of_run(&read), ["100/100", "10/40", "yes", "nothing left"]);
    assert_eq!(of_run(&bits), ["40.0", "20.0"]);
    let described = ["Described, bits", "Truth described, bits"];
    assert_eq!(of_run(&described), ["400", "500"]);
    assert_eq!(of_run(&truth), ["50.0", "25.0", "40/40"]);
    assert_eq!(of_run(&edges), ["100.0", "100.0", "50.0"]);
    assert_eq!(of_run(&["Precision"]), ["100.0"]);
    // No held file read: nothing is saved on them, no boundary and no
    // field is found, and each is a nought, not a dash.
    let none = ["b_1_1", "1"];
    let of_none = |columns: &[&str]| cells_of(&table, "Format", &none, columns);
    assert_eq!(of_none(&read), ["0/100", "10/40", "no", "nothing left"]);
    assert_eq!(of_none(&bits), ["20.0", "0.0"]);
    assert_eq!(of_none(&edges), ["0.0", "0.0", "0.0"]);
    // But for its precision: it proposes nothing.
    assert_eq!(of_none(&["Precision"]), ["-"]);
    let mean = ["b", "2", "1"];
    let of_mean = |columns: &[&str]| cells_of(&table, "Family", &mean, columns);
    assert_eq!(of_mean(&["Held read", "Wrong refused"]), ["25.0", "25.0"]);
    assert_eq!(of_mean(&["Told apart"]), ["-50.0"]);
    // Reading every held file and refusing a wrong file in four tells
    // little apart; reading none, less than nothing.
    assert_eq!(of_run(&["Told apart"]), ["25.0"]);
    assert_eq!(of_none(&["Told apart"]), ["-75.0"]);
    assert!(table.contains("0 for a candidate that reads every file or none"));
    assert_eq!(of_mean(&bits), ["30.0", "10.0"]);
    assert_eq!(of_mean(&described), ["300", "500"]);
    assert!(table.contains("the null saves 0"), "{table}");
    assert!(table.contains("the numbers of an array of plain numbers are one field"));
    assert!(table.contains("judged on the tokens of its syntax"));
    assert_eq!(of_mean(&truth[..2]), ["50.0", "25.0"]);
    assert_eq!(of_mean(&edges), ["25.0", "25.0", "12.5"]);
    assert_eq!(of_mean(&["Precision"]), ["100.0 (1 of 2)"]);
    assert!(table.contains("over all the held files"), "{table}");
    assert!(table.contains("verifies 30 candidates at most, 6 of one candidate"));
    assert!(table.contains("stopped after 1800 seconds"));
    assert!(!table.contains("sealed") && !table.contains("no format"));
}

#[test]
fn the_table_says_what_was_found_in_the_files_of_no_format() {
    let of_none = |sort: &str, saved: (f64, f64), outline: Option<&str>| OfNone {
        sort: sort.into(),
        control: sort == "containers",
        seen: 20,
        held: 313,
        held_read: 313,
        gave_up: GaveUp::default(),
        stopped: "nothing left".into(),
        verified: 4,
        is_null: outline.is_none(),
        outline: outline.map(str::to_string),
        saved_seen: Some(saved.0),
        saved_held: Some(saved.1),
        no_score: None,
    };
    let found = "f0: u1\nf1: bytes [to the end]\n";
    let document = Document {
        none: vec![
            of_none("uniform", (-0.0002, -0.000002), None),
            of_none("keyed", (0.0111, -0.004), Some(found)),
            of_none("packed", (0.0111, 0.00025), Some(found)),
            of_none("containers", (0.0111, 0.0321), Some(found)),
        ],
        ..document()
    };
    let text = serde_json::to_string(&document).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), document);
    // False structure is a saving on the files that the search did not
    // see, in a sort that is of no format.
    let structure: Vec<Option<f64>> = (document.none.iter())
        .map(OfNone::false_structure)
        .collect();
    assert_eq!(structure, [None, None, Some(0.00025), None]);
    let table = document.table();
    assert!(table.contains("Files of no format."));
    let columns = [
        "Not seen",
        "Read",
        "Best is null",
        "Saved, seen",
        "Saved, not seen",
        "False structure",
    ];
    let of_sort = |sort: &str| cells_of(&table, "Sort", &[sort, "20"], &columns);
    // A share that is nothing at what is shown has no sign.
    assert_eq!(
        of_sort("uniform"),
        ["313", "313/313", "yes", "-0.020", "0.000", "none"]
    );
    // A candidate that is not the null and saves nothing on the files not
    // seen found nothing that holds: what it saved on the files seen is
    // not structure.
    assert_eq!(
        of_sort("keyed"),
        ["313", "313/313", "no", "1.110", "-0.400", "none"]
    );
    // One that saves there found false structure, and how much is said.
    assert_eq!(
        of_sort("packed"),
        ["313", "313/313", "no", "1.110", "0.025", "saves 0.025"]
    );
    // In the control structure is expected, and is not counted as false.
    assert_eq!(
        of_sort("containers"),
        ["313", "313/313", "no", "1.110", "3.210", "control"]
    );
    let outline = cell_of(&table, "Sort", &["packed", "20"], "Best candidate");
    assert_eq!(outline, "f0: u1; f1: bytes [to the end]");
    assert!(table.contains("is not counted as false"), "{table}");
    assert!(document.failures().is_empty());
}

/// A document in which the scorer has no price for a truth and gave no
/// score of a candidate, and a search failed.
pub fn unmeasured() -> Document {
    let mut document = document();
    let run = &mut document.formats[0].runs[1];
    run.truth = Measured {
        saved_seen: None,
        saved_held: None,
        description_bits: None,
        figures: Figures::default(),
        no_score: Some("no rule: a thing | of b_1_1/field".into()),
        ..run.truth.clone()
    };
    let run = &mut document.formats[1].runs[0];
    run.candidate = Measured {
        saved_seen: None,
        saved_held: None,
        description_bits: None,
        figures: Figures::default(),
        no_score: Some("no rule: another".into()),
        ..run.candidate.clone()
    };
    document.none = vec![OfNone {
        sort: "keyed".into(),
        control: false,
        seen: 20,
        held: 313,
        held_read: 313,
        gave_up: GaveUp::default(),
        stopped: "budget".into(),
        verified: 9,
        is_null: false,
        outline: Some("f0: u1\n".into()),
        saved_seen: None,
        saved_held: None,
        no_score: Some("no rule: a third".into()),
    }];
    document.failed = vec![Failed {
        of: "b_2_2".into(),
        seen: 5,
        why: "the search failed: no rule: a fourth".into(),
    }];
    document.formats[2].runs.pop();
    document.means = means(&document.formats);
    document.unpriced = unpriced(&document.formats);
    document
}

/// The truth is set against the best candidate by each figure of the
/// scorer, over the formats where both have it.
#[test]
fn how_many_formats_have_the_truth_above_is_told_by_each_figure() {
    let document = document();
    let mean = |document: &Document, family: &str, seen: usize| {
        let is = |mean: &&trame_bench::battery::run::Mean| {
            (&mean.family[..], mean.seen) == (family, seen)
        };
        document.means.iter().find(is).unwrap().clone()
    };
    // The truth saves 0.5 in each. With one file seen the candidates of b
    // save 0.2 and 0.4, and with five 0.4 and nothing.
    let of_b = mean(&document, "b", 1);
    let stands = |ahead, same, behind, behind_by| Stands {
        ahead,
        same,
        behind,
        behind_by,
    };
    assert_eq!(of_b.truth_stands["bits, held"], stands(2, 0, 0, None));
    // By this one it is behind, by 30 bits and by 10.
    let behind = of_b.truth_stands["evidence, seen"];
    assert_eq!((behind.ahead, behind.behind), (0, 2));
    assert!(close(behind.behind_by.unwrap(), 20.0));
    // What does not rank is not there, and a figure that none has is of
    // nothing.
    assert!(!of_b.truth_stands.contains_key("determined, seen"));
    assert_eq!(of_b.truth_stands["evidence, held"].others(), 0);
    let (found, truth) = (
        &of_b.figures["determined, seen"],
        &of_b.truth_figures["determined, seen"],
    );
    assert_eq!((found.mean, truth.mean), (Some(3.0), Some(5.0)));
    let all = mean(&document, "all", 5).truth_stands["bits, held"];
    assert_eq!((all.ahead, all.others()), (3, 3));
    let table = document.table();
    let columns = [
        "Formats",
        "Above by bits, held",
        "Above by evidence, seen",
        "Above by evidence, held",
    ];
    let above = |table: &str, line: &[&str]| {
        let from = table.find("The truth against the best candidate").unwrap();
        cells_of(&table[from..], "Family", line, &columns)
    };
    assert_eq!(above(&table, &["b", "1"]), ["2", "2/2", "0/2", "0/0"]);
    assert_eq!(above(&table, &["all", "5"]), ["3", "3/3", "0/3", "0/0"]);
    let from = table.find("The same by format").unwrap();
    let columns = [
        "determined, seen",
        "Truth: determined, seen",
        "Truth: evidence, held",
    ];
    assert_eq!(
        cells_of(&table[from..], "Of", &["b_1_1", "5"], &columns),
        ["4", "5", "-"]
    );
    // A format whose truth has no score, or whose candidate has none, is in
    // none of these counts.
    let unmeasured = unmeasured();
    assert_eq!(
        mean(&unmeasured, "b", 5).truth_stands["bits, held"].others(),
        0
    );
    assert_eq!(
        mean(&unmeasured, "all", 1).truth_stands["bits, held"].others(),
        2
    );
    assert_eq!(above(&unmeasured.table(), &["all", "1"])[..2], ["2", "2/2"]);
    // A document that was made before the figures were kept has none.
    let mut old = serde_json::to_value(&document).unwrap();
    for mean in old["means"].as_array_mut().unwrap() {
        for name in ["figures", "truth_figures", "truth_stands"] {
            mean.as_object_mut().unwrap().remove(name).unwrap();
        }
    }
    let old: Document = serde_json::from_value(old).unwrap();
    assert!(!old.table().contains("The truth against the best candidate"));
}

#[test]
fn what_has_no_score_is_told_with_why_and_nothing_is_counted_in_its_place() {
    let document = unmeasured();
    let text = serde_json::to_string(&document).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), document);
    assert_eq!(
        document.failures(),
        [
            "a_1_1, 1 seen: the best candidate has no score: no rule: another",
            "none/keyed, 20 seen: the best candidate has no score: no rule: a third",
            "b_2_2, 5 seen: the search failed: no rule: a fourth",
        ]
    );
    // A truth that has no price is told apart, once for its format, with
    // what has none: it is no failure.
    assert_eq!(
        document.no_price(),
        ["b_1_1: no rule: a thing | of b_1_1/field"]
    );
    let table = document.table();
    assert!(table.contains("The truths that have no score:"), "{table}");
    assert!(
        table.contains("| b_1_1 | no rule: a thing \\| of b_1_1/field |"),
        "{table}"
    );
    // The line of the format says so, and has no bits of the truth.
    let bits = ["Saved, seen", "Saved, held"];
    let of_truth = ["Truth saved, seen", "Truth saved, held"];
    let run = ["b_1_1", "5"];
    assert_eq!(cells_of(&table, "Format", &run, &bits), ["40.0", "20.0"]);
    assert_eq!(cells_of(&table, "Format", &run, &of_truth), ["-", "-"]);
    let described = ["Described, bits", "Truth described, bits"];
    assert_eq!(cells_of(&table, "Format", &run, &described), ["400", "-"]);
    let truth = "| the truth: no rule: a thing \\| of b_1_1/field |";
    assert!(table.contains(truth), "{table}");
    let run = ["a_1_1", "1"];
    assert_eq!(cells_of(&table, "Format", &run, &bits), ["-", "-"]);
    assert_eq!(
        cell_of(&table, "Format", &run, "No score"),
        "the candidate: no rule: another"
    );
    let keyed = ["keyed", "20"];
    let columns = [
        "Saved, seen",
        "Saved, not seen",
        "False structure",
        "No score",
    ];
    assert_eq!(
        cells_of(&table, "Sort", &keyed, &columns),
        ["-", "-", "none", "no rule: a third"]
    );
    assert!(table.contains("What gave nothing to measure:"));
    assert!(
        table.contains("| b_2_2 | 5 | the search failed: no rule: a fourth |"),
        "{table}"
    );
    // The means of the bits are over the formats where both have a score:
    // of the family b with 5 files seen, one format, whose truth has none.
    // Those of the candidate are in no mean either, and the table says how
    // many formats have some.
    let mean = (document.means.iter()).find(|mean| mean.family == "b" && mean.seen == 5);
    let mean = mean.unwrap();
    let none = Over {
        mean: None,
        formats: 0,
    };
    let of_candidate = (mean.saved_seen, mean.saved_held);
    assert_eq!((mean.formats, of_candidate), (1, (none, none)));
    assert_eq!((mean.truth_saved_seen, mean.truth_saved_held), (none, none));
    let line = ["b", "1", "5"];
    let dashes = ["- (0 of 1)", "- (0 of 1)"];
    for columns in [&bits, &of_truth, &described] {
        assert_eq!(cells_of(&table, "Family", &line, columns), dashes);
    }
    // Every other measure of it is there, and is in the means.
    let others = ["Held read", "Wrong refused", "F1", "Fields exact"];
    assert_eq!(
        cells_of(&table, "Family", &line, &others),
        ["100.0", "25.0", "100.0", "50.0"]
    );
    // A document in which everything has a measure has no such thing.
    let whole = self::document();
    assert!(whole.failures().is_empty() && whole.no_price().is_empty());
    assert!(!whole.table().contains("have no score"));
    let text = serde_json::to_string(&whole).unwrap();
    assert!(!whole.table().contains("given up on"));
    for name in ["no_score", "failed", "unpriced", "lack", "gave_up"] {
        assert!(!text.contains(name), "{text}");
    }
}

/// What `battery table` makes of a document: what it prints, what it says
/// apart, and how it ends.
fn table_of(document: &str) -> (String, String, Option<i32>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_battery"));
    let child = child.arg("table").stdin(Stdio::piped());
    let child = child.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = child.spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(document.as_bytes()).unwrap();
    drop(input);
    let made = child.wait_with_output().unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    (text(&made.stdout), text(&made.stderr), made.status.code())
}

#[test]
fn the_command_fails_when_something_has_no_measure_and_prints_the_rest() {
    let document = unmeasured();
    let text = serde_json::to_string(&document).unwrap();
    let (table, told, code) = table_of(&text);
    // The table is whole, each thing without a measure is named apart,
    // and the command fails without the lines of a wrong use.
    assert_eq!(table, document.table());
    assert_eq!(code, Some(1));
    let lines: Vec<&str> = told.lines().collect();
    assert_eq!(lines.len(), 4, "{told}");
    // First what has no price, then what has no measure.
    assert_eq!(
        (lines[0], lines[3]),
        (
            "no price: b_1_1: no rule: a thing | of b_1_1/field",
            "not measured: b_2_2, 5 seen: the search failed: no rule: a fourth"
        )
    );
    assert!(
        lines[1..]
            .iter()
            .all(|line| line.starts_with("not measured: "))
    );
    // A truth that has no price is told, and the command ends well.
    let mut priceless = self::document();
    priceless.unpriced = document.unpriced.clone();
    let (table, told, code) = table_of(&serde_json::to_string(&priceless).unwrap());
    assert_eq!((table, code), (priceless.table(), Some(0)));
    assert_eq!(told.lines().collect::<Vec<_>>(), lines[..1]);
    // Where everything has a measure it ends well and says nothing.
    let whole = self::document();
    let (table, told, code) = table_of(&serde_json::to_string(&whole).unwrap());
    assert_eq!((table, told.as_str(), code), (whole.table(), "", Some(0)));
}

/// A truth that has no score for another reason than a price is a failure:
/// an error of the scorer says nothing of the truth, and hides among the
/// constructs that have no price when nobody tells it apart.
#[test]
fn an_error_of_the_scorer_is_a_failure_and_no_lack_of_a_price() {
    let no = |construct: &str| {
        let what = trame_score::Unscored {
            construct: construct.into(),
            at: "t/n".into(),
        };
        NoScore::from(trame_score::NoScore::from(what))
    };
    let price = no("a relation: a checksum");
    let error = no("a value that was not counted (an error of the scorer)");
    assert_eq!((price.lack, error.lack), (Lack::Rule, Lack::Error));
    assert_eq!(
        error.why,
        "the scorer has no rule for a value that was not counted (an error of the scorer), in t/n"
    );
    // Files: one that is not read, and one that was given up on.
    let on = |file: &[u8]| {
        let files = trame_score::Files {
            seen: &[b"\x01", file],
            held: &[],
        };
        scored(&endless(), &files).unwrap_err()
    };
    let (refused, gave_up) = (on(b"\x01\x01"), on(b"\0"));
    assert_eq!((refused.lack, gave_up.lack), (Lack::File, Lack::End));

    for lack in [Lack::Error, Lack::End, Lack::File] {
        let mut document = document();
        let run = &mut document.formats[0].runs[1];
        run.truth.no_score = Some("why, in b_1_1/f0".into());
        run.truth.lack = Some(lack);
        document.unpriced = unpriced(&document.formats);
        assert_eq!(document.no_price(), Vec::<String>::new());
        let says = lack.says();
        let told = format!("b_1_1, 5 seen: the truth has no score: {says}: why, in b_1_1/f0");
        assert_eq!(document.failures(), [told]);
        // It is a failure of the sealed battery too, which names nothing.
        let sealed = document.sealed();
        let [failed] = &sealed.failures()[..] else {
            panic!("{:?}", sealed.failures());
        };
        assert!(failed.contains("the truth has no score") && !failed.contains("b_1_1"));
        assert!(!serde_json::to_string(&sealed).unwrap().contains("f0"));
    }
    let mut document = document();
    document.formats[0].runs[1].truth.no_score = Some(price.why);
    document.formats[0].runs[1].truth.lack = Some(price.lack);
    assert_eq!(unpriced(&document.formats).len(), 1);
    assert_eq!(document.failures(), Vec::<String>::new());
}

/// What was given up on is not read and not refused, and is told apart.
#[test]
fn what_the_engine_gave_up_on_is_counted_apart() {
    let (library, reader) = (endless(), parser(&endless()).unwrap());
    // Read, refused, and given up on.
    let files: [&[u8]; 6] = [b"\x01", b"\x02", b"\x03\x03", b"\0", b"\0a", b"\0b"];
    let measured = run::measured(&library, &reader, &[b"\x07"], &files, &files[2..]);
    assert_eq!((measured.held_read, measured.wrong_refused), (2, 1));
    let gave_up = GaveUp {
        held: 3,
        wrong: 3,
        unscored: 0,
    };
    assert_eq!((measured.gave_up, measured.gave_up.all()), (gave_up, 6));
    assert!(measured.no_score.is_none());

    let mut document = document();
    document.formats[0].runs[1].candidate.gave_up = gave_up;
    document.formats[1].runs[1].truth.gave_up = GaveUp {
        unscored: 2,
        ..GaveUp::default()
    };
    document.means = means(&document.formats);
    let of = |document: &Document| -> Vec<(String, usize, usize)> {
        let some = document.means.iter().filter(|mean| mean.gave_up > 0);
        some.map(|mean| (mean.family.clone(), mean.seen, mean.gave_up))
            .collect()
    };
    let told = |family: &str, gave_up: usize| (family.to_string(), 5, gave_up);
    let expected = [told("b", 6), told("a", 2), told("all", 8)];
    assert_eq!(of(&document), expected);
    let table = document.table();
    assert!(
        table.contains("candidates and truths together: 8 with 5 seen."),
        "{table}"
    );
    assert!(
        table.contains("| b_1_1 | 5 | the candidate | 3 | 3 | 0 |"),
        "{table}"
    );
    assert!(
        table.contains("| a_1_1 | 5 | the truth | 0 | 0 | 2 |"),
        "{table}"
    );
    let text = serde_json::to_string(&document).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), document);
    // Of the sealed battery, how many in all.
    let sealed = document.sealed();
    assert_eq!(of(&sealed), [told("all", 8)]);
    let table = sealed.table();
    assert!(table.contains("8 with 5 seen.") && !table.contains("b_1_1"));
}

/// The first files of the first format of a family: those seen, those held
/// and some wrong ones.
fn some_files(family: Family) -> (Format, [Vec<Vec<u8>>; 3]) {
    let first = |entry: &&Entry| entry.family == family && entry.level == 1;
    let format = DEVELOPMENT.iter().find(first).unwrap().format().unwrap();
    let files = format.files(30, NonZero::new(2).unwrap());
    let files: Vec<_> = files.into_iter().map(Result::unwrap).collect();
    let wrong = format.wrong(&files[20..], &format.tags(&files), 16);
    let bytes = |files: &[Made]| files.iter().map(|file| file.bytes.clone()).collect();
    let wrong = wrong.into_iter().map(|one| one.bytes).collect();
    let all = [bytes(&files[..10]), bytes(&files[10..20]), wrong];
    (format, all)
}

/// Some files as they are given to a measure.
fn given(files: &[Vec<u8>]) -> Vec<&[u8]> {
    files.iter().map(|file| &file[..]).collect()
}

/// A truth that the scorer has no price for has no bits, with what has
/// none; the files that it reads, and those that it refuses, are what they
/// are.
#[test]
fn a_truth_that_has_no_price_is_measured_but_for_its_bits() {
    let (format, files) = some_files(Family::Checked);
    let [seen, held, wrong] = files.each_ref().map(|files| given(files));
    // Among the wrong files, some that are read to their last byte and
    // are refused for what does not hold in them.
    let reads = |one: &&&[u8]| read(format.reader(), one).is_ok();
    assert!(wrong.iter().filter(reads).count() > 0);
    let truth = run::measured(&format.truth, format.reader(), &seen, &held, &wrong);
    assert_eq!((truth.held_read, truth.wrong_refused), (10, wrong.len()));
    assert_eq!((truth.saved_seen, truth.saved_held), (None, None));
    assert_eq!(truth.description_bits, None);
    let why = truth.no_score.unwrap();
    assert!(why.contains("no rule for a relation: a checksum"), "{why}");
    // Its fields are found all the same.
    let own = run::against(format.reader(), format.reader(), &held);
    assert_eq!((own.recall, own.exact), (Some(1.0), Some(1.0)));
}

#[test]
fn a_description_is_measured_on_the_held_files_that_it_does_not_refuse() {
    let (format, files) = some_files(Family::Sized);
    let [seen, real, wrong] = files.each_ref().map(|files| given(files));
    let held = [&real[..], &wrong[..]].concat();
    // The truth reads the files of the format, and no wrong one.
    let truth = run::measured(&format.truth, format.reader(), &seen, &held, &wrong);
    assert_eq!((truth.held_read, truth.wrong_refused), (10, wrong.len()));
    assert!(truth.saved_seen.is_some() && truth.saved_held.is_some());
    // What it saves on the held files is saved on those that it reads,
    // and is a share of the bits of the null for all of them: with the
    // wrong files among them, which it does not read, it is the same
    // bits as a share of more.
    let alone = run::measured(&format.truth, format.reader(), &seen, &real, &[]);
    assert_eq!((alone.held_read, alone.wrong_refused), (10, 0));
    let of_real = run::null_held_bits(&seen, &real).unwrap();
    let of_all = run::null_held_bits(&seen, &held).unwrap();
    assert!(0.0 < of_real && of_real < of_all);
    let (part, whole) = (truth.saved_held.unwrap(), alone.saved_held.unwrap());
    assert!(whole != 0.0 && part.abs() < whole.abs(), "{part} {whole}");
    assert!(close(part * of_all, whole * of_real), "{part} {whole}");
    // The bits of the null are those that the scorer gives beside a score.
    let files = trame_score::Files {
        seen: &seen,
        held: &real,
    };
    let score = trame_bench::battery::measure::scored(&format.truth, &files).unwrap();
    assert_eq!(score.held.null_bits, of_real);
    assert_eq!(whole, (of_real - score.held.bits) / of_real);
    // It reads none: it saves nothing there, which is not a dash.
    let none = run::measured(&format.truth, format.reader(), &seen, &wrong, &wrong);
    assert_eq!((none.held_read, none.saved_held), (0, Some(0.0)));
    assert_eq!(none.saved_seen, truth.saved_seen);
    // No held file at all: no bits to save a share of.
    let nothing = run::measured(&format.truth, format.reader(), &seen, &[], &[]);
    assert_eq!((nothing.held_read, nothing.saved_held), (0, None));
    assert_eq!((truth.no_score, none.no_score), (None, None));
    // A description that does not read the files seen has no score, and
    // says why in the words of the scorer: no bits stand in its place.
    let other = DEVELOPMENT[0].format().unwrap();
    let unscored = run::measured(&other.truth, other.reader(), &seen, &held, &wrong);
    let why = unscored.no_score.as_deref().unwrap();
    assert!(why.starts_with("file 0: "), "{why}");
    assert_eq!((unscored.saved_seen, unscored.saved_held), (None, None));
    assert_eq!(
        (unscored.held_read, unscored.wrong_refused),
        (0, wrong.len())
    );
    // The null reads every file, refuses none and saves nothing.
    let null = trame_score::null();
    let reader = parser(&null).unwrap();
    let nothing = run::measured(&null, &reader, &seen, &held, &wrong);
    assert_eq!((nothing.held_read, nothing.wrong_refused), (held.len(), 0));
    assert_eq!(nothing.saved_held, Some(0.0));
    // And nothing on the files seen: its own bits are not counted there,
    // they are beside. So is the description that a search starts from.
    assert_eq!(nothing.saved_seen, Some(0.0));
    assert!(nothing.description_bits > Some(0.0));
    let start = trame_search::start();
    let started = run::measured(&start, &parser(&start).unwrap(), &seen, &held, &wrong);
    assert_eq!(
        (started.saved_seen, started.saved_held),
        (Some(0.0), Some(0.0))
    );
    // The two are the same quantity: for the truth, the bits of the data
    // against those of the null, on the files seen as on the held ones.
    let files = trame_score::Files {
        seen: &seen,
        held: &real,
    };
    let score = trame_bench::battery::measure::scored(&format.truth, &files).unwrap();
    let on_seen = (score.null_bits - score.data_bits) / score.null_bits;
    assert_eq!(truth.saved_seen, Some(on_seen));
    assert_eq!(truth.description_bits, Some(score.description_bits));
    assert!(score.description_bits > 0.0 && unscored.description_bits.is_none());

    // The fields of the truth against its own: all of them, on the files
    // that it reads.
    let own = run::against(format.reader(), format.reader(), &held);
    let all = Some(1.0);
    assert_eq!(
        (own.precision, own.recall, own.f1, own.exact),
        (all, all, all, all)
    );
    // The wrong files, which the truth does not read, are not judged.
    let alone = run::against(format.reader(), format.reader(), &real);
    assert_eq!(alone, own);
    assert!(own.counts.fields >= 10 && own.counts.exact == own.counts.fields);
    // A candidate that reads none of the files has no field in them:
    // every boundary of the truth is missed and no field is found. Here
    // the candidate is the truth of another format.
    let unread = run::against(format.reader(), other.reader(), &real);
    let missed = Boundaries {
        proposed: 0,
        common: 0,
        exact: 0,
        ..own.counts
    };
    assert_eq!(unread.counts, missed);
    let none = Some(0.0);
    assert_eq!((unread.recall, unread.f1, unread.exact), (none, none, none));
    assert_eq!(unread.precision, None);
    // The null against the truth: one field for a file, on every file.
    let one = run::against(format.reader(), &reader, &real);
    assert_eq!((one.counts.proposed, one.counts.common), (0, 0));
    assert_eq!(one.counts.real + 10, one.counts.fields);
    assert_eq!((one.precision, one.recall, one.f1), (None, none, none));
    // The truth against the null: it cuts where nothing is.
    let cut = run::against(&reader, format.reader(), &real);
    assert_eq!(
        (cut.counts.real, cut.counts.fields, cut.counts.exact),
        (0, 10, 0)
    );
    assert_eq!((cut.precision, cut.recall, cut.f1), (none, None, none));
}

/// A description of these fields, and its parser.
fn described(seq: Vec<Attr>) -> (Library, Parser) {
    let library = Library::alone(ty("root", seq));
    let parser = parser(&library).unwrap();
    (library, parser)
}

#[test]
fn a_candidate_that_is_partly_right_is_judged_on_every_held_file() {
    // Two bytes that are the same in every file, a number of two bytes, a
    // number of one, and the rest.
    let rest = || to_end(named("rest", What::Bytes));
    let truth = vec![
        constant("magic", b"ab"),
        num("a", "u2le"),
        num("b", "u1"),
        rest(),
    ];
    let (_, truth) = described(truth);
    let files: Vec<Vec<u8>> = (0..8u8)
        .map(|at| [&b"ab"[..], &[1 + at % 2, 0, at], &[at; 7]].concat())
        .collect();
    let held: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    let own = run::against(&truth, &truth, &held);
    let whole = Boundaries {
        proposed: 24,
        real: 24,
        common: 24,
        fields: 32,
        exact: 32,
    };
    assert_eq!(own.counts, whole);
    // A candidate that cuts the two numbers at another place: two of its
    // three boundaries are real, two of the three real ones are found,
    // and two fields of four have both their ends.
    let shifted = vec![
        constant("magic", b"ab"),
        num("x", "u1"),
        num("y", "u2le"),
        rest(),
    ];
    let (_, shifted) = described(shifted);
    let partly = run::against(&truth, &shifted, &held);
    let counts = Boundaries {
        common: 16,
        exact: 16,
        ..whole
    };
    assert_eq!(partly.counts, counts);
    let two_in_three = |share: Option<f64>| close(share.unwrap(), 2.0 / 3.0);
    assert!(two_in_three(partly.precision) && two_in_three(partly.recall));
    assert!(two_in_three(partly.f1) && partly.exact == Some(0.5));
    // A candidate that reads the files whose third byte is 1, half of
    // them, and has there one real boundary of two: it is judged on all
    // eight, and the boundaries of the four that it does not read are
    // missed.
    let narrow = vec![constant("magic", b"ab\x01"), num("q", "u2le"), rest()];
    let (library, narrow) = described(narrow);
    let half = run::against(&truth, &narrow, &held);
    let counts = Boundaries {
        proposed: 8,
        common: 4,
        exact: 4,
        ..whole
    };
    assert_eq!(half.counts, counts);
    assert_eq!((half.precision, half.exact), (Some(0.5), Some(0.125)));
    assert!(close(half.recall.unwrap(), 1.0 / 6.0));
    // On the four alone it would have looked three times as good.
    let read: Vec<&[u8]> = held.iter().copied().step_by(2).collect();
    let alone = run::against(&truth, &narrow, &read);
    assert!(close(alone.recall.unwrap(), 1.0 / 3.0));
    // And so with the bits: it saves on the four that it reads, as a
    // share of the bits of the null for the eight.
    let seen = &read[..2];
    let all = run::measured(&library, &narrow, seen, &held, &[]);
    let four = run::measured(&library, &narrow, seen, &read, &[]);
    assert_eq!((all.held_read, four.held_read), (4, 4));
    let (of_all, of_four) = (
        run::null_held_bits(seen, &held).unwrap(),
        run::null_held_bits(seen, &read).unwrap(),
    );
    let (part, whole) = (all.saved_held.unwrap(), four.saved_held.unwrap());
    assert!(whole != 0.0 && part.abs() < whole.abs());
    assert!(close(part * of_all, whole * of_four), "{part} {whole}");
}

fn reach(budget: usize) -> Reach {
    Reach {
        budget,
        threads: NonZero::new(2).unwrap(),
    }
}

#[test]
fn a_search_gives_its_best_candidate_and_says_what_stopped_it() {
    // Files that start with the same bytes, then differ.
    let mut rng = Rng::new(5);
    let files: Vec<Vec<u8>> = (0..6)
        .map(|_| [&b"\x89same start\x00"[..], &rng.bytes(40)].concat())
        .collect();
    let seen: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    let found = searched(&seen, &reach(40)).unwrap();
    assert!(!found.is_null);
    assert_ne!(found.best, trame_search::start());
    assert!(trame_search::outline(&found.best).contains("constant"));
    assert!(found.verified > 0 && found.possible <= found.verified);
    assert!(["nothing left", "budget"].contains(&found.stopped));
    // The same again, on another number of threads.
    let alone = Reach {
        budget: 40,
        threads: NonZero::<usize>::MIN,
    };
    assert_eq!(searched(&seen, &alone).unwrap(), found);
    // No candidate may be verified: the search is stopped by its budget,
    // and its best is where it starts.
    let none = searched(&seen, &reach(0)).unwrap();
    assert_eq!(
        (none.is_null, none.stopped, none.verified),
        (true, "budget", 0)
    );
    assert_eq!(none.best, trame_search::start());
    // The limit of a search that would not end is stated, and is long.
    assert!(TIME_LIMIT.as_secs() >= 600);
    assert_eq!(each(), trame_search::Limits::default().each);
}

#[test]
fn the_best_candidate_is_the_one_that_the_search_names() {
    let mut rng = Rng::new(5);
    let files: Vec<Vec<u8>> = (0..6)
        .map(|_| [&b"\x89same start\x00"[..], &rng.bytes(40)].concat())
        .collect();
    let seen: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    let mut found = trame_search::search(&seen, &[], &limits(&reach(40))).unwrap();
    // The search keeps its candidates in its own order, the best first.
    let first = found.kept[0].id;
    assert_eq!(best_of(&found).unwrap().id, first);
    let named = Searched::of(&found).unwrap();
    assert_eq!(named.best, found.nodes[first].library);
    assert_eq!(named, searched(&seen, &reach(40)).unwrap());
    // A search that ranks otherwise: the null comes first. The battery
    // takes it, though another candidate takes fewer bits, and the
    // measure moves with the ranking.
    let null = found.kept.iter().position(|kept| kept.id == 0).unwrap();
    assert_ne!(null, 0);
    found.kept.swap(0, null);
    let bits = |node: &trame_search::Node| {
        let of = |name: &str| node.score[name].as_f64().unwrap();
        of("description_bits") + of("data_bits")
    };
    let least = |one: &&trame_search::Node, other: &&trame_search::Node| {
        let order = bits(one).total_cmp(&bits(other));
        order.then(one.id.cmp(&other.id))
    };
    assert_ne!(found.nodes.iter().min_by(least).unwrap().id, 0);
    let moved = Searched::of(&found).unwrap();
    assert!(moved.is_null && !named.is_null);
    assert_eq!(moved.best, trame_search::start());
    let measure = |best: &Library| run::measured(best, &parser(best).unwrap(), &seen, &seen, &[]);
    assert_ne!(measure(&moved.best), measure(&named.best));
    // A search that keeps nothing names no best, and nothing is measured.
    found.kept.clear();
    assert_eq!(
        Searched::of(&found).unwrap_err(),
        "the search names no best candidate"
    );
}

pub fn asked(seen: &[usize], jobs: usize, only: Option<&str>) -> Asked {
    Asked {
        seen: seen.to_vec(),
        budget: 12,
        jobs: NonZero::new(jobs).unwrap(),
        only: only.map(str::to_string),
    }
}

#[tag(slow)]
#[test]
fn a_run_measures_the_search_and_the_truth_on_what_was_written() {
    let scratch = Scratch::new();
    let battery = Battery::Development;
    let entries = [DEVELOPMENT[0]];
    let threads = NonZero::new(2).unwrap();
    written::write_entries(&scratch.0, battery, &entries, None, threads).unwrap();
    let document = run::run(&scratch.0, battery, &asked(&[1, 5], 2, None)).unwrap();
    assert_eq!(document.battery, "development");
    assert!(!document.sealed_opened);
    assert_eq!((document.budget, document.each), (12, each()));
    assert_eq!(document.time_limit_seconds, TIME_LIMIT.as_secs());
    assert_eq!(document.formats.len(), 1);
    let of = &document.formats[0];
    assert_eq!(
        (of.format.as_str(), of.family.as_str(), of.level),
        ("plain_1_101", "plain", 1)
    );
    assert_eq!(of.held, 100);
    assert!(of.wrong > 0);
    let seen: Vec<usize> = of.runs.iter().map(|run| run.seen).collect();
    assert_eq!(seen, [1, 5]);
    for run in &of.runs {
        // The truth reads every held file and refuses every wrong one.
        assert_eq!(run.truth.held_read, of.held);
        assert_eq!(run.truth.wrong_refused, of.wrong);
        assert!(run.candidate.held_read <= of.held);
        assert!(run.candidate.wrong_refused <= of.wrong);
        // The null saves nothing, proposes nothing and tells nothing
        // apart; a candidate that is not the null says something.
        if run.is_null {
            let nothing = (Some(0.0), Some(0.0));
            assert_eq!(
                (run.candidate.saved_seen, run.candidate.saved_held),
                nothing
            );
            assert_eq!(run::apart(of, &run.candidate), Some(0.0));
            assert_eq!(run.boundaries.counts.proposed, 0);
        } else {
            assert!(run.boundaries.counts.proposed > 0, "{}", run.outline);
        }
        assert!(run.verified <= 12);
        assert!(["nothing left", "budget"].contains(&run.stopped.as_str()));
        assert_eq!(
            run.is_null,
            run.outline == "f0: bytes [to the end]\n",
            "{}",
            run.outline
        );
        let edges = &run.boundaries;
        assert_eq!(edges.precision, edges.counts.precision());
        assert_eq!(edges.f1, edges.counts.f1());
        // Every file of the format has the same fields, and every held
        // file is judged, whether the candidate reads it or not.
        assert!(edges.counts.fields > 0);
        assert_eq!(edges.counts.fields % of.held as u64, 0);
    }
    // With five files seen the search finds the constant that the files
    // start with: its best candidate is not the null, saves bits on the
    // files that it did not see, refuses wrong files and has a boundary
    // of the truth. A search that always gave the null would have none
    // of these.
    let found = &of.runs[1];
    assert!(!found.is_null, "{}", found.outline);
    assert!(found.outline.contains("constant"), "{}", found.outline);
    assert!(found.candidate.saved_held > Some(0.0));
    assert!(found.candidate.saved_seen > Some(0.0));
    assert!(found.candidate.wrong_refused > 0);
    assert!(run::apart(of, &found.candidate) > Some(0.0));
    assert!(found.boundaries.counts.common > 0);
    assert!(found.boundaries.recall > Some(0.0));
    // The files of no format: one search for each sort.
    let sorts: Vec<&str> = document.none.iter().map(|one| one.sort.as_str()).collect();
    assert_eq!(sorts, ["uniform", "keyed", "packed", "containers"]);
    for (one, sort) in document.none.iter().zip(none::Sort::ALL) {
        // The search sees the first files of the sort, and its best
        // candidate is measured on all the others.
        assert_eq!(one.seen, run::NONE_SEEN);
        assert_eq!(one.held, sort.count() - run::NONE_SEEN);
        assert_eq!(one.is_null, one.outline.is_none());
        assert_eq!(one.control, sort.is_control());
        assert!(one.saved_held.is_some() && one.held_read <= one.held);
        // The null reads every file and saves nothing on any.
        if one.is_null {
            assert_eq!((one.held_read, one.saved_held), (one.held, Some(0.0)));
        }
    }
    // In even bytes there is nothing to find, and nothing is found: no
    // false structure. Only the last sort is the control.
    assert!(document.none[0].is_null, "{:?}", document.none[0].outline);
    assert_eq!(document.none[0].false_structure(), None);
    assert_eq!(document.none[3].false_structure(), None);
    // The means of the one family, and of all the formats, which is the
    // same here.
    assert_eq!(document.means.len(), 4);
    assert_eq!(document.means[2].family, run::ALL);
    assert_eq!(document.means[2].saved_held, document.means[0].saved_held);
    // The same again, with another number of searches at the same time.
    let again = run::run(&scratch.0, battery, &asked(&[1, 5], 1, None)).unwrap();
    assert_eq!(again, document);
    // One format alone: no file of no format.
    let only = run::run(&scratch.0, battery, &asked(&[1], 2, Some("plain_1_101"))).unwrap();
    assert!(only.none.is_empty());
    assert_eq!(only.formats[0].runs[0], document.formats[0].runs[0]);
    // What is not there is an error.
    let none = run::run(&scratch.0, battery, &asked(&[1], 2, Some("plain_2_102")));
    assert_eq!(none.unwrap_err(), "plain_2_102: no such format was written");
    let many = run::run(&scratch.0, battery, &asked(&[201], 2, Some("plain_1_101")));
    assert!(
        many.unwrap_err()
            .contains("200 files of a format are seen, and 201 are asked for")
    );
    let nothing = Scratch::new();
    let unwritten = run::run(&nothing.0, battery, &asked(&[1], 2, None));
    assert!(unwritten.unwrap_err().contains("formats.tsv"));
    // A search that fails is told with why, and the others are run and
    // measured all the same.
    let fails = |seen: &[&[u8]], reach: &Reach| match seen.len() {
        5 => Err("no rule: a thing".to_string()),
        _ => searched(seen, reach),
    };
    let partly = run::run_with(&scratch.0, battery, &asked(&[1, 5], 2, None), &fails);
    let partly = partly.unwrap();
    let failed = Failed {
        of: "plain_1_101".into(),
        seen: 5,
        why: "the search failed: no rule: a thing".into(),
    };
    assert_eq!(partly.failed, [failed]);
    assert_eq!(partly.formats[0].runs, document.formats[0].runs[..1]);
    assert_eq!(partly.none, document.none);
    let told = "plain_1_101, 5 seen: the search failed: no rule: a thing";
    assert_eq!(partly.failures(), [told]);
    assert!(document.failed.is_empty() && document.failures().is_empty());
    // On the files of no format too.
    let fails = |seen: &[&[u8]], reach: &Reach| match seen.len() {
        20 => Err("no rule: another".to_string()),
        _ => searched(seen, reach),
    };
    let partly = run::run_with(&scratch.0, battery, &asked(&[1], 1, None), &fails);
    let partly = partly.unwrap();
    assert!(partly.none.is_empty());
    let of: Vec<&str> = partly.failed.iter().map(|one| one.of.as_str()).collect();
    let sorts = [
        "none/uniform",
        "none/keyed",
        "none/packed",
        "control/containers",
    ];
    assert_eq!(of, sorts);
    assert_eq!(partly.formats[0].runs, document.formats[0].runs[..1]);
    // A search that the clock stopped is not measured: what it had found
    // by then is another thing on another machine. It is listed with what
    // stopped it, and is in no line and in no mean; the others are
    // measured.
    let late = |seen: &[&[u8]], reach: &Reach| {
        let found = searched(seen, reach)?;
        Ok(match seen.len() {
            1 => found,
            _ => Searched {
                stopped: TIME,
                ..found
            },
        })
    };
    let stopped = run::run_with(&scratch.0, battery, &asked(&[1, 5], 2, None), &late);
    let stopped = stopped.unwrap();
    let why = format!(
        "the search was stopped by the clock after {} seconds",
        TIME_LIMIT.as_secs()
    );
    let told: Vec<(&str, usize, &str)> = (stopped.failed.iter())
        .map(|one| (one.of.as_str(), one.seen, one.why.as_str()))
        .collect();
    let by_clock = [
        ("plain_1_101", 5, why.as_str()),
        ("none/uniform", 20, why.as_str()),
        ("none/keyed", 20, why.as_str()),
        ("none/packed", 20, why.as_str()),
        ("control/containers", 20, why.as_str()),
    ];
    assert_eq!(told, by_clock);
    assert_eq!(stopped.formats[0].runs, document.formats[0].runs[..1]);
    assert!(stopped.none.is_empty());
    let counts: Vec<usize> = stopped.means.iter().map(|mean| mean.seen).collect();
    assert_eq!(counts, [1, 1]);
    let of_one = [document.means[0].clone(), document.means[2].clone()];
    assert_eq!(stopped.means, of_one);
    assert_eq!(stopped.failures().len(), 5);
    let table = stopped.table();
    assert!(
        table.contains(&format!("| plain_1_101 | 5 | {why} |")),
        "{table}"
    );
    assert!(!table.contains("| time |"));
    // No run of the search as it is was stopped by the clock.
    let by_time = |run: &&Run| run.stopped == TIME;
    assert_eq!(document.formats[0].runs.iter().filter(by_time).count(), 0);
    // A search that panics is told with its words, and the others are
    // measured: on one search at a time as on several.
    let root = written::root(&scratch.0, battery);
    let manifest = written::none_manifest(&root, none::Sort::Keyed);
    let set = Set::read(&manifest, None, &written::store_of(&scratch.0, battery)).unwrap();
    let keyed = set.bytes()[0];
    let panics = |seen: &[&[u8]], reach: &Reach| match seen.len() {
        5 => panic!("a thing that no search should do"),
        20 if seen[0] == keyed => panic!("{} files and a {}", seen.len(), "fault"),
        _ => searched(seen, reach),
    };
    for jobs in [1, 2] {
        let partly = run::run_with(&scratch.0, battery, &asked(&[1, 5], jobs, None), &panics);
        let partly = partly.unwrap();
        let told: Vec<(&str, usize, &str)> = (partly.failed.iter())
            .map(|one| (one.of.as_str(), one.seen, one.why.as_str()))
            .collect();
        let panicked = [
            (
                "plain_1_101",
                5,
                "the search or its measure panicked: a thing that no search should do",
            ),
            (
                "none/keyed",
                20,
                "the search or its measure panicked: 20 files and a fault",
            ),
        ];
        assert_eq!(told, panicked);
        assert_eq!(partly.formats[0].runs, document.formats[0].runs[..1]);
        let others: Vec<&OfNone> = (document.none.iter())
            .filter(|one| one.sort != "keyed")
            .collect();
        assert_eq!(partly.none.iter().collect::<Vec<_>>(), others);
        assert_eq!(partly.failures().len(), 2);
    }
    // A truth that does not read the files of its format is none: nothing
    // is measured against it, and why it does not read them is told.
    let other = DEVELOPMENT[4].format().unwrap();
    let stored = trame_core::model::store::to_bytes(&other.truth);
    let place = scratch.0.join("development/plain_1_101/truth.bin");
    std::fs::write(place, stored).unwrap();
    let unread = run::run(&scratch.0, battery, &asked(&[1, 5], 2, None)).unwrap();
    assert!(unread.formats[0].runs.is_empty());
    assert_eq!(unread.none, document.none);
    let seen: Vec<usize> = unread.failed.iter().map(|one| one.seen).collect();
    assert_eq!(seen, [1, 5]);
    for one in &unread.failed {
        assert_eq!(one.of, "plain_1_101");
        let why = "the truth refuses a file of its format: it does not read it: not read: ";
        assert!(one.why.starts_with(why), "{}", one.why);
    }
}

#[test]
fn a_count_of_files_seen_is_asked_for_once() {
    assert_eq!(run::twice(&[1, 5, 20, 200]), None);
    assert_eq!(run::twice(&[5]), None);
    assert_eq!(run::twice(&[]), None);
    assert_eq!(run::twice(&[5, 5]), Some(5));
    assert_eq!(run::twice(&[1, 5, 20, 5, 1]), Some(5));
    // A run is refused before anything is read: each format would have
    // two lines and be twice in its mean.
    let nowhere = std::path::Path::new("no such directory");
    let refused = run::run(nowhere, Battery::Development, &asked(&[5, 1, 5], 1, None));
    assert_eq!(refused, Err(run::TWICE.to_string()));
    let once = run::run(nowhere, Battery::Development, &asked(&[5, 1], 1, None));
    assert!(once.unwrap_err().contains("formats.tsv"));
    // And by the command, with how it is used.
    let (out, error, code) = battery(&["run", "no such directory", "--seen", "5,5"]);
    assert_eq!((out.as_str(), code), ("", Some(2)));
    assert!(
        error.starts_with(&format!("--seen: {}\nusage: ", run::TWICE)),
        "{error}"
    );
    let (_, error, code) = battery(&["run", "no such directory", "--seen", "5,1"]);
    assert_eq!(code, Some(2));
    assert!(
        error.contains("formats.tsv") && !error.contains("--seen: "),
        "{error}"
    );
}

#[tag(slow)]
#[test]
fn nothing_is_measured_against_a_truth_that_reads_a_file_and_refuses_it() {
    let scratch = Scratch::new();
    let battery = Battery::Development;
    let checked = |entry: &&Entry| entry.family == Family::Checked && entry.level == 1;
    let entry = *DEVELOPMENT.iter().find(checked).unwrap();
    let threads = NonZero::new(2).unwrap();
    written::write_entries(&scratch.0, battery, &[entry], None, threads).unwrap();
    // In the place of the held files, the wrong files whose checksum does
    // not hold: the truth reads each to its last byte, and refuses it.
    let here = written::root(&scratch.0, battery).join(entry.name());
    let wrong = std::fs::read_to_string(here.join("wrong.tsv")).unwrap();
    let unheld = |line: &&str| line.starts_with("type\t") || line.contains("\twrong/checksum/");
    let lines: Vec<&str> = wrong.lines().filter(unheld).collect();
    assert!(lines.len() > 5);
    std::fs::write(here.join("held.tsv"), lines.join("\n") + "\n").unwrap();
    let store = written::store_of(&scratch.0, battery);
    let held = Set::read(&here.join("held.tsv"), None, &store).unwrap();
    let format = entry.format().unwrap();
    assert!(
        held.bytes()
            .iter()
            .all(|file| read(format.reader(), file).is_ok())
    );
    let how = Asked {
        budget: 2,
        ..asked(&[1, 5], 2, Some(&entry.name()))
    };
    let document = run::run(&scratch.0, battery, &how).unwrap();
    assert!(document.formats[0].runs.is_empty() && document.means.is_empty());
    assert_eq!(document.failed.len(), 2);
    for one in &document.failed {
        let why = "the truth refuses a file of its format: it states of it what does not hold: ";
        assert!(one.why.starts_with(why), "{}", one.why);
    }
}

#[tag(slow)]
#[test]
fn a_run_says_which_formats_have_an_encoded_body_and_judges_them_apart() {
    let scratch = Scratch::new();
    let battery = Battery::Development;
    let of = |family: Family| {
        let one = |entry: &&Entry| entry.family == family && entry.level == 1;
        *DEVELOPMENT.iter().find(one).unwrap()
    };
    let entries = [of(Family::Processed), of(Family::Sized)];
    let threads = NonZero::new(2).unwrap();
    written::write_entries(&scratch.0, battery, &entries, None, threads).unwrap();
    let asked = Asked {
        only: Some(entries[0].name()),
        ..asked(&[5], 2, None)
    };
    let document = run::run(&scratch.0, battery, &asked).unwrap();
    // The format under a process has an encoded body: its boundaries are
    // in no mean of its family, and are given apart.
    assert!(document.formats[0].encoded);
    let edges = &document.formats[0].runs[0].boundaries;
    assert!(edges.counts.real > 0 && edges.counts.fields > edges.counts.real);
    assert_eq!((document.means.len(), document.means[0].formats), (2, 1));
    let none = Over {
        mean: None,
        formats: 0,
    };
    assert_eq!(
        (document.means[0].f1, document.means[0].exact),
        (none, none)
    );
    assert_eq!(document.means[0].held_read.formats, 1);
    assert_eq!(document.encoded.len(), 1);
    let apart = &document.encoded[0];
    assert_eq!((apart.seen, apart.formats), (5, 1));
    assert_eq!(
        (apart.recall.mean, apart.exact.mean),
        (edges.recall, edges.exact)
    );
    assert!(
        document
            .table()
            .contains("Formats with an encoded body: processed_1_")
    );
    // A format with none says nothing of it.
    let asked = Asked {
        only: Some(entries[1].name()),
        ..asked
    };
    let plain = run::run(&scratch.0, battery, &asked).unwrap();
    assert!(!plain.formats[0].encoded && plain.encoded.is_empty());
    assert_eq!(plain.means[0].f1.formats, 1);
}

/// The search is run on a format whose truth the scorer has no price for,
/// as on any other: only the bits are not there, and the command says what
/// has no price and ends well.
#[tag(slow)]
#[test]
fn a_format_whose_truth_has_no_price_is_run_and_told() {
    let scratch = Scratch::new();
    let out = scratch.0.to_str().unwrap();
    let only = ["--only", "checked_1_1b1"];
    let (_, _, code) = battery(&[&["write", out][..], &only].concat());
    assert_eq!(code, Some(0));
    let run = ["run", out, "--seen", "1,5", "--budget", "3", "--jobs", "2"];
    let (text, error, code) = battery(&[&run[..], &only].concat());
    let document: Document = serde_json::from_str(&text).unwrap();
    // Once, whatever the counts of files seen.
    let [one] = &document.unpriced[..] else {
        panic!("{:?}", document.unpriced);
    };
    assert_eq!(one.of, "checked_1_1b1");
    assert!(one.why.contains("no rule for a relation: a checksum"));
    let told = format!("no price: {}: {}\n", one.of, one.why);
    assert_eq!((error, code), (told, Some(0)));
    assert!(document.failures().is_empty());
    let [of] = &document.formats[..] else {
        panic!("one format");
    };
    assert_eq!(of.runs.len(), 2);
    for run in &of.runs {
        assert_eq!(run.truth.no_score.as_ref(), Some(&one.why));
        assert_eq!((run.truth.saved_seen, run.truth.saved_held), (None, None));
        // The truth reads its files and refuses the wrong ones, and the
        // boundaries of the candidate are against its own.
        assert_eq!(run.truth.held_read, of.held);
        assert_eq!(run.truth.wrong_refused, of.wrong);
        assert!(run.boundaries.recall.is_some());
        assert!(run.candidate.saved_held.is_some());
    }
    for mean in &document.means {
        assert_eq!(mean.told_apart.formats, 1);
        assert_eq!(
            (mean.saved_held.formats, mean.truth_saved_held.formats),
            (0, 0)
        );
    }
}

#[tag(slow)]
#[test]
fn the_command_runs_one_small_format_and_gives_a_document_that_reads() {
    let scratch = Scratch::new();
    let out = scratch.0.to_str().unwrap();
    let (_, error, code) = battery(&["write", out, "--only", "sized_1_131"]);
    assert_eq!((error.as_str(), code), ("", Some(0)));
    let run = [
        "run",
        out,
        "--only",
        "sized_1_131",
        "--seen",
        "1,5",
        "--budget",
        "10",
    ];
    let (text, error, code) = battery(&[&run[..], &["--jobs", "2"]].concat());
    assert_eq!((error.as_str(), code), ("", Some(0)));
    let document: Document = serde_json::from_str(&text).unwrap();
    assert_eq!((document.budget, &document.seen[..]), (10, &[1, 5][..]));
    assert_eq!(document.formats[0].format, "sized_1_131");
    assert_eq!(document.formats[0].runs.len(), 2);
    assert!(document.none.is_empty());
    // Nothing of the machine or of the time is in it.
    assert!(!text.contains(out));
    for word in ["seconds\":", "elapsed", "duration", "took"] {
        let stated = text.matches(word).count();
        assert_eq!(stated, usize::from(word == "seconds\":"), "{word}");
    }
    // The same again, on one search at a time.
    let (again, _, _) = battery(&[&run[..], &["--jobs", "1"]].concat());
    assert_eq!(again, text);
    // As a table, by the run or from the document.
    let (table, _, code) = battery(&[&run[..], &["--table"]].concat());
    assert_eq!(code, Some(0));
    assert!(table.contains("| sized_1_131 | 5 |"), "{table}");
    let mut child = Command::new(env!("CARGO_BIN_EXE_battery"));
    let child = child
        .arg("table")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut child = child.spawn().unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    let made = child.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&made.stdout), table);
    assert_eq!(document.table(), table);
    // What is asked wrongly is refused.
    for (args, why) in [
        (
            &["run", out, "--seen", "0"][..],
            "--seen: a search sees a file at least",
        ),
        (
            &["run", out, "--seen", "a,b"][..],
            "--seen: not counts between commas",
        ),
        (
            &["run", out, "--budget", "much"][..],
            "--budget: not a number",
        ),
        (
            &["run", out, "--jobs", "0"][..],
            "--jobs: not a number above zero",
        ),
        (&["run"][..], "usage"),
    ] {
        let (out, error, code) = battery(args);
        assert_eq!((out.as_str(), code), ("", Some(2)), "{args:?}");
        assert!(error.contains(why), "{args:?}: {error}");
    }
}

#[test]
fn a_table_is_made_of_a_document_and_of_nothing_else() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_battery"));
    let child = child.arg("table").stdin(Stdio::piped());
    let child = child.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = child.spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"{}").unwrap();
    let made = child.wait_with_output().unwrap();
    assert_eq!(made.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&made.stderr).contains("not a document"));
}
