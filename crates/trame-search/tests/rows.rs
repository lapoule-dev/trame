//! Records of a fixed size to the end: files where they are, and files
//! where they are not.

mod common;
#[path = "common/steps.rs"]
mod steps;

use common::{Random, proposed};
use steps::{no_structure, read, the_moves, words};
use trame_search::moves::Kind;
use trame_search::{outline, start};

/// A header of bytes of any value, then records of eight bytes: a number
/// of any value, two bytes that are always the same, one of a few values.
fn recorded(
    seed: u64,
    files: usize,
    header: usize,
    count: impl Fn(&mut Random) -> usize,
) -> Vec<Vec<u8>> {
    let mut random = Random::new(seed);
    let file = |random: &mut Random| {
        let mut file = random.bytes(header);
        for _ in 0..count(random) {
            file.extend(random.bytes(4));
            file.extend([0xc3, 0x00]);
            file.extend(random.among(&[1, 2, 3], 1));
            file.extend(random.bytes(1));
        }
        file
    };
    (0..files).map(|_| file(&mut random)).collect()
}

/// The words of the one move of this kind that is proposed: nothing when
/// none is.
#[track_caller]
fn best(files: &[Vec<u8>]) -> String {
    let mut all = words(&start(), files, Kind::Rows);
    assert!(all.len() <= 1, "{all:?}");
    all.pop().unwrap_or_default()
}

#[test]
fn records_of_a_fixed_size_are_read_to_the_end_and_cut_by_their_columns() {
    let seen = recorded(71, 12, 0, |random| 2 + random.below(9));
    let words = "null/f0: records of 8 bytes to the end: 4 bytes, constant c3 00, 1 bytes, 1 bytes";
    assert_eq!(best(&seen), words);
    let rows = the_moves(&seen, &[words]);
    assert_eq!((rows.kind, rows.claims()), (Kind::Rows, Some(Kind::Rows)));
    let said = "f0: structure, repeated to the end\n  f0: bytes [4]\n  f1: constant c3 00\n  f2: bytes [1]\n  f3: bytes [1]\n";
    assert_eq!(outline(&rows.library), said);
    // It claims what is said of every record: a file whose size is no whole
    // number of records is refused, and one where a constant is not.
    let good = recorded(72, 1, 0, |_| 5).remove(0);
    let (short, mut other) = (good[..39].to_vec(), good.clone());
    other[8 + 4] ^= 1;
    let held = [good, short, other, Vec::new()];
    assert_eq!(read(&rows.library, &seen, &held), 2);
    let claim = rows.claim.as_ref().unwrap();
    assert_eq!((claim.files, claim.field.as_str()), (12, "null/f0"));
}

#[test]
fn a_header_does_not_shift_the_records() {
    // Of every length up to twice that of a record, and more: the records
    // are counted from the end, and start after the header.
    for header in [1, 3, 7, 8, 11, 16, 21, 40] {
        let seen = recorded(80 + header as u64, 30, header, |random| 3 + random.below(9));
        let words = format!(
            "null/f0: after {header} bytes, records of 8 bytes to the end: 4 bytes, constant c3 00, 1 bytes, 1 bytes"
        );
        assert_eq!(best(&seen), words);
    }
    // So it is when every file has as many: every size divides then.
    let seen = recorded(81, 30, 5, |_| 6);
    assert!(best(&seen).starts_with("null/f0: after 5 bytes, records of 8 bytes to the end: "));
}

