//! The truths of a battery against their neighbours.

use std::collections::BTreeMap;
use std::fs;
use std::num::NonZero;
use std::time::Duration;

use trame_bench::battery::figures::Stands;
use trame_bench::battery::measure::Lack;
use trame_bench::battery::near::{Change, Seen, neighbours};
use trame_bench::battery::neighbours::{
    Asked, CLOCK, Document, Kind, LIMIT, Near, Of, Run, Tried, kinds, measure,
};
use trame_bench::battery::run::{self, Failed, Unpriced};
use trame_bench::battery::table::{Battery, DEVELOPMENT, Entry};
use trame_bench::battery::told::{DRAWN, Share, Told};
use trame_bench::battery::written;
use trame_core::model;
use trame_testing::tag;

use crate::command::{Scratch, battery, battery_reading};
use crate::figures::figures;

fn asked(seen: &[usize], jobs: usize, only: Option<&str>) -> Asked {
    Asked {
        seen: seen.to_vec(),
        jobs: NonZero::new(jobs).unwrap(),
        limit: LIMIT,
        only: only.map(str::to_string),
    }
}

/// A neighbour that the truth is this far ahead of, by the bits and by the
/// evidence.
fn near(change: Change, at: &str, bits: f64, evidence: f64) -> Near {
    Near {
        change: change.name().into(),
        at: at.into(),
        held_read: 3,
        held_gave_up: 0,
        ahead: figures(&[("bits, seen", bits), ("evidence, seen", evidence)]),
        told: Some(Told::Looser),
        no_score: None,
        lack: None,
    }
}

/// A document made by hand: two formats on two counts of files seen, one
/// kind that both have and one that the second has alone.
fn document() -> Document {
    let tried = |made: usize, no_description: usize, not_read: usize| Tried {
        made,
        no_description,
        not_read,
        gave_up: 0,
    };
    let of = |format: &str, runs: Vec<Run>| Of {
        format: format.into(),
        family: "a".into(),
        held: 4,
        drawn: 100,
        runs,
    };
    let run = |seen: usize, all: Vec<(Change, Tried)>, near: Vec<Near>| Run {
        seen,
        tried: all
            .into_iter()
            .map(|(change, tried)| (change.name().into(), tried))
            .collect(),
        more: 0,
        near,
    };
    let unpriced = Near {
        ahead: figures(&[]),
        told: None,
        no_score: Some("no rule for this | or that".into()),
        lack: Some(Lack::Rule),
        held_gave_up: 2,
        ..near(Change::Cut, "a_2/z", 0.0, 0.0)
    };
    let formats = vec![
        of(
            "a_1",
            vec![
                run(
                    5,
                    vec![(Change::Cut, tried(3, 1, 0))],
                    vec![
                        near(Change::Cut, "a_1/x", 2.0, -1.0),
                        Near {
                            told: Some(Told::Same),
                            ..near(Change::Cut, "a_1/y", 0.0, -7.0)
                        },
                    ],
                ),
                run(20, vec![(Change::Cut, tried(3, 1, 2))], vec![]),
            ],
        ),
        of(
            "a_2",
            vec![run(
                5,
                vec![
                    (Change::Cut, tried(4, 0, 2)),
                    (Change::Plain, tried(1, 0, 0)),
                ],
                vec![
                    near(Change::Cut, "a_2/x", 5.0, 4.0),
                    unpriced,
                    Near {
                        told: Some(Told::Tighter),
                        ..near(Change::Plain, "a_2/c", 9.0, 9.0)
                    },
                ],
            )],
        ),
    ];
    let seen = vec![5, 20];
    Document {
        battery: "development".into(),
        time_limit_seconds: 60,
        most: 16,
        seed: 0xabc,
        tries: 100,
        sealed_opened: false,
        kinds: kinds(&formats, &seen),
        seen,
        formats,
        unpriced: vec![Unpriced {
            of: "a_3".into(),
            why: "a | b".into(),
        }],
        failed: vec![Failed {
            of: "a_4".into(),
            seen: 20,
            why: "a panic: in a_4/x".into(),
        }],
    }
}

