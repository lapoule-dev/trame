//! Fields that start and end inside a byte where a value decides which bits
//! they are, by every engine. The data in the tables is what the reader that
//! Kaitai's compiler writes gives for the same bytes.

use trame_testing::engines::read;
use trame_testing::tables::{bytes, table};

/// Holds what every engine reads: `part => bytes => data`, the part being
/// what stands for `$` in the description.
#[track_caller]
fn reads(source: &str, lines: &str) {
    table(lines, |cells| match cells {
        [part, input] => read(&source.replace('$', part), &bytes(input)),
        _ => panic!("so many cells: {cells:?}"),
    });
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
