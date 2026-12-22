//! Descriptions lowered to plans, and the plans run on bytes by the
//! reference engine.
//!
//! The lowering is in `trame-core`. It is tested here because this is where
//! a structure can be written as a description.

use trame_core::lower::{Cut, Ender, Field, Lowered, Reading, Unsupported, lower};
use trame_core::model::{Extent, Library, Size};
use trame_core::plan::build::{
    also, call, call_into, field, keep, lit, peek, prim as number, set, skip, slot, sub,
};
use trame_core::plan::{self, Num, Op, Plan, known};
use trame_core::prim::{Order, Prim};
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

/// The same for the plan of a description.
fn reads(source: &str, input: &[u8]) -> String {
    read(&lowered(source).plan, input)
}

fn sample(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../trame-core/tests/data/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

/// The fields a plan finds, with the names of a plan written by hand:
/// `rename` gives the name of each field to keep.
fn fields(plan: &Plan, input: &[u8], rename: impl Fn(&str) -> Option<&str>) -> Vec<String> {
    let parsed = plan::run(plan, input).unwrap().expect("no match");
    assert_eq!(parsed.end, input.len());
    let named = |span: &plan::Span| {
        let name = rename(&plan.fields[span.field as usize])?;
        Some(format!("{name} {}..{}", span.start, span.end))
    };
    parsed.spans.iter().filter_map(named).collect()
}

#[test]
fn the_plan_of_a_description_is_one_rule_for_each_type() {
    let source = "
meta:
  id: file
  endian: be
seq:
  - id: magic
    contents: AB
  - id: len
    type: u4
  - id: body
    type: body(len)
    size: len
  - id: rest
    type: rest(_io.size - _io.pos)
types:
  body:
    params:
      - id: n
        type: u4
    seq:
      - id: data
        size-eos: true
  rest:
    params:
      - id: left
        type: u4
    seq:
      - id: all
        size: _io.size - _io.pos
";
    let Lowered { plan, unread, .. } = lowered(source);
    assert_eq!(unread, Vec::<String>::new());
    let fields = [
        "file/magic",
        "file/len",
        "file/body",
        "file/rest",
        "file::rest/all",
        "file::body/data",
    ];
    assert_eq!(plan.fields, fields);
    let [file, body, rest] = &plan.rules[..] else {
        panic!("three rules are expected");
    };
    assert_eq!(
        (file.name.as_str(), file.params, file.slots),
        ("file", 0, 1)
    );
    assert_eq!(
        (body.name.as_str(), body.params, body.slots),
        ("file::body", 1, 1)
    );
    assert_eq!(
        (rest.name.as_str(), rest.params, rest.slots),
        ("file::rest", 1, 1)
    );
    // A number is kept when something names it. Arguments are passed as
    // they are written, and what is left of a stream needs nothing else.
    let boxed = Op::Seq(vec![call(1, [slot(0)]), skip(Num::Left)]);
    let expected = Op::Seq(vec![
        field(0, lit(b"AB")),
        field(1, keep(Prim::U32Be, 0)),
        field(2, sub(slot(0), boxed)),
        field(3, call(2, [Num::Left])),
    ]);
    assert_eq!(file.body, expected);
    assert_eq!(body.body, Op::Seq(vec![field(5, skip(Num::Left))]));
    assert_eq!(rest.body, Op::Seq(vec![field(4, skip(Num::Left))]));
}

#[test]
fn a_description_of_png_reads_a_png_as_the_plan_written_by_hand() {
    let source = r#"
meta:
  id: png
  endian: be
seq:
  - id: signature
    contents: [0x89, "PNG", 13, 10, 26, 10]
  - id: chunks
    type: chunk
    repeat: eos
types:
  chunk:
    seq:
      - id: length
        type: u4
      - id: type
        type: str
        size: 4
        encoding: ASCII
      - id: data
        size: length
      - id: crc
        type: u4
"#;
    let input = sample("tiny.png");
    let by_hand = fields(&known::png(), &input, |name| Some(name));
    let mut found = fields(&lowered(source).plan, &input, |name| {
        Some(match name.rsplit_once('/')?.1 {
            "chunks" => "chunk",
            other => other,
        })
    });
    // The description also says where all the chunks together are.
    assert_eq!(found.remove(1), format!("chunk 8..{}", input.len()));
    assert_eq!(found, by_hand);
    assert!(found.len() > 10, "{found:?}");
}

#[test]
fn a_description_of_riff_reads_a_wav_as_the_plan_written_by_hand() {
    let source = "
meta:
  id: riff
  endian: le
seq:
  - id: magic
    contents: RIFF
  - id: size
    type: u4
  - id: body
    type: body
    size: size
types:
  body:
    seq:
      - id: form
        size: 4
      - id: chunks
        type: chunk
        repeat: eos
  chunk:
    seq:
      - id: id
        size: 4
      - id: size
        type: u4
      - id: data
        size: size
      - id: pad
        size: size % 2
";
    let input = sample("tiny.wav");
    let by_hand = fields(&known::riff(), &input, |name| Some(name));
    let plan = lowered(source).plan;
    let found = fields(&plan, &input, |name| match name {
        // What the plan written by hand does not name.
        "riff/magic" | "riff/body" | "riff::chunk/pad" => None,
        "riff::body/chunks" => Some("chunk"),
        other => Some(other.rsplit_once('/')?.1),
    });
    let whole = format!("chunk 12..{}", input.len());
    let chunks: Vec<String> = found
        .iter()
        .filter(|span| **span != whole)
        .cloned()
        .collect();
    assert_eq!(chunks, by_hand);
    assert_eq!(found.len(), by_hand.len() + 1);
    assert!(by_hand.len() > 6, "{by_hand:?}");

    // A chunk of odd length is followed by one byte of padding.
    let odd = b"RIFF\x16\0\0\0WAVEodd \x01\0\0\0x\0even\0\0\0\0";
    let expected = "30: riff/magic 0..4, riff/size 4..8, riff/body 8..30, \
        riff::body/form 8..12, riff::body/chunks 12..30, \
        riff::body/chunks 12..22, riff::chunk/id 12..16, riff::chunk/size 16..20, \
        riff::chunk/data 20..21, riff::chunk/pad 21..22, \
        riff::body/chunks 22..30, riff::chunk/id 22..26, riff::chunk/size 26..30, \
        riff::chunk/data 30..30, riff::chunk/pad 30..30";
    assert_eq!(read(&plan, odd), expected);
    // Without it, the next chunk is read one byte too far and does not fit.
    let unpadded = b"RIFF\x15\0\0\0WAVEodd \x01\0\0\0xeven\0\0\0\0";
    assert_eq!(read(&plan, unpadded), "no match");
    // The chunks must end where the size of the file says.
    let short = b"RIFF\x12\0\0\0WAVEodd \x01\0\0\0x\0even\0\0\0\0";
    assert_eq!(read(&plan, short), "no match");
}

#[test]
fn numbers_are_read_in_the_order_their_type_says() {
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: a
    type: u2
    valid: 1
  - id: b
    type: u2be
    valid: 1
  - id: c
    type: inner
  - id: d
    type: other
types:
  inner:
    seq:
      - id: x
        type: u2
        valid: 2
      - id: deep
        type: deeper
    types:
      deeper:
        seq:
          - id: y
            type: s4
            valid: -2
  other:
    meta:
      endian: be
    seq:
      - id: z
        type: u2
        valid: 3
      - id: w
        type: f4
";
    let plan = lowered(source).plan;
    let input = b"\x01\0\0\x01\x02\0\xfe\xff\xff\xff\0\x03\0\0\0\0";
    let expected = "16: t/a 0..2, t/b 2..4, t/c 4..10, t::inner/x 4..6, t::inner/deep 6..10, \
        t::inner::deeper/y 6..10, t/d 10..16, t::other/z 10..12, t::other/w 12..16";
    assert_eq!(read(&plan, input), expected);
    // Each number the other way round is another number.
    for at in [0, 2, 4, 6, 10] {
        let mut other = input.to_vec();
        other.swap(at, at + 1);
        assert_eq!(read(&plan, &other), "no match", "{at}");
    }
    assert_eq!(read(&plan, &input[..15]), "no match");
}

#[test]
fn bytes_go_as_far_as_their_extent_says() {
    let boxed = "
meta:
  id: t
seq:
  - id: len
    type: u1
  - id: box
    type: pair
    size: len
  - id: tail
    type: tail
    size: 3
types:
  pair:
    seq:
      - id: a
        type: u1
      - id: b
        type: u1
  tail:
    seq:
      - id: first
        type: u1
      - id: rest
        size-eos: true
";
    // A structure need not fill its bytes; it must fit in them.
    let expected = "8: t/len 0..1, t/box 1..5, t::pair/a 1..2, t::pair/b 2..3, \
        t/tail 5..8, t::tail/first 5..6, t::tail/rest 6..8";
    assert_eq!(reads(boxed, b"\x04abcdxyz"), expected);
    assert_eq!(reads(boxed, b"\x01axyz"), "no match");
    assert_eq!(reads(boxed, b"\x04abcdxy"), "no match");

    let ended =
        |keys: &str| format!("meta:\n  id: t\nseq:\n  - id: s\n{keys}  - id: next\n    size: 1\n");
    // A zero ends the string and is passed over.
    let strz = ended("    type: strz\n");
    assert_eq!(reads(&strz, b"hi\0x"), "4: t/s 0..2, t/next 3..4");
    assert_eq!(reads(&strz, b"\0x"), "2: t/s 0..0, t/next 1..2");
    assert_eq!(reads(&strz, b"hi"), "no match");
    // Any byte may end bytes.
    let line = ended("    terminator: 0x0a\n");
    assert_eq!(reads(&line, b"ab\ncd"), "4: t/s 0..2, t/next 3..4");
    assert_eq!(reads(&line, b"ab\0cd"), "no match");
    // The terminator as part of the value.
    let kept = ended("    terminator: 0x0a\n    include: true\n");
    assert_eq!(reads(&kept, b"ab\ncd"), "4: t/s 0..3, t/next 3..4");
    assert_eq!(reads(&kept, b"abcd"), "no match");
    // The terminator left for the next field.
    let left = ended("    terminator: 0x3b\n    consume: false\n");
    assert_eq!(reads(&left, b"xy;z"), "3: t/s 0..2, t/next 2..3");
    assert_eq!(reads(&left, b"xyz"), "no match");
    // The end of the stream instead of the terminator.
    let open = "meta:\n  id: t\nseq:\n  - id: s\n    type: strz\n    eos-error: false\n";
    assert_eq!(reads(open, b"hi"), "2: t/s 0..2");
    assert_eq!(reads(open, b"hi\0x"), "3: t/s 0..2");
    let open = "meta:\n  id: t\nseq:\n  - id: s\n    terminator: 0x3b\n    eos-error: false\n    consume: false\n";
    assert_eq!(reads(open, b"xy"), "2: t/s 0..2");
    assert_eq!(reads(open, b"xy;z"), "2: t/s 0..2");
    let open = "meta:\n  id: t\nseq:\n  - id: s\n    terminator: 0x3b\n    eos-error: false\n    include: true\n";
    assert_eq!(reads(open, b"xy"), "2: t/s 0..2");
    assert_eq!(reads(open, b"xy;z"), "3: t/s 0..3");

    // Inside counted bytes, a terminator or a padding changes the value
    // only: the bytes counted are read.
    let padded = ended("    type: str\n    size: 4\n    terminator: 0\n    pad-right: 0x20\n");
    assert_eq!(reads(&padded, b"a\0  x"), "5: t/s 0..4, t/next 4..5");
    let counted = ended("    type: strz\n    size: 4\n");
    assert_eq!(reads(&counted, b"abcdx"), "5: t/s 0..4, t/next 4..5");
    assert_eq!(reads(&counted, b"abcd"), "no match");
    let to_end = "meta:\n  id: t\nseq:\n  - id: s\n    size-eos: true\n";
    assert_eq!(reads(to_end, b"abc"), "3: t/s 0..3");
    assert_eq!(reads(to_end, b""), "0: t/s 0..0");
}

#[test]
fn a_field_is_repeated_a_number_of_times_to_the_end_or_until_a_value() {
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: count
    type: u1
  - id: items
    type: u2
    repeat: expr
    repeat-expr: count
  - id: sized
    size: _index + 1
    repeat: expr
    repeat-expr: 2
  - id: until
    type: u1
    repeat: until
    repeat-until: _ == 0xff
  - id: rest
    type: u1
    repeat: eos
";
    let plan = lowered(source).plan;
    let input = b"\x02\x01\0\x02\0abc\x05\x06\xff\x07\x08";
    let expected = "13: t/count 0..1, t/items 1..5, t/items 1..3, t/items 3..5, \
        t/sized 5..8, t/sized 5..6, t/sized 6..8, \
        t/until 8..11, t/until 8..9, t/until 9..10, t/until 10..11, \
        t/rest 11..13, t/rest 11..12, t/rest 12..13";
    assert_eq!(read(&plan, input), expected);
    // Nothing is left for the last field: it is there, and empty.
    let expected = expected.replace("13: ", "11: ");
    let expected = expected.replace(
        ", t/rest 11..13, t/rest 11..12, t/rest 12..13",
        ", t/rest 11..11",
    );
    assert_eq!(read(&plan, &input[..11]), expected);
    // The value that ends the third field never comes.
    assert_eq!(read(&plan, &input[..10]), "no match");
    // More items are announced than there are bytes.
    assert_eq!(read(&plan, b"\x09\x01\0\x02\0abc\xff"), "no match");
    // No item at all.
    assert_eq!(
        read(&plan, b"\0abc\xff"),
        "5: t/count 0..1, t/items 1..1, t/sized 1..4, t/sized 1..2, t/sized 2..4, \
        t/until 4..5, t/until 4..5, t/rest 5..5"
    );

    // The rounds are counted from zero, also where a value ends them.
    let counted = "
meta:
  id: t
seq:
  - id: a
    size: 1
    repeat: until
    repeat-until: _index == 2
  - id: b
    type: u1
    repeat: until
    repeat-until: _ == _index
";
    let expected = "6: t/a 0..3, t/a 0..1, t/a 1..2, t/a 2..3, \
        t/b 3..6, t/b 3..4, t/b 4..5, t/b 5..6";
    assert_eq!(reads(counted, b"xyz\x07\x07\x02\x09"), expected);
    assert_eq!(reads(counted, b"xy"), "no match");

    // To the end means the end of the bytes the type was given.
    let boxed = "
meta:
  id: t
seq:
  - id: box
    type: list
    size: 2
  - id: after
    size: 1
types:
  list:
    seq:
      - id: all
        type: u1
        repeat: eos
";
    let expected =
        "3: t/box 0..2, t::list/all 0..2, t::list/all 0..1, t::list/all 1..2, t/after 2..3";
    assert_eq!(reads(boxed, b"abc"), expected);
}

#[test]
fn a_field_is_read_when_its_condition_holds_and_as_the_type_a_value_chooses() {
    let source = "
meta:
  id: t
  endian: be
seq:
  - id: kind
    type: u1
    enum: kinds
  - id: flag
    type: u1
  - id: opt
    type: u2
    if: flag != 0
  - id: body
    type:
      switch-on: kind
      cases:
        'kinds::short': u1
        'kinds::long': u4
        3: pair
        _: strz
  - id: boxed
    size: 2
    type:
      switch-on: kind
      cases:
        1: u1
        true: u2
  - id: free
    type:
      switch-on: kind
      cases:
        2: u1
types:
  pair:
    seq:
      - id: a
        type: u1
      - id: b
        type: u1
enums:
  kinds:
    1: short
    2: long
";
    let plan = lowered(source).plan;
    // No case and no default: nothing is read, or the bytes counted.
    assert_eq!(
        read(&plan, b"\x01\0\x7fxy"),
        "5: t/kind 0..1, t/flag 1..2, t/body 2..3, t/boxed 3..5"
    );
    assert_eq!(
        read(&plan, b"\x02\x01ab1234xyz"),
        "11: t/kind 0..1, t/flag 1..2, t/opt 2..4, t/body 4..8, t/boxed 8..10, t/free 10..11"
    );
    assert_eq!(
        read(&plan, b"\x03\0abxy"),
        "6: t/kind 0..1, t/flag 1..2, t/body 2..4, t::pair/a 2..3, t::pair/b 3..4, t/boxed 4..6"
    );
    assert_eq!(
        read(&plan, b"\x09\0hi\0xy"),
        "7: t/kind 0..1, t/flag 1..2, t/body 2..4, t/boxed 5..7"
    );
    assert_eq!(read(&plan, b"\x02\x01ab1234xy"), "no match");
    assert_eq!(read(&plan, b"\x09\0hi"), "no match");

    // A number chosen among numbers is a number: it can be used.
    let number = "
meta:
  id: t
  endian: le
seq:
  - id: wide
    type: u1
  - id: len
    type:
      switch-on: wide
      cases:
        0: u1
        _: u2
    valid:
      max: 3
  - id: data
    size: len
";
    assert_eq!(
        reads(number, b"\0\x02ab"),
        "4: t/wide 0..1, t/len 1..2, t/data 2..4"
    );
    assert_eq!(
        reads(number, b"\x01\x03\0abc"),
        "6: t/wide 0..1, t/len 1..3, t/data 3..6"
    );
    assert_eq!(reads(number, b"\x01\x04\0abcd"), "no match");
}

#[test]
fn a_type_is_given_its_arguments_and_the_values_it_takes_from_above() {
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: width
    type: u1
  - id: unit
    type: u1
  - id: rows
    type: row(width, unit == 1)
    repeat: expr
    repeat-expr: 2
types:
  row:
    params:
      - id: len
        type: u1
      - id: wide
        type: bool
    seq:
      - id: cells
        size: len
      - id: extra
        size: _parent.unit
        if: wide
      - id: tail
        type: tail
    types:
      tail:
        seq:
          - id: a
            size: _root.width
          - id: b
            size: _parent._parent.unit + _parent.len
";
    let Lowered { plan, .. } = lowered(source);
    let row = "t::row/cells 2..4, t::row/extra 4..5, t::row/tail 5..10, \
        t::row::tail/a 5..7, t::row::tail/b 7..10";
    let next = row.replace("2..4", "10..12").replace("4..5", "12..13");
    let next = next
        .replace("5..10", "13..18")
        .replace("5..7", "13..15")
        .replace("7..10", "15..18");
    let expected = format!(
        "18: t/width 0..1, t/unit 1..2, t/rows 2..18, t/rows 2..10, {row}, t/rows 10..18, {next}"
    );
    assert_eq!(read(&plan, b"\x02\x010123456701234567"), expected);
    assert_eq!(read(&plan, b"\x02\x01012345670123456"), "no match");
    // Another unit: no extra, and a longer tail.
    let expected = "24: t/width 0..1, t/unit 1..2, t/rows 2..24, \
        t/rows 2..13, t::row/cells 2..4, t::row/tail 4..13, t::row::tail/a 4..6, t::row::tail/b 6..13, \
        t/rows 13..24, t::row/cells 13..15, t::row/tail 15..24, t::row::tail/a 15..17, t::row::tail/b 17..24";
    assert_eq!(read(&plan, b"\x02\x050123456789a0123456789a"), expected);

    // A rule takes what it is given after its parameters, each value once.
    let params: Vec<(&str, usize)> = plan
        .rules
        .iter()
        .map(|rule| (rule.name.as_str(), rule.params))
        .collect();
    assert_eq!(params, [("t", 0), ("t::row", 4), ("t::row::tail", 3)]);
}

#[test]
fn a_value_of_a_structure_is_given_back_to_the_field_that_holds_it() {
    let source = "
meta:
  id: t
seq:
  - id: head
    type: head
  - id: body
    size: head.len
types:
  head:
    seq:
      - id: len
        type: u1
      - id: pad
        type: u1
";
    let Lowered { plan, .. } = lowered(source);
    assert_eq!(
        plan.fields,
        ["t/head", "t/body", "t::head/len", "t::head/pad"]
    );
    let [file, head] = &plan.rules[..] else {
        panic!("{plan:?}");
    };
    // The rule of the structure gives the number back, and the call keeps it.
    let body = [
        field(0, call_into(1, [], [Some(0)])),
        field(1, skip(slot(0))),
    ];
    assert_eq!((file.slots, &file.body), (1, &Op::Seq(body.to_vec())));
    assert_eq!(file.gives, []);
    let body = [field(2, keep(Prim::U8, 0)), field(3, number(Prim::U8))];
    assert_eq!((head.slots, &head.body), (1, &Op::Seq(body.to_vec())));
    assert_eq!(head.gives, [slot(0)]);
    let expected = "5: t/head 0..2, t::head/len 0..1, t::head/pad 1..2, t/body 2..5";
    assert_eq!(read(&plan, b"\x03-abcdef"), expected);
    assert_eq!(read(&plan, b"\x03-ab"), "no match");

    // A rule gives back what any caller asks for, and each call keeps what
    // its own field is asked for.
    let source = "
meta:
  id: t
seq:
  - id: a
    type: pair
  - id: b
    type: pair
  - id: x
    size: a.p + a.p
  - id: y
    size: b.q
types:
  pair:
    seq:
      - id: p
        type: u1
      - id: q
        type: u1
";
    let Lowered { plan, .. } = lowered(source);
    let [file, pair] = &plan.rules[..] else {
        panic!("{plan:?}");
    };
    let body = [
        field(0, call_into(1, [], [Some(0), None])),
        field(1, call_into(1, [], [None, Some(1)])),
        field(2, skip(slot(0) + slot(0))),
        field(3, skip(slot(1))),
    ];
    assert_eq!((file.slots, &file.body), (2, &Op::Seq(body.to_vec())));
    assert_eq!((pair.slots, &pair.gives[..]), (2, &[slot(0), slot(1)][..]));
    let expected = "10: t/a 0..2, t::pair/p 0..1, t::pair/q 1..2, \
        t/b 2..4, t::pair/p 2..3, t::pair/q 3..4, t/x 4..8, t/y 8..10";
    assert_eq!(read(&plan, b"\x02\x07\x09\x02abcdefgh"), expected);
}

#[test]
fn what_a_structure_gives_back_is_anything_it_can_name() {
    // A structure it holds itself, a computed instance, a parameter, what
    // it takes from above, and the size of its stream.
    let source = "
meta:
  id: t
seq:
  - id: unit
    type: u1
  - id: head
    type: head(3)
  - id: a
    size: head.inner.n
  - id: b
    size: head.twice
  - id: c
    size: head.extra
  - id: d
    size: head.inner.above
  - id: boxed
    type: head(0)
    size: 4
  - id: e
    size: head._io.size.to_i - 24
  - id: f
    size: boxed._io.size + boxed.inner._io.size - 7
  - id: tail
    type: tail
types:
  head:
    params:
      - id: extra
        type: u1
    seq:
      - id: len
        type: u1
      - id: inner
        type: inner
    instances:
      twice:
        value: len * 2
    types:
      inner:
        seq:
          - id: n
            type: u1
        instances:
          above:
            value: _root.unit + _parent.len
  tail:
    seq:
      - id: z
        size: _parent.head.len
      - id: y
        size: _root.head.inner.n
";
    let Lowered { plan, .. } = lowered(source);
    // unit 5, then len 1 and n 2: a 2, b 2, c 3, d 6. The first head is
    // read from the whole stream, 27 bytes: e is 3. The boxed head is 4
    // bytes long, and so is the stream of what it holds: f is 1. Then z 1
    // and y 2.
    let input = b"\x05\x01\x02aabbcccdddddd\x00\x00..eeefZyy";
    let expected = "27: t/unit 0..1, t/head 1..3, t::head/len 1..2, t::head/inner 2..3, \
        t::head::inner/n 2..3, t/a 3..5, t/b 5..7, t/c 7..10, t/d 10..16, \
        t/boxed 16..20, t::head/len 16..17, t::head/inner 17..18, t::head::inner/n 17..18, \
        t/e 20..23, t/f 23..24, t/tail 24..27, t::tail/z 24..25, t::tail/y 25..27";
    assert_eq!(read(&plan, input), expected);
    // One byte less in the stream is one byte less in e.
    let shorter = expected
        .replace("27: ", "26: ")
        .replace("t/e 20..23, t/f 23..24", "t/e 20..22, t/f 22..23")
        .replace("t/tail 24..27", "t/tail 23..26")
        .replace("z 24..25", "z 23..24")
        .replace("y 25..27", "y 24..26");
    assert_eq!(read(&plan, &input[1..]), "no match");
    assert_eq!(read(&plan, &[&input[..20], &input[21..]].concat()), shorter);
    let gives: Vec<(&str, usize)> = plan
        .rules
        .iter()
        .map(|rule| (rule.name.as_str(), rule.gives.len()))
        .collect();
    // Each value once, whoever asks: the head gives seven, five of its own
    // and two of streams. The first rule says where the stream starts.
    let expected = [
        ("t", 0),
        ("t", 0),
        ("t::head", 7),
        ("t::tail", 0),
        ("t::head::inner", 3),
    ];
    assert_eq!(gives, expected);

    // A computed instance that stands for a structure is that structure.
    let source = "
meta:
  id: t
seq:
  - id: head
    type: head
  - id: part
    type: part
instances:
  first:
    value: head
types:
  head:
    seq:
      - id: len
        type: u1
  part:
    seq:
      - id: a
        size: start.len
      - id: b
        size: _root.first.len + 1
    instances:
      start:
        value: _parent.first
";
    let expected = "6: t/head 0..1, t::head/len 0..1, t/part 1..6, t::part/a 1..3, t::part/b 3..6";
    assert_eq!(reads(source, b"\x02aabbb"), expected);
}

#[test]
fn a_structure_that_was_not_read_gives_nothing_and_one_read_again_gives_anew() {
    // Under a condition that does not hold, what the structure would give is 0.
    let source = "
meta:
  id: t
seq:
  - id: has
    type: u1
  - id: opt
    type: head
    if: has == 1
  - id: body
    size: opt.len + 1
types:
  head:
    seq:
      - id: len
        type: u1
";
    assert_eq!(
        reads(source, b"\x01\x02abc"),
        "5: t/has 0..1, t/opt 1..2, t::head/len 1..2, t/body 2..5"
    );
    assert_eq!(reads(source, b"\x00\x02abc"), "2: t/has 0..1, t/body 1..2");

    // `_` is the structure that a repetition just read.
    let source = "
meta:
  id: t
seq:
  - id: items
    type: item
    repeat: until
    repeat-until: _.last == 1 or _index == 3
  - id: rest
    size: 1
types:
  item:
    seq:
      - id: last
        type: u1
      - id: value
        type: u1
";
    let item = |at: usize| {
        let (start, end) = (2 * at, 2 * at + 2);
        format!(
            "t/items {start}..{end}, t::item/last {start}..{}, t::item/value {}..{end}",
            start + 1,
            start + 1
        )
    };
    let expected = format!(
        "7: t/items 0..6, {}, {}, {}, t/rest 6..7",
        item(0),
        item(1),
        item(2)
    );
    assert_eq!(reads(source, b"\x00a\x02b\x01c\x00"), expected);
    let expected = format!(
        "9: t/items 0..8, {}, {}, {}, {}, t/rest 8..9",
        item(0),
        item(1),
        item(2),
        item(3)
    );
    assert_eq!(reads(source, b"\x00a\x00b\x00c\x00d\x00"), expected);
    assert_eq!(reads(source, b"\x00a\x00b\x00"), "no match");

    // A structure that holds one of its own type: each is given its own.
    let source = "
meta:
  id: t
seq:
  - id: top
    type: node
types:
  node:
    seq:
      - id: n
        type: u1
      - id: child
        type: node
        if: n != 0
      - id: pad
        size: child.n + child.n
        if: n != 0
";
    let expected = "5: t/top 0..5, t::node/n 0..1, t::node/child 1..3, t::node/n 1..2, \
        t::node/child 2..3, t::node/n 2..3, t::node/pad 3..3, t::node/pad 3..5";
    assert_eq!(reads(source, b"\x02\x01\x00ab"), expected);

    // Under a byte order that a value chooses, a field is written once for
    // each order: what it gives goes to one slot.
    let source = "
meta:
  id: t
seq:
  - id: mark
    type: u1
  - id: rest
    type: rest
types:
  rest:
    meta:
      endian:
        switch-on: _root.mark
        cases:
          1: le
          2: be
    seq:
      - id: head
        type: head
      - id: body
        size: head.len
    types:
      head:
        seq:
          - id: len
            type: u2
";
    let Lowered { plan, .. } = lowered(source);
    let rest = plan.rules.iter().find(|rule| rule.name == "t::rest");
    // The mark it is given, and what the head gives back.
    assert_eq!(rest.map(|rule| (rule.params, rule.slots)), Some((1, 2)));
    let expected = |end: usize| {
        format!(
            "{end}: t/mark 0..1, t/rest 1..{end}, t::rest/head 1..3, t::rest::head/len 1..3, \
             t::rest/body 3..{end}"
        )
    };
    assert_eq!(read(&plan, b"\x01\x02\x00ab"), expected(5));
    assert_eq!(read(&plan, b"\x02\x00\x03abc"), expected(6));
    assert_eq!(read(&plan, b"\x02\x03\x00abc"), "no match");
}

#[test]
fn the_lowering_says_what_each_field_of_the_plan_is() {
    let source = "
meta:
  id: t
  endian: le
  encoding: UTF-8
seq:
  - id: magic
    contents: AB
  - id: kind
    type: u1
    enum: kinds
  - id: flag
    type: b1
  - id: mode
    type: b3
    enum: sub::modes
  - id: low
    type: b4
  - id: name
    type: str
    size: 4
    pad-right: 0x20
    terminator: 0x2e
  - id: label
    type: strz
    encoding: ASCII
  - id: fixed
    type: strz
    size: 3
  - id: raw
    size: 2
  - id: ended
    terminator: 0xff
    include: true
  - id: items
    type: sub
    repeat: expr
    repeat-expr: 2
  - id: either
    type:
      switch-on: kind
      cases:
        1: u2
        2: sub
        3: u2be
        4: u2
    enum: kinds
  - id: real
    type: f4
  - size: 1
  - id: again
    type: u1
    enum: kinds
  - id: codes
    type: u1
    enum: kinds
    repeat: expr
    repeat-expr: 2
types:
  sub:
    seq:
      - id: n
        type: s2
      - id: text
        type: str
        size: 1
    enums:
      modes:
        5: five
enums:
  kinds:
    1: one
    2: two
    0x1_0000_0000_0000_0000: too_wide
";
    let Lowered {
        plan,
        fields,
        enums,
        ..
    } = lowered(source);
    let whole = Cut::default();
    let utf8 = || Some("UTF-8".to_string());
    let text = |cut| Reading::Text {
        encoding: utf8(),
        cut,
    };
    let bits = |taken, width| Reading::Bits {
        taken,
        width,
        order: Order::Big,
    };
    let expected = [
        ("t/magic", Reading::Bytes(whole), None),
        ("t/kind", Reading::Number(Prim::U8), Some(0)),
        ("t/flag", bits(0, 1), None),
        ("t/mode", bits(1, 3), Some(1)),
        ("t/low", bits(4, 4), None),
        // The terminator is looked for first, then the padding.
        (
            "t/name",
            text(Cut {
                pad: Some(0x20),
                terminator: Some(Ender {
                    byte: 0x2e,
                    width: 1,
                    included: false,
                }),
            }),
            None,
        ),
        // A string that ends at a zero stops where its value does.
        (
            "t/label",
            Reading::Text {
                encoding: Some("ASCII".into()),
                cut: whole,
            },
            None,
        ),
        // In a fixed size, the zero is looked for in the value.
        (
            "t/fixed",
            text(Cut {
                pad: None,
                terminator: Some(Ender {
                    byte: 0,
                    width: 1,
                    included: false,
                }),
            }),
            None,
        ),
        ("t/raw", Reading::Bytes(whole), None),
        ("t/ended", Reading::Bytes(whole), None),
        // An array, then what each element is.
        ("t/items", Reading::Array, None),
        ("t/items", Reading::Structure, None),
        // One field of the plan for each way the field is read.
        // Integers have names. A structure has none, nor an array: its
        // elements do.
        ("t/either", Reading::Number(Prim::U16Le), Some(0)),
        ("t/either", Reading::Structure, None),
        ("t/either", Reading::Number(Prim::U16Be), Some(0)),
        ("t/real", Reading::Number(Prim::F32Le), None),
        ("t/_unnamed13", Reading::Bytes(whole), None),
        ("t/again", Reading::Number(Prim::U8), Some(0)),
        ("t/codes", Reading::Array, None),
        ("t/codes", Reading::Number(Prim::U8), Some(0)),
        ("t::sub/n", Reading::Number(Prim::S16Le), None),
        ("t::sub/text", text(whole), None),
    ];
    let found: Vec<(&str, Reading, Option<usize>)> = plan
        .fields
        .iter()
        .zip(&fields)
        .map(|(at, field)| (at.as_str(), field.reading.clone(), field.names))
        .collect();
    assert_eq!(found, expected);
    assert_eq!(plan.fields.len(), fields.len());
    // The name of a field is the one it has in its structure.
    let names: Vec<&str> = fields.iter().map(|field| field.name.as_str()).collect();
    assert_eq!(names[..3], ["magic", "kind", "flag"]);
    assert_eq!(names[10..12], ["items", "items"]);
    let last = ["_unnamed13", "again", "codes", "codes", "n", "text"];
    assert_eq!(names[16..], last);
    // Each enum once, in the order it is first used, without the values a
    // plan cannot hold.
    let kinds = vec![(1, "one".to_string()), (2, "two".to_string())];
    assert_eq!(enums, [kinds, vec![(5, "five".to_string())]]);

    // Under a byte order that a value chooses, a number is two fields.
    let source = "
meta:
  id: t
seq:
  - id: mark
    type: u1
  - id: rest
    type: rest
types:
  rest:
    meta:
      encoding: ASCII
      endian:
        switch-on: _root.mark
        cases:
          1: le
          2: be
    seq:
      - id: len
        type: u2
      - id: inner
        type: inner
    types:
      inner:
        seq:
          - id: text
            type: str
            size: 1
          - id: bare
            type: str
            size: 1
            encoding: UTF-16LE
  bare:
    seq:
      - id: text
        type: str
        size: 1
";
    let Lowered { plan, fields, .. } = lowered(&source.replace(
        "type: inner",
        "type: inner\n      - id: b\n        type: bare",
    ));
    let found: Vec<(&str, &Reading)> = plan
        .fields
        .iter()
        .zip(&fields)
        .map(|(at, field)| (at.as_str(), &field.reading))
        .collect();
    let ascii = Reading::Text {
        encoding: Some("ASCII".into()),
        cut: whole,
    };
    let utf16 = Reading::Text {
        encoding: Some("UTF-16LE".into()),
        cut: whole,
    };
    // No encoding is given to the last type, here or around it.
    let none = Reading::Text {
        encoding: None,
        cut: whole,
    };
    let expected = [
        ("t/mark", &Reading::Number(Prim::U8)),
        ("t/rest", &Reading::Structure),
        ("t::rest/len", &Reading::Number(Prim::U16Le)),
        ("t::rest/inner", &Reading::Structure),
        ("t::rest/b", &Reading::Structure),
        ("t::rest/len", &Reading::Number(Prim::U16Be)),
        ("t::rest::inner/text", &ascii),
        ("t::rest::inner/bare", &utf16),
        ("t::bare/text", &none),
    ];
    assert_eq!(found, expected);
    let field = |name: &str| Field {
        name: name.into(),
        reading: Reading::Structure,
        names: None,
        instance: None,
    };
    assert_eq!(fields[1], field("rest"));
}

#[test]
fn a_size_is_known_before_anything_is_read() {
    // Each field is as long as the size it asks for.
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: a
    size: head._sizeof - 20
  - id: b
    size: head.len._sizeof
  - id: c
    size: head.pairs._sizeof
  - id: d
    size: head.inner.p._sizeof
  - id: e
    size: sizeof<pair> + sizeof<s4> + sizeof<u1> + sizeof<f8be>
  - id: f
    size: bitsizeof<b3> + bitsizeof<b12le> + bitsizeof<pair> - 38
  - id: g
    size: bitsizeof<bits> - 10 + bitsizeof<mixed> - 25
  - id: h
    size: sizeof<t::head::far> + later._sizeof
  - id: head
    type: head
  - id: deep
    type: deep
  - id: own
    type: own
  - id: later
    size: 4
types:
  pair:
    seq:
      - id: p
        type: u1
      - id: q
        type: s2
  bits:
    seq:
      - id: a
        type: b3
      - id: b
        type: b5
      - id: c
        type: b4
  mixed:
    seq:
      - id: a
        type: b3
      - id: b
        type: u1
      - id: c
        type: b9
  head:
    seq:
      - id: tag
        type: u1
      - id: len
        type: u2
      - id: magic
        contents: AB
      - id: pairs
        type: pair
        repeat: expr
        repeat-expr: 2
      - id: flags
        type: b3
      - id: rest
        type: b5
      - id: more
        type: b12
      - id: raw
        size: 2
      - id: text
        type: str
        size: 3
        encoding: ASCII
      - id: inner
        type: pair
        size: 4
    types:
      far:
        seq:
          - id: x
            type: u2
  deep:
    seq:
      - id: x
        size: _root.head._sizeof - 20
  own:
    seq:
      - id: a
        type: u2
      - id: b
        type: u1
        valid:
          expr: _ == _sizeof
";
    // `head` is 1 + 2 + 2 + 6 + 1 + 2 + 2 + 3 + 4 = 23 bytes.
    let mut input = vec![0; 3 + 2 + 6 + 1 + 16 + 1 + 2 + 6];
    input.extend(b"\x01\x02\x00AB");
    input.extend([0; 6 + 1 + 2 + 2]);
    input.extend(b"abc");
    input.extend([0; 4]);
    input.extend([0; 3]);
    input.extend([0, 0, 3]);
    input.extend([0; 4]);
    let found = reads(source, &input);
    let start = "70: t/a 0..3, t/b 3..5, t/c 5..11, t/d 11..12, t/e 12..28, t/f 28..29, \
t/g 29..31, t/h 31..37, t/head 37..60, ";
    assert!(found.starts_with(start), "{found}");
    assert!(
        found.contains(", t/deep 60..63, t::deep/x 60..63, t/own 63..66, "),
        "{found}"
    );
    assert!(found.ends_with(", t/later 66..70"), "{found}");
    // The size of `own` is 3, and its last byte must say so.
    input[65] = 4;
    assert_eq!(reads(source, &input), "no match");

    // A size takes the fields that are always there and always as long.
    let sized = |field: &str| {
        let source = format!(
            "
meta:
  id: t
seq:
  - id: a
    size: sizeof<s>
types:
  s:
    seq:
      - id: n
        type: u1
      - id: x
{field}
  pair:
    seq:
      - id: p
        type: u1
      - id: q
        type: u1
  half:
    seq:
      - id: h
        type: b4
"
        );
        match refused(&source).as_slice() {
            [one] if one == "lowered" => "a size",
            [one] if one == "t/a: expr/sizeof of what has no fixed size" => "none",
            other => panic!("{field}: {other:?}"),
        }
    };
    for (field, expected) in [
        ("        type: u4le", "a size"),
        ("        size: 3", "a size"),
        ("        size: 3\n        type: pair", "a size"),
        ("        type: pair", "a size"),
        ("        contents: [1, 2]", "a size"),
        (
            "        type: u1\n        repeat: expr\n        repeat-expr: 3",
            "a size",
        ),
        (
            "        type: u1\n        repeat: expr\n        repeat-expr: 0",
            "a size",
        ),
        ("        type: u1\n        if: n == 1", "none"),
        ("        type: u1\n        repeat: eos", "none"),
        (
            "        type: u1\n        repeat: until\n        repeat-until: _ == 0",
            "none",
        ),
        (
            "        type: u1\n        repeat: expr\n        repeat-expr: n",
            "none",
        ),
        (
            "        type: u1\n        repeat: expr\n        repeat-expr: -1",
            "none",
        ),
        ("        size: n", "none"),
        ("        size: -1", "none"),
        ("        size-eos: true", "none"),
        ("        terminator: 0", "none"),
        ("        type: strz\n        encoding: ASCII", "none"),
        ("        type: nope", "none"),
        ("        type: s", "none"),
        // A structure that ends inside a byte has no size in bytes.
        ("        type: half", "none"),
        (
            "        type:\n          switch-on: n\n          cases:\n            1: u1\n            2: u1",
            "none",
        ),
    ] {
        assert_eq!(sized(field), expected, "{field}");
    }

    // Through 64 types inside one another, and no further.
    let chain = |types: usize| {
        let mut source =
            "meta:\n  id: t\nseq:\n  - id: a\n    size: sizeof<c0>\ntypes:\n".to_string();
        for index in 0..types {
            let inner = match index + 1 == types {
                true => "u1".to_string(),
                false => format!("c{}", index + 1),
            };
            source += &format!("  c{index}:\n    seq:\n      - id: x\n        type: {inner}\n");
        }
        refused(&source)
    };
    assert_eq!(chain(64), ["lowered"]);
    assert_eq!(chain(65), ["t/a: expr/sizeof of what has no fixed size"]);
    assert_eq!(chain(300), ["t/a: expr/sizeof of what has no fixed size"]);
}

#[test]
fn a_type_knows_where_it_is_in_its_stream() {
    let source = "
meta:
  id: t
seq:
  - id: head
    size: 2
  - id: box
    type: inner
    size: 6
  - id: rest
    size: _io.size - _io.pos - 1
  - id: last
    size: 1
    if: not _io.eof
  - id: more
    size: 1
    if: not _io.eof
types:
  inner:
    seq:
      - id: at
        size: 1 + _io.pos
      - id: half
        size: _io.size / 2
      - id: whole
        size: _root._io.size - 10
      - id: plain
        type: plain
    types:
      plain:
        seq:
          - id: p
            size: _io.pos - 6
          - id: q
            size: _io.size - _io.pos
          - id: e
            size: 1
            if: not _io.eof
";
    let Lowered { plan, .. } = lowered(source);
    // The box is a stream of its own, six bytes long, that starts at 2. A
    // type with no bytes of its own is in the stream of the one above.
    let expected = "12: t/head 0..2, t/box 2..8, t::inner/at 2..3, t::inner/half 3..6, \
        t::inner/whole 6..8, t::inner/plain 8..8, t::inner::plain/p 8..8, t::inner::plain/q 8..8, \
        t/rest 8..11, t/last 11..12";
    assert_eq!(read(&plan, b"0123456789ab"), expected);
    // One byte more in the file: `whole` is longer, and nothing else fits.
    let expected = "13: t/head 0..2, t/box 2..8, t::inner/at 2..3, t::inner/half 3..6, \
        t::inner/whole 6..9, t::inner/plain 9..9, t::inner::plain/p 9..9";
    assert!(read(&plan, b"0123456789abc") != expected);
    assert_eq!(read(&plan, b"0123456789abc"), "no match");

    // The root is told where its stream starts by a rule before it.
    let names: Vec<(&str, usize)> = plan
        .rules
        .iter()
        .map(|rule| (rule.name.as_str(), rule.params))
        .collect();
    assert_eq!(
        names,
        [("t", 0), ("t", 1), ("t::inner", 2), ("t::inner::plain", 1)]
    );
    assert_eq!(plan.rules[0].body, call(1, [Num::Pos]));
}

#[test]
fn a_computed_instance_is_written_out_where_it_is_used() {
    let source = "
meta:
  id: t
seq:
  - id: a
    type: u1
  - id: b
    type: s1
  - id: x
    size: total
  - id: y
    size: 'a > 2 ? 2 : 1'
  - id: z
    size: '(a * 3 - b) % 4 + (a << 1 >> 2) + (a & 3 | 2 ^ 3) + (not flag ? 0 : 1) + ~a + 1 + a + -b.to_i'
instances:
  total:
    value: twice + 1
  twice:
    value: a * 2
  flag:
    value: a == 3 and b != 0 or a > 0
    if: a > 100
  far:
    pos: 0
    type: u1
  here:
    type: u1
";
    let Lowered { plan, unread, .. } = lowered(source);
    assert_eq!(unread, ["t/here"]);
    // a = 3, b = -1: x is 7 long, y is 2, z is 2 + 1 + 3 + 1 + 0 + 1.
    assert_eq!(
        read(&plan, b"\x03\xffxxxxxxxyyzzzzzzzz"),
        "19: t/a 0..1, t/b 1..2, t/x 2..9, t/y 9..11, t/z 11..19, t/far 0..1"
    );
    assert_eq!(read(&plan, b"\x03\xffxxxxxxxyyzzzzzzz"), "no match");
    // a = 1, b = 1: x is 3 long, y is 1, z is 2 + 0 + 1 + 1 + 0 - 1.
    assert_eq!(
        read(&plan, b"\x01\x01xxxyzzz"),
        "9: t/a 0..1, t/b 1..2, t/x 2..5, t/y 5..6, t/z 6..9, t/far 0..1"
    );

    // A division rounds down and a remainder is never negative, as in the
    // expression language.
    let rounded = "
meta:
  id: t
seq:
  - id: b
    type: s1
  - id: q
    size: b / 4 + 3
  - id: r
    size: b % 4
  - id: m
    size: (b >= -5).to_i + (b <= -5).to_i + (b < -5).to_i + (b > -5).to_i + (b == -5).to_i + (b != -5).to_i
";
    // b = -5: -5 / 4 is -2, -5 % 4 is 3; three of the six comparisons hold.
    assert_eq!(
        reads(rounded, b"\xfbqrrrmmm"),
        "8: t/b 0..1, t/q 1..2, t/r 2..5, t/m 5..8"
    );
    // b = 6: 1 and 2.
    assert_eq!(
        reads(rounded, b"\x06qqqqrrmmm"),
        "10: t/b 0..1, t/q 1..5, t/r 5..7, t/m 7..10"
    );
}

#[test]
fn any_division_and_remainder_are_read_as_kaitai_works_them_out() {
    let source = "
meta:
  id: t
seq:
  - id: a
    type: s1
  - id: b
    type: s1
  - id: q
    size: a / b + 10
  - id: r
    size: a % b + 10
  - id: many
    type: u1
    repeat: expr
    repeat-expr: a % 3
";
    // a = -7, b = 2: the quotient is -4, the remainder 1, and -7 % 3 is 2.
    assert_eq!(
        reads(source, b"\xf9\x02qqqqqqrrrrrrrrrrrmm"),
        "21: t/a 0..1, t/b 1..2, t/q 2..8, t/r 8..19, t/many 19..21, t/many 19..20, t/many 20..21"
    );
    // a = 7, b = -2: -4 and -1.
    assert_eq!(
        reads(source, b"\x07\xfeqqqqqqrrrrrrrrrm"),
        "18: t/a 0..1, t/b 1..2, t/q 2..8, t/r 8..17, t/many 17..18, t/many 17..18"
    );
    // By zero, though the quotient would be a size that is there.
    assert_eq!(reads(source, b"\x07\x00qqqqqqqqqqrrrrrrrrrrm"), "no match");

    // Each of the two alone stops the reading.
    for size in ["7 / n", "7 % n"] {
        let source = format!(
            "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: x
    size: '({size}) * 0 + 1'
"
        );
        assert_eq!(reads(&source, b"\x02x"), "2: t/n 0..1, t/x 1..2", "{size}");
        assert_eq!(reads(&source, b"\x00x"), "no match", "{size}");
    }
}

#[test]
fn a_division_kaitai_does_not_work_out_stops_nothing() {
    // `x` is `size` bytes long, read after `d` and `e`.
    let with = |size: &str| {
        format!(
            "
meta:
  id: t
seq:
  - id: d
    type: u1
  - id: e
    type: u1
  - id: x
    size: '{size}'
"
        )
    };
    // What each reads of `x` when `d` and then `e` are zero or not.
    let cases: &[(&str, [Option<usize>; 4])] = &[
        ("d != 0 ? 4 / d : 1", [Some(1), Some(1), Some(2), Some(2)]),
        (
            "d == 0 ? 1 : 4 % d + 3",
            [Some(1), Some(1), Some(3), Some(3)],
        ),
        ("d == 0 ? 4 / d : 1", [None, None, Some(1), Some(1)]),
        ("d != 0 ? 1 : 4 / d", [None, None, Some(1), Some(1)]),
        (
            "(d != 0 and 4 / d > 1).to_i + 1",
            [Some(1), Some(1), Some(2), Some(2)],
        ),
        (
            "(d == 0 and 4 / d > 1).to_i + 1",
            [None, None, Some(1), Some(1)],
        ),
        (
            "(d == 0 or 4 / d > 1).to_i + 1",
            [Some(2), Some(2), Some(2), Some(2)],
        ),
        (
            "(d != 0 or 4 / d > 1).to_i + 1",
            [None, None, Some(2), Some(2)],
        ),
        // One side inside another: the divisor is that of both.
        (
            "d != 0 ? (e != 0 ? 4 / d + 4 / e : 1) : 2",
            [Some(2), Some(2), Some(1), Some(4)],
        ),
        // A divisor that is itself divided.
        (
            "d != 0 ? 4 / (4 / d) : 1",
            [Some(1), Some(1), Some(2), Some(2)],
        ),
        // A condition that divides, where it is worked out at all.
        (
            "d != 0 ? (4 / d > 1 ? 2 : 3) : 1",
            [Some(1), Some(1), Some(2), Some(2)],
        ),
    ];
    for (size, wanted) in cases {
        let plan = lowered(&with(size)).plan;
        for (input, wanted) in [(0, 0), (0, 2), (2, 0), (2, 2)].into_iter().zip(wanted) {
            let bytes = [input.0, input.1, b'x', b'x', b'x', b'x'];
            let expected = match wanted {
                Some(len) => format!("{}: t/d 0..1, t/e 1..2, t/x 2..{}", 2 + len, 2 + len),
                None => "no match".into(),
            };
            assert_eq!(read(&plan, &bytes), expected, "{size} with {input:?}");
        }
    }
}

#[test]
fn a_division_is_guarded_wherever_a_number_is_used() {
    // Each use of `8 / d` or `8 % d`, and the bytes after `d` that match it
    // when `d` is 4.
    let cases: &[(&str, &[u8])] = &[
        ("    size: 8 / d", b"xx"),
        ("    type: u1\n    if: 8 / d > 0", b"x"),
        (
            "    type: u1\n    repeat: expr\n    repeat-expr: 8 / d",
            b"xx",
        ),
        (
            "    type: u1\n    repeat: until\n    repeat-until: _ == 8 / d",
            b"\x02",
        ),
        ("    type: u1\n    valid: 8 / d", b"\x02"),
        (
            "    type:\n      switch-on: 8 / d\n      cases:\n        2: u1",
            b"x",
        ),
        ("    type: sized(8 / d)", b"xx"),
        (
            "    type:\n      switch-on: d * 0\n      cases:\n        0: sized(8 / d)",
            b"xx",
        ),
        (
            "    type:\n      switch-on: d * 0\n      cases:\n        1: u1\n        _: sized(8 / d)",
            b"xx",
        ),
        // By zero the quotient would end the repetition at once.
        (
            "    type: u1\n    repeat: until\n    repeat-until: _ >= 8 / d",
            b"\x02",
        ),
        ("    size: 2\n    type: sized(8 / d)", b"xx"),
        ("    type: held\n    size: 8 / d", b"xx"),
        ("    type: chosen\n    size: 2", b"xx"),
    ];
    for (lines, rest) in cases {
        let source = format!(
            "
meta:
  id: t
seq:
  - id: d
    type: u1
  - id: x
{lines}
types:
  sized:
    params:
      - id: n
        type: u1
    seq:
      - id: p
        size: n
  held:
    seq:
      - id: p
        size-eos: true
  chosen:
    meta:
      endian:
        switch-on: 8 / _root.d
        cases:
          2: le
    seq:
      - id: p
        type: u2
"
        );
        let plan = lowered(&source).plan;
        let input = |d| [&[d], *rest].concat();
        assert_ne!(read(&plan, &input(4)), "no match", "{lines}");
        assert_eq!(read(&plan, &input(0)), "no match", "{lines}");
    }
    // Not where the field is not read: under its condition, or in a
    // repetition of no rounds.
    for lines in [
        "    size: 8 / d\n    if: d != 0",
        "    size: 8 / d\n    repeat: expr\n    repeat-expr: d",
    ] {
        let source = format!("meta:\n  id: t\nseq:\n  - id: d\n    type: u1\n  - id: x\n{lines}\n");
        assert_eq!(
            reads(&source, b"\x00"),
            match lines.contains("repeat") {
                true => "1: t/d 0..1, t/x 1..1",
                false => "1: t/d 0..1",
            }
        );
    }
}

#[test]
fn what_is_only_worked_out_for_one_that_matches_divides_nothing() {
    let source = "
meta:
  id: t
seq:
  - id: d
    type: u1
  - id: x
    type: u1
    valid:
      any-of: [1, 8 / d]
  - id: y
    size: 'd != 0 ? per : 1'
  - id: z
    size: '(shared == 0).to_i + 1'
instances:
  per:
    value: 8 / d
  shared:
    value: 8 / d
    if: d != 0
";
    let plan = lowered(source).plan;
    // With d = 0, `x` is 1, so Kaitai never comes to the second of
    // `any-of`; `shared` is not there, so it does not divide for it.
    assert_eq!(
        read(&plan, b"\x00\x01yz"),
        "4: t/d 0..1, t/x 1..2, t/y 2..3, t/z 3..4"
    );
    assert_eq!(read(&plan, b"\x00\x02yz"), "no match");
    assert_eq!(
        read(&plan, b"\x04\x02yyz"),
        "5: t/d 0..1, t/x 1..2, t/y 2..4, t/z 4..5"
    );
    // An instance with no `if` divides wherever it is used.
    let used = "
meta:
  id: t
seq:
  - id: d
    type: u1
  - id: x
    size: '(per == 0).to_i + 1'
instances:
  per:
    value: 8 / d
    if: d == 0 or d != 0
";
    assert_eq!(reads(used, b"\x00xx"), "no match");
}

#[test]
fn a_division_handed_to_another_structure_is_refused() {
    let source = |lines: &str| {
        format!(
            "
meta:
  id: t
seq:
  - id: d
    type: u1
  - id: part
    type: part
  - id: x
    size: {lines}
instances:
  per:
    value: 8 / d
types:
  part:
    seq:
      - id: n
        type: u1
    instances:
      share:
        value: 8 / n
      half:
        value: n / 2
      third:
        value: n / 3
        if: false
      power:
        value: 64 / (1 << n)
      doubled:
        value: 64 / (2 << n)
"
        )
    };
    let handed = "expr/division handed to another structure";
    // Given back to the structure above.
    assert_eq!(
        refused(&source("part.share")),
        [format!("t::part: {handed}")]
    );
    // By a power of two or a constant there is nothing to fail.
    assert_eq!(refused(&source("part.half")), ["lowered"]);
    // 1 shifted left is never zero; another number may be shifted out.
    assert_eq!(refused(&source("part.power")), ["lowered"]);
    assert_eq!(
        refused(&source("part.doubled")),
        [format!("t::part: {handed}")]
    );
    // Handed down.
    let down = source("1").replace(
        "      - id: n\n        type: u1\n",
        "      - id: n\n        size: _parent.per\n",
    );
    assert_eq!(refused(&down), [format!("t/part: {handed}")]);
}

#[test]
fn a_division_by_a_constant_that_is_not_zero_has_no_check() {
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: x
    size: n / 3
";
    let plan = lowered(source).plan;
    assert!(!format!("{plan:?}").contains("Check"), "{plan:?}");
    assert_eq!(read(&plan, b"\x07xx"), "3: t/n 0..1, t/x 1..3");
    // Two divisions by one number are one check.
    let twice = lowered(&source.replace("n / 3", "7 / n + 6 / n")).plan;
    assert_eq!(
        format!("{twice:?}").matches("Check").count(),
        1,
        "{twice:?}"
    );
    // By the constant zero, never.
    assert_eq!(
        reads(&source.replace("n / 3", "n % 0"), b"\x07xx"),
        "no match"
    );
}

#[test]
fn a_number_is_checked_against_what_it_must_be() {
    let source = "
meta:
  id: t
  endian: le
seq:
  - id: a
    type: u1
    valid: 7
  - id: b
    type: u1
    valid:
      min: 2
      max: 4
  - id: c
    type: u1
    valid:
      any-of: [1, 5, 9, 5]
  - id: d
    type: u1
    valid:
      expr: _ % 2 == 1
  - id: e
    type: u1
    enum: kinds
    valid:
      in-enum: true
  - id: f
    type: u2
    repeat: expr
    repeat-expr: 2
    valid:
      max: a
  - id: g
    type: u1
    valid: 'b == 3 ? 5 : g'
enums:
  kinds:
    3: three
    0x10: sixteen
";
    let plan = lowered(source).plan;
    let good = b"\x07\x03\x05\x0b\x10\x07\0\x01\0\x05";
    let expected = "10: t/a 0..1, t/b 1..2, t/c 2..3, t/d 3..4, t/e 4..5, \
        t/f 5..9, t/f 5..7, t/f 7..9, t/g 9..10";
    assert_eq!(read(&plan, good), expected);
    let with = |at: usize, byte: u8| {
        let mut input = good.to_vec();
        input[at] = byte;
        read(&plan, &input)
    };
    for (at, byte) in [
        (1, 2),
        (1, 4),
        (2, 1),
        (2, 9),
        (3, 1),
        (4, 3),
        (5, 0),
        (7, 7),
    ] {
        assert_eq!(with(at, byte), expected, "{at}: {byte}");
    }
    let wrong = [
        (0, 6),
        (0, 8),
        (1, 1),
        (1, 5),
        (2, 2),
        (2, 0),
        (3, 4),
        (4, 4),
        (4, 0),
    ];
    for (at, byte) in wrong.into_iter().chain([(5, 8), (7, 8), (8, 1), (9, 6)]) {
        assert_eq!(with(at, byte), "no match", "{at}: {byte}");
    }
    // A check may name the field it is on: here it holds whatever the
    // field is when `b` is not 3.
    let free = b"\x07\x04\x05\x0b\x10\x07\0\x01\0\x06";
    assert_eq!(read(&plan, free), expected);
}

#[test]
fn a_byte_order_that_is_computed_goes_down_to_the_types_called() {
    let source = "
meta:
  id: t
seq:
  - id: order
    type: u1
  - id: body
    type: body
types:
  body:
    meta:
      endian:
        switch-on: _root.order
        cases:
          1: le
          true: le
          _: be
    seq:
      - id: n
        type: u2
        valid: 1
      - id: leaf
        type: leaf
      - id: len
        size: n
    types:
      leaf:
        seq:
          - id: m
            type: u2
            valid: 2
";
    let Lowered { plan, .. } = lowered(source);
    let expected = "6: t/order 0..1, t/body 1..6, t::body/n 1..3, t::body/leaf 3..5, \
        t::body::leaf/m 3..5, t::body/len 5..6";
    assert_eq!(read(&plan, b"\x01\x01\0\x02\0x"), expected);
    assert_eq!(read(&plan, b"\0\0\x01\0\x02x"), expected);
    assert_eq!(read(&plan, b"\x07\0\x01\0\x02x"), expected);
    assert_eq!(read(&plan, b"\x01\0\x01\0\x02x"), "no match");
    assert_eq!(read(&plan, b"\x01\x01\0\0\x02x"), "no match");
    assert_eq!(read(&plan, b"\0\0\x01\x02\0x"), "no match");
    let names: Vec<&str> = plan.rules.iter().map(|rule| rule.name.as_str()).collect();
    assert_eq!(
        names,
        ["t", "t::body", "t::body::leaf@le", "t::body::leaf@be"]
    );

    // A type that computes its order does not take the one of its caller.
    let under = source.replace("  id: t\n", "  id: t\n  endian: le\n");
    let plan = lowered(&under).plan;
    let names: Vec<&str> = plan.rules.iter().map(|rule| rule.name.as_str()).collect();
    assert_eq!(
        names,
        ["t", "t::body", "t::body::leaf@le", "t::body::leaf@be"]
    );
    assert_eq!(read(&plan, b"\0\0\x01\0\x02x"), expected);

    // No case for the number and no default: the order is not known.
    let strict = source.replace("          _: be\n", "          2: be\n");
    assert_eq!(reads(&strict, b"\x02\0\x01\0\x02x"), expected);
    assert_eq!(reads(&strict, b"\x03\0\x01\0\x02x"), "no match");
}

#[test]
fn names_are_looked_up_outwards_and_then_among_the_imports() {
    let main = "
meta:
  id: main
  endian: le
  imports:
    - other
seq:
  - id: a
    type: other
  - id: b
    type: other::part
  - id: c
    size: other::colors::red.to_i
  - id: d
    type: inner
  - id: e
    type: main
    if: not _io.eof
types:
  part:
    seq:
      - id: never
        size: 100
  inner:
    seq:
      - id: f
        type: part
      - id: g
        size: shades::dark.to_i + colors::red.to_i
    types:
      part:
        seq:
          - id: mine
            type: u2
            valid: 3
    enums:
      shades:
        1: dark
enums:
  colors:
    1: red
";
    let other = "
meta:
  id: other
  endian: be
seq:
  - id: n
    type: u2
    valid: 1
types:
  part:
    seq:
      - id: m
        type: u2
        valid: 2
enums:
  colors:
    3: red
";
    let both = library(&[main, other], &[&[1], &[]]);
    let plan = lower(&both).unwrap().plan;
    let once = "main/a 0..2, other/n 0..2, main/b 2..4, other::part/m 2..4, main/c 4..7, \
        main/d 7..11, main::inner/f 7..9, main::inner::part/mine 7..9, main::inner/g 9..11";
    assert_eq!(
        read(&plan, b"\0\x01\0\x02ccc\x03\0gg"),
        format!("11: {once}")
    );
    // A root is known inside itself by its own name.
    let again = once.replace("0..2", "11..13").replace("2..4", "13..15");
    let again = again.replace("4..7", "15..18").replace("7..11", "18..22");
    let again = again.replace("7..9", "18..20").replace("9..11", "20..22");
    let twice = format!("22: {once}, main/e 11..22, {again}");
    assert_eq!(
        read(&plan, b"\0\x01\0\x02ccc\x03\0gg\0\x01\0\x02ccc\x03\0gg"),
        twice
    );

    // What a description does not import is not found, and neither is what
    // only its imports import.
    let alone = lower(&library(&[main], &[&[]])).unwrap_err();
    let named = |at: &str, construct: &str| Unsupported {
        at: at.into(),
        construct: construct.into(),
    };
    let expected = [
        named("main/a", "type/not found"),
        named("main/b", "type/not found"),
        named("main/c", "enum/value not found"),
    ];
    assert_eq!(alone, expected);
    let user = "meta:\n  id: user\n  imports:\n    - main\nseq:\n  - id: x\n    type: other\n  - id: y\n    type: main\n";
    let chain = lower(&library(&[user, main, other], &[&[1], &[2], &[]])).unwrap_err();
    assert_eq!(chain, [named("user/x", "type/not found")]);
    // A library that says less than it holds finds less, and does not fail.
    let short = lower(&library(&[main, other], &[])).unwrap_err();
    assert_eq!(short, expected);
    let wrong = lower(&library(&[main, other], &[&[7], &[]])).unwrap_err();
    assert_eq!(wrong, expected);
}

/// What stands in the way of the plan of a description, as `at: construct`.
#[test]
fn a_bit_field_is_the_bytes_that_hold_it_and_may_share_one() {
    let source = "
meta:
  id: t
seq:
  - id: version
    type: b4
  - id: words
    type: b4
  - id: flags
    type: b3
  - id: offset
    type: b13
  - id: body
    size: words
  - id: tail
    size: offset
";
    let Lowered { plan, .. } = lowered(source);
    // A field that ends inside a byte is read again by the next one. A
    // number is kept when something names it, worked out from the bytes
    // ahead: the first byte is the highest, and bits are taken from the top.
    let expected = Op::Seq(vec![
        also(field(0, skip(1))),
        set(0, peek(0) & 15),
        field(1, skip(1)),
        also(field(2, skip(1))),
        set(1, ((peek(0) << 8) | peek(1)) & 0x1fff),
        field(3, skip(2)),
        field(4, skip(slot(0))),
        field(5, skip(slot(1))),
    ]);
    assert_eq!(plan.rules[0].body, expected);
    assert_eq!(plan.rules[0].slots, 2);
    assert_eq!(
        read(&plan, b"\x45\x40\x02bodyXtt"),
        "10: t/version 0..1, t/words 0..1, t/flags 1..2, t/offset 1..3, t/body 3..8, t/tail 8..10"
    );
    assert_eq!(read(&plan, b"\x45\x40\x02bodyXt"), "no match");
    assert_eq!(read(&plan, b"\x45\x40"), "no match");

    // From the lowest bit up, the first byte is the lowest. A field that
    // passes whole bytes and ends inside another leaves that one to the next.
    let source = "
meta:
  id: t
  bit-endian: le
seq:
  - id: low
    type: b12
  - id: high
    type: b4
  - id: body
    size: low + high
";
    let plan = lowered(source).plan;
    let expected = Op::Seq(vec![
        set(0, (peek(0) | (peek(1) << 8)) & 0xfff),
        also(field(0, skip(2))),
        skip(1),
        set(1, (peek(0) >> 4) & 15),
        field(1, skip(1)),
        field(2, skip(slot(0) + slot(1))),
    ]);
    assert_eq!(plan.rules[0].body, expected);
    // low is 0x003, high is 0x2.
    assert_eq!(
        read(&plan, b"\x03\x20bytes"),
        "7: t/low 0..2, t/high 1..2, t/body 2..7"
    );
}

/// One field of a sequence written for the tests: bits, in the order its
/// type says when it says one, or a whole byte.
#[derive(Clone, Copy)]
enum Item {
    Bits(usize, Option<bool>),
    Byte,
}

/// What Kaitai reads, bit by bit: the value of each field and the bytes
/// that hold it. Bits are taken from the highest of each byte down, or from
/// the lowest up, and the first taken is the highest of the value, or the
/// lowest. A byte starts at the next whole byte.
fn bit_by_bit(items: &[Item], lowest_first: bool, input: &[u8]) -> Vec<(u64, usize, usize)> {
    let mut at = 0usize;
    let mut found = Vec::new();
    for item in items {
        match *item {
            Item::Byte => {
                at = at.div_ceil(8) * 8;
                found.push((u64::from(input[at / 8]), at / 8, at / 8 + 1));
                at += 8;
            }
            Item::Bits(width, order) => {
                let mut value = 0;
                for index in 0..width {
                    let (byte, bit) = (input[(at + index) / 8], (at + index) % 8);
                    if order.unwrap_or(lowest_first) {
                        value |= u64::from(byte >> bit & 1) << index;
                    } else {
                        value = value << 1 | u64::from(byte >> (7 - bit) & 1);
                    }
                }
                found.push((value, at / 8, (at + width).div_ceil(8)));
                at += width;
            }
        }
    }
    found
}

/// The description of these fields, each with the value it must have.
fn described(items: &[Item], lowest_first: bool, values: &[u64]) -> String {
    let order = |lowest_first: bool| ["be", "le"][usize::from(lowest_first)];
    let mut source = format!(
        "meta:\n  id: t\n  bit-endian: {}\nseq:\n",
        order(lowest_first)
    );
    for (index, (item, value)) in items.iter().zip(values).enumerate() {
        let ty = match *item {
            Item::Byte => "u1".to_string(),
            Item::Bits(width, None) => format!("b{width}"),
            Item::Bits(width, Some(said)) => format!("b{width}{}", order(said)),
        };
        // A value of 64 bits is compared as the signed number it is in a slot.
        let value = *value as i64;
        source += &format!("  - id: f{index}\n    type: {ty}\n    valid: {value}\n");
    }
    source
}

#[test]
fn bit_fields_have_the_values_kaitai_reads_bit_by_bit() {
    use Item::{Bits, Byte};
    let plain = |widths: &[usize]| -> Vec<Item> {
        let items = widths.iter().map(|&width| match width {
            0 => Byte,
            width => Bits(width, None),
        });
        items.collect()
    };
    let mut layouts: Vec<Vec<Item>> = [
        &[1, 1, 1, 1, 1, 1, 1, 1][..],
        &[4, 4],
        &[3, 13],
        &[12, 4],
        &[7, 9, 16],
        &[5, 59],
        &[64],
        &[1, 63, 8],
        &[2, 3, 4, 5, 6, 7, 5],
        &[24, 40],
        &[3, 40, 5],
        &[9, 23, 17, 15],
        &[33, 31],
        &[10, 54],
        // Bits that end inside a byte, then a byte: it starts at the next one.
        &[3, 0, 4, 0, 13, 0],
        &[4, 4, 0, 1],
        &[17],
    ]
    .iter()
    .map(|widths| plain(widths))
    .collect();
    // The order changes where a byte ends, or after a byte.
    layouts.push(vec![
        Bits(8, Some(true)),
        Bits(4, Some(false)),
        Bits(4, Some(false)),
    ]);
    layouts.push(vec![
        Bits(3, Some(false)),
        Byte,
        Bits(11, Some(true)),
        Bits(5, Some(true)),
    ]);
    layouts.push(vec![
        Bits(16, Some(false)),
        Bits(16, Some(true)),
        Bits(7, None),
    ]);

    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut drawn = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as u8
    };
    let mut inputs = vec![vec![0x00; 24], vec![0xff; 24]];
    inputs.push((0..24).map(|index| 1 << (index % 8)).collect());
    inputs.extend((0..5).map(|_| (0..24).map(|_| drawn()).collect::<Vec<u8>>()));

    for items in &layouts {
        for lowest_first in [false, true] {
            for input in &inputs {
                let found = bit_by_bit(items, lowest_first, input);
                let values: Vec<u64> = found.iter().map(|found| found.0).collect();
                let spans = found.iter().enumerate();
                let spans =
                    spans.map(|(index, (_, start, end))| format!("t/f{index} {start}..{end}"));
                let end = found.last().unwrap().2;
                let expected = format!("{end}: {}", spans.collect::<Vec<_>>().join(", "));
                let source = described(items, lowest_first, &values);
                assert_eq!(reads(&source, input), expected, "{source}{input:02x?}");
                // It does not read past the last byte it needs.
                assert_eq!(reads(&source, &input[..end]), expected, "{source}");
                assert_eq!(reads(&source, &input[..end - 1]), "no match", "{source}");
                // Each value is the one checked: any other is refused.
                for index in 0..items.len() {
                    let mut other = values.clone();
                    other[index] ^= 1;
                    let source = described(items, lowest_first, &other);
                    assert_eq!(reads(&source, input), "no match", "{source}{input:02x?}");
                }
            }
        }
    }
}

