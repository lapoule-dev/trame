//! Fields that start and end inside a byte where a value decides which bits
//! they are, by every engine. The data in the tables is what the reader that
//! Kaitai's compiler writes gives for the same bytes.

use trame_testing::drawn::{Choices, drawn};
use trame_testing::engines::{agreed, parsers, read};
use trame_testing::lowering::refuses;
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

/// Kaitai goes to where an instance is when an expression first names it,
/// and its stream then forgets the bits left of a byte: what is read next
/// starts at the next one. It goes there once.
#[test]
fn an_instance_that_is_asked_for_has_its_stream_forget_a_byte() {
    reads(
        "
meta: {id: t}
seq: [$, {id: e, type: b2}]
instances:
  far: {pos: 3, type: u1}
  sum: {value: far + 1}
",
        r#"
        # Asked for by a condition, and once more by the next field.
        {id: x, type: b3}, {id: z, type: b5, if: far == 119}, {id: y, type: b4, if: far == 119}
            => 7a797877 => {"x":3,"z":15,"y":2,"e":3,"far":119,"sum":120}
        # The condition does not hold: the byte is forgotten all the same.
        {id: x, type: b3}, {id: z, type: u1, if: far == 1} => 7a797877 => {"x":3,"e":1,"far":119,"sum":120}
        # Asked for from a whole byte first: nothing is forgotten after it.
        {id: f, type: u1, if: far == 119}, {id: x, type: b3}, {id: z, type: b5, if: far == 119}
            => 7a797877 => {"f":122,"x":3,"z":25,"e":1,"far":119,"sum":120}
        # What comes before it in the condition says whether it is asked for:
        # here, then in the field before.
        {id: x, type: b3}, {id: z, type: b5, if: x == 3 and far == 1} => 7a797877 => {"x":3,"e":1,"far":119,"sum":120}
        => 5a797877 => {"x":2,"e":3,"far":119,"sum":120}
        {id: f, type: u1}, {id: g, type: u1, if: f == 122 and far == 119}, {id: x, type: b3}, {id: z, type: b5, if: far == 119}
            => 7a797877 76 => {"f":122,"g":121,"x":3,"z":24,"e":1,"far":119,"sum":120}
        => 79797877 76 => {"f":121,"x":3,"z":15,"e":0,"far":119,"sum":120}
        # In a count and in what a type is chosen by: before what is read.
        {id: x, type: b3}, {id: z, type: b2, repeat: expr, repeat-expr: far & 3} => 7a797877 => {"x":3,"z":[1,3,2],"e":1,"far":119,"sum":120}
        {id: x, type: b3}, {id: z, type: {switch-on: far & 3, cases: {3: b5}}} => 7a797877 => {"x":3,"z":15,"e":0,"far":119,"sum":120}
        # In what is checked of an element and in what ends an array: after
        # the first element, and by a value that is computed from it.
        {id: x, type: b3}, {id: z, type: b2, repeat: until, repeat-until: _index == 2 or far == 1} => 7a797877 => {"x":3,"z":[3,1,3],"e":2,"far":119,"sum":120}
        {id: x, type: b3, valid: {expr: sum == 120}}, {id: z, type: b5} => 7a797877 => {"x":3,"z":15,"e":0,"far":119,"sum":120}
        # Where the stream stands is the same before it and after.
        {id: x, type: b3}, {id: z, type: b5, if: _io.pos == 1 and far == 119 and _io.pos == 1} => 7a797877 => {"x":3,"z":15,"e":0,"far":119,"sum":120}
        "#,
    );
}

/// Where a plan does not say whether an instance is asked for the first time,
/// or where, it is refused.
#[test]
fn an_instance_that_may_have_been_asked_for_elsewhere_is_refused() {
    refuses(
        "
meta: {id: t}
seq: [{id: x, type: b3}, $]
instances:
  far: {pos: 3, type: u1}
  near: {pos: far - 116, type: b4}
  perhaps: {pos: 3, type: u1, if: x == 1}
  here: {pos: _io.pos, type: u1}
  above: {pos: 3, type: u1}
types:
  kid: {params: [{id: k, type: u1}], seq: [{id: a, type: b2}, {id: b, type: b3, if: k == 119}]}
  first: {seq: [{id: a, type: u1, if: _parent.above == 119}]}
  child: {seq: [{id: a, type: b2}, {id: b, type: b3, if: _parent.above == 1}], instances: {own: {pos: 1, type: u1}}}
",
        "
        # Asked for by another instance, which is the first to be asked for.
        {id: z, type: b5, if: near == 1}, {id: y, type: b5, if: far == 119} => t/near: bits/before an instance that an expression needs
        # Not there, or not the same wherever it is asked for.
        {id: z, type: b5, if: perhaps == 1} => t/z: bits/before an instance that an expression needs
        {id: z, type: b5, if: here == 121} => t/z: bits/before an instance that an expression needs
        # Handed to a structure of the stream, which starts in the byte.
        {id: z, type: kid(far)} => t/z: bits/before an instance that an expression needs
        {id: z, type: kid(far)}, {id: y, type: b2, if: far == 119} => t/z: bits/before an instance that an expression needs
        # Another structure may have asked for it before.
        {id: f, type: first}, {id: y, type: b4}, {id: z, type: b4, if: above == 119}
            => t/f: bits/before an instance that an expression needs; t/z: bits/before an instance that an expression needs; t::first/a: bits/before an instance that an expression needs
        # Beside whether the stream ends, which it does not before.
        {id: z, type: b5, if: _io.eof or far == 119} => t/z: bits/before an instance that an expression needs
        # Asked for from a structure of the stream, or of one.
        {id: z, type: child} => t/z: bits/before an instance that an expression needs; t::child/b: bits/before an instance that an expression needs
        {id: z, type: child}, {id: y, type: b2, if: z.own == 1} =>
            t/y: bits/before an instance that an expression needs; t/z: bits/before an instance that an expression needs; t::child/b: bits/before an instance that an expression needs
        ",
    );
}