#[test]
fn so_many_times_the_size_says_the_same_again_and_is_left_out() {
    // Files of one length: every size divides, and 16, 24 and 32 see the
    // same constants as 8.
    let seen = recorded(83, 20, 0, |_| 24);
    let one = words(&start(), &seen, Kind::Rows);
    assert_eq!(one.len(), 1);
    assert!(
        one[0].starts_with("null/f0: records of 8 bytes "),
        "{one:?}"
    );
    // Records that come two by two, of one kind and of another: the pair.
    let mut random = Random::new(84);
    let pair = |random: &mut Random| {
        [
            vec![0xa1, 0x55],
            random.bytes(2),
            vec![0xb2, 0x66],
            random.bytes(2),
        ]
        .concat()
    };
    let file = |random: &mut Random| -> Vec<u8> {
        (0..3 + random.below(6))
            .flat_map(|_| pair(random))
            .collect()
    };
    let seen: Vec<Vec<u8>> = (0..12).map(|_| file(&mut random)).collect();
    let pair =
        "null/f0: records of 8 bytes to the end: constant a1 55, 2 bytes, constant b2 66, 2 bytes";
    assert_eq!(best(&seen), pair);
}

#[test]
fn columns_that_are_not_alike_are_enough_without_a_constant() {
    // A byte of any value, and one of four: nothing is always the same.
    let mut random = Random::new(73);
    let file = |random: &mut Random| {
        let count = 5 + random.below(20);
        let row = |random: &mut Random| [random.bytes(2), random.among(b"\x00\x01\x02\x03", 1)];
        (0..count)
            .flat_map(|_| row(random).concat())
            .collect::<Vec<u8>>()
    };
    let seen: Vec<Vec<u8>> = (0..12).map(|_| file(&mut random)).collect();
    let rows = the_moves(
        &seen,
        &["null/f0: records of 3 bytes to the end: 2 bytes, 1 bytes"],
    );
    // What it claims says nothing of the bytes, and determines nothing.
    assert!(rows.adds.compression > 0.0 && rows.adds.structure < 0.0);
    assert_eq!(rows.claims(), Some(Kind::Rows));
    assert_eq!(rows.claim.unwrap().determined_bits_a_file, 0.0);
}

#[test]
fn records_are_found_in_the_bodies_of_a_chain_too() {
    // A leaf whose size is worked out: the records are in a type of their
    // own, whose stream ends with the body.
    let mut random = Random::new(74);
    let file = |random: &mut Random| {
        let body = |random: &mut Random| {
            recorded(random.next(), 1, 2, |random| 2 + random.below(5)).remove(0)
        };
        let records = (0..3).map(|at| common::record(0xa0 + at, &body(random)));
        records.collect::<Vec<Vec<u8>>>().concat()
    };
    let seen: Vec<Vec<u8>> = (0..20).map(|_| file(&mut random)).collect();
    the_moves(
        &seen,
        &[
            "null/f0: records of a tag of one byte, a length u2be and length - 2 bytes, to the end",
            "null::t0/f2: after 2 bytes, records of 8 bytes to the end: 4 bytes, constant c3 00, 1 bytes, 1 bytes",
        ],
    );
}

#[test]
fn bytes_with_no_structure_are_no_records() {
    for (seed, len) in [(75, 0usize), (76, 1), (77, 2)] {
        // Files of one length, of lengths that 12 divides, and of any.
        let len = |random: &mut Random| match len {
            0 => 96,
            1 => 24 + 12 * random.below(9),
            _ => 60 + random.below(90),
        };
        for files in [2, 5, 40] {
            for (what, seen) in no_structure(seed, files, len) {
                assert_eq!(
                    words(&start(), &seen, Kind::Rows),
                    [""; 0],
                    "{files}, {what}"
                );
            }
        }
    }
}

#[test]
fn a_record_that_no_file_has_twice_is_no_repetition() {
    // Files of one record each, or of none.
    let seen = recorded(78, 40, 0, |random| random.below(2));
    assert_eq!(words(&start(), &seen, Kind::Rows), [""; 0]);
    // Of one file, the records that it has are enough.
    let one = recorded(79, 1, 0, |_| 60);
    let found = words(&start(), &one, Kind::Rows);
    assert!(
        found[0].starts_with("null/f0: records of 8 bytes to the end: "),
        "{found:?}"
    );
}