/// The user guide of Kaitai Struct (0.11, section 4.15) gives bit fields as
/// masks over a number of two bytes: read highest byte first when bits are
/// taken from the top, lowest byte first when they are taken from the
/// bottom.
#[test]
fn bit_fields_are_the_masks_the_guide_of_kaitai_gives() {
    use Item::Bits;
    for packed in [
        0x0000u16, 0xffff, 0xf800, 0x07fc, 0x0003, 0xa5c3, 0x1234, 0x8001,
    ] {
        let (a, b, c) = (packed >> 11, (packed & 0x07fc) >> 2, packed & 3);
        let top = [Bits(5, None), Bits(9, None), Bits(2, None)];
        let values = [a, b, c].map(u64::from);
        let expected = "2: t/f0 0..1, t/f1 0..2, t/f2 1..2";
        let source = described(&top, false, &values);
        assert_eq!(
            reads(&source, &packed.to_be_bytes()),
            expected,
            "{packed:#x}"
        );
        let bottom = [Bits(2, None), Bits(9, None), Bits(5, None)];
        let values = [c, b, a].map(u64::from);
        let source = described(&bottom, true, &values);
        assert_eq!(
            reads(&source, &packed.to_le_bytes()),
            expected,
            "{packed:#x}"
        );
    }
    // A byte after six bits starts at the next byte: two bits are not read.
    let source = "meta:\n  id: t\nseq:\n  - id: foo\n    type: b6\n    valid: 0x2a\n  - id: bar\n    type: u1\n";
    assert_eq!(reads(source, b"\xabZ"), "2: t/foo 0..1, t/bar 1..2");
    assert_eq!(reads(source, b"\xa7Z"), "no match");
}