fn kind<'a>(document: &'a Document, change: &str, seen: usize) -> &'a Kind {
    told(document, change, None, seen)
}

fn told<'a>(document: &'a Document, change: &str, how: Option<Told>, seen: usize) -> &'a Kind {
    let is = |kind: &&Kind| (&kind.change[..], kind.told, kind.seen) == (change, how, seen);
    document.kinds.iter().find(is).unwrap()
}

#[test]
fn the_neighbours_are_counted_by_the_kind_of_the_change() {
    let document = document();
    let line = |kind: &'_ Kind| (kind.told, kind.change.clone(), kind.seen);
    let all: Vec<(Option<Told>, String, usize)> = document.kinds.iter().map(line).collect();
    let (cut, plain) = (Change::Cut.name(), Change::Plain.name());
    // However they are told, then by how the files tell them.
    let expected = [
        (None, cut, 5),
        (None, cut, 20),
        (None, plain, 5),
        (None, run::ALL, 5),
        (None, run::ALL, 20),
        (Some(Told::Same), cut, 5),
        (Some(Told::Same), run::ALL, 5),
        (Some(Told::Looser), cut, 5),
        (Some(Told::Looser), run::ALL, 5),
        (Some(Told::Tighter), plain, 5),
        (Some(Told::Tighter), run::ALL, 5),
    ];
    assert_eq!(
        all,
        expected.map(|(told, change, seen)| (told, change.to_string(), seen))
    );
    let cuts = kind(&document, cut, 5);
    let tried = Tried {
        made: 7,
        no_description: 1,
        not_read: 2,
        gave_up: 0,
    };
    assert_eq!((cuts.formats, cuts.tried), (2, tried));
    // One that has no score is in no share of any figure.
    assert_eq!((cuts.no_score, cuts.kept), (1, 3));
    let stands = |ahead, same, behind, behind_by| Stands {
        ahead,
        same,
        behind,
        behind_by,
    };
    assert_eq!(cuts.stands["bits, seen"], stands(2, 1, 0, None));
    assert_eq!(cuts.stands["evidence, seen"], stands(1, 0, 2, Some(4.0)));
    let whole = kind(&document, run::ALL, 5);
    assert_eq!((whole.tried.made, whole.kept, whole.formats), (8, 4, 2));
    assert_eq!(whole.stands["evidence, seen"].ahead, 2);
    // None that is kept is not none that was made.
    let none = kind(&document, cut, 20);
    assert_eq!((none.tried.made, none.kept), (3, 0));
    assert_eq!((none.kept_formats, none.ahead.len()), (0, 0));
    // What was made is told of all of them only: one that is in no share is
    // told by nothing.
    let looser = told(&document, run::ALL, Some(Told::Looser), 5);
    assert_eq!((looser.formats, looser.kept, looser.no_score), (2, 2, 0));
    assert_eq!(looser.tried, Tried::default());
}

/// The formats are the draws, and not the neighbours: one that has more of
/// them weighs no more.
#[test]
fn a_share_is_a_mean_over_the_formats() {
    let document = document();
    let cuts = kind(&document, Change::Cut.name(), 5);
    // Of the first format one of two and none of two, of the second all.
    assert_eq!(cuts.kept_formats, 2);
    assert_eq!(cuts.ahead["bits, seen"], Share::of(&[0.5, 1.0]).unwrap());
    assert_eq!(cuts.behind["bits, seen"], Share::of(&[0.0, 0.0]).unwrap());
    assert_eq!(
        cuts.ahead["evidence, seen"],
        Share::of(&[0.0, 1.0]).unwrap()
    );
    assert_eq!(
        cuts.behind["evidence, seen"],
        Share::of(&[1.0, 0.0]).unwrap()
    );
    // A figure that none of them has is in no share.
    assert!(!cuts.ahead.contains_key("bits, held"));
    // Only those that are told so.
    let same = told(&document, Change::Cut.name(), Some(Told::Same), 5);
    assert_eq!((same.kept_formats, same.kept), (1, 1));
    assert_eq!(same.behind["evidence, seen"], Share::of(&[1.0]).unwrap());
}

