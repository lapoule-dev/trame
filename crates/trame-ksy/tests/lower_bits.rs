//! Bit fields whose place in a byte depends on a value: under a condition,
//! repeated, in a choice of types, after a field that may not be read. The
//! plans are compared with a reader that takes one bit at a time, as the
//! streams of Kaitai do.

use trame_core::json::json;
use trame_core::lower::{Lowered, Unsupported, lower};
use trame_core::model::{Extent, Library, Size, What};
use trame_core::plan::build::{
    also, case, field, peek, seq, set, skip, slot, switch, switch_or, times,
};
use trame_core::plan::{self, Op};
use trame_core::prim::Prim;
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}\n{source}"))
}

/// What stands in the way of the plan of a library, as `at: construct`.
fn refusals(library: &Library) -> Vec<String> {
    match lower(library) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

fn refused(source: &str) -> Vec<String> {
    refusals(&library(source))
}

/// Where a plan stops in these bytes, the fields it finds as `field
/// start..end`, and the data they are.
fn read(lowered: &Lowered, input: &[u8]) -> String {
    let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
        return "no match".into();
    };
    let spans = parsed.spans.iter().map(|span| {
        let name = &lowered.fields[span.field as usize].name;
        format!("{name} {}..{}", span.start, span.end)
    });
    let spans: Vec<String> = spans.collect();
    let data = json(lowered, &parsed, input).unwrap();
    format!("{}: {} {data}", parsed.end, spans.join(", "))
}

fn reads(source: &str, input: &[u8]) -> String {
    read(&lowered(source), input)
}

/// What is read once.
#[derive(Clone, Copy, Debug, PartialEq)]
enum One {
    /// Bits, in the order the type says when it says one.
    Bits(usize, Option<bool>),
    Byte,
}

#[derive(Clone, Debug)]
enum Kind {
    One(One),
    /// The type for 0, for 1 and so on, and the one for anything else.
    Choice(Vec<One>, Option<One>),
}

#[derive(Clone, Copy, Debug, PartialEq)]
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

/// One field of a sequence written for the tests. What it depends on is in
/// a number of eight bytes at the start of the file, sixteen bits for each
/// field.
#[derive(Clone, Debug)]
struct Item {
    kind: Kind,
    cond: bool,
    repeated: Repeated,
}

fn plain(one: One) -> Item {
    Item {
        kind: Kind::One(one),
        cond: false,
        repeated: Repeated::No,
    }
}

/// The values a field depends on: whether its condition holds, how many
/// times it is read, which type is chosen.
fn given(head: u64, index: usize) -> (bool, usize, usize) {
    let own = head >> (16 * index);
    (
        own & 1 == 1,
        (own >> 1 & 15) as usize,
        (own >> 5 & 7) as usize,
    )
}

const HEAD: usize = 8;

/// The elements a field holds, each as its value and its bytes, and the
/// bytes of the field. Nothing for a field that is not read.
type Found = Option<(Vec<(u64, usize, usize)>, usize, usize)>;

/// What Kaitai reads, bit by bit. Nothing when it reads past the end.
///
/// Its streams keep the bits of a byte that is not finished, and drop them
/// when they read whole bytes. Its compiler adds nothing to that: a field
/// that is not read, under a condition or in a choice with no type for the
/// value, leaves the byte as it is, and the next bit field goes on in it.
fn bit_by_bit(items: &[Item], lowest_first: bool, input: &[u8]) -> Option<(Vec<Found>, usize)> {
    let head = u64::from_be_bytes(input[..HEAD].try_into().unwrap());
    let mut at = 8 * HEAD;
    let mut found = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let (holds, count, choice) = given(head, index);
        if item.cond && !holds {
            found.push(None);
            continue;
        }
        let one = match &item.kind {
            Kind::One(one) => Some(*one),
            Kind::Choice(cases, default) => cases.get(choice).copied().or(*default),
        };
        let mut elements = Vec::new();
        let mut start = at / 8;
        loop {
            let more = match item.repeated {
                Repeated::No => elements.is_empty(),
                Repeated::Fixed(count) => elements.len() < count,
                Repeated::Times => elements.len() < count,
                Repeated::Until => elements.len() < count + 1,
                Repeated::ToEnd => at < 8 * input.len(),
            };
            let (true, Some(one)) = (more, one) else {
                break;
            };
            let mut value = 0;
            let from = match one {
                One::Byte => {
                    at = at.next_multiple_of(8);
                    value = u64::from(*input.get(at / 8)?);
                    at += 8;
                    at - 8
                }
                One::Bits(width, order) => {
                    for index in 0..width {
                        let (byte, bit) = (*input.get((at + index) / 8)?, (at + index) % 8);
                        if order.unwrap_or(lowest_first) {
                            value |= u64::from(byte >> bit & 1) << index;
                        } else {
                            value = value << 1 | u64::from(byte >> (7 - bit) & 1);
                        }
                    }
                    at += width;
                    at - width
                }
            };
            if elements.is_empty() {
                start = from / 8;
            }
            elements.push((value, from / 8, at.div_ceil(8)));
        }
        let end = elements.last().map_or(start, |last| last.2);
        found.push(match (item.repeated, elements.is_empty()) {
            (Repeated::No, true) => None,
            _ => Some((elements, start, end)),
        });
    }
    Some((found, at.div_ceil(8)))
}

/// The same as [`read`] says it.
fn told(items: &[Item], head: &[u8], found: &[Found], end: usize) -> String {
    let mut spans = vec![format!("h 0..{HEAD}")];
    let head = u64::from_be_bytes(head[..HEAD].try_into().unwrap());
    let mut data = vec![format!("\"h\":{head}")];
    for (index, (item, found)) in items.iter().zip(found).enumerate() {
        let Some((elements, start, end)) = found else {
            continue;
        };
        let one = match &item.kind {
            Kind::One(one) => Some(*one),
            Kind::Choice(cases, default) => cases.get(given(head, index).2).copied().or(*default),
        };
        let values = elements.iter().map(|(value, ..)| match one {
            Some(One::Bits(1, _)) => (*value == 1).to_string(),
            _ => value.to_string(),
        });
        let mut values = values.collect::<Vec<_>>().join(",");
        if item.repeated != Repeated::No {
            spans.push(format!("f{index} {start}..{end}"));
            values = format!("[{values}]");
        }
        let each = elements.iter();
        spans.extend(each.map(|(_, start, end)| format!("f{index} {start}..{end}")));
        data.push(format!("\"f{index}\":{values}"));
    }
    format!("{end}: {} {{{}}}", spans.join(", "), data.join(","))
}

