//! What is asked of an array as a whole, read by every engine: the compiled
//! engine gives the data the reference engine gives, on the same bytes, and
//! that data is what the bytes hold.

use trame_testing::agreement::{json as agreed, of_corpus};
use trame_testing::engines::parsers;

#[test]
fn the_engines_keep_them_the_same_however_the_array_is_read() {
    // Signed numbers up to one that is zero, bits two to a byte up to the
    // end of their stream, and an array that an instance reads.
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: until
    type: s2
    repeat: until
    repeat-until: _ == 0
  - id: len
    type: u1
  - id: halves
    size: len
    type: halves
  - id: low
    size: 0
    if: until.min == -2 and until.max == 0
  - id: spread
    size: halves.a.max - halves.a.min
  - id: far
    size: last.max
    if: last.min != 9
instances:
  last:
    pos: _io.size - 2
    type: u1
    repeat: expr
    repeat-expr: 2
types:
  halves:
    seq:
      - id: a
        type: b4
        repeat: eos
";
    let parsers = parsers(source);
    let input = [
        &[0xfe, 0xff, 0xff, 0xff, 0, 0][..],
        &[2, 0x3a, 0x51],
        &[0xee; 12],
        &[3, 1],
    ]
    .concat();
    assert_eq!(
        agreed(&parsers, &input).as_deref(),
        Some(
            r#"{"until":[-2,-1,0],"len":2,"halves":{"a":[3,10,5,1]},"low":"","spread":"eeeeeeeeeeeeeeeeee","far":"eeeeee","last":[3,1]}"#
        )
    );
    // Other numbers: the first field is passed over, the last one too.
    let input = [&[1, 0, 0, 0][..], &[1, 0x77], &[0xee; 9], &[9, 9]].concat();
    assert_eq!(
        agreed(&parsers, &input).as_deref(),
        Some(r#"{"until":[1,0],"len":1,"halves":{"a":[7,7]},"spread":"","last":[9,9]}"#)
    );
    // No element of bits: neither, and no match.
    let input = [&[0, 0][..], &[0], &[0xee; 9], &[3, 1]].concat();
    assert_eq!(agreed(&parsers, &input), None);
}

#[test]
fn the_engines_read_the_first_glyph_of_the_fonts_of_the_corpus_the_same() {
    // A glyph of TrueType has as many flags as its greatest end point
    // says, and one more: the end points of the first glyph of each font,
    // and how many instructions it has before its flags.
    for (file, glyph, flags) in [
        (
            "467316fb0eb734ee15c154e593ad9ed551edf670be35b156e6986741a8c7255f",
            r#""end_pts_of_contours":[3,7],"instruction_length":46,"#,
            8,
        ),
        (
            "7f23ca148a942e0f8320eeb85564ffa0e756f1ce90b6d34f231d739d81badbde",
            r#""end_pts_of_contours":[3,7,11,15],"instruction_length":0,"#,
            16,
        ),
        (
            "e073b60e609adc86395b107cad35e74eaebbc31dc3d0cae3a6ac3c5199d8fb06",
            r#""end_pts_of_contours":[15,20],"instruction_length":0,"#,
            21,
        ),
    ] {
        let file = format!("font/ttf.ksy/{file}");
        let Some((parsers, input)) = of_corpus("font/ttf.ksy", &file) else {
            return;
        };
        let data = agreed(&parsers, &input).expect("a TrueType font");
        assert_eq!(data.matches(glyph).count(), 1, "{file}");
        assert_eq!(data.matches("\"on_curve\":").count(), flags, "{file}");
    }
}

#[test]
fn the_engines_ask_a_list_that_an_expression_makes_the_same() {
    // A number and two structures of one byte, then a field of as many
    // bytes as each thing asked of a list says.
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: one
    type: piece
  - id: two
    type: piece
  - id: size
    size: list.size
  - id: first
    size: list.first
  - id: at
    size: list[n]
  - id: least
    size: '[n, one.v, two.v].min'
  - id: greatest
    size: raw.max
  - id: word
    size: 1
    if: words[1] == 'Cd' and words.first != 'Cd'
  - id: last
    size: both.last.v
instances:
  list:
    value: '[n, 3, 1]'
  raw:
    value: '[one.v, two.v].as<bytes>'
  words:
    value: '[\"aB\", \"Cd\"]'
  both:
    value: '[one, two]'
types:
  piece:
    seq:
      - id: v
        type: u1
";
    let parsers = parsers(source);
    let input = [&[2, 1, 0][..], &[0xee; 20]].concat();
    let expected = concat!(
        r#"{"n":2,"one":{"v":1},"two":{"v":0},"size":"eeeeee","first":"eeee","at":"ee","#,
        r#""least":"","greatest":"ee","word":"ee","last":"","list":[2,3,1],"raw":"0100","#,
        r#""words":["aB","Cd"],"both":[{"path":"one"},{"path":"two"}]}"#
    );
    assert_eq!(agreed(&parsers, &input).as_deref(), Some(expected));
    // A place that the list does not have is no match for any engine.
    assert_eq!(
        agreed(&parsers, &[&[3, 1, 1][..], &[0xee; 20]].concat()),
        None
    );
}

#[test]
fn the_engines_ask_the_structure_of_a_field_for_an_element_the_same() {
    // An array of two bytes and a structure of one, a structure that is
    // handed the array and one that is handed a list, then a field of as
    // many bytes as each element asked of them says.
    let source = "
meta:
  id: t
seq:
  - id: ints
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: one
    type: piece
  - id: of_read
    type: wanna(ints)
  - id: of_made
    type: wanna([one.v, 2])
  - id: read
    size: of_read.nums[1]
  - id: made
    size: of_made.nums[0]
  - id: twice
    size: one.twice[1]
  - id: word
    size: 1
    if: one.words[1] == 'Cd'
types:
  piece:
    seq:
      - id: v
        type: u1
    instances:
      twice:
        value: '[v, v * 2]'
      words:
        value: '[\"aB\", \"Cd\"]'
  wanna:
    params:
      - id: nums
        type: u1[]
";
    let parsers = parsers(source);
    let input = [&[1, 2, 1][..], &[0xee; 12]].concat();
    let expected = concat!(
        r#"{"ints":[1,2],"one":{"v":1,"twice":[1,2],"words":["aB","Cd"]},"of_read":{},"#,
        r#""of_made":{},"read":"eeee","made":"ee","twice":"eeee","word":"ee"}"#
    );
    assert_eq!(agreed(&parsers, &input).as_deref(), Some(expected));
}