#[test]
fn the_table_of_the_neighbours_has_the_share_and_what_is_ahead_of_the_truth() {
    let document = document();
    let table = document.table();
    let line = |start: &str| -> Vec<Vec<&str>> {
        let lines = table.lines().filter(|line| line.starts_with(start));
        lines
            .map(|line| line.trim_matches('|').split('|').map(str::trim).collect())
            .collect()
    };
    // What was made, then the shares of all and of those told by no file
    // and of the looser, then the one that is the furthest ahead.
    let lines = line("| a field cut in two |");
    let on_five = |line: &&Vec<&str>| line[1] == "5";
    let made: Vec<&Vec<&str>> = lines.iter().filter(on_five).collect();
    assert_eq!(made.len(), 1, "{table}");
    assert_eq!(made[0][2..], ["2", "7", "1", "2", "0", "1", "3"]);
    let shares = |how: &str| -> Vec<&str> {
        let is = |line: &&Vec<&str>| line[1..3] == [how, "5"] && line.len() == 5 + 3 * 4;
        let found: Vec<&Vec<&str>> = lines.iter().filter(is).collect();
        assert_eq!(found.len(), 1, "{how}: {table}");
        found[0][3..].to_vec()
    };
    // Ahead, behind and by how much, for each figure in its order.
    assert_eq!(
        shares("all"),
        [
            "2",
            "3",
            "75 (50 to 100)",
            "0 (0 to 0)",
            "-",
            "-",
            "-",
            "-",
            "50 (0 to 100)",
            "50 (0 to 100)",
            "4.0",
            "-",
            "-",
            "-"
        ]
    );
    assert_eq!(
        shares("told by no file"),
        [
            "1",
            "1",
            "0 (0 to 0)",
            "0 (0 to 0)",
            "-",
            "-",
            "-",
            "-",
            "0 (0 to 0)",
            "100 (100 to 100)",
            "7.0",
            "-",
            "-",
            "-"
        ]
    );
    assert_eq!(shares("looser")[..2], ["2", "2"]);
    // The one that is the furthest ahead of its truth, by the figure where
    // one is, with how it is told.
    let expected = [
        "told by no file",
        "5",
        "evidence, seen",
        "a_1",
        "a_1/y",
        "3/4",
        "0.0",
        "-",
        "-7.0",
        "-",
    ];
    assert!(lines.iter().any(|line| line[1..] == expected), "{table}");
    // Of what nothing is kept there is no share.
    let none = |line: &&Vec<&str>| line[1..5] == ["all", "20", "0", "0"];
    let none = lines.iter().find(none).unwrap();
    assert!(none[5..].iter().all(|cell| *cell == "-"));
    // The head says how they were drawn, for how long, and how they are told.
    assert!(table.contains("16 of a kind at most of a truth, drawn from the seed 0xabc"));
    assert!(table.contains("during 60 seconds at most"));
    assert!(table.contains("that its generator gives in 100 tries more"));
    assert!(table.contains("the formats are drawn again 10000 times, from the seed 0x626f6f74"));
    // Two formats are too few to say anything of, and six are not.
    assert!(!table.contains(" *"));
    let mut six = document.clone();
    six.formats = vec![six.formats[1].clone(); 6];
    six.kinds = kinds(&six.formats, &six.seen);
    assert!(six.table().contains("100 (100 to 100) *"));
    // Why a neighbour has no score, and what was given up on.
    assert!(table.contains("| no price | no rule for this \\| or that | 1 |"));
    assert!(table.contains(
        "With 5 files seen, 1 neighbours have files kept out that were given up on, 2 in all"
    ));
    assert!(!table.contains("With 20 files seen"));
    assert!(table.contains("| a_3 | a \\| b |"));
    assert!(table.contains("| a_4 | 20 | a panic: in a_4/x |"));
    assert_eq!(document.no_price(), ["a_3: a | b"]);
    assert_eq!(document.failures(), ["a_4, 20 seen: a panic: in a_4/x"]);
    // It reads again, and the command makes the same table of it.
    let text = serde_json::to_string(&document).unwrap();
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), document);
    let (printed, error, code) = battery_reading(&["table"], &text);
    assert_eq!(printed, table);
    let told = "no price: a_3: a | b\nnot measured: a_4, 20 seen: a panic: in a_4/x\n";
    assert_eq!((error.as_str(), code), (told, Some(1)));
}

