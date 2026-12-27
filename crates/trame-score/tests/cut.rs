//! What cutting a value in two fields costs: the same bytes read as one
//! number, as two numbers and as two fields of bits.

use trame_score::code::Whole;
use trame_score::{Files, Score, score};
use trame_testing::lowering::library;

/// The score of a sequence of fields on files of two bytes.
fn scored(seq: &str, files: &[&[u8]]) -> Score {
    let made = library(&format!("meta: {{id: t}}\nseq:\n{seq}"));
    let files = Files {
        seen: files,
        held: &[],
    };
    score(&made, &files).expect("a score")
}

const ONE: &str = "  - {id: a, type: u2be}";
const TWO: &str = "  - {id: a, type: u1}\n  - {id: b, type: u1}";
const TWO_OF_BITS: &str = "  - {id: a, type: b8}\n  - {id: b, type: b8}";
const UNEVEN_BITS: &str = "  - {id: a, type: b4}\n  - {id: b, type: b12}";

/// The bits of the values, without those of the lengths of the files.
fn values(score: &Score) -> f64 {
    score.data_bits - score.length_bits
}

#[test]
fn bytes_that_never_change_are_not_cheaper_cut_in_two_fields() {
    // The coders: a value of 16 bits, and its two halves.
    for count in [1, 2, 3, 20, 2000] {
        let (mut one, mut high, mut low) = (Whole::new(16), Whole::new(8), Whole::new(8));
        let (mut whole, mut halves) = (0.0, 0.0);
        for _ in 0..count {
            whole += one.take(0xabcd);
            halves += high.take(0xab) + low.take(0xcd);
        }
        assert!(whole <= halves, "{count}: {whole} and {halves}");
        // Each field pays for learning that its value comes back: two
        // fields pay it twice.
        assert!(count < 20 || halves > whole + f64::from(count).log2() / 2.0);
    }
    // The score: the same bytes in 2000 files.
    let file: &[u8] = b"\xab\xcd";
    let files = vec![file; 2000];
    let one = values(&scored(ONE, &files));
    let two = values(&scored(TWO, &files));
    assert!(one < two, "{one} and {two}");
    // Two fields of bits are two numbers of as many bits.
    assert_eq!(values(&scored(TWO_OF_BITS, &files)), two);
    assert!(one < values(&scored(UNEVEN_BITS, &files)));
    // One number of two bytes: its 16 bits once, then nearly nothing, and
    // what the mean of three codes costs at most.
    assert!(one < 16.0 + 2000f64.log2() + 3f64.log2(), "{one}");
    // Bytes of which nothing is said cost far more, and a constant nothing.
    let bytes = values(&scored("  - {id: a, size: 2}", &files));
    assert!(bytes > 100.0 * two, "{bytes}");
    let constant = scored("  - {id: a, contents: [0xab, 0xcd]}", &files);
    assert_eq!(values(&constant), 0.0);
}

/// The code of numbers gives a value that was never seen its width at
/// most: a field whose values are nearly all new, as a checksum, costs its
/// bits, and no fewer when it is cut in two narrower fields. Before the
/// coder had a code that learns nothing, a new value cost its width and
/// `log2(n + 1)`, and cutting the field gained thousands of bits although
/// it says nothing of the values.
#[test]
fn values_that_are_all_new_cost_their_width_cut_in_two_or_not() {
    // 2000 values of 16 bits that are all different, of which each half
    // takes every value of a byte many times.
    let values_of: Vec<[u8; 2]> = (0..2000u32)
        .map(|at| ((at * 40503) as u16).to_be_bytes())
        .collect();
    let files: Vec<&[u8]> = values_of.iter().map(|value| &value[..]).collect();
    let plain = 16.0 * 2000.0;
    // One number: its width each time, and two bits at most in all.
    let one = values(&scored(ONE, &files));
    assert!(
        one > plain - 200.0 && one <= plain + 3f64.log2() + 1e-6,
        "{one}"
    );
    // Two numbers of a byte, or two fields of bits: the same, to what the
    // coders of the halves learn of them, which is little.
    for cut in [TWO, TWO_OF_BITS, UNEVEN_BITS] {
        let two = values(&scored(cut, &files));
        assert!(
            two > plain - 200.0 && two <= plain + 2.0 * 3f64.log2() + 1e-6,
            "{two}"
        );
    }
    // Bytes of which nothing is said cost no less.
    let bytes = values(&scored("  - {id: a, size: 2}", &files));
    assert!(bytes > plain - 200.0 && bytes <= plain + 1.0, "{bytes}");
}

#[test]
fn a_value_whose_half_never_changes_is_cheaper_cut_in_two_fields() {
    // Here cutting says something: the first byte is always the same.
    let values_of: Vec<[u8; 2]> = (0..2000u32).map(|at| [0xab, (at * 55) as u8]).collect();
    let files: Vec<&[u8]> = values_of.iter().map(|value| &value[..]).collect();
    let one = values(&scored(ONE, &files));
    let two = values(&scored(TWO, &files));
    assert!(two < one - 1000.0, "{one} and {two}");
}
