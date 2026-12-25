//! Descriptions lowered to plans, and the plans run on bytes by the
//! reference engine.
//!
//! The lowering is in `trame-core`. It is tested here because this is where
//! a structure can be written as a description.

use trame_core::encoding::Charset;
use trame_core::lower::{Cut, Ender, Field, Lowered, Reading};
use trame_core::model::Library;
use trame_core::plan::build::{call, call_into, field, keep, lit, prim as number, skip, slot, sub};
use trame_core::plan::{self, Num, Op, Plan, known};
use trame_core::prim::{Order, Prim};
use trame_testing::files::sample;
use trame_testing::lowering::{
    held, libraries, library, lowered, made, numbered, places, reads, refused, refuses, rule,
    shows, spans,
};
use trame_testing::tables::table;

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

/// The rules of a plan, each with a number that is said of it.
fn rules(plan: &Plan, said: impl Fn(&plan::Rule) -> usize) -> Vec<(&str, usize)> {
    let rules = plan.rules.iter();
    rules.map(|rule| (rule.name.as_str(), said(rule))).collect()
}

#[test]
fn the_plan_of_a_description_is_one_rule_for_each_type() {
    let source = "
meta: {id: file, endian: be}
seq:
  - {id: magic, contents: AB}
  - {id: len, type: u4}
  - {id: body, type: body(len), size: len}
  - {id: rest, type: rest(_io.size - _io.pos)}
types:
  body: {params: [{id: n, type: u4}], seq: [{id: data, size-eos: true}]}
  rest: {params: [{id: left, type: u4}], seq: [{id: all, size: _io.size - _io.pos}]}
";
    let Lowered { plan, unread, .. } = lowered(source);
    assert_eq!(unread, Vec::<String>::new());
    let named = ["file/magic", "file/len", "file/body", "file/rest"];
    assert_eq!(plan.fields[..4], named);
    assert_eq!(plan.fields[4..], ["file::rest/all", "file::body/data"]);
    let params = rules(&plan, |rule| rule.params);
    assert_eq!(params, [("file", 0), ("file::body", 1), ("file::rest", 1)]);
    assert!(plan.rules.iter().all(|rule| rule.slots == 1));
    // A number is kept when something names it. Arguments are passed as
    // they are written, and what is left of a stream needs nothing else.
    let boxed = Op::Seq(vec![call(1, [slot(0)]), skip(Num::Left)]);
    let expected = [
        vec![
            field(0, lit(b"AB")),
            field(1, keep(Prim::U32Be, 0)),
            field(2, sub(slot(0), boxed)),
            field(3, call(2, [Num::Left])),
        ],
        vec![field(5, skip(Num::Left))],
        vec![field(4, skip(Num::Left))],
    ];
    for (rule, body) in plan.rules.iter().zip(expected) {
        assert_eq!(rule.body, Op::Seq(body));
    }
}

#[test]
fn a_description_of_png_reads_a_png_as_the_plan_written_by_hand() {
    let source = r#"
meta: {id: png, endian: be}
seq:
  - {id: signature, contents: [0x89, "PNG", 13, 10, 26, 10]}
  - {id: chunks, type: chunk, repeat: eos}
types:
  chunk:
    seq:
      - {id: length, type: u4}
      - {id: type, type: str, size: 4, encoding: ASCII}
      - {id: data, size: length}
      - {id: crc, type: u4}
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
meta: {id: riff, endian: le}
seq: [{id: magic, contents: RIFF}, {id: size, type: u4}, {id: body, type: body, size: size}]
types:
  body: {seq: [{id: form, size: 4}, {id: chunks, type: chunk, repeat: eos}]}
  chunk:
    seq: [{id: id, size: 4}, {id: size, type: u4}, {id: data, size: size}, {id: pad, size: size % 2}]
";
    let input = sample("tiny.wav");
    let by_hand = fields(&known::riff(), &input, |name| Some(name));
    let mut found = fields(&lowered(source).plan, &input, |name| match name {
        // What the plan written by hand does not name.
        "riff/magic" | "riff/body" | "riff::chunk/pad" => None,
        "riff::body/chunks" => Some("chunk"),
        other => Some(other.rsplit_once('/')?.1),
    });
    let whole = format!("chunk 12..{}", input.len());
    found.retain(|span| *span != whole);
    assert_eq!(found, by_hand);
    assert!(by_hand.len() > 6, "{by_hand:?}");
    places(
        source,
        "
        # A chunk of odd length is followed by one byte of padding.
        'RIFF' 16000000 'WAVEodd ' 01000000 'x' 00 'even' 00*4 => 30: riff/magic 0..4,
            riff/size 4..8, riff/body 8..30, riff::body/form 8..12, riff::body/chunks 12..30,
            riff::body/chunks 12..22, riff::chunk/id 12..16, riff::chunk/size 16..20,
            riff::chunk/data 20..21, riff::chunk/pad 21..22, riff::body/chunks 22..30,
            riff::chunk/id 22..26, riff::chunk/size 26..30, riff::chunk/data 30..30,
            riff::chunk/pad 30..30
        # Without it, the next chunk is read one byte too far and does not fit.
        'RIFF' 15000000 'WAVEodd ' 01000000 'xeven' 00*4 => no match
        # The chunks must end where the size of the file says.
        'RIFF' 12000000 'WAVEodd ' 01000000 'x' 00 'even' 00*4 => no match
        ",
    );
}

#[test]
fn numbers_are_read_in_the_order_their_type_says() {
    let source = "
meta: {id: t, endian: le}
seq:
  - {id: a, type: u2, valid: 1}
  - {id: b, type: u2be, valid: 1}
  - {id: c, type: inner}
  - {id: d, type: other}
types:
  inner:
    seq: [{id: x, type: u2, valid: 2}, {id: deep, type: deeper}]
    types: {deeper: {seq: [{id: y, type: s4, valid: -2}]}}
  other: {meta: {endian: be}, seq: [{id: z, type: u2, valid: 3}, {id: w, type: f4}]}
";
    places(
        source,
        "
        01 00 00 01 02 00 fe ff ff ff 00 03 00*4 => 16: t/a 0..2, t/b 2..4, t/c 4..10,
            t::inner/x 4..6, t::inner/deep 6..10, t::inner::deeper/y 6..10, t/d 10..16,
            t::other/z 10..12, t::other/w 12..16
        # Each number the other way round is another number.
        00 01 00 01 02 00 fe ff ff ff 00 03 00*4 => no match
        01 00 01 00 02 00 fe ff ff ff 00 03 00*4 => no match
        01 00 00 01 00 02 fe ff ff ff 00 03 00*4 => no match
        01 00 00 01 02 00 ff fe ff ff 00 03 00*4 => no match
        01 00 00 01 02 00 fe ff ff ff 03 00 00*4 => no match
        01 00 00 01 02 00 fe ff ff ff 00 03 00*3 => no match
        ",
    );
}

#[test]
fn bytes_go_as_far_as_their_extent_says() {
    let source = "
meta: {id: t}
seq: [{id: len, type: u1}, {id: box, type: pair, size: len}, {id: tail, type: tail, size: 3}]
types:
  pair: {seq: [{id: a, type: u1}, {id: b, type: u1}]}
  tail: {seq: [{id: first, type: u1}, {id: rest, size-eos: true}]}
";
    places(
        source,
        "
        # A structure need not fill its bytes; it must fit in them.
        04 'abcdxyz' => 8: t/len 0..1, t/box 1..5, t::pair/a 1..2, t::pair/b 2..3, t/tail 5..8,
            t::tail/first 5..6, t::tail/rest 6..8
        01 'axyz' => no match
        04 'abcdxy' => no match
        ",
    );
    places(
        "{meta: {id: t}, seq: [{id: s, $}, {id: next, size: 1}]}",
        "
        # A zero ends the string and is passed over.
        type: strz => 'hi' 00 'x' => 4: t/s 0..2, t/next 3..4
        => 00 'x' => 2: t/s 0..0, t/next 1..2
        => 'hi' => no match
        # Any byte may end bytes.
        terminator: 0x0a => 'ab' 0a 'cd' => 4: t/s 0..2, t/next 3..4
        => 'ab' 00 'cd' => no match
        # The terminator as part of the value, or left for the next field.
        terminator: 0x0a, include: true => 'ab' 0a 'cd' => 4: t/s 0..3, t/next 3..4
        => 'abcd' => no match
        terminator: 0x3b, consume: false => 'xy;z' => 3: t/s 0..2, t/next 2..3
        => 'xyz' => no match
        # Inside counted bytes, a terminator or a padding changes the value only.
        type: str, size: 4, terminator: 0, pad-right: 0x20 => 'a' 00 '  x' => 5: t/s 0..4, t/next 4..5
        type: strz, size: 4 => 'abcdx' => 5: t/s 0..4, t/next 4..5
        => 'abcd' => no match
        ",
    );
    places(
        "{meta: {id: t}, seq: [{id: s, $}]}",
        "
        # The end of the stream instead of the terminator.
        type: strz, eos-error: false => 'hi' => 2: t/s 0..2
        => 'hi' 00 'x' => 3: t/s 0..2
        terminator: 0x3b, eos-error: false, consume: false => 'xy' => 2: t/s 0..2
        => 'xy;z' => 2: t/s 0..2
        terminator: 0x3b, eos-error: false, include: true => 'xy' => 2: t/s 0..2
        => 'xy;z' => 3: t/s 0..3
        size-eos: true => 'abc' => 3: t/s 0..3
        => => 0: t/s 0..0
        ",
    );
}

