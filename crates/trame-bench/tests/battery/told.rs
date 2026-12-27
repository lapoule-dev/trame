//! How the files of a format tell a description from its truth, and a
//! share over formats.

use std::num::NonZero;

use trame_bench::battery::format::{HELD, SEEN, parser, refused};
use trame_bench::battery::table::DEVELOPMENT;
use trame_bench::battery::told::{Any, DRAWN, FORMATS, Share, Told, drawn, told};
use trame_testing::lowering::library;

use crate::leaves::endless;

/// How files of the format and wrong ones tell a description of a number
/// that is this one.
fn how(valid: &str, real: &[&[u8]], wrong: &[&[u8]]) -> Told {
    let source = format!("{{meta: {{id: t}}, seq: [{{id: a, type: u1, valid: {valid}}}]}}");
    let with = parser(&library(&source)).unwrap();
    told(
        &with,
        Any::default(),
        real.iter().copied(),
        wrong.iter().copied(),
    )
}

#[test]
fn a_neighbour_is_told_in_one_direction_by_each_sort_of_files() {
    // The truth is that the number is 4 at most.
    let real: [&[u8]; 3] = [b"\x01", b"\x04", b"\x02"];
    let wrong: [&[u8]; 3] = [b"\x09", b"\x05", b"\x01\x01"];
    assert_eq!(how("{max: 4}", &real, &wrong), Told::Same);
    assert_eq!(how("{max: 5}", &real, &wrong), Told::Looser);
    assert_eq!(how("{max: 3}", &real, &wrong), Told::Tighter);
    assert_eq!(how("{any-of: [1, 5]}", &real, &wrong), Told::Both);
    // A file that nobody drew tells nothing: what is almost the truth.
    assert_eq!(how("{max: 8}", &real, &wrong[2..]), Told::Same);
    assert_eq!(how("{max: 0}", &[], &wrong), Told::Same);
}

#[test]
fn what_the_engine_gives_up_on_tells_nothing() {
    // After a zero the engine gives up; it reads one byte that is not.
    let with = parser(&endless()).unwrap();
    let on = |refused: Any, real: &[&[u8]], wrong: &[&[u8]]| {
        told(&with, refused, real.iter().copied(), wrong.iter().copied())
    };
    let nothing = Any::default();
    assert_eq!(on(nothing, &[b"\x01"], &[b"no"]), Told::Same);
    assert_eq!(on(nothing, &[b"\0", b"\x01"], &[b"no"]), Told::Unknown);
    assert_eq!(on(nothing, &[b"\x01"], &[b"\0"]), Told::Unknown);
    // Another file tells it all the same.
    assert_eq!(on(nothing, &[b"\0", b"no"], &[b"no"]), Told::Tighter);
    assert_eq!(on(nothing, &[b"\x01"], &[b"\0", b"\x02"]), Told::Looser);
    // What is known of the files that were read before counts.
    let so = Any {
        so: true,
        unknown: true,
    };
    let unknown = Any {
        so: false,
        unknown: true,
    };
    assert_eq!(on(so, &[b"\x01"], &[b"no"]), Told::Tighter);
    assert_eq!(on(unknown, &[b"\x01"], &[b"no"]), Told::Unknown);
}

#[test]
fn the_files_that_are_drawn_are_others_that_the_truth_accepts() {
    let format = DEVELOPMENT[0].format().unwrap();
    let drawn = drawn(&format);
    assert!(drawn.len() > DRAWN / 2 && drawn.len() <= DRAWN);
    assert!(
        drawn
            .iter()
            .all(|file| refused(format.reader(), file).is_none())
    );
    // They come after those that are written.
    assert_eq!(drawn[0], format.file(SEEN + HELD).unwrap());
    let written = format.files(SEEN + HELD, NonZero::new(2).unwrap());
    let written: Vec<Vec<u8>> = written
        .into_iter()
        .map(|file| file.unwrap().bytes)
        .collect();
    assert!(drawn.iter().filter(|file| written.contains(file)).count() < drawn.len() / 2);
}

/// The interval that always holds is that of a law that is known where every
/// share is 0 or 1 and all are the same: with n of them, the mean that
/// gives them all once in forty times.
#[test]
fn a_share_has_the_interval_of_so_many_formats() {
    assert_eq!(Share::of(&[]), None);
    for formats in [1usize, 5, 35] {
        let all = Share::of(&vec![1.0; formats]).unwrap();
        let least = (1f64 / 40.0).powf(1.0 / formats as f64);
        assert_eq!(
            (all.formats.get(), all.mean, all.most_sure),
            (formats, 1.0, 1.0)
        );
        assert!((all.least_sure - least).abs() < 1e-9, "{all:?}");
        // Drawn again, they are the same: one point.
        assert_eq!((all.least, all.most), (1.0, 1.0));
        // The other way round, the same.
        let none = Share::of(&vec![0.0; formats]).unwrap();
        assert!((none.most_sure - (1.0 - least)).abs() < 1e-9 && none.least_sure == 0.0);
    }
    // Each end is where the divergence is ln 40 over n.
    let some = Share::of(&[0.5, 0.25, 1.0, 0.25]).unwrap();
    assert_eq!(some.mean, 0.5);
    for end in [some.least_sure, some.most_sure] {
        let far = 0.5 * (0.5 / end).ln() + 0.5 * (0.5 / (1.0 - end)).ln();
        assert!((far - 40f64.ln() / 4.0).abs() < 1e-6, "{some:?}");
    }
    assert!((some.least_sure + some.most_sure - 1.0).abs() < 1e-9);
}

/// Of shares that are 0 or 1, the sum of those that are drawn again follows
/// a binomial law, whose ends are known.
#[test]
fn the_formats_are_drawn_again_for_the_interval() {
    let shares: Vec<f64> = (0..40).map(|at| f64::from(at % 2)).collect();
    let half = Share::of(&shares).unwrap();
    // Of 40 at a half, 25 thousandths are below 14 and as many above 26.
    assert_eq!((half.mean, half.least, half.most), (0.5, 0.35, 0.65));
    assert!(half.least_sure < half.least && half.most < half.most_sure);
    // The same each time.
    assert_eq!(Share::of(&shares), Some(half));
    // Of two that differ, both are drawn, or one twice.
    let two = Share::of(&[0.0, 1.0]).unwrap();
    assert_eq!((two.least, two.most), (0.0, 1.0));
}

/// A share is said to be of most when its interval is above a half, and
/// there are formats enough for anything to be.
#[test]
fn few_formats_say_nothing() {
    let is = |shares: &[f64]| Share::of(shares).unwrap().is_most();
    assert!(!is(&[1.0; FORMATS - 1]) && is(&[1.0; FORMATS]));
    let sure = |formats: usize| Share::of(&vec![1.0; formats]).unwrap().least_sure;
    assert!(sure(FORMATS - 1) < 0.5 && sure(FORMATS) > 0.5);
    assert!(!is(&[0.5; 40]) && is(&[0.51; 40]));
    let mixed: Vec<f64> = (0..40).map(|at| f64::from(at % 2)).collect();
    assert!(!is(&mixed));
}
