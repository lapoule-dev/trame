//! Instances read at a position, lowered to plans, and the plans run on
//! bytes by the reference engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_KEPT, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan::build::{ahead, at, call, check, field, prim as number, seq, slot};
use trame_core::plan::{self, Num, Op};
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

/// The fields a plan finds in these bytes, in the order they are read, as
/// `field start..end, ...`; `no match` when it does not match.
fn spans(lowered: &Lowered, input: &[u8]) -> String {
    let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
        return "no match".into();
    };
    let spans = parsed.spans.iter().map(|span| {
        let name = &lowered.plan.fields[span.field as usize];
        format!("{name} {}..{}", span.start, span.end)
    });
    spans.collect::<Vec<_>>().join(", ")
}

/// The data a description finds in these bytes, once nothing is left
/// unread.
fn data(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new());
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(&lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// A description whose first type is `t`, little-endian.
fn described(rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n{rest}")
}

#[test]
fn an_instance_is_read_at_its_position_after_the_sequence() {
    let source = described(
        "
seq:
  - id: a
    type: u1
instances:
  far:
    pos: a
    type: u2
  near:
    pos: 0
    type: u1
",
    );
    let found = lowered(&source);
    assert_eq!(found.unread, Vec::<String>::new());
    // Nothing asks for them: each has, after the field of what it reads,
    // the two that say it was left out of a file.
    let fields = [
        "t/a", "t/far", "t/far", "t/far", "t/near", "t/near", "t/near",
    ];
    assert_eq!(found.plan.fields, fields);
    let places: Vec<_> = found.fields.iter().map(|field| field.instance).collect();
    let (far, near) = (Some(0), Some(1));
    assert_eq!(places, [None, far, far, far, near, near, near]);
    // The stream of the first type starts where the plan does, and ends
    // where its view does. A position that is not a constant is checked:
    // before the start of the stream, it is before that of the input.
    let end = || Num::Pos + Num::Left;
    let nothing = || Op::Seq(Vec::new());
    // What is read there, or else which of the two is wrong: the place is
    // in the stream and the bytes are not those, or it is not.
    let tried = |pos: Num, first: u32, read: Op| {
        let within = check(pos.clone().at_most(end()));
        let there = ahead(seq([within, at(pos.clone(), end(), nothing())]));
        let ways = vec![
            at(pos, end(), read),
            Op::Seq(vec![there, field(first + 1, nothing())]),
            field(first + 2, nothing()),
        ];
        at(Num::Pos, end(), Op::Choice(ways))
    };
    let expected = Op::Seq(vec![
        field(0, plan::build::keep(Prim::U8, 1)),
        tried(
            slot(1) + slot(0) * slot(1).at_least(0),
            1,
            field(1, number(Prim::U16Le)),
        ),
        tried(slot(0) + 0, 4, field(4, number(Prim::U8))),
    ]);
    assert_eq!(found.plan.rules[0].body, call(1, [Num::Pos]));
    assert_eq!(found.plan.rules[1].body, expected);

    let input = [2, 9, 1, 2];
    assert_eq!(spans(&found, &input), "t/a 0..1, t/far 2..4, t/near 0..1");
    let parsed = plan::run(&found.plan, &input).unwrap().unwrap();
    // The plan goes on from where it stood.
    assert_eq!(parsed.end, 1);
    assert_eq!(data(&source, &input), r#"{"a":2,"far":513,"near":2}"#);
    // Kaitai fails there too, but only when it is asked: nothing asks, and
    // the file is without it.
    assert_eq!(data(&source, &[3, 9, 1, 2]), r#"{"a":3,"near":3}"#);
    assert_eq!(data(&source, &[5, 9, 1, 2]), r#"{"a":5,"near":5}"#);
    // The same instance, asked for by the sequence, is checked first and
    // read as it was: a file in which it cannot be read does not match.
    let asked = source.replace("instances:", "  - id: x\n    size: far\ninstances:");
    let found = lowered(&asked);
    assert_eq!(
        found.plan.fields,
        ["t/a", "t/x", "t/far", "t/near", "t/near", "t/near"]
    );
    let Op::Seq(ops) = &found.plan.rules[1].body else {
        panic!("not a sequence");
    };
    let read = Op::Seq(vec![field(2, plan::build::keep(Prim::U16Le, 2))]);
    assert_eq!(ops[1], plan::build::check(slot(1).at_least(0)));
    assert_eq!(ops[2], at(slot(0) + slot(1), end(), read));
    assert_eq!(
        data(&asked, &[1, 0, 0, 2]),
        r#"{"a":1,"x":"","far":0,"near":1}"#
    );
    assert_eq!(data(&asked, &[3, 9, 1, 2]), "no match");
    assert_eq!(data(&asked, &[5, 9, 1, 2]), "no match");
}

#[test]
fn an_instance_that_an_expression_needs_is_read_before_it_and_once() {
    let source = described(
        "
seq:
  - id: a
    type: u1
  - id: x
    size: len
  - id: y
    size: len + head.n
    if: a == 3
instances:
  last:
    pos: 0
    type: u1
  len:
    pos: where
    type: u1
  where:
    pos: a
    type: u1
  head:
    pos: a + 1
    type: head
types:
  head:
    seq:
      - id: n
        type: u1
",
    );
    let found = lowered(&source);
    // `where` is needed by `len`, and `len` by `x`. `head` is read before
    // `y`, whether `y` is there or not.
    let input = b"\x03xzzz\x03\x01";
    let input = {
        let mut bytes = input.to_vec();
        bytes[3..5].copy_from_slice(&[6, 1]);
        bytes
    };
    assert_eq!(
        spans(&found, &input),
        "t/a 0..1, t/where 3..4, t/len 6..7, t/x 1..2, t/head 4..5, t::head/n 4..5, t/y 2..4, \
         t/last 0..1"
    );
    // In the data they come after the fields, as they are declared.
    assert_eq!(
        data(&source, &input),
        r#"{"a":3,"x":"78","y":"7a06","last":3,"len":1,"where":6,"head":{"n":1}}"#
    );
    let mut absent = input.clone();
    absent.splice(..5, [2, b'x', 6, 1, 1]);
    assert_eq!(
        data(&source, &absent),
        r#"{"a":2,"x":"78","last":2,"len":1,"where":6,"head":{"n":1}}"#
    );
}

#[test]
fn an_instance_is_a_value_of_its_type_for_those_around_it() {
    // Named from above, from below, and through a computed instance.
    let source = described(
        "
seq:
  - id: one
    type: one
  - id: x
    size: one.far + one.pair.q + same.p
instances:
  same:
    value: one.pair
  tag:
    pos: 2
    type: str
    size: 1
types:
  one:
    seq:
      - id: a
        type: u1
      - id: inner
        type: inner
    instances:
      far:
        pos: 1
        type: u1
      pair:
        pos: 3
        type: pair
  inner:
    seq:
      - id: z
        size: '_parent.far + (_root.tag == \"T\" ? 1 : 0)'
  pair:
    seq:
      - id: p
        type: u1
      - id: q
        type: u1
",
    );
    // z is 1 + 1 long, then x is 1 + 0 + 1.
    let input = [7, 1, b'T', 1, 0];
    assert_eq!(
        data(&source, &input),
        concat!(
            r#"{"one":{"a":7,"inner":{"z":"0154"},"far":1,"pair":{"p":1,"q":0}},"#,
            r#""x":"0100","tag":"T"}"#
        )
    );
    assert_eq!(
        data(&source, &[7, 1, b'U', 1, 0]),
        concat!(
            r#"{"one":{"a":7,"inner":{"z":"01"},"far":1,"pair":{"p":1,"q":0}},"#,
            r#""x":"5501","tag":"U"}"#
        )
    );
}

#[test]
fn a_byte_order_may_depend_on_an_instance() {
    let source = "
meta:
  id: t
  endian:
    switch-on: mark
    cases:
      1: le
      2: be
seq:
  - id: a
    type: u2
instances:
  mark:
    pos: 2
    type: u1
  far:
    pos: 0
    type: u2
";
    assert_eq!(data(source, &[1, 2, 1]), r#"{"a":513,"mark":1,"far":513}"#);
    assert_eq!(data(source, &[1, 2, 2]), r#"{"a":258,"mark":2,"far":258}"#);
    assert_eq!(data(source, &[1, 2, 3]), "no match");
}

#[test]
fn a_computed_place_in_the_stream_is_that_of_when_it_was_first_asked_for() {
    // The way descriptions keep where a type starts: a field that is never
    // there asks for it first.
    let source = described(
        "
seq:
  - id: skipped
    size: 1
  - id: parts
    type: part
    repeat: expr
    repeat-expr: 2
  - id: last
    type: part
  - id: x
    size: last.start - 4
types:
  part:
    seq:
      - id: save
        size: 0
        if: start < 0
      - id: a
        type: u1
      - id: b
        type: u1
    instances:
      start:
        value: _io.pos
      again:
        pos: start
        size: 2
      whole:
        value: _io.size
      ending:
        pos: whole - 1
        type: u1
",
    );
    let input = [9, 1, 2, 3, 4, 5, 6, 7];
    assert_eq!(
        data(&source, &input),
        concat!(
            r#"{"skipped":"09","parts":[{"a":1,"b":2,"again":"0102","ending":7},"#,
            r#"{"a":3,"b":4,"again":"0304","ending":7}],"#,
            r#""last":{"a":5,"b":6,"again":"0506","ending":7},"x":"07"}"#
        )
    );
    // The place is kept, and where the stream ends needs no keeping: it is
    // the same all along. The other number is where the stream starts.
    let part = &lowered(&source).plan.rules[2];
    assert_eq!(
        (part.name.as_str(), part.params, part.slots),
        ("t::part", 1, 2)
    );
    // Asked for by nothing before the end, it is where the end is.
    let later = source.replace(
        "      - id: save\n        size: 0\n        if: start < 0\n",
        "",
    );
    assert_eq!(data(&later, &input), "no match");
    let later = later
        .replace("size: 2", "size: 1")
        .replace("last.start - 4", "last.start - 7");
    let mut input = input.to_vec();
    input.push(8);
    assert!(data(&later, &input).contains(r#"{"a":1,"b":2,"again":"03","ending":8}"#));
}

#[test]
fn a_computed_place_is_worked_out_where_it_is_asked_for() {
    // After the field for what checks it, after the first round for what
    // ends a repetition, where the structure ends for the one that holds it,
    // at its position for an instance. Before a repetition, it is the same
    // for all its rounds.
    let source = described(
        "
seq:
  - id: a
    type: u1
    valid:
      expr: _ == here
  - id: many
    type: u1
    repeat: until
    repeat-until: _ == there
  - id: part
    type: part
  - id: x
    size: part.end
  - id: twice
    size: once - 5
    repeat: expr
    repeat-expr: 2
instances:
  here:
    value: _io.pos
  there:
    value: _io.pos
  once:
    value: _io.pos
  far:
    pos: 1
    size: at_far
  at_far:
    value: _io.pos
types:
  part:
    seq:
      - id: b
        type: u1
    instances:
      end:
        value: _io.pos - 4
",
    );
    assert_eq!(
        data(&source, &[1, 9, 9, 2, 0, 7, 8, 9]),
        r#"{"a":1,"many":[9,9,2],"part":{"b":0},"x":"07","twice":["08","09"],"far":"09"}"#
    );
    assert_eq!(data(&source, &[1, 9, 9, 4, 0, 7, 8, 9]), "no match");
    assert_eq!(data(&source, &[0, 9, 9, 2, 0, 7, 8, 9]), "no match");
}

#[test]
fn a_position_counts_from_the_start_of_the_stream_of_the_type() {
    let source = described(
        "
seq:
  - id: skipped
    size: 1
  - id: whole
    type: part
  - id: boxed
    type: part
    size: 3
  - id: rest
    size: 1
types:
  part:
    seq:
      - id: at
        type: s1
    instances:
      far:
        pos: at
        type: u1
      left:
        pos: at
        size-eos: true
",
    );
    // The first part is read in the stream of the file, the second in the
    // three bytes it is given.
    let input = [9, 4, 1, 20, 30, 40];
    assert_eq!(
        data(&source, &input),
        concat!(
            r#"{"skipped":"09","whole":{"at":4,"far":30,"left":"1e28"},"#,
            r#""boxed":{"at":1,"far":20,"left":"141e"},"rest":"28"}"#
        )
    );
    // It ends with them too, and there is nothing before its start:
    // nothing asks for these, and the structure is without them. At the
    // end of the stream and past it no byte is left to read, and no byte is
    // all that is left.
    let cases = [
        (3, r#"{"at":3,"left":""}"#),
        (4, r#"{"at":4,"left":""}"#),
        (-1, r#"{"at":-1}"#),
        (-2, r#"{"at":-2}"#),
    ];
    for (at, boxed) in cases {
        let input = [9, 4, at as u8, 20, 30, 40];
        let whole = r#"{"at":4,"far":30,"left":"1e28"}"#;
        let expected = format!(r#"{{"skipped":"09","whole":{whole},"boxed":{boxed},"rest":"28"}}"#);
        assert_eq!(data(&source, &input), expected, "{at}");
    }
    // Asked for, they must be there.
    let asked = source.replace(
        "  - id: rest\n    size: 1\n",
        "  - id: rest\n    size: boxed.far\n",
    );
    assert_eq!(
        data(&asked, &[9, 4, 1, 1, 30, 40]),
        concat!(
            r#"{"skipped":"09","whole":{"at":4,"far":30,"left":"1e28"},"#,
            r#""boxed":{"at":1,"far":1,"left":"011e"},"rest":"28"}"#
        )
    );
    for at in [3, 4, -1, -2] {
        assert_eq!(
            data(&asked, &[9, 4, at as u8, 1, 30, 40]),
            "no match",
            "{at}"
        );
    }
}

#[test]
fn an_instance_is_read_as_any_field_is() {
    let source = described(
        "
seq:
  - id: n
    type: u1
instances:
  absent:
    pos: 200
    type: u1
    if: n == 1
  some:
    pos: 1
    type: u1
    repeat: expr
    repeat-expr: n
  until:
    pos: 1
    type: pair
    repeat: until
    repeat-until: _.b == 0 or _index == 4
  all:
    pos: 3
    type: u2
    repeat: eos
  high:
    pos: 1
    type: b4
  low:
    pos: 1
    type: b3le
  kind:
    pos: n
    type:
      switch-on: n
      cases:
        2: pair
        _: u1
  checked:
    pos: 0
    type: u1
    valid:
      expr: _ < 4 and _ == n
  word:
    pos: 1
    type: strz
types:
  pair:
    seq:
      - id: a
        type: u1
      - id: b
        type: u1
",
    );
    let input = [2, 0x21, 0x43, 0x65, 0, 1, 0];
    assert_eq!(
        data(&source, &input),
        concat!(
            r#"{"n":2,"some":[33,67],"until":[{"a":33,"b":67},{"a":101,"b":0}],"#,
            r#""all":[101,1],"high":2,"low":1,"kind":{"a":67,"b":101},"checked":2,"#,
            r#""word":"!Ce"}"#
        )
    );
    // Its condition is what says whether it is read: where it holds, the
    // instance is not in the file, and the file is without it.
    let mut other = input;
    other[0] = 1;
    let read = lowered(&source);
    let left = |input: &[u8]| {
        let parsed = plan::run(&read.plan, input).unwrap().unwrap();
        let left = read.left_out(&parsed);
        let names: Vec<_> = left.iter().map(|left| left.name.clone()).collect();
        names.join(", ")
    };
    assert_eq!(left(&input), "");
    assert_eq!(left(&other), "t/absent");
    assert!(data(&source, &other).starts_with(r#"{"n":1,"some":[33],"#));
    // What it must be is checked.
    other[0] = 4;
    assert_eq!(left(&other), "t/checked");
    assert!(data(&source, &other).ends_with(r#""kind":0,"word":"!Ce"}"#));
    other[0] = 3;
    assert_eq!(left(&other), "");
    assert!(data(&source, &other).contains(r#""kind":101,"checked":3"#));
}

#[test]
fn what_a_condition_leaves_out_has_no_position() {
    let source = described(
        "
seq:
  - id: a
    type: s1
  - id: x
    size: far
instances:
  far:
    pos: 6 / (a - 2)
    type: u1
    if: a > 2
",
    );
    assert_eq!(data(&source, &[2]), r#"{"a":2,"x":""}"#);
    assert_eq!(data(&source, &[1]), r#"{"a":1,"x":""}"#);
    assert_eq!(data(&source, &[8, 1]), r#"{"a":8,"x":"01","far":1}"#);
    // A division by zero in a position is an error in Kaitai.
    let always = source.replace("    if: a > 2\n", "");
    assert_eq!(data(&always, &[8, 1]), r#"{"a":8,"x":"01","far":1}"#);
    assert_eq!(data(&always, &[2, 0]), "no match");
}

#[test]
fn an_instance_is_read_in_the_stream_that_io_names() {
    let source = described(
        "
seq:
  - id: head
    type: head
    size: 3
  - id: outer
    type: outer
    size: 4
  - id: here
    size: 1
instances:
  own:
    io: _root._io
    pos: _io.size - 1
    type: u1
  in_head:
    io: head._io
    pos: 1
    size-eos: true
  through:
    io: stream
    pos: 2
    type: u1
  stream:
    value: head._io
types:
  head:
    seq:
      - id: first
        type: u1
  outer:
    seq:
      - id: at
        type: u1
      - id: inner
        type: inner
        size: 2
  inner:
    seq:
      - id: k
        type: u1
    instances:
      in_file:
        io: _root._io
        pos: 6
        type: nested
      in_outer:
        io: _parent._io
        pos: 3
        type: u1
      in_head:
        io: _root.head._io
        pos: 0
        size-eos: true
      plain:
        io: _io
        pos: 0
        type: u1
  nested:
    seq:
      - id: v
        type: u1
      - id: rest
        size: _io.size - _io.pos
    instances:
      again:
        pos: 7
        type: u1
",
    );
    // Head: 0..3. Outer: 3..7. Inner: 4..6. The rest: 7..8.
    let input = [10, 11, 12, 13, 14, 15, 16, 17];
    assert_eq!(
        data(&source, &input),
        concat!(
            r#"{"head":{"first":10},"outer":{"at":13,"inner":{"k":14,"#,
            r#""in_file":{"v":16,"rest":"11","again":17},"in_outer":16,"#,
            r#""in_head":"0a0b0c","plain":14}},"here":"11","own":17,"#,
            r#""in_head":"0b0c","through":12}"#
        )
    );
}

#[test]
fn a_stream_that_cannot_be_named_is_refused_by_name() {
    let source = |io: &str, lines: &str| {
        described(&format!(
            "
seq:
  - id: part
    type: part
  - id: raw
    size: 1
  - id: many
    type: part
    repeat: expr
    repeat-expr: 1
  - id: later
    type: part
instances:
  one:
    value: part
  far:
    io: {io}
    pos: 0
{lines}
types:
  part:
    seq:
      - id: a
        type: u1
"
        ))
    };
    let stream = "instance/io that is not the stream of a structure";
    let cases = [
        ("part._io", "    size: part.a", "lowered"),
        ("one._io", "    size: 1", "lowered"),
        ("part", "    size: 1", stream),
        ("nope", "    size: 1", stream),
        ("'part.a == 1 ? _io : part._io'", "    size: 1", "lowered"),
        ("part._io.size", "    size: 1", stream),
        ("nope._io", "    size: 1", "expr/name not found"),
        ("one", "    size: 1", "expr/name not found"),
        ("'many[0]._io'", "    size: 1", "lowered"),
        ("many._io", "    size: 1", "expr/array: _io"),
        ("raw._io", "    size: 1", "expr/bytes: _io"),
        ("part._io", "    size: _io.size", "lowered"),
        ("part._io", "    size: _io.size - _io.pos", "lowered"),
        ("part._io", "    size: 1\n    if: _io.eof", "lowered"),
    ];
    for (io, lines, expected) in cases {
        let source = source(io, lines);
        // Nobody needs it: it is left out, and the rest is read.
        let unread = lowered(&source).unread;
        let left: &[&str] = if expected == "lowered" {
            &[]
        } else {
            &["t/far"]
        };
        assert_eq!(unread, left, "{io} {lines}");
        // Something needs it: what stands in its way is said.
        let used = source.replace(
            "instances:\n",
            "  - id: x\n    size: 'far == [1] ? 1 : 0'\ninstances:\n",
        );
        let found = refused(&used);
        if expected == "lowered" {
            assert_eq!(found, [expected], "{io} {lines}");
        } else {
            let at = if io == "one" { "t::part" } else { "t/far" };
            assert!(
                found.contains(&format!("{at}: {expected}")),
                "{io} {lines}: {found:?}"
            );
        }
    }
}

#[test]
fn what_cannot_be_read_and_is_not_needed_is_left_out_alone() {
    let source = described(
        "
seq:
  - id: a
    type: u1
instances:
  good:
    pos: 0
    type: u1
  packed:
    pos: 0
    size: 1
    process: mine([])
  nowhere:
    size: 0
    repeat: eos
  holder:
    pos: 0
    type: holder
  other:
    pos: 0
    type: u1
  spoiled:
    pos: 0
    type: spoiled
  asking:
    pos: spoiled.b
    type: u1
types:
  holder:
    seq:
      - id: b
        type: u1
    instances:
      inside:
        pos: 0
        type: spoiled
      fine:
        pos: 0
        type: u1
  spoiled:
    seq:
      - id: b
        size: 1
        process: mine([])
",
    );
    let found = lowered(&source);
    assert_eq!(
        found.unread,
        [
            "t/asking",
            "t/nowhere",
            "t/packed",
            "t/spoiled",
            "t::holder/inside"
        ]
    );
    assert_eq!(
        spans(&found, &[7]),
        "t/a 0..1, t/good 0..1, t/holder 0..1, t::holder/b 0..1, t::holder/fine 0..1, \
         t/other 0..1"
    );
    // One that an expression needs is what stands in the way.
    let needing = |size: &str| {
        let field = format!("  - id: x\n    size: {size}\ninstances:\n  good:");
        refused(&source.replace("instances:\n  good:", &field))
    };
    assert_eq!(needing("good"), ["lowered"]);
    assert_eq!(
        needing("nowhere.size"),
        ["t/nowhere: instance/with no position, repeated to the end of its stream"]
    );
    assert_eq!(needing("holder.fine"), ["lowered"]);
    assert_eq!(
        needing("holder.inside.b"),
        [
            "t::spoiled: expr/bytes as a value",
            "t::spoiled/b: process/argument that is an empty list"
        ]
    );
}

#[test]
fn an_instance_is_refused_where_it_cannot_be_named() {
    let with = |lines: &str| {
        refused(&described(&format!(
            "
seq:
  - id: n
    type: u1
  - id: x
{lines}
  - id: later
    type: u1
instances:
  many:
    pos: 0
    type: pair
    repeat: expr
    repeat-expr: 1
  raw:
    pos: 0
    size: 1
  after:
    pos: later
    type: u1
  itself:
    pos: itself
    type: u1
  checks:
    pos: 0
    type: u1
    valid:
      expr: _ == x
  loop_a:
    pos: loop_b
    type: u1
  loop_b:
    value: loop_a + 1
  valid:
    pos: 0
    type: u1
    valid: 1
  either:
    pos: 0
    type:
      switch-on: n
      cases:
        1: pair
        2: u1
  pair:
    pos: 0
    type: pair
types:
  pair:
    seq:
      - id: p
        type: u1
"
        )))
    };
    let cases = [
        ("    size: many", "t/x: expr/an array as a value"),
        ("    size: many.p", "t/x: expr/array: p"),
        ("    size: raw", "t/x: expr/bytes as a value"),
        ("    size: raw.to_i", "t/x: expr/bytes: to_i"),
        ("    size: pair", "t/x: expr/a structure as a value"),
        ("    size: either.p", "t/x: expr/field of a choice of types"),
        ("    size: valid.foo", "t/x: expr/method: foo"),
        (
            "    size: 'valid == \"a\" ? 1 : 0'",
            "t/x: expr/a number compared with a string",
        ),
        (
            "    size: 'many == \"a\" ? 1 : 0'",
            "t/x: expr/an array compared with a string",
        ),
        (
            "    size: after",
            "t/after: expr/field that is not read yet",
        ),
        ("    size: itself", "t/itself: instance/defined by itself"),
        ("    size: loop_b", "t/loop_a: instance/defined by itself"),
        // The field being read is not read yet for an instance it needs,
        // whatever that instance checks of itself.
        (
            "    type: u1\n    if: checks == 1",
            "t/checks: expr/field that is not read yet",
        ),
        (
            "    type: u1\n    valid:\n      expr: _ == valid",
            "lowered",
        ),
    ];
    for (lines, expected) in cases {
        assert_eq!(with(lines), [expected], "{lines}");
    }
}

#[test]
fn an_instance_with_the_name_of_a_field_is_not_the_one_named() {
    let source = described(
        "
seq:
  - id: a
    type: u1
  - id: b
    type: inner
  - id: x
    size: b.n
instances:
  a:
    pos: 2
    type: u1
types:
  inner:
    seq:
      - id: n
        type: u1
    instances:
      n:
        pos: 0
        type: u1
",
    );
    let found = lowered(&source);
    assert_eq!(
        spans(&found, &[5, 1, 9]),
        "t/a 0..1, t/b 1..2, t::inner/n 1..2, t::inner/n 0..1, t/x 2..3, t/a 2..3"
    );
}

#[test]
fn what_is_too_much_is_left_out_or_refused_and_does_not_crash() {
    // Instances each read where the next one says, deeper than an
    // expression may be.
    let chain = |length: usize| {
        let mut source = String::from("seq:\n  - id: x\n    size: i0\ninstances:\n");
        for at in 0..length {
            let next = at + 1;
            source.push_str(&format!("  i{at}:\n    pos: i{next}\n    type: u1\n"));
        }
        described(&format!("{source}  i{length}:\n    pos: 0\n    type: u1\n"))
    };
    let deep = lowered(&chain(12));
    assert_eq!(deep.unread, Vec::<String>::new());
    assert!(spans(&deep, &[0]).starts_with("t/i12 0..1, t/i11 0..1, "));
    for length in [100, 2000] {
        let found = refused(&chain(length));
        assert!(
            found
                .iter()
                .any(|one| one.ends_with("expr/nested more than 64 deep")),
            "{found:?}"
        );
    }

    // More numbers than a rule keeps: the instance that would need one more
    // is left out, or stands in the way when it is needed.
    let kept = |last: &str| {
        let mut source = String::from("seq:\n");
        for at in 0..MAX_KEPT {
            source.push_str(&format!("  - id: f{at}\n    type: u1\n"));
        }
        source.push_str(last);
        source.push_str("instances:\n");
        for at in 0..MAX_KEPT {
            source.push_str(&format!("  i{at}:\n    pos: f{at}\n    type: u1\n"));
        }
        described(&source)
    };
    // One is taken by the start of the stream.
    let found = lowered(&kept(""));
    assert_eq!(found.unread, [format!("t/i{}", MAX_KEPT - 1)]);
    assert_eq!(found.plan.rules[1].slots, MAX_KEPT);
    // Every field, added four by four so that the sum itself is not deep.
    let mut sum: Vec<String> = (0..MAX_KEPT).map(|at| format!("f{at}")).collect();
    while sum.len() > 1 {
        let fours = sum.chunks(4).map(|part| format!("({})", part.join(" + ")));
        sum = fours.collect();
    }
    let last = format!("  - id: x\n    size: {} + i0\n", sum[0]);
    assert_eq!(refused(&kept(&last)), ["t: type/more than 32 values kept"]);

    // Many that cannot be read are each tried once.
    let mut source = String::from("instances:\n");
    for at in 0..200 {
        let process = if at % 3 == 0 {
            ""
        } else {
            "    process: mine([])\n"
        };
        source.push_str(&format!("  i{at}:\n    pos: 0\n    size: 1\n{process}"));
    }
    let found = lowered(&described(&source));
    assert_eq!(found.unread.len(), 133);
    // Each of the others, and the two fields that say it was left out.
    assert_eq!(found.plan.fields.len(), 3 * 67);
}

#[test]
fn an_instance_of_an_imported_type_reads_in_its_own_stream() {
    let first = "
meta:
  id: t
  imports:
    - other
seq:
  - id: a
    type: u1
  - id: part
    type: other
    size: 2
";
    let other = "
meta:
  id: other
seq:
  - id: b
    type: u1
instances:
  far:
    pos: 1
    type: u1
  up:
    pos: _root.b
    type: u1
";
    let found = lower(&library(&[first, other], &[&[1], &[]])).unwrap();
    assert_eq!(found.unread, Vec::<String>::new());
    assert_eq!(
        spans(&found, &[9, 1, 7]),
        "t/a 0..1, t/part 1..3, other/b 1..2, other/far 2..3, other/up 2..3"
    );
}