#[test]
fn a_field_is_repeated_a_number_of_times_to_the_end_or_until_a_value() {
    // Numbers that nothing names are one field, where their list is.
    let source = "
meta: {id: t, endian: le}
seq:
  - {id: count, type: u1}
  - {id: items, type: u2, repeat: expr, repeat-expr: count}
  - {id: sized, size: _index + 1, repeat: expr, repeat-expr: 2}
  - {id: until, type: u1, repeat: until, repeat-until: _ == 0xff}
  - {id: rest, type: u1, repeat: eos}
";
    places(
        source,
        "
        02 0100 0200 'abc' 05 06 ff 07 08 => 13: t/count 0..1, t/items 1..5, t/items 1..5,
            t/sized 5..8, t/sized 5..6, t/sized 6..8, t/until 8..11, t/until 8..9,
            t/until 9..10, t/until 10..11, t/rest 11..13, t/rest 11..13
        # Nothing is left for the last field: it is there, and empty.
        00 'abc' ff => 5: t/count 0..1, t/items 1..1, t/items 1..1, t/sized 1..4,
            t/sized 1..2, t/sized 2..4, t/until 4..5, t/until 4..5, t/rest 5..5, t/rest 5..5
        # The value that ends the third field never comes.
        02 0100 0200 'abc' 05 06 => no match
        # More items are announced than there are bytes.
        09 0100 0200 'abc' ff => no match
        ",
    );
    // The rounds are counted from zero, also where a value ends them. To
    // the end means the end of the bytes the type was given.
    let source = "
meta: {id: t}
seq:
  - {id: a, size: 1, repeat: until, repeat-until: _index == 2}
  - {id: b, type: u1, repeat: until, repeat-until: _ == _index}
  - {id: box, type: list, size: 2}
  - {id: after, size: 1}
types: {list: {seq: [{id: all, type: u1, repeat: eos}]}}
";
    reads(
        source,
        r#"
        'xyz' 07 07 02 09 0a 0b => {"a":["78","79","7a"],"b":[7,7,2],"box":{"all":[9,10]},"after":"0b"}
        'xy' => no match
        "#,
    );
}

#[test]
fn a_field_is_read_when_its_condition_holds_and_as_the_type_a_value_chooses() {
    let source = "
meta: {id: t, endian: be}
seq:
  - {id: kind, type: u1, enum: kinds}
  - {id: flag, type: u1}
  - {id: opt, type: u2, if: flag != 0}
  - id: body
    type: {switch-on: kind, cases: {'kinds::short': u1, 'kinds::long': u4, 3: pair, _: strz}}
  - {id: boxed, size: 2, type: {switch-on: kind, cases: {1: u1, true: u2}}}
  - {id: free, type: {switch-on: kind, cases: {2: u1}}}
types: {pair: {seq: [{id: a, type: u1}, {id: b, type: u1}]}}
enums: {kinds: {1: short, 2: long}}
";
    places(
        source,
        "
        # No case and no default: nothing is read, or the bytes counted.
        01 00 7f 'xy' => 4: t/kind 0..1, t/flag 1..2, t/body 2..3, t/boxed 3..4
        02 01 'ab1234xyz' => 11: t/kind 0..1, t/flag 1..2, t/opt 2..4, t/body 4..8, t/boxed 8..10,
            t/free 10..11
        03 00 'abxy' => 6: t/kind 0..1, t/flag 1..2, t/body 2..4, t::pair/a 2..3, t::pair/b 3..4,
            t/boxed 4..6
        09 00 'hi' 00 'xy' => 7: t/kind 0..1, t/flag 1..2, t/body 2..4, t/boxed 5..7
        02 01 'ab1234xy' => no match
        09 00 'hi' => no match
        ",
    );
    // A number chosen among numbers is a number: it can be used.
    reads(
        "
meta: {id: t, endian: le}
seq:
  - {id: wide, type: u1}
  - {id: len, type: {switch-on: wide, cases: {0: u1, _: u2}}, valid: {max: 3}}
  - {id: data, size: len}
",
        r#"
        00 02 'ab' => {"wide":0,"len":2,"data":"6162"}
        01 0300 'abc' => {"wide":1,"len":3,"data":"616263"}
        01 0400 'abcd' => no match
        "#,
    );
}

#[test]
fn a_type_is_given_its_arguments_and_the_values_it_takes_from_above() {
    let source = "
meta: {id: t, endian: le}
seq:
  - {id: width, type: u1}
  - {id: unit, type: u1}
  - {id: rows, type: 'row(width, unit == 1)', repeat: expr, repeat-expr: 2}
types:
  row:
    params: [{id: len, type: u1}, {id: wide, type: bool}]
    seq: [{id: cells, size: len}, {id: extra, size: _parent.unit, if: wide}, {id: tail, type: tail}]
    types:
      tail: {seq: [{id: a, size: _root.width}, {id: b, size: _parent._parent.unit + _parent.len}]}
";
    reads(
        source,
        r#"
        02 01 'ABCDEFGHabcdefgh' => {"width":2,"unit":1,"rows":[{"cells":"4142","extra":"43","tail":{"a":"4445","b":"464748"}},{"cells":"6162","extra":"63","tail":{"a":"6465","b":"666768"}}]}
        02 01 'ABCDEFGHabcdefg' => no match
        # Another unit: no extra, and a longer tail.
        02 02 'ABCDEFGHabcdefgh' => {"width":2,"unit":2,"rows":[{"cells":"4142","tail":{"a":"4344","b":"45464748"}},{"cells":"6162","tail":{"a":"6364","b":"65666768"}}]}
        "#,
    );
    // A rule takes what it is given after its parameters, each value once.
    let plan = lowered(source).plan;
    let params = rules(&plan, |rule| rule.params);
    assert_eq!(params, [("t", 0), ("t::row", 4), ("t::row::tail", 3)]);
}

#[test]
fn a_value_of_a_structure_is_given_back_to_the_field_that_holds_it() {
    // A rule gives back what any caller asks for, and each call keeps what
    // its own field is asked for.
    let source = "
meta: {id: t}
seq:
  - {id: a, type: pair}
  - {id: b, type: pair}
  - {id: x, size: a.p + a.p}
  - {id: y, size: b.q}
types: {pair: {seq: [{id: p, type: u1}, {id: q, type: u1}]}}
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
    reads(
        source,
        r#"
        02 07 09 02 'abcdefgh' => {"a":{"p":2,"q":7},"b":{"p":9,"q":2},"x":"61626364","y":"6566"}
        02 07 09 02 'abcde' => no match
        "#,
    );
    // What nobody asks for is not kept.
    let plan = lowered(&source.replace("b.q", "3")).plan;
    let body = [field(4, keep(Prim::U8, 0)), field(5, number(Prim::U8))];
    assert_eq!(plan.rules[1].body, Op::Seq(body.to_vec()));
    assert_eq!(plan.rules[1].gives, [slot(0)]);
}