/// The description of these fields. Those found with few elements are
/// checked: each must be the value it is in `found`.
fn described(items: &[Item], lowest_first: bool, found: &[Found]) -> String {
    let order = |lowest_first: bool| ["be", "le"][usize::from(lowest_first)];
    let named = |one: &One| match *one {
        One::Byte => "u1".to_string(),
        One::Bits(width, None) => format!("b{width}"),
        One::Bits(width, Some(said)) => format!("b{width}{}", order(said)),
    };
    let mut source = format!(
        "meta:\n  id: t\n  bit-endian: {}\nseq:\n  - id: h\n    type: u8be\n",
        order(lowest_first)
    );
    for (index, item) in items.iter().enumerate() {
        let own = |shift: usize, mask: u64| format!("((h >> {}) & {mask})", 16 * index + shift);
        source += &format!("  - id: f{index}\n");
        match &item.kind {
            Kind::One(one) => source += &format!("    type: {}\n", named(one)),
            Kind::Choice(cases, default) => {
                let on = own(5, 7);
                source += &format!("    type:\n      switch-on: {on}\n      cases:\n");
                for (key, one) in cases.iter().enumerate() {
                    source += &format!("        {key}: {}\n", named(one));
                }
                if let Some(one) = default {
                    source += &format!("        _: {}\n", named(one));
                }
            }
        }
        if item.cond {
            source += &format!("    if: {} == 1\n", own(0, 1));
        }
        let count = own(1, 15);
        source += &match item.repeated {
            Repeated::No => String::new(),
            Repeated::Fixed(count) => format!("    repeat: expr\n    repeat-expr: {count}\n"),
            Repeated::Times => format!("    repeat: expr\n    repeat-expr: {count}\n"),
            Repeated::Until => format!("    repeat: until\n    repeat-until: _index == {count}\n"),
            Repeated::ToEnd => "    repeat: eos\n".into(),
        };
        // A value of 64 bits is compared as the signed number it is in a
        // slot.
        let elements = found.get(index).cloned().flatten().map(|found| found.0);
        let values: Vec<i64> = elements.iter().flatten().map(|one| one.0 as i64).collect();
        match values[..] {
            [] => {}
            [one] => source += &format!("    valid: {one}\n"),
            _ if values.len() <= 3 => {
                let is = |(at, value)| format!("(_index == {at} and _ == {value})");
                let is: Vec<String> = values.iter().enumerate().map(is).collect();
                source += &format!("    valid:\n      expr: {}\n", is.join(" or "));
            }
            _ => {}
        }
    }
    source
}

struct Drawn(u64);

impl Drawn {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 16
    }

    fn below(&mut self, bound: usize) -> usize {
        self.next() as usize % bound
    }

    fn of<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }

    fn input(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| self.next() as u8).collect()
    }
}

/// Compares the plan of these fields with the reader, on an input that is
/// also cut short. Gives what is refused, if anything.
fn compared(items: &[Item], lowest_first: bool, input: &[u8]) -> Result<bool, Vec<String>> {
    let expected = bit_by_bit(items, lowest_first, input);
    let found = expected.clone().map_or(Vec::new(), |found| found.0);
    let source = described(items, lowest_first, &found);
    let lowered = match lower(&library(&source)) {
        Ok(lowered) => lowered,
        Err(refused) => {
            return Err(refused.into_iter().map(|one| one.construct).collect());
        }
    };
    let to_end = items.iter().any(|item| item.repeated == Repeated::ToEnd);
    let Some((found, end)) = expected else {
        assert_eq!(read(&lowered, input), "no match", "{source}{input:02x?}");
        return Ok(false);
    };
    let told = told(items, input, &found, end);
    assert_eq!(read(&lowered, input), told, "{source}{input:02x?}");
    // It does not read past the last byte it needs, and needs that one.
    assert_eq!(read(&lowered, &input[..end]), told, "{source}{input:02x?}");
    if !to_end && end > HEAD {
        let short = read(&lowered, &input[..end - 1]);
        assert_eq!(short, "no match", "{source}{input:02x?}");
    }
    // The numbers in the slots are the values: any other is refused.
    for index in 0..found.len() {
        let mut other = found.clone();
        let Some((elements, ..)) = &mut other[index] else {
            continue;
        };
        if !(1..=3).contains(&elements.len()) {
            continue;
        }
        elements.last_mut().unwrap().0 ^= 1;
        let source = described(items, lowest_first, &other);
        let read = reads(&source, input);
        assert_eq!(read, "no match", "{source}{input:02x?}");
    }
    Ok(true)
}

const BITS: fn(usize) -> One = |width| One::Bits(width, None);

/// Every place in a byte, every width up to one more than a byte, each way
/// of being there or not, and what may follow.
#[test]
fn a_bit_field_is_read_from_any_place_that_a_value_decides() {
    let mut drawn = Drawn(0x2545_f491_4f6c_dd1d);
    let repeated = [
        Repeated::No,
        Repeated::Fixed(0),
        Repeated::Fixed(1),
        Repeated::Fixed(5),
        Repeated::Fixed(8),
        Repeated::Fixed(11),
        Repeated::Times,
        Repeated::Until,
        Repeated::ToEnd,
    ];
    let mut matched = 0;
    for first in 0..8 {
        for width in 1..=9 {
            for repeated in repeated {
                for cond in [false, true] {
                    for next in [Some(BITS(3)), Some(One::Byte), None] {
                        let mut items = Vec::new();
                        items.extend((first > 0).then(|| plain(BITS(first))));
                        items.push(Item {
                            kind: Kind::One(BITS(width)),
                            cond,
                            repeated,
                        });
                        items.extend(next.map(plain));
                        for lowest_first in [false, true] {
                            // The end is where the elements end only by
                            // chance.
                            let len = match repeated {
                                Repeated::ToEnd => HEAD + 1 + drawn.below(9),
                                _ => HEAD + 24,
                            };
                            let input = drawn.input(len);
                            matched += usize::from(
                                compared(&items, lowest_first, &input)
                                    .unwrap_or_else(|refused| panic!("{refused:?} {items:?}")),
                            );
                        }
                    }
                }
            }
        }
    }
    assert!(matched > 6000, "{matched}");
}

