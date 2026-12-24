//! Bit fields whose place in a byte depends on a value: under a condition,
//! repeated, in a choice of types, after a field that may not be read. The
//! plans are compared with a reader that takes one bit at a time, as the
//! streams of Kaitai do.

use std::cell::Cell;

use trame_core::json::json;
use trame_core::lower::Lowered;
use trame_core::model::{Extent, Size, What};
use trame_core::plan::build::{
    also, case, field, peek, prim, seq, set, skip, slot, switch, switch_or, times,
};
use trame_core::plan::{self, Op};
use trame_core::prim::Prim;
use trame_testing::drawn::{Choices, drawn};
use trame_testing::lowering::{held, library, lowered, made, numbered, refused, refuses};
use trame_testing::tag;

/// Where a plan stops in these bytes, the fields it finds as `field
/// start..end`, and the data they are.
fn whole(lowered: &Lowered, input: &[u8]) -> String {
    let parsed = match plan::run(&lowered.plan, input) {
        Ok(Some(parsed)) => parsed,
        Ok(None) => return "no match".into(),
        Err(error) => return error.to_string(),
    };
    let spans = parsed.spans.iter().map(|span| {
        let name = &lowered.fields[span.field as usize].name;
        format!("{name} {}..{}", span.start, span.end)
    });
    let spans: Vec<String> = spans.collect();
    let data = json(lowered, &parsed, input).unwrap();
    format!("{}: {} {data}", parsed.end, spans.join(", "))
}

fn reads(source: &str, lines: &str) {
    held(source, lines, whole);
}

/// What is read once: so many bits, in the order the type says when it says
/// one, or a byte.
#[derive(Clone, Copy)]
enum One {
    Bits(usize, Option<bool>),
    Byte,
}

#[derive(Clone, Copy, PartialEq)]
enum Repeated {
    No,
    /// A number of times written in the description.
    Fixed(usize),
    /// A number of times read from the file.
    Times,
    /// Up to an element that a number read from the file gives.
    Until,
    ToEnd,
}

/// One field of a sequence. What it depends on is in a number of eight bytes
/// at the start of the file, sixteen bits for each field.
struct Item {
    /// One type, or the one for 0, for 1 and so on.
    types: Vec<One>,
    /// The type for anything else, in a choice.
    default: Option<One>,
    chosen: bool,
    cond: bool,
    repeated: Repeated,
}

const HEAD: usize = 8;

/// At most three fields, any of which may be bits.
fn items(choices: &mut Choices) -> Vec<Item> {
    let one = |choices: &mut Choices| match choices.below(12) {
        0..8 => One::Bits(1 + choices.below(12), None),
        8 | 9 => One::Byte,
        10 => One::Bits(1 + choices.below(64), None),
        _ => One::Bits(1 + choices.below(12), Some(choices.one_in(2))),
    };
    let item = |choices: &mut Choices| {
        let repeated = match choices.below(12) {
            0..5 => Repeated::No,
            5 | 6 => Repeated::Fixed(choices.below(12)),
            7 | 8 => Repeated::Times,
            9 | 10 => Repeated::Until,
            _ => Repeated::ToEnd,
        };
        let chosen = choices.one_in(3);
        let types = 1 + if chosen { choices.below(3) } else { 0 };
        let types = (0..types).map(|_| one(choices)).collect();
        // An element that reads nothing is no match for a plan.
        let default = match repeated {
            Repeated::No if !choices.one_in(3) => None,
            _ => Some(one(choices)),
        };
        Item {
            types,
            default: default.filter(|_| chosen),
            chosen,
            cond: choices.one_in(3),
            repeated,
        }
    };
    (0..=choices.below(3)).map(|_| item(choices)).collect()
}