#[test]
fn what_a_structure_gives_back_is_anything_it_can_name() {
    // A structure it holds itself, a computed instance, a parameter, what
    // it takes from above, and the size of its stream.
    let source = "
meta: {id: t}
seq:
  - {id: unit, type: u1}
  - {id: head, type: head(3)}
  - {id: a, size: head.inner.n}
  - {id: b, size: head.twice}
  - {id: c, size: head.extra}
  - {id: d, size: head.inner.above}
  - {id: boxed, type: head(0), size: 4}
  - {id: e, size: head._io.size.to_i - 24}
  - {id: f, size: boxed._io.size + boxed.inner._io.size - 7}
  - {id: tail, type: tail}
types:
  head:
    params: [{id: extra, type: u1}]
    seq: [{id: len, type: u1}, {id: inner, type: inner}]
    instances: {twice: {value: len * 2}}
    types:
      inner: {seq: [{id: n, type: u1}], instances: {above: {value: _root.unit + _parent.len}}}
  tail: {seq: [{id: z, size: _parent.head.len}, {id: y, size: _root.head.inner.n}]}
";
    // unit 5, then len 1 and n 2: a 2, b 2, c 3, d 6. The first head is
    // read from the whole stream, 27 bytes: e is 3. The boxed head is 4
    // bytes long, and so is the stream of what it holds: f is 1. Then z 1
    // and y 2.
    places(
        source,
        "
        05 01 02 'aabbcccdddddd' 0000 '..eeefZyy' => 27: t/unit 0..1, t/head 1..3,
            t::head/len 1..2, t::head/inner 2..3, t::head::inner/n 2..3, t/a 3..5, t/b 5..7,
            t/c 7..10, t/d 10..16, t/boxed 16..20, t::head/len 16..17, t::head/inner 17..18,
            t::head::inner/n 17..18, t/e 20..23, t/f 23..24, t/tail 24..27, t::tail/z 24..25,
            t::tail/y 25..27
        # One byte less in the stream is one byte less in e.
        05 01 02 'aabbcccdddddd' 0000 '..eefZyy' => 26: t/unit 0..1, t/head 1..3,
            t::head/len 1..2, t::head/inner 2..3, t::head::inner/n 2..3, t/a 3..5, t/b 5..7,
            t/c 7..10, t/d 10..16, t/boxed 16..20, t::head/len 16..17, t::head/inner 17..18,
            t::head::inner/n 17..18, t/e 20..22, t/f 22..23, t/tail 23..26, t::tail/z 23..24,
            t::tail/y 24..26
        01 02 'aabbcccdddddd' 0000 '..eeefZyy' => no match
        ",
    );
    // Each value once, whoever asks: the head gives seven, five of its own
    // and two of streams. The first rule says where the stream starts.
    let plan = lowered(source).plan;
    let gives = rules(&plan, |rule| rule.gives.len());
    let first = [("t", 0), ("t", 0), ("t::head", 7)];
    assert_eq!(gives[..3], first);
    assert_eq!(gives[3..], [("t::tail", 0), ("t::head::inner", 3)]);

    // A computed instance that stands for a structure is that structure.
    reads(
        "
meta: {id: t}
seq: [{id: head, type: head}, {id: part, type: part}]
instances: {first: {value: head}}
types:
  head: {seq: [{id: len, type: u1}]}
  part:
    seq: [{id: a, size: start.len}, {id: b, size: _root.first.len + 1}]
    instances: {start: {value: _parent.first}}
",
        r#"02 'aabbb' => {"head":{"len":2},"part":{"a":"6161","b":"626262"}}"#,
    );
}

#[test]
fn a_structure_that_was_not_read_gives_nothing_and_one_read_again_gives_anew() {
    reads(
        "{meta: {id: t}, $}",
        r#"
        # Under a condition that does not hold, what the structure would give is 0.
        seq: [{id: has, type: u1}, {id: opt, type: head, if: has == 1}, {id: x, size: opt.len + 1}],
            types: {head: {seq: [{id: len, type: u1}]}}
            => 01 02 'abc' => {"has":1,"opt":{"len":2},"x":"616263"}
        => 00 02 'abc' => {"has":0,"x":"02"}
        # `_` is the structure that a repetition just read.
        seq: [{id: a, type: item, repeat: until, repeat-until: _.last == 1 or _index == 3},
            {id: rest, size: 1}], types: {item: {seq: [{id: last, type: u1}, {id: v, type: u1}]}}
            => 00 'a' 02 'b' 01 'c' 00 => {"a":[{"last":0,"v":97},{"last":2,"v":98},{"last":1,"v":99}],"rest":"00"}
        => 00*8 09 => {"a":[{"last":0,"v":0},{"last":0,"v":0},{"last":0,"v":0},{"last":0,"v":0}],"rest":"09"}
        => 00*5 => no match
        # A structure that holds one of its own type: each is given its own.
        seq: [{id: top, type: node}], types: {node: {seq: [{id: n, type: u1},
            {id: child, type: node, if: n != 0}, {id: pad, size: child.n + child.n, if: n != 0}]}}
            => 02 01 00 'ab' => {"top":{"n":2,"child":{"n":1,"child":{"n":0},"pad":""},"pad":"6162"}}
        "#,
    );
    // Under a byte order that a value chooses, a field is written once for
    // each order: what it gives goes to one slot.
    let source = "
meta: {id: t}
seq: [{id: mark, type: u1}, {id: rest, type: rest}]
types:
  rest:
    meta: {endian: {switch-on: _root.mark, cases: {1: le, 2: be}}}
    seq: [{id: head, type: head}, {id: body, size: head.len}]
    types: {head: {seq: [{id: len, type: u2}]}}
";
    // The mark it is given, and what the head gives back.
    let lowered = lowered(source);
    let rest = rule(&lowered, "t::rest");
    assert_eq!((rest.params, rest.slots), (1, 2));
    reads(
        source,
        r#"
        01 0200 'ab' => {"mark":1,"rest":{"head":{"len":2},"body":"6162"}}
        02 0003 'abc' => {"mark":2,"rest":{"head":{"len":3},"body":"616263"}}
        02 0300 'abc' => no match
        "#,
    );
}

/// What each field of a plan is, and which names it has.
fn readings(lowered: &Lowered) -> Vec<(&str, &Reading, Option<usize>)> {
    assert_eq!(lowered.plan.fields.len(), lowered.fields.len());
    let fields = lowered.plan.fields.iter().zip(&lowered.fields);
    let fields = fields.map(|(at, field)| (at.as_str(), &field.reading, field.names));
    fields.collect()
}

fn text(encoding: Option<&str>, pad: Option<u8>, ender: Option<u8>) -> Reading {
    let ender = ender.map(|byte| Ender {
        byte,
        width: 1,
        included: false,
    });
    Reading::Text {
        encoding: encoding.map(Charset::from),
        cut: Cut {
            pad,
            terminator: ender,
        },
    }
}

