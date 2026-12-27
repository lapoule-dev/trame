//! The sealed battery: what it is made of by count, and that opening it is
//! said. No test tells one of its formats: a failure names a place in it
//! and nothing more.

use std::collections::BTreeSet;
use std::num::NonZero;
use std::path::Path;

use trame_bench::battery::families::Family;
use trame_bench::battery::run::{self, Asked, Bodies, Document, Mean, Over};
use trame_bench::battery::table::{Battery, DEVELOPMENT, SEALED};
use trame_bench::battery::written::{self, Written};
use trame_testing::tag;

use crate::command::{Scratch, battery, battery_reading};
use crate::measure::{asked, document, unmeasured};

fn over(mean: f64, formats: usize) -> Over {
    Over {
        mean: Some(mean),
        formats,
    }
}

#[test]
fn the_sealed_battery_is_twenty_formats_that_the_other_does_not_have() {
    let sealed = Battery::Sealed.entries();
    assert_eq!(SEALED, (10, 10));
    assert_eq!(sealed.len(), 20);
    // The same each time it is asked for.
    assert!(sealed == Battery::Sealed.entries());
    // Ten of one family each, of families that differ, then ten that mix
    // three: a family that mixes at the level that does.
    let (alone, mixed) = sealed.split_at(10);
    let families: BTreeSet<Family> = alone.iter().map(|entry| entry.family).collect();
    assert_eq!(families.len(), 10);
    assert!(alone.iter().all(|entry| (1..=2).contains(&entry.level)));
    assert!(mixed.iter().all(|entry| entry.level == 3));
    assert!(mixed.iter().all(|entry| entry.family.mixes()));
    // No seed and no name of the battery that is worked on.
    let known: BTreeSet<String> = DEVELOPMENT.iter().map(|entry| entry.name()).collect();
    let seeds: BTreeSet<u64> = DEVELOPMENT.iter().map(|entry| entry.seed).collect();
    let names: BTreeSet<String> = sealed.iter().map(|entry| entry.name()).collect();
    assert_eq!(names.len(), 20);
    assert!(names.is_disjoint(&known));
    assert!(sealed.iter().all(|entry| !seeds.contains(&entry.seed)));
    assert_ne!(Battery::Sealed.seed(), Battery::Development.seed());
    // Each is a format that can be drawn.
    for (place, entry) in sealed.iter().enumerate() {
        assert!(entry.format().is_ok(), "the format at {place} is not drawn");
    }
}

#[test]
fn the_battery_that_is_worked_on_is_the_table_and_is_asked_for_by_name() {
    assert_eq!(Battery::Development.entries(), DEVELOPMENT);
    assert_eq!(Battery::named("development"), Some(Battery::Development));
    assert_eq!(Battery::named("sealed"), Some(Battery::Sealed));
    assert_eq!(Battery::named("Sealed"), None);
    assert_eq!(
        Battery::named(Battery::Sealed.name()),
        Some(Battery::Sealed)
    );
}

#[test]
fn opening_the_sealed_battery_is_said_and_its_formats_are_not_told() {
    // What a writing tells: that it was opened, and counts.
    let written = Written::default();
    let told = written.told(Battery::Sealed);
    assert!(told.starts_with("The sealed battery was opened.\n"));
    assert!(told.contains("Battery: sealed"));
    assert!(told.contains("Formats: 0 written, 0 set aside"));
    assert!(!told.contains("| Format |"));
    // The other battery says nothing of it, and tells its formats.
    let told = written.told(Battery::Development);
    assert!(!told.contains("sealed") && told.contains("| Format |"));
    let (out, _, _) = battery(&["list"]);
    assert!(!out.contains("opened"));
}

#[test]
fn the_sealed_battery_is_not_listed() {
    // Nothing of what the command would print is shown by this test: were
    // it to list the battery, the test says only that it did.
    let refused = |args: &[&str]| {
        let (out, error, code) = battery(args);
        assert!(out.is_empty(), "something was printed");
        assert_eq!(code, Some(2));
        error
    };
    let error = refused(&["list", "--battery", "sealed"]);
    assert!(error.starts_with("the sealed battery is not listed"));
    // Nor one format of it, nor with files.
    let error = refused(&["list", "--battery", "sealed", "--files", "3"]);
    assert!(error.starts_with("the sealed battery is not listed"));
    let one = ["list", "--battery", "sealed", "--only", "plain_1_101"];
    assert!(refused(&one).starts_with("the sealed battery is not listed"));
    // And no format of it is measured alone: asked for by a name, a run
    // is refused before anything is read.
    let nowhere = Path::new("no such directory");
    let one = asked(&[1], 1, Some("plain_1_101"));
    let alone = run::run(nowhere, Battery::Sealed, &one);
    assert_eq!(alone, Err(run::SEALED_WHOLE.to_string()));
    let alone = [
        "run",
        "no such directory",
        "--battery",
        "sealed",
        "--only",
        "plain_1_101",
    ];
    assert!(refused(&alone).starts_with(run::SEALED_WHOLE));
    // The battery that is worked on is, of course.
    let whole = run::run(nowhere, Battery::Development, &one);
    assert!(whole.unwrap_err().contains("formats.tsv"));
}