/// What Kaitai reads, bit by bit, as [`whole`] says it, and the numbers of
/// each field. Nothing when it reads past the end.
///
/// Its streams keep the bits of a byte that is not finished, and drop them
/// when they read whole bytes. Its compiler adds nothing to that: a field
/// that is not read, under a condition or in a choice with no type for the
/// value, leaves the byte as it is, and the next bit field goes on in it.
fn bit_by_bit(
    items: &[Item],
    lowest_first: bool,
    input: &[u8],
) -> Option<(usize, String, Vec<Vec<u64>>)> {
    let head = u64::from_be_bytes(input[..HEAD].try_into().unwrap());
    let mut at = 8 * HEAD;
    let mut spans = vec![format!("h 0..{HEAD}")];
    let mut data = vec![format!("\"h\":{head}")];
    let mut numbers = vec![Vec::new(); items.len()];
    for (index, item) in items.iter().enumerate() {
        let own = head >> (16 * index);
        let (holds, count, choice) = (own & 1 == 1, own >> 1 & 15, (own >> 5 & 7) as usize);
        let one = match item.chosen {
            true => item.types.get(choice).copied().or(item.default),
            false => Some(item.types[0]),
        };
        let mut elements = Vec::new();
        let mut start = at / 8;
        while let Some(one) = one {
            let read = elements.len();
            let more = match item.repeated {
                Repeated::No => read == 0,
                Repeated::Fixed(count) => read < count,
                Repeated::Times => read < count as usize,
                Repeated::Until => read <= count as usize,
                Repeated::ToEnd => at < 8 * input.len(),
            };
            if !more || item.cond && !holds {
                break;
            }
            let (width, order) = match one {
                One::Bits(width, order) => (width, order.unwrap_or(lowest_first)),
                One::Byte => {
                    at = at.next_multiple_of(8);
                    (8, false)
                }
            };
            let mut value = 0;
            for index in 0..width {
                let (byte, bit) = (*input.get((at + index) / 8)?, (at + index) % 8);
                match order {
                    true => value |= u64::from(byte >> bit & 1) << index,
                    false => value = value << 1 | u64::from(byte >> (7 - bit) & 1),
                }
            }
            if elements.is_empty() {
                start = at / 8;
            }
            numbers[index].push(value);
            let span = format!("f{index} {}..{}", at / 8, (at + width).div_ceil(8));
            let value = match one {
                One::Bits(1, _) => (value == 1).to_string(),
                _ => value.to_string(),
            };
            elements.push((span, value));
            at += width;
        }
        if item.cond && !holds || item.repeated == Repeated::No && elements.is_empty() {
            continue;
        }
        let (mut each, values): (Vec<_>, Vec<_>) = elements.into_iter().unzip();
        // Bytes that nothing is asked of are found as one field.
        let (none, checked) = (values.is_empty(), (1..=3).contains(&values.len()));
        let counted = !matches!(item.repeated, Repeated::No | Repeated::Until);
        let bytes = !item.chosen && matches!(item.types[0], One::Byte);
        if counted && bytes && !checked {
            each = vec![format!("f{index} {start}..{}", start + values.len())];
        }
        let mut values = values.join(",");
        if item.repeated != Repeated::No {
            let end = if none { start } else { at.div_ceil(8) };
            spans.push(format!("f{index} {start}..{end}"));
            values = format!("[{values}]");
        }
        spans.extend(each);
        data.push(format!("\"f{index}\":{values}"));
    }
    let end = at.div_ceil(8);
    let said = format!("{end}: {} {{{}}}", spans.join(", "), data.join(","));
    Some((end, said, numbers))
}

/// The description of these fields. Those with few elements are checked:
/// each must be the number it is in `numbers`.
fn described(items: &[Item], lowest_first: bool, numbers: &[Vec<u64>]) -> String {
    let order = |lowest_first: bool| if lowest_first { "le" } else { "be" };
    let named = |one: &One| match *one {
        One::Byte => "u1".to_string(),
        One::Bits(width, None) => format!("b{width}"),
        One::Bits(width, Some(said)) => format!("b{width}{}", order(said)),
    };
    let first = order(lowest_first);
    let mut source =
        format!("meta: {{id: t, bit-endian: {first}}}\nseq:\n  - {{id: h, type: u8be}}\n");
    for (index, item) in items.iter().enumerate() {
        let own = |shift: usize, mask: u64| format!("((h >> {}) & {mask})", 16 * index + shift);
        let count = own(1, 15);
        let mut keys = format!("id: f{index}, type: {}", named(&item.types[0]));
        if item.chosen {
            let cases = item.types.iter().enumerate();
            let cases = cases.map(|(key, one)| format!("{key}: {}", named(one)));
            let default = item.default.iter().map(|one| format!("_: {}", named(one)));
            let cases: Vec<String> = cases.chain(default).collect();
            let (on, cases) = (own(5, 7), cases.join(", "));
            keys = format!("id: f{index}, type: {{switch-on: '{on}', cases: {{{cases}}}}}");
        }
        if item.cond {
            keys += &format!(", if: '{} == 1'", own(0, 1));
        }
        keys += &match item.repeated {
            Repeated::No => String::new(),
            Repeated::Fixed(count) => format!(", repeat: expr, repeat-expr: {count}"),
            Repeated::Times => format!(", repeat: expr, repeat-expr: '{count}'"),
            Repeated::Until => format!(", repeat: until, repeat-until: '_index == {count}'"),
            Repeated::ToEnd => ", repeat: eos".into(),
        };
        let numbers = numbers.get(index).map_or(&[][..], |numbers| &numbers[..]);
        let each = numbers.iter().enumerate();
        let each = each.map(|(at, number)| format!("(_index == {at} and _ == {number})"));
        keys += &match numbers {
            [one] => format!(", valid: {one}"),
            [_, _] | [_, _, _] => {
                format!(
                    ", valid: {{expr: '{}'}}",
                    each.collect::<Vec<_>>().join(" or ")
                )
            }
            _ => String::new(),
        };
        source += &format!("  - {{{keys}}}\n");
    }
    source
}

/// What the lowering may refuse of the fields drawn, and nothing else.
const REFUSED: [&str; 3] = [
    "bits/two orders in one byte",
    "bits/that end inside a byte before a repeated field that may read nothing",
    "bits/in a repeated choice that starts inside a byte",
];