#[test]
fn the_lowering_says_what_each_field_of_the_plan_is() {
    let source = "
meta: {id: t, endian: le, encoding: UTF-8}
seq:
  - {id: magic, contents: AB}
  - {id: kind, type: u1, enum: kinds}
  - {id: flag, type: b1}
  - {id: mode, type: b3, enum: sub::modes}
  - {id: low, type: b4}
  - {id: name, type: str, size: 4, pad-right: 0x20, terminator: 0x2e}
  - {id: label, type: strz, encoding: ASCII}
  - {id: fixed, type: strz, size: 3}
  - {id: raw, size: 2}
  - {id: ended, terminator: 0xff, include: true}
  - {id: items, type: sub, repeat: expr, repeat-expr: 2}
  - {id: either, type: {switch-on: kind, cases: {1: u2, 2: sub, 3: u2be, 4: u2}}}
  - {id: real, type: f4}
  - {size: 1}
  - {id: again, type: u1, enum: kinds}
  - {id: codes, type: u1, enum: kinds, repeat: expr, repeat-expr: 2}
types:
  sub: {seq: [{id: n, type: s2}, {id: text, type: str, size: 1}], enums: {modes: {5: five}}}
enums: {kinds: {1: one, 2: two, 0x1_0000_0000_0000_0000: too_wide}}
";
    let found = lowered(source);
    let bytes = Reading::Bytes(Cut::default());
    let utf8 = |pad, ender| text(Some("UTF-8"), pad, ender);
    let bits = |taken, width| Reading::Bits {
        taken,
        width,
        order: Order::Big,
    };
    let expected = [
        ("t/magic", &bytes, None),
        ("t/kind", &Reading::Number(Prim::U8), Some(0)),
        ("t/flag", &bits(0, 1), None),
        ("t/mode", &bits(1, 3), Some(1)),
        ("t/low", &bits(4, 4), None),
        ("t/name", &utf8(Some(0x20), Some(0x2e)), None),
        // A string that ends at a zero stops where its value does. In a
        // fixed size, the zero is looked for in the value.
        ("t/label", &text(Some("ASCII"), None, None), None),
        ("t/fixed", &utf8(None, Some(0)), None),
        ("t/raw", &bytes, None),
        ("t/ended", &bytes, None),
        // An array, then what each element is.
        ("t/items", &Reading::Array, None),
        ("t/items", &Reading::Structure, None),
        // One field of the plan for each way the field is read.
        ("t/either", &Reading::Number(Prim::U16Le), None),
        ("t/either", &Reading::Structure, None),
        ("t/either", &Reading::Number(Prim::U16Be), None),
        ("t/real", &Reading::Number(Prim::F32Le), None),
        ("t/_unnamed13", &bytes, None),
        ("t/again", &Reading::Number(Prim::U8), Some(0)),
        // Integers have names. An array has none: its elements do.
        ("t/codes", &Reading::Array, None),
        ("t/codes", &Reading::Number(Prim::U8), Some(0)),
        ("t::sub/n", &Reading::Number(Prim::S16Le), None),
        ("t::sub/text", &utf8(None, None), None),
    ];
    assert_eq!(readings(&found), expected);
    // The name of a field is the one it has in its structure.
    for (field, (at, ..)) in found.fields.iter().zip(expected) {
        assert_eq!(at.rsplit_once('/').unwrap().1, field.name);
    }
    // Each enum once, in the order it is first used, without the values a
    // plan cannot hold.
    let kinds = vec![(1, "one".to_string()), (2, "two".to_string())];
    assert_eq!(found.enums, [kinds, vec![(5, "five".to_string())]]);

    // Under a byte order that a value chooses, a number is two fields.
    let source = "
meta: {id: t}
seq: [{id: mark, type: u1}, {id: rest, type: rest}]
types:
  rest:
    meta: {encoding: ASCII, endian: {switch-on: _root.mark, cases: {1: le, 2: be}}}
    seq: [{id: len, type: u2}, {id: inner, type: inner}, {id: b, type: bare}]
    types:
      inner:
        seq: [{id: text, type: str, size: 1}, {id: bare, type: str, size: 1, encoding: UTF-16LE}]
  bare: {seq: [{id: text, type: str, size: 1}]}
";
    let found = lowered(source);
    let expected = [
        ("t/mark", &Reading::Number(Prim::U8), None),
        ("t/rest", &Reading::Structure, None),
        ("t::rest/len", &Reading::Number(Prim::U16Le), None),
        ("t::rest/inner", &Reading::Structure, None),
        ("t::rest/b", &Reading::Structure, None),
        ("t::rest/len", &Reading::Number(Prim::U16Be), None),
        (
            "t::rest::inner/text",
            &text(Some("ASCII"), None, None),
            None,
        ),
        (
            "t::rest::inner/bare",
            &text(Some("UTF-16LE"), None, None),
            None,
        ),
        // No encoding is given to the last type, here or around it.
        ("t::bare/text", &text(None, None, None), None),
    ];
    assert_eq!(readings(&found), expected);
    let rest = Field {
        name: "rest".into(),
        reading: Reading::Structure,
        names: None,
        instance: None,
    };
    assert_eq!(found.fields[1], rest);
}

#[test]
fn a_size_is_known_before_anything_is_read() {
    let source = "
meta: {id: t, endian: le}
seq: [{id: x, size: $}, {id: rest, size-eos: true}, {id: head, type: head, if: false}, {id: later, size: 4, if: false}]
types:
  pair: {seq: [{id: p, type: u1}, {id: q, type: s2}]}
  bits: {seq: [{id: a, type: b3}, {id: b, type: b5}, {id: c, type: b4}]}
  mixed: {seq: [{id: a, type: b3}, {id: b, type: u1}, {id: c, type: b9}]}
  head:
    seq:
      - {id: tag, type: u1}
      - {id: len, type: u2}
      - {id: magic, contents: AB}
      - {id: pairs, type: pair, repeat: expr, repeat-expr: 2}
      - {id: flags, type: b3}
      - {id: rest, type: b5}
      - {id: more, type: b12}
      - {id: raw, size: 2}
      - {id: text, type: str, size: 3, encoding: ASCII}
      - {id: inner, type: pair, size: 4}
    types: {far: {seq: [{id: x, type: u2}]}}
";
    let long = |lowered: &Lowered, input: &[u8]| {
        let read = spans(&lowered.plan, input);
        read[read.find("..").unwrap() + 2..read.find(',').unwrap()].to_string()
    };
    held(
        source,
        "
        # `head` is 1 + 2 + 2 + 6 + 1 + 2 + 2 + 3 + 4.
        head._sizeof => 00*40 => 23
        head.len._sizeof => 00*40 => 2
        head.pairs._sizeof => 00*40 => 6
        head.inner.p._sizeof => 00*40 => 1
        sizeof<pair> => 00*40 => 3
        sizeof<s4> + sizeof<u1> + sizeof<f8be> => 00*40 => 13
        bitsizeof<b3> => 00*40 => 3
        bitsizeof<b12le> => 00*40 => 12
        bitsizeof<pair> => 00*40 => 24
        bitsizeof<bits> => 00*40 => 12
        bitsizeof<mixed> => 00*40 => 20
        sizeof<t::head::far> => 00*40 => 2
        later._sizeof => 00*40 => 4
        ",
        long,
    );
    // From below, and of the structure that is read.
    reads(
        "
meta: {id: t}
seq: [{id: head, type: pair}, {id: deep, type: deep}, {id: own, type: own}]
types:
  pair: {seq: [{id: p, type: u1}, {id: q, type: u1}]}
  deep: {seq: [{id: x, size: _root.head._sizeof}]}
  own: {seq: [{id: a, type: u1}, {id: b, type: u1, valid: {expr: _ == _sizeof}}]}
",
        r#"
        01 02 'xy' 01 02 => {"head":{"p":1,"q":2},"deep":{"x":"7879"},"own":{"a":1,"b":2}}
        01 02 'xy' 01 03 => no match
        "#,
    );

    // A size takes the fields that are always as long, there or not.
    let none = "t/a: expr/sizeof of what has no fixed size";
    let source = "
meta: {id: t}
seq: [{id: a, size: sizeof<s>}]
types:
  s: {seq: [{id: n, type: u1}, {id: x, $}]}
  pair: {seq: [{id: p, type: u1}, {id: q, type: u1}]}
  half: {seq: [{id: h, type: b4}]}
";
    refuses(
        source,
        &"
        type: u4le => lowered
        size: 3 => lowered
        size: 3, type: pair => lowered
        type: pair => lowered
        contents: [1, 2] => lowered
        type: u1, repeat: expr, repeat-expr: 3 => lowered
        type: u1, repeat: expr, repeat-expr: 0 => lowered
        type: u1, if: n == 1 => lowered
        type: u1, repeat: eos => NONE
        type: u1, repeat: until, repeat-until: _ == 0 => NONE
        type: u1, repeat: expr, repeat-expr: n => NONE
        type: u1, repeat: expr, repeat-expr: -1 => NONE
        # What names nothing is a constant.
        size: 2 * 3 - 1 => lowered
        type: u1, repeat: expr, repeat-expr: '[1, 3][1]' => lowered
        size: n => NONE
        size: n - n => NONE
        size: 1 / 0 => NONE
        size: -1 => NONE
        size: 2 - 3 => NONE
        size-eos: true => NONE
        terminator: 0 => NONE
        type: strz, encoding: ASCII => NONE
        type: nope => NONE
        type: s => NONE
        # A byte that a structure begins is one of its bytes.
        type: half => lowered
        type: {switch-on: n, cases: {1: u1, 2: u1}} => NONE
        "
        .replace("NONE", none),
    );
    // Through 64 types inside one another, and no further.
    let chain = |types: usize| {
        let all = numbered(1..types, "", "  c#: {seq: [{id: x, type: c#+}]}\n");
        let last = format!("  c{types}: {{seq: [{{id: x, type: u1}}]}}\n");
        refused(&format!(
            "meta: {{id: t}}\nseq: [{{id: a, size: sizeof<c1>}}]\ntypes:\n{all}{last}"
        ))
    };
    assert_eq!(chain(64), ["lowered"]);
    assert_eq!(chain(65), [none]);
    assert_eq!(chain(300), [none]);
}