#[test]
fn bit_fields_are_numbers_like_any_other() {
    // The order of bits comes from the type, or from the nearest type
    // around it. A bit is a condition, a bit field chooses a type, counts,
    // is one of an enum, and is given to the type that needs it.
    let source = "
meta:
  id: t
  bit-endian: le
seq:
  - id: one
    type: b1be
  - id: rest
    type: b7be
    enum: kinds
    valid:
      in-enum: true
  - id: head
    type: head
  - id: body
    type: body(rest)
types:
  head:
    seq:
      - id: present
        type: b1
      - id: kind
        type: b3
      - id: count
        type: b4
      - id: extra
        type: u1
        if: present
      - id: what
        type:
          switch-on: kind
          cases:
            1: u1
            2: u2be
      - id: items
        type: u1
        repeat: expr
        repeat-expr: count
        valid:
          max: _parent.one.to_i + 1
  body:
    params:
      - id: n
        type: b7
    seq:
      - id: all
        size: n
enums:
  kinds:
    3: three
    5: five
";
    let plan = lowered(source).plan;
    // one is 1 and rest is 3. head is 0x25: present, kind 2, count 2.
    assert_eq!(
        read(&plan, b"\x83\x25EWW\x01\x02abc"),
        "10: t/one 0..1, t/rest 0..1, t/head 1..7, t::head/present 1..2, t::head/kind 1..2, \
         t::head/count 1..2, t::head/extra 2..3, t::head/what 3..5, t::head/items 5..7, \
         t::head/items 5..6, t::head/items 6..7, t/body 7..10, t::body/all 7..10"
    );
    // rest is 5. head is 0x12: not present, kind 1, count 1.
    assert_eq!(
        read(&plan, b"\x85\x12W\x02abcde"),
        "9: t/one 0..1, t/rest 0..1, t/head 1..4, t::head/present 1..2, t::head/kind 1..2, \
         t::head/count 1..2, t::head/what 2..3, t::head/items 3..4, t::head/items 3..4, \
         t/body 4..9, t::body/all 4..9"
    );
    // An item above what the first bit allows, with the bit up and down,
    // and a value outside the enum.
    assert_eq!(read(&plan, b"\x85\x12W\x03abcde"), "no match");
    assert_eq!(read(&plan, b"\x05\x12W\x02abcde"), "no match");
    assert!(read(&plan, b"\x05\x12W\x01abcde").starts_with("9: "));
    assert_eq!(read(&plan, b"\x84\x12W\x02abcd"), "no match");
    // The same head read from the top: not present, kind 2, count 5.
    let other = source.replace("  bit-endian: le\n", "");
    let found = reads(&other, b"\x83\x25WW\x01\x02\x01\x02\x01abc");
    assert!(
        found.starts_with("12: t/one 0..1, t/rest 0..1, t/head 1..9, "),
        "{found}"
    );
}