#[test]
fn of_the_sealed_battery_the_neighbours_are_told_over_several_formats_only() {
    let whole = document();
    let sealed = whole.clone().sealed();
    assert!(sealed.sealed_opened && sealed.formats.is_empty());
    // The kind that one format has alone is that format, and so is what is
    // left when the other kinds are taken from the whole: the whole alone is
    // told, and nothing of what one format has on another count of files.
    let line = |kind: &Kind| (kind.told, kind.change.clone(), kind.seen, kind.formats);
    let all: Vec<_> = sealed.kinds.iter().map(line).collect();
    assert_eq!(all, [(None, run::ALL.to_string(), 5, 2)]);
    let text = serde_json::to_string(&sealed).unwrap();
    let table = sealed.table();
    assert!(table.starts_with("The sealed battery was opened.\n"));
    assert!(serde_json::to_string(&whole).unwrap().contains("a_1/x"));
    for name in [
        "a_1",
        "a_2",
        "a_3",
        "a_4",
        "a | b",
        "a \\| b",
        "no rule for",
    ] {
        assert!(!text.contains(name) && !table.contains(name), "{name}");
    }
    assert_eq!(sealed.failures().len(), 1);
    assert_eq!(sealed.no_price().len(), 1);
    // Where each part is of several formats, the parts are told, but not
    // how the files tell the neighbours of one kind.
    let mut wide = whole.clone();
    let mut again = wide.formats.clone();
    for of in &mut again {
        of.format.push_str("_again");
    }
    wide.formats.extend(again);
    wide.kinds = kinds(&wide.formats, &wide.seen);
    let wide: Vec<_> = wide.sealed().kinds.iter().map(line).collect();
    let (cut, plain) = (Change::Cut.name(), Change::Plain.name());
    let expected = [
        (None, cut, 5, 4),
        (None, cut, 20, 2),
        (None, plain, 5, 2),
        (None, run::ALL, 5, 4),
        (None, run::ALL, 20, 2),
        (Some(Told::Same), run::ALL, 5, 2),
        (Some(Told::Looser), run::ALL, 5, 4),
        (Some(Told::Tighter), run::ALL, 5, 2),
    ];
    let expected = expected.map(|(told, kind, seen, of)| (told, kind.to_string(), seen, of));
    assert_eq!(wide, expected);
    // The command seals a document that says it is of that battery and
    // holds more.
    let held = Document {
        sealed_opened: true,
        ..whole
    };
    let (printed, _, _) = battery_reading(&["table"], &serde_json::to_string(&held).unwrap());
    assert_eq!(printed, table);
    // Nor is one format of it asked for.
    let nowhere = std::path::Path::new("no such directory");
    let alone = measure(nowhere, Battery::Sealed, &asked(&[5], 1, Some("a_1")));
    assert_eq!(alone, Err(run::SEALED_WHOLE.to_string()));
}