#[test]
fn a_type_knows_where_it_is_in_its_stream() {
    let source = "
meta: {id: t}
seq:
  - {id: head, size: 2}
  - {id: box, type: inner, size: 6}
  - {id: rest, size: _io.size - _io.pos - 1}
  - {id: last, size: 1, if: not _io.eof}
  - {id: more, size: 1, if: not _io.eof}
types:
  inner:
    seq:
      - {id: at, size: 1 + _io.pos}
      - {id: half, size: _io.size / 2}
      - {id: whole, size: _root._io.size - 10}
      - {id: plain, type: plain}
    types:
      plain:
        seq:
          - {id: p, size: _io.pos - 6}
          - {id: q, size: _io.size - _io.pos}
          - {id: e, size: 1, if: not _io.eof}
";
    // The box is a stream of its own, six bytes long, that starts at 2. A
    // type with no bytes of its own is in the stream of the one above.
    places(
        source,
        "
        '0123456789ab' => 12: t/head 0..2, t/box 2..8, t::inner/at 2..3, t::inner/half 3..6,
            t::inner/whole 6..8, t::inner/plain 8..8, t::inner::plain/p 8..8,
            t::inner::plain/q 8..8, t/rest 8..11, t/last 11..12
        # One byte more in the file: `whole` is longer, and nothing else fits.
        '0123456789abc' => no match
        ",
    );
    // The root is told where its stream starts by a rule before it.
    let plan = lowered(source).plan;
    let params = [("t", 0), ("t", 1), ("t::inner", 2), ("t::inner::plain", 1)];
    assert_eq!(rules(&plan, |rule| rule.params), params);
    assert_eq!(plan.rules[0].body, call(1, [Num::Pos]));
}

/// A division rounds down and a remainder has the sign of the divisor, as
/// in the expression language. By zero, neither is worked out: where a value
/// is not looked for, and what it is worth, is drawn in `numbers`.
#[test]
fn a_division_is_worked_out_as_kaitai_does_and_only_where_kaitai_does() {
    shows(
        "{meta: {id: t}, seq: [{id: d, type: s1}, {id: e, type: s1}, {id: x, size: '$'}]}",
        "f9 02 | 07 fe | 07 00 | 00 02 | 00 00 | 02 02",
        "
        d / e + 10 => 6 6 - 10 - 11
        d % e + 10 => 11 9 - 10 - 10
        d / 4 + 3 => 1 4 4 3 3 3
        d % 4 => 1 3 3 0 0 2
        # Each of the two alone stops the reading.
        (7 / d) * 0 + 1 => 1 1 1 - - 1
        (7 % d) * 0 + 1 => 1 1 1 - - 1
        # By the constant zero, never.
        d % 0 => - - - - - -
        # Only what is worked out divides.
        d != 0 ? (e != 0 ? 4 / d + 4 / e : 1) : 2 => 1 - 1 2 2 4
        ",
    );
    // By a constant that is not zero there is no check, and two divisions
    // by one number are one check.
    let checks = |size: &str| {
        let seq = format!("[{{id: d, type: u1}}, {{id: x, size: '{size}'}}]");
        let plan = lowered(&format!("meta: {{id: t}}\nseq: {seq}\n")).plan;
        format!("{plan:?}").matches("Check").count()
    };
    assert_eq!((checks("d / 3"), checks("7 / d + 6 / d")), (0, 1));
}

#[test]
fn a_division_is_guarded_wherever_a_number_is_used() {
    // Each use of `8 / d` or `8 % d`, and the bytes after `d` that match it
    // when `d` is 4.
    let source = "
meta: {id: t}
seq: [{id: d, type: u1}, {id: x, $}]
types:
  sized: {params: [{id: n, type: u1}], seq: [{id: p, size: n}]}
  held: {seq: [{id: p, size-eos: true}]}
  chosen: {meta: {endian: {switch-on: 8 / _root.d, cases: {2: le}}}, seq: [{id: p, type: u2}]}
";
    reads(
        source,
        r#"
        size: 8 / d => 04 'xy' => {"d":4,"x":"7879"}
        => 00 'xy' => no match
        type: u1, if: 8 / d > 0 => 04 'x' => {"d":4,"x":120}
        => 00 'x' => no match
        type: u1, repeat: expr, repeat-expr: 8 / d => 04 'xy' => {"d":4,"x":[120,121]}
        => 00 'xy' => no match
        type: u1, repeat: until, repeat-until: _ == 8 / d => 04 02 => {"d":4,"x":[2]}
        => 00 02 => no match
        # By zero the quotient would end the repetition at once.
        type: u1, repeat: until, repeat-until: _ >= 8 / d => 04 02 => {"d":4,"x":[2]}
        => 00 02 => no match
        type: u1, valid: 8 / d => 04 02 => {"d":4,"x":2}
        => 00 02 => no match
        type: {switch-on: 8 / d, cases: {2: u1}} => 04 'x' => {"d":4,"x":120}
        => 00 'x' => no match
        type: sized(8 / d) => 04 'xy' => {"d":4,"x":{"p":"7879"}}
        => 00 'xy' => no match
        type: {switch-on: d * 0, cases: {0: sized(8 / d)}} => 04 'xy' => {"d":4,"x":{"p":"7879"}}
        => 00 'xy' => no match
        type: {switch-on: d * 0, cases: {1: u1, _: sized(8 / d)}} => 04 'xy' => {"d":4,"x":{"p":"7879"}}
        => 00 'xy' => no match
        size: 2, type: sized(8 / d) => 04 'xy' => {"d":4,"x":{"p":"7879"}}
        => 00 'xy' => no match
        type: held, size: 8 / d => 04 'xy' => {"d":4,"x":{"p":"7879"}}
        => 00 'xy' => no match
        type: chosen, size: 2 => 04 'xy' => {"d":4,"x":{"p":31096}}
        => 00 'xy' => no match
        # Not where the field is not read.
        size: 8 / d, if: d != 0 => 00 => {"d":0}
        size: 8 / d, repeat: expr, repeat-expr: d => 00 => {"d":0,"x":[]}
        "#,
    );
    reads(
        "
meta: {id: t}
seq: [{id: d, type: u1}, $]
instances: {per: {value: 8 / d}, shared: {value: 8 / d, if: d != 0}, always: {value: 8 / d, if: d == 0 or d != 0}}
",
        r#"
        # With d = 0, `x` is 1, so Kaitai never comes to the second of `any-of`; `shared` is not there, so it does not divide for it.
        {id: x, type: u1, valid: {any-of: [1, 8 / d]}} => 00 01 => {"d":0,"x":1}
        => 00 02 => no match
        => 04 02 => {"d":4,"x":2}
        {id: y, size: 'd != 0 ? per : 1'} => 00 'yz' => {"d":0,"y":"79"}
        => 04 'yz' => {"d":4,"y":"797a"}
        {id: z, size: '(shared == 0).to_i + 1'} => 00 'yz' => {"d":0,"z":"79"}
        # An instance divides wherever it is used.
        {id: z, size: '(always == 0).to_i + 1'} => 00 'yz' => no match
        "#,
    );
}

#[test]
fn a_number_is_checked_against_what_it_must_be() {
    let source = "
meta: {id: t, endian: le}
seq: [{id: seven, type: u1}, {id: x, $}, {id: rest, size-eos: true}]
enums: {kinds: {3: three, 0x10: sixteen}}
";
    held(
        source,
        "
        type: u1, valid: 7 => 07 06 => false
        => 07 07 => true
        => 07 08 => false
        type: u1, valid: {min: 2, max: 4} => 07 01 => false
        => 07 02 => true
        => 07 04 => true
        => 07 05 => false
        type: u1, valid: {any-of: [1, 5, 9, 5]} => 07 00 => false
        => 07 01 => true
        => 07 02 => false
        => 07 05 => true
        => 07 09 => true
        type: u1, valid: {expr: _ % 2 == 1} => 07 01 => true
        => 07 04 => false
        type: u1, enum: kinds, valid: {in-enum: true} => 07 03 => true
        => 07 10 => true
        => 07 04 => false
        => 07 00 => false
        type: u2, repeat: expr, repeat-expr: 2, valid: {max: seven} => 07 0700 0700 => true
        => 07 0800 0000 => false
        => 07 0000 0800 => false
        => 07 0000 0001 => false
        # A check may name the field it is on: here it holds whatever the field is when `seven` is not.
        type: u1, valid: 'seven == 7 ? 5 : x' => 07 05 => true
        => 07 06 => false
        => 08 06 => true
        ",
        |lowered, input| (spans(&lowered.plan, input) != "no match").to_string(),
    );
}