/// The names that a document made by hand has, of formats, of families and
/// of fields: none is told of the sealed battery.
const NAMES: [&str; 8] = [
    "b_1_1", "b_2_2", "a_1_1", "\"b\"", "\"a\"", "| b |", "| a |", "f0",
];

#[test]
fn of_the_sealed_battery_a_document_holds_the_means_and_nothing_of_a_format() {
    let whole = unmeasured();
    let text = serde_json::to_string(&whole).unwrap();
    assert!(NAMES[..5].iter().all(|name| text.contains(name)));
    assert!(whole.table().contains("| b_1_1 |"));
    let sealed = whole.clone().sealed();
    assert!(sealed.sealed_opened);
    // No format, no family: the means over all the formats only.
    assert!(sealed.formats.is_empty());
    let all: Vec<&Mean> = (whole.means.iter())
        .filter(|mean| mean.family == run::ALL)
        .collect();
    assert_eq!(all.len(), 2);
    assert_eq!(sealed.means.iter().collect::<Vec<_>>(), all);
    // No candidate of a search on the files of no format either.
    assert_eq!(sealed.none.len(), whole.none.len());
    assert!(whole.none.iter().any(|one| one.outline.is_some()));
    assert!(sealed.none.iter().all(|one| one.outline.is_none()));
    // What had no measure is counted, by what it is and with no name and
    // no words: those of the scorer can name a field.
    let told: Vec<(&str, usize, &str)> = (sealed.failed.iter())
        .map(|one| (one.of.as_str(), one.seen, one.why.as_str()))
        .collect();
    let format = run::SEALED_FORMAT;
    let failed = [
        (format, 1, "the best candidate has no score"),
        (format, 5, "the search failed"),
    ];
    assert_eq!(told, failed);
    assert_eq!(sealed.failures().len(), whole.failures().len());
    // So is a truth that has no price, which is no failure there either.
    let no_price = format!("{format}: the truth has no score");
    assert_eq!(sealed.no_price(), [no_price]);
    // Neither the document nor its table has a name.
    let text = serde_json::to_string(&sealed).unwrap();
    let table = sealed.table();
    for name in NAMES {
        assert!(!text.contains(name), "{name}");
        assert!(!table.contains(name), "{name}");
    }
    assert!(table.starts_with("The sealed battery was opened.\n"));
    assert!(!table.contains("| Format |") && !table.contains("Means by family"));
    assert!(table.contains("Means over all the formats: of the sealed battery nothing is told"));
    // Three formats with one file seen, and two with five: the search of
    // the third failed.
    assert!(table.contains("| all | 3 | 1 |") && table.contains("| all | 2 | 5 |"));
    // It reads again, and is the same when it is sealed again.
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), sealed);
    assert_eq!(sealed.clone().sealed(), sealed);
}

#[test]
fn the_table_of_a_document_of_the_sealed_battery_tells_no_format_whatever_it_holds() {
    // A document that says it is of the sealed battery and holds lines
    // of formats, as one made before the battery was kept sealed: the
    // command that makes its table tells none of them.
    let mut held = unmeasured();
    held.sealed_opened = true;
    let text = serde_json::to_string(&held).unwrap();
    assert!(NAMES[..5].iter().all(|name| text.contains(name)));
    let (table, error, code) = battery_reading(&["table"], &text);
    assert_eq!(table, held.clone().sealed().table());
    for name in NAMES {
        assert!(!table.contains(name) && !error.contains(name), "{name}");
    }
    // What had no measure is counted all the same, with what had no price,
    // and the command fails.
    assert_eq!(code, Some(1));
    let unnamed = format!(
        "not measured: {}, 5 seen: the search failed\n",
        run::SEALED_FORMAT
    );
    assert!(error.contains(&unnamed), "{error}");
    assert_eq!(error.lines().count(), 4);
    let no_price = format!("no price: {}: the truth has no score\n", run::SEALED_FORMAT);
    assert!(error.starts_with(&no_price), "{error}");
    // The table of the battery that is worked on has its formats.
    held.sealed_opened = false;
    let text = serde_json::to_string(&held).unwrap();
    let (table, _, _) = battery_reading(&["table"], &text);
    assert!(table.contains("| b_1_1 |") && table == held.table());
}

