//! The evidence of descriptions on bytes that chance made.

use std::collections::BTreeMap;
use std::num::NonZero;
use std::time::Duration;

use trame_bench::battery::chance::{
    ANY, Asked, CANDIDATE, Chance, DRAWS, Document, Line, NOT_SEALED, Of, On, One, RARE, TRUTH,
    counts_say, faults, lines, measure, most, surprise, tail,
};
use trame_bench::battery::format::parser;
use trame_bench::battery::measure::where_read;
use trame_bench::battery::neighbours::{CLOCK, LIMIT};
use trame_bench::battery::table::{Battery, DEVELOPMENT, Entry};
use trame_bench::battery::{run, written};
use trame_testing::lowering::library;
use trame_testing::tag;

use crate::command::{Scratch, battery, battery_reading};

/// The figure whose bound speaks of bytes that are all as likely.
const EVIDENCE: &str = "evidence, seen";

fn asked(seen: &[usize], jobs: usize) -> Asked {
    Asked {
        seen: seen.to_vec(),
        budget: 30,
        jobs: NonZero::new(jobs).unwrap(),
        limit: LIMIT,
        only: None,
    }
}

#[test]
fn chance_keeps_the_lengths_and_a_shuffle_the_bytes() {
    let long: Vec<u8> = (0..=255).chain(0..=255).collect();
    let files: [&[u8]; 4] = [b"aaab", b"", &long, b"c"];
    let sorted = |files: &[&[u8]]| {
        let mut bytes = files.concat();
        bytes.sort_unstable();
        bytes
    };
    for chance in Chance::ALL {
        let made = chance.files(&files, 7);
        let made: Vec<&[u8]> = made.iter().map(|file| &file[..]).collect();
        let lengths: Vec<usize> = made.iter().map(|file| file.len()).collect();
        assert_eq!(lengths, [4, 0, 512, 1]);
        assert_ne!(made[2], &long[..]);
        // How often each byte comes is kept by a shuffle alone, over all the
        // files and not in each.
        let kept = sorted(&made) == sorted(&files);
        assert_eq!(kept, chance == Chance::Shuffled);
        assert_eq!(chance.files(&files, 7), made);
        assert_ne!(chance.files(&files, 8), made);
    }
    let shuffled = Chance::Shuffled.files(&files, 7);
    assert_ne!(sorted(&[&shuffled[0]]), b"aaab");
}

/// Every order of three bytes comes as often as another.
#[test]
fn a_shuffle_favours_no_order() {
    let mut orders: BTreeMap<Vec<u8>, usize> = BTreeMap::new();
    for seed in 0..6000 {
        let made = Chance::Shuffled.files(&[b"abc"], seed);
        *orders.entry(made.concat()).or_default() += 1;
    }
    assert_eq!(orders.len(), 6);
    assert!(
        orders.values().all(|count| (880..1120).contains(count)),
        "{orders:?}"
    );
}

/// Of few bytes the orders are counted one by one.
#[test]
fn the_counts_say_what_the_frequencies_leave() {
    assert_eq!(counts_say(&[]), 0.0);
    // One order, and the frequencies give it nothing.
    assert_eq!(counts_say(&[b"aaaa", b"a"]), 0.0);
    // Two bytes: two orders, and two bits.
    assert!((counts_say(&[b"ab"]) - 1.0).abs() < 1e-12);
    // `aab` over two files: three orders, and 3 log2 3 - 2 bits.
    let three = 3.0 * 3f64.log2() - 2.0 - 3f64.log2();
    assert!((counts_say(&[b"ab", b"a"]) - three).abs() < 1e-12);
    // It grows with the bytes that there are.
    let long: Vec<u8> = (0..=255).cycle().take(5120).collect();
    assert!(counts_say(&[&long]) > 500.0);
}