#[test]
fn a_byte_order_that_is_computed_goes_down_to_the_types_called() {
    let source = "
meta: {id: t, $}
seq: [{id: order, type: u1}, {id: body, type: body}]
types:
  body:
    meta: {endian: {switch-on: _root.order, cases: {1: le, true: le, _: be}}}
    seq: [{id: n, type: u2, valid: 1}, {id: leaf, type: leaf}, {id: len, size: n}]
    types: {leaf: {seq: [{id: m, type: u2, valid: 2}]}}
";
    // A type that computes its order does not take the one of its caller.
    for meta in ["endian: le", "encoding: ASCII"] {
        let plan = lowered(&source.replace('$', meta)).plan;
        let names: Vec<&str> = plan.rules.iter().map(|rule| rule.name.as_str()).collect();
        assert_eq!(
            names,
            ["t", "t::body", "t::body::leaf@le", "t::body::leaf@be"]
        );
    }
    let of = |source: &str, lines: &str| reads(source, lines);
    of(
        source,
        r#"
        encoding: ASCII => 01 0100 0200 'x' => {"order":1,"body":{"n":1,"leaf":{"m":2},"len":"78"}}
        => 00 0001 0002 'x' => {"order":0,"body":{"n":1,"leaf":{"m":2},"len":"78"}}
        => 07 0001 0002 'x' => {"order":7,"body":{"n":1,"leaf":{"m":2},"len":"78"}}
        => 01 0001 0002 'x' => no match
        => 01 0100 0002 'x' => no match
        => 00 0001 0200 'x' => no match
        endian: le => 00 0001 0002 'x' => {"order":0,"body":{"n":1,"leaf":{"m":2},"len":"78"}}
        "#,
    );
    // No case for the number and no default: the order is not known.
    of(
        &source.replace("_: be", "2: be"),
        r#"
        endian: le => 02 0001 0002 'x' => {"order":2,"body":{"n":1,"leaf":{"m":2},"len":"78"}}
        => 03 0001 0002 'x' => no match
        "#,
    );
    // Bytes choose an order too.
    of(
        "
meta: {id: t}
seq: [{id: signature, size: 2}, {id: body, type: body}]
types:
  body:
    meta: {endian: {switch-on: _root.signature, cases: {'[0x49, 0x49]': le, '[0x4d, 0x4d]': be}}}
    seq: [{id: n, type: u2, valid: 1}]
",
        r#"
        'II' 0100 => {"signature":"4949","body":{"n":1}}
        'MM' 0001 => {"signature":"4d4d","body":{"n":1}}
        'II' 0001 => no match
        'MM' 0100 => no match
        'MI' 0100 => no match
        "#,
    );
}

#[test]
fn names_are_looked_up_outwards_and_then_among_the_imports() {
    let main = "
meta: {id: main, endian: le, imports: [other]}
seq:
  - {id: a, type: other}
  - {id: b, type: other::part}
  - {id: c, size: other::colors::red.to_i}
  - {id: d, type: inner}
  - {id: e, type: main, if: not _io.eof}
types:
  part: {seq: [{id: never, size: 100}]}
  inner:
    seq: [{id: f, type: part}, {id: g, size: shades::dark.to_i + colors::red.to_i}]
    types: {part: {seq: [{id: mine, type: u2, valid: 3}]}}
    enums: {shades: {1: dark}}
enums: {colors: {1: red}}
";
    let other = "
meta: {id: other, endian: be}
seq: [{id: n, type: u2, valid: 1}]
types: {part: {seq: [{id: m, type: u2, valid: 2}]}}
enums: {colors: {3: red}}
";
    let both = made(&libraries(&[main, other], &[&[1], &[]])).unwrap();
    let once = "main/a 0..2, other/n 0..2, main/b 2..4, other::part/m 2..4, main/c 4..7, \
        main/d 7..11, main::inner/f 7..9, main::inner::part/mine 7..9, main::inner/g 9..11";
    let input = b"\0\x01\0\x02ccc\x03\0gg";
    assert_eq!(spans(&both.plan, input), format!("11: {once}"));
    // A root is known inside itself by its own name.
    let twice = spans(&both.plan, &input.repeat(2));
    assert!(twice.starts_with(&format!(
        "22: {once}, main/e 11..22, main/a 11..13, other/n"
    )));

    // What only its imports import is not found, nor what nothing does.
    let user =
        "meta: {id: user, imports: [main]}\nseq: [{id: x, type: other}, {id: y, type: main}]\n";
    let chain = made(&libraries(&[user, main, other], &[&[1], &[2], &[]])).unwrap();
    let read = spans(&chain.plan, &[b"\0\x01", &input[..]].concat());
    assert!(
        read.starts_with("13: user/x 0..2, other/n 0..2, user/y 2..13"),
        "{read}"
    );
    // A library that says less than it holds finds less, and does not fail.
    let missing = [
        "main/a: type/not found",
        "main/b: type/not found",
        "main/c: enum/value not found",
    ];
    for (sources, imports) in [
        (&[main][..], &[&[][..]][..]),
        (&[main, other], &[]),
        (&[main, other], &[&[7], &[]]),
    ] {
        assert_eq!(made(&libraries(sources, imports)).unwrap_err(), missing);
    }
}

#[test]
fn a_value_of_another_description_is_not_taken_through_its_root() {
    let of = |main: &str, other: &str| made(&libraries(&[main, other], &[&[1], &[]]));
    let main = "meta: {id: main, imports: [other]}\nseq: [{id: n, type: u1}, {id: a, type: $}]\n";
    let other = "
meta: {id: other}
seq: [{id: n, type: u1}, {id: w, type: whole}]
types: {part: {seq: [{id: m, size: _root.n}]}, whole: {seq: [{id: p, type: part}]}}
";
    let refused = of(&main.replace('$', "other::part"), other).unwrap_err();
    assert_eq!(refused, ["main/a: expr/_root of another description"]);
    // Inside its own description the same type is given the value.
    let inside = of(&main.replace('$', "other"), other).unwrap();
    let expected = "5: main/n 0..1, main/a 1..5, other/n 1..2, other/w 2..5, other::whole/p 2..5, \
        other::part/m 2..5";
    assert_eq!(spans(&inside.plan, b"\x09\x03abc"), expected);
}

