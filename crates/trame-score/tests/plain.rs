//! A number never costs more than the bits that it is read from: what a
//! description that says what the numbers of a file are costs, beside the
//! null, on the files seen and on those kept out.

use trame_score::code::length_bits;
use trame_score::{Files, Score, null, score};
use trame_testing::lowering::library;

/// Numbers drawn over 64 bits, the same for a seed.
fn drawn(seed: u64, count: usize) -> Vec<u64> {
    let mut state = seed;
    let mut next = || {
        state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    };
    (0..count).map(|_| next()).collect()
}

/// A description of files that are numbers of one type to their end, and
/// the null, on 20 files seen and 20 kept out.
fn both(ty: &str, files: &[Vec<u8>]) -> (Score, Score) {
    let source = format!("meta: {{id: t}}\nseq:\n  - {{id: list, type: {ty}, repeat: eos}}\n");
    let files: Vec<&[u8]> = files.iter().map(|file| &file[..]).collect();
    let files = Files {
        seen: &files[..20],
        held: &files[20..],
    };
    let said = score(&library(&source), &files).expect("a score");
    (said, score(&null(), &files).expect("a score"))
}

#[test]
fn numbers_drawn_over_their_whole_type_cost_their_width_seen_and_kept_out() {
    // 40 files of 100 numbers of each width.
    for (ty, width) in [
        ("u1", 1),
        ("u2be", 2),
        ("u4le", 4),
        ("u8le", 8),
        ("f8le", 8),
    ] {
        let file = |seed: u64| {
            let numbers = drawn(seed, 100);
            let bytes = numbers
                .iter()
                .flat_map(|number| number.to_le_bytes()[..width].to_vec());
            bytes.collect::<Vec<u8>>()
        };
        let files: Vec<Vec<u8>> = (0..40).map(file).collect();
        let (said, nothing) = both(ty, &files);
        let plain = (8 * width * 100 * 20) as f64;
        let lengths = 20.0 * length_bits(100 * width as u64);
        assert_eq!(
            (said.length_bits, said.held.possible),
            (lengths, 20),
            "{ty}"
        );
        // The numbers seen: their width each, and two bits in all at most.
        let seen = said.data_bits - lengths;
        assert!(seen <= plain + 3f64.log2() + 1e-6, "{ty}: {seen}");
        // Those kept out, which the coder never saw: their width each.
        let held = said.held.bits - lengths;
        assert!(held <= plain + 1e-3, "{ty}: {held}");
        // The null has nothing to learn there either: saying what the
        // numbers are costs two bits more at most, and gains nothing.
        assert!(said.data_bits <= nothing.data_bits + 2.0, "{ty}");
        assert!(said.held.bits <= nothing.held.bits + 2.0, "{ty}");
        assert!(nothing.data_bits <= lengths + plain + 1.0, "{ty}");
    }
}

#[test]
fn floats_that_never_come_back_cost_less_than_under_the_null() {
    // Whole 64ths, all different: no value comes back, and most of the
    // bits of each are those of the others.
    let file = |at: u32| {
        let numbers = (0..100).map(|place| f64::from(at * 100 + place) / 64.0);
        numbers.flat_map(f64::to_le_bytes).collect::<Vec<u8>>()
    };
    let files: Vec<Vec<u8>> = (0..40).map(file).collect();
    let (said, nothing) = both("f8le", &files);
    let numbers = 2000.0;
    // Far fewer bits than the 64 of each, seen and kept out, and fewer
    // than under the null, which has one coder for all the bytes.
    assert!(said.data_bits < 30.0 * numbers, "{}", said.data_bits);
    assert!(said.held.bits < 30.0 * numbers, "{}", said.held.bits);
    assert!(said.data_bits < nothing.data_bits, "{}", nothing.data_bits);
    assert!(said.held.bits < nothing.held.bits, "{}", nothing.held.bits);
}