#[test]
fn bit_fields_a_plan_cannot_say_are_refused_by_name() {
    let of = |seq: &str| format!("meta:\n  id: t\nseq:\n{seq}");
    let bits = |types: &[&str]| {
        let fields = types.iter().enumerate();
        let fields = fields.map(|(index, ty)| format!("  - id: f{index}\n    type: {ty}\n"));
        of(&fields.collect::<String>())
    };
    // Two orders in one byte: what Kaitai reads then is not defined.
    assert_eq!(
        refused(&bits(&["b4", "b4le"])),
        ["t/f1: bits/two orders in one byte"]
    );
    assert_eq!(
        refused(&bits(&["b3le", "b5be", "u1"])),
        ["t/f1: bits/two orders in one byte"]
    );
    assert_eq!(refused(&bits(&["b8", "b4le", "b4le"])), ["lowered"]);
    assert_eq!(refused(&bits(&["b4", "u1", "b4le"])), ["lowered"]);
    // A field reaches over eight bytes at most.
    assert_eq!(refused(&bits(&["b4", "b60"])), ["lowered"]);
    assert_eq!(
        refused(&bits(&["b4", "b61"])),
        ["t/f1: bits/over more than eight bytes"]
    );
    assert_eq!(
        refused(&bits(&["b1", "b64"])),
        ["t/f1: bits/over more than eight bytes"]
    );
    assert_eq!(
        refused(&bits(&["b7", "b64", "b1"])),
        ["t/f1: bits/over more than eight bytes"]
    );

    // A type that ends inside a byte has its stream to itself, or whoever
    // reads next would start from the middle of that byte.
    let inside = |field: &str, half: &str| {
        let seq =
            format!("  - id: a\n{field}  - id: b\n    type: b4\ntypes:\n  half:\n    seq:\n{half}");
        of(&seq)
    };
    let (nibble, twelve) = (
        "      - id: h\n        type: b4\n",
        "      - id: h\n        type: b12\n",
    );
    let whole = "      - id: h\n        type: b4\n      - id: l\n        type: b4\n";
    let then_byte = "      - id: h\n        type: b4\n      - id: l\n        type: u1\n";
    let shared = ["t/a: bits/that end inside a byte of a shared stream"];
    assert_eq!(refused(&inside("    type: half\n", nibble)), shared);
    assert_eq!(refused(&inside("    type: half\n", twelve)), shared);
    assert_eq!(refused(&inside("    type: half\n", whole)), ["lowered"]);
    assert_eq!(refused(&inside("    type: half\n", then_byte)), ["lowered"]);
    assert_eq!(
        refused(&inside("    type: half\n    size: 1\n", nibble)),
        ["lowered"]
    );
    let chosen = "    type:\n      switch-on: 1\n      cases:\n        1: half\n";
    assert_eq!(refused(&inside(chosen, nibble)), shared);
    // A size on a bit field: no description says it, but a model can.
    let mut sized = library(&[&bits(&["b4", "u1"])], &[&[]]);
    sized.roots[0].seq[0].extent = Some(Extent::Sized {
        size: Size::ToEnd,
        terminator: None,
        pad_right: None,
    });
    let refused: Vec<String> = lower(&sized)
        .unwrap_err()
        .iter()
        .map(Unsupported::to_string)
        .collect();
    assert_eq!(refused, ["t/f0: bits/with a size"]);
    // The description itself may end inside a byte: nothing reads next.
    assert_eq!(
        reads(&bits(&["b4", "b3"]), b"\xff"),
        "1: t/f0 0..1, t/f1 0..1"
    );
    assert_eq!(
        reads(&bits(&["u1", "b9"]), b"abc"),
        "3: t/f0 0..1, t/f1 1..3"
    );
}