/// How a field asks for an instance.
#[derive(Clone, Copy, PartialEq)]
enum Asks {
    Condition,
    Count,
    Choice,
    Check,
    Last,
}

/// Bit fields that ask for an instance, or not, as a bit of the first byte
/// says: the first that does starts at a whole byte, or has the next one
/// start there.
#[tag(drawn)]
#[test]
fn a_byte_is_forgotten_once_and_where_an_instance_is_first_asked_for() {
    drawn(200, 60, |choices: &mut Choices| {
        let input: Vec<u8> = (0..24).map(|_| choices.byte()).collect();
        let head = input[0];
        let mut source = String::from("meta: {id: t}\nseq:\n  - {id: h, type: u1}\n");
        let (mut at, mut asked) = (8, false);
        let mut data = format!("{{\"h\":{head}");
        for field in 0..=choices.below(5) {
            let (width, count) = (2 + choices.below(8), 1 + choices.below(3));
            let one = [
                Asks::Condition,
                Asks::Count,
                Asks::Choice,
                Asks::Check,
                Asks::Last,
            ];
            let asks = choices.pick(&one);
            // From which element on, where each may ask.
            let from = match asks {
                Asks::Choice | Asks::Last => choices.below(count),
                _ => 0,
            };
            let ask = match from {
                0 => format!("(h >> {field} & 1 == 1 ? far : 0)"),
                _ => format!("(h >> {field} & 1 == 1 and _index >= {from} ? far : 0)"),
            };
            let (ty, keys, elements) = match asks {
                Asks::Condition => (format!("b{width}"), format!("if: '{ask} >= 0'"), 1),
                Asks::Count => (
                    format!("b{width}"),
                    format!("repeat: expr, repeat-expr: '{ask} * 0 + {count}'"),
                    count,
                ),
                Asks::Choice => (
                    format!("{{switch-on: '{ask} * 0', cases: {{0: b{width}, _: b1}}}}"),
                    format!("repeat: expr, repeat-expr: {count}"),
                    count,
                ),
                Asks::Check => (
                    format!("b{width}"),
                    format!("valid: {{expr: '{ask} >= 0'}}"),
                    1,
                ),
                Asks::Last => (
                    format!("b{width}"),
                    format!(
                        "repeat: until, repeat-until: '{ask} >= 0 and _index == {}'",
                        count - 1
                    ),
                    count,
                ),
            };
            source += &format!("  - {{id: f{field}, type: {ty}, {keys}}}\n");
            let mut forgets = |element: usize, at: &mut usize| {
                let asks = head >> field & 1 == 1 && element >= from;
                if asks && !std::mem::replace(&mut asked, true) {
                    *at = at.next_multiple_of(8);
                }
            };
            let after = matches!(asks, Asks::Check | Asks::Last);
            let mut read = Vec::new();
            for element in 0..elements {
                if !after {
                    forgets(element, &mut at);
                }
                let bit = |at: usize| u64::from(input[at / 8] >> (7 - at % 8) & 1);
                read.push(
                    (at..at + width)
                        .fold(0, |all, at| all << 1 | bit(at))
                        .to_string(),
                );
                at += width;
                if after {
                    forgets(element, &mut at);
                }
            }
            data += &match asks {
                Asks::Condition | Asks::Check => format!(",\"f{field}\":{}", read[0]),
                _ => format!(",\"f{field}\":[{}]", read.join(",")),
            };
        }
        source += "instances: {far: {pos: 1, type: u1}}\n";
        data += &format!(",\"far\":{}}}", input[1]);
        assert_eq!(
            agreed(&parsers(&source), &input),
            Some(data),
            "{source}{input:02x?}"
        );
    });
}
