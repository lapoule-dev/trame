//! The formats of the battery and their files: each file is made by the
//! writer and is possible under the truth, the same seed gives the same
//! bytes, and each bound is an error.

use std::num::NonZero;

use trame_bench::battery::families::{self, Family, sized};
use trame_bench::battery::format::{Fault, Format, MAX_FILE, TRIES, refused};
use trame_bench::battery::piece::{Bound, MAX_DEPTH, Names, Piece, joined};
use trame_bench::battery::rng::Rng;
use trame_bench::battery::say::{constant, named, to_end};
use trame_bench::battery::table::{DEVELOPMENT, Entry};
use trame_core::model::{Switch, Type, What};
use trame_core::plan::Rule;
use trame_core::write::Put;
use trame_testing::tag;

fn threads(count: usize) -> NonZero<usize> {
    NonZero::new(count).unwrap()
}

/// The first files of every format of a family are possible: made by the
/// writer, read by the truth to the last byte, written again the same, and
/// not refused by the truth for what it states of them.
fn twenty_are_possible(family: Family) {
    let mut formats = 0;
    for entry in DEVELOPMENT.iter().filter(|entry| entry.family == family) {
        let format = entry.format();
        let format = format.unwrap_or_else(|why| panic!("{}: {why}", entry.name()));
        let files = format.files(20, threads(2));
        assert_eq!(files.len(), 20);
        for (index, file) in files.iter().enumerate() {
            let file = file.as_ref();
            let file = file.unwrap_or_else(|why| panic!("{} {index}: {why}", format.name));
            assert!(file.bytes.len() <= MAX_FILE);
            assert!(!file.leaves.is_empty(), "{} {index}", format.name);
            // The truth does not refuse it: it reads it, and what it
            // states of it holds.
            let why = refused(format.reader(), &file.bytes);
            assert_eq!(why, None, "{} {index}", format.name);
        }
        formats += 1;
    }
    assert!(formats >= 2, "{}: {formats} formats", family.name());
}

macro_rules! possible {
    ($($name:ident: $family:ident,)*) => {$(
        #[tag(slow)]
        #[test]
        fn $name() {
            twenty_are_possible(Family::$family);
        }
    )*};
}

possible! {
    twenty_files_of_each_plain_format_are_possible: Plain,
    twenty_files_of_each_format_of_bits_are_possible: Bits,
    twenty_files_of_each_format_of_strings_are_possible: Strings,
    twenty_files_of_each_sized_format_are_possible: Sized,
    twenty_files_of_each_counted_format_are_possible: Counted,
    twenty_files_of_each_format_of_rows_are_possible: Rows,
    twenty_files_of_each_ended_format_are_possible: Ended,
    twenty_files_of_each_tagged_format_are_possible: Tagged,
    twenty_files_of_each_switched_format_are_possible: Switched,
    twenty_files_of_each_optional_format_are_possible: Optional,
    twenty_files_of_each_pointed_format_are_possible: Pointed,
    twenty_files_of_each_checked_format_are_possible: Checked,
    twenty_files_of_each_ranged_format_are_possible: Ranged,
    twenty_files_of_each_processed_format_are_possible: Processed,
    twenty_files_of_each_layered_format_are_possible: Layered,
    twenty_files_of_each_format_of_text_are_possible: Text,
    twenty_files_of_each_shared_format_are_possible: Shared,
    twenty_files_of_each_ordered_format_are_possible: Ordered,
    twenty_files_of_each_mixed_format_are_possible: Mixed,
}

/// The switches of a type and of the types inside it.
fn switches<'a>(ty: &'a Type, into: &mut Vec<&'a Switch<What>>) {
    for attr in &ty.seq {
        if let What::Switch(switch) = &attr.what {
            into.push(switch);
        }
    }
    for inner in &ty.types {
        switches(inner, into);
    }
}

#[test]
fn no_case_of_a_switch_of_a_truth_is_written_twice() {
    let mut seen = 0;
    for entry in DEVELOPMENT {
        let format = entry.format().unwrap();
        let mut all = Vec::new();
        for root in &format.truth.roots {
            switches(root, &mut all);
        }
        for switch in &all {
            let keys: Vec<_> = switch.cases.iter().map(|(key, _)| key).collect();
            for (at, key) in keys.iter().enumerate() {
                assert!(!keys[..at].contains(key), "{}: {key:?}", format.name);
            }
            assert!(keys.len() > 1, "{}", format.name);
        }
        let switched = entry.family == Family::Switched && entry.level < 3;
        assert!(!switched || !all.is_empty(), "{}", format.name);
        seen += all.len();
    }
    assert!(seen >= 4, "{seen} switches");
    // At level 1 every body has a case, the rare one too, and there are
    // as many cases as bodies: four to six.
    let plain = |entry: &&Entry| entry.family == Family::Switched && entry.level == 1;
    let format = DEVELOPMENT.iter().find(plain).unwrap().format().unwrap();
    let mut all = Vec::new();
    switches(&format.truth.roots[0], &mut all);
    assert_eq!(all.len(), 1);
    let bodies: Vec<&What> = all[0].cases.iter().map(|(_, body)| body).collect();
    assert!((4..=6).contains(&bodies.len()), "{}", bodies.len());
    for (at, body) in bodies.iter().enumerate() {
        assert!(!bodies[..at].contains(body), "{body:?}");
    }
}