/// What the lowering may refuse of the layouts drawn, and nothing else.
const REFUSED: [&str; 3] = [
    "bits/two orders in one byte",
    "bits/that end inside a byte before a repeated field that may read nothing",
    "bits/in a repeated choice that starts inside a byte",
];

#[test]
fn any_sequence_of_bit_fields_is_read_as_one_bit_at_a_time() {
    let mut drawn = Drawn(0x9e37_79b9_7f4a_7c15);
    let one = |drawn: &mut Drawn| match drawn.below(12) {
        0 | 1 => One::Byte,
        2 => One::Bits(1 + drawn.below(57), None),
        3 => One::Bits(8 * (1 + drawn.below(8)), None),
        4 => One::Bits(1 + drawn.below(12), Some(drawn.below(2) == 1)),
        _ => One::Bits(1 + drawn.below(12), None),
    };
    let (mut matched, mut unmatched, mut stopped) = (0, 0, 0);
    let mut met = std::collections::BTreeSet::new();
    for _ in 0..6_000 {
        let mut items = Vec::new();
        for _ in 0..1 + drawn.below(4) {
            let repeated = match drawn.below(12) {
                0 => Repeated::Fixed(drawn.below(12)),
                1 | 2 => Repeated::Times,
                3 | 4 => Repeated::Until,
                5 => Repeated::ToEnd,
                _ => Repeated::No,
            };
            let kind = match drawn.below(3) {
                0 => {
                    let cases = (0..1 + drawn.below(4)).map(|_| one(&mut drawn)).collect();
                    let default = (drawn.below(3) == 0).then(|| one(&mut drawn));
                    // An element that reads nothing is no match for a plan.
                    let default = match repeated {
                        Repeated::No => default,
                        _ => default.or(Some(BITS(2))),
                    };
                    Kind::Choice(cases, default)
                }
                _ => Kind::One(one(&mut drawn)),
            };
            items.push(Item {
                kind,
                cond: drawn.below(3) == 0,
                repeated,
            });
        }
        let len = HEAD + drawn.of(&[2, 5, 12, 60, 200]);
        let input = drawn.input(len);
        match compared(&items, drawn.below(2) == 1, &input) {
            Ok(true) => matched += 1,
            Ok(false) => unmatched += 1,
            Err(refused) => {
                stopped += 1;
                for construct in refused {
                    assert!(REFUSED.contains(&&*construct), "{construct}: {items:?}");
                    met.insert(construct);
                }
            }
        }
    }
    let counts = format!("{matched} {unmatched} {stopped} {met:?}");
    assert!(matched > 2000 && unmatched > 500, "{counts}");
    assert!(stopped < 2000, "{counts}");
}

#[test]
fn a_count_of_bits_is_kept_where_a_value_decides_it() {
    let source = "
meta:
  id: t
seq:
  - id: flag
    type: b1
  - id: maybe
    type: b4
    if: flag
  - id: rest
    type: b3
  - id: byte
    type: u1
";
    // The slot 1 says how many bits are taken. The last bit field is
    // written for each count that may be, as a field of its own.
    let expected = Op::Seq(vec![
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
        field(
            4,
            Op::Prim {
                prim: Prim::U8,
                into: None,
            },
        ),
    ]);
    let found = lowered(source);
    assert_eq!(found.plan.rules[0].body, expected);
    assert_eq!(
        read(&found, b"\xd5a"),
        "2: flag 0..1, maybe 0..1, rest 0..1, byte 1..2 \
         {\"flag\":true,\"maybe\":10,\"rest\":5,\"byte\":97}"
    );
    assert_eq!(
        read(&found, b"\x55a"),
        "2: flag 0..1, rest 0..1, byte 1..2 {\"flag\":false,\"rest\":5,\"byte\":97}"
    );

    // Where every way leads to the same count, no slot says it.
    let source = "
meta:
  id: t
seq:
  - id: a
    type: b8
    repeat: expr
    repeat-expr: 3
  - id: b
    type: b2
    repeat: expr
    repeat-expr: 6
  - id: c
    type: b4
";
    let found = lowered(source).plan;
    assert_eq!(found.rules[0].slots, 0);
    let two = |id| also(field(id, skip(1)));
    let expected = Op::Seq(vec![
        field(0, times(3, seq([field(1, skip(1))]))),
        also(field(
            2,
            seq([
                times(1, seq([two(3), two(4), two(5), field(6, skip(1))])),
                two(3),
                two(4),
                skip(1),
            ]),
        )),
        skip(1),
        field(7, skip(1)),
    ]);
    assert_eq!(found.rules[0].body, expected);
}

/// A byte that is not finished is not the end of a stream, and the position
/// is already after it.
#[test]
fn a_stream_is_past_the_byte_that_bits_are_taken_from() {
    let of = |seq: &str| format!("meta:\n  id: t\nseq:\n{seq}");
    let maybe = |first: &str, cond: &str| {
        let seq =
            format!("  - id: a\n    type: {first}\n  - id: b\n    type: b4\n    if: {cond}\n");
        reads(&of(&seq), b"\x12")
    };
    let (both, one) = ("1: a 0..1, b 0..1 {\"a\":1,\"b\":2}", "1: a 0..1 {\"a\":1}");
    assert_eq!(maybe("b4", "not _io.eof"), both);
    assert_eq!(maybe("b4", "_io.eof"), one);
    assert_eq!(maybe("b4", "_io.pos == 1"), both);
    assert_eq!(maybe("b4", "_io.pos == 0"), one);
    assert_eq!(maybe("b4", "_io.size - _io.pos == 0"), both);
    assert_eq!(maybe("b4", "_io.size == 1"), both);
    let whole = "1: a 0..1 {\"a\":18}";
    assert_eq!(maybe("b8", "not _io.eof"), whole);
    assert_eq!(maybe("b8", "_io.pos == 0"), whole);

    // The same where the count is in the slot, and for what is checked of
    // a field once it is read, whatever follows.
    let checked = |then: &str, holds: &str| {
        let seq = format!(
            "  - id: n\n    type: u1\n  - id: a\n    type: b4\n    if: n == 1\n  - id: b\n    \
             type: b4\n    valid:\n      expr: {holds}\n{then}"
        );
        let source = of(&seq);
        [b"\0a", b"\x01a"].map(|input| reads(&source, input) != "no match")
    };
    let follows = "  - id: c\n    type: b8\n    if: false\n";
    for then in ["", follows] {
        assert_eq!(checked(then, "_io.pos == 2"), [true, true], "{then}");
        assert_eq!(checked(then, "_io.eof"), [false, true], "{then}");
        assert_eq!(checked(then, "_io.size - _io.pos == 0"), [true, true]);
    }
    // And after a choice of types.
    for then in ["", follows] {
        let seq = format!(
            "  - id: n\n    type: u1\n  - id: a\n    type:\n      switch-on: n\n      cases:\n        \
             0: b4\n        1: u1\n    valid:\n      expr: _io.eof and _io.pos == 2\n{then}"
        );
        let read = [b"\0a", b"\x01a"].map(|input| reads(&of(&seq), input) != "no match");
        assert_eq!(read, [false, true], "{then}");
    }
}