/// What the counts say is no fault, and what passes it is.
#[test]
fn only_what_passes_the_counts_too_is_above_the_bound() {
    let with = |bits: f64| {
        let mut formats = formats();
        for on in formats.iter_mut().flat_map(|of| &mut of.runs) {
            on.counts_say = bits;
        }
        formats
    };
    let surprise = |bits: f64| {
        let all = most(&with(bits));
        let of = all.iter().find(|most| most.format == "a_2").unwrap();
        assert_eq!((of.greatest, of.counts_say), (30.0, bits));
        assert_eq!((&of.what[..], &of.at[..]), ("a field dropped", "a_2/y"));
        of.surprise
    };
    assert!(surprise(0.0) < RARE && surprise(12.0) < RARE);
    assert_eq!(surprise(29.0), 1.0);
    assert_eq!(faults(&with(12.0), &[5]).len(), 2);
    assert_eq!(faults(&with(29.0), &[5]), Vec::<String>::new());
    // The evidence itself is told as it is.
    let line = &lines(&with(29.0), &[5])[0];
    assert_eq!(
        (line.greatest, line.above, line.surprise),
        (Some(30.0), [4, 3, 1], 1.0)
    );
}

#[test]
fn a_description_is_scored_on_the_files_that_it_reads() {
    let small = "{meta: {id: t}, seq: [{id: a, type: u1, valid: {max: 15}}]}";
    let parser = parser(&library(small)).unwrap();
    let some = where_read(&parser, &[b"\x01", b"\xff", b"\x02"])
        .unwrap()
        .unwrap();
    assert_eq!((some.files, some.structure.determined_bits), (2, 8.0));
    // Which two of three is paid: how many there are, and which.
    assert!((some.structure.which_bits - 12f64.log2()).abs() < 1e-9);
    assert_eq!(where_read(&parser, &[b"\xff"]), Ok(None));
    assert_eq!(where_read(&parser, &[]), Ok(None));
}

#[test]
fn a_tail_is_that_of_the_binomial_law() {
    assert!((tail(20, 0.5, 0) - 1.0).abs() < 1e-12);
    assert!((tail(3, 0.5, 2) - 0.5).abs() < 1e-12);
    assert!((tail(20, 1.0 / 32.0, 1) - (1.0 - (31f64 / 32.0).powi(20))).abs() < 1e-12);
    assert!((tail(4, 0.25, 4) - 0.25f64.powi(4)).abs() < 1e-15);
    assert_eq!(tail(4, 0.25, 5), 0.0);
}

#[test]
fn what_the_bound_allows_is_no_surprise() {
    let of = |some: &[f64]| {
        let mut all: Vec<Option<f64>> = some.iter().copied().map(Some).collect();
        all.resize(DRAWS, None);
        surprise(&all)
    };
    assert_eq!(of(&[]), 1.0);
    // Below 0 or a little above, as often as one likes.
    assert_eq!(of(&[-40.0; DRAWS]), 1.0);
    assert_eq!(of(&[4.9; DRAWS]), 1.0);
    // Above 5 bits, one draw of 20 is what may be; five are not.
    assert!(of(&[5.1]) > 0.1);
    assert!((of(&[5.1; 5]) - 3.0 * tail(DRAWS, 1.0 / 32.0, 5)).abs() < 1e-12);
    assert!(of(&[5.1; 5]) < RARE);
    // One above 10 is seldom, and one of 40 never is.
    assert!(
        (of(&[10.5]) - 3.0 * tail(DRAWS, 1.0 / 1024.0, 1).min(20.0 * 2f64.powf(-10.5))).abs()
            < 1e-12
    );
    assert!(of(&[10.5]) > RARE);
    assert!((of(&[40.0]) - 60.0 * 2f64.powi(-40)).abs() < 1e-20);
}

/// A description that has this evidence in the first draws, and that read
/// nothing in the others.
fn one(what: &str, at: &str, some: &[f64]) -> One {
    let mut evidence: Vec<Option<f64>> = some.iter().copied().map(Some).collect();
    evidence.resize(DRAWS, None);
    One {
        what: what.into(),
        at: at.into(),
        read: evidence
            .iter()
            .map(|one| usize::from(one.is_some()))
            .collect(),
        figures: BTreeMap::from([(EVIDENCE.to_string(), evidence)]),
    }
}