#[test]
fn a_chunk_is_of_the_type_its_four_characters_choose() {
    let source = r#"
meta: {id: riff, endian: le}
seq: [{id: magic, contents: RIFF}, {id: chunks, type: chunk, repeat: eos}]
types:
  chunk:
    seq:
      - {id: id, type: str, size: 4, encoding: ASCII}
      - {id: size, type: u4}
      - {id: data, size: size, type: {switch-on: id, cases: {'"fmt "': format, '"LIST"': list, '"LISP"': format$}}}
  format: {seq: [{id: tag, type: u2}]}
  list: {seq: [{id: kind, size: 4}]}
  other: {seq: [{id: all, size-eos: true}]}
"#;
    reads(
        source,
        r#"
        , _: other => 'RIFFfmt ' 04000000 'abcd' => {"magic":"52494646","chunks":[{"id":"fmt ","size":4,"data":{"tag":25185}}]}
        => 'RIFFLIST' 04000000 'abcd' => {"magic":"52494646","chunks":[{"id":"LIST","size":4,"data":{"kind":"61626364"}}]}
        => 'RIFFLISP' 04000000 'abcd' => {"magic":"52494646","chunks":[{"id":"LISP","size":4,"data":{"tag":25185}}]}
        => 'RIFFlist' 04000000 'abcd' => {"magic":"52494646","chunks":[{"id":"list","size":4,"data":{"all":"61626364"}}]}
        => 'RIFFfmt' 00 04000000 'abcd' => {"magic":"52494646","chunks":[{"id":"fmt\u0000","size":4,"data":{"all":"61626364"}}]}
        => 'RIFFxmt ' 04000000 'abcd' => {"magic":"52494646","chunks":[{"id":"xmt ","size":4,"data":{"all":"61626364"}}]}
        => 'RIFFLISt' 04000000 'abcd' => {"magic":"52494646","chunks":[{"id":"LISt","size":4,"data":{"all":"61626364"}}]}
        # Four characters that are cut short are no string at all.
        => 'RIFFfmt' => no match
        # With no default, bytes that have a size stay bytes.
        , '"none"': other => 'RIFFjunk' 01000000 'x' => {"magic":"52494646","chunks":[{"id":"junk","size":1,"data":"78"}]}
        "#,
    );
    // One number is kept for the string, whatever the number of cases.
    let lowered = lowered(&source.replace('$', ""));
    assert_eq!(rule(&lowered, "riff::chunk").slots, 2);
}
#[test]
fn bytes_and_strings_are_checked_where_they_are_read() {
    let source = "{meta: {id: t, encoding: ASCII}, seq: [{id: x, $}]}";
    let matches =
        |lowered: &Lowered, input: &[u8]| (spans(&lowered.plan, input) != "no match").to_string();
    held(
        source,
        r#"
        size: 2, valid: '[1, 2]' => 01 02 => true
        => 01 02 03 => true
        => 01 03 => false
        => 02 02 => false
        => 01 => false
        size: 2, valid: {any-of: ['[1, 2]', '[2, 1]']} => 01 02 => true
        => 02 01 => true
        => 01 01 => false
        type: str, size: 2, valid: {eq: '"MZ"'} => 'MZ' => true
        => 'ZM' => false
        type: strz, valid: {any-of: ['"MZ"', '"ZM"']} => 'MZ' 00 => true
        => 'ZM' 00 => true
        => 'MZ' => false
        => 'MZM' 00 => false
        => 'M' 00 => false
        # The value is checked, not the bytes it stands in. One that padding never leaves is never read.
        type: str, size: 3, pad-right: 0, valid: '"a"' => 'a' 00 00 => true
        => 'a' 00 'a' => false
        => 'ab' 00 => false
        size: 1, pad-right: 0, valid: '[0]' => 00 => false
        => 'a' => false
        # An expression over the value, and over the field by its name.
        type: strz, valid: {expr: _ != "" and x != "none"} => 'sha1' 00 => true
        => 00 => false
        => 'none' 00 => false
        # Each element of a repeated field: what the one before was is not remembered.
        size: 1, valid: '[1]', repeat: expr, repeat-expr: 2 => 01 01 => true
        => 01 02 => false
        => 02 01 => false
        size: 1, valid: {expr: '_ == [1]'}, repeat: expr, repeat-expr: 2 => 01 01 => true
        => 01 02 => false
        => 02 01 => false
        # A field with no name is checked too.
        size: 0}, {size: 1, valid: {expr: '_ == [1]'} => 01 => true
        => 02 => false
        "#,
        matches,
    );
    // Nothing is kept for it.
    let plan = lowered(&source.replace('$', "size: 2, valid: '[1, 2]'")).plan;
    assert_eq!(plan.rules[0].slots, 0);
    // Both, when a structure says both, which no description does.
    let of_both = |any_of: &str| {
        let mut both = library(&source.replace('$', "size: 1, valid: '[1]'"));
        let any = source.replace('$', &format!("size: 1, valid: {{any-of: {any_of}}}"));
        let any = library(&any).roots[0].seq[0].valid.take().unwrap();
        both.roots[0].seq[0].valid.as_mut().unwrap().any_of = any.any_of;
        let both = made(&both).unwrap();
        [b"\x01", b"\x02"].map(|input| matches(&both, input))
    };
    assert_eq!(of_both("['[1]', '[2]']"), ["true", "false"]);
    assert_eq!(of_both("['[2]']"), ["false", "false"]);
}

/// One of each thing an expression may name, and a field `x`.
const NAMED: &str = "
meta: {id: t, endian: le}
seq:
  - {id: n, type: u1}
  - {id: raw, size: 1}
  - {id: text, type: str, size: 1, encoding: ASCII}
  - {id: real, type: f4}
  - {id: many, type: u1, repeat: expr, repeat-expr: 1}
  - {id: pair, type: pair}
  - {id: either, type: {switch-on: n, cases: {1: pair, 2: u1}}}
  - {id: pairs, type: pair, repeat: expr, repeat-expr: 1}
  - {id: x, $}
  - {id: later, type: u1}
  - {id: after, type: pair}
  - {id: end, type: str, size: 1, encoding: ASCII}
instances:
  far: {pos: 0, type: u1}
  loop_a: {value: loop_b + 1}
  loop_b: {value: loop_a + 1}
  alias: {value: n}
  same: {value: pair}
  loop_c: {value: loop_c}
  raw: {value: pair}
types: {pair: {seq: [{id: p, type: u1}, {id: name, type: str, size: 1, encoding: ASCII}]}}
enums: {kinds: {1: one}}
";