#[test]
fn bits_are_repeated_up_to_a_value_or_to_the_end_of_the_stream() {
    let until = |ty: &str, ended: &str| {
        format!(
            "meta:\n  id: t\nseq:\n  - id: a\n    type: {ty}\n    repeat: until\n    \
             repeat-until: {ended}\n  - id: rest\n    size-eos: true\n"
        )
    };
    // The last element is the first that is 0: the third, inside a byte.
    assert_eq!(
        reads(&until("b3", "_ == 0"), &[0b1011_1100, 0b0111_1111, 7]),
        "3: a 0..2, a 0..1, a 0..1, a 0..2, rest 2..3 {\"a\":[5,7,0],\"rest\":\"07\"}"
    );
    // The ninth, in the second round.
    assert_eq!(
        reads(&until("b1", "not _"), &[0xff, 0x7f]),
        "2: a 0..2, a 0..1, a 0..1, a 0..1, a 0..1, a 0..1, a 0..1, a 0..1, a 0..1, a 1..2, \
         rest 2..2 {\"a\":[true,true,true,true,true,true,true,true,false],\"rest\":\"\"}"
    );
    assert_eq!(reads(&until("b1", "not _"), &[0xff, 0xff]), "no match");
    // Eight of three bits come to the end of three bytes. Two bytes have no
    // element that ends with them.
    let found = reads(&until("b3", "_io.eof"), &[0o123 >> 1, 0xff, 0]);
    assert!(found.starts_with("3: a 0..3, "), "{found}");
    assert_eq!(found.matches("a ").count(), 9, "{found}");
    assert_eq!(reads(&until("b3", "_io.eof"), &[0, 0]), "no match");
}

#[test]
fn bit_fields_of_a_type_share_the_slots_they_need() {
    // One for the number of the field, one for how many elements a field
    // has, one for where it stopped, one for whether the last element is
    // read, one for how many bits are taken, one for each value that ends
    // a repetition, and one that counts the rounds of each in turn.
    let one = |index: usize| {
        format!(
            "  - id: a{index}\n    type: b3\n    if: n == 1\n    repeat: until\n    \
             repeat-until: _index == 1\n  - id: b{index}\n    type: b3\n    if: n == 1\n    \
             repeat: expr\n    repeat-expr: n\n"
        )
    };
    let fields: String = (0..5).map(one).collect();
    let source = format!(
        "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n{fields}  - id: last\n    type: b1\n"
    );
    let found = lowered(&source);
    assert_eq!(found.plan.rules[0].slots, 11);
    let read = read(&found, b"\x01abcdef");
    assert!(read.starts_with("7: n 0..1, a0 1..2, "), "{read}");
}

#[test]
fn a_structure_is_read_after_bits_that_a_value_decides() {
    // The first type has its bytes to itself, so it may end anywhere in
    // them. In the second, eight bits go on from the first bit, as the
    // streams of Kaitai read them, and end inside the third byte: the byte
    // that follows the type drops what is left of it.
    let source = "
meta:
  id: t
  bit-endian: le
seq:
  - id: some
    type: some
    size: 1
  - id: flags
    type: flags
  - id: byte
    type: u1
types:
  some:
    seq:
      - id: a
        type: b3
      - id: b
        type: b2
        if: a == 1
  flags:
    seq:
      - id: long
        type: b1
      - id: length
        type:
          switch-on: long.to_i
          cases:
            0: b8
            1: u2le
";
    assert_eq!(
        reads(source, b"\x11\x04\x05z"),
        "4: some 0..1, a 0..1, b 0..1, flags 1..3, long 1..2, length 1..3, byte 3..4 \
         {\"some\":{\"a\":1,\"b\":2},\"flags\":{\"long\":false,\"length\":130},\"byte\":122}"
    );
    assert_eq!(
        reads(source, b"\x12\x05\x05\x01z"),
        "5: some 0..1, a 0..1, flags 1..4, long 1..2, length 2..4, byte 4..5 \
         {\"some\":{\"a\":2},\"flags\":{\"long\":true,\"length\":261},\"byte\":122}"
    );
}