/// Two formats: in the second, a neighbour has more than chance gives, on
/// each way to draw.
fn formats() -> Vec<Of> {
    let on = |drawn: Chance, some: Vec<One>| On {
        seen: 5,
        drawn,
        counts_say: 0.0,
        descriptions: BTreeMap::from([(TRUTH.into(), 1), ("a field dropped".into(), 3)]),
        some,
    };
    let of = |format: &str, some: &dyn Fn() -> Vec<One>| Of {
        format: format.into(),
        runs: Chance::ALL
            .into_iter()
            .map(|drawn| on(drawn, some()))
            .collect(),
    };
    vec![
        of("a_1", &|| vec![one(TRUTH, "", &[-3.0, 1.0])]),
        of("a_2", &|| {
            let more = [6.0, -1.0, 30.0];
            vec![
                one("a field dropped", "a_2/x", &[2.0, 9.0]),
                one("a field dropped", "a_2/y", &more),
            ]
        }),
    ]
}

#[test]
fn the_greatest_of_a_draw_is_held_against_the_bound() {
    let formats = formats();
    let lines = lines(&formats, &[5]);
    let line = |what: &str, drawn: Chance| -> &Line {
        let is = |line: &&Line| {
            (&line.what[..], line.drawn, &line.figure[..]) == (what, drawn, EVIDENCE)
        };
        let mut found = lines.iter().filter(is);
        let line = found.next().unwrap();
        assert!(found.next().is_none());
        line
    };
    let any = line(ANY, Chance::Uniform);
    assert_eq!((any.formats, any.descriptions, any.read_none), (2, 8, 5));
    // Two draws of the first format have some, and three of the second,
    // where each of the two descriptions has the most of a draw.
    assert_eq!((any.draws, any.nothing), (2 * DRAWS, 2 * DRAWS - 5));
    assert_eq!((any.greatest, any.above), (Some(30.0), [4, 3, 1]));
    assert!(any.bound && any.surprise < RARE);
    let truth = line(TRUTH, Chance::Uniform);
    assert_eq!(
        (truth.formats, truth.descriptions, truth.read_none),
        (2, 2, 1)
    );
    assert_eq!(
        (truth.greatest, truth.above, truth.surprise),
        (Some(1.0), [1, 0, 0], 1.0)
    );
    // No search is there, so no line.
    assert!(lines.iter().all(|line| line.what != CANDIDATE));
    // The bound of this figure says nothing of files that are shuffled.
    assert!(!line(ANY, Chance::Shuffled).bound);

    // What is above it is named, with the format and the description.
    let [one, all] = &faults(&formats, &[5])[..] else {
        panic!("{:?}", faults(&formats, &[5]));
    };
    let told =
        "a_2, 5 seen, uniform: a field dropped at a_2/y has 30.0 bits of \"evidence, seen\", ";
    assert!(one.starts_with(told), "{one}");
    assert!(
        all.starts_with("all the formats, 5 seen, uniform: 3 of 40 draws are above 5 bits"),
        "{all}"
    );
    assert_eq!(faults(&formats[..1], &[5]), Vec::<String>::new());
}

