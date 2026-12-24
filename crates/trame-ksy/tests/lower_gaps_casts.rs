//! Rules of the lowering of casts that no other test held: each of these
//! descriptions is read wrongly, or refused, or no longer refused, or
//! refused as something else, when one rule is broken.

use trame_core::expr::MAX_DEPTH;
use trame_core::lower::{Lowered, Unsupported, lower};
use trame_core::model::Library;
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

fn size(span: &plan::Span) -> u64 {
    span.end - span.start
}

/// How many bytes the only field `x` takes, which is how the descriptions
/// here show a number. Nothing when the input does not match.
fn shown(plan: &Plan, input: &[u8]) -> Option<u64> {
    let parsed = plan::run(plan, input).unwrap()?;
    let is = |span: &&plan::Span| plan.fields[span.field as usize].ends_with("/x");
    let found: Vec<u64> = parsed.spans.iter().filter(is).map(size).collect();
    assert_eq!(found.len(), 1, "x: {found:?}");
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

/// A field with a choice of types, by the byte before it.
const FIELDS: &str = "  - id: kind
    type: u1
  - id: body
    type:
      switch-on: kind
      cases:
        1: one
        2: two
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
";

/// A `one`, a `one` whose `b` takes its two bytes, and a `two`.
const ONE: &[u8] = b"\x01\x05\x02\0";
const WIDE: &[u8] = b"\x01\x05\x01\x01";
const TWO: &[u8] = b"\x02\x02\x07\x08\x01\x02\0\x03\x04\0";

#[test]
fn an_instance_that_is_a_cast_leads_to_the_arrays_of_the_type_it_sees() {
    // The instance stands for the structure seen as a `two`: an element of
    // an array of a `two` is found through it as through the cast itself.
    let rest = format!("instances:\n  as_two:\n    value: body.as<two>\n{TYPES}");
    for (value, expected) in [
        ("as_two.list[0]", 7),
        ("as_two.list[kind - 1]", 8),
        ("as_two.items[1].a", 3),
        ("as_two.items[kind - 1].b", 4),
    ] {
        let plan = lowered(&showing(FIELDS, value, &rest)).plan;
        assert_eq!(shown(&plan, &long(TWO)), Some(expected), "{value}");
        // A `one` was read, which has no such array.
        assert_eq!(shown(&plan, &long(ONE)), None, "{value}");
        // An instance is written out where it is used.
        let written = value.replace("as_two", "body.as<two>");
        let plain = lowered(&showing(FIELDS, &written, TYPES)).plan;
        assert_eq!(plan, plain, "{value}");
    }
}

#[test]
fn a_cast_to_a_number_follows_a_cast_to_a_type() {
    // What a structure seen as a type holds is a number like another: it is
    // seen as a number in its turn, and is no match when it does not fit.
    for (value, expected) in [
        ("body.as<one>.b.as<u1>", [Some(2), None, None]),
        ("body.as<one>.b.as<u2> >> 6", [Some(0), Some(4), None]),
        (
            "body.as<one>.b.as<s1> + body.as<one>.a.as<u8>",
            [Some(7), None, None],
        ),
        ("body.as<two>.list[1].as<u1>", [None, None, Some(8)]),
        ("body.as<two>.list.size.as<u1>", [None, None, Some(2)]),
        ("body.as<two>.list.as<u1[]>[0]", [None, None, Some(7)]),
        (
            "body.as<two>.items[0].as<one>.b.as<u1>",
            [None, None, Some(2)],
        ),
    ] {
        let plan = lowered(&showing(FIELDS, value, TYPES)).plan;
        let found = [ONE, WIDE, TWO].map(|input| shown(&plan, &long(input)));
        assert_eq!(found, expected, "{value}");
    }
    // After a cast to a type, a cast that is not lowered is still refused
    // by what it is to, and what a cast is of as without the cast.
    for (value, expected) in [
        ("body.as<one>.b.as<str>", "expr/cast to a string"),
        ("body.as<one>.as<struct>.a", "expr/cast to struct"),
        ("body.as<two>.list.as<s1[]>.max", "expr/cast to an array"),
        (
            "body.as<one>.as<nope>.a",
            "expr/cast to a type that is not found",
        ),
        ("body.as<one>.as<u1>", "expr/a structure as a value"),
    ] {
        let found = refused(&showing(FIELDS, value, TYPES));
        assert_eq!(found, [format!("t/x: {expected}")], "{value}");
    }
}

#[test]
fn a_type_is_not_looked_up_from_where_an_instance_is_used() {
    // `own` is a type of `user`: `holder` does not know it by that name, and
    // what `user` knows does not count for a cast that `holder` writes.
    let source = "meta:
  id: t
seq:
  - id: user
    type: user
types:
  holder:
    seq:
      - id: kind
        type: u1
      - id: body
        type:
          switch-on: kind
          cases:
            1: user::own
    instances:
      seen:
        value: body.as<CAST>
  user:
    seq:
      - id: holder
        type: holder
      - id: x
        size: holder.seen.list.last
    types:
      own:
        seq:
          - id: list
            type: u1
            repeat: expr
            repeat-expr: 2
";
    assert_eq!(
        refused(&source.replace("CAST", "own")),
        ["t::holder: expr/cast to a type that is not found"]
    );
    // By a name that `holder` knows it by, it is found and read.
    let plan = lowered(&source.replace("CAST", "user::own")).plan;
    assert_eq!(shown(&plan, &long(b"\x01\x03\x04")), Some(4));
    assert_eq!(shown(&plan, &long(b"\x02")), None);
}

/// An array of a choice of types, by the numbers before it, and an array
/// of numbers.
const ARRAYS: &str = "  - id: which
    type: u1
  - id: kinds
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: bodies
    type:
      switch-on: kinds[_index]
      cases:
        1: one
        2: two
    repeat: expr
    repeat-expr: 2
  - id: numbers
    type: u1
    repeat: expr
    repeat-expr: 2
";

const CAST: &str = "t/x: expr/cast in an instance that depends on where the stream is";

#[test]
fn a_cast_that_may_fail_is_named_in_an_instance_that_depends_on_the_stream() {
    // Such an instance keeps the place of its first use, whether that use
    // is reached or not: what may be no match there is refused, and as a
    // cast when a cast is what may not hold.
    let of = |value: &str| {
        let fields = format!("{FIELDS}{ARRAYS}");
        let rest = format!("instances:\n  here:\n    value: {value}\n{TYPES}");
        showing(&fields, "here", &rest)
    };
    for value in [
        // A member of a choice of types.
        "_io.pos + body.as<one>.a",
        // An element of an array of them, read again.
        "_io.pos + bodies[which].as<one>.a",
        // The first type seen as another, which it never is.
        "_io.pos + _root.as<one>.a",
    ] {
        assert_eq!(refused(&of(value)), [CAST], "{value}");
    }
    // An element that no cast sees is refused as an element.
    let element = "t/x: expr/element in an instance that depends on where the stream is";
    assert_eq!(refused(&of("_io.pos + numbers[which]")), [element]);
    // A cast that always holds is worked out, and so is a size, which is
    // known before anything is read: `x` starts 15 bytes in.
    let input = long(b"\x01\x05\x02\0\0\x01\x01\x06\0\0\x07\0\0\0\0");
    for value in [
        "_io.pos + _root.as<t>.kind - 12",
        "_io.pos + body.as<two>.n._sizeof - 12",
    ] {
        let plan = lowered(&of(value)).plan;
        assert_eq!(shown(&plan, &input), Some(4), "{value}");
    }
}

#[test]
fn elements_that_ask_what_the_one_before_was_read_as_do_not_hide_a_cast() {
    // Each element is padded as the one before it says, when that one is of
    // the other type. Reading one again asks that of each element before
    // it: it is still a cast that may fail, and named as one.
    let source = "meta:
  id: t
seq:
  - id: which
    type: u1
  - id: items
    type:
      switch-on: '_index == 1 ? 2 : 1'
      cases:
        1: 'one(_index == 0 ? 1 : items[_index - 1].as<two>.b)'
        2: 'two(items[_index - 1].as<one>.a)'
    repeat: expr
    repeat-expr: 3
  - id: x
    size: VALUE
instances:
  here:
    value: _io.pos + items[which].as<one>.a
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
";
    assert_eq!(refused(&source.replace("VALUE", "here")), [CAST]);
    // Without the place in the stream, the element is read.
    let plan = lowered(&source.replace("VALUE", "items[which].as<one>.a")).plan;
    let input = |which: u8| long(&[which, 2, 0, 3, 0, 0, 4, 0, 0, 0]);
    let found = [0, 1, 2].map(|which| shown(&plan, &input(which)));
    assert_eq!(found, [Some(2), None, Some(4)]);
}

#[test]
fn a_structure_seen_as_its_own_type_is_no_deeper_the_next_time() {
    // More fields than an expression may be deep, each as long as the first
    // type, seen as itself, says: asked by that type, then by one it reads.
    let count = MAX_DEPTH + 2;
    let fields = |field: &str| -> String {
        let one = |at| format!("  - id: f{at}\n    {field}\n");
        (0..count).map(one).collect()
    };
    let leaf = "types:\n  leaf:\n    seq:\n      - id: x\n        size: _parent.as<t>.n\n";
    for (fields, types, sized) in [
        (fields("size: _root.as<t>.n"), "", "t/f"),
        (fields("type: leaf"), leaf, "t::leaf/x"),
    ] {
        let source = format!("meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n{fields}{types}");
        let plan = lowered(&source).plan;
        let input = [vec![2], vec![7; 2 * count]].concat();
        let parsed = plan::run(&plan, &input).unwrap().unwrap();
        assert_eq!(parsed.end, input.len(), "{sized}");
        let is = |span: &&plan::Span| plan.fields[span.field as usize].starts_with(sized);
        let sizes: Vec<u64> = parsed.spans.iter().filter(is).map(size).collect();
        assert_eq!(sizes, vec![2; count], "{sized}");
    }
}

#[test]
fn a_structure_above_seen_as_a_type_is_no_value() {
    // By itself it is a structure, whatever it is seen as: the type that is
    // asked for it says so.
    let value = "expr/a structure as a value";
    for cast in ["t", "one"] {
        let found = refused(&showing(FIELDS, &format!("_root.as<{cast}>"), TYPES));
        assert_eq!(found, [format!("t/x: {value}")], "{cast}");
    }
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
    let readers = [
        format!("t::one/leaf: {value}"),
        format!("t::two/leaf: {value}"),
    ];
    assert_eq!(
        refused(&source.replace("VALUE", "_parent.as<one>")),
        readers
    );
    assert_eq!(
        refused(&source.replace("VALUE", "_root.as<t>")),
        [format!("t/body: {value}")]
    );
}

#[test]
fn an_element_of_what_is_no_array_is_refused_as_that_whatever_follows_it() {
    // `kind` is a number: what `kind[0]` is seen as, and what is asked of
    // that, does not change why it is refused.
    for value in [
        "kind[0]",
        "kind[0].as<two>.n",
        "kind[0].as<two>.list.size",
        "kind[0].as<two>.list[kind]",
        "kind[0].as<two>.items[kind].a",
    ] {
        let found = refused(&showing(FIELDS, value, TYPES));
        assert_eq!(found, ["t/x: expr/element of an array"], "{value}");
    }
}