#[test]
fn what_is_not_lowered_of_bit_fields_is_refused_by_name() {
    let of = |seq: &str| format!("meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n{seq}");
    let choice =
        "  - id: x\n    type:\n      switch-on: n\n      cases:\n        1: b4\n        2: u1\n";
    let on_index = choice.replace("switch-on: n", "switch-on: _index");
    let half =
        "types:\n  half:\n    seq:\n      - id: h\n        type: b4\n        if: _root.n == 1\n";
    let whole =
        "types:\n  half:\n    seq:\n      - id: h\n        type: b8\n        if: _root.n == 1\n";
    let y = |lines: &str| format!("  - id: y\n{lines}");
    let repeated = "    repeat: expr\n    repeat-expr: n\n";
    const EACH: &str = "t/x: bits/in a choice that each element makes";
    const NOTHING: &str =
        "t/y: bits/that end inside a byte before a repeated field that may read nothing";
    const SHARED: &str = "t/y: bits/that end inside a byte of a shared stream";
    const INTO: &str = "t/y: bits/that go on in another structure";
    const AGAIN: &str = "t/z: bits/element read again from a place that a value decides";
    const LOWERED: &str = "lowered";
    let nibble = "  - id: x\n    type: b4\n";
    let maybe = "  - id: x\n    type: b4\n    if: n == 1\n";
    let bytes = choice.replace("x\n", "y\n").replace("b4", "u2be");
    let third = "  - id: z\n    type: u1\n    if: y[1] == 3\n";
    let cases = [
        // A choice made once for all the elements, or for each.
        (format!("{choice}{repeated}"), LOWERED),
        (format!("{on_index}{repeated}"), EACH),
        (
            format!("{choice}{repeated}").replace("on: n", "on: _io.pos"),
            EACH,
        ),
        (
            format!("{choice}{repeated}").replace("on: n", "on: 6 / n"),
            EACH,
        ),
        // Whole bytes only: each element may choose.
        (
            format!("{on_index}{repeated}").replace("b4", "b16"),
            LOWERED,
        ),
        // After a choice of types, the byte goes on, and what reads whole
        // bytes passes it when it is read.
        (format!("{choice}{}", y("    type: b4\n")), LOWERED),
        (format!("{choice}{}", y("    type: u1\n")), LOWERED),
        (
            format!("{choice}{}", y("    type: u1\n    if: n == 1\n")),
            LOWERED,
        ),
        (
            format!("{choice}{}", y(&format!("    type: u1\n{repeated}"))),
            LOWERED,
        ),
        (
            format!(
                "{choice}{}",
                y(&format!("    type: half\n    size: 1\n{half}"))
            ),
            LOWERED,
        ),
        (
            format!("{choice}{}{repeated}", choice.replace("x\n", "y\n")),
            "t/y: bits/in a repeated choice that starts inside a byte",
        ),
        // What is repeated and may read nothing does not say, from round to
        // round, whether the byte was passed.
        (format!("{nibble}{bytes}{repeated}"), NOTHING),
        (format!("{nibble}{bytes}"), LOWERED),
        (
            format!(
                "{nibble}{}",
                y(&format!("    type: half\n{repeated}{whole}"))
            ),
            NOTHING,
        ),
        // A structure of the same stream that may start with bits: no
        // match where a byte is unfinished, and refused where one always
        // is.
        (
            format!("{choice}{}", y(&format!("    type: half\n{whole}"))),
            LOWERED,
        ),
        (
            format!(
                "{choice}{}{whole}",
                choice.replace("x\n", "y\n").replace("u1", "half")
            ),
            LOWERED,
        ),
        (
            format!("{nibble}{}", y(&format!("    type: half\n{whole}"))),
            INTO,
        ),
        // A structure that may end inside a byte: no match where it does,
        // and refused where it always does, unless what follows reads
        // from a whole byte whatever happens.
        (y(&format!("    type: half\n{half}")), LOWERED),
        (y(&format!("    type: half\n    size: 1\n{half}")), LOWERED),
        (y(&format!("    type: half\n{whole}")), LOWERED),
        (
            y(&format!(
                "    type: half\n{}",
                half.replace("if: _root.n == 1", "repeat: eos")
            )),
            LOWERED,
        ),
        (
            y(&format!(
                "    type: half\n{}",
                half.replace("if: _root.n == 1", "repeat: expr\n        repeat-expr: 3")
            )),
            SHARED,
        ),
        (
            y(&format!(
                "    type: half\n  - id: z\n    type: u1\n{}",
                half.replace("if: _root.n == 1", "repeat: expr\n        repeat-expr: 3")
            )),
            LOWERED,
        ),
        (
            y(&format!(
                "    type: half\n  - id: z\n    type: u1\n    if: n == 1\n{}",
                half.replace("if: _root.n == 1", "repeat: expr\n        repeat-expr: 3")
            )),
            SHARED,
        ),
        (
            y(&format!(
                "    type: half\n{}",
                half.replace("if: _root.n == 1", "repeat: expr\n        repeat-expr: 4")
            )),
            LOWERED,
        ),
        // Two orders, where the first may have left a byte unfinished.
        (
            format!("{maybe}{}", y("    type: b4le\n")),
            "t/y: bits/two orders in one byte",
        ),
        (
            format!(
                "  - id: x\n    type: b8\n    if: n == 1\n{}",
                y("    type: b4le\n")
            ),
            LOWERED,
        ),
        (
            format!("{}{}", choice.replace("u1", "b4le"), y("    type: b4\n")),
            "t/y: bits/two orders in one byte",
        ),
        // Nine bytes, where the first may start inside a byte.
        (format!("{maybe}{}", y("    type: b61\n")), LOWERED),
        // An element of repeated bits is found by its place, counted from
        // where the first one starts.
        (
            format!(
                "{nibble}{}{third}",
                y("    type: b4\n    repeat: expr\n    repeat-expr: 3\n")
            ),
            LOWERED,
        ),
        (
            format!(
                "{maybe}{}{third}",
                y("    type: b4\n    repeat: expr\n    repeat-expr: 3\n")
            ),
            AGAIN,
        ),
        (
            format!("{}{repeated}{third}", choice.replace("x\n", "y\n")),
            AGAIN,
        ),
        (
            format!(
                "{}{repeated}{third}",
                choice.replace("x\n", "y\n").replace("b4", "b16")
            ),
            LOWERED,
        ),
        // Kaitai goes to an instance when it is first named, and its
        // stream forgets the byte it had not finished.
        (
            format!(
                "{nibble}{}instances:\n  far:\n    pos: 0\n    type: u1\n",
                y("    type: b4\n    if: far == 1\n")
            ),
            "t/y: bits/before an instance that an expression needs",
        ),
        (
            format!(
                "{}instances:\n  far:\n    pos: 0\n    type: u1\n",
                y("    type: b4\n    if: far == 1\n")
            ),
            LOWERED,
        ),
        (
            format!("{choice}{repeated}    valid: 1\n").replace("u1", "half") + half,
            "t/x: valid/on a structure",
        ),
    ];
    for (seq, expected) in &cases {
        // A choice that has the type `half` is refused for it too.
        let found = refused(&of(seq));
        assert!(found.contains(&expected.to_string()), "{found:?}\n{seq}");
        assert!(
            found.len() == 1 || expected.contains("valid"),
            "{found:?}\n{seq}"
        );
    }

    // What no description says, but a model can.
    let mut nested = library(&of(choice));
    let inner = nested.roots[0].seq[1].what.clone();
    let What::Switch(outer) = &mut nested.roots[0].seq[1].what else {
        panic!("a choice of types");
    };
    outer.cases[1].1 = inner;
    assert_eq!(refusals(&nested), ["t/x: bits/in a choice inside another"]);
    let mut sized = library(&of(&format!("{choice}{repeated}")));
    sized.roots[0].seq[1].extent = Some(Extent::Sized {
        size: Size::ToEnd,
        terminator: None,
        pad_right: None,
    });
    assert_eq!(refusals(&sized), ["t/x: bits/with a size"]);
}