#[tag(slow)]
#[test]
fn the_evidence_is_tried_on_what_was_written() {
    let scratch = Scratch::new();
    let named = |name: &&Entry| ["sized_1_131", "checked_1_1b1"].contains(&&name.name()[..]);
    let entries: Vec<Entry> = DEVELOPMENT.iter().filter(named).copied().collect();
    let development = Battery::Development;
    let threads = NonZero::new(2).unwrap();
    written::write_entries(&scratch.0, development, &entries, None, threads).unwrap();
    let found = measure(&scratch.0, development, &asked(&[3], 2)).unwrap();
    assert_eq!(
        measure(&scratch.0, development, &asked(&[3], 1)),
        Ok(found.clone())
    );
    assert_eq!(found.failures(), Vec::<String>::new());
    // Of a truth that has no price, the candidate alone is scored.
    let of = |format: &str| found.formats.iter().find(|of| of.format == format).unwrap();
    let alone = BTreeMap::from([(CANDIDATE.to_string(), 1)]);
    assert!(
        of("checked_1_1b1")
            .runs
            .iter()
            .all(|on| on.descriptions == alone)
    );
    assert!(found.no_price()[0].starts_with("checked_1_1b1: "));
    // Of the other, the truth and its neighbours too, on both ways to draw.
    let runs = &of("sized_1_131").runs;
    let drawn: Vec<Chance> = runs.iter().map(|on| on.drawn).collect();
    assert_eq!(drawn, Chance::ALL);
    for on in runs {
        assert_eq!(
            (on.seen, on.descriptions[TRUTH], on.descriptions[CANDIDATE]),
            (3, 1, 1)
        );
        assert!(on.descriptions.len() > 6, "{:?}", on.descriptions);
        assert_eq!(on.counts_say > 0.0, on.drawn == Chance::Shuffled);
        for one in &on.some {
            assert_eq!(one.read.len(), DRAWS);
            for (read, has) in one.read.iter().zip(&one.figures[EVIDENCE]) {
                assert_eq!(*read > 0, has.is_some());
            }
        }
    }
    assert_eq!(found.lines, lines(&found.formats, &[3]));
    assert_eq!(found.faults, faults(&found.formats, &[3]));
    assert_eq!(found.most, most(&found.formats));

    let out = scratch.0.to_str().unwrap();
    let args = [
        "chance", out, "--seen", "3", "--budget", "30", "--jobs", "2",
    ];
    let (text, error, _) = battery(&args);
    assert_eq!(serde_json::from_str::<Document>(&text).unwrap(), found);
    assert!(error.starts_with("no price: checked_1_1b1: "), "{error}");
    assert!(!text.contains(out));
    let (table, _, _) = battery(&[&args[..], &["--table"]].concat());
    assert_eq!(table, found.table());
    assert_eq!(battery_reading(&["table"], &text).0, table);

    // What reaches its time is told, and is in no line.
    let hurried = Asked {
        limit: Duration::ZERO,
        ..asked(&[3], 1)
    };
    let hurried = measure(&scratch.0, development, &hurried).unwrap();
    assert!(hurried.formats.is_empty() && hurried.lines.is_empty());
    let failures = hurried.failures();
    assert_eq!(failures.len(), 2);
    assert!(
        failures.iter().all(|why| why.contains(CLOCK)),
        "{failures:?}"
    );
    let more = measure(&scratch.0, development, &asked(&[9999], 1)).unwrap();
    assert!(more.failures()[0].contains("9999 are asked for"));
}

#[test]
fn an_evidence_above_the_bound_makes_the_command_fail() {
    let formats = formats();
    let document = |formats: Vec<Of>| Document {
        battery: "development".into(),
        seen: vec![5],
        budget: 30,
        draws: DRAWS,
        seed: 0xabc,
        time_limit_seconds: 60,
        lines: lines(&formats, &[5]),
        most: most(&formats),
        faults: faults(&formats, &[5]),
        formats,
        unpriced: Vec::new(),
        failed: Vec::new(),
    };
    let (above, below) = (document(formats.clone()), document(formats[..1].to_vec()));
    let read = |document: &Document| {
        battery_reading(&["table"], &serde_json::to_string(document).unwrap())
    };
    let (table, error, code) = read(&above);
    assert_eq!((table, code), (above.table(), Some(1)));
    assert!(
        error.starts_with("above the bound: a_2, 5 seen, uniform: "),
        "{error}"
    );
    let told = "| any description | 5 | uniform | evidence, seen | yes | 2 | 8 | 5 | 40 | 35 | 30.0 | 4 | 3 | 1 | ";
    assert!(above.table().contains(told), "{}", above.table());
    let told = "| any description | 5 | shuffled | evidence, seen | no | 2 | 8 | 5 | 40 | 35 | 30.0 | 4 | 3 | 1 | - |";
    assert!(above.table().contains(told));
    assert!(above.table().contains("from the seed 0xabc"));
    let told = "| a_2 | 5 | uniform | evidence, seen | 30.0 | 0.0 | a field dropped | a_2/y | ";
    assert!(above.table().contains(told), "{}", above.table());
    let (table, error, code) = read(&below);
    assert_eq!(
        (table, error, code),
        (below.table(), String::new(), Some(0))
    );
}

#[test]
fn the_sealed_battery_is_not_opened_for_it() {
    let nowhere = std::path::Path::new("no such directory");
    let sealed = measure(nowhere, Battery::Sealed, &asked(&[5], 1));
    assert_eq!(sealed, Err(NOT_SEALED.to_string()));
    let development = Battery::Development;
    let twice = measure(nowhere, development, &asked(&[5, 5], 1));
    assert_eq!(twice, Err(run::TWICE.to_string()));
}