#[tag(drawn)]
#[test]
fn bit_fields_are_read_as_one_bit_at_a_time() {
    let [all, matched] = [(); 2].map(|()| Cell::new(0));
    drawn(500, 120, |choices| {
        let items = items(choices);
        let lowest_first = choices.one_in(2);
        let len = HEAD + choices.pick(&[2, 5, 12, 60]);
        let input: Vec<u8> = (0..len).map(|_| choices.byte()).collect();
        all.set(all.get() + 1);
        let read = bit_by_bit(&items, lowest_first, &input);
        let none = Vec::new();
        let numbers = read.as_ref().map_or(&none, |read| &read.2);
        let source = described(&items, lowest_first, numbers);
        let lowered = match made(&library(&source)) {
            Ok(lowered) => lowered,
            Err(refused) => {
                let known = |why: &String| REFUSED.iter().any(|known| why.ends_with(known));
                assert!(refused.iter().all(known), "{refused:?}\n{source}");
                return;
            }
        };
        let of = |input: &[u8]| whole(&lowered, input);
        let what = || format!("{source}{input:02x?}");
        let Some((end, said, numbers)) = read else {
            assert_eq!(of(&input), "no match", "{}", what());
            return;
        };
        matched.set(matched.get() + 1);
        // It does not read past the last byte it needs, and needs that one.
        assert_eq!(of(&input), said, "{}", what());
        assert_eq!(of(&input[..end]), said, "{}", what());
        let to_end = items.iter().any(|item| item.repeated == Repeated::ToEnd);
        if !to_end && end > HEAD {
            assert_eq!(of(&input[..end - 1]), "no match", "{}", what());
        }
        // The numbers in the slots are the values: any other is refused.
        for index in 0..items.len() {
            let mut other = numbers.clone();
            if let 1..=3 = other[index].len() {
                *other[index].last_mut().unwrap() ^= 1;
                let source = described(&items, lowest_first, &other);
                let read = whole(&self::lowered(&source), &input);
                assert_eq!(read, "no match", "{source}{input:02x?}");
            }
        }
    });
    let [all, matched] = [all, matched].map(|count| count.get());
    assert!(matched * 2 > all, "{matched} of {all}");
}

#[test]
fn the_plan_of_bits_takes_the_byte_that_holds_them() {
    let body = |source: &str| lowered(source).plan.rules[0].body.clone();
    let slots = |source: &str| lowered(source).plan.rules[0].slots;
    // A field that ends inside a byte is read again by the next one. A
    // number is kept when something names it, worked out from the bytes
    // ahead: the first byte is the highest, and bits are taken from the top.
    let source = "
meta: {id: t}
seq:
  - {id: version, type: b4}
  - {id: words, type: b4}
  - {id: flags, type: b3}
  - {id: offset, type: b13}
  - {id: body, size: words}
  - {id: tail, size: offset}
";
    let expected = [
        also(field(0, skip(1))),
        set(0, peek(0) & 15),
        field(1, skip(1)),
        also(field(2, skip(1))),
        set(1, ((peek(0) << 8) | peek(1)) & 0x1fff),
        field(3, skip(2)),
        field(4, skip(slot(0))),
        field(5, skip(slot(1))),
    ];
    assert_eq!((body(source), slots(source)), (Op::Seq(expected.into()), 2));
    // From the lowest bit up, the first byte is the lowest. A field that
    // passes whole bytes and ends inside another leaves that one to the next.
    let source = "
meta: {id: t, bit-endian: le}
seq: [{id: low, type: b12}, {id: high, type: b4}, {id: body, size: low + high}]
";
    let expected = [
        set(0, (peek(0) | (peek(1) << 8)) & 0xfff),
        also(field(0, skip(2))),
        skip(1),
        set(1, (peek(0) >> 4) & 15),
        field(1, skip(1)),
        field(2, skip(slot(0) + slot(1))),
    ];
    assert_eq!(body(source), Op::Seq(expected.into()));

    // The slot 1 says how many bits are taken. The last bit field is
    // written for each count that may be, as a field of its own.
    let source = "
meta: {id: t}
seq: [{id: flag, type: b1}, {id: maybe, type: b4, if: flag}, {id: rest, type: b3}, {id: n, type: u1}]
";
    let expected = [
        set(0, (peek(0) >> 7) & 1),
        also(field(0, skip(1))),
        set(1, 1),
        switch_or(
            slot(0),
            [case(0, seq([]))],
            seq([also(field(1, skip(1))), set(1, 5)]),
        ),
        switch(
            slot(1),
            [
                case(1, seq([field(2, skip(1))])),
                case(5, seq([field(3, skip(1))])),
            ],
        ),
        field(4, prim(Prim::U8)),
    ];
    assert_eq!(body(source), Op::Seq(expected.into()));
    // Where every way leads to the same count, no slot says it.
    let source = "
meta: {id: t}
seq:
  - {id: a, type: b8, repeat: expr, repeat-expr: 3}
  - {id: b, type: b2, repeat: expr, repeat-expr: 6}
  - {id: c, type: b4}
";
    let two = |id| also(field(id, skip(1)));
    let six = [
        times(1, seq([two(3), two(4), two(5), field(6, skip(1))])),
        two(3),
        two(4),
        skip(1),
    ];
    let expected = [
        field(0, times(3, seq([field(1, skip(1))]))),
        also(field(2, seq(six))),
        skip(1),
        field(7, skip(1)),
    ];
    assert_eq!((body(source), slots(source)), (Op::Seq(expected.into()), 0));
    // Fields of a type share their slots: one for `n`, one for how many
    // elements a field has, one for where it stopped, one for whether the
    // last element is read, one for how many bits are taken, one for each
    // value that ends a repetition, and one that counts the rounds.
    let one = "{id: a#, type: b3, if: n == 1, repeat: until, repeat-until: _index == 1}, \
               {id: b#, type: b3, if: n == 1, repeat: expr, repeat-expr: n}, ";
    let source = format!(
        "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, {}{{id: z, type: b1}}]}}",
        numbered(0..5, "", one)
    );
    assert_eq!(slots(&source), 11);
    let read = whole(&lowered(&source), b"\x01abcdef");
    assert!(read.starts_with("7: n 0..1, a0 1..2, "), "{read}");
}

