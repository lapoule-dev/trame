//! The sealed battery: what it is made of by count, and that opening it is
//! said. No test tells one of its formats: a failure names a place in it
//! and nothing more.

use std::collections::BTreeSet;

use trame_bench::battery::families::Family;
use trame_bench::battery::table::{Battery, DEVELOPMENT, SEALED};
use trame_bench::battery::written::Written;

use crate::command::battery;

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
    // The command says so on its first line, only when the battery is
    // asked for by name.
    let (out, _, code) = battery(&["list", "--battery", "sealed"]);
    assert_eq!(code, Some(0));
    assert_eq!(out.lines().next(), Some("The sealed battery was opened."));
    assert_eq!(
        out.lines().filter(|line| line.contains("opened")).count(),
        1
    );
    let (out, _, _) = battery(&["list"]);
    assert!(!out.contains("opened"));
}

#[test]
fn a_document_of_the_sealed_battery_says_that_it_was_opened() {
    use trame_bench::battery::run::Document;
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