#[test]
fn what_a_plan_cannot_say_yet_is_refused_by_name() {
    // Each of these is refused of `x` alone.
    let refused_of = |source: String, prefix: &str| {
        let refused = refused(&source).join("; ");
        refused.strip_prefix(prefix).unwrap_or(&refused).to_string()
    };
    table(
        r#"
        size: 1 => lowered
        type: missing => type/not found
        type: pair::missing => type/not found
        type: pair(1) => type/arguments that do not match its parameters
        size: 1, process: 'my.own([])' => process/argument that is an empty list
        type: u1, enum: missing => enum/not found
        type: u1, enum: pair::nope => enum/not found
        type: u1, enum: missing::kinds => enum/not found
        size: 1, valid: 1 => valid/on bytes with other than a constant
        type: strz, encoding: ASCII, valid: '[97]' => valid/on a string with other than a constant
        type: strz, encoding: ASCII, valid: {any-of: ['"a"', '[97]']} => valid/on a string with other than a constant
        size: 1, valid: {in-enum: true} => valid/in-enum on bytes
        size: 1, valid: {expr: _.to_i == 1} => expr/bytes: to_i
        type: pair, valid: 1 => valid/on a structure
        type: u1, valid: {in-enum: true} => valid/in-enum with no enum
        type: {switch-on: n, cases: {'"a"': u1}} => expr/a number compared with a string
        type: {switch-on: text, cases: {'"a"': u1, 1: u1}} => expr/a string compared with no constant
        type: {switch-on: n, cases: {1: str}} => attr/bytes with no size
        type: strz, encoding: ASCII, repeat: expr, repeat-expr: 'x == x ? 1 : 2' => expr/an array as a value
        size: 1, if: 'x == [1]' => expr/field that is not read yet
        type: f4, repeat: until, repeat-until: '_ == [1]' => expr/a float compared with bytes
        type: u1, repeat: until, repeat-until: '_ == [1]' => expr/a number compared with bytes
        size: 1, repeat: until, repeat-until: _ == n => expr/bytes compared with no constant
        type: {switch-on: n, cases: {1: u1, 2: pair}}, valid: 1 => valid/on a structure
        type: u1, if: x == 1 => expr/field that is not read yet
        type: u1, repeat: expr, repeat-expr: x => expr/an array as a value
        type: pair, if: x.p == 1 => expr/field that is not read yet
        type: pair, repeat: until, repeat-until: _ == 1 => expr/a structure as a value
        type: {switch-on: n, cases: {1: pair, 2: u1}}, repeat: until, repeat-until: _.p == 1 => expr/field of a choice of types
        size: 1, repeat: until, repeat-until: _.to_i == 1 => expr/bytes: to_i
        type: strz, repeat: until, repeat-until: _.first == 1 => expr/string: first
        type: f4, repeat: until, repeat-until: _.foo == 1 => expr/method: foo
        type: u1, repeat: until, repeat-until: _.foo == 1 => expr/method: foo
        # Every construct in the way is given, sorted, each once.
        size: raw - either.p - raw, process: 'mine([])' => expr/bytes as a value; t/x: expr/field of a choice of types;
            t/x: process/argument that is an empty list
        "#,
        |cells| refused_of(NAMED.replace('$', cells[0]), "t/x: "),
    );
    let asked = |lines: &str| {
        table(lines, |cells| {
            let size = format!("size: '{}'", cells[0]);
            refused_of(NAMED.replace('$', &size), "t/x: expr/")
        });
    };
    // Compared with other than what it is.
    let compared = |cells: &[&str]| {
        let size = format!("size: '{} ? 1 : 2'", cells[0]);
        refused_of(NAMED.replace('$', &size), "t/x: expr/")
    };
    table(
        r#"
        # Bytes and strings are compared with their own sort, and that is all that is done with them.
        text == n => a string compared with no constant
        text != pair => a string compared with no constant
        text == 1 => a string compared with no constant
        raw == n => bytes compared with no constant
        text < n => order of a string
        text <= pair => order of a string
        n > text => order of a string
        raw >= n => order of bytes
        raw > text => bytes compared with a string
        text >= raw => a string compared with bytes
        text == [97] => a string compared with bytes
        raw == "a" => bytes compared with a string
        raw.reverse == [1] => bytes: reverse
        n + 1 == "ab" => a computed value compared with a string
        n == "a" => a number compared with a string
        _sizeof == "a" => a number compared with a string
        far == "a" => a number compared with a string
        many[0] == "a" => a number compared with a string
        n.as<u1> == "a" => a number compared with a string
        real == "a" => a float compared with a string
        many == [1] => an array compared with bytes
        pair == [1] => a structure compared with bytes
        # Neither is a list of bytes.
        n == [256] => array
        n == [] => array
        _ == "a" => _ where nothing was just read
        _root == "a" => a structure as a value
        _io == "a" => a stream as a value
        nope == "a" => name not found
        loop_c == "a" => t/x: instance/defined by itself
        end == "a" => field that is not read yet
        "#,
        compared,
    );
    asked(
        r#"
        kinds::two => t/x: enum/value not found
        missing::one => t/x: enum/value not found
        1.5 => a float where an integer is wanted
        real => a float where an integer is wanted
        "a" => string
        "a" * 2 => string
        [1, 2] => array
        text + text => a string joined to another
        n + "a" => a string joined to another
        text.first => string: first
        text.reverse => string: reverse
        text.size => string: size
        text.substring(0, 1) => method: substring
        raw.to_i => bytes: to_i
        raw.length.foo => bytes: length
        raw.reverse => bytes: reverse
        raw.foo.bar => bytes: foo
        0x1_0000_0000_0000_0000 => integer wider than 64 bits
        -0x8000_0000_0000_0001 => integer wider than 64 bits
        n.to_s => method: to_s
        (n + 1).to_s => method: to_s
        n.to_s(2) => method: to_s
        n.foo => method: foo
        far.foo => method: foo
        many[0].foo => method: foo
        pairs.min => array: min of structures
        pairs.p => array: p
        n.as<bytes> => cast to bytes
        pair.as<t>.n => cast to a type that is never read there
        sizeof<nope> => sizeof of what has no fixed size
        bitsizeof<t> => bitsizeof of what has no fixed size
        _ => _ where nothing was just read
        _index => _index outside a repetition
        _io => a stream as a value
        _root._io => a stream as a value
        _io.foo => stream: foo
        pair._io.size.foo => stream of a structure, other than its size
        pair._io => stream of a structure, other than its size
        _parent => a structure as a value
        _root => a structure as a value
        pair => a structure as a value
        many => an array as a value
        raw => bytes as a value
        text => a string as a value
        missing => name not found
        missing.foo => name not found
        later => field that is not read yet
        after.p => field that is not read yet
        loop_a => t/x: instance/defined by itself
        _parent.pair.p => _parent of a root
        _parent.n => _parent of a root
        either.p => field of a choice of types
        # A size is that of what is always there and always as long.
        nope._sizeof => _sizeof of what has no fixed size
        pair.nope._sizeof => _sizeof of what has no fixed size
        n.p._sizeof => _sizeof of what has no fixed size
        _parent.n._sizeof => _sizeof of what has no fixed size
        _io._sizeof => _sizeof of what has no fixed size
        (n + 1)._sizeof => _sizeof of what has no fixed size
        _sizeof => _sizeof of what has no fixed size
        _root._sizeof => _sizeof of what has no fixed size
        # A computed instance is written out before its member is looked at, and a field is found before one of the same name.
        alias.foo => method: foo
        loop_c.p => t/x: instance/defined by itself
        raw.p => bytes: p
        # What is asked of a structure is refused where that structure is written, when it cannot give it.
        pair.p.q => t::pair: expr/method: q
        pair.missing => t::pair: expr/name not found
        same.missing => t::pair: expr/name not found
        # And what that structure then takes from above, at each field that reads one.
        pair._parent.raw => t/after: expr/bytes as a value; t/either: expr/bytes as a value;
            t/pair: expr/bytes as a value; t/pairs: expr/bytes as a value
        "#,
    );

    // The first type is called by nobody.
    refuses(
        "{meta: {id: t}, params: [{id: n, type: u1}], seq: [{id: a, size: $}]}",
        "
        n => t: type/parameters on the first type
        missing => t: type/parameters on the first type; t/a: expr/name not found
        ",
    );
    // What only a type that is not the root can say, and what it asks of
    // the one above, which is refused where that one is.
    let source = "
meta: {id: t}
seq: [{id: a, type: 'inner(1, 1, 1, true, 1, 1)'}, {id: z, type: u1}]
types:
  inner:
    params:
      - {id: s, type: str}
      - {id: f, type: f4}
      - {id: i, type: u1}
      - {id: b, type: bool}
      - {id: w, type: b3}
      - {id: any}
    seq: [{id: y, $}]
";
    refuses(
        source,
        "
        size: i + b.to_i + w + any => lowered
        size: s => t::inner/y: expr/parameter that is not an integer
        size: f => t::inner/y: expr/a float where an integer is wanted
        # It is handed a number.
        size: s.length => t/a: expr/method: length
        size: missing.foo => t::inner/y: expr/name not found
        type: u2 => t::inner/y: type/number with no byte order
        size: _parent._parent.a => t/a: expr/_parent of a root
        size: _parent.missing => t/a: expr/name not found
        size: _root.z => t/a: expr/field that is not read yet
        size: _parent._parent => t/a: expr/a structure as a value
        size: _parent._io => t/a: expr/a stream as a value
        ",
    );
    let fewer = source.replace("inner(1, 1, 1, true, 1, 1)", "inner(1)");
    refuses(
        &fewer,
        "size: 1 => t/a: type/arguments that do not match its parameters",
    );
    assert_eq!(
        made(&Library::default()).unwrap_err(),
        [": library/no description"]
    );
}

#[test]
fn what_is_too_much_for_a_plan_is_refused_and_does_not_crash() {
    // An expression nests in a plan as deep as it is written: none is
    // refused for what its plan nests.
    let sized = |size: &str, rest: &str| {
        format!("{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, {{id: x, size: {size}}}]{rest}}}")
    };
    let deep = sized(&format!("n{}", " + 1".repeat(60)), "");
    assert_eq!(
        spans(&lowered(&deep).plan, &[2; 63]),
        "63: t/n 0..1, t/x 1..63"
    );
    // Computed instances defined by one another, deeper than an expression
    // may be.
    let chain = |length: usize| {
        let all = numbered(0..length, "", "i#: {value: i#+ + 1}, ");
        sized(
            "i0",
            &format!(", instances: {{{all}i{length}: {{value: n}}}}"),
        )
    };
    assert_eq!(
        spans(&lowered(&chain(8)).plan, b"\x01123456789"),
        "10: t/n 0..1, t/x 1..10"
    );
    let refusal = ["t/x: expr/nested more than 64 deep"];
    assert_eq!(refused(&chain(40)), refusal);
    assert_eq!(refused(&chain(4000)), refusal);

    // A value taken from far above goes down one type at a time, and
    // everything is written again each time: that is bounded too.
    let nested = |depth: usize| {
        let all = numbered(0..depth, "", "t#: {seq: [{id: a, type: t#+}]}, ");
        format!(
            "{{meta: {{id: t}}, seq: [{{id: n, type: u1}}, {{id: a, type: t0}}], \
             types: {{{all}t{depth}: {{seq: [{{id: a, size: _root.n}}]}}}}}}"
        )
    };
    let read = spans(&lowered(&nested(20)).plan, b"\x02ab");
    assert!(read.ends_with(", t::t19/a 1..3, t::t20/a 1..3"), "{read}");
    assert_eq!(refused(&nested(80)), ["t: type/values that do not settle"]);
}