#[tag(slow)]
#[test]
fn the_neighbours_of_the_truths_are_measured_on_what_was_written() {
    let scratch = Scratch::new();
    let named = |name: &&Entry| ["sized_1_131", "checked_1_1b1"].contains(&&name.name()[..]);
    let entries: Vec<Entry> = DEVELOPMENT.iter().filter(named).copied().collect();
    let threads = NonZero::new(2).unwrap();
    let development = Battery::Development;
    written::write_entries(&scratch.0, development, &entries, None, threads).unwrap();
    let found = measure(&scratch.0, development, &asked(&[3, 6], 2, None)).unwrap();
    // On one thread, the same.
    let alone = measure(&scratch.0, development, &asked(&[3, 6], 1, None)).unwrap();
    assert_eq!(alone, found);
    assert_eq!(found.failures(), Vec::<String>::new());
    // A truth that has no price has no neighbours, and is told once.
    let [unpriced] = &found.no_price()[..] else {
        panic!("{:?}", found.no_price());
    };
    assert!(unpriced.starts_with("checked_1_1b1: "), "{unpriced}");
    let [of] = &found.formats[..] else {
        panic!("one format");
    };
    assert_eq!((of.format.as_str(), of.runs.len()), ("sized_1_131", 2));
    assert!(of.drawn > DRAWN / 2 && of.drawn <= DRAWN);
    for run in &of.runs {
        let made: BTreeMap<&str, usize> = run
            .tried
            .iter()
            .map(|(name, tried)| (&name[..], tried.made))
            .collect();
        assert!(made.len() >= 6, "{made:?}");
        // Each that was made is told once: as kept, or as what it is not.
        // With a boundary moved, some do not read the files.
        let not_read = |change: Change| run.tried[change.name()].not_read;
        assert!(not_read(Change::Moved) > 0, "{:?}", run.tried);
        let mut left = 0;
        for tried in run.tried.values() {
            left += tried.made - tried.no_description - tried.not_read;
        }
        assert_eq!(run.near.len(), left);
        // The length dropped reads every file: the truth is ahead of it by
        // the evidence, for all that it says of the files.
        let dropped = run
            .near
            .iter()
            .filter(|near| near.change == Change::Unsized.name());
        let dropped: Vec<&Near> = dropped.collect();
        assert!(!dropped.is_empty());
        assert!(dropped.iter().all(|near| near.held_read == of.held));
        // It accepts files that the truth refuses, and refuses none of the
        // format.
        let looser = |near: &&Near| near.told == Some(Told::Looser);
        assert!(dropped.iter().all(looser), "{dropped:?}");
        for near in &run.near {
            assert_eq!(near.no_score.is_some(), near.ahead.0.is_empty(), "{near:?}");
            assert_eq!(near.no_score.is_some(), near.told.is_none(), "{near:?}");
            // One that refuses a file kept out is tighter, at least.
            if near.held_read < of.held {
                let tighter = [Some(Told::Tighter), Some(Told::Both)];
                assert!(tighter.contains(&near.told), "{near:?}");
            }
        }
    }
    // Values seen in few files are not all that there are: a file kept out
    // is refused.
    let accident = |near: &&Near| near.change == Change::Accident.name();
    let few = of.runs[0].near.iter().filter(accident);
    assert!(few.clone().count() > 0);
    assert!(few.clone().any(|near| near.held_read < of.held));
    // How a neighbour is told does not depend on how many files are seen.
    for near in &of.runs[0].near {
        let same = |other: &&Near| (&other.change, &other.at) == (&near.change, &near.at);
        if [Change::Unsized.name(), Change::Joined.name()].contains(&&near.change[..])
            && let Some(other) = of.runs[1].near.iter().find(same)
        {
            assert_eq!(other.told, near.told);
        }
    }
    assert_eq!(found.kinds, kinds(&found.formats, &[3, 6]));

    // The command prints the document, or its table.
    let out = scratch.0.to_str().unwrap();
    let args = ["neighbours", out, "--seen", "3,6", "--jobs", "2"];
    let (text, error, code) = battery(&args);
    assert_eq!((error, code), (format!("no price: {unpriced}\n"), Some(0)));
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), found);
    assert!(!text.contains(out));
    let (table, _, _) = battery(&[&args[..], &["--table"]].concat());
    assert_eq!(table, found.table());

    // A format that reaches its time is told, for each count of files seen,
    // and is in no table; the truth that has no price is told as before.
    let hurried = Asked {
        limit: Duration::ZERO,
        ..asked(&[3, 6], 2, None)
    };
    let hurried = measure(&scratch.0, development, &hurried).unwrap();
    assert!(hurried.formats.is_empty() && hurried.kinds.is_empty());
    let [three, six] = &hurried.failures()[..] else {
        panic!("{:?}", hurried.failures());
    };
    let told = |seen: usize| format!("sized_1_131, {seen} seen: {CLOCK}: 0 of ");
    assert!(
        three.starts_with(&told(3)) && six.starts_with(&told(6)),
        "{three}"
    );
    assert_eq!(hurried.no_price(), found.no_price());
    let (table, error, code) = battery(&[&args[..], &["--limit", "0", "--table"]].concat());
    assert_eq!((table, code), (hurried.table(), Some(1)));
    assert!(
        error.contains(&format!("not measured: {three}\n")),
        "{error}"
    );

    // Nor is a truth measured that its generator no longer has, even if it
    // reads every file: what is drawn would tell nothing of it.
    let truth_of = |name: &str| scratch.0.join("development").join(name).join("truth.bin");
    let own = fs::read(truth_of("sized_1_131")).unwrap();
    let library = model::store::parse(&own).unwrap();
    let (near, _) = neighbours(&library, &Seen::default());
    let looser = near
        .iter()
        .find(|near| near.change == Change::Unsized)
        .unwrap();
    let bytes = model::store::to_bytes(&looser.library);
    fs::write(truth_of("sized_1_131"), bytes).unwrap();
    let changed = measure(
        &scratch.0,
        development,
        &asked(&[3], 1, Some("sized_1_131")),
    )
    .unwrap();
    let why = "sized_1_131, 3 seen: no file of the format is drawn: its generator has another truth than the one that was written";
    assert_eq!(changed.failures(), [why]);
    assert!(changed.formats.is_empty());

    // A truth that does not read its files makes the command fail.
    let truth = |name: &str| scratch.0.join("development").join(name).join("truth.bin");
    fs::copy(truth("checked_1_1b1"), truth("sized_1_131")).unwrap();
    let only = ["--only", "sized_1_131"];
    let (text, error, code) = battery(&[&args[..], &only].concat());
    let told = "not measured: sized_1_131, 3 seen: the truth refuses a file of its format: ";
    assert!(error.starts_with(told), "{error}");
    assert_eq!(code, Some(1));
    let failed: Document = serde_json::from_str(&text).unwrap();
    assert_eq!((failed.formats.len(), failed.failed.len()), (0, 2));
    // More files than were written, a count twice, no such format.
    let more = measure(&scratch.0, development, &asked(&[9999], 1, None)).unwrap();
    assert!(more.failures()[0].contains("9999 are asked for"));
    let twice = measure(&scratch.0, development, &asked(&[5, 5], 1, None));
    assert_eq!(twice, Err(run::TWICE.to_string()));
    let none = measure(&scratch.0, development, &asked(&[5], 1, Some("none")));
    assert_eq!(none, Err("none: no such format was written".to_string()));
}

/// A neighbour of which the engine gives up on a file seen is neither kept
/// nor one that does not read it; nor is a truth that has an end none.
#[test]
fn a_neighbour_that_is_given_up_on_is_counted_apart() {
    let run = Run {
        seen: 5,
        tried: BTreeMap::from([(
            Change::Turned.name().to_string(),
            Tried {
                made: 4,
                no_description: 0,
                not_read: 1,
                gave_up: 2,
            },
        )]),
        more: 0,
        near: vec![near(Change::Turned, "a_1/x", 1.0, 1.0)],
    };
    let of = Of {
        format: "a_1".into(),
        family: "a".into(),
        held: 4,
        drawn: 100,
        runs: vec![run],
    };
    let kinds = kinds(&[of], &[5]);
    assert_eq!((kinds[0].tried.gave_up, kinds[0].kept), (2, 1));
    let document = Document {
        kinds,
        ..document()
    };
    let table = document.table();
    let line = format!(
        "| {} | 5 | 1 | 4 | 0 | 1 | 2 | 0 | 1 |",
        Change::Turned.name()
    );
    assert!(table.contains(&line), "{table}");
}