fn refused(source: &str) -> Vec<String> {
    match lower(&library(&[source], &[&[]])) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

const SIZE: &str = "expr/_sizeof of what has no fixed size";

const NO_CONSTANT: &str = "expr/a string compared with no constant";

/// A description that has one of each thing an expression may name, and a
/// field `x` written from these lines.
fn with_field(lines: &str) -> String {
    format!(
        "
meta:
  id: t
  endian: le
seq:
  - id: n
    type: u1
  - id: raw
    size: 1
  - id: text
    type: str
    size: 1
    encoding: ASCII
  - id: real
    type: f4
  - id: many
    type: u1
    repeat: expr
    repeat-expr: 1
  - id: pair
    type: pair
  - id: either
    type:
      switch-on: n
      cases:
        1: pair
        2: pair
  - id: pairs
    type: pair
    repeat: expr
    repeat-expr: 1
  - id: x
{lines}
  - id: later
    type: u1
  - id: after
    type: pair
  - id: end
    type: str
    size: 1
    encoding: ASCII
instances:
  far:
    pos: 0
    type: u1
  loop_a:
    value: loop_b + 1
  loop_b:
    value: loop_a + 1
  alias:
    value: n
  same:
    value: pair
  loop_c:
    value: loop_c
  raw:
    value: pair
types:
  pair:
    seq:
      - id: p
        type: u1
      - id: name
        type: str
        size: 1
        encoding: ASCII
enums:
  kinds:
    1: one
"
    )
}

#[test]
fn a_chunk_is_of_the_type_its_four_characters_choose() {
    let source = r#"
meta:
  id: riff
  endian: le
seq:
  - id: magic
    contents: RIFF
  - id: chunks
    type: chunk
    repeat: eos
types:
  chunk:
    seq:
      - id: id
        type: str
        size: 4
        encoding: ASCII
      - id: size
        type: u4
      - id: data
        size: size
        type:
          switch-on: id
          cases:
            '"fmt "': format
            '"LIST"': list
            '"LISP"': format
            '"LIST"': format
            _: other
  format:
    seq:
      - id: tag
        type: u2
  list:
    seq:
      - id: kind
        size: 4
  other:
    seq:
      - id: all
        size-eos: true
"#;
    // A mapping has each key once: the case written twice is taken out.
    let source = source.replacen("            '\"LIST\"': format\n", "", 1);
    let plan = lowered(&source).plan;
    let chunk = |id: &str, field: &str, len: usize| {
        let input = [&b"RIFF"[..], id.as_bytes(), &[4, 0, 0, 0], b"abcd"].concat();
        let expected = format!(
            "16: riff/magic 0..4, riff/chunks 4..16, riff/chunks 4..16, riff::chunk/id 4..8, \
             riff::chunk/size 8..12, riff::chunk/data 12..16, riff::{field} 12..{}",
            12 + len
        );
        assert_eq!(read(&plan, &input), expected, "{id}");
    };
    chunk("fmt ", "format/tag", 2);
    chunk("LIST", "list/kind", 4);
    chunk("LISP", "format/tag", 2);
    for other in ["list", "fmt\0", "    ", "xmt ", "LISt"] {
        chunk(other, "other/all", 4);
    }
    // One number is kept for the string, whatever the number of cases.
    let chunk = plan.rules.iter().find(|rule| rule.name == "riff::chunk");
    assert_eq!(chunk.unwrap().slots, 2);

    // With no default, bytes that have a size stay bytes.
    let plain = lowered(&source.replace("            _: other\n", "")).plan;
    let input = b"RIFFjunk\x01\0\0\0x";
    assert!(read(&plain, input).ends_with("riff::chunk/data 12..13"));
    // Four characters that are cut short are no string at all.
    assert_eq!(read(&plan, b"RIFFfmt"), "no match");
}

/// The value of bytes as Kaitai takes it: what follows their terminator is
/// taken off, or their padding when no terminator is found.
fn value_of(bytes: &[u8], pad: Option<u8>, ender: Option<(u8, bool)>) -> Vec<u8> {
    let mut value = bytes.to_vec();
    if let Some((ender, included)) = ender
        && let Some(at) = value.iter().position(|byte| *byte == ender)
    {
        value.truncate(at + usize::from(included));
        return value;
    }
    while pad.is_some() && value.last().copied() == pad {
        value.pop();
    }
    value
}

/// Every word over these letters, up to a length, the short ones first.
fn words(letters: &[u8], longest: usize) -> Vec<Vec<u8>> {
    let mut all = vec![Vec::new()];
    let mut from = 0;
    for _ in 0..longest {
        let until = all.len();
        for at in from..until {
            for letter in letters {
                all.push([&all[at][..], &[*letter]].concat());
            }
        }
        from = until;
    }
    all
}

#[test]
fn a_constant_is_compared_with_the_value_up_to_a_terminator_or_without_padding() {
    let letters = [b'a', 0, b' '];
    // Whatever comes first of a constant and of one it starts with.
    let shortest_first = words(&letters, 3)[1..].to_vec();
    let longest_first: Vec<_> = shortest_first.iter().rev().cloned().collect();
    let inputs = words(&letters, 4);
    for constants in [shortest_first, longest_first] {
        assert_eq!((constants.len(), inputs.len()), (39, 121));
        compared_with_each(&constants, &inputs);
    }
}

/// Compares bytes of every kind of padding and terminator with these
/// constants, all at once.
fn compared_with_each(constants: &[Vec<u8>], inputs: &[Vec<u8>]) {
    for pad in [None, Some(0), Some(b' ')] {
        for ender in [None, Some((0, false)), Some((0, true)), Some((b' ', true))] {
            let mut source = String::from(
                "meta:\n  id: t\nseq:\n  - id: len\n    type: u1\n  - id: raw\n    size: len\n",
            );
            if let Some(pad) = pad {
                source.push_str(&format!("    pad-right: {pad}\n"));
            }
            if let Some((ender, include)) = ender {
                source.push_str(&format!(
                    "    terminator: {ender}\n    include: {include}\n"
                ));
            }
            source.push_str("  - id: out\n    type:\n      switch-on: raw\n      cases:\n");
            for (at, constant) in constants.iter().enumerate() {
                source.push_str(&format!("        '{constant:?}': c{at}\n"));
            }
            source.push_str("types:\n");
            for at in 0..constants.len() {
                source.push_str(&format!(
                    "  c{at}:\n    seq:\n      - id: z\n        size: 0\n"
                ));
            }
            let plan = lowered(&source).plan;
            for input in inputs {
                let value = value_of(input, pad, ender);
                let is = constants.iter().position(|constant| *constant == value);
                let bytes = [&[input.len() as u8], &input[..], b"rest"].concat();
                let end = input.len() + 1;
                let mut expected = format!("{end}: t/len 0..1, t/raw 1..{end}");
                if let Some(at) = is {
                    expected.push_str(&format!(", t/out {end}..{end}, t::c{at}/z {end}..{end}"));
                }
                let found = read(&plan, &bytes);
                assert_eq!(found, expected, "{input:?} {pad:?} {ender:?}");
            }
        }
    }
}

/// Descriptions that read `x` from these lines, then nothing more if this
/// holds and one byte `no` if not.
fn holds(lines: &str, condition: &str) -> Plan {
    let source = format!(
        "
meta:
  id: t
  encoding: UTF-8
seq:
  - id: x
{lines}
  - id: no
    size: 1
    if: not ({condition})
"
    );
    lowered(&source).plan
}

/// Whether the byte `no` of [`holds`] is not read.
fn held(plan: &Plan, input: &[u8]) -> bool {
    let input = [input, b"!!!!"].concat();
    let found = read(plan, &input);
    assert_ne!(found, "no match", "{input:?}");
    !found.contains("t/no")
}

#[test]
fn bytes_and_strings_are_compared_with_constants() {
    // Padded, ended by a terminator, by its zero or by the end.
    let padded = "    type: str\n    size: 4\n    pad-right: 0x20";
    let is = holds(padded, "x == \"ab\"");
    let is_not = holds(padded, "\"ab\" != x");
    for (input, same) in [
        (b"ab  ", true),
        (b"abc ", false),
        (b" ab ", false),
        (b"ab\0 ", false),
        (b"a   ", false),
    ] {
        assert_eq!(held(&is, input), same, "{input:?}");
        assert_eq!(held(&is_not, input), !same, "{input:?}");
    }
    // The padding is not part of the value: no value ends with it.
    assert!(!held(&holds(padded, "x == \"ab \""), b"ab  "));
    assert!(held(&holds(padded, "x == \"\""), b"    "));

    let zero = holds("    type: strz", "x == \"ab\"");
    assert!(held(&zero, b"ab\0"));
    assert!(!held(&zero, b"abc\0"));
    assert!(!held(&zero, b"a\0b\0"));
    let zero = holds("    type: strz\n    size: 4", "x == \"ab\"");
    assert!(held(&zero, b"ab\0x"));
    assert!(!held(&zero, b"abx\0"));
    let line = "    type: str\n    terminator: 0x0a\n    eos-error: false";
    let line = holds(line, "x == \"ab\"");
    assert!(held(&line, b"ab\n"));
    assert_eq!(read(&line, b"ab"), "2: t/x 0..2");
    assert_eq!(read(&line, b"b"), "no match");
    let kept = "    type: str\n    terminator: 0x0a\n    include: true";
    assert!(held(&holds(kept, "x == \"ab\\n\""), b"ab\n"));
    assert!(!held(&holds(kept, "x == \"ab\""), b"ab\n"));

    // Up to the end, and bytes that a description fixes.
    let end = holds("    type: str\n    size-eos: true", "x == \"ab\"");
    assert_eq!(read(&end, b"ab"), "2: t/x 0..2");
    assert_eq!(read(&end, b"abc"), "no match");
    assert!(held(&holds("    contents: ab", "x == [97, 98]"), b"ab"));
    assert!(!held(&holds("    contents: ab", "x == [97]"), b"ab"));
    // A list of numbers that are bytes is bytes up to 255.
    assert!(held(&holds("    size: 2", "x == [0, 0xff]"), b"\0\xff"));

    // The same field in several comparisons keeps one number.
    let several = holds(
        "    size: 1",
        "x == [1] or x == [2] or (x != [3] and x != [4] and x != [1])",
    );
    let held: Vec<bool> = (1..6).map(|byte| held(&several, &[byte])).collect();
    assert_eq!(held, [true, true, false, false, true]);
    assert_eq!(several.rules[0].slots, 1);
}

#[test]
fn a_constant_string_is_compared_in_the_encoding_of_the_field() {
    let of = |encoding: &str, size: usize, constant: &str| {
        let lines = format!("    type: str\n    size: {size}\n    encoding: {encoding}");
        holds(&lines, &format!("x == \"{constant}\""))
    };
    for name in ["ASCII", "us-ascii"] {
        assert!(held(&of(name, 2, "ab"), b"ab"), "{name}");
    }
    for name in ["UTF-8", "utf8"] {
        assert!(held(&of(name, 3, "\u{e9}a"), b"\xc3\xa9a"), "{name}");
    }
    let wide = "a\u{1f600}";
    let (big, little) = (b"\0a\xd8\x3d\xde\x00", b"a\0\x3d\xd8\x00\xde");
    assert!(held(&of("UTF-16BE", 6, wide), big));
    assert!(!held(&of("UTF-16BE", 6, wide), little));
    assert!(held(&of("UTF-16LE", 6, wide), little));
    assert!(!held(&of("UTF-16LE", 6, wide), big));

    // What is not known to be the same comparison is refused, where the
    // string is read.
    let refused_for = |field: &str, constant: &str| {
        refused(&format!(
            "
meta:
  id: t
seq:
  - id: x
    type: {field}
  - id: y
    size: 'x == \"{constant}\" ? 1 : 2'
"
        ))
    };
    let cases = [
        (
            "str\n    size: 1",
            "a",
            "none for a string that is compared",
        ),
        (
            "str\n    size: 1\n    encoding: Shift_JIS",
            "a",
            "Shift_JIS",
        ),
        (
            "str\n    size: 1\n    encoding: ASCII",
            "\u{e9}",
            "cannot write a constant",
        ),
        (
            "str\n    size: 3\n    encoding: UTF-8",
            "\u{fffd}",
            "cannot write a constant",
        ),
        // UTF-16 is compared whatever ends the string: UTF-32 is not
        // written yet.
        ("strz\n    encoding: UTF-32LE", "a", "UTF-32LE"),
        (
            "str\n    size: 4\n    terminator: 0\n    encoding: utf-32be",
            "a",
            "utf-32be",
        ),
    ];
    for (field, constant, expected) in cases {
        let expected = format!("t/x: encoding/{expected}");
        assert_eq!(refused_for(field, constant), [expected], "{field}");
    }
}

#[test]
fn bytes_and_strings_are_checked_where_they_are_read() {
    let of = |lines: &str| {
        let source = format!("meta:\n  id: t\n  encoding: ASCII\nseq:\n  - id: x\n{lines}\n");
        lowered(&source).plan
    };
    let yes = |plan: &Plan, inputs: &[&[u8]]| {
        for input in inputs {
            let found = read(plan, input);
            assert!(found.contains(": t/x 0.."), "{input:?}: {found}");
        }
    };
    let no = |plan: &Plan, inputs: &[&[u8]]| {
        for input in inputs {
            assert_eq!(read(plan, input), "no match", "{input:?}");
        }
    };
    let eq = of("    size: 2\n    valid: '[1, 2]'");
    yes(&eq, &[b"\x01\x02", b"\x01\x02\x03"]);
    no(&eq, &[b"\x01\x03", b"\x02\x02", b"\x01", b""]);
    // Nothing is kept for it.
    assert_eq!(eq.rules[0].slots, 0);
    let any = of("    size: 2\n    valid:\n      any-of:\n        - '[1, 2]'\n        - '[2, 1]'");
    yes(&any, &[b"\x01\x02", b"\x02\x01"]);
    no(&any, &[b"\x01\x01", b"\x02\x02"]);
    let eq = of("    type: str\n    size: 2\n    valid:\n      eq: '\"MZ\"'");
    yes(&eq, &[b"MZ"]);
    no(&eq, &[b"ZM"]);
    let any = of("    type: strz\n    valid:\n      any-of: ['\"MZ\"', '\"ZM\"']");
    yes(&any, &[b"MZ\0", b"ZM\0"]);
    no(&any, &[b"MZ", b"MM\0", b"MZM\0", b"M\0"]);
    // Both, when both are written.
    let both = of("    size: 1\n    valid:\n      eq: '[1]'\n      any-of: ['[1]', '[2]']");
    yes(&both, &[b"\x01"]);
    no(&both, &[b"\x02"]);
    let neither = of("    size: 1\n    valid:\n      eq: '[1]'\n      any-of: ['[2]']");
    no(&neither, &[b"\x01", b"\x02"]);
    // The value is checked, not the bytes it stands in.
    let padded = of("    type: str\n    size: 3\n    pad-right: 0\n    valid: '\"a\"'");
    yes(&padded, &[b"a\0\0"]);
    no(&padded, &[b"a\0a", b"ab\0"]);
    // A value that padding never leaves is never read.
    let never = of("    size: 1\n    pad-right: 0\n    valid: '[0]'");
    no(&never, &[b"\0", b"a"]);

    // An expression over the value, and over the field by its name.
    let expr = of("    type: strz\n    valid:\n      expr: _ != \"\" and x != \"none\"");
    yes(&expr, &[b"sha1\0", b"non\0"]);
    no(&expr, &[b"\0", b"none\0"]);
    // Each element of a repeated field is checked.
    let each = of("    size: 1\n    valid: '[1]'\n    repeat: expr\n    repeat-expr: 2");
    yes(&each, &[b"\x01\x01"]);
    no(&each, &[b"\x01\x02", b"\x02\x01"]);
    // What the element before was is not remembered.
    let each =
        of("    size: 1\n    valid:\n      expr: _ == [1]\n    repeat: expr\n    repeat-expr: 2");
    yes(&each, &[b"\x01\x01"]);
    no(&each, &[b"\x01\x02", b"\x02\x01"]);
    // A field with no name is checked too.
    let unnamed = "meta:\n  id: t\nseq:\n  - size: 1\n    valid:\n      expr: _ == [1]\n";
    assert_eq!(reads(unnamed, b"\x01"), "1: t/_unnamed0 0..1");
    assert_eq!(reads(unnamed, b"\x02"), "no match");
}

#[test]
fn a_string_is_compared_from_where_it_is_not_read() {
    let source = r#"
meta:
  id: t
  encoding: ASCII
seq:
  - id: header
    type: header
  - id: wide
    size: 1
    if: header.magic == "AB" and not is_other
  - id: body
    type: body
  - id: last
    size: 1
    if: header.magic != "CD"
instances:
  name:
    value: header.magic
  alias:
    value: name
  is_other:
    value: alias == "EF"
types:
  header:
    seq:
      - id: magic
        type: str
        size: 2
      - id: own
        size: 1
        if: magic == "CD" or is_ef
    instances:
      is_ef:
        value: magic == "EF"
  body:
    seq:
      - id: inner
        type: inner
      - id: b
        size: 1
        if: _root.alias == "EF"
    types:
      inner:
        seq:
          - id: a
            type:
              switch-on: _parent._parent.header.magic
              cases:
                '"AB"': one
                '"GH"': two
      one:
        seq:
          - id: o
            size: 1
      two:
        seq:
          - id: o
            size: 2
"#;
    let plan = lowered(source).plan;
    let after = |magic: &str| {
        let found = read(&plan, format!("{magic}0123456789").as_bytes());
        let head = "t/header 0..";
        assert!(found.contains(head), "{found}");
        let names = [
            "t::header/own",
            "t/wide",
            "t::body::one/o",
            "t::body::two/o",
            "t::body/b",
            "t/last",
        ];
        let there = names.map(|name| found.contains(&format!("{name} ")));
        let end: usize = found.split(':').next().unwrap().parse().unwrap();
        (there, end)
    };
    let (yes, no) = (true, false);
    assert_eq!(after("AB"), ([no, yes, yes, no, no, yes], 5));
    assert_eq!(after("CD"), ([yes, no, no, no, no, no], 3));
    assert_eq!(after("EF"), ([yes, no, no, no, yes, yes], 5));
    assert_eq!(after("GH"), ([no, no, no, yes, no, yes], 5));
    assert_eq!(after("IJ"), ([no, no, no, no, no, yes], 3));

    // The last element a repetition read, and a member of it.
    let until = "
meta:
  id: t
  encoding: ASCII
seq:
  - id: words
    type: strz
    repeat: until
    repeat-until: _ == \"end\" or _ == \"\"
  - id: pairs
    type: pair
    repeat: until
    repeat-until: _.name != \"a\"
types:
  pair:
    seq:
      - id: name
        type: str
        size: 1
      - id: n
        type: u1
";
    let plan = lowered(until).plan;
    let ends = |input: &[u8]| {
        let found = read(&plan, input);
        found.split(':').next().unwrap().to_string()
    };
    assert_eq!(ends(b"x\0end\0a1a2b3a4"), "12");
    assert_eq!(ends(b"\0a1b2b3"), "5");
    assert_eq!(ends(b"x\0end\0a1a2"), "no match");
    assert_eq!(ends(b"x\0en\0"), "no match");

    // A string that was not read is no constant, not even the empty one.
    let absent = "
meta:
  id: t
  encoding: ASCII
seq:
  - id: n
    type: u1
  - id: s
    type: strz
    if: n == 1
  - id: empty
    size: 1
    if: s == \"\"
  - id: other
    size: 1
    if: s != \"a\"
";
    assert_eq!(
        reads(absent, b"\x01\0xy"),
        "4: t/n 0..1, t/s 1..1, t/empty 2..3, t/other 3..4"
    );
    assert_eq!(reads(absent, b"\0xy"), "2: t/n 0..1, t/other 1..2");
    // In a rule called again, what is kept is of the last string read.
    let twice = "
meta:
  id: t
  encoding: ASCII
seq:
  - id: items
    type: item
    repeat: eos
types:
  item:
    seq:
      - id: k
        type: str
        size: 1
      - id: a
        size: 1
        if: k == \"a\"
";
    assert_eq!(
        reads(twice, b"a1ba2"),
        "5: t/items 0..5, t/items 0..2, t::item/k 0..1, t::item/a 1..2, \
         t/items 2..3, t::item/k 2..3, t/items 3..5, t::item/k 3..4, t::item/a 4..5"
    );
}

#[test]
fn a_string_compared_outside_is_refused_where_it_cannot_be() {
    let source = |condition: &str| {
        format!(
            "
meta:
  id: t
  encoding: ASCII
seq:
  - id: head
    type: head
  - id: inner
    type: inner(1)
types:
  head:
    seq:
      - id: s
        type: str
        size: 1
      - id: n
        type: u1
  inner:
    params:
      - id: k
        type: str
    seq:
      - id: x
        size: 1
        if: {condition}
"
        )
    };
    for (condition, expected) in [
        ("_parent.head.s == \"a\"", "lowered"),
        (
            "_parent.head.n == \"a\"",
            "t::head: expr/a number compared with a string",
        ),
        (
            "_parent.head.s == [1]",
            "t::head: expr/a string compared with bytes",
        ),
        ("_root.head.s.to_i == 1", "t/inner: expr/string: to_i"),
        ("_parent.head.nope == \"a\"", "t::head: expr/name not found"),
        (
            "_parent == \"a\"",
            "t::inner/x: expr/a structure as a value",
        ),
        (
            "_index == \"a\"",
            "t::inner/x: expr/a number compared with a string",
        ),
        (
            "k == \"a\"",
            "t::inner/x: expr/a parameter compared with a string",
        ),
    ] {
        assert_eq!(refused(&source(condition)), [expected], "{condition}");
    }
}

#[test]
fn a_byte_order_is_chosen_by_bytes() {
    let source = "
meta:
  id: t
seq:
  - id: signature
    size: 2
  - id: body
    type: body
types:
  body:
    meta:
      endian:
        switch-on: _root.signature
        cases:
          '[0x49, 0x49]': le
          '[0x4d, 0x4d]': be
    seq:
      - id: n
        type: u2
        valid: 1
";
    let expected = "4: t/signature 0..2, t/body 2..4, t::body/n 2..4";
    assert_eq!(reads(source, b"II\x01\0"), expected);
    assert_eq!(reads(source, b"MM\0\x01"), expected);
    for input in [b"II\0\x01", b"MM\x01\0", b"MI\x01\0"] {
        assert_eq!(reads(source, input), "no match");
    }
}

#[test]
fn what_a_plan_cannot_say_yet_is_refused_by_name() {
    // The description is lowered when the field is one a plan can say.
    assert_eq!(refused(&with_field("    size: 1")), ["lowered"]);
    let cases: &[(&str, &str)] = &[
        (
            "    type: b4\n    repeat: expr\n    repeat-expr: 2",
            "bits/repeated",
        ),
        ("    type: b4\n    if: n == 1", "bits/under a condition"),
        (
            "    type:\n      switch-on: n\n      cases:\n        1: b4\n        2: u1",
            "bits/in a choice of types",
        ),
        ("    type: missing", "type/not found"),
        ("    type: pair::missing", "type/not found"),
        (
            "    type: pair(1)",
            "type/arguments that do not match its parameters",
        ),
        ("    type: pair\n    parent: _root", "attr/parent"),
        ("    size: 1\n    process: xor(1)", "process/xor"),
        ("    size: 1\n    process: rol(1)", "process/rol"),
        ("    size: 1\n    process: ror(1)", "process/ror"),
        ("    size: 1\n    process: zlib", "process/zlib"),
        ("    size: 1\n    process: my.own(1)", "process/custom"),
        ("    type: u1\n    enum: missing", "enum/not found"),
        ("    type: u1\n    enum: pair::kinds", "enum/not found"),
        ("    type: u1\n    enum: missing::kinds", "enum/not found"),
        ("    size: kinds::two", "enum/value not found"),
        ("    size: missing::one", "enum/value not found"),
        (
            "    size: 1\n    valid: 1",
            "valid/on bytes with other than a constant",
        ),
        (
            "    contents: a\n    valid: '\"a\"'",
            "valid/on bytes with other than a constant",
        ),
        (
            "    type: strz\n    encoding: ASCII\n    valid: '[97]'",
            "valid/on a string with other than a constant",
        ),
        (
            "    type: strz\n    encoding: ASCII\n    valid:\n      any-of: ['\"a\"', text]",
            "valid/on a string with other than a constant",
        ),
        (
            "    size: 1\n    valid:\n      min: '[1]'",
            "valid/min or max on bytes",
        ),
        (
            "    size: 1\n    valid:\n      max: '[1]'",
            "valid/min or max on bytes",
        ),
        (
            "    size: 1\n    valid:\n      in-enum: true",
            "valid/in-enum on bytes",
        ),
        (
            "    size: 1\n    valid:\n      expr: _.length == 1",
            "expr/bytes: length",
        ),
        ("    type: f4\n    valid: 1", "valid/on a float"),
        ("    type: f4be\n    valid: 1", "valid/on a float"),
        ("    type: pair\n    valid: 1", "valid/on a structure"),
        (
            "    type: u1\n    valid:\n      in-enum: true",
            "valid/in-enum with no enum",
        ),
        (
            "    type:\n      switch-on: n\n      cases:\n        '\"a\"': u1",
            "expr/a number compared with a string",
        ),
        (
            "    type:\n      switch-on: n\n      cases:\n        n: u1",
            "switch/case that is not a constant",
        ),
        (
            "    type:\n      switch-on: text\n      cases:\n        '\"a\"': u1\n        text: u1",
            "switch/case that is not a constant",
        ),
        (
            "    type:\n      switch-on: text\n      cases:\n        '\"a\"': u1\n        1: u1",
            "switch/case that is not a constant",
        ),
        (
            "    type:\n      switch-on: n\n      cases:\n        1: str",
            "attr/bytes with no size",
        ),
        (
            "    type: pair\n    size: 2\n    terminator: 0",
            "attr/terminator or padding around a structure",
        ),
        (
            "    type: pair\n    size: 2\n    pad-right: 0",
            "attr/terminator or padding around a structure",
        ),
        (
            "    type: pair\n    terminator: 0",
            "attr/structure up to a terminator",
        ),
        (
            "    terminator: 0\n    include: true\n    consume: false",
            "attr/terminator kept and not consumed",
        ),
        ("    size: 1.5", "expr/float"),
        ("    size: '\"a\"'", "expr/string"),
        ("    size: '[1, 2]'", "expr/array"),
        // Bytes and strings are compared with constants of their own sort,
        // and that is all that is done with them.
        ("    size: 'text == text ? 1 : 2'", NO_CONSTANT),
        ("    size: 'text != pair.name ? 1 : 2'", NO_CONSTANT),
        ("    size: 'pair.name == pair.name ? 1 : 2'", NO_CONSTANT),
        (
            "    size: 'raw == raw ? 1 : 2'",
            "expr/bytes compared with no constant",
        ),
        ("    size: 'text == 1 ? 1 : 2'", NO_CONSTANT),
        ("    size: '\"a\" == \"a\" ? 1 : 2'", "expr/string"),
        ("    size: 'text < \"a\" ? 1 : 2'", "expr/order of a string"),
        (
            "    size: 'text <= \"a\" ? 1 : 2'",
            "expr/order of a string",
        ),
        ("    size: '\"a\" > text ? 1 : 2'", "expr/order of a string"),
        ("    size: 'raw >= raw ? 1 : 2'", "expr/order of bytes"),
        ("    size: text + text", "expr/a string joined to another"),
        ("    size: n + '\"a\"'", "expr/a string joined to another"),
        ("    size: '\"a\" * 2'", "expr/string"),
        (
            "    size: 'text + \"a\" == \"ab\" ? 1 : 2'",
            "expr/a computed value compared with a string",
        ),
        ("    size: text.to_i", "expr/string: to_i"),
        ("    size: raw.to_i", "expr/bytes: to_i"),
        ("    size: text.to_i(16)", "expr/method: to_i"),
        ("    size: text.reverse", "expr/string: reverse"),
        ("    size: text.substring(0, 1)", "expr/method: substring"),
        (
            "    size: 'text.substring(0, 1) == \"a\" ? 1 : 2'",
            "expr/method: substring",
        ),
        (
            "    size: 'text.reverse == \"a\" ? 1 : 2'",
            "expr/string: reverse",
        ),
        (
            "    size: 'text == [97] ? 1 : 2'",
            "expr/a string compared with bytes",
        ),
        (
            "    size: 'raw == \"a\" ? 1 : 2'",
            "expr/bytes compared with a string",
        ),
        (
            "    size: 'n == \"a\" ? 1 : 2'",
            "expr/a number compared with a string",
        ),
        (
            "    size: '_sizeof == \"a\" ? 1 : 2'",
            "expr/a number compared with a string",
        ),
        (
            "    size: 'real == \"a\" ? 1 : 2'",
            "expr/a float compared with a string",
        ),
        (
            "    size: 'many == [1] ? 1 : 2'",
            "expr/an array compared with bytes",
        ),
        (
            "    size: 'pair == [1] ? 1 : 2'",
            "expr/a structure compared with bytes",
        ),
        (
            "    type: strz\n    encoding: ASCII\n    repeat: expr\n    repeat-expr: 'x == x ? 1 : 2'",
            "expr/an array as a value",
        ),
        // Neither is a list of bytes.
        ("    size: 'n == [256] ? 1 : 2'", "expr/array"),
        ("    size: 'n == [] ? 1 : 2'", "expr/array"),
        (
            "    size: '_ == \"a\" ? 1 : 2'",
            "expr/_ where nothing was just read",
        ),
        (
            "    size: '_root == \"a\" ? 1 : 2'",
            "expr/a structure as a value",
        ),
        (
            "    size: '_io == \"a\" ? 1 : 2'",
            "expr/a stream as a value",
        ),
        (
            "    size: 'far == \"a\" ? 1 : 2'",
            "expr/a number compared with a string",
        ),
        ("    size: 'nope == \"a\" ? 1 : 2'", "expr/name not found"),
        (
            "    size: 'loop_c == \"a\" ? 1 : 2'",
            "instance/defined by itself",
        ),
        (
            "    size: 'many[0] == \"a\" ? 1 : 2'",
            "expr/a number compared with a string",
        ),
        (
            "    size: 'n.as<u1> == \"a\" ? 1 : 2'",
            "expr/a number compared with a string",
        ),
        (
            "    size: 'end == \"a\" ? 1 : 2'",
            "expr/field that is not read yet",
        ),
        (
            "    size: 1\n    if: x == [1]",
            "expr/field that is not read yet",
        ),
        (
            "    type: f4\n    repeat: until\n    repeat-until: _ == [1]",
            "expr/a float compared with bytes",
        ),
        (
            "    type: u1\n    repeat: until\n    repeat-until: _ == [1]",
            "expr/a number compared with bytes",
        ),
        (
            "    size: 1\n    repeat: until\n    repeat-until: _ == _",
            "expr/bytes compared with no constant",
        ),
        (
            "    size: 0x1_0000_0000_0000_0000",
            "expr/integer wider than 64 bits",
        ),
        (
            "    size: -0x8000_0000_0000_0001",
            "expr/integer wider than 64 bits",
        ),
        ("    size: raw.length.foo", "expr/bytes: length"),
        (
            "    type:\n      switch-on: n\n      cases:\n        1: u1\n        2: pair\n    valid: 1",
            "valid/on a structure",
        ),
        ("    size: n.to_s", "expr/method: to_s"),
        ("    size: (n + 1).to_s", "expr/method: to_s"),
        ("    size: n.to_s(2)", "expr/method: to_s"),
        ("    size: raw.length", "expr/bytes: length"),
        ("    size: text.length", "expr/string: length"),
        ("    size: many.min", "expr/array: min"),
        ("    size: many[0].foo", "expr/method: foo"),
        ("    size: n.as<bytes>", "expr/cast to bytes"),
        (
            "    size: sizeof<nope>",
            "expr/sizeof of what has no fixed size",
        ),
        (
            "    size: bitsizeof<t>",
            "expr/bitsizeof of what has no fixed size",
        ),
        ("    size: _", "expr/_ where nothing was just read"),
        ("    size: _index", "expr/_index outside a repetition"),
        ("    size: _io", "expr/a stream as a value"),
        ("    size: _root._io", "expr/a stream as a value"),
        ("    size: _parent", "expr/a structure as a value"),
        ("    size: _root", "expr/a structure as a value"),
        ("    size: _io.foo", "expr/stream: foo"),
        ("    size: missing", "expr/name not found"),
        ("    size: missing.foo", "expr/name not found"),
        ("    size: many", "expr/an array as a value"),
        ("    size: raw", "expr/bytes as a value"),
        ("    size: text", "expr/a string as a value"),
        ("    size: real", "expr/a float as a value"),
        ("    size: pair", "expr/a structure as a value"),
        ("    size: later", "expr/field that is not read yet"),
        (
            "    type: u1\n    if: x == 1",
            "expr/field that is not read yet",
        ),
        (
            "    type: u1\n    repeat: expr\n    repeat-expr: x",
            "expr/an array as a value",
        ),
        ("    size: far.foo", "expr/method: foo"),
        ("    size: loop_a", "instance/defined by itself"),
        ("    size: _parent.pair.p", "expr/_parent of a root"),
        ("    size: after.p", "expr/field that is not read yet"),
        (
            "    type: pair\n    if: x.p == 1",
            "expr/field that is not read yet",
        ),
        ("    size: either.p", "expr/field of a choice of types"),
        ("    size: pairs.p", "expr/array: p"),
        (
            "    size: pair.as<t>.n",
            "expr/cast to a type that is never read there",
        ),
        (
            "    size: pair._io.pos",
            "expr/stream of a structure, other than its size",
        ),
        (
            "    size: pair._io.eof.to_i",
            "expr/stream of a structure, other than its size",
        ),
        (
            "    size: pair._io.size.foo",
            "expr/stream of a structure, other than its size",
        ),
        (
            "    size: pair._io",
            "expr/stream of a structure, other than its size",
        ),
        // A size is that of what is always there and always as long.
        ("    size: either._sizeof", SIZE),
        ("    size: far._sizeof", SIZE),
        ("    size: nope._sizeof", SIZE),
        ("    size: pair.nope._sizeof", SIZE),
        ("    size: n.p._sizeof", SIZE),
        ("    size: _parent.n._sizeof", SIZE),
        ("    size: _io._sizeof", SIZE),
        ("    size: (n + 1)._sizeof", SIZE),
        ("    size: _sizeof", SIZE),
        ("    size: _root._sizeof", SIZE),
        // A computed instance is written out before its member is looked at.
        ("    size: alias.foo", "expr/method: foo"),
        (
            "    size: same.p.to_i + same._io.pos",
            "expr/stream of a structure, other than its size",
        ),
        ("    size: loop_c.p", "instance/defined by itself"),
        ("    size: n.foo", "expr/method: foo"),
        ("    size: raw.foo.bar", "expr/bytes: foo"),
        // A field is found before a computed instance of the same name.
        ("    size: raw.p", "expr/bytes: p"),
        ("    size: _parent.n", "expr/_parent of a root"),
        (
            "    type: pair\n    repeat: until\n    repeat-until: _ == 1",
            "expr/a structure as a value",
        ),
        (
            "    type:\n      switch-on: n\n      cases:\n        1: pair\n    repeat: until\n    repeat-until: _.p == 1",
            "expr/field of a choice of types",
        ),
        (
            "    size: 1\n    repeat: until\n    repeat-until: _.length == 1",
            "expr/bytes: length",
        ),
        (
            "    type: strz\n    repeat: until\n    repeat-until: _.length == 1",
            "expr/string: length",
        ),
        (
            "    type: f4\n    repeat: until\n    repeat-until: _.foo == 1",
            "expr/method: foo",
        ),
        (
            "    type: u1\n    repeat: until\n    repeat-until: _.foo == 1",
            "expr/method: foo",
        ),
    ];
    for (lines, construct) in cases {
        let found = refused(&with_field(lines));
        assert_eq!(found, [format!("t/x: {construct}")], "{lines}");
    }

    // Every construct in the way is given, sorted, each once.
    let several = with_field("    size: raw - either.p - raw\n    process: zlib");
    let expected = [
        "t/x: expr/bytes as a value",
        "t/x: expr/field of a choice of types",
        "t/x: process/zlib",
    ];
    assert_eq!(refused(&several), expected);

    // What is asked of a structure is refused where that structure is
    // written, when it cannot give it.
    for (lines, expected) in [
        ("    size: pair.p.q", "t::pair: expr/method: q"),
        ("    size: pair.missing", "t::pair: expr/name not found"),
        ("    size: same.missing", "t::pair: expr/name not found"),
    ] {
        assert_eq!(refused(&with_field(lines)), [expected], "{lines}");
    }
    // And what that structure then takes from above, at each field that
    // reads one.
    let above =
        ["after", "either", "pair", "pairs"].map(|at| format!("t/{at}: expr/bytes as a value"));
    assert_eq!(refused(&with_field("    size: pair._parent.raw")), above);
    // The first type is called by nobody.
    let alone = "meta:\n  id: t\nparams:\n  - id: n\n    type: u1\nseq:\n  - id: a\n    size: n\n";
    assert_eq!(refused(alone), ["t: type/parameters on the first type"]);
    assert_eq!(
        refused(&alone.replace("size: n", "size: missing")),
        [
            "t: type/parameters on the first type",
            "t/a: expr/name not found"
        ]
    );

    // What only a type that is not the root can say.
    let nested = |lines: &str, first: &str| {
        format!(
            "
meta:
  id: t
seq:
  - id: a
    type: {first}
  - id: z
    type: u1
types:
  inner:
    params:
      - id: s
        type: str
      - id: f
        type: f4
      - id: i
        type: u1
      - id: b
        type: bool
      - id: w
        type: b3
      - id: any
    seq:
      - id: y
{lines}
"
        )
    };
    let given = "inner(1, 1, 1, true, 1, 1)";
    assert_eq!(
        refused(&nested("        size: i + b.to_i + w + any", given)),
        ["lowered"]
    );
    let cases: &[(&str, &str, &str)] = &[
        (
            "        size: s",
            given,
            "t::inner/y: expr/parameter that is not an integer",
        ),
        (
            "        size: f",
            given,
            "t::inner/y: expr/parameter that is not an integer",
        ),
        (
            "        size: s.length",
            given,
            "t::inner/y: expr/member of a parameter",
        ),
        (
            "        size: missing.foo",
            given,
            "t::inner/y: expr/name not found",
        ),
        (
            "        type: u2",
            given,
            "t::inner/y: type/number with no byte order",
        ),
        (
            "        size: 1",
            "inner(1)",
            "t/a: type/arguments that do not match its parameters",
        ),
        // What a type asks of the one above is refused where that one is.
        (
            "        size: _parent._parent.a",
            given,
            "t/a: expr/_parent of a root",
        ),
        (
            "        size: _parent.missing",
            given,
            "t/a: expr/name not found",
        ),
        (
            "        size: _root.z",
            given,
            "t/a: expr/field that is not read yet",
        ),
        (
            "        size: _parent._parent",
            given,
            "t/a: expr/a structure as a value",
        ),
        (
            "        size: _parent._io",
            given,
            "t/a: expr/a stream as a value",
        ),
    ];
    for (lines, first, expected) in cases {
        assert_eq!(refused(&nested(lines, first)), [*expected], "{lines}");
    }

    assert_eq!(
        lower(&Library::default()).unwrap_err()[0].to_string(),
        ": library/no description"
    );
}

#[test]
fn a_value_of_another_description_is_not_taken_through_its_root() {
    let main = "
meta:
  id: main
  imports:
    - other
seq:
  - id: n
    type: u1
  - id: a
    type: other::part
";
    let other = "
meta:
  id: other
seq:
  - id: n
    type: u1
types:
  part:
    seq:
      - id: m
        size: _root.n
";
    let found = lower(&library(&[main, other], &[&[1], &[]])).unwrap_err();
    let found: Vec<String> = found.iter().map(Unsupported::to_string).collect();
    assert_eq!(found, ["main/a: expr/_root of another description"]);
    // Inside its own description the same type is given the value.
    let inside = main.replace("other::part", "other");
    let other = format!("{other}  whole:\n    seq:\n      - id: p\n        type: part\n");
    let other = other.replace(
        "  - id: n\n    type: u1\n",
        "  - id: n\n    type: u1\n  - id: w\n    type: whole\n",
    );
    let plan = lower(&library(&[&inside, &other], &[&[1], &[]]))
        .unwrap()
        .plan;
    let expected = "5: main/n 0..1, main/a 1..5, other/n 1..2, other/w 2..5, \
        other::whole/p 2..5, other::part/m 2..5";
    assert_eq!(read(&plan, b"\x09\x03abc"), expected);
}

#[test]
fn what_is_too_much_for_a_plan_is_refused_and_does_not_crash() {
    // A rule keeps sixteen numbers at most.
    let kept = |count: usize| {
        let mut source = String::from("meta:\n  id: t\nseq:\n");
        for at in 0..count {
            source.push_str(&format!("  - id: f{at}\n    type: u1\n"));
        }
        let sum: Vec<String> = (0..count).map(|at| format!("f{at}")).collect();
        // Added two by two, so that the sum itself is not deep.
        let halves = sum.chunks(2).map(|pair| format!("({})", pair.join(" + ")));
        let halves: Vec<String> = halves.collect();
        let quarters = halves
            .chunks(2)
            .map(|pair| format!("({})", pair.join(" + ")));
        let quarters: Vec<String> = quarters.collect();
        format!("{source}  - id: all\n    size: {}\n", quarters.join(" + "))
    };
    let sixteen = lowered(&kept(16)).plan;
    assert_eq!(sixteen.rules[0].slots, 16);
    let input: Vec<u8> = [1u8; 16].into_iter().chain([0; 16]).collect();
    assert!(read(&sixteen, &input).starts_with("32: "));
    assert_eq!(refused(&kept(17)), ["t: type/more than 16 values kept"]);

    // And gives sixteen back at most, to all its callers together.
    let given = |count: usize| {
        let asking = |name: &str, values: std::ops::Range<usize>| {
            let sum: Vec<String> = values.map(|at| format!("(big.i{at} & 1)")).collect();
            let halves = sum.chunks(3).map(|part| format!("({})", part.join(" + ")));
            let halves: Vec<String> = halves.collect();
            format!(
                "  {name}:\n    seq:\n      - id: big\n        type: big\n      - id: all\n        size: {}\n",
                halves.join(" + ")
            )
        };
        let mut source = String::from(
            "meta:\n  id: t\nseq:\n  - id: one\n    type: one\n  - id: two\n    type: two\ntypes:\n",
        );
        source.push_str(&asking("one", 0..9));
        source.push_str(&asking("two", 9..count));
        source.push_str("  big:\n    seq:\n      - id: n\n        type: u1\n    instances:\n");
        for at in 0..count {
            source.push_str(&format!("      i{at}:\n        value: n + {at}\n"));
        }
        source
    };
    let sixteen = lowered(&given(16)).plan;
    let gives: Vec<usize> = sixteen.rules.iter().map(|rule| rule.gives.len()).collect();
    assert_eq!(gives, [0, 0, 0, 16]);
    // 1 gives five odd numbers among nine, then three among seven.
    assert_eq!(
        read(&sixteen, b"\x0112345\x01123"),
        "10: t/one 0..6, t::one/big 0..1, t::big/n 0..1, t::one/all 1..6, \
         t/two 6..10, t::two/big 6..7, t::big/n 6..7, t::two/all 7..10"
    );
    assert_eq!(
        refused(&given(17)),
        ["t::big: type/more than 16 values given back"]
    );

    // An expression a plan cannot nest that deep.
    let deep = |depth: usize| {
        let sum = format!("n{}", " + 1".repeat(depth));
        format!("meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: x\n    size: {sum}\n")
    };
    assert_eq!(refused(&deep(20)), ["lowered"]);
    assert_eq!(refused(&deep(40)), ["t: plan/nested more than 32 deep"]);

    // Computed instances defined by one another, deeper than an
    // expression may be.
    let chain = |length: usize| {
        let mut source = deep(1).replace("n + 1", "i0");
        source.push_str("instances:\n");
        for at in 0..length {
            source.push_str(&format!("  i{at}:\n    value: i{} + 1\n", at + 1));
        }
        source + &format!("  i{length}:\n    value: n\n")
    };
    assert_eq!(refused(&chain(8)), ["lowered"]);
    assert_eq!(
        reads(&chain(8), b"\x01123456789"),
        "10: t/n 0..1, t/x 1..10"
    );
    assert_eq!(refused(&chain(40)), ["t/x: expr/nested more than 64 deep"]);
    assert_eq!(
        refused(&chain(4000)),
        ["t/x: expr/nested more than 64 deep"]
    );

    // A value taken from far above goes down one type at a time, and
    // everything is written again each time: that is bounded too.
    let nested = |depth: usize| {
        let mut source = String::from(
            "meta:\n  id: t\nseq:\n  - id: n\n    type: u1\n  - id: a\n    type: t0\ntypes:\n",
        );
        for at in 0..depth {
            source.push_str(&format!(
                "  t{at}:\n    seq:\n      - id: a\n        type: t{}\n",
                at + 1
            ));
        }
        source + &format!("  t{depth}:\n    seq:\n      - id: a\n        size: _root.n\n")
    };
    let expected: Vec<String> = (0..=20).map(|at| format!(", t::t{at}/a 1..3")).collect();
    let expected = format!("3: t/n 0..1, t/a 1..3{}", expected.concat());
    assert_eq!(reads(&nested(20), b"\x02ab"), expected);
    assert_eq!(refused(&nested(80)), ["t: type/values that do not settle"]);
}