/// The user guide of Kaitai Struct (0.11, section 4.15) gives bit fields as
/// masks over a number of two bytes: read highest byte first when bits are
/// taken from the top, lowest byte first when they are taken from the
/// bottom.
#[tag(drawn)]
#[test]
fn bit_fields_are_the_masks_the_guide_of_kaitai_gives() {
    let of = |order: &str, [a, b, c]: [u8; 3]| {
        lowered(&format!(
            "meta: {{id: t, bit-endian: {order}}}\n\
             seq: [{{id: x, type: b{a}}}, {{id: y, type: b{b}}}, {{id: z, type: b{c}}}]\n"
        ))
    };
    let (top, bottom) = (of("be", [5, 9, 2]), of("le", [2, 9, 5]));
    drawn(200, 1, |choices| {
        let packed = choices.below(1 << 16) as u16;
        let (a, b, c) = (packed >> 11, (packed & 0x07fc) >> 2, packed & 3);
        let said = |x, y, z| format!("2: x 0..1, y 0..2, z 1..2 {{\"x\":{x},\"y\":{y},\"z\":{z}}}");
        assert_eq!(
            whole(&top, &packed.to_be_bytes()),
            said(a, b, c),
            "{packed}"
        );
        assert_eq!(
            whole(&bottom, &packed.to_le_bytes()),
            said(c, b, a),
            "{packed}"
        );
    });
}

/// A byte that is not finished is not the end of a stream, and the position
/// is already after it.
#[test]
fn a_stream_is_past_the_byte_that_bits_are_taken_from() {
    reads(
        "{meta: {id: t}, seq: [{id: a, $}, {id: z, size: 0}]}",
        r#"
        type: b4}, {id: b, type: b4, if: not _io.eof => 12 => 1: a 0..1, b 0..1, z 1..1 {"a":1,"b":2,"z":""}
        type: b4}, {id: b, type: b4, if: _io.eof => 12 => 1: a 0..1, z 1..1 {"a":1,"z":""}
        type: b4}, {id: b, type: b4, if: _io.pos == 1 => 12 => 1: a 0..1, b 0..1, z 1..1 {"a":1,"b":2,"z":""}
        type: b4}, {id: b, type: b4, if: _io.size - _io.pos == 0 => 12 => 1: a 0..1, b 0..1, z 1..1 {"a":1,"b":2,"z":""}
        type: b8}, {id: b, type: b4, if: not _io.eof => 12 => 1: a 0..1, z 1..1 {"a":18,"z":""}
        type: b8}, {id: b, type: b4, if: _io.pos == 0 => 12 => 1: a 0..1, z 1..1 {"a":18,"z":""}
        # Eight of three bits come to the end of three bytes. Two bytes have no element that ends with them.
        type: b3, repeat: until, repeat-until: _io.eof => 53 ff 00
            => 3: a 0..3, a 0..1, a 0..1, a 0..2, a 1..2, a 1..2, a 1..3, a 2..3, a 2..3, z 3..3 {"a":[2,4,7,7,7,4,0,0],"z":""}
        => 00 00 => no match
        "#,
    );
    // The same where a value decides how many bits are taken, and for what
    // is checked of a field once it is read, whatever follows.
    for then in ["", ", {id: c, type: b8, if: false}"] {
        let source = format!("{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, $}}{then}]}}");
        let checked = |source: &str, lines: &str| {
            held(source, lines, |lowered, input| {
                (whole(lowered, input) != "no match").to_string()
            });
        };
        checked(
            &source.replace(
                '$',
                "{id: a, type: b4, if: n == 1}, {id: b, type: b4, valid: {expr: $}",
            ),
            "
            _io.pos == 2 => 00 'a' => true
            => 01 'a' => true
            _io.eof => 00 'a' => false
            => 01 'a' => true
            _io.size - _io.pos == 0 => 00 'a' => true
            => 01 'a' => true
            ",
        );
        let choice = "{id: a, type: {switch-on: n, cases: {0: b4, 1: u1}}, valid: {expr: $}";
        checked(
            &source.replace('$', choice),
            "
            _io.eof and _io.pos == 2 => 00 'a' => false
            => 01 'a' => true
            ",
        );
    }
}