#[test]
fn the_encoded_bodies_of_one_sealed_format_are_not_given_apart() {
    let bodies = |formats: usize| Bodies {
        seen: 5,
        formats,
        precision: over(0.5, formats),
        recall: over(0.25, formats),
        f1: over(0.125, formats),
        exact: over(0.75, formats),
    };
    let mut whole = document();
    whole.encoded = vec![bodies(1)];
    whole.formats[0].encoded = true;
    assert!(
        whole
            .table()
            .contains("Formats with an encoded body: b_1_1.")
    );
    // Those of one format would be that format's.
    assert!(whole.clone().sealed().encoded.is_empty());
    // Those of several are a mean, and the formats are not named.
    whole.encoded = vec![bodies(2)];
    whole.formats[1].encoded = true;
    let sealed = whole.sealed();
    assert_eq!(sealed.encoded, [bodies(2)]);
    let table = sealed.table();
    assert!(table.contains("Formats with an encoded body: not named."));
    assert!(
        table.contains("| 5 | 2 | 50.0 | 25.0 | 12.5 | 75.0 |"),
        "{table}"
    );
    assert!(!table.contains("b_1_1") && !table.contains("b_2_2"));
}

#[tag(slow)]
#[test]
fn a_run_under_the_name_of_the_sealed_battery_gives_the_means_only() {
    // A format of the battery that is worked on, written as that battery
    // and put where the sealed one is looked for: the sealed battery
    // itself is not drawn, written or measured here.
    let scratch = Scratch::new();
    let entries = [DEVELOPMENT[0]];
    let threads = NonZero::new(2).unwrap();
    let development = Battery::Development;
    written::write_entries(&scratch.0, development, &entries, None, threads).unwrap();
    let how = Asked {
        budget: 3,
        ..asked(&[1, 5], 2, None)
    };
    let open = run::run(&scratch.0, development, &how).unwrap();
    assert_eq!((open.formats.len(), open.means.len()), (1, 4));
    let place = |battery: Battery| scratch.0.join(battery.name());
    std::fs::rename(place(development), place(Battery::Sealed)).unwrap();
    let sealed = run::run(&scratch.0, Battery::Sealed, &how).unwrap();
    assert!(sealed.sealed_opened && sealed.battery == "sealed");
    assert!(sealed.formats.is_empty() && sealed.failed.is_empty());
    // The means over all the formats are what they are when all is told.
    assert_eq!(sealed.means, open.means[2..]);
    assert!(sealed.means.iter().all(|mean| mean.family == run::ALL));
    assert!(sealed.means[1].saved_held.mean.is_some());
    assert_eq!(sealed.none.len(), open.none.len());
    assert!(sealed.none.iter().all(|one| one.outline.is_none()));
    let text = serde_json::to_string(&sealed).unwrap();
    let table = sealed.table();
    let names = [
        "plain_1_101",
        "\"plain\"",
        "| plain |",
        "outline\":\"",
        "constant",
        "| Format |",
    ];
    let whole = serde_json::to_string(&open).unwrap() + &open.table();
    for name in names {
        assert!(whole.contains(name), "{name}");
        assert!(!text.contains(name) && !table.contains(name), "{name}");
    }
    // By the command, the same: what it prints is the document sealed.
    let out = scratch.0.to_str().unwrap();
    let run = ["run", out, "--battery", "sealed", "--seen", "1,5"];
    let (printed, error, code) = battery(&[&run[..], &["--budget", "3", "--jobs", "2"]].concat());
    assert_eq!((error.as_str(), code), ("", Some(0)));
    assert_eq!(serde_json::from_str::<Document>(&printed).unwrap(), sealed);
    // What cannot be read is told without the name that its place has.
    let truth = place(Battery::Sealed).join("plain_1_101/truth.bin");
    std::fs::remove_file(truth).unwrap();
    let unread = run::run(&scratch.0, Battery::Sealed, &how).unwrap_err();
    assert_eq!(
        unread,
        format!("{} is not read as it was written", run::SEALED_FORMAT)
    );
    let (printed, error, code) = battery(&[&run[..], &["--budget", "3", "--jobs", "2"]].concat());
    assert_eq!((printed.as_str(), code), ("", Some(2)));
    assert!(!error.contains("plain"), "{error}");
    // Of the battery that is worked on, the place is told.
    std::fs::rename(place(Battery::Sealed), place(development)).unwrap();
    let unread = run::run(&scratch.0, development, &how).unwrap_err();
    assert!(unread.contains("plain_1_101/truth.bin"), "{unread}");
}

#[test]
fn a_document_of_the_sealed_battery_says_that_it_was_opened() {
    let document = |battery: Battery| Document {
        battery: battery.name().into(),
        sealed_opened: battery == Battery::Sealed,
        budget: 1,
        each: 1,
        time_limit_seconds: 1,
        seen: vec![1],
        formats: Vec::new(),
        none: Vec::new(),
        means: Vec::new(),
        encoded: Vec::new(),
        unpriced: Vec::new(),
        failed: Vec::new(),
    };
    let sealed = document(Battery::Sealed);
    let text = serde_json::to_string(&sealed).unwrap();
    assert!(text.contains("\"sealed_opened\":true"), "{text}");
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), sealed);
    assert!(
        sealed
            .table()
            .starts_with("The sealed battery was opened.\n")
    );
    let other = document(Battery::Development);
    let text = serde_json::to_string(&other).unwrap();
    assert!(!text.contains("sealed"), "{text}");
    assert!(!other.table().contains("opened"));
}
