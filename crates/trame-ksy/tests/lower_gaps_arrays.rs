//! Rules of the lowering of arrays that no other test held: each of these
//! descriptions is read wrongly, or refused, or no longer refused, when one
//! rule is broken.

use trame_core::lower::{Lowered, MAX_KEPT, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan::{self, Plan};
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

/// How many bytes each field of this name takes, in the order they are
/// found. Nothing when the input does not match.
fn sizes(plan: &Plan, input: &[u8], name: &str) -> Option<Vec<u64>> {
    let parsed = plan::run(plan, input).unwrap()?;
    let named = |span: &&plan::Span| plan.fields[span.field as usize] == name;
    let found = parsed.spans.iter().filter(named);
    Some(found.map(|span| span.end - span.start).collect())
}

/// How many bytes the field `t/x` takes, which is how the descriptions
/// here show a number. Nothing when the input does not match.
fn shown(plan: &Plan, input: &[u8]) -> Option<u64> {
    let found = sizes(plan, input, "t/x")?;
    assert_eq!(found.len(), 1, "t/x: {found:?}");
    Some(found[0])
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

#[test]
fn a_byte_order_that_is_computed_is_one_operation_deeper_and_no_more() {
    // The size of `x` adds `levels` numbers, each sum inside the one before:
    // deep enough to count in how deep the rule goes.
    let of = |order: &str, levels: usize| {
        let sum = (1..levels).fold("n".to_string(), |sum, _| format!("{sum} + n"));
        format!(
            "meta:\n  id: t\nseq:\n  - id: order\n    type: u1\n  - id: body\n    type: body\n\
             types:\n  body:\n    meta:\n      endian:{order}\n    seq:\n      - id: n\n        \
             type: u2\n      - id: x\n        size: '{sum}'\n"
        )
    };
    let computed =
        "\n        switch-on: _root.order\n        cases:\n          1: le\n          _: be";
    // How deep the operations of `body` nest, and how deep its rule goes
    // with the numbers of that size.
    let chosen = 50;
    let deep = |order: &str| {
        let rule = &lowered(&of(order, chosen)).plan.rules[1];
        assert_eq!(rule.name, "t::body");
        (rule.body.nesting(), rule.depth())
    };
    // The choice of the order is the rule itself: one operation around the
    // sequence, which is the one level that a fixed order does not have.
    let (fixed, computed_order) = (deep(" le"), deep(computed));
    assert_eq!(computed_order.0, fixed.0 + 1);
    assert_eq!(computed_order.1, fixed.1 + 1);
    assert!(fixed.1 > fixed.0, "{fixed:?}");
    let plan = lowered(&of(computed, chosen)).plan;
    let end = 3 + chosen;
    let expected =
        format!("{end}: t/order 0..1, t/body 1..{end}, t::body/n 1..3, t::body/x 3..{end}");
    let rest = vec![b'x'; chosen];
    assert_eq!(read(&plan, &[&b"\x01\x01\0"[..], &rest].concat()), expected);
    assert_eq!(read(&plan, &[&b"\0\0\x01"[..], &rest].concat()), expected);
    assert_eq!(
        read(&plan, &[&b"\x01\0\x01"[..], &rest].concat()),
        "no match"
    );
}

#[test]
fn an_instance_that_names_its_own_stream_is_read_as_one_that_names_none() {
    // What is read there says how long it is by the stream it is read in.
    let of = |io: &str| {
        format!(
            "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\ninstances:\n  far:\n{io}    \
             pos: n\n    size: _io.size - n - 1\n"
        )
    };
    let plain = lowered(&of(""));
    assert_eq!(plain.unread, [""; 0]);
    assert_eq!(read(&plain.plan, b"\x02abcdef"), "1: t/n 0..1, t/far 2..6");
    // The stream of the first type is that of `_root` too.
    for io in ["    io: _io\n", "    io: _root._io\n"] {
        assert_eq!(lowered(&of(io)), plain, "{io}");
    }
    // An expression that names the instance needs it: nothing is left aside.
    let named = |io: &str| {
        let fields = "  - id: n\n    type: u1\n";
        let types = format!(
            "instances:\n  far:\n{io}    pos: n\n    type: byte\n    size: _io.size - n - 1\n\
             types:\n  byte:\n    seq:\n      - id: v\n        type: u1\n"
        );
        showing(fields, "far.v", &types)
    };
    let input = long(b"\x02a\x03");
    for io in ["", "    io: _io\n", "    io: _root._io\n"] {
        let found = read(&lowered(&named(io)).plan, &input);
        let expected = "67: t/n 0..1, t/far 2..66, t::byte/v 2..3, t/x 1..4, t/rest 4..67";
        assert_eq!(found, expected, "{io}");
    }
}

#[test]
fn an_array_of_a_number_of_elements_that_is_written_out_keeps_no_count() {
    // Seventeen arrays, and the size of each: a rule keeps sixteen numbers
    // at most.
    let arrays: String = (0..17)
        .map(|at| format!("  - id: a{at}\n    type: u1\n    repeat: expr\n    repeat-expr: 2\n"))
        .collect();
    let sizes: String = (0..17)
        .map(|at| format!("  - id: s{at}\n    size: a{at}.size\n"))
        .collect();
    let plan = lowered(&showing(&format!("{arrays}{sizes}"), "a16.size + 1", "")).plan;
    assert_eq!(plan.rules[0].slots, 0);
    // 34 bytes of arrays, 17 sizes of two bytes each, and then three.
    let found = read(&plan, &[7; 34 + 34 + 3 + 5]);
    assert!(found.starts_with("76: t/a0 0..2, t/a0 0..1, "), "{found}");
    for span in ["t/s0 34..36", "t/s16 66..68", "t/x 68..71", "t/rest 71..76"] {
        assert!(found.contains(span), "{span} {found}");
    }
}

#[test]
fn elements_are_counted_in_one_place_whichever_byte_order_is_read() {
    // The sequence is written once for each order: what a caller asks is
    // answered once, after it.
    let types = "types:
  header:
    meta:
      endian:
        switch-on: _root.order
        cases:
          1: le
          _: be
    seq:
      - id: a
        type: u2
        repeat: eos
    instances:
      size:
        value: a.size
";
    let fields = "  - id: order\n    type: u1\n  - id: header\n    type: header\n    size: 6\n";
    for value in ["header.a.size", "header.size"] {
        let plan = lowered(&showing(fields, value, types)).plan;
        for order in [1, 0, 2] {
            let input = long(&[order, 1, 2, 3, 4, 5, 6]);
            assert_eq!(shown(&plan, &input), Some(3), "{value} {order}");
        }
    }
}

/// A type that reads two fields, each as long as an element of the array
/// `a` of the structure above says.
const BELOW: &str = "    seq:
      - id: z
        size: _parent.a[_index]
        repeat: expr
        repeat-expr: 2
";

#[test]
fn the_type_above_one_that_a_choice_reads_is_the_type_that_chooses() {
    let source = |types: &str| {
        format!(
            "meta:
  id: t
seq:
  - id: a
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: which
    type: u1
  - id: y
    type:
      switch-on: which
      cases:
        1: one
        2: two
types:
{types}"
        )
    };
    let both = format!(
        "  one:\n{BELOW}  two:\n{}",
        BELOW.replace("_index", "1 - _index")
    );
    let plan = lowered(&source(&both)).plan;
    assert_eq!(
        read(&plan, b"\x01\x02\x01abc"),
        "6: t/a 0..2, t/a 0..1, t/a 1..2, t/which 2..3, t/y 3..6, t::one/z 3..6, \
         t::one/z 3..4, t::one/z 4..6"
    );
    assert_eq!(
        read(&plan, b"\x01\x02\x02abc"),
        "6: t/a 0..2, t/a 0..1, t/a 1..2, t/which 2..3, t/y 3..6, t::two/z 3..6, \
         t::two/z 3..5, t::two/z 5..6"
    );

    // A type that two types read has no one type above it, whether each
    // reads it as the only type of a field or as one of a choice.
    let shared = "  one:
    seq:
      - id: a
        type: u2
        repeat: expr
        repeat-expr: 2
      - id: below
        type: shared
  two:
    seq:
      - id: a
        type: u1
        repeat: expr
        repeat-expr: 2
      - id: below
        type:
          switch-on: a[0]
          cases:
            1: shared
            2: u1
  shared:
";
    assert_eq!(
        refused(
            &source(&format!("{shared}{BELOW}")).replace("  id: t\n", "  id: t\n  endian: le\n")
        ),
        ["t::shared/z: expr/element of an array"]
    );
}

#[test]
fn an_array_is_reached_two_structures_above() {
    let source = "meta:
  id: t
seq:
  - id: a
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: mid
    type: mid
types:
  mid:
    seq:
      - id: k
        type: u1
      - id: low
        type: low
  low:
    seq:
      - id: z
        size: _parent._parent.a[_index] + _parent.k
        repeat: expr
        repeat-expr: 2
";
    assert_eq!(
        read(&lowered(source).plan, b"\x01\x02\x01abcde"),
        "8: t/a 0..2, t/a 0..1, t/a 1..2, t/mid 2..8, t::mid/k 2..3, t::mid/low 3..8, \
         t::low/z 3..8, t::low/z 3..5, t::low/z 5..8"
    );
}

#[test]
fn the_root_of_a_structure_is_the_first_type_of_its_description() {
    // Of the same description: it is the first structure of this one, and
    // an array of it is one that is read here, after `header` is.
    let types = "types:\n  header:\n    seq:\n      - id: k\n        type: u1\n";
    let fields = "  - id: header
    type: header
  - id: a
    type: u1
    repeat: expr
    repeat-expr: 3
";
    let input = long(b"\x02\x05\x06\x07");
    for value in [
        "a[header.k]",
        "header._root.a[header.k]",
        "_root.header._root.a[header.k]",
    ] {
        let plan = lowered(&showing(fields, value, types)).plan;
        assert_eq!(shown(&plan, &input), Some(7), "{value}");
    }

    // Of another description: it is the first structure of that one, which
    // has an array of the same name as this one.
    let main = "meta:
  id: t
  endian: le
  imports:
    - other
seq:
  - id: n
    type: u1
  - id: items
    type: u2
    repeat: expr
    repeat-expr: 2
  - id: o
    type: other
  - id: x
    size: o._root.items[n]
  - id: w
    size: o.part._root.items[n] + 1
  - id: rest
    size-eos: true
";
    let other = "meta:
  id: other
seq:
  - id: items
    type: u1
    repeat: expr
    repeat-expr: 2
  - id: part
    type: part
types:
  part:
    seq:
      - id: y
        size: _root.items[_index]
        repeat: expr
        repeat-expr: 2
";
    let both = library(&[main, other], &[&[1], &[]]);
    let plan = lower(&both).unwrap().plan;
    // The items of `t` are 9 and 8, those of `other` 3 and 2.
    let input = long(b"\x01\x09\0\x08\0\x03\x02abcde");
    let found = read(&plan, &input);
    for span in [
        "t/o 5..12",
        "other/items 5..7, other/items 5..6, other/items 6..7",
        "other::part/y 7..12, other::part/y 7..10, other::part/y 10..12",
        "t/x 12..14",
        "t/w 14..17",
    ] {
        assert!(found.contains(span), "{span} {found}");
    }
}

#[test]
fn an_array_of_a_type_that_takes_parameters_is_an_array_like_another() {
    let types = "types:
  given:
    params:
      - id: p
        type: u1
      - id: q
        type: u1
    seq:
      - id: a
        type: u1
        repeat: expr
        repeat-expr: 3
      - id: z
        size: a[p] + a.last + a.size + q
";
    let fields = "  - id: n\n    type: u1\n  - id: g\n    type: given(n, 1)\n";
    let plan = lowered(&showing(fields, "g.a[n] + g.a.size", types)).plan;
    // 6 + 7 + 3 + 1 bytes for `z`, and 6 + 3 for `x`.
    let input = long(&[&b"\x01\x05\x06\x07"[..], &[b'z'; 17]].concat());
    let found = read(&plan, &input);
    assert!(found.contains("t::given/z 4..21, t/x 21..30"), "{found}");
}

/// A structure with an array whose elements take `given`, and the type of
/// an element, which adds up what it takes and the byte it reads.
fn holder(lines: &str, given: &str) -> String {
    format!(
        "types:
  header:
    seq:
      - id: k
        type: u2
      - id: a
        type: piece({given})
{lines}  piece:
    params:
      - id: p
        type: u4
      - id: q
        type: u4
    seq:
      - id: v
        type: u1
    instances:
      sum:
        value: p * 10 + q + v
"
    )
}

#[test]
fn a_size_an_element_takes_is_the_one_known_where_its_array_is() {
    // The field `k` takes two bytes and the type `header` four: the field
    // `header` is given eight, which is another thing.
    let twice = "        repeat: expr\n        repeat-expr: 2\n";
    let types = holder(twice, "k._sizeof, _sizeof")
        + "  body:
    seq:
      - id: each
        size: _parent.header.a[_index].sum
        repeat: expr
        repeat-expr: 2
";
    let fields = "  - id: n
    type: u1
  - id: header
    type: header
    size: 8
  - id: body
    type: body
";
    let plan = lowered(&showing(fields, "header.a[n].sum", &types)).plan;
    // 20 + 4 + v, for the bytes 1 and 2.
    let input = [&b"\x01kk\x01\x02...."[..], &[0; 120]].concat();
    assert_eq!(sizes(&plan, &input, "t::body/each"), Some(vec![51, 25, 26]));
    assert_eq!(shown(&plan, &input), Some(26));
    let first = [&b"\x00kk\x01\x02...."[..], &[0; 120]].concat();
    assert_eq!(shown(&plan, &first), Some(25));
}

#[test]
fn an_element_read_again_from_elsewhere_names_what_its_own_structure_has() {
    // What an element takes is said with a field of the structure that has
    // the array, by a difference, and with the stream it is read in: how
    // long that stream is, what is left of it, and whether it is at its end.
    let types = "types:
  header:
    seq:
      - id: k
        type: u1
      - id: a
        type: piece(k - 1, _io.size - k, _io.eof)
        size: '_io.size - _io.pos > 2 ? 2 : _io.size - _io.pos'
        repeat: expr
        repeat-expr: 4
  piece:
    params:
      - id: p
        type: u1
      - id: q
        type: u1
      - id: done
        type: bool
    seq:
      - id: v
        type: u1
        if: not done
    instances:
      sum:
        value: 'done ? 0 : p * 10 + q + v'
  below:
    seq:
      - id: z
        size: _parent.header.a[_parent.n].sum
";
    // A field `k` of the structure that asks is another one.
    let fields = "  - id: n
    type: u1
  - id: k
    type: u1
  - id: header
    type: header
    size: 6
  - id: below
    type: below
";
    let plan = lowered(&showing(fields, "header.a[n].sum", types)).plan;
    // In six bytes: `k`, two elements of two bytes, one of the byte that is
    // left, and one of none. Each is given 2 and 3: 23 and its byte. The
    // bytes of the last two are read when they are told whether the stream
    // is at its end, and it is.
    for (n, expected) in [
        (0, Some(24)),
        (1, Some(25)),
        (2, Some(0)),
        (3, Some(0)),
        (4, None),
    ] {
        let input = [&[n, 9][..], b"\x03\x01-\x02-\x00", &[0; 80]].concat();
        assert_eq!(shown(&plan, &input), expected, "{n}");
        let below = sizes(&plan, &input, "t::below/z");
        assert_eq!(below, expected.map(|size| vec![size]), "{n}");
    }
    let found = read(
        &plan,
        &[&[1, 9][..], b"\x03\x01-\x02-\x00", &[0; 80]].concat(),
    );
    let elements = "t/header 2..8, t::header/k 2..3, t::header/a 3..8, t::header/a 3..5, \
        t::piece/v 3..4, t::header/a 5..7, t::piece/v 5..6, t::header/a 7..8, \
        t::header/a 8..8, t/below 8..33";
    assert!(found.contains(elements), "{found}");
}

#[test]
fn the_size_of_an_array_read_again_from_elsewhere_is_how_many_are_before_the_element() {
    let types = "types:
  header:
    seq:
      - id: a
        type: link(a.size * 10)
        repeat: expr
        repeat-expr: 3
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
  below:
    seq:
      - id: z
        size: _parent.header.a[_parent.n].total
";
    let fields = "  - id: n
    type: u1
  - id: header
    type: header
  - id: below
    type: below
";
    let plan = lowered(&showing(fields, "header.a[n].total + header.a.size", types)).plan;
    for (n, total) in [(0, 1), (1, 12), (2, 23)] {
        let input = long(&[n, 1, 2, 3]);
        assert_eq!(sizes(&plan, &input, "t::below/z"), Some(vec![total]), "{n}");
        // Read from here, the array has its three elements.
        assert_eq!(shown(&plan, &input), Some(total + 3), "{n}");
    }
}

#[test]
fn the_last_number_is_the_one_before_while_numbers_are_read_again() {
    // Each says how long the next is.
    let steps = "  - id: a
    type:
      switch-on: '_index == 0 ? 1 : a.last'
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
        ("a.size", 4),
    ] {
        let plan = lowered(&showing(steps, value, "")).plan;
        assert_eq!(shown(&plan, &input), Some(expected), "{value}");
    }
}

#[test]
fn an_element_of_one_size_under_a_condition_is_found_where_it_is() {
    // The array is read when there is one. Its last element is read again
    // in as many steps as its first: none before it is.
    let fields = "  - id: n
    type: u2
  - id: a
    type: u2
    repeat: expr
    repeat-expr: n
    if: n != 0
  - id: i
    type: u2
";
    let plan = lowered(&showing(fields, "a[i]", "")).plan;
    let count = 300u16;
    let steps = |at: u16| {
        let mut input = count.to_le_bytes().to_vec();
        (0..count).for_each(|value| input.extend((value % 7 + 1).to_le_bytes()));
        input.extend(at.to_le_bytes());
        input.extend([0; 16]);
        let most = plan::most_steps(input.len());
        let (answer, _, steps) = plan::run_bounded(&plan, &input, most);
        let parsed = answer.unwrap().expect("no match");
        let shown = parsed
            .spans
            .iter()
            .find(|span| plan.fields[span.field as usize] == "t/x")
            .map(|span| span.end - span.start);
        assert_eq!(shown, Some(u64::from(at % 7 + 1)), "{at}");
        steps
    };
    assert_eq!(steps(0), steps(299));
    assert_eq!(steps(0), steps(150));
    // With no array there is no element.
    assert_eq!(shown(&plan, &long(b"\0\0\0\0")), None);
}

#[test]
fn an_element_is_read_again_in_the_order_its_own_type_says() {
    // The structure that asks reads the other way.
    let types = "types:
  header:
    meta:
      endian: be
    seq:
      - id: a
        type: u2
        repeat: expr
        repeat-expr: 2
";
    let fields = "  - id: n\n    type: u2\n  - id: header\n    type: header\n";
    let plan = lowered(&showing(fields, "header.a[n]", types)).plan;
    assert_eq!(shown(&plan, &long(b"\x01\0\0\x05\0\x06")), Some(6));
    assert_eq!(shown(&plan, &long(b"\0\0\0\x05\0\x06")), Some(5));

    // An order that the type of the array computes is not known to another
    // type, which has an order of its own.
    let computed = types.replace(
        "endian: be\n",
        "endian:\n        switch-on: _root.n\n        cases:\n          1: le\n          _: be\n",
    );
    assert_eq!(
        refused(&showing(fields, "header.a[n]", &computed)),
        ["t::header/a: type/number with no byte order"]
    );
    assert_eq!(
        refused(&showing(fields, "header.a.size", &computed)),
        ["lowered"]
    );
}

#[test]
fn the_condition_of_a_value_is_asked_only_where_the_value_divides_or_takes_an_element() {
    // A value is a number whatever its `if` says: what the `if` would look
    // for need not be there.
    let fields = "  - id: n
    type: u1
  - id: a
    type: u1
    repeat: expr
    repeat-expr: n
";
    let types = "instances:
  plain:
    value: n + 1
    if: a[5] == 1
  taken:
    value: a[1] + 1
    if: n > 1
";
    let (one, two) = (long(b"\x01\x05"), long(b"\x02\x05\x06"));
    let plain = lowered(&showing(fields, "plain", types)).plan;
    assert_eq!(shown(&plain, &one), Some(2));
    assert_eq!(shown(&plain, &two), Some(3));
    // One that takes an element takes it when its `if` holds.
    let taken = lowered(&showing(fields, "taken", types)).plan;
    assert_eq!(shown(&taken, &one), Some(1));
    assert_eq!(shown(&taken, &two), Some(7));
}

#[test]
fn an_element_whose_place_is_worked_out_by_who_asks_is_not_handed_whole() {
    // Both structures have a field `n`: the index is that of who asks.
    let types = "types:
  header:
    seq:
      - id: n
        type: u1
      - id: rows
        type: row
        repeat: expr
        repeat-expr: 2
  row:
    seq:
      - id: cells
        type: u1
        repeat: expr
        repeat-expr: 2
";
    let fields = "  - id: n\n    type: u1\n  - id: header\n    type: header\n";
    for (value, of_first, of_second) in [
        ("header.rows[n].cells[1]", 5, 7),
        ("header.rows[n].cells.last", 5, 7),
        ("header.rows[n].cells[0]", 4, 6),
        ("header.rows[n].cells.first", 4, 6),
        ("header.rows[1].cells[n]", 6, 7),
        // Written out, an element is the same from wherever it is asked.
        ("header.rows[1].cells[0]", 6, 6),
    ] {
        let plan = lowered(&showing(fields, value, types)).plan;
        assert_eq!(
            shown(&plan, &long(b"\x00\x01\x04\x05\x06\x07")),
            Some(of_first),
            "{value}"
        );
        assert_eq!(
            shown(&plan, &long(b"\x01\x00\x04\x05\x06\x07")),
            Some(of_second),
            "{value}"
        );
    }
}

#[test]
fn an_element_written_out_in_an_element_written_out_is_handed_by_each_type_above() {
    // Two types above: which one it is depends on the caller.
    let types = "types:
  one:
    seq:
      - id: rows
        type: row
        repeat: expr
        repeat-expr: 2
      - id: y
        type: shared
  two:
    seq:
      - id: rows
        type: wide
        repeat: expr
        repeat-expr: 2
      - id: y
        type: shared
  row:
    seq:
      - id: cells
        type: u1
        repeat: expr
        repeat-expr: 2
  wide:
    seq:
      - id: cells
        type: u2
        repeat: expr
        repeat-expr: 2
  shared:
    seq:
      - id: z
        size: _parent.rows[1].cells[0]
";
    let fields = "  - id: one\n    type: one\n  - id: two\n    type: two\n";
    let plan = lowered(&showing(fields, "1", types)).plan;
    let input = long(b"\x09\x09\x02\x09ab\x09\0\x09\0\x03\0\x09\0abc");
    let found = read(&plan, &input);
    for span in ["t::shared/z 4..6", "t::shared/z 14..17", "t/x 17..18"] {
        assert!(found.contains(span), "{span} {found}");
    }
    // An index that is worked out is not handed.
    let worked = types.replace("rows[1].cells[0]", "rows[1].cells[1 - 1]");
    assert_eq!(
        refused(&showing(fields, "1", &worked)),
        ["t::shared/z: expr/element of an array"]
    );
}

#[test]
fn an_element_that_takes_what_a_round_chooses_is_read_however_the_round_is_said() {
    // A cell takes `k` from the row that holds it. The row is one that the
    // round of `y` chooses, and the cell would be read again in rounds of
    // its own, where the row cannot be named: the cells are written down.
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
    let described = |row: &str| {
        let fields = format!(
            "  - id: n\n    type: u1\n  - id: rows\n    type: row\n    repeat: expr\n    \
             repeat-expr: 2\n  - id: y\n    size: 'rows[{row}].cells[_index].v'\n    \
             repeat: expr\n    repeat-expr: 2\n"
        );
        showing(&fields, "1", types)
    };
    // How many bytes `y` and the two of it take, where `n` is 1, the cells of the
    // first row are 1 and 2 and those of the second 3 and 4.
    let input = long(b"\x01\x09\x01\x02\x09\x03\x04");
    let of = |row: &str| sizes(&lowered(&described(row)).plan, &input, "t/y");
    for (row, expected) in [
        ("_index", [5, 1, 4]),
        ("1 - _index", [5, 3, 2]),
        ("-_index + 1", [5, 3, 2]),
        ("_index.as<u1>", [5, 1, 4]),
        ("_index > 0 ? 1 : 0", [5, 1, 4]),
        ("n > 0 ? 1 : _index", [7, 3, 4]),
        ("n > 0 ? _index : 0", [5, 1, 4]),
        // A list written out is worked out, and the round is said through
        // it.
        ("[_index, n][0]", [5, 1, 4]),
        // A row that the round does not choose is named, and its cells are
        // read again.
        ("n", [7, 3, 4]),
        ("1 - n", [3, 1, 2]),
        ("n > 0 ? 1 : 0", [7, 3, 4]),
    ] {
        assert_eq!(of(row), Some(expected.to_vec()), "{row}");
    }
    // Where something else is refused, that alone is.
    let method = "t/y: expr/method: foo";
    for row in ["n.foo(_index)", "_index.foo(1)", "_index.foo(_index)"] {
        assert_eq!(refused(&described(row)), [method], "{row}");
    }

    // The same when the cells are in a structure of the row.
    let inside = "types:
  row:
    seq:
      - id: sub
        type: sub
  sub:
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
    let of = |row: &str| {
        let fields = format!(
            "  - id: n\n    type: u1\n  - id: rows\n    type: row\n    repeat: expr\n    \
             repeat-expr: 2\n  - id: y\n    size: 'rows[{row}].sub.cells[_index].v'\n    \
             repeat: expr\n    repeat-expr: 2\n"
        );
        sizes(&lowered(&showing(&fields, "1", inside)).plan, &input, "t/y")
    };
    assert_eq!(of("_index"), Some(vec![5, 1, 4]));
    assert_eq!(of("n"), Some(vec![7, 3, 4]));
}

/// A number of numbers of two bytes.
const NUMBERS: &str = "  - id: n
    type: u1
  - id: a
    type: u2
    repeat: expr
    repeat-expr: n
";

#[test]
fn an_instance_that_takes_an_element_depends_on_the_stream_in_no_part_of_it() {
    let moving = "t/x: expr/element in an instance that depends on where the stream is";
    for (value, cond) in [
        // An index that is worked out only when there are elements enough.
        ("n > 2 ? a[_io.pos - 7] : 0", ""),
        ("n < 3 ? 0 : a[_io.pos - 7]", ""),
        ("(n > 2 and a[_io.pos - 7] == 7) ? 1 : 2", ""),
        // What says whether the element is looked for at all.
        ("a[1]", "    if: _io.pos > 4\n"),
        ("a[1]", "    if: not _io.eof\n"),
    ] {
        let types = format!("instances:\n  here:\n    value: '{value}'\n{cond}");
        assert_eq!(
            refused(&showing(NUMBERS, "here", &types)),
            [moving],
            "{value} {cond}"
        );
    }
    // The same that depend on a field are worked out.
    let input = long(b"\x03\x05\0\x06\0\x07\0");
    for (value, cond, expected) in [
        ("n > 2 ? a[n - 1] : 0", "", 7),
        ("a[1]", "    if: n > 1\n", 6),
    ] {
        let types = format!("instances:\n  here:\n    value: '{value}'\n{cond}");
        let plan = lowered(&showing(NUMBERS, "here", &types)).plan;
        assert_eq!(shown(&plan, &input), Some(expected), "{value} {cond}");
    }
}

#[test]
fn an_element_that_a_structure_inside_it_would_read_again_is_written_down() {
    // Each element holds a structure that asks for one before the element.
    // Read again, that one would hold one that reads again those before it.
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
      - id: inner
        type: inner(i)
  inner:
    params:
      - id: i
        type: s4
    seq:
      - id: w
        size: 'i > 1 ? _parent._parent.a[i - 2].v : 0'
";
    let input = b"\x01\x02\0a\x01bc";
    let of = |source: &str| sizes(&lowered(source).plan, input, "t::inner/w");
    assert_eq!(of(endless), Some(vec![0, 0, 1, 2]));
    // The same two structures down.
    let deeper = endless
        .replace("        type: inner(i)\n", "        type: mid(i)\n")
        .replace(
            "  inner:\n",
            "  mid:\n    params:\n      - id: i\n        type: s4\n    seq:\n      \
             - id: inner\n        type: inner(i)\n  inner:\n",
        )
        .replace("_parent._parent.a", "_parent._parent._parent.a");
    assert_eq!(of(&deeper), Some(vec![0, 0, 1, 2]));
    // A structure after the array reads its elements again.
    let after = endless
        .replace("      - id: inner\n        type: inner(i)\n", "")
        .replace(
            "    repeat: eos\n",
            "    repeat: expr\n    repeat-expr: 3\n  - id: last\n    type: inner(3)\n",
        )
        .replace("_parent._parent.a", "_parent.a");
    let plan = lowered(&after).plan;
    assert_eq!(
        read(&plan, b"\x09\x02\x09ab"),
        "5: t/a 0..3, t/a 0..1, t::part/v 0..1, t/a 1..2, t::part/v 1..2, t/a 2..3, \
         t::part/v 2..3, t/last 3..5, t::inner/w 3..5"
    );
}

#[test]
fn what_is_asked_of_a_structure_that_is_not_read_keeps_no_number() {
    // As many values of `header` as a rule may keep are asked for, and the
    // rule keeps `n`.
    let values: String = (0..MAX_KEPT)
        .map(|at| format!("      - id: v{at}\n        type: u1\n"))
        .collect();
    let types = format!("types:\n  header:\n    seq:\n{values}");
    let of = |header: &str, repeat: &str| {
        let asked: String = (0..MAX_KEPT)
            .map(|at| format!("  - id: y{at}\n    size: header.v{at} + n\n{repeat}"))
            .collect();
        let fields =
            format!("  - id: n\n    type: u1\n  - id: header\n    type: {header}\n{asked}");
        refused(&showing(&fields, "1", &types))
    };
    let twice = "    repeat: expr\n    repeat-expr: 2\n";
    // Read, each value is kept: that is one number too many.
    let full = ["t: type/more than 32 values kept"];
    assert_eq!(of("header", ""), full);
    assert_eq!(of("header", twice), full);
    // Given an argument that it does not take, `header` is not read. That
    // is all that stands in the way: nothing is kept of it.
    let given = ["t/header: type/arguments that do not match its parameters"];
    assert_eq!(of("header(n)", ""), given);
    assert_eq!(of("header(n)", twice), given);
}