#[test]
fn what_the_bounds_of_the_records_leave_out_is_counted() {
    let reached = |files: &[Vec<u8>], count: &str| proposed(&start(), files).reached.of(count);
    let of = |seed: u64, files: usize, len: usize| -> Vec<Vec<u8>> {
        let mut random = Random::new(seed);
        (0..files).map(|_| random.bytes(len)).collect()
    };
    // Two records of 128 bytes are looked for, and two of 129 are not.
    assert_eq!(reached(&of(1, 3, 257), "row"), 0);
    assert_eq!(reached(&of(1, 3, 258), "row"), 1);
    // The lengths say it: 130 divides what they differ by, or 129 does not.
    let lens = |lens: &[usize]| -> Vec<Vec<u8>> {
        lens.iter().map(|len| Random::new(9).bytes(*len)).collect()
    };
    assert_eq!(reached(&lens(&[260, 390]), "row"), 1);
    assert_eq!(reached(&lens(&[260, 385]), "row"), 0);
    // Records that start further in than 64 bytes.
    assert_eq!(reached(&of(2, 3, 67), "ahead"), 0);
    assert_eq!(reached(&of(2, 3, 70), "ahead"), 1);
    // More bytes than are looked at.
    assert_eq!(reached(&of(3, 2, 1 << 15), "looked"), 0);
    assert_eq!(reached(&of(3, 2, (1 << 15) + 8), "looked"), 1);
    // Where the lengths leave few sizes, a template is made of each. Where
    // every size divides, more than eight could cost less.
    let one = recorded(86, 12, 0, |random| 2 + random.below(9));
    assert_eq!(reached(&one, "tried"), 0);
    // Seven of the sizes that divide 120 are not so many times 4, which is
    // the size, and eight are: these are passed over.
    let mut random = Random::new(88);
    let file = |count: usize, random: &mut Random| -> Vec<u8> {
        let row = |random: &mut Random| [vec![0xc3], random.bytes(3)].concat();
        (0..count).flat_map(|_| row(random)).collect()
    };
    let few = [60, 90, 120].map(|count| file(count, &mut random));
    assert_eq!(
        best(&few),
        "null/f0: records of 4 bytes to the end: constant c3, 3 bytes"
    );
    assert_eq!(reached(&few, "tried"), 0);
    let mut random = Random::new(87);
    // Twelve bytes, of which one in four is always the same, and one in
    // six: the sizes 12, 4 and 6 each have a constant.
    let row = |random: &mut Random| {
        let mut row = random.bytes(12);
        for (at, byte) in row.iter_mut().enumerate() {
            match (at % 4, at % 6) {
                (0, _) => *byte = 0xc3,
                (_, 3) => *byte = 0x55,
                _ => {}
            }
        }
        row
    };
    let many: Vec<u8> = (0..200).flat_map(|_| row(&mut random)).collect();
    let many = [many];
    let best = best(&many);
    assert!(
        best.starts_with("null/f0: records of 12 bytes to the end: constant c3, "),
        "{best}"
    );
    assert_eq!(reached(&many, "tried"), 1);
}

#[test]
fn a_leaf_of_a_fixed_size_has_no_records_to_the_end() {
    // Four records of two bytes, then bytes of any value: apart, the eight
    // bytes are a leaf of a fixed size, in a stream that goes on.
    let mut random = Random::new(85);
    let file = |random: &mut Random| {
        let row = |random: &mut Random| [random.bytes(1), vec![0xc3]].concat();
        let rows: Vec<u8> = (0..4).flat_map(|_| row(random)).collect();
        let rest = 9 + random.below(40);
        [rows, random.bytes(rest)].concat()
    };
    let seen: Vec<Vec<u8>> = (0..40).map(|_| file(&mut random)).collect();
    let cut = the_moves(&seen, &["null/f0: its first 8 bytes apart"]);
    assert_eq!(words(&cut.library, &seen, Kind::Rows), [""; 0]);
    // As files of their own, they are records.
    let alone: Vec<Vec<u8>> = seen.iter().map(|file| file[..8].to_vec()).collect();
    assert_eq!(
        best(&alone),
        "null/f0: records of 2 bytes to the end: 1 bytes, constant c3"
    );
}