#[test]
fn a_repeated_bit_field_has_the_names_of_its_enum_at_every_place() {
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: a
    type: b4
    enum: kinds
    repeat: expr
    repeat-expr: n
enums:
  kinds:
    1: one
    2: two
";
    assert_eq!(
        reads(source, b"\x03\x12\x10"),
        "3: n 0..1, a 1..3, a 1..2, a 1..2, a 2..3 {\"n\":3,\"a\":[\
         {\"name\":\"one\",\"value\":1},{\"name\":\"two\",\"value\":2},\
         {\"name\":\"one\",\"value\":1}]}"
    );
    assert_eq!(reads(source, b"\x05\x12\x10"), "no match");
}

/// What is read from whole bytes drops the bits left of a byte, as the
/// streams of Kaitai do, and only when it is read.
#[test]
fn whole_bytes_drop_the_bits_left_only_when_they_are_read() {
    let of = |seq: &str| format!("meta:\n  id: t\nseq:\n{seq}");
    let nibble = |id: &str| format!("  - id: {id}\n    type: b4\n");
    let (a, c) = (nibble("a"), nibble("c"));
    // A byte under a condition, between two fields of four bits.
    let source = of(&format!("{a}  - id: b\n    type: u1\n    if: a == 1\n{c}"));
    assert_eq!(
        reads(&source, b"\x1f\x41\x23"),
        "3: a 0..1, b 1..2, c 2..3 {\"a\":1,\"b\":65,\"c\":2}"
    );
    assert_eq!(
        reads(&source, b"\x2f\x41"),
        "1: a 0..1, c 0..1 {\"a\":2,\"c\":15}"
    );
    // A choice of types that has no type for the value reads nothing.
    let choice = "  - id: x\n    type:\n      switch-on: n\n      cases:\n        1: u1\n";
    let source = of(&format!("  - id: n\n    type: u1\n{a}{choice}{c}"));
    assert_eq!(
        reads(&source, b"\x01\xab\x07\xc5"),
        "4: n 0..1, a 1..2, x 2..3, c 3..4 {\"n\":1,\"a\":10,\"x\":7,\"c\":12}"
    );
    assert_eq!(
        reads(&source, b"\0\xab"),
        "2: n 0..1, a 1..2, c 1..2 {\"n\":0,\"a\":10,\"c\":11}"
    );
    // Bytes that are none are read all the same.
    let source = of(&format!("{a}  - id: pad\n    size: 0\n{c}"));
    assert_eq!(
        reads(&source, b"\xab\xcd"),
        "2: a 0..1, pad 1..1, c 1..2 {\"a\":10,\"pad\":\"\",\"c\":12}"
    );
    // What a field is told of its stream before it reads is told after
    // the byte is passed.
    let rest = "  - id: b\n    size: _io.size - _io.pos\n    if: n == 1\n";
    let source = of(&format!("  - id: n\n    type: u1\n{a}{rest}"));
    assert_eq!(
        reads(&source, b"\x01\xab\x01\x02"),
        "4: n 0..1, a 1..2, b 2..4 {\"n\":1,\"a\":10,\"b\":\"0102\"}"
    );
    assert_eq!(
        reads(&source, b"\0\xab"),
        "2: n 0..1, a 1..2 {\"n\":0,\"a\":10}"
    );
    // A repeated field with no element is not.
    let times = "  - id: r\n    type: u1\n    repeat: expr\n    repeat-expr: n\n";
    let source = of(&format!("  - id: n\n    type: u1\n{a}{times}{c}"));
    assert_eq!(
        reads(&source, b"\0\xab"),
        "2: n 0..1, a 1..2, r 1..1, c 1..2 {\"n\":0,\"a\":10,\"r\":[],\"c\":11}"
    );
    assert_eq!(
        reads(&source, b"\x02\xab\x01\x02\xc0"),
        "5: n 0..1, a 1..2, r 2..4, r 2..3, r 3..4, c 4..5 \
         {\"n\":2,\"a\":10,\"r\":[1,2],\"c\":12}"
    );
    // The same with nothing after it: the byte is passed either way.
    let source = of(&format!("  - id: n\n    type: u1\n{a}{times}"));
    assert_eq!(
        reads(&source, b"\0\xab"),
        "2: n 0..1, a 1..2, r 1..1 {\"n\":0,\"a\":10,\"r\":[]}"
    );
    // A stream is not at its end while a byte is unfinished: a field
    // read to the end has one more element, which must be there.
    let to_end = "  - id: r\n    type: u1\n    repeat: eos\n";
    let source = of(&format!("{a}{to_end}"));
    assert_eq!(reads(&source, b"\xab"), "no match");
    assert_eq!(
        reads(&source, b"\xab\x07"),
        "2: a 0..1, r 1..2, r 1..2 {\"a\":10,\"r\":[7]}"
    );
    let source = of(&format!("  - id: a\n    type: b8\n{to_end}"));
    assert_eq!(
        reads(&source, b"\xab"),
        "1: a 0..1, r 1..1 {\"a\":171,\"r\":[]}"
    );
    // Bits read to the end from a place where none of them ends a byte:
    // Kaitai reads past the end whatever the stream holds.
    let source = of("  - id: a\n    type: b1\n  - id: r\n    type: b2\n    repeat: eos\n");
    for len in 1..4 {
        assert_eq!(reads(&source, &b"\xab\xcd\xef"[..len]), "no match");
    }
    // The last field of a type leaves its byte unfinished: what is checked
    // of it is told that the stream is not at its end.
    let source = of("  - id: a\n    type: b4\n    valid:\n      expr: not _io.eof\n");
    assert_eq!(reads(&source, b"\xab"), "1: a 0..1 {\"a\":10}");
    let source = of("  - id: a\n    type: b8\n    valid:\n      expr: not _io.eof\n");
    assert_eq!(reads(&source, b"\xab"), "no match");
    assert_eq!(reads(&source, b"\xab\xcd"), "1: a 0..1 {\"a\":171}");
    // The same of a choice of types, whose count a value decides, before
    // bytes that are none: they drop the bits once the choice is checked.
    let source = of(
        "  - id: n\n    type: u1\n  - id: x\n    type:\n      switch-on: n\n      cases:\n        \
         1: b4\n        2: u1\n    valid:\n      expr: not _io.eof\n  - id: pad\n    size: 0\n",
    );
    assert_eq!(
        reads(&source, b"\x01\xab"),
        "2: n 0..1, x 1..2, pad 2..2 {\"n\":1,\"x\":10,\"pad\":\"\"}"
    );
    assert_eq!(reads(&source, b"\x02\xab"), "no match");
    assert_eq!(
        reads(&source, b"\x02\xab\xcd"),
        "2: n 0..1, x 1..2, pad 2..2 {\"n\":2,\"x\":171,\"pad\":\"\"}"
    );
}

