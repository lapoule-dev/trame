//! Arrays in the expressions of descriptions, lowered to plans, and the
//! plans run on bytes by the reference engine.

use trame_core::lower::{Lowered, MAX_KEPT, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan::build::{
    ahead, at, check, field, keep, num, prim as number, set, skip, slot, times,
};
use trame_core::plan::{self, Num, Op, Plan};
use trame_core::prim::Prim;
use trame_ksy::import::import;

fn library(sources: &[&str], imports: &[&[usize]]) -> Library {
    Library {
        roots: sources
            .iter()
            .map(|source| import(source).unwrap())
            .collect(),
        imports: imports.iter().map(|of| of.to_vec()).collect(),
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(&[source], &[&[]])).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

fn refused(source: &str) -> Vec<String> {
    match lower(&library(&[source], &[&[]])) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// Where a plan stops in these bytes and the fields it finds, as
/// `end: field start..end, ...`; `no match` when it does not match.
fn read(plan: &Plan, input: &[u8]) -> String {
    let Some(parsed) = plan::run(plan, input).unwrap() else {
        return "no match".into();
    };
    let spans = parsed.spans.iter().map(|span| {
        let name = &plan.fields[span.field as usize];
        format!("{name} {}..{}", span.start, span.end)
    });
    let spans: Vec<String> = spans.collect();
    format!("{}: {}", parsed.end, spans.join(", "))
}

/// How many bytes the field `t/x` takes, which is how the descriptions
/// here show a number. Nothing when the input does not match.
fn shown(plan: &Plan, input: &[u8]) -> Option<u64> {
    let parsed = plan::run(plan, input).unwrap()?;
    let mut found = parsed
        .spans
        .iter()
        .filter(|span| plan.fields[span.field as usize] == "t/x");
    let shown = found.next().expect("no t/x");
    assert!(found.next().is_none());
    Some(shown.end - shown.start)
}

/// A description that reads `fields`, then shows the number `value`.
fn showing(fields: &str, value: &str, types: &str) -> String {
    format!(
        "meta:\n  id: t\n  endian: le\nseq:\n{fields}  - id: x\n    size: '{value}'\n  \
         - id: rest\n    size-eos: true\n{types}"
    )
}

/// These bytes, then enough of them for a number to be shown.
fn long(bytes: &[u8]) -> Vec<u8> {
    [bytes, &[0; 64]].concat()
}

const NUMBERS: &str = "  - id: n
    type: u1
  - id: a
    type: u2
    repeat: expr
    repeat-expr: n
";

/// Elements of several sizes: a length, that many bytes, and a number.
const PIECES: &str = "  - id: n
    type: u1
  - id: a
    type: piece
    repeat: expr
    repeat-expr: n
";

const PIECE: &str = "types:
  piece:
    seq:
      - id: len
        type: u1
      - id: data
        size: len
      - id: v
        type: u1
";

#[test]
fn an_element_of_one_size_is_read_again_where_it_is() {
    let of = |value: &str| lowered(&showing(NUMBERS, value, "")).plan;
    let input = long(b"\x03\x05\0\x06\0\x07\0");
    for (value, expected) in [
        ("a[0]", 5),
        ("a[1]", 6),
        ("a[2]", 7),
        ("a.first", 5),
        ("a.last", 7),
        ("a.size", 3),
        ("a[n - 2]", 6),
        ("a[a[0] - 4]", 6),
        ("a[a.size - 1] + a[0] * a[1]", 37),
        ("a[0].to_i", 5),
        ("a[2] > 6 ? a[1] : a[0]", 6),
    ] {
        assert_eq!(shown(&of(value), &input), Some(expected), "{value}");
    }
    // Outside, on both sides.
    for value in [
        "a[3]",
        "a[n]",
        "a[-1]",
        "a[0 - n]",
        "a[0x7fff_ffff_ffff_ffff]",
    ] {
        assert_eq!(shown(&of(value), &input), None, "{value}");
    }

    // The place is computed: nothing else is read again, and an element is
    // recorded once.
    let plan = of("a[n - 2]");
    let place = slot(1) + (slot(0) - 2) * 2;
    let again = Op::Seq(vec![field(2, keep(Prim::U16Le, 2))]);
    let expected = Op::Seq(vec![
        field(0, keep(Prim::U8, 0)),
        set(1, Num::Pos),
        field(
            1,
            times(slot(0), Op::Seq(vec![field(2, number(Prim::U16Le))])),
        ),
        check(num(0).at_most(slot(0) - 2) & (slot(0) - 2).below(slot(0))),
        ahead(at(place.clone(), place + 2, again)),
        field(3, skip(slot(2))),
        field(4, skip(Num::Left)),
    ]);
    assert_eq!(plan.rules[0].body, expected);
    assert_eq!(
        read(&plan, b"\x03\x05\0\x02\0\x07\0abc"),
        "10: t/n 0..1, t/a 1..7, t/a 1..3, t/a 3..5, t/a 5..7, t/x 7..9, t/rest 9..10"
    );
}

#[test]
fn an_element_of_any_size_is_read_again_after_those_before_it() {
    let of = |value: &str| lowered(&showing(PIECES, value, PIECE)).plan;
    let input = long(b"\x03\x01a\x05\x00\x06\x03abc\x07");
    for (value, expected) in [
        ("a[0].v", 5),
        ("a[1].v", 6),
        ("a[2].v", 7),
        ("a[2].len", 3),
        ("a.first.v", 5),
        ("a.last.v", 7),
        ("a.last.len", 3),
        ("a.size", 3),
        ("a[a[0].len].v + a[2].v", 13),
        ("a.first.v * 4 + a.last.v", 27),
    ] {
        assert_eq!(shown(&of(value), &input), Some(expected), "{value}");
    }
    for value in ["a[3].v", "a[-1].v"] {
        assert_eq!(shown(&of(value), &input), None, "{value}");
    }
    let found = read(&of("a[1].v - 4"), b"\x02\x00\x01\x01a\x06bcd");
    let expected = "9: t/n 0..1, t/a 1..6, t/a 1..3, t::piece/len 1..2, t::piece/data 2..2, \
        t::piece/v 2..3, t/a 3..6, t::piece/len 3..4, t::piece/data 4..5, t::piece/v 5..6, \
        t/x 6..8, t/rest 8..9";
    assert_eq!(found, expected);
}

#[test]
fn elements_are_counted_in_each_kind_of_repetition() {
    let boxed = |repeat: &str, value: &str| {
        let fields =
            format!("  - id: box\n    type: box\n    size: 6\n  - id: x\n    size: {value}\n");
        let types = format!(
            "types:\n  box:\n    seq:\n      - id: a\n        type: piece\n{repeat}      - id: left\n        \
             size-eos: true\n    instances:\n      size:\n        value: a.size\n      last:\n        \
             value: a.last.v\n      second:\n        value: a[1].v\n{}",
            PIECE.strip_prefix("types:\n").unwrap()
        );
        lowered(&format!(
            "meta:\n  id: t\nseq:\n{fields}  - id: rest\n    size-eos: true\n{types}"
        ))
        .plan
    };
    let eos = "        repeat: eos\n";
    let until = "        repeat: until\n        repeat-until: _.v == 9\n";
    let times = "        repeat: expr\n        repeat-expr: 1 + 1\n";
    // Three pieces, the second ends with 9.
    let input = long(b"\x00\x04\x00\x09\x00\x07");
    for (repeat, size, last) in [(eos, 3, 7), (until, 2, 9), (times, 2, 9)] {
        assert_eq!(shown(&boxed(repeat, "box.size"), &input), Some(size));
        assert_eq!(shown(&boxed(repeat, "box.last"), &input), Some(last));
        assert_eq!(shown(&boxed(repeat, "box.second"), &input), Some(9));
    }
}

#[test]
fn what_fails_where_the_bytes_end_is_not_an_element() {
    // Each element may be empty: the round tried at the end reads nothing.
    let types = "types:
  box:
    seq:
      - id: a
        type: maybe
        repeat: eos
  maybe:
    seq:
      - id: v
        type: u1
        if: not _io.eof
    instances:
      twice:
        value: v * 2
";
    let boxed = "  - id: box\n    type: box\n    size: 3\n";
    let input = long(b"\x01\x02\x03");
    let of = |value: &str| shown(&lowered(&showing(boxed, value, types)).plan, &input);
    assert_eq!(of("box.a.size"), Some(3));
    assert_eq!(of("box.a.last.twice"), Some(6));
}

#[test]
fn an_array_that_is_empty_or_not_read_has_no_element() {
    let of = |value: &str| lowered(&showing(NUMBERS, value, "")).plan;
    let empty = long(b"\0");
    assert_eq!(shown(&of("a.size + 2"), &empty), Some(2));
    for value in ["a[0]", "a.first", "a.last", "a[a.size - 1]"] {
        assert_eq!(shown(&of(value), &empty), None, "{value}");
    }
    let pieces = |value: &str| shown(&lowered(&showing(PIECES, value, PIECE)).plan, &empty);
    assert_eq!(pieces("a.last.v"), None);
    assert_eq!(pieces("a.size == 0 ? 3 : a.last.v"), Some(3));

    let maybe = NUMBERS.replace("repeat-expr: n", "repeat-expr: 2\n    if: n == 1");
    let of = |value: &str| lowered(&showing(&maybe, value, "")).plan;
    let (with, without) = (long(b"\x01\x04\0\x05\0"), long(b"\x02"));
    assert_eq!(shown(&of("a.size"), &with), Some(2));
    assert_eq!(shown(&of("a.size"), &without), Some(0));
    assert_eq!(shown(&of("a[1]"), &with), Some(5));
    assert_eq!(shown(&of("a[1]"), &without), None);
}

#[test]
fn an_element_kaitai_does_not_look_for_stops_nothing() {
    let of = |value: &str| lowered(&showing(NUMBERS, value, "")).plan;
    let (one, three) = (long(b"\x01\x05\0"), long(b"\x03\x05\0\x06\0\x07\0"));
    for (value, of_one, of_three) in [
        ("n > 2 ? a[2] : 4", 4, 7),
        ("n < 3 ? 4 : a[2]", 4, 7),
        ("(n > 2 and a[2] == 7) ? 1 : 2", 2, 1),
        ("(n < 3 or a[2] == 6) ? 1 : 2", 1, 2),
        ("n > 1 ? (n > 2 ? a[2] : a[1]) : a[0]", 5, 7),
        ("(n > 2 ? a[2] : 1) + (n < 3 ? 1 : a[1])", 2, 13),
        // The index is looked for only then, too.
        ("n > 2 ? a[a[1] - 5] : 4", 4, 6),
        ("maybe + 1", 1, 8),
    ] {
        let types = "instances:\n  maybe:\n    value: a[2]\n    if: n > 2\n";
        let plan = lowered(&showing(NUMBERS, value, types)).plan;
        assert_eq!(shown(&plan, &one), Some(of_one), "{value}");
        assert_eq!(shown(&plan, &three), Some(of_three), "{value}");
    }
    // It does look for these.
    for value in [
        "n > 0 ? a[2] : 4",
        "(n > 0 and a[2] == 7) ? 1 : 2",
        "(n > 2 or a[2] == 6) ? 1 : 2",
    ] {
        assert_eq!(shown(&of(value), &one), None, "{value}");
    }
}

#[test]
fn an_element_is_used_wherever_a_number_is() {
    let of = |fields: &str| {
        let types = "types:
  byte:
    seq:
      - id: b
        type: u1
  sized:
    params:
      - id: len
        type: u2
    seq:
      - id: b
        size: len
";
        let source = format!("meta:\n  id: t\n  endian: le\nseq:\n{NUMBERS}{fields}{types}");
        lowered(&source).plan
    };
    let input = b"\x03\x01\0\x02\0\x03\0abcd";
    let head = "t/n 0..1, t/a 1..7, t/a 1..3, t/a 3..5, t/a 5..7";
    let same = |fields: &str, end: usize, expected: &str| {
        let expected = match expected {
            "" => format!("{end}: {head}"),
            _ => format!("{end}: {head}, {expected}"),
        };
        assert_eq!(read(&of(fields), input), expected, "{fields}");
    };
    same(
        "  - id: y\n    type: u1\n    if: a[0] == 1\n",
        8,
        "t/y 7..8",
    );
    same("  - id: y\n    type: u1\n    if: a[1] == 1\n", 7, "");
    let twice = "  - id: y\n    type: u1\n    repeat: expr\n    repeat-expr: a[1]\n";
    same(twice, 9, "t/y 7..9, t/y 7..8, t/y 8..9");
    let until = "  - id: y\n    type: u1\n    repeat: until\n    repeat-until: _ == 96 + a[1]\n";
    same(until, 9, "t/y 7..9, t/y 7..8, t/y 8..9");
    let each = "  - id: y\n    size: a[_index]\n    repeat: expr\n    repeat-expr: 2\n";
    same(each, 10, "t/y 7..10, t/y 7..8, t/y 8..10");
    let chosen =
        "  - id: y\n    type:\n      switch-on: a[2]\n      cases:\n        3: u2\n        4: u1\n";
    same(chosen, 9, "t/y 7..9");
    let inside = "  - id: y\n    type: u1\n    size: a[2]\n";
    same(
        &inside.replace("type: u1", "type: byte"),
        10,
        "t/y 7..10, t::byte/b 7..8",
    );
    let given = "  - id: y\n    type: sized(a[2])\n";
    same(given, 10, "t/y 7..10, t::sized/b 7..10");
    // What a number must be, one way and the other.
    for (valid, good) in [
        ("96 + a[0]", true),
        ("96 + a[1]", false),
        ("\n      min: 96 + a[0]", true),
        ("\n      min: 96 + a[1]", false),
        ("\n      max: 96 + a[0]", true),
        ("\n      max: 95 + a[0]", false),
        ("\n      any-of: [1, '96 + a[0]']", true),
        ("\n      any-of: [97, 'a[7]']", true),
        ("\n      any-of: ['96 + a[1]', '96 + a[2]']", false),
        ("\n      expr: _ == 96 + a[0]", true),
        ("\n      expr: _ == 96 + a[1]", false),
    ] {
        let plan = of(&format!("  - id: y\n    type: u1\n    valid: {valid}\n"));
        assert_eq!(read(&plan, input) != "no match", good, "{valid}");
    }
    for (valid, good) in [("a[0] == 1", true), ("a[0] == 2", false)] {
        let plan = of(&format!(
            "  - id: y\n    size: 1\n    valid:\n      expr: {valid}\n"
        ));
        assert_eq!(read(&plan, input) != "no match", good, "{valid}");
    }
    // A size that is looked at before the field is read.
    let compared = "  - id: y\n    size: a[1]\n  - id: z\n    size: 'y == [97, 98] ? 1 : 2'\n";
    same(compared, 10, "t/y 7..9, t/z 9..10");
}

#[test]
fn a_division_in_an_index_is_guarded_only_where_it_is_worked_out() {
    let of = |value: &str| lowered(&showing(NUMBERS, value, "")).plan;
    let (two, none) = (long(b"\x02\x05\0\x06\0"), long(b"\x01\0\0"));
    assert_eq!(shown(&of("a[1 / n]"), &two), Some(5));
    assert_eq!(shown(&of("a[1 / a[0]]"), &none), None);
    assert_eq!(shown(&of("a[0] == 0 ? 3 : a[1 / a[0]]"), &none), Some(3));
    assert_eq!(shown(&of("a[0] == 0 ? 3 : a[5 / a[0]]"), &two), Some(6));
}

/// Pieces that each say what they add up to with those before them.
const CHAIN: &str = "  - id: n
    type: u1
  - id: a
    type: 'link(_index != 0 ? a[_index - 1].total : 0)'
    repeat: expr
    repeat-expr: n
";

const LINK: &str = "types:
  link:
    params:
      - id: before
        type: u4
    seq:
      - id: v
        type: u1
    instances:
      total:
        value: before + v
      double:
        value: total * 2
";

#[test]
fn the_element_before_is_known_while_an_array_is_read() {
    let input = long(b"\x04\x01\x02\x03\x04");
    for (value, expected) in [
        ("a.last.total", 10),
        ("a.last.v", 4),
        ("a[0].total", 1),
        // Each depends on the one before: all are read again.
        ("a[2].total", 6),
        ("a[n - 1].total + a[1].total", 13),
        ("a[2].v", 3),
    ] {
        let plan = lowered(&showing(CHAIN, value, LINK)).plan;
        assert_eq!(shown(&plan, &input), Some(expected), "{value}");
    }
    // Nothing is read again to go from one to the next.
    let plan = lowered(&showing(CHAIN, "a.last.total", LINK)).plan;
    assert!(!format!("{plan:?}").contains("At {"));

    // The first has none before it.
    let always = CHAIN.replace(
        "_index != 0 ? a[_index - 1].total : 0",
        "a[_index - 1].total",
    );
    assert_eq!(
        shown(&lowered(&showing(&always, "1", LINK)).plan, &input),
        None
    );
    // `last` is the same one there.
    let last = CHAIN.replace("a[_index - 1]", "a.last");
    let plan = lowered(&showing(&last, "a.last.total + a[1].total", LINK)).plan;
    assert_eq!(shown(&plan, &input), Some(13));
    // So is the size: what each is given is how many are before it.
    let size = CHAIN.replace("_index != 0 ? a[_index - 1].total : 0", "a.size * 10");
    let plan = lowered(&showing(&size, "a.last.total + a[1].total - 20", LINK)).plan;
    assert_eq!(shown(&plan, &input), Some(26));

    // The one before is kept from one round to the next whichever way each
    // round looks at it.
    let twice = CHAIN.replace(
        "_index != 0 ? a[_index - 1].total : 0",
        "(_index == 2 ? a[_index - 1].total : 0) + (_index > 0 ? a[_index - 1].total : 1)",
    );
    // Totals: 2, 4, 11, 15.
    for (value, expected) in [
        ("a[1].double", 8),
        ("a[2].double", 22),
        ("a[2].total", 11),
        ("a[3].total", 15),
    ] {
        let plan = lowered(&showing(&twice, value, LINK)).plan;
        assert_eq!(shown(&plan, &input), Some(expected), "{value}");
    }
}

#[test]
fn what_lasts_from_one_round_to_the_next_is_left_alone() {
    // In rounds 0, 1 and 3 nothing is looked for in `b`, and what is known
    // of the element before and of the round stays.
    let fields = "  - id: b
    type: u1
    repeat: expr
    repeat-expr: 3
  - id: a
    type: 'link((_index == 2 ? a[_index - 1].total + b[_index] : 0)
      + (_index > 0 ? a[_index - 1].total : 1))'
    repeat: expr
    repeat-expr: 4
";
    let input = long(b"\x09\x09\x05\x01\x02\x03\x04");
    // Totals: 2, 4, 16, 20.
    for (value, expected) in [("a[1].double", 8), ("a[2].double", 32), ("a[3].double", 40)] {
        let plan = lowered(&showing(fields, value, LINK)).plan;
        assert_eq!(shown(&plan, &input), Some(expected), "{value}");
    }

    // The round is named only from the third element on.
    let fields = "  - id: b
    type: u1
    repeat: expr
    repeat-expr: 3
  - id: a
    type: 'link(_io.pos > 4 ? b[_index] : 0)'
    repeat: expr
    repeat-expr: 3
";
    let input = long(b"\x01\x02\x03\0\0\0");
    for value in ["a.last.total", "a[2].total"] {
        let plan = lowered(&showing(fields, value, LINK)).plan;
        assert_eq!(shown(&plan, &input), Some(3), "{value}");
    }
}

#[test]
fn numbers_know_the_one_before_them_too() {
    // Each says how long the next is.
    let steps = "  - id: a
    type:
      switch-on: '_index == 0 ? 1 : a[_index - 1]'
      cases:
        1: u1
        2: u2
    repeat: expr
    repeat-expr: 4
";
    let input = long(b"\x02\x01\0\x02\x07\0");
    for (value, expected) in [
        ("a[0]", 2),
        ("a[1]", 1),
        ("a[2]", 2),
        ("a[3]", 7),
        ("a.last", 7),
    ] {
        let plan = lowered(&showing(steps, value, "")).plan;
        assert_eq!(shown(&plan, &input), Some(expected), "{value}");
    }
}

#[test]
fn an_array_may_be_named_while_it_is_read() {
    // Until two in a row are the same, then until the sum of the first and
    // of the size is reached.
    let of = |until: &str, value: &str| {
        let fields =
            format!("  - id: a\n    type: u1\n    repeat: until\n    repeat-until: '{until}'\n");
        lowered(&showing(&fields, value, "")).plan
    };
    let same = "_index > 0 and a[_index - 1] == _";
    assert_eq!(
        shown(&of(same, "a.size"), &long(b"\x01\x02\x02\x03")),
        Some(3)
    );
    let size = "a.size == a[0]";
    assert_eq!(
        shown(&of(size, "a.size"), &long(b"\x03\x01\x01\x01")),
        Some(3)
    );
    let last = "a.last == 7";
    assert_eq!(shown(&of(last, "a.size"), &long(b"\x03\x07\x01")), Some(2));
    // The one just read is an element by then, and the next one is not.
    assert_eq!(
        shown(&of("a[_index] == 7", "a.size"), &long(b"\x03\x07")),
        Some(2)
    );
    assert_eq!(
        shown(&of("a[_index + 1] == 7", "a.size"), &long(b"\x03\x07")),
        None
    );
}

#[test]
fn an_element_takes_what_its_structure_gives_when_it_is_read_again() {
    // What an element is given depends on a field, on its place and on
    // another array.
    let fields = "  - id: n
    type: u1
  - id: b
    type: u1
    repeat: expr
    repeat-expr: 3
  - id: a
    type: part(n, b[_index])
    size: b[_index] + _index
    repeat: expr
    repeat-expr: 3
";
    let types = "types:
  part:
    params:
      - id: p
        type: u1
      - id: q
        type: u1
    seq:
      - id: v
        type: u1
    instances:
      sum:
        value: p * 10 + q + v + _parent.n + _io.size
";
    let input = long(b"\x02\x01\x02\x01\x05\x06\0\0\x07\0\0");
    // 20 + b + v + 2 + size.
    for (value, expected) in [("a[0].sum", 29), ("a[1].sum", 33), ("a[2].sum", 33)] {
        let plan = lowered(&showing(fields, value, types)).plan;
        assert_eq!(shown(&plan, &input), Some(expected), "{value}");
    }
}

/// A header with an array, a sibling that names it, and the first type.
fn around(value: &str, element: &str, array: &str) -> String {
    format!(
        "meta:
  id: t
  endian: le
seq:
  - id: header
    type: header
  - id: body
    type: body(1)
types:
  header:
    seq:
      - id: k
        type: u1
      - id: a
{array}
  body:
    params:
      - id: at
        type: u1
    seq:
      - id: each
        size: {value}
        repeat: expr
        repeat-expr: 2
{element}"
    )
}

#[test]
fn an_array_is_reached_from_another_structure() {
    let pieces = "        type: piece\n        repeat: expr\n        repeat-expr: 2";
    let numbers = "        type: u2\n        repeat: expr\n        repeat-expr: 2";
    let piece = PIECE.strip_prefix("types:\n").unwrap();
    let sizes = |source: &str, input: &[u8]| -> Option<Vec<u64>> {
        let plan = lowered(source).plan;
        let parsed = plan::run(&plan, input).unwrap()?;
        let each = |span: &&plan::Span| plan.fields[span.field as usize] == "t::body/each";
        // The first is the array itself.
        let found = parsed.spans.iter().filter(each).skip(1);
        Some(found.map(|span| span.end - span.start).collect())
    };
    let of_pieces = |value: &str| {
        let input = long(b"\x05\x01a\x02\x02ab\x03");
        sizes(&around(value, piece, pieces), &input)
    };
    let of_numbers = |value: &str| {
        let input = long(b"\x05\x02\0\x03\0");
        sizes(&around(value, "", numbers), &input)
    };
    for (rest, of) in [(".v", &of_pieces as &dyn Fn(&str) -> _), ("", &of_numbers)] {
        for (value, expected) in [
            ("_parent.header.a[_index]", [2, 3]),
            ("_root.header.a[_index]", [2, 3]),
            ("_root.header.a[at]", [3, 3]),
            ("_root.header.a[0]", [2, 2]),
            ("_root.header.a.first", [2, 2]),
            ("_root.header.a.last", [3, 3]),
            ("_root.header.a[at - _index]", [3, 2]),
        ] {
            let value = format!("{value}{rest}");
            assert_eq!(of(&value), Some(expected.to_vec()), "{value}");
        }
        assert_eq!(of("_root.header.a.size"), Some(vec![2, 2]));
        for value in ["_root.header.a[_index + 1]", "_root.header.a[2]"] {
            assert_eq!(of(&format!("{value}{rest}")), None, "{value}");
        }
    }

    // An element that takes something from the structure that holds it.
    let given = pieces.replace("type: piece", "type: piece(k, _index)");
    let taking = "  piece:
    params:
      - id: p
        type: u1
      - id: i
        type: u1
    seq:
      - id: len
        type: u1
      - id: data
        size: len
    instances:
      v:
        value: p + i * _parent.k + len
";
    let source = around("_root.header.a[_index].v", taking, &given);
    assert_eq!(sizes(&source, &long(b"\x05\x01a\x00")), Some(vec![6, 10]));
    // An enum, a size and a type have the names they have there.
    let own = given.replace("k, _index", "kinds::three, k._sizeof + sizeof<piece::unit>");
    let own = around("_root.header.a[_index].v", taking, &own).replace(
        "  body:\n",
        "    enums:\n      kinds:\n        3: three\n  body:\n",
    ) + "    types:\n      unit:\n        seq:\n          - id: u\n            type: u2\n";
    // 3 + 3 * 1 + len.
    assert_eq!(sizes(&own, &long(b"\x01\x01a\x00")), Some(vec![7, 6]));
}

#[test]
fn an_array_is_reached_from_the_structure_around_the_one_that_has_it() {
    let types = "types:
  header:
    seq:
      - id: k
        type: u1
      - id: a
        type: piece
        repeat: eos
    instances:
      two:
        value: a
      second:
        value: a[1]
  piece:
    seq:
      - id: len
        type: u1
      - id: data
        size: len
      - id: v
        type: u1
      - id: left
        size: 0
        if: _io.size == 0
";
    let fields = "  - id: header\n    type: header\n    size: 8\n";
    let input = long(b"\x02\x01a\x05\x02bc\x07");
    for (value, expected) in [
        ("header.a[0].v", 5),
        ("header.a[header.k - 1].v", 7),
        ("header.a.last.v", 7),
        ("header.a.size", 2),
        ("header.two[1].v", 7),
        ("header.two[header.k - 1].v", 7),
        ("header.second.v", 7),
    ] {
        let plan = lowered(&showing(fields, value, types)).plan;
        assert_eq!(shown(&plan, &input), Some(expected), "{value}");
    }
    for value in ["header.a[2].v", "header.a[header.k].v"] {
        let plan = lowered(&showing(fields, value, types)).plan;
        assert_eq!(shown(&plan, &input), None, "{value}");
    }
}

#[test]
fn a_value_that_needs_an_element_that_is_not_there_fails_only_when_used() {
    let types = "types:
  header:
    seq:
      - id: n
        type: u1
      - id: a
        type: u1
        repeat: expr
        repeat-expr: n
    instances:
      third:
        value: a[2] + 1
      next:
        value: third + 1
      last:
        value: a.last
      safe:
        value: 'n > 2 ? a[2] : 9'
  below:
    seq:
      - id: y
        size: 'which == 1 ? _parent.header.third : 1'
    params:
      - id: which
        type: u1
";
    let header = "  - id: header\n    type: header\n";
    let (one, three) = (long(b"\x01\x05"), long(b"\x03\x05\x06\x07"));
    for (value, of_one, of_three) in [
        ("header.third", None, Some(8)),
        ("header.next", None, Some(9)),
        ("header.last", Some(5), Some(7)),
        ("header.safe", Some(9), Some(7)),
        ("header.n > 2 ? header.third : 4", Some(4), Some(8)),
        ("header.n > 2 ? header.a[2] : 4", Some(4), Some(7)),
        (
            "header.n > 2 and header.next == 9 ? 4 : 5",
            Some(5),
            Some(4),
        ),
    ] {
        let plan = lowered(&showing(header, value, types)).plan;
        assert_eq!(shown(&plan, &one), of_one, "{value}");
        assert_eq!(shown(&plan, &three), of_three, "{value}");
    }
    let empty = long(b"\0");
    let plan = lowered(&showing(header, "header.last", types)).plan;
    assert_eq!(shown(&plan, &empty), None);

    // The same handed down.
    let below = |which: u8| {
        let fields = format!("{header}  - id: below\n    type: below({which})\n");
        lowered(&showing(&fields, "1", types)).plan
    };
    assert_eq!(shown(&below(0), &one), Some(1));
    assert_eq!(shown(&below(1), &one), None);
    assert_eq!(shown(&below(1), &three), Some(1));
}

#[test]
fn an_array_may_be_in_an_element_of_another() {
    let types = "types:
  row:
    seq:
      - id: n
        type: u1
      - id: cells
        type: u1
        repeat: expr
        repeat-expr: n
    instances:
      third:
        value: cells[2]
";
    let fields = "  - id: rows\n    type: row\n    repeat: expr\n    repeat-expr: 3\n";
    let input = long(b"\x01\x04\x03\x05\x06\x07\x02\x08\x09");
    for (value, expected) in [
        ("rows[1].cells[2]", Some(7)),
        ("rows[rows[0].n].cells[1]", Some(6)),
        ("rows[2].cells.last", Some(9)),
        ("rows.last.cells[0]", Some(8)),
        ("rows[1].cells.size", Some(3)),
        ("rows[0].cells[1]", None),
        ("rows[3].cells[0]", None),
        ("rows[3].cells.size", None),
        ("rows[1].third", Some(7)),
        ("rows[2].third", None),
        ("rows[2].n > 2 ? rows[2].third : 1", Some(1)),
    ] {
        let plan = lowered(&showing(fields, value, types)).plan;
        assert_eq!(shown(&plan, &input), expected, "{value}");
    }
    // Every cell of every row, against the bytes.
    let each = "  - id: n
    type: u1
  - id: m
    type: u1
";
    let rows: [&[u8]; 3] = [&[4], &[5, 6, 7], &[8, 9]];
    let bytes: Vec<u8> = rows
        .iter()
        .flat_map(|row| [&[row.len() as u8], *row].concat())
        .collect();
    let plan = lowered(&showing(
        &format!("{each}{fields}"),
        "rows[n].cells[m]",
        types,
    ))
    .plan;
    for n in 0..4u8 {
        for m in 0..4u8 {
            let cell = rows
                .get(usize::from(n))
                .and_then(|row| row.get(usize::from(m)));
            let input = long(&[&[n, m][..], &bytes].concat());
            assert_eq!(
                shown(&plan, &input),
                cell.map(|cell| u64::from(*cell)),
                "{n} {m}"
            );
        }
    }
}

#[test]
fn a_string_of_an_element_is_compared_with_constants() {
    let types = "types:
  entry:
    seq:
      - id: name
        type: strz
        encoding: ASCII
      - id: v
        type: u1
";
    let fields = "  - id: a\n    type: entry\n    repeat: expr\n    repeat-expr: 2\n";
    let input = long(b"ab\0\x01c\0\x02");
    for (value, expected) in [
        ("a[0].name == \"ab\" ? 1 : 2", 1),
        ("a[1].name == \"ab\" ? 1 : 2", 2),
        ("a[a[0].v].name == \"c\" ? 1 : 2", 1),
        ("a.last.name == \"c\" ? 1 : 2", 1),
        ("a[a.first.name == \"ab\" ? 1 : 0].name == \"c\" ? 3 : 4", 3),
    ] {
        let source = showing(fields, value, types);
        assert_eq!(
            shown(&lowered(&source).plan, &input),
            Some(expected),
            "{value}"
        );
    }
}

#[test]
fn an_element_is_read_in_the_order_of_the_structure_that_has_it() {
    // The order of `part` is that of the caller, which a value chooses.
    let source = "meta:
  id: t
  endian:
    switch-on: order
    cases:
      1: le
      _: be
seq:
  - id: part
    type: part
  - id: x
    size: part.a[part.at]
  - id: y
    type: y
instances:
  order:
    value: '_io.size == 70 ? 1 : 0'
types:
  part:
    seq:
      - id: at
        type: u1
      - id: a
        type: u2
        repeat: expr
        repeat-expr: 2
  y:
    seq:
      - id: z
        size: _root.part.a[1]
";
    let plan = lowered(source).plan;
    let little = [&b"\x01\x05\0\x06\0"[..], &[0; 65]].concat();
    let big = [&b"\x00\0\x05\0\x06"[..], &[0; 66]].concat();
    assert_eq!(shown(&plan, &little), Some(6));
    assert_eq!(shown(&plan, &big), Some(5));
}

#[test]
fn a_number_that_is_not_looked_for_is_0() {
    // The slot of an element held 7 for the field before.
    let types = PIECE.to_string() + "    instances:\n      big:\n        value: v > 5\n";
    let fields = format!("{PIECES}  - id: y\n    size: a[0].v\n");
    let plan = lowered(&showing(&fields, "(n < 3 or a[2].big).to_i", &types)).plan;
    assert_eq!(shown(&plan, &long(b"\x01\0\x07")), Some(1));

    // The same for a value that a structure gives back.
    let types = "types:
  header:
    seq:
      - id: n
        type: u1
      - id: a
        type: piece
        repeat: expr
        repeat-expr: n
      - id: y
        size: a[n - 1].v
    instances:
      big:
        value: a[2].big
  piece:
    seq:
      - id: v
        type: u1
    instances:
      big:
        value: v > 5
";
    let header = "  - id: header\n    type: header\n";
    let plan = lowered(&showing(header, "(header.n < 3 or header.big).to_i", types)).plan;
    assert_eq!(shown(&plan, &long(b"\x01\x07")), Some(1));
}

#[test]
fn slots_are_used_again_from_one_field_to_the_next() {
    let more: Vec<String> = (0..20)
        .map(|at| format!("  - id: f{at}\n    size: a[{at} % n]\n"))
        .collect();
    let fields = format!("{NUMBERS}{}", more.concat());
    let plan = lowered(&showing(&fields, "a[1]", "")).plan;
    assert_eq!(plan.rules[0].slots, 3);
    assert_eq!(shown(&plan, &long(b"\x02\x01\0\x02\0")), Some(2));

    // But not the slot of a number that lasts: here how many `a` has.
    let fields = "  - id: b
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: a
    type: u1
    repeat: expr
    repeat-expr: b[0]
";
    let plan = lowered(&showing(fields, "b[1] * 10 + a.size", "")).plan;
    assert_eq!(shown(&plan, &long(b"\x03\x01\0\0\0")), Some(13));
}

#[test]
fn an_index_may_depend_on_where_it_is_worked_out() {
    let plan = lowered(&showing(PIECES, "a[_io.pos - 8].v", PIECE)).plan;
    let input = long(b"\x03\x01a\x05\x00\x06\x01b\x07");
    assert_eq!(shown(&plan, &input), Some(6));
}

#[test]
fn an_element_knows_its_own_stream_when_it_is_read_again() {
    let types = "types:
  header:
    seq:
      - id: k
        type: u1
      - id: a
        type: piece
        repeat: eos
  piece:
    seq:
      - id: v
        type: u1
    instances:
      whole:
        value: _io.size * 10 + v
";
    let fields = "  - id: first\n    size: 2\n  - id: header\n    type: header\n    size: 4\n";
    let input = long(b"ab\x01\x05\x06\x07");
    for value in ["header.a[header.k].whole", "header.a[1].whole"] {
        let plan = lowered(&showing(fields, value, types)).plan;
        assert_eq!(shown(&plan, &input), Some(46), "{value}");
    }
}

#[test]
fn a_value_is_handed_to_each_type_of_a_choice() {
    let types = "instances:
  third:
    value: a[2]
types:
  one:
    seq:
      - id: y
        size: _parent.third
  two:
    seq:
      - id: y
        size: _parent.third + 1
";
    let source = format!(
        "meta:
  id: t
  endian: le
seq:
{NUMBERS}  - id: which
    type: u1
  - id: x
    type:
      switch-on: which
      cases:
        1: one
        2: two
{types}"
    );
    let plan = lowered(&source).plan;
    let input = |which: u8| long(&[3, 5, 0, 6, 0, 7, 0, which]);
    assert_eq!(shown(&plan, &input(1)), Some(7));
    assert_eq!(shown(&plan, &input(2)), Some(8));
}

#[test]
fn the_element_just_read_may_have_an_array() {
    let fields = "  - id: a
    type: row
    repeat: until
    repeat-until: _.cells[_.n - 1] == 8 or _.cells.last == 9
";
    let types = "types:
  row:
    seq:
      - id: n
        type: u1
      - id: cells
        type: u1
        repeat: expr
        repeat-expr: n
";
    let plan = lowered(&showing(fields, "a.size", types)).plan;
    let eight = long(b"\x02\x08\x01\x01\x08\x01\x01");
    assert_eq!(shown(&plan, &eight), Some(2));
    let nine = long(b"\x02\x08\x01\x01\x02\x01\x09");
    assert_eq!(shown(&plan, &nine), Some(3));
}

#[test]
fn an_element_handed_from_above_is_refused_where_it_cannot_be_said() {
    // An index that divides, in a value that may not be used, is lowered:
    // what a zero divisor does there is in `lower_handed.rs`.
    let types = "types:
  header:
    seq:
      - id: n
        type: u1
      - id: a
        type: u1
        repeat: eos
    instances:
      third:
        value: a[6 / n]
";
    let header = "  - id: header\n    type: header\n    size: 4\n";
    assert_eq!(
        refused(&showing(header, "header.third", types)),
        ["lowered"]
    );
    // The order in which a structure was read is not known after it.
    let types = "types:
  header:
    meta:
      endian:
        switch-on: n
        cases:
          1: le
          _: be
    seq:
      - id: a
        type: u2
        repeat: expr
        repeat-expr: 2
      - id: b
        size: a[0]
    instances:
      n:
        value: 1
      first:
        value: a[0]
";
    assert_eq!(
        refused(&showing(header, "header.first", types)),
        ["t::header/a: type/number with no byte order"]
    );
    assert_eq!(refused(&showing(header, "1", types)), ["lowered"]);
    // Two types above: which one it is depends on the caller.
    let types = "types:
  one:
    seq:
      - id: a
        type: u1
        repeat: expr
        repeat-expr: 2
      - id: y
        type: shared
  two:
    seq:
      - id: a
        type: u2
        repeat: expr
        repeat-expr: 2
      - id: y
        type: shared
  shared:
    seq:
      - id: z
        size: _parent.a[INDEX]
        repeat: expr
        repeat-expr: 2
";
    let fields = "  - id: one\n    type: one\n  - id: two\n    type: two\n";
    let of = |index: &str| showing(fields, "1", &types.replace("INDEX", index));
    assert_eq!(
        refused(&of("_index")),
        ["t::shared/z: expr/element of an array"]
    );
    // One that is always the same is handed by each.
    let found = read(&lowered(&of("1")).plan, b"\x01\x02abcd\x03\0\x01\0abQ");
    assert!(found.starts_with("13: "), "{found}");
    for span in ["2..4, t::shared/z 4..6", "10..11, t::shared/z 11..12"] {
        assert!(found.contains(&format!("t::shared/z {span}")), "{found}");
    }
}

#[test]
fn a_repetition_of_many_elements_ends() {
    // Each of 400 sizes is found by reading again those before it, which
    // have several sizes: some 80 000 elements, and no more.
    let fields = "  - id: n
    type: u2
  - id: a
    type: piece
    repeat: expr
    repeat-expr: n
  - id: b
    size: a[_index].v
    repeat: expr
    repeat-expr: n
";
    let plan = lowered(&showing(fields, "1", PIECE)).plan;
    let count = 400u16;
    let mut input = count.to_le_bytes().to_vec();
    (0..count).for_each(|at| match at % 2 {
        0 => input.extend(b"\x00\x01"),
        _ => input.extend(b"\x01a\x02"),
    });
    input.extend([0; 601]);
    let (answer, work) = plan::run_counted(&plan, &input);
    let parsed = answer.unwrap().expect("no match");
    assert_eq!(parsed.end, input.len());
    assert!(work.ops < 80_200 * 12, "{work:?}");
}

#[test]
fn what_an_array_cannot_be_asked_yet_is_refused_by_name() {
    let types = "instances:
  far:
    pos: 0
    type: u1
    repeat: expr
    repeat-expr: 2
types:
  piece:
    seq:
      - id: v
        type: u1
  given:
    params:
      - id: p
        type: piece[]
    seq:
      - id: y
        size: p[0].v
";
    let of = |value: &str| {
        let fields = "  - id: n
    type: u1
  - id: raw
    size: 4
  - id: text
    type: str
    size: 4
    encoding: ASCII
  - id: a
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: pieces
    type: piece
    repeat: expr
    repeat-expr: 2
  - id: either
    type:
      switch-on: n
      cases:
        1: piece
        2: u1
    repeat: expr
    repeat-expr: 2
  - id: strings
    type: strz
    encoding: ASCII
    repeat: expr
    repeat-expr: 2
  - id: reals
    type: f4
    repeat: expr
    repeat-expr: 2
";
        refused(&showing(fields, value, types))
    };
    for (value, expected) in [
        ("strings.min", "expr/array: min of strings"),
        ("reals.max", "expr/a float where an integer is wanted"),
        ("a.length", "expr/array: length"),
        ("a", "expr/an array as a value"),
        ("a[0].foo", "expr/method: foo"),
        ("a[raw]", "expr/bytes as a value"),
        ("pieces[0]", "expr/a structure as a value"),
        ("pieces.last", "expr/a structure as a value"),
        ("pieces[0].nope", "expr/name not found"),
        ("either[0].v", "expr/field of a choice of types"),
        ("strings[0]", "expr/element that is a string"),
        ("strings[n]", "expr/element that is a string"),
        ("reals.last", "expr/a float where an integer is wanted"),
        ("text[0]", "expr/element of a string"),
        ("n[0]", "expr/element of an array"),
        ("far.sum", "expr/array: sum"),
        (
            "pieces[0].as<t>.n",
            "expr/cast to a type that is never read there",
        ),
        (
            "raw.as<piece>[0].v",
            "expr/cast to a type that is never read there",
        ),
        (
            "a[0] == \"a\" ? 1 : 2",
            "expr/a number compared with a string",
        ),
        (
            "pieces[0] == \"a\" ? 1 : 2",
            "expr/a structure compared with a string",
        ),
        ("rest[0]", "expr/field that is not read yet"),
    ] {
        let found = of(value);
        assert!(
            found.contains(&format!("t/x: {expected}"))
                || found == [format!("t::piece: {expected}")],
            "{value}: {found:?}"
        );
        assert_eq!(found.len(), 1, "{value}: {found:?}");
    }

    let later = |lines: &str| {
        refused(&format!(
            "meta:\n  id: t\nseq:\n{lines}  - id: z\n    type: u1\n    repeat: eos\n"
        ))
    };
    for lines in [
        "  - id: x\n    size: z[0]\n",
        "  - id: x\n    size: z.size\n",
        "  - id: x\n    type: u1\n    repeat: expr\n    repeat-expr: x.size\n",
    ] {
        assert_eq!(
            later(lines),
            ["t/x: expr/field that is not read yet"],
            "{lines}"
        );
    }

    // So many numbers kept at most, those read again included.
    let mut sum: Vec<String> = (0..MAX_KEPT).map(|at| format!("a[{at}]")).collect();
    while sum.len() > 4 {
        let fours = sum.chunks(4).map(|part| format!("({})", part.join(" + ")));
        sum = fours.collect();
    }
    assert_eq!(of(&sum.join(" + ")), ["t: type/more than 32 values kept"]);
}

#[test]
fn arrays_that_take_from_one_another_do_not_grow_without_end() {
    // Each element takes two of the array before: read again all the way,
    // the last would read two to the power of forty.
    let mut fields = String::from("  - id: a0\n    type: link(0)\n    repeat: eos\n");
    for at in 1..40 {
        let before = at - 1;
        fields.push_str(&format!(
            "  - id: a{at}\n    type: 'link(a{before}[0].total + a{before}[1].total)'\n    repeat: eos\n"
        ));
    }
    let found = refused(&showing(&fields, "a39[0].total", LINK));
    // Each array that would read too many is told, and the numbers that
    // they are found with are too many as well.
    let again = "expr/more than 32 elements read again for one";
    let kept = "type/more than 32 values kept";
    assert!(found.iter().any(|one| one.ends_with(again)), "{found:?}");
    let told = |one: &String| one.ends_with(again) || one.ends_with(kept);
    assert!(found.iter().all(told), "{found:?}");
}

#[test]
fn an_element_of_a_parameter_is_refused_by_name() {
    let types = "types:
  given:
    params:
      - id: p
        type: u1
    seq:
      - id: y
        size: p[0]
";
    let fields = "  - id: n\n    type: given(1)\n";
    assert_eq!(
        refused(&showing(fields, "1", types)),
        ["t::given/y: expr/element of a parameter"]
    );
}

#[test]
fn an_array_may_be_an_instance_read_at_a_position() {
    let types = "instances:
  a:
    pos: at
    type: u1
    repeat: expr
    repeat-expr: 3
  p:
    pos: a[0]
    type: 'link(_index != 0 ? p[_index - 1].total : 0)'
    repeat: until
    repeat-until: _.v == 9
  s:
    pos: a.last
    size: 8
    type: piece
    repeat: expr
    repeat-expr: 1
  w:
    pos: a.last
    type: piece
    repeat: expr
    repeat-expr: a[1]
  over:
    value: '_io.pos > 0 ? 2 : 1'
types:
  link:
    params:
      - id: before
        type: u4
    seq:
      - id: v
        type: u1
    instances:
      total:
        value: before + v
  piece:
    seq:
      - id: len
        type: u1
      - id: data
        size: len
      - id: v
        type: u1
    instances:
      whole:
        value: _io.size
  below:
    seq:
      - id: y
        size: 0
    instances:
      some:
        value: _parent.w[_parent.at - 39].v + _root.a.size
";
    let fields = "  - id: at\n    type: u1\n  - id: below\n    type: below\n";
    let mut input = vec![0; 60];
    input[0] = 40;
    input[40..43].copy_from_slice(&[43, 2, 46]);
    input[43..46].copy_from_slice(&[1, 4, 9]);
    input[46..52].copy_from_slice(&[2, b'a', b'b', 7, 0, 11]);
    for (value, expected) in [
        ("a[1]", Some(2)),
        ("a[at - 38] - 40", Some(6)),
        ("a.size + p.size * 4", Some(15)),
        ("p.last.total", Some(14)),
        ("p[at - 39].total", Some(5)),
        ("p[1].total", Some(5)),
        ("w[0].v", Some(7)),
        ("w[at - 39].v", Some(11)),
        ("w.last.v", Some(11)),
        ("s[0].v + s[0].whole", Some(15)),
        ("w[1].whole - 50", Some(10)),
        ("a[3]", None),
        ("w[at - 38].v", None),
        ("at == 40 ? 3 : a[3]", Some(3)),
        ("a[over - 1]", Some(2)),
    ] {
        let plan = lowered(&showing(fields, value, types)).plan;
        assert_eq!(shown(&plan, &input), expected, "{value}");
    }
    // The array is read once, where it is, and an element is recorded once.
    let plan = lowered(&showing(fields, "a[at - 39]", types)).plan;
    let found = read(&plan, &input);
    for once in ["t/a 40..43,", "t/a 41..42,", "t/w 46..52,"] {
        assert_eq!(found.matches(once).count(), 1, "{once} {found}");
    }

    // From another structure, above and before.
    let above = format!("{fields}  - id: z\n    type: z\n");
    let types = format!(
        "{types}  z:
    seq:
      - id: one
        size: _root.w[_root.at - 39].v
      - id: two
        size: _parent.p[_parent.at - 39].total
      - id: three
        size: _root.p[0].total
"
    );
    // They are read before the field that needs them.
    let plan = lowered(&showing(&above, "1", &types)).plan;
    let found = read(&plan, &input);
    for span in ["t::z/one 1..12", "t::z/two 12..17", "t::z/three 17..18"] {
        assert!(found.contains(span), "{span} {found}");
    }
}

#[test]
fn an_array_may_be_read_in_the_stream_of_another_structure() {
    let types = "types:
  box:
    seq:
      - id: k
        type: u1
      - id: data
        size-eos: true
  user:
    seq:
      - id: len
        type: u1
    instances:
      a:
        io: _parent.box._io
        pos: 1
        type: piece
        repeat: expr
        repeat-expr: 2
      n:
        io: _parent.box._io
        pos: 1
        type: u1
        repeat: eos
      second:
        value: a[len].v * 10 + a[len].whole
  piece:
    seq:
      - id: len
        type: u1
      - id: data
        size: len
      - id: v
        type: u1
      - size: 0
        if: whole < 0
    instances:
      # Asked for by the piece itself: `a` leaves its stream where it was.
      whole:
        value: _io.size + _io.pos
";
    // The two streams do not start at the same place.
    let fields = "  - id: first
    type: u1
  - id: box
    type: box
    size: 6
  - id: user
    type: user
";
    // The box holds two pieces: (1, a, 2) and (0, 3). The user says 1.
    let input = long(b"\xff\x02\x01a\x02\x00\x03\x01");
    for (value, expected) in [
        // v is 3, the box is 6 long, and the second piece ends it.
        ("user.a[user.len].v", 3),
        ("user.a[user.len].whole", 12),
        ("user.a[0].whole", 10),
        ("user.second", 42),
        ("user.a.last.v", 3),
        ("user.n[user.len + 1]", 2),
        ("user.n.size", 5),
        ("user.a.size", 2),
    ] {
        let plan = lowered(&showing(fields, value, types)).plan;
        assert_eq!(shown(&plan, &input), Some(expected), "{value}");
    }
}

#[test]
fn an_array_may_be_in_an_instance_that_nothing_else_names() {
    let types = "instances:
  far:
    pos: 4
    type: list
types:
  list:
    seq:
      - id: a
        type: u1
        repeat: expr
        repeat-expr: 3
";
    let fields = "  - id: n\n    type: u1\n";
    let input = long(b"\x02\x00\x00\x00\x05\x06\x07");
    for (value, expected) in [("far.a[n]", 7), ("far.a[1]", 6), ("far.a.size", 3)] {
        let plan = lowered(&showing(fields, value, types)).plan;
        assert_eq!(shown(&plan, &input), Some(expected), "{value}");
    }
}

#[test]
fn an_element_of_an_instance_is_the_same_field_when_it_is_read_again() {
    let types = "instances:
  other:
    pos: 1
    type: u1
  here:
    value: _io.pos
  a:
    pos: 4
    type: with(here)
    repeat: expr
    repeat-expr: 1
types:
  with:
    params:
      - id: p
        type: u4
    seq:
      - id: v
        type: u1
    instances:
      sum:
        value: p * 10 + v
";
    let fields = "  - id: n\n    type: u1\n";
    let input = long(b"\x00\x00\x00\x00\x05");
    let found = lowered(&showing(fields, "a[n].sum", types));
    // What it takes is worked out where it is, not where it is asked for.
    assert_eq!(shown(&found.plan, &input), Some(45));
    let of_a = found.fields.iter().filter(|field| field.name == "a");
    assert!(of_a.clone().count() > 0);
    for field in of_a {
        assert_eq!(field.instance, Some(2), "{field:?}");
    }
}

#[test]
fn slots_are_used_again_from_one_instance_to_the_next() {
    let one = |index| format!("  i{index}:\n    pos: a[n] + a[n + 1]\n    size: 1\n");
    let types = format!("instances:\n{}", (0..20).map(one).collect::<String>());
    let found = lowered(&showing(NUMBERS, "1", &types));
    assert_eq!(found.unread, [""; 0]);
}

#[test]
fn an_instance_that_depends_on_the_position_takes_an_element_from_there() {
    let types = "instances:
  here:
    value: a[_io.pos - 7]
";
    let plan = lowered(&showing(NUMBERS, "here", types)).plan;
    assert_eq!(shown(&plan, &long(b"\x03\x05\0\x06\0\x07\0")), Some(5));
    // There is no element before the first, nor after the last.
    assert_eq!(shown(&plan, &long(b"\x02\x05\0\x06\0")), None);
    assert_eq!(shown(&plan, &long(&[9; 1])), None);
}

#[test]
fn an_element_that_would_be_read_again_inside_itself_is_written_down() {
    // Read again, each element would read again all those before it, which
    // would each read again those before them.
    let endless = "meta:
  id: t
seq:
  - id: a
    type: part(_index)
    repeat: eos
types:
  part:
    params:
      - id: i
        type: s4
    seq:
      - id: v
        type: u1
      - id: w
        size: 'i > 1 ? _parent.a[i - 2].v : 0'
";
    let plan = lowered(endless).plan;
    let found = read(&plan, b"\x01\x02\0a\x01bc");
    let given = |of: &str| found.matches(of).count();
    assert_eq!(given("t::part/v"), 4, "{found}");
    for span in ["w 1..1", "w 2..2", "w 3..4", "w 5..7"] {
        assert!(found.contains(&format!("t::part/{span}")), "{span} {found}");
    }
    // The same said where the array is.
    let direct = CHAIN
        .replace("a[_index - 1]", "a[_index - 2]")
        .replace("_index != 0", "_index > 1");
    let plan = lowered(&showing(&direct, "a.last.total", LINK)).plan;
    assert_eq!(shown(&plan, &long(b"\x04\x01\x02\x03\x04")), Some(6));
    // An element that takes from what holds it, when that is itself in an
    // element that the rounds choose.
    let types = "types:
  row:
    seq:
      - id: k
        type: u1
      - id: cells
        type: cell(k)
        repeat: expr
        repeat-expr: 2
  cell:
    params:
      - id: p
        type: u1
    seq:
      - id: v
        type: u1
";
    let fields = "  - id: rows
    type: row
    repeat: expr
    repeat-expr: 2
  - id: y
    size: rows[_index].cells[_index].v
    repeat: expr
    repeat-expr: 2
";
    let plan = lowered(&showing(fields, "1", types)).plan;
    assert_eq!(shown(&plan, &long(b"\x09\x01\x02\x09\x03\x04")), Some(1));
    // One that takes nothing is read again.
    let nothing = types
        .replace("cell(k)", "cell")
        .replace("    params:\n      - id: p\n        type: u1\n", "");
    let plan = lowered(&showing(fields, "1", &nothing)).plan;
    assert_eq!(shown(&plan, &long(b"\0\x01\x02\0\x03\x04")), Some(1));
}