#[test]
fn what_is_not_lowered_of_bit_fields_is_refused_by_name() {
    let source = "
meta: {id: t}
seq: [{id: n, type: u1}, $]
types:
  half: {seq: [{id: h, type: b4, if: _root.n == 1}]}
  whole: {seq: [{id: h, type: b8, if: _root.n == 1}]}
  to_end: {seq: [{id: h, type: b4, repeat: eos}]}
  three: {seq: [{id: h, type: b4, repeat: expr, repeat-expr: 3}]}
instances: {far: {pos: 0, type: u1}}
";
    refuses(
        source,
        "
        # A choice made for each element, of other than whole bytes.
        {id: x, type: {switch-on: _index, cases: {1: b4, 2: u1}}, repeat: expr, repeat-expr: n} => t/x: bits/in a choice that each element makes
        {id: x, type: {switch-on: _io.pos, cases: {1: b4, 2: u1}}, repeat: expr, repeat-expr: n} => t/x: bits/in a choice that each element makes
        {id: x, type: {switch-on: 6 / n, cases: {1: b4, 2: u1}}, repeat: expr, repeat-expr: n} => t/x: bits/in a choice that each element makes
        {id: x, type: {switch-on: _index, cases: {1: b16, 2: u1}}, repeat: expr, repeat-expr: n} => lowered
        {id: x, type: {switch-on: n, cases: {1: b4, 2: u1}}, repeat: expr, repeat-expr: n} => lowered
        # Where a condition ends the rounds each must take a byte.
        {id: x, type: b4}, {id: y, type: {switch-on: n, cases: {1: u2be, 2: u1}}, repeat: until, repeat-until: true} => lowered
        {id: x, type: b4}, {id: y, type: {switch-on: n, cases: {1: u2be, 2: u1}}, repeat: expr, repeat-expr: n} => lowered
        # Structures of the same stream, that may start with bits or end inside a byte.
        {id: x, type: b4}, {id: y, type: whole, repeat: expr, repeat-expr: n} => lowered
        {id: x, type: {switch-on: n, cases: {1: b4, 2: u1}}}, {id: y, type: whole} => lowered
        {id: x, type: {switch-on: n, cases: {1: b4, 2: u1}}}, {id: y, type: {switch-on: n, cases: {1: b4, 2: whole}}} => lowered
        {id: x, type: {switch-on: n, cases: {1: b4, 2: u1}}}, {id: y, type: half, size: 1} => lowered
        {id: x, type: b4}, {id: y, type: whole} => lowered
        {id: y, type: half} => lowered
        {id: y, type: to_end} => lowered
        {id: y, type: three}, {id: z, type: u1} => lowered
        {id: y, type: three}, {id: z, type: u1, if: n == 1} => lowered
        {id: a, type: {switch-on: 1, cases: {1: half}}}, {id: b, type: b4} => lowered
        # An element is found by its place, counted from where the first one starts.
        {id: x, type: b4, if: n == 1}, {id: y, type: b4, repeat: expr, repeat-expr: 3}, {id: z, type: u1, if: 'y[1] == 3'} => lowered
        {id: y, type: {switch-on: n, cases: {1: b4, 2: u1}}, repeat: expr, repeat-expr: n}, {id: z, type: u1, if: 'y[1] == 3'} => lowered
        {id: y, type: {switch-on: n, cases: {1: b16, 2: u1}}, repeat: expr, repeat-expr: n}, {id: z, type: u1, if: 'y[1] == 3'} => lowered
        # Kaitai goes to an instance when it is first named, and its stream forgets the byte it had not finished.
        {id: x, type: b4}, {id: y, type: b4, if: far == 1} => t/y: bits/before an instance that an expression needs
        {id: y, type: b4, if: far == 1} => lowered
        {id: x, type: {switch-on: n, cases: {1: b4, 2: half}}, repeat: expr, repeat-expr: n, valid: 1} => t/x: valid/on a structure
        # Two orders in one byte: what Kaitai reads then is not defined.
        {id: x, type: b4}, {id: y, type: b4le} => t/y: bits/two orders in one byte
        {id: x, type: b4, if: n == 1}, {id: y, type: b4le} => t/y: bits/two orders in one byte
        {id: x, type: b8, if: n == 1}, {id: y, type: b4le} => lowered
        {id: x, type: b4}, {id: y, type: u1}, {id: z, type: b4le} => lowered
        ",
    );
    // What no description says, but a model can.
    let choice = "{id: x, type: {switch-on: n, cases: {1: b4, 2: u1}}}";
    let mut nested = library(&source.replace('$', choice));
    let inner = nested.roots[0].seq[1].what.clone();
    let What::Switch(outer) = &mut nested.roots[0].seq[1].what else {
        panic!("a choice of types");
    };
    outer.cases[1].1 = inner;
    let why = "t/x: bits/in a choice inside another";
    assert_eq!(made(&nested).unwrap_err(), [why]);
    let mut sized = library(&source.replace('$', "{id: x, type: b4}"));
    sized.roots[0].seq[1].extent = Some(Extent::Sized {
        size: Size::ToEnd,
        terminator: None,
        pad_right: None,
    });
    assert_eq!(made(&sized).unwrap_err(), ["t/x: bits/with a size"]);
}