/// What the truth of a format reads, without the names that it gives to
/// its types and to its fields: the rules of its plan, each by its slots,
/// its body and what it gives.
fn unnamed(format: &Format) -> Vec<String> {
    let plan = &format.reader().lowered().plan;
    let rule = |rule: &Rule| {
        format!(
            "{} {} {:?} {:?}",
            rule.params, rule.slots, rule.body, rule.gives
        )
    };
    plan.rules.iter().map(rule).collect()
}

#[tag(slow)]
#[test]
fn no_two_truths_of_the_battery_are_the_same() {
    let formats: Vec<Format> = (DEVELOPMENT.iter())
        .map(|entry| entry.format().unwrap())
        .collect();
    assert_eq!(formats.len(), 50);
    for (at, format) in formats.iter().enumerate() {
        for other in &formats[..at] {
            let about = format!("{} and {}", other.name, format.name);
            // Not as they are written, and not with other names for the
            // same things either.
            assert_ne!(other.truth, format.truth, "{about}");
            assert_ne!(unnamed(other), unnamed(format), "{about}");
        }
    }
    // The same format drawn again is the same, and so is the same
    // structure under other names: the comparison sees through names.
    let again = DEVELOPMENT[0].format().unwrap();
    assert_eq!(unnamed(&again), unnamed(&formats[0]));
    let one = |names: [&str; 3]| {
        let rest = to_end(named(names[2], What::Bytes));
        let seq = vec![constant(names[1], b"ab"), rest];
        let piece = Piece::of(seq, |_| Ok(Vec::new()));
        Format::of(names[0].into(), (Family::Plain, 1, 9), piece).unwrap()
    };
    let (first, second) = (one(["one", "magic", "rest"]), one(["two", "start", "all"]));
    assert_ne!(first.truth, second.truth);
    assert_eq!(unnamed(&first), unnamed(&second));
}

#[test]
fn every_family_of_the_table_has_its_formats_and_no_name_comes_twice() {
    let mut names: Vec<String> = DEVELOPMENT.iter().map(|entry| entry.name()).collect();
    let count = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), count);
    for entry in DEVELOPMENT {
        assert!((1..=3).contains(&entry.level), "{}", entry.name());
        assert_eq!(Family::named(entry.family.name()), Some(entry.family));
    }
}

#[tag(slow)]
#[test]
fn the_same_seed_gives_the_same_bytes_twice_and_on_any_number_of_threads() {
    for entry in DEVELOPMENT.iter().step_by(4) {
        let bytes = |count: usize| {
            let format = entry.format().unwrap();
            let files = format.files(24, threads(count));
            let bytes = files.into_iter().map(|file| file.unwrap().bytes);
            (format.truth.clone(), bytes.collect::<Vec<Vec<u8>>>())
        };
        let (truth, one) = bytes(1);
        assert_eq!(bytes(1), (truth.clone(), one.clone()), "{}", entry.name());
        assert_eq!(bytes(3), (truth, one.clone()), "{}", entry.name());
        // A file is what it is whatever the others are.
        let format = entry.format().unwrap();
        assert_eq!(format.file(7).unwrap(), one[7], "{}", entry.name());
        // And files differ.
        assert_ne!(one[0], one[1], "{}", entry.name());
    }
}

#[test]
fn another_seed_gives_another_format() {
    let one = families::format(Family::Counted, 1, 5).unwrap();
    let other = families::format(Family::Counted, 1, 6).unwrap();
    assert_ne!(one.truth, other.truth);
    assert_ne!(one.name, other.name);
    assert_eq!(one.name, "counted_1_5");
}

/// A format that is one field of bytes to the end, which this draws.
fn bytes_to_the_end(
    draw: impl Fn(&mut Rng) -> Vec<u8> + Send + Sync + 'static,
) -> Result<Format, Bound> {
    let mut piece = Piece::of(vec![to_end(named("all", What::Bytes))], move |held| {
        Ok(vec![("all".into(), Put::Bytes(draw(held.rng)))])
    });
    piece.to_end = true;
    Format::of("made_up".into(), (Family::Plain, 1, 9), piece)
}

#[test]
fn a_file_longer_than_the_bound_is_an_error() {
    let format = bytes_to_the_end(|_| vec![7; MAX_FILE + 1]).unwrap();
    assert_eq!(format.file(0), Err(Fault::TooLong(MAX_FILE + 1)));
    // The bound itself is a file.
    let format = bytes_to_the_end(|_| vec![7; MAX_FILE]).unwrap();
    assert_eq!(format.file(0).map(|file| file.len()), Ok(MAX_FILE));
}

