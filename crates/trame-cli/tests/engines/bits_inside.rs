//! Fields that start and end inside a byte where a value decides which bits
//! they are, by every engine. The data in the tables is what the reader that
//! Kaitai's compiler writes gives for the same bytes.

use trame_testing::drawn::{Choices, drawn};
use trame_testing::engines::{agreed, parsers, read};
use trame_testing::tables::{bytes, table};
use trame_testing::tag;

/// Holds what every engine reads: `part => bytes => data`, the part being
/// what stands for `$` in the description.
#[track_caller]
fn reads(source: &str, lines: &str) {
    table(lines, |cells| match cells {
        [part, input] => read(&source.replace('$', part), &bytes(input)),
        _ => panic!("so many cells: {cells:?}"),
    });
}

#[test]
fn a_choice_that_each_element_makes_goes_on_from_the_bits_left() {
    reads(
        "
meta: {id: t, bit-endian: be}
seq: [{id: x, type: b3}, {id: z, type: {switch-on: $}, {id: n, type: b2, if: not _io.eof}]
types: {kid: {seq: [{id: b, type: b1}, {id: a, type: b4, if: b}]}}
",
        r#"
        # The place in the array, bits before, among and after the others.
        _index, cases: {0: b3, 1: b5}}, repeat: expr, repeat-expr: 2 => 7a79 => {"x":3,"z":[6,19],"n":3}
        # One type for all, which a value read before says.
        x, cases: {3: b3, 2: b5}}, repeat: expr, repeat-expr: 2 => 7a79 => {"x":3,"z":[6,4],"n":3}
        => 5a79 => {"x":2,"z":[26,15],"n":0}
        # No type for the value: nothing is read, and the bits are still there.
        => 9a79 => {"x":4,"z":[],"n":3}
        "_index % 4", cases: {0: b3, 1: u1, 2: kid, 3: b9}}, repeat: until, repeat-until: _index == 6
            => 7a79787776757473 => {"x":3,"z":[6,121,{"b":false},481,6,118,{"b":false}],"n":3}
        # An element that the one before chooses, up to the end of the stream.
        "_index == 0 ? 0 : z[_index - 1] & 1", cases: {0: b2, 1: b3}}, repeat: eos => 7a79 =>
            {"x":3,"z":[3,2,1,7,1]}
        "#,
    );
    // Each element is checked as it is read, and said to be the last.
    reads(
        "
meta: {id: t, bit-endian: le}
seq:
  - {id: x, type: b3}
  - {id: z, type: {switch-on: _index, cases: {0: b3, 1: b2, _: b7}}, repeat: until, repeat-until: _ == 0, valid: {max: $}}
  - {id: n, type: u1, if: z.size > 2}
",
        r#"
        100 => 7a7905 => no match
        127 => 7a7905 => no match
        100 => ba800007 => {"x":2,"z":[7,2,0],"n":0}
        => 0a0105 => {"x":2,"z":[1,0]}
        "#,
    );
}

/// A type that starts with a byte drops the bits left, and no other type of
/// the same choice does: it goes on from them, whichever is written first.
#[test]
fn a_type_of_a_choice_that_starts_with_a_byte_moves_no_other() {
    reads(
        "
meta: {id: t, bit-endian: be}
seq: [{id: x, type: b4}, {id: a, type: {switch-on: x, cases: {1: whole, _: part}}, $}, {id: c, type: b3}]
types:
  part: {seq: [{id: v, type: b3}]}
  whole: {seq: [{id: v, type: u1}]}
",
        r#"
        if: true => 7d69a9 => {"x":7,"a":{"v":6},"c":5}
        => 1d69a9 => {"x":1,"a":{"v":105},"c":5}
        repeat: until, repeat-until: _index == 1 => 7d69a9 => {"x":7,"a":[{"v":6},{"v":5}],"c":5}
        => 1d69a9 => no match
        => 1d69a9e0 => {"x":1,"a":[{"v":105},{"v":169}],"c":7}
        "#,
    );
}

/// What a file is read as when each element of an array takes `widths` in
/// turn, one bit after the other, and a byte for a width of 0: the bits that
/// are left of one are then dropped.
fn one_bit_at_a_time(
    input: &[u8],
    lowest_first: bool,
    first: usize,
    widths: &[usize],
) -> Option<Vec<u64>> {
    let mut at = 0;
    let widths = [first].into_iter().chain(widths.iter().copied());
    let read = widths.map(|width| {
        let (width, lowest_first) = match width {
            0 => {
                at = usize::next_multiple_of(at, 8);
                (8, false)
            }
            _ => (width, lowest_first),
        };
        let taken = at..at + width;
        at = taken.end;
        let bit = |at: usize| {
            Some(match lowest_first {
                true => input.get(at / 8)? >> (at % 8) & 1,
                false => input.get(at / 8)? >> (7 - at % 8) & 1,
            })
        };
        let first_highest: Option<Vec<u8>> = match lowest_first {
            true => taken.rev().map(bit).collect(),
            false => taken.map(bit).collect(),
        };
        let number = |bits: Vec<u8>| bits.iter().fold(0, |all, bit| all << 1 | u64::from(*bit));
        first_highest.map(number)
    });
    read.collect()
}

/// Whatever the types of a choice are, the bits an array takes are those that
/// a reader of one bit at a time takes.
#[tag(drawn)]
#[test]
fn bits_that_a_choice_reads_are_taken_one_after_the_other() {
    drawn(150, 40, |choices: &mut Choices| {
        let lowest_first = choices.one_in(2);
        let order = if lowest_first { "le" } else { "be" };
        let first = 1 + choices.below(7);
        let types: Vec<usize> = (0..=choices.below(4)).map(|_| choices.below(13)).collect();
        let named = |width: &usize| match width {
            0 => "u1".to_string(),
            width => format!("b{width}"),
        };
        let cases = types.iter().enumerate();
        let cases: Vec<String> = cases
            .map(|(key, one)| format!("{key}: {}", named(one)))
            .collect();
        let (count, cases) = (choices.below(9), cases.join(", "));
        let (some, repeat) = match choices.one_in(2) {
            true => (count, format!("repeat: expr, repeat-expr: {count}")),
            false => (
                count + 1,
                format!("repeat: until, repeat-until: _index == {count}"),
            ),
        };
        let source = format!(
            "meta: {{id: t, bit-endian: {order}}}\nseq:\n  - {{id: x, type: b{first}}}\n  \
             - {{id: z, type: {{switch-on: _index % {}, cases: {{{cases}}}}}, {repeat}}}\n  \
             - {{id: end, type: b2}}\n",
            types.len(),
        );
        let input = choices.bytes(14);
        let mut widths: Vec<usize> = types.iter().copied().cycle().take(some).collect();
        widths.push(2);
        let data = one_bit_at_a_time(&input, lowest_first, first, &widths).map(|read| {
            // One bit is a condition.
            let said = |(number, width): (&u64, &usize)| match width {
                1 => (*number == 1).to_string(),
                _ => number.to_string(),
            };
            let all: Vec<String> = read
                .iter()
                .zip([&first].into_iter().chain(&widths))
                .map(said)
                .collect();
            let (x, z, end) = (&all[0], all[1..=some].join(","), &all[some + 1]);
            format!("{{\"x\":{x},\"z\":[{z}],\"end\":{end}}}")
        });
        assert_eq!(
            agreed(&parsers(&source), &input),
            data,
            "{source}{input:02x?}"
        );
    });
}