/// What is read from whole bytes drops the bits left of a byte, as the
/// streams of Kaitai do, and only when it is read.
#[test]
fn whole_bytes_drop_the_bits_left_only_when_they_are_read() {
    reads(
        "{meta: {id: t}, seq: [{id: n, type: u1}, {id: a, type: b4}, $]}",
        r#"
        # Bytes that are none are read all the same.
        {id: pad, size: 0}, {id: c, type: b4} => 00 ab cd => 3: n 0..1, a 1..2, pad 2..2, c 2..3 {"n":0,"a":10,"pad":"","c":12}
        # What a field is told of its stream before it reads is told after the byte is passed.
        {id: b, size: _io.size - _io.pos, if: n == 1} => 01 ab 01 02 => 4: n 0..1, a 1..2, b 2..4 {"n":1,"a":10,"b":"0102"}
        => 00 ab => 2: n 0..1, a 1..2 {"n":0,"a":10}
        # A stream is not at its end while a byte is unfinished: a field read to the end has one more element, which must be there.
        {id: r, type: u1, repeat: eos} => 00 ab => no match
        => 00 ab 07 => 3: n 0..1, a 1..2, r 2..3, r 2..3 {"n":0,"a":10,"r":[7]}
        "#,
    );
    // What is checked of a field that leaves its byte unfinished is told
    // that the stream is not at its end, also before bytes that are none:
    // they drop the bits once the field is checked.
    reads(
        "{meta: {id: t}, seq: [{id: n, type: u1}, {id: x, type: $, valid: {expr: not _io.eof}}, {id: pad, size: 0}]}",
        r#"
        b4 => 01 ab => 2: n 0..1, x 1..2, pad 2..2 {"n":1,"x":10,"pad":""}
        b8 => 01 ab => no match
        => 01 ab cd => 2: n 0..1, x 1..2, pad 2..2 {"n":1,"x":171,"pad":""}
        {switch-on: n, cases: {1: b4, 2: u1}} => 01 ab => 2: n 0..1, x 1..2, pad 2..2 {"n":1,"x":10,"pad":""}
        => 02 ab => no match
        => 02 ab cd => 2: n 0..1, x 1..2, pad 2..2 {"n":2,"x":171,"pad":""}
        "#,
    );
}

/// A structure read from the stream of the one that holds it: the bits left
/// of a byte are dropped by the first thing it reads from whole bytes, and
/// bits go on from one structure into another.
#[test]
fn structures_of_one_stream_go_on_from_the_bits_left() {
    let source = "
meta: {id: t}
seq: [{id: n, type: u1}, $]
types:
  byte: {seq: [{id: x, type: u1}]}
  eight: {seq: [{id: h, type: b8}]}
  half: {seq: [{id: h, type: b4, if: _root.n == 1}]}
  to_end: {seq: [{id: g, type: b4}, {id: h, type: b4, repeat: eos}]}
  pair: {seq: [{id: f, type: b1}, {id: a, type: b7, if: f}, {id: b, type: b3, if: not f}]}
  flags: {meta: {bit-endian: le}, seq: [{id: a, type: b1}, {id: b, type: {switch-on: a.to_i, cases: {0: b8, 1: u2le}}}]}
";
    reads(
        source,
        r#"
        # It starts with a byte: the one that was not finished is passed.
        {id: a, type: b4}, {id: s, type: byte} => 00 ab 07 => 3: n 0..1, a 1..2, s 2..3, x 2..3 {"n":0,"a":10,"s":{"x":7}}
        # It starts with bits: they go on from the bits before.
        {id: a, type: b4, if: n == 1}, {id: s, type: eight} => 00 2a => 2: n 0..1, s 1..2, h 1..2 {"n":0,"s":{"h":42}}
        => 01 ab cd => 3: n 0..1, a 1..2, s 1..3, h 1..3 {"n":1,"a":10,"s":{"h":188}}
        # It may end inside a byte, and bits follow, or a byte, which drops what is left.
        {id: s, type: half}, {id: y, type: b4} => 00 ab => 2: n 0..1, s 1..1, y 1..2 {"n":0,"s":{},"y":10}
        => 01 ab => 2: n 0..1, s 1..2, h 1..2, y 1..2 {"n":1,"s":{"h":10},"y":11}
        {id: s, type: half}, {id: y, type: u1} => 01 ab 07 => 3: n 0..1, s 1..2, h 1..2, y 2..3 {"n":1,"s":{"h":10},"y":7}
        {id: s, type: flags}, {id: y, type: u1} => 00 04 05 7a => 4: n 0..1, s 1..3, a 1..2, b 1..3, y 3..4 {"n":0,"s":{"a":false,"b":130},"y":122}
        => 00 05 05 01 7a => 5: n 0..1, s 1..4, a 1..2, b 2..4, y 4..5 {"n":0,"s":{"a":true,"b":261},"y":122}
        # Bits read to the end of the stream end with its last byte, wherever they start.
        {id: s, type: to_end} => 00 ab cd => 3: n 0..1, s 1..3, g 1..2, h 1..3, h 1..2, h 2..3, h 2..3 {"n":0,"s":{"g":10,"h":[11,12,13]}}
        # Elements that end with a whole byte or not: 1 0000001, 0 001, 0 010.
        {id: p, type: pair, repeat: eos} => 00 81 82 => 3: n 0..1, p 1..3, p 1..2, f 1..2, a 1..2, p 2..3, f 2..3, a 2..3
            {"n":0,"p":[{"f":true,"a":1},{"f":true,"a":2}]}
        => 00 81 12 => 3: n 0..1, p 1..3, p 1..2, f 1..2, a 1..2, p 2..3, f 2..3, b 2..3, p 2..3, f 2..3, b 2..3
            {"n":0,"p":[{"f":true,"a":1},{"f":false,"b":1},{"f":false,"b":2}]}
        # Four bits are left, and a byte is asked for.
        => 00 81 1f => no match
        "#,
    );
}