/// A field of 64 bits that does not start a byte takes nine bytes: its
/// number is found in the data and in the slot that is checked.
#[test]
fn a_bit_field_reaches_into_a_ninth_byte() {
    let input = [0xb6, 0x5d, 0xd1, 0x8a, 0x45, 0x6a, 0x66, 0x1a, 0x47];
    let of = |order: &str, widths: [usize; 3], valid: i64| {
        let [a, b, c] = widths;
        format!(
            "meta:\n  id: t\n  bit-endian: {order}\nseq:\n  - id: a\n    type: b{a}\n  - id: b\n    \
             type: b{b}\n    valid: {valid}\n  - id: c\n    type: b{c}\n"
        )
    };
    let cases: [(&str, [usize; 3], i64, &str); 4] = [
        (
            "be",
            [1, 64, 7],
            7835035285364984884,
            "{\"a\":true,\"b\":7835035285364984884,\"c\":71}",
        ),
        // Above 2^63, the number of a slot is negative.
        (
            "le",
            [1, 64, 7],
            -8272209667092336933,
            "{\"a\":false,\"b\":10174534406617214683,\"c\":35}",
        ),
        (
            "be",
            [7, 61, 4],
            422521034150142372,
            "{\"a\":91,\"b\":422521034150142372,\"c\":7}",
        ),
        (
            "le",
            [7, 61, 4],
            1023668228558529211,
            "{\"a\":54,\"b\":1023668228558529211,\"c\":4}",
        ),
    ];
    for (order, widths, valid, data) in cases {
        let expected = format!("9: a 0..1, b 0..9, c 8..9 {data}");
        assert_eq!(reads(&of(order, widths, valid), &input), expected);
        // Any other number is refused, and so is a file that is too short.
        for other in [valid ^ 1, valid ^ (1 << 40), valid ^ i64::MIN] {
            assert_eq!(reads(&of(order, widths, other), &input), "no match");
        }
        assert_eq!(reads(&of(order, widths, valid), &input[..8]), "no match");
    }
}

/// A structure read from the stream of the one that holds it: the bits left
/// of a byte are dropped by the first thing it reads from whole bytes.
/// Where bits would go on from one structure into another, there is no
/// match.
#[test]
fn structures_of_one_stream_start_and_end_with_a_whole_byte() {
    let of = |seq: &str, types: &str| format!("meta:\n  id: t\nseq:\n{seq}types:\n{types}");
    let n = "  - id: n\n    type: u1\n";
    let sub = |seq: &str| format!("  sub:\n    seq:\n{seq}");
    // The structure starts with a byte: the byte that was not finished is
    // passed.
    let source = of(
        "  - id: a\n    type: b4\n  - id: s\n    type: sub\n",
        &sub("      - id: x\n        type: u1\n"),
    );
    assert_eq!(
        reads(&source, b"\xab\x07"),
        "2: a 0..1, s 1..2, x 1..2 {\"a\":10,\"s\":{\"x\":7}}"
    );
    // It starts with bits: they would go on from the bits before.
    let source = of(
        &format!("{n}  - id: a\n    type: b4\n    if: n == 1\n  - id: s\n    type: sub\n"),
        &sub("      - id: h\n        type: b8\n"),
    );
    assert_eq!(
        reads(&source, b"\0\x2a"),
        "2: n 0..1, s 1..2, h 1..2 {\"n\":0,\"s\":{\"h\":42}}"
    );
    assert_eq!(reads(&source, b"\x01\xab\xcd"), "no match");
    // It may end inside a byte, and bits follow.
    let half = sub("      - id: h\n        type: b4\n        if: _root.n == 1\n");
    let source = of(
        &format!("{n}  - id: s\n    type: sub\n  - id: y\n    type: b4\n"),
        &half,
    );
    assert_eq!(
        reads(&source, b"\0\xab"),
        "2: n 0..1, s 1..1, y 1..2 {\"n\":0,\"s\":{},\"y\":10}"
    );
    assert_eq!(reads(&source, b"\x01\xab"), "no match");
    // A byte follows: it drops what is left.
    let source = of(
        &format!("{n}  - id: s\n    type: sub\n  - id: y\n    type: u1\n"),
        &half,
    );
    assert_eq!(
        reads(&source, b"\x01\xab\x07"),
        "3: n 0..1, s 1..2, h 1..2, y 2..3 {\"n\":1,\"s\":{\"h\":10},\"y\":7}"
    );
    // Bits read to the end of the stream end with its last byte, wherever
    // they start.
    let to_end = sub(
        "      - id: g\n        type: b4\n      - id: h\n        type: b4\n        repeat: eos\n",
    );
    let source = of("  - id: s\n    type: sub\n", &to_end);
    assert_eq!(
        reads(&source, b"\xab\xcd"),
        "2: s 0..2, g 0..1, h 0..2, h 0..1, h 1..2, h 1..2 {\"s\":{\"g\":10,\"h\":[11,12,13]}}"
    );
    // Each element of a repeated field ends with a whole byte.
    let pair = sub(
        "      - id: f\n        type: b1\n      - id: a\n        type: b7\n        if: f\n      \
         - id: b\n        type: b3\n        if: not f\n",
    );
    let source = of("  - id: p\n    type: sub\n    repeat: eos\n", &pair);
    assert_eq!(
        reads(&source, b"\x81\x82"),
        "2: p 0..2, p 0..1, f 0..1, a 0..1, p 1..2, f 1..2, a 1..2 \
         {\"p\":[{\"f\":true,\"a\":1},{\"f\":true,\"a\":2}]}"
    );
    assert_eq!(reads(&source, b"\x81\x01"), "no match");
}

