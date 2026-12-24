//! Casts in the expressions of descriptions, `x.as<type>`, lowered to plans,
//! and the plans run on bytes by the reference engine.

use trame_core::expr::{Expr, MAX_DEPTH};
use trame_core::lower::{Lowered, Unsupported, lower};
use trame_core::model::{InstanceBody, Library, What};
use trame_core::plan::{self, Plan};
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![vec![]],
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| panic!("{source}\nrefused: {refused:?}"))
}

fn refused(source: &str) -> Vec<String> {
    match lower(&library(source)) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// How many bytes each field `t/x` takes, which is how the descriptions here
/// show numbers. Nothing when the input does not match.
fn all_shown(plan: &Plan, input: &[u8]) -> Option<Vec<u64>> {
    let parsed = plan::run(plan, input).unwrap()?;
    let is = |span: &&plan::Span| plan.fields[span.field as usize].ends_with("/x");
    let found = parsed.spans.iter().filter(is);
    Some(found.map(|span| span.end - span.start).collect())
}

/// The same for the only one.
fn shown(plan: &Plan, input: &[u8]) -> Option<u64> {
    let found = all_shown(plan, input)?;
    assert_eq!(found.len(), 1);
    Some(found[0])
}

/// A description that reads `fields`, then shows the number `value`.
fn showing(fields: &str, value: &str, rest: &str) -> String {
    format!(
        "meta:\n  id: t\n  endian: le\nseq:\n{fields}  - id: x\n    size: '{value}'\n  \
         - id: rest\n    size-eos: true\n{rest}"
    )
}

/// These bytes, then enough of them for a number to be shown.
fn long(bytes: &[u8]) -> Vec<u8> {
    [bytes, &[0; 64]].concat()
}

// Numbers.

#[test]
fn a_number_keeps_its_value_or_does_not_fit() {
    let types = [
        ("u1", 0, 0xff),
        ("s1", -0x80, 0x7f),
        ("u2", 0, 0xffff),
        ("s2", -0x8000, 0x7fff),
        ("u4", 0, 0xffff_ffff),
        ("s4", -0x8000_0000, 0x7fff_ffff),
        // The order is that of the bytes, which are not read again.
        ("u2le", 0, 0xffff),
        ("s4be", -0x8000_0000, 0x7fff_ffff),
        // Eight bytes hold every number of a plan.
        ("u8", i64::MIN, i64::MAX),
        ("s8", i64::MIN, i64::MAX),
    ];
    for (ty, min, max) in types {
        let plan = lowered(&showing(
            "  - id: v\n    type: s8\n",
            &format!("v.as<{ty}> == v ? 1 : 2"),
            "",
        ))
        .plan;
        let around = [min, max, 0]
            .into_iter()
            .flat_map(|at: i64| [at.wrapping_sub(1), at, at.wrapping_add(1)]);
        for value in around.chain([i64::MIN, i64::MAX]) {
            // Seen without a sign, a negative number is another one.
            let same = if ty == "u8" && value < 0 { 2 } else { 1 };
            let expected = (min <= value && value <= max).then_some(same);
            let input = long(&value.to_le_bytes());
            assert_eq!(shown(&plan, &input), expected, "{value}.as<{ty}>");
        }
    }
}

#[test]
fn eight_bytes_seen_with_a_sign_or_without_are_the_same_64_bits() {
    // -1 as `u8` is 2^64 - 1, and the other way round.
    for (from, to) in [("s8", "u8"), ("u8", "s8")] {
        for endian in ["le", "be"] {
            let source = showing(
                &format!("  - id: v\n    type: {from}{endian}\n"),
                &format!("v.as<{to}> + 6"),
                "",
            );
            let plan = lowered(&source).plan;
            assert_eq!(shown(&plan, &long(&[0xff; 8])), Some(5), "{from} {to}");
        }
    }
    // Nothing is added to the plan for them.
    let plan = |value: &str| lowered(&showing("  - id: v\n    type: s4\n", value, "")).plan;
    assert_eq!(plan("v.as<u8>.as<s8> + 1"), plan("v + 1"));
}

#[test]
fn a_cast_number_is_a_number_like_another() {
    let fields = "  - id: a
    type: u2
  - id: b
    type: s1
  - id: list
    type: u2
    repeat: expr
    repeat-expr: 2
";
    let of = |value: &str| lowered(&showing(fields, value, "")).plan;
    let input = long(b"\x05\0\xfe\x03\0\x00\x01");
    for (value, expected) in [
        ("a.as<u1>", Some(5)),
        ("a.as<u1>.to_i", Some(5)),
        ("(a + b).as<u1>", Some(3)),
        ("(a * -1).as<s1> + 6", Some(1)),
        ("b.as<u1>", None),
        ("b.as<s2> + 9", Some(7)),
        ("list[0].as<u1>", Some(3)),
        ("list[1].as<u1>", None),
        ("list[(a - 5).as<u1>]", Some(3)),
        ("list.size.as<u1>", Some(2)),
        ("_io.pos.as<u4>", Some(7)),
        // Only where it is looked for.
        ("b >= 0 ? b.as<u1> : 4", Some(4)),
        ("b < 0 ? 4 : b.as<u1>", Some(4)),
        ("b < 0 ? b.as<u1> : 4", None),
        ("b < 0 or b.as<u1> == 1 ? 6 : 7", Some(6)),
        ("b > 0 and b.as<u1> == 1 ? 6 : 7", Some(7)),
        ("b < 0 and b.as<u1> == 1 ? 6 : 7", None),
        // -2 seen without a sign is 2^64 - 2.
        ("b.as<u8> == b ? 8 : 9", Some(9)),
        ("b.as<u8>.as<s8> == b ? 8 : 9", Some(8)),
    ] {
        assert_eq!(shown(&of(value), &input), expected, "{value}");
    }
}

#[test]
fn a_number_is_cast_wherever_a_description_has_an_expression() {
    // A size, a count, a condition, a check, the end of a repetition and
    // an argument.
    let of = |fields: &str| {
        let sub = "types:\n  sub:\n    params:\n      - id: p\n        type: u1\n    seq:\n      \
                   - id: x\n        size: p\n";
        lowered(&format!(
            "meta:\n  id: t\n  endian: le\nseq:\n  - id: n\n    type: s2\n{fields}{sub}"
        ))
        .plan
    };
    let end = |fields: &str, input: &[u8]| {
        let parsed = plan::run(&of(fields), &long(input)).unwrap();
        parsed.map(|parsed| parsed.end)
    };
    for (fields, expected) in [
        ("  - size: n.as<u1>\n", 4),
        (
            "  - type: u2\n    repeat: expr\n    repeat-expr: n.as<u1>\n",
            6,
        ),
        ("  - type: u4\n    if: n.as<u1> == 2\n", 6),
        ("  - type: u1\n    valid: (n - 2).as<u1>\n", 3),
        ("  - type: u1\n    valid:\n      max: n.as<u1>\n", 3),
        ("  - type: u1\n    valid:\n      min: (n - 2).as<u1>\n", 3),
        ("  - type: u1\n    valid:\n      any-of: [n.as<u1>, 0]\n", 3),
        (
            "  - type: u1\n    valid:\n      expr: _.as<u1> == (n - 2).as<u1>\n",
            3,
        ),
        (
            "  - type: u1\n    repeat: until\n    repeat-until: _index.as<u1> == n.as<u1>\n",
            5,
        ),
        ("  - type: sub(n.as<u1>)\n", 4),
        (
            "  - type:\n      switch-on: n.as<u1>\n      cases:\n        2: u4\n",
            6,
        ),
    ] {
        assert_eq!(end(fields, b"\x02\0"), Some(expected), "{fields}");
        // 256 is no `u1`.
        assert_eq!(end(fields, b"\0\x01"), None, "{fields}");
    }
}

#[test]
fn a_cast_handed_to_another_structure_fails_only_where_it_is_used() {
    // Above, below, and in an instance under an `if`.
    let source = "meta:
  id: t
seq:
  - id: big
    type: u1
  - id: head
    type: head
  - id: body
    type: body
  - id: x
    size: 'big == 0 ? head.low : 3'
instances:
  low:
    value: (head.n - 1).as<u1>
  sometimes:
    value: (head.n + 254).as<u1>
    if: big == 2
types:
  head:
    seq:
      - id: n
        type: u1
    instances:
      low:
        value: (n - 4).as<u1>
  body:
    seq:
      - id: x
        size: '_root.big == 0 ? _parent.low : _parent.sometimes > 255 ? 1 : 2'
";
    let plan = lowered(source).plan;
    let shown = |input: &[u8]| all_shown(&plan, &long(input));
    assert_eq!(shown(b"\0\x05"), Some(vec![4, 1]));
    // `n - 4` is below 0, and is only used when `big` is 0.
    assert_eq!(shown(b"\0\x02"), None);
    assert_eq!(shown(b"\x01\x02"), Some(vec![1, 3]));
    // So is `n - 1`.
    assert_eq!(shown(b"\0\0"), None);
    assert_eq!(shown(b"\x01\0"), Some(vec![2, 3]));
    // The instance is worked out when its `if` holds.
    assert_eq!(shown(b"\x02\x02"), None);
    assert_eq!(shown(b"\x02\0"), Some(vec![2, 3]));
}

// Structures.

/// A field with a choice of types, by the byte before it, and two of them.
const FIELDS: &str = "  - id: kind
    type: u1
  - id: body
    type:
      switch-on: kind
      cases:
        1: one
        2: two
        3: one
";

const TYPES: &str = "types:
  one:
    seq:
      - id: a
        type: u1
      - id: b
        type: u2
  two:
    seq:
      - id: name
        type: str
        size: 2
        encoding: ASCII
      - id: raw
        size: 2
      - id: n
        type: u1
      - id: list
        type: u1
        repeat: expr
        repeat-expr: n
      - id: items
        type: one
        repeat: expr
        repeat-expr: n
    instances:
      twice:
        value: n * 2
      at:
        pos: 0
        type: u1
";

#[test]
fn a_member_is_that_of_the_type_that_was_read() {
    let of = |value: &str| lowered(&showing(FIELDS, value, TYPES)).plan;
    let one = long(b"\x01\x05\x02\0");
    let same = long(b"\x03\x06\x02\0");
    let two = long(b"\x02abcd\x02\x07\x08\x01\x02\0\x03\x04\0");
    let other = long(b"\x09");
    for (value, [first, third, second]) in [
        ("body.as<one>.a", [Some(5), Some(6), None]),
        ("body.as<one>.a + body.as<one>.b", [Some(7), Some(8), None]),
        ("body.as<two>.n", [None, None, Some(2)]),
        ("body.as<two>.twice", [None, None, Some(4)]),
        ("body.as<two>.at", [None, None, Some(2)]),
        // Either, where the one that was read is asked.
        (
            "kind == 2 ? body.as<two>.n : body.as<one>.a",
            [Some(5), Some(6), Some(2)],
        ),
        // Strings and bytes compared with constants.
        ("body.as<two>.name == \"ab\" ? 1 : 3", [None, None, Some(1)]),
        ("body.as<two>.name != \"zz\" ? 1 : 3", [None, None, Some(1)]),
        (
            "body.as<two>.raw == [0x63, 0x64] ? 1 : 3",
            [None, None, Some(1)],
        ),
        // Arrays and their elements.
        ("body.as<two>.list.size", [None, None, Some(2)]),
        ("body.as<two>.list[0]", [None, None, Some(7)]),
        ("body.as<two>.list.first", [None, None, Some(7)]),
        ("body.as<two>.list.last", [None, None, Some(8)]),
        ("body.as<two>.list[kind - 1]", [None, None, Some(8)]),
        ("body.as<two>.list[2]", [None, None, None]),
        ("body.as<two>.items[1].a", [None, None, Some(3)]),
        ("body.as<two>.items[kind - 1].b", [None, None, Some(4)]),
        ("body.as<two>.items.last.b", [None, None, Some(4)]),
        // The stream, and a size that is known before anything is read.
        ("body.as<one>._io.size - 60", [Some(8), Some(8), None]),
        ("body.as<one>.b._sizeof", [Some(2), Some(2), Some(2)]),
        // A cast on a cast, and on what has only one type.
        ("body.as<one>.as<one>.a", [Some(5), Some(6), None]),
        ("body.as<one>.as<two>.n", [None, None, None]),
        ("body.as<two>.items[1].as<one>.a", [None, None, Some(3)]),
    ] {
        let plan = of(value);
        assert_eq!(shown(&plan, &one), first, "{value}");
        assert_eq!(shown(&plan, &same), third, "{value}");
        assert_eq!(shown(&plan, &two), second, "{value}");
        // No case at all: nothing was read.
        let known = value.ends_with("_sizeof").then_some(2);
        assert_eq!(shown(&plan, &other), known, "{value}");
    }
}

#[test]
fn a_member_is_found_only_where_it_is_looked_for() {
    let of = |value: &str| lowered(&showing(FIELDS, value, TYPES)).plan;
    for value in [
        "kind == 1 ? body.as<one>.a : 9",
        "kind != 1 ? 9 : body.as<one>.a",
        "kind == 1 and body.as<one>.a == 5 ? 5 : 9",
        "kind != 1 or body.as<one>.a != 5 ? 9 : 5",
    ] {
        let plan = of(value);
        assert_eq!(shown(&plan, &long(b"\x01\x05\0\0")), Some(5), "{value}");
        assert_eq!(shown(&plan, &long(b"\x09")), Some(9), "{value}");
    }
}

#[test]
fn a_choice_that_was_not_read_or_was_left_as_bytes_has_no_type() {
    let body = "  - id: kind
    type: u1
  - id: body
    size: 2
    if: kind != 0
    type:
      switch-on: kind
      cases:
        1: one
";
    let types = "types:\n  one:\n    seq:\n      - id: a\n        type: u1\n";
    let plan = lowered(&showing(body, "body.as<one>.a", types)).plan;
    assert_eq!(shown(&plan, &long(b"\x01\x05\0")), Some(5));
    assert_eq!(shown(&plan, &long(b"\0")), None);
    assert_eq!(shown(&plan, &long(b"\x02\x05\0")), None);
    // Its stream is the bytes it was given.
    let plan = lowered(&showing(body, "body.as<one>._io.size", types)).plan;
    assert_eq!(shown(&plan, &long(b"\x01\x05\0")), Some(2));
    assert_eq!(shown(&plan, &long(b"\x02\x05\0")), None);

    // A default is a case like another.
    let body = body.replace("        1: one", "        1: u4\n        _: one");
    let plan = lowered(&showing(&body, "body.as<one>.a", types)).plan;
    assert_eq!(shown(&plan, &long(b"\x02\x05\0")), Some(5));
    assert_eq!(shown(&plan, &long(b"\0")), None);
}

/// Elements of a kind and a body, which is of the type the kind says.
const ENTRIES: &str = "  - id: which
    type: u1
  - id: entries
    type: entry
    repeat: expr
    repeat-expr: 3
";

const ENTRY: &str = "types:
  entry:
    seq:
      - id: kind
        type: u1
      - id: body
        type:
          switch-on: kind
          cases:
            1: one
            2: two
  one:
    seq:
      - id: a
        type: u1
  two:
    seq:
      - id: name
        type: strz
        encoding: ASCII
      - id: b
        type: u1
      - id: list
        type: u1
        repeat: expr
        repeat-expr: 2
";

#[test]
fn a_cast_goes_through_an_element_of_an_array() {
    let of = |value: &str| lowered(&showing(ENTRIES, value, ENTRY)).plan;
    let input = |which: u8| {
        let entries = b"\x01\x05\x02ab\0\x06\x07\x08\x01\x09";
        long(&[&[which], &entries[..]].concat())
    };
    for (value, expected) in [
        ("entries[which].body.as<one>.a", [Some(5), None, Some(9)]),
        ("entries[which].body.as<two>.b", [None, Some(6), None]),
        (
            "entries[which].body.as<two>.name == \"ab\" ? 1 : 2",
            [None, Some(1), None],
        ),
        ("entries[which].body.as<two>.list[1]", [None, Some(8), None]),
        (
            "entries[which].body.as<two>.list[which]",
            [None, Some(8), None],
        ),
        (
            "entries[which].body.as<two>.list.size",
            [None, Some(2), None],
        ),
        ("entries.first.body.as<one>.a", [Some(5); 3]),
        ("entries.last.body.as<one>.a", [Some(9); 3]),
        ("entries.last.body.as<two>.b", [None; 3]),
        (
            "which == 1 ? entries[which].body.as<two>.b : 3",
            [Some(3), Some(6), Some(3)],
        ),
    ] {
        let plan = of(value);
        for (which, expected) in expected.into_iter().enumerate() {
            let found = shown(&plan, &input(which as u8));
            assert_eq!(found, expected, "{value}, {which}");
        }
        // Outside the array.
        if value.starts_with("entries[which]") {
            assert_eq!(shown(&plan, &input(3)), None, "{value}");
        }
    }
}

#[test]
fn the_elements_of_an_array_may_be_of_several_types() {
    let fields = "  - id: which
    type: u1
  - id: kinds
    type: u1
    repeat: expr
    repeat-expr: 3
  - id: bodies
    type:
      switch-on: kinds[_index]
      cases:
        1: one
        2: two
        3: u4
    repeat: expr
    repeat-expr: 3
";
    let types = "types:
  one:
    seq:
      - id: a
        type: u1
  two:
    seq:
      - id: b
        type: u2
";
    let of = |value: &str| lowered(&showing(fields, value, types)).plan;
    let input = |which: u8| long(&[&[which], &b"\x01\x02\x01\x05\x06\0\x07"[..]].concat());
    for (value, expected) in [
        ("bodies[which].as<one>.a", [Some(5), None, Some(7)]),
        ("bodies[which].as<two>.b", [None, Some(6), None]),
        ("bodies.last.as<one>.a", [Some(7); 3]),
        ("bodies.last.as<two>.b", [None; 3]),
        ("bodies.first.as<one>.a", [Some(5); 3]),
    ] {
        let plan = of(value);
        for (which, expected) in expected.into_iter().enumerate() {
            let found = shown(&plan, &input(which as u8));
            assert_eq!(found, expected, "{value}, {which}");
        }
    }
    // The last one is a number: the type of the one before it is forgotten.
    let plan = of("bodies.last.as<one>.a");
    assert_eq!(shown(&plan, &long(b"\0\x01\x01\x03\x05\x06\0\0\0\0")), None);
}

#[test]
fn an_element_left_as_bytes_is_of_no_type() {
    let fields = "  - id: kinds
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: bodies
    size: 1
    type:
      switch-on: kinds[_index]
      cases:
        1: one
    repeat: expr
    repeat-expr: 2
";
    let types = "types:\n  one:\n    seq:\n      - id: a\n        type: u1\n";
    for value in ["bodies.last.as<one>.a", "bodies[kinds.size - 1].as<one>.a"] {
        let plan = lowered(&showing(fields, value, types)).plan;
        assert_eq!(shown(&plan, &long(b"\x01\x01\x04\x05")), Some(5));
        assert_eq!(shown(&plan, &long(b"\x01\x09\x04\x05")), None);
    }
}

#[test]
fn what_an_element_does_not_use_of_the_one_before_it_is_asked_later() {
    // `v` is only used by `x`: reading the elements does not need it. What
    // `y` leaves in the slots is what says that a `two` was read: no
    // element is before the first.
    let source = "meta:
  id: t
seq:
  - id: which
    type: u1
  - id: kinds
    type: u1
    repeat: expr
    repeat-expr: 4
  - id: items
    type:
      switch-on: kinds[_index]
      cases:
        1: two
        2: one
    repeat: expr
    repeat-expr: 4
  - id: y
    size: 'which == 9 ? 0 : items[1].as<two>.c'
  - id: x
    size: items[which].as<one>.v
instances:
  prev:
    value: items[_index - 1].as<two>.b
types:
  one:
    seq:
      - id: a
        type: u1
    instances:
      v:
        value: _parent.prev
  two:
    seq:
      - id: b
        type: u1
    instances:
      c:
        value: b.as<s1>
";
    let plan = lowered(source).plan;
    let input = |which: u8| long(&[&[which], &b"\x02\x01\x02\x02\x09\x02\x09\x09"[..]].concat());
    let found: Vec<_> = (0..5).map(|which| shown(&plan, &input(which))).collect();
    assert_eq!(found, [None, None, Some(2), None, None]);
}

#[test]
fn a_cast_is_written_again_for_who_names_it_from_elsewhere() {
    // An array that an instance names through a cast, and elements whose
    // arguments are casts, read again from outside the structure that has
    // them.
    let source = "meta:
  id: t
seq:
  - id: which
    type: u1
  - id: holder
    type: holder
  - id: y
    size: holder.table[which]
  - id: x
    size: holder.items[which].a
types:
  holder:
    seq:
      - id: kind
        type: u1
      - id: body
        type:
          switch-on: kind
          cases:
            1: one
            2: two
      - id: items
        type: item(kind.as<u1>, body.as<one>.b._sizeof + 0, body.as<one>.a)
        repeat: expr
        repeat-expr: 2
    instances:
      table:
        value: body.as<one>.list
    types:
      one:
        seq:
          - id: a
            type: u1
          - id: b
            type: u2le
          - id: list
            type: u1
            repeat: expr
            repeat-expr: 2
      two:
        seq:
          - id: a
            type: u1
      item:
        params:
          - id: p
            type: u1
          - id: q
            type: u1
          - id: r
            type: u1
        seq:
          - id: pad
            size: p + q + r
          - id: a
            type: u1
";
    let plan = lowered(source).plan;
    let input = |which: u8, kind: u8| {
        let rest = b"\x01\0\0\x03\x02\0\0\0\0\x07\0\0\0\0\x08";
        long(&[&[which, kind], &rest[..]].concat())
    };
    assert_eq!(shown(&plan, &input(0, 1)), Some(7));
    assert_eq!(shown(&plan, &input(1, 1)), Some(8));
    assert_eq!(shown(&plan, &input(2, 1)), None);
    assert_eq!(shown(&plan, &input(0, 2)), None);
}

#[test]
fn an_element_knows_what_the_one_before_it_was_read_as() {
    // The size of each element is what the one before it says, when it is a
    // `one`.
    let source = "meta:
  id: t
seq:
  - id: which
    type: u1
  - id: items
    type:
      switch-on: '_index == 1 ? 2 : 1'
      cases:
        1: one('_index == 0 ? 1 : items[_index - 1].as<two>.b')
        2: two('items[_index - 1].as<one>.a')
    repeat: expr
    repeat-expr: 3
  - id: x
    size: items[which].as<one>.a
types:
  one:
    params:
      - id: p
        type: u1
    seq:
      - id: a
        type: u1
      - id: pad
        size: p
  two:
    params:
      - id: p
        type: u1
    seq:
      - id: b
        type: u1
      - id: pad
        size: p
"
    .replace("one('", "'one(")
    .replace("two('", "'two(")
    .replace("')\n", ")'\n");
    let plan = lowered(&source).plan;
    let input = |which: u8| {
        let items = b"\x02\0\x03\0\0\x04\0\0\0";
        long(&[&[which], &items[..]].concat())
    };
    assert_eq!(shown(&plan, &input(0)), Some(2));
    assert_eq!(shown(&plan, &input(1)), None);
    assert_eq!(shown(&plan, &input(2)), Some(4));
    let end = plan::run(&plan, &input(2)).unwrap().unwrap().end;
    assert_eq!(end, 1 + 9 + 4);

    // The one before it is never of that type.
    let wrong = source.replace("items[_index - 1].as<two>.b", "items[_index - 1].as<one>.a");
    assert_ne!(wrong, source);
    assert_eq!(shown(&lowered(&wrong).plan, &input(0)), None);
}

#[test]
fn a_repetition_ends_on_a_cast_of_the_element_just_read() {
    let source = "meta:
  id: t
seq:
  - id: items
    type:
      switch-on: _io.size - _io.pos == 6
      cases:
        true: two
        false: one
    repeat: until
    repeat-until: _.as<one>.a == 0
  - id: x
    size: 1
types:
  one:
    seq:
      - id: a
        type: u1
  two:
    seq:
      - id: b
        type: u1
";
    let plan = lowered(source).plan;
    assert_eq!(shown(&plan, b"\x01\x02\0\0"), Some(1));
    // An element that is a `two` has no `a`.
    assert_eq!(shown(&plan, b"\x01\x02\x03\0\0\0\0\0"), None);
    assert_eq!(shown(&plan, b"\0\0\0\0\0\0\0\0"), Some(1));
}

#[test]
fn a_cast_is_handed_down_and_given_back() {
    // Through `_root` and `_parent`, by name and as an argument, and through
    // an instance of the structure that holds the choice.
    let source = "meta:
  id: t
  endian: be
seq:
  - id: use
    type: u1
  - id: kind
    type: u1
  - id: body
    type:
      switch-on: kind
      cases:
        1: one
        2: two
  - id: holder
    type: 'holder(use == 4 ? body.as<two>.n : 6)'
instances:
  seen:
    value: body.as<one>
  n:
    value: seen.a
types:
  one:
    seq:
      - id: a
        type: u2
      - id: s
        type: str
        size: 1
        encoding: ASCII
  two:
    seq:
      - id: n
        type: u1
  holder:
    params:
      - id: p
        type: u1
    seq:
      - id: inner
        type: inner
    types:
      inner:
        seq:
          - id: x
            size: |
              _root.use == 0 ? _root.body.as<one>.a :
              _root.use == 1 ? _parent._parent.body.as<two>.n :
              _root.use == 2 ? _root.n :
              _root.use == 3 ? (_root.seen.s == \"z\" ? 1 : 2) :
              _parent.p
";
    let plan = lowered(source).plan;
    let one = |of: u8| shown(&plan, &long(&[of, 1, 0, 5, b'z']));
    let two = |of: u8| shown(&plan, &long(&[of, 2, 7]));
    let found: Vec<_> = (0..6).map(|of| (one(of), two(of))).collect();
    let expected = [
        (Some(5), None),
        (None, Some(7)),
        (Some(5), None),
        (Some(1), None),
        (None, Some(7)),
        (Some(6), Some(6)),
    ];
    assert_eq!(found, expected);
}

#[test]
fn an_instance_is_read_in_the_stream_of_a_cast() {
    let source = "meta:
  id: t
seq:
  - id: kind
    type: u1
  - id: body
    size: 3
    type:
      switch-on: kind
      cases:
        1: strings
instances:
  x:
    io: body.as<strings>._io
    pos: 1
    size: 2
types:
  strings:
    seq:
      - id: all
        size-eos: true
";
    let lowered = lowered(source);
    assert!(lowered.unread.is_empty());
    let plan = &lowered.plan;
    let parsed = plan::run(plan, b"\x01abcd").unwrap().unwrap();
    let span = parsed.spans.last().unwrap();
    assert_eq!(plan.fields[span.field as usize], "t/x");
    assert_eq!((span.start, span.end), (2, 4));
    assert!(lowered.left_out(&parsed).is_empty());
    // Read as nothing, the body has no stream: nothing asks for the
    // instance, and the file is without it.
    let parsed = plan::run(plan, b"\x02abcd").unwrap().unwrap();
    let left = lowered.left_out(&parsed);
    let told: Vec<_> = left.iter().map(|left| left.to_string()).collect();
    assert_eq!(told, ["x (t/x): its position cannot be worked out"]);

    // The instance itself may be the choice.
    let source = "meta:
  id: t
seq:
  - id: kind
    type: u1
  - id: x
    size: far.as<one>.a
instances:
  far:
    pos: 1
    type:
      switch-on: kind
      cases:
        1: one
types:
  one:
    seq:
      - id: a
        type: u1
";
    let plan = self::lowered(source).plan;
    assert_eq!(shown(&plan, &long(b"\x01\x05")), Some(5));
    assert_eq!(shown(&plan, &long(b"\x02\x05")), None);
}

#[test]
fn the_structure_above_is_seen_as_the_one_that_reads() {
    // `leaf` is read by two types: only `one` has an `a`.
    let source = "meta:
  id: t
seq:
  - id: kind
    type: u1
  - id: body
    type:
      switch-on: kind
      cases:
        1: one
        2: two
types:
  one:
    seq:
      - id: a
        type: u1
      - id: list
        type: u1
        repeat: expr
        repeat-expr: 2
      - id: leaf
        type: leaf
  two:
    seq:
      - id: leaf
        type: leaf
  leaf:
    seq:
      - id: x
        size: VALUE
";
    let of = |value: &str| lowered(&source.replace("VALUE", value)).plan;
    for (value, one, two) in [
        ("_parent.as<one>.a", Some(3), None),
        (
            "'_root.kind == 1 ? _parent.as<one>.a : 4'",
            Some(3),
            Some(4),
        ),
        ("_parent.as<one>.list[1]", Some(6), None),
        ("_parent.as<one>.list[_root.kind]", Some(6), None),
        ("_parent.as<one>.list.size", Some(2), None),
        ("_root.as<t>.kind", Some(1), Some(2)),
    ] {
        let plan = of(value);
        assert_eq!(shown(&plan, &long(b"\x01\x03\x05\x06")), one, "{value}");
        assert_eq!(shown(&plan, &long(b"\x02")), two, "{value}");
    }
}

#[test]
fn a_type_is_looked_up_from_where_the_cast_is_written() {
    // Both types have an `own` of theirs.
    let source = "meta:
  id: t
seq:
  - id: holder
    type: holder
  - id: x
    size: holder.seen.a
types:
  own:
    seq:
      - id: a
        type: u2le
  holder:
    seq:
      - id: kind
        type: u1
      - id: body
        type:
          switch-on: kind
          cases:
            1: own
            2: t::own
    instances:
      seen:
        value: body.as<own>
    types:
      own:
        seq:
          - id: a
            type: u1
";
    let plan = lowered(source).plan;
    assert_eq!(shown(&plan, &long(b"\x01\x05\x01")), Some(5));
    assert_eq!(shown(&plan, &long(b"\x02\x05\0")), None);
    let plan = lowered(&source.replace("body.as<own>", "body.as<t::own>")).plan;
    assert_eq!(shown(&plan, &long(b"\x01\x05\x01")), None);
    assert_eq!(shown(&plan, &long(b"\x02\x05\0")), Some(5));
}

#[test]
fn a_type_read_in_an_order_that_a_value_chooses_is_seen_too() {
    let source = "meta:
  id: t
seq:
  - id: order
    type: u1
  - id: main
    type: main
types:
  main:
    meta:
      endian:
        switch-on: _root.order
        cases:
          1: le
          _: be
    seq:
      - id: kind
        type: u1
      - id: body
        type:
          switch-on: kind
          cases:
            1: one
      - id: x
        size: body.as<one>.a
    types:
      one:
        seq:
          - id: a
            type: u2
";
    let plan = lowered(source).plan;
    assert_eq!(shown(&plan, &long(b"\x01\x01\x05\0")), Some(5));
    assert_eq!(shown(&plan, &long(b"\0\x01\0\x05")), Some(5));
    assert_eq!(shown(&plan, &long(b"\0\x02\0\x05")), None);
}

// What is refused.

const NEVER: &str = "expr/cast to a type that is never read there";

#[test]
fn a_cast_that_is_not_lowered_is_refused_by_what_it_is_to() {
    let fields = format!(
        "{FIELDS}  - id: pair
    type: one
  - id: raw
    size: 2
  - id: real
    type: f4
  - id: items
    type: one
    repeat: expr
    repeat-expr: 2
  - id: numbers
    type:
      switch-on: kind
      cases:
        1: u1
        2: u2
"
    );
    for (value, expected) in [
        ("kind.as<bool>", "expr/cast to bool"),
        ("kind.as<bool>.to_i", "expr/cast to bool"),
        ("kind.as<b1>", "expr/cast to bits"),
        ("kind.as<b12le>", "expr/cast to bits"),
        ("kind.as<f4>", "expr/cast to a float"),
        ("kind.as<f8be>", "expr/cast to a float"),
        ("raw.as<str>", "expr/cast to a string"),
        ("pair.as<bytes>", "expr/cast to bytes"),
        ("[kind, 66].as<bytes>.length", "expr/cast to bytes"),
        ("items.as<bytes> == [1, 2] ? 1 : 2", "expr/cast to bytes"),
        ("items.as<bytes>[0]", "expr/cast to bytes"),
        ("body.as<struct>.a", "expr/cast to struct"),
        ("body.as<any>.a", "expr/cast to any"),
        ("_io.as<io>.size", "expr/cast to io"),
        ("items.as<two[]>[0].n", "expr/cast to an array"),
        ("items.as<u1[]>.size", "expr/cast to an array"),
        ("body.as<nope>.a", "expr/cast to a type that is not found"),
        (
            "body.as<one::nope>.a",
            "expr/cast to a type that is not found",
        ),
        ("body.as<t>.kind", NEVER),
        ("pair.as<two>.n", NEVER),
        ("raw.as<one>.a", NEVER),
        ("kind.as<one>.a", NEVER),
        (
            "kind.as<one>.a._sizeof",
            "expr/_sizeof of what has no fixed size",
        ),
        ("items.as<one>.a", NEVER),
        ("items[0].as<two>.n", NEVER),
        ("items.last.as<two>.n", NEVER),
        ("numbers.as<one>.a", NEVER),
        ("raw.as<two>.list[0]", NEVER),
        ("pair.as<two>.list[kind]", NEVER),
        ("body.as<t>.items[kind]", NEVER),
        ("_io.as<one>.a", NEVER),
        ("_io.as<one>", NEVER),
        ("nope.as<one>.a", "expr/name not found"),
        // What a cast is of is refused as without one.
        ("body.as<one>", "expr/a structure as a value"),
        ("pair.as<one>", "expr/a structure as a value"),
        ("items[0].as<one>", "expr/a structure as a value"),
        ("body.as<u1>", "expr/a structure as a value"),
        ("raw.as<u1>", "expr/bytes as a value"),
        ("real.as<u4>", "expr/cast of a float"),
        ("items.as<u1>", "expr/an array as a value"),
        ("body.as<two>.raw", "expr/bytes as a value"),
        ("body.as<two>.name.first", "expr/string: first"),
        ("body.as<two>.list", "expr/an array as a value"),
        ("body.as<one>.nope", "expr/name not found"),
        (
            "body.as<one>._io.pos",
            "expr/stream of one type of a choice, with no bytes of its own",
        ),
        (
            "items[0].as<one>._io.pos",
            "expr/stream of a structure, other than its size",
        ),
        ("kind.as<u1>.foo", "expr/method: foo"),
        ("kind.as<u1>[0]", "expr/element of a number"),
        (
            "kind.as<u1> == \"a\" ? 1 : 2",
            "expr/a number compared with a string",
        ),
        (
            "items[0].as<one> == \"a\" ? 1 : 2",
            "expr/a structure compared with a string",
        ),
        (
            "body.as<two>.name == kind ? 1 : 2",
            "expr/a string compared with no constant",
        ),
        ("body.a", "expr/field of a choice of types"),
        ("later.as<one>.a", "expr/field that is not read yet"),
    ] {
        let source = showing(&fields, value, TYPES).replace(
            "  - id: rest\n",
            "  - id: later\n    type: one\n  - id: rest\n",
        );
        let found = refused(&source);
        let construct = |one: &String| one.split_once(": ").unwrap().1.to_string();
        let constructs: Vec<String> = found.iter().map(construct).collect();
        assert_eq!(constructs, [expected], "{value}: {found:?}");
    }
}

#[test]
fn a_name_of_the_language_is_no_type_of_the_description() {
    for name in ["bytes", "str", "bool", "struct", "io", "any"] {
        let source = format!(
            "meta:\n  id: t\nseq:\n  - id: b\n    type: {name}_\n  - size: b.as<{name}>.a\n\
             types:\n  {name}_:\n    seq:\n      - id: a\n        type: u1\n"
        );
        let mut library = library(&source);
        library.roots[0].types[0].id = name.into();
        let What::User { path, .. } = &mut library.roots[0].seq[0].what else {
            unreachable!("a type of the description");
        };
        *path = vec![name.into()];
        let refused = lower(&library).unwrap_err();
        assert_eq!(refused.len(), 1, "{refused:?}");
        let to = if name == "str" { "a string" } else { name };
        assert_eq!(refused[0].construct, format!("expr/cast to {to}"));
    }
}

#[test]
fn a_cast_of_a_parameter_sees_the_structure_that_was_handed() {
    let source = "meta:
  id: t
seq:
  - id: pair
    type: pair
  - id: sub
    type: sub(pair)
types:
  pair:
    seq:
      - id: a
        type: u1
  sub:
    params:
      - id: p
        type: pair
    seq:
      - id: x
        size: p.as<pair>.a
";
    // `x` is as long as the byte of the pair says.
    let plan = lowered(source).plan;
    assert_eq!(shown(&plan, &long(&[3])), Some(3));
    assert_eq!(shown(&plan, &[3, 0]), None);
    // Seen as a type that the pair is not.
    let never = source.replace("p.as<pair>.a", "p.as<sub>.x");
    assert_eq!(refused(&never), [format!("t/sub: {NEVER}")]);
}

#[test]
fn a_cast_to_a_type_with_parameters_sees_what_was_read() {
    let fields = "  - id: kind
    type: u1
  - id: body
    type:
      switch-on: kind
      cases:
        1: sub(kind + 2)
";
    let types = "types:
  sub:
    params:
      - id: p
        type: u1
    seq:
      - id: a
        type: u1
";
    let plan = lowered(&showing(fields, "body.as<sub>.p + body.as<sub>.a", types)).plan;
    assert_eq!(shown(&plan, &long(b"\x01\x05")), Some(8));
    assert_eq!(shown(&plan, &long(b"\x02\x05")), None);
}

#[test]
fn what_may_fail_is_not_worked_out_ahead_of_where_it_is_used() {
    // The instance keeps the place in the stream of its first use, whether
    // that use is reached or not: a cast there could fail for nothing.
    let of = |value: &str| {
        showing(
            "  - id: n\n    type: s1\n",
            "here",
            &format!("instances:\n  here:\n    value: {value}\n"),
        )
    };
    let construct = "t/x: expr/cast in an instance that depends on where the stream is";
    assert_eq!(refused(&of("_io.pos.as<u1>")), [construct]);
    assert_eq!(refused(&of("_io.pos + n.as<u1>")), [construct]);
    let plan = lowered(&of("_io.pos.as<u8> + n")).plan;
    assert_eq!(shown(&plan, &long(b"\x02")), Some(3));
}

#[test]
fn casts_nested_too_deep_are_refused_and_do_not_crash() {
    let source = "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: pair\n    type: pair\n  \
                  - id: x\n    size: deep\ninstances:\n  deep:\n    value: n\ntypes:\n  pair:\n    \
                  seq:\n      - id: a\n        type: u1\n";
    let deep = |expr: Expr| {
        let mut library = library(source);
        let InstanceBody::Value { value, .. } = &mut library.roots[0].instances[0].body else {
            unreachable!("a computed instance");
        };
        *value = expr;
        lower(&library)
    };
    let cast = |of: Expr, ty: &str| Expr::Cast(Box::new(of), ty.into());
    let times = |count: usize, of: &str, ty: &str| {
        (0..count).fold(Expr::Name(of.into()), |of, _| cast(of, ty))
    };
    let member = |of: Expr| Expr::Member(Box::new(of), "a".into());
    assert!(deep(times(MAX_DEPTH - 2, "n", "u8")).is_ok());
    assert!(deep(member(times(MAX_DEPTH - 2, "pair", "pair"))).is_ok());
    for expr in [
        times(2 * MAX_DEPTH, "n", "u8"),
        member(times(2 * MAX_DEPTH, "pair", "pair")),
    ] {
        let refused = deep(expr).unwrap_err();
        let construct = format!("expr/nested more than {MAX_DEPTH} deep");
        assert_eq!(refused.len(), 1, "{refused:?}");
        assert_eq!(refused[0].construct, construct);
    }
}