#[test]
fn a_file_that_is_too_long_is_drawn_again_smaller() {
    // Only a file of the smallest scale fits: it is found before the tries
    // are spent.
    let mut piece = Piece::of(vec![to_end(named("all", What::Bytes))], |draw| {
        let len = if draw.scale == 0 { 10 } else { MAX_FILE + 1 };
        Ok(vec![("all".into(), Put::Bytes(draw.rng.bytes(len)))])
    });
    piece.to_end = true;
    let format = Format::of("made_up".into(), (Family::Plain, 1, 9), piece).unwrap();
    for index in 0..20 {
        assert_eq!(format.file(index).map(|file| file.len()), Ok(10));
    }
}

#[test]
fn files_that_are_all_the_same_are_an_error_after_so_many_draws() {
    let format = bytes_to_the_end(|_| b"always".to_vec()).unwrap();
    let files = format.files(3, threads(1));
    assert_eq!(
        files[0].as_ref().map(|file| &file.bytes[..]),
        Ok(&b"always"[..])
    );
    assert_eq!(files[1], Err(Fault::Same));
    assert_eq!(files[2], Err(Fault::Same));
    assert!(Fault::Same.to_string().contains(&TRIES.to_string()));
    // One that is the same as another only once is drawn again.
    let format = bytes_to_the_end(|rng| vec![rng.below(2) as u8]).unwrap();
    let files = format.files(2, threads(1));
    assert!(files[0].is_ok() && files[1].is_ok());
    assert_ne!(files[0], files[1]);
}

#[test]
fn values_that_cannot_be_drawn_or_made_are_faults_that_say_why() {
    let piece = Piece::of(vec![constant("magic", b"ab")], |_| Err("nothing".into()));
    let format = Format::of("made_up".into(), (Family::Plain, 1, 9), piece).unwrap();
    assert_eq!(format.file(0), Err(Fault::NotDrawn("nothing".into())));
    // A value under a name that the description does not have.
    let piece = Piece::of(vec![constant("magic", b"ab")], |_| {
        Ok(vec![("other".into(), Put::Int(1))])
    });
    let format = Format::of("made_up".into(), (Family::Plain, 1, 9), piece).unwrap();
    assert!(matches!(format.file(0), Err(Fault::NotMade(_))));
    // What the truth does not read is not possible.
    assert!(matches!(format.leaves(b"abc"), Err(Fault::NotPossible(_))));
    assert!(format.leaves(b"ab").is_ok());
}

#[test]
fn types_deeper_than_the_bound_are_an_error() {
    let nested = |deep: usize| {
        let (mut rng, mut names) = (Rng::new(1), Names::default());
        sized::nested(&mut rng, &mut names, deep)
    };
    assert!(nested(MAX_DEPTH).is_ok());
    assert_eq!(
        nested(MAX_DEPTH + 1).err(),
        Some(Bound::TooDeep(MAX_DEPTH + 1))
    );
    // The deepest that is allowed is a format whose files are possible.
    let format = Format::of(
        "deep".into(),
        (Family::Sized, 2, 1),
        nested(MAX_DEPTH).unwrap(),
    );
    let files = format.unwrap().files(5, threads(1));
    assert!(files.iter().all(Result::is_ok), "{files:?}");
}

#[test]
fn a_level_that_is_not_one_is_an_error() {
    for level in [0, 4, 255] {
        let format = families::format(Family::Sized, level, 1);
        assert_eq!(format.err(), Some(Bound::NoSuchLevel(level)));
    }
}

#[test]
fn nothing_follows_what_reads_to_the_end() {
    let mut names = Names::default();
    let rest = sized::filler(&mut names, 10);
    let fixed = Piece::of(vec![constant("magic", b"ab")], |_| Ok(Vec::new()));
    assert!(joined(vec![fixed.clone(), rest.clone()]).is_ok());
    assert_eq!(joined(vec![rest, fixed]).err(), Some(Bound::AfterTheEnd));
}

#[test]
fn a_description_that_is_refused_gives_no_format() {
    // Two fields of one name.
    let piece = Piece::of(
        vec![constant("magic", b"ab"), constant("magic", b"cd")],
        |_| Ok(Vec::new()),
    );
    let format = Format::of("made_up".into(), (Family::Plain, 1, 9), piece);
    assert!(matches!(format.err(), Some(Bound::Refused(_))));
}

#[test]
fn what_is_rare_is_in_no_file_of_the_first_twenty_and_in_some_of_each_set() {
    for seed in 0..40 {
        let format = families::format(Family::Tagged, 1, seed).unwrap();
        let rare: Vec<usize> = (0..300).filter(|index| format.is_rare(*index)).collect();
        assert!(rare.iter().all(|index| *index >= 20), "{rare:?}");
        assert!(
            rare.iter().any(|index| (20..200).contains(index)),
            "{rare:?}"
        );
        assert!(
            rare.iter().any(|index| (200..300).contains(index)),
            "{rare:?}"
        );
        assert!(rare.len() <= 12, "{rare:?}");
    }
}