/// An element of repeated bits that an expression names is found in the
/// bytes of the array, by its place.
#[test]
fn an_element_of_repeated_bits_is_found_by_its_place() {
    let of = |order: &str, seq: &str| format!("meta:\n  id: t\n  bit-endian: {order}\nseq:\n{seq}");
    let n = "  - id: n\n    type: u1\n";
    let z = "  - id: z\n    type: u1\n    if: a[n] == 5\n";
    let four = format!("{n}  - id: a\n    type: b4\n    repeat: expr\n    repeat-expr: 4\n{z}");
    let spans = "n 0..1, a 1..3, a 1..2, a 1..2, a 2..3, a 2..3";
    assert_eq!(
        reads(&of("be", &four), b"\x01\x15\x5f\x07"),
        format!("4: {spans}, z 3..4 {{\"n\":1,\"a\":[1,5,5,15],\"z\":7}}")
    );
    assert_eq!(
        reads(&of("be", &four), b"\x03\x15\x5f\x07"),
        format!("3: {spans} {{\"n\":3,\"a\":[1,5,5,15]}}")
    );
    assert_eq!(
        reads(&of("le", &four), b"\0\x15\x5f\x07"),
        format!("4: {spans}, z 3..4 {{\"n\":0,\"a\":[5,1,15,5],\"z\":7}}")
    );
    assert_eq!(
        reads(&of("le", &four), b"\x02\x15\x5f\x07"),
        format!("3: {spans} {{\"n\":2,\"a\":[5,1,15,5]}}")
    );
    // An element that is not there is no match, as Kaitai stops there.
    assert_eq!(reads(&of("be", &four), b"\x04\x15\x5f\x07"), "no match");
    // The array starts inside a byte, and an element is over two bytes.
    let six = format!(
        "{n}  - id: x\n    type: b4\n  - id: a\n    type: b6\n    repeat: expr\n    \
         repeat-expr: 2\n{z}"
    );
    // 1001 000101 110001: x is 9, then 5 and 49.
    assert_eq!(
        reads(&of("be", &six), b"\0\x91\x71\x07"),
        "4: n 0..1, x 1..2, a 1..3, a 1..3, a 2..3, z 3..4 \
         {\"n\":0,\"x\":9,\"a\":[5,49],\"z\":7}"
    );
    assert_eq!(
        reads(&of("be", &six), b"\x01\x91\x71\x07"),
        "3: n 0..1, x 1..2, a 1..3, a 1..3, a 2..3 {\"n\":1,\"x\":9,\"a\":[5,49]}"
    );
    // The last of bits read to the end: the round that finds no byte
    // left changes nothing of it.
    let last = "  - id: a\n    type: b4\n    repeat: eos\n  - id: z\n    type: u1\n    \
                if: a.last == 5\n";
    assert_eq!(reads(&of("be", last), b"\x15"), "no match");
    assert_eq!(
        reads(&of("be", last), b"\x51"),
        "1: a 0..1, a 0..1, a 0..1 {\"a\":[5,1]}"
    );
    // One bit: a condition.
    let flags = "  - id: a\n    type: b1\n    repeat: expr\n    repeat-expr: 8\n  - id: z\n    \
                 type: u1\n    if: a[6]\n";
    let read = |input: &[u8]| {
        reads(&of("be", flags), input)
            .split(':')
            .next()
            .map(String::from)
    };
    assert_eq!(read(b"\x02\x07"), Some("2".into()));
    assert_eq!(read(b"\xfd\x07"), Some("1".into()));
}

/// An instance that is bits is read from the start of the byte where it
/// is, whatever the sequence left of its last byte.
#[test]
fn an_instance_that_is_bits_starts_a_byte() {
    let source = "
meta:
  id: t
seq:
  - id: a
    type: b4
instances:
  low:
    pos: 1
    type: b12
  each:
    pos: 0
    type: b2
    repeat: expr
    repeat-expr: 3
";
    assert_eq!(
        reads(source, b"\xab\xcd\xef"),
        "1: a 0..1, low 1..3, each 0..1, each 0..1, each 0..1, each 0..1 \
         {\"a\":10,\"low\":3294,\"each\":[2,2,2]}"
    );
}

/// A choice between bit fields of whole bytes, repeated to the end of the
/// stream: the entries of a colour table, wide as a header says.
#[test]
fn a_choice_of_bit_fields_of_whole_bytes_is_repeated_to_the_end() {
    let of = |order: &str| {
        format!(
            "meta:\n  id: t\n  bit-endian: {order}\nseq:\n  - id: n\n    type: u1\n  - id: e\n    \
             type:\n      switch-on: n\n      cases:\n        1: b24\n        2: b16\n        \
             3: b8\n    repeat: eos\n"
        )
    };
    assert_eq!(
        reads(&of("be"), b"\x01\x01\x02\x03\x04\x05\x06"),
        "7: n 0..1, e 1..7, e 1..4, e 4..7 {\"n\":1,\"e\":[66051,263430]}"
    );
    assert_eq!(
        reads(&of("le"), b"\x01\x01\x02\x03\x04\x05\x06"),
        "7: n 0..1, e 1..7, e 1..4, e 4..7 {\"n\":1,\"e\":[197121,394500]}"
    );
    assert_eq!(
        reads(&of("be"), b"\x02\x01\x02\x03\x04"),
        "5: n 0..1, e 1..5, e 1..3, e 3..5 {\"n\":2,\"e\":[258,772]}"
    );
    assert_eq!(
        reads(&of("be"), b"\x03\x07\x08"),
        "3: n 0..1, e 1..3, e 1..2, e 2..3 {\"n\":3,\"e\":[7,8]}"
    );
    // An entry that is cut short is no entry.
    assert_eq!(reads(&of("be"), b"\x01\x01\x02\x03\x04\x05"), "no match");
    // No type for the value: nothing is read, and Kaitai would not end on
    // bytes that are left.
    assert_eq!(
        reads(&of("be"), b"\x04"),
        "1: n 0..1, e 1..1 {\"n\":4,\"e\":[]}"
    );
    assert_eq!(reads(&of("be"), b"\x04\x01"), "no match");
}