/// An element of repeated bits that an expression names is found in the
/// bytes of the array, by its place.
#[test]
fn an_element_of_repeated_bits_is_found_by_its_place() {
    reads(
        "{meta: {id: t, $}, {id: z, type: u1, if: 'a[n] == 5'}]}",
        r#"
        bit-endian: be}, seq: [{id: n, type: u1}, {id: a, type: b4, repeat: expr, repeat-expr: 4
            => 01 15 5f 07 => 4: n 0..1, a 1..3, a 1..2, a 1..2, a 2..3, a 2..3, z 3..4 {"n":1,"a":[1,5,5,15],"z":7}
        => 03 15 5f 07 => 3: n 0..1, a 1..3, a 1..2, a 1..2, a 2..3, a 2..3 {"n":3,"a":[1,5,5,15]}
        # An element that is not there is no match, as Kaitai stops there.
        => 04 15 5f 07 => no match
        bit-endian: le}, seq: [{id: n, type: u1}, {id: a, type: b4, repeat: expr, repeat-expr: 4
            => 00 15 5f 07 => 4: n 0..1, a 1..3, a 1..2, a 1..2, a 2..3, a 2..3, z 3..4 {"n":0,"a":[5,1,15,5],"z":7}
        => 02 15 5f 07 => 3: n 0..1, a 1..3, a 1..2, a 1..2, a 2..3, a 2..3 {"n":2,"a":[5,1,15,5]}
        # The array starts inside a byte, and an element is over two bytes:
        # 1001 000101 110001, x is 9, then 5 and 49.
        bit-endian: be}, seq: [{id: n, type: u1}, {id: x, type: b4}, {id: a, type: b6, repeat: expr, repeat-expr: 2
            => 00 91 71 07 => 4: n 0..1, x 1..2, a 1..3, a 1..3, a 2..3, z 3..4 {"n":0,"x":9,"a":[5,49],"z":7}
        => 01 91 71 07 => 3: n 0..1, x 1..2, a 1..3, a 1..3, a 2..3 {"n":1,"x":9,"a":[5,49]}
        "#,
    );
    reads(
        "{meta: {id: t}, seq: [{id: a, $}]}",
        r#"
        # The last of bits read to the end: the round that finds no byte left changes nothing of it.
        type: b4, repeat: eos}, {id: z, type: u1, if: a.last == 5 => 15 => no match
        => 51 => 1: a 0..1, a 0..1, a 0..1 {"a":[5,1]}
        # One bit is a condition.
        type: b1, repeat: expr, repeat-expr: 2}, {id: z, type: u1, if: 'a[1]' => 40 07 => 2: a 0..1, a 0..1, a 0..1, z 1..2 {"a":[false,true],"z":7}
        => 80 07 => 1: a 0..1, a 0..1, a 0..1 {"a":[true,false]}
        "#,
    );
}

#[test]
fn bit_fields_are_numbers_like_any_other() {
    // The order of bits comes from the type, or from the nearest type
    // around it. A bit is a condition, a bit field chooses a type, counts,
    // is one of an enum, and is given to the type that needs it.
    let source = "
meta: {id: t, bit-endian: $}
seq:
  - {id: one, type: b1be}
  - {id: rest, type: b7be, enum: kinds, valid: {in-enum: true}}
  - {id: head, type: head}
  - {id: body, type: body(rest)}
types:
  head:
    seq:
      - {id: present, type: b1}
      - {id: kind, type: b3}
      - {id: count, type: b4}
      - {id: extra, type: u1, if: present}
      - {id: what, type: {switch-on: kind, cases: {1: u1, 2: u2be}}}
      - {id: items, type: u1, repeat: expr, repeat-expr: count, valid: {max: _parent.one.to_i + 1}}
  body: {params: [{id: n, type: b7}], seq: [{id: all, size: n}]}
enums: {kinds: {3: three, 5: five}}
";
    let data = |lowered: &Lowered, input: &[u8]| {
        let read = whole(lowered, input);
        read.split_once(" {")
            .map_or(read.clone(), |data| format!("{{{}", data.1))
    };
    held(
        source,
        r#"
        # one is 1 and rest is 3. head is 0x25: present, kind 2, count 2.
        le => 83 25 'EWW' 01 02 'abc' => {"one":true,"rest":{"name":"three","value":3},"head":{"present":true,"kind":2,"count":2,"extra":69,"what":22359,"items":[1,2]},"body":{"all":"616263"}}
        # rest is 5. head is 0x12: not present, kind 1, count 1.
        => 85 12 'W' 02 'abcde' => {"one":true,"rest":{"name":"five","value":5},"head":{"present":false,"kind":1,"count":1,"what":87,"items":[2]},"body":{"all":"6162636465"}}
        # An item above what the first bit allows, with the bit up and down, and a value outside the enum.
        => 85 12 'W' 03 'abcde' => no match
        => 05 12 'W' 02 'abcde' => no match
        => 05 12 'W' 01 'abcde' => {"one":false,"rest":{"name":"five","value":5},"head":{"present":false,"kind":1,"count":1,"what":87,"items":[1]},"body":{"all":"6162636465"}}
        => 84 12 'W' 02 'abcd' => no match
        # The same head read from the top: not present, kind 2, count 5.
        be => 83 25 'WW' 01 02 01 02 01 'abc' => {"one":true,"rest":{"name":"three","value":3},"head":{"present":false,"kind":2,"count":5,"what":22359,"items":[1,2,1,2,1]},"body":{"all":"616263"}}
        "#,
        data,
    );
}

#[test]
fn an_instance_that_is_bits_starts_a_byte() {
    reads(
        "
meta: {id: t}
seq: [{id: a, type: b4}]
instances: {low: {pos: 1, type: b12}, each: {pos: 0, type: b2, repeat: expr, repeat-expr: 3}}
",
        r#"ab cd ef => 1: a 0..1, low 1..3, each 0..1, each 0..1, each 0..1, each 0..1 {"a":10,"low":3294,"each":[2,2,2]}"#,
    );
}

#[test]
fn an_element_of_repeated_bits_has_the_name_of_its_enum() {
    reads(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: a, type: b4, enum: kinds, repeat: expr, repeat-expr: n}]
enums: {kinds: {1: one, 2: two}}
",
        r#"
        03 12 30 => 3: n 0..1, a 1..3, a 1..2, a 1..2, a 2..3 {"n":3,"a":[{"name":"one","value":1},{"name":"two","value":2},3]}
        05 12 30 => no match
        "#,
    );
}

/// A choice between bit fields of whole bytes, repeated to the end of the
/// stream: the entries of a colour table, wide as a header says.
#[test]
fn a_choice_of_bit_fields_of_whole_bytes_is_repeated_to_the_end() {
    reads(
        "
meta: {id: t, bit-endian: $}
seq: [{id: n, type: u1}, {id: e, type: {switch-on: n, cases: {1: b24, 2: b16, 3: b8}}, repeat: eos}]
",
        r#"
        be => 01 010203 040506 => 7: n 0..1, e 1..7, e 1..4, e 4..7 {"n":1,"e":[66051,263430]}
        le => 01 010203 040506 => 7: n 0..1, e 1..7, e 1..4, e 4..7 {"n":1,"e":[197121,394500]}
        be => 02 0102 0304 => 5: n 0..1, e 1..5, e 1..3, e 3..5 {"n":2,"e":[258,772]}
        => 03 07 08 => 3: n 0..1, e 1..3, e 1..2, e 2..3 {"n":3,"e":[7,8]}
        # An entry that is cut short is no entry.
        => 01 010203 0405 => no match
        # No type for the value: nothing is read, and there is no end to it on bytes that are left.
        => 04 => 1: n 0..1, e 1..1 {"n":4,"e":[]}
        => 04 01 => more than 262176 steps
        "#,
    );
}

#[test]
fn a_description_that_ends_inside_a_byte_leaves_it() {
    let source = |last: &str| format!("meta: {{id: t}}\nseq: [{{id: a, type: b4}}, {last}]\n");
    assert_eq!(refused(&source("{id: b, type: b61}")), ["lowered"]);
    reads(
        &source("{id: b, type: $}"),
        r#"
        b3 => ff => 1: a 0..1, b 0..1 {"a":15,"b":7}
        # Sixty-four bits that start inside a byte, above 2^63.
        b64, valid: 13140889679537268250 => bb 65 dd 18 a4 56 a6 61 a4 => 9: a 0..1, b 0..9 {"a":11,"b":13140889679537268250}
        => bb 65 dd 18 a4 56 a6 61 => no match
        b64, valid: 13140889679537268251 => bb 65 dd 18 a4 56 a6 61 a4 => no match
        "#,
    );
}
