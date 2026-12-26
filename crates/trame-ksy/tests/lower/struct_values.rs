//! Structures, streams and arrays that a type is handed as parameters, and
//! where the stream of a structure stands once the structure is read. The
//! plans are run on bytes by the reference engine.

use trame_core::lower::{MAX_KEPT, MAX_NAMES};
use trame_testing::lowering::{
    lowered, numbered, read, reads, refused, refuses, rule, shown, shows,
};
use trame_testing::tables::table;

#[test]
fn a_type_asks_a_structure_it_is_handed_for_its_fields_and_instances() {
    // A field, a computed instance, an enum, a string.
    let source = "
meta: {id: t}
seq: [{id: head, type: head}, {id: body, type: body(head)}]
types:
  head:
    seq: [{id: len, type: u1}, {id: kind, type: u1, enum: kind}, {id: name, type: str, size: 2, encoding: ASCII}]
    instances: {double: {value: len * 2}}
  body:
    params: [{id: h, type: head}]
    seq:
      - {id: a, size: h.len}
      - {id: b, size: h.double, if: 'h.kind == kind::long'}
      - {id: c, type: u1, if: 'h.name == \"ab\"'}
      - {id: d, type: u1, if: h.kind.to_i == 7}
enums: {kind: {1: short, 2: long, 7: odd}}
";
    reads(
        source,
        r#"
        0202 'abxy1234c' => {"head":{"len":2,"kind":{"name":"long","value":2},"name":"ab"},"body":{"a":"7879","b":"31323334","c":99}}
        0101 'abxc' => {"head":{"len":1,"kind":{"name":"short","value":1},"name":"ab"},"body":{"a":"78","c":99}}
        0307 'zzxyzd' => {"head":{"len":3,"kind":{"name":"odd","value":7},"name":"zz"},"body":{"a":"78797a","d":100}}
        0301 'zzxy' => no match
        "#,
    );
    // The slot of the parameter holds nothing. After it: `h.len`,
    // `h.double`, `h.kind`, which of the strings `h.name` is, and
    // `h.kind.to_i`. The head is handed nothing, and gives back what is
    // asked: its `kind` once. One that is asked for nothing costs the slot
    // of its parameter.
    let costs = |source: &str| {
        let lowered = lowered(source);
        let (head, body) = (rule(&lowered, "t::head"), rule(&lowered, "t::body"));
        [head.params, head.gives.len(), body.params, body.slots]
    };
    assert_eq!(costs(source), [0, 4, 6, 6]);
    let (before, _) = source.split_once("      - {id: a, size").unwrap();
    assert_eq!(
        costs(&format!(
            "{before}      - {{id: a, size: 1}}\nenums: {{kind: {{2: long}}}}\n"
        ))[2..],
        [1, 1]
    );
}

#[test]
fn a_structure_of_any_type_is_seen_as_the_type_it_is_and_handed_on() {
    // `x` is as long as the head says, `y` and `w` as its inner structure
    // says, `z` as the four bytes of the head.
    let source = "
meta: {id: t}
seq: [{id: head, size: 4, type: head}, {id: mid, type: mid(head)}]
types:
  head: {seq: [{id: len, type: u1}, {id: inner, type: inner}]}
  inner: {seq: [{id: n, type: u1}]}
  other: {seq: [{id: bar, type: u1}]}
  mid:
    params: [{id: h, type: struct}]
    seq: [{id: x, size: $}, {id: last, type: 'last(h.as<head>.inner, h)'}]
  last:
    params: [{id: i, type: inner}, {id: h, type: head}]
    seq: [{id: y, size: i.n}, {id: z, size: h._io.size}, {id: w, size: h.inner.n}]
";
    reads(
        source,
        r#"
        h.as<head>.len => 0102 ffff 'abcwxyzpq' => {"head":{"len":1,"inner":{"n":2}},"mid":{"x":"61","last":{"y":"6263","z":"7778797a","w":"7071"}}}
        => 0001 ffff 'bwxyzp' => {"head":{"len":0,"inner":{"n":1}},"mid":{"x":"","last":{"y":"62","z":"7778797a","w":"70"}}}
        # Seen as a type that nothing hands it as.
        h.as<other>.bar => => refused: t/mid: expr/cast to a type that is never read there
        "#,
    );
    // The structure around, and the first of all.
    let source = "
meta: {id: t}
seq: [{id: len, type: u1}, {id: mid, type: mid}]
types:
  mid: {seq: [{id: n, type: u1}, {id: up, type: kid(_parent)}, {id: top, type: kid(_root)}, {id: both, type: 'two(_parent, _root)'}]}
  kid: {params: [{id: p, type: t}], seq: [{id: x, size: p.len}]}
  two: {params: [{id: p, type: t}, {id: q, type: t}], seq: [{id: x, size: p.len + q.mid.n}]}
";
    let expected =
        r#"{"len":2,"mid":{"n":1,"up":{"x":"6162"},"top":{"x":"6364"},"both":{"x":"656667"}}}"#;
    assert_eq!(read(source, b"\x02\x01abcdefg"), expected);
    // Twenty types, each handing on to the next what it was handed.
    let source = format!(
        "
meta: {{id: t}}
seq: [{{id: head, type: head}}, {{id: k, type: t0(head)}}]
types:
  head: {{seq: [{{id: len, type: u1}}]}}
  t20: {{params: [{{id: h, type: head}}], seq: [{{id: x, size: h.len}}]}}
{}",
        numbered(
            0..20,
            "",
            "  t#: {params: [{id: h, type: head}], seq: [{id: k, type: t#+(h)}]}\n"
        )
    );
    let last = format!(
        r#"{}{{"x":"616263"}}{}"#,
        r#"{"k":"#.repeat(20),
        "}".repeat(20)
    );
    assert_eq!(
        read(&source, b"\x03abcd"),
        format!(r#"{{"head":{{"len":3}},"k":{last}}}"#)
    );
}

#[test]
fn an_element_of_an_array_is_handed_and_an_array_whole() {
    // An array of heads, handed one element to each body, then whole, or a
    // list written out. Of the array: its size, its elements at places
    // written out, its first and last.
    let source = "
meta: {id: t}
seq:
  - {id: count, type: u1}
  - {id: heads, type: head, repeat: expr, repeat-expr: count}
  - {id: bodies, type: 'body(heads[_index])', repeat: expr, repeat-expr: count}
  - {id: pair, type: 'pair(LIST)'}
types:
  head: {seq: [{id: len, type: u1}]}
  body: {params: [{id: h, type: head}], seq: [{id: a, size: h.len}]}
  pair:
    params: [{id: hs, type: 'head[]'}]
    seq: [{id: n, size: hs.size}, {id: f, size: '$'}, {id: l, size: hs.last.len}, {id: g, size: 'hs[1].len + hs.first.len'}]
";
    let before =
        r#"{"count":2,"heads":[{"len":1},{"len":3}],"bodies":[{"a":"61"},{"a":"626364"}],"pair":"#;
    let pairs = |list: &str, lines: &str| {
        reads(
            &source.replace("LIST", list),
            &lines.replace("PAIR", before),
        )
    };
    pairs(
        "heads",
        r#"
        hs[0].len => 020103 'abcdzz12229QQQ' => PAIR{"n":"7a7a","f":"31","l":"323232","g":"39515151"}}
        # An element that the array does not have.
        => 0101 'azz1229QQQ' => no match
        # The array is known where it is handed, and so is a number of the
        # structure above. What the type reads itself is not, and how many
        # heads there are only a field says: the type looks for it.
        hs[_root.count - 1].len => 020103 'abcdzz11122229QQQ' => PAIR{"n":"7a7a","f":"313131","l":"323232","g":"32395151"}}
        hs[n[0]].len => 020103 'abcd' 00 'z12229QQQ' => PAIR{"n":"007a","f":"31","l":"323232","g":"39515151"}}
        => 020103 'abcd' 02 'z12229QQQ' => no match
        "#,
    );
    // The heads the other way round: the first of the list is the second
    // head. Of a list that is written out, each element is handed.
    pairs(
        "[heads[1], heads[0]]",
        r#"
        hs[0].len => 020103 'abcdzz1112QQQQ' => PAIR{"n":"7a7a","f":"313131","l":"32","g":"51515151"}}
        hs[n[0]].len => 020103 'abcd' 00 'z1112QQQQ' => PAIR{"n":"007a","f":"313131","l":"32","g":"51515151"}}
        "#,
    );
    // A list of one has no second element, and an empty list no first and no
    // last either: no match where one is looked for.
    for list in ["[heads[0]]", "[]"] {
        pairs(list, "hs[0].len => 020103 'abcdzz1112QQQQ' => no match");
    }
}

#[test]
fn what_a_handed_structure_cannot_give_fails_only_where_it_is_used() {
    // One of two structures is handed by a condition, and named from
    // outside.
    let source = "
meta: {id: t}
seq: [{id: n, type: u1}, {id: sized, size: 2, type: block}, {id: loose, type: block}, {id: one, type: 'taker(n == 1 ? sized : loose)'}, {id: a, size: one.p.foo - 0x40}]
types:
  block: {seq: [{id: foo, type: u1}]}
  taker: {params: [{id: p, type: block}], seq: [{id: q, size: p.foo - 0x40}]}
";
    reads(
        source,
        r#"
        01 'ABCDEFGHIJ' => {"n":1,"sized":{"foo":65},"loose":{"foo":67},"one":{"q":"44"},"a":"45"}
        02 'ABCDEFGHIJ' => {"n":2,"sized":{"foo":65},"loose":{"foo":67},"one":{"q":"444546"},"a":"474849"}
        "#,
    );
    // A division by zero that is asked for, and one that is not: Kaitai
    // stops at the first. A field that was not read is 0 where it is named,
    // as anywhere.
    let source = "
meta: {id: t}
seq: [{id: head, type: head}, {id: body, type: body(head)}]
types:
  head: {seq: [{id: n, type: u1}, {id: len, type: u1, if: n == 9}], instances: {share: {value: 8 / n}}}
  body: {params: [{id: h, type: head}], seq: [{id: flag, type: u1}, {id: x, size: '$'}]}
";
    reads(
        source,
        r#"
        flag == 0 ? 1 : h.share => 0201 'abcd' => {"head":{"n":2},"body":{"flag":1,"x":"61626364"}}
        => 0000 'a' => {"head":{"n":0},"body":{"flag":0,"x":"61"}}
        => 0001 'abcdefgh' => no match
        h.len => 0207 'ab' => {"head":{"n":2},"body":{"flag":7,"x":""}}
        => 090207 'ab' => {"head":{"n":9,"len":2},"body":{"flag":7,"x":"6162"}}
        "#,
    );
}

#[test]
fn a_type_is_handed_a_stream_and_reads_in_it() {
    // `buf` is as long as the stream of the block, and `n` as the file less
    // 12. `far` and `through` are read in the block, `whole` and `either` in
    // the file. Handed the stream of the file in place of that of the block,
    // the same taker reads there.
    let source = "
meta: {id: t}
seq: [{id: lead, type: u1}, {id: first, size: 4, type: block}, {id: one, type: 'taker(FIRST, _io, first)'}]
types:
  block: {seq: [{id: foo, type: u1}]}
  taker:
    params: [{id: s, type: io}, {id: all, type: io}, {id: b, type: block}]
    seq: [{id: buf, size: $}, {id: n, size: all.size - 12}]
    instances:
      far: {io: s, pos: 2, type: u1}
      whole: {io: all, pos: 1, type: u1}
      through: {io: b._io, pos: 3, type: u1}
      either: {io: '_root.lead == 9 ? all : s', pos: 0, type: u1}
";
    for (first, size, far) in [("first._io", "s.size", 67), ("_io", "s.size - 11", 66)] {
        reads(
            &source.replace("FIRST", first),
            &format!(
                r#"{size} => 09 'ABCDwxyz12tail'
                => {{"lead":9,"first":{{"foo":65}},"one":{{"buf":"7778797a","n":"313274","far":{far},"whole":65,"through":68,"either":9}}}}"#
            ),
        );
    }
}

/// A taker with one parameter, handed an argument, whose only field is of a
/// size: each line is what the parameter is, what it is handed, the size,
/// and how long the field is or what is refused.
fn takes(lines: &str) {
    let source = "
meta: {id: t}
seq:
  - {id: n, type: u1}
  - {id: sized, size: 2, type: block}
  - {id: loose, type: block}
  - {id: xs, size: 1, type: block, repeat: expr, repeat-expr: 2}
  - {id: one, type: 'taker(ARG)'}
instances: {alias: {value: _io}, top: {value: _root}, done: {value: sized._io}}
types:
  block: {seq: [{id: foo, type: u1}]}
  taker: {params: [{id: p, type: TYPE}], seq: [{id: x, size: '$'}]}
";
    let moving = "t/one: expr/place in a stream that is still read, asked from another structure";
    table(&lines.replace("MOVING", moving), |cells| {
        let source = source
            .replace("TYPE", cells[0])
            .replace("ARG", cells[1])
            .replace('$', cells[2]);
        match refused(&source).as_slice() {
            [only] if only == "lowered" => shown(&lowered(&source), b"\x01ABCDEFGHI"),
            why => why.join("; "),
        }
    });
}

#[test]
fn where_a_handed_stream_stands_is_told_once_nothing_reads_it() {
    takes(
        "
        # A structure is no number: asked for itself, and handed where a
        # number is wanted.
        block => sized => p => t::taker/x: expr/parameter that is not an integer
        any => sized => p => t::taker/x: expr/parameter that is not an integer
        u1 => sized => p => t/one: expr/a structure as a value
        # The block read one byte of its two, and stays there. The same of a
        # structure that is handed, and of a computed instance that stands for
        # the stream.
        io => sized._io => p.pos + (p.eof ? 2 : 0) => 1
        io => done => p.pos + (p.eof ? 2 : 0) => 1
        block => sized => p._io.pos + (p._io.eof ? 2 : 0) => 1
        # A stream that the one who hands it still reads, and the taker too: it
        # stands past the six bytes before. Its size does not move.
        io => loose._io => p.size - 328 => 2
        io => _io => p.pos => 6
        io => _io => p.eof ? 1 : 0 => 0
        io => _io => p.eof.to_i => 0
        io => _root._io => p.pos => 6
        io => _io => _parent._io.pos + p.pos => 12
        # Under another name it is not known, where it is handed, where it
        # stands when the taker asks.
        io => alias => p.pos => MOVING
        io => top._io => p.pos => MOVING
        # One of two streams, when either is still read.
        io => n == 1 ? sized._io : _io => p.pos => MOVING
        io => (n == 1 ? sized : top)._io => p.eof ? 1 : 0 => MOVING
        # The block reads from the stream of the one that holds it.
        io => loose._io => p.pos => 6
        block => loose => p._io.pos => 6
        ",
    );
    // The stream of a structure above is where it is when the taker asks. How
    // long it is does not change: the five bytes of the file.
    for arg in ["_io", "_parent._io", "_root._io"] {
        let source = format!(
            "
meta: {{id: t}}
seq: [{{id: mid, type: mid}}]
types:
  mid: {{seq: [{{id: lead, type: u1}}, {{id: one, type: 'taker({arg})'}}]}}
  taker: {{params: [{{id: p, type: io}}], seq: [{{id: q, size: '$'}}]}}
"
        );
        reads(
            &source,
            r#"
            p.size - 3 => 07 'abcd' => {"mid":{"lead":7,"one":{"q":"6162"}}}
            p.pos => 07 'abcd' => {"mid":{"lead":7,"one":{"q":"61"}}}
            "#,
        );
    }
}

#[test]
fn a_member_of_a_parameter_is_asked_through_a_bounded_number_of_names() {
    let long = format!("expr/member of a parameter, through more than {MAX_NAMES} names");
    // A type that walks a list hands itself the next node of the one it was
    // handed: one name more each time everything is written. It ends,
    // refused.
    let walk = "
meta: {id: t}
seq: [{id: first, type: node}, {id: walk, type: walk(first)}]
types:
  node: {seq: [{id: len, type: u1}, {id: next, type: node, if: len != 0}]}
  walk: {params: [{id: p, type: node}], seq: [{id: x, size: p.len}, {id: more, type: walk(p.next), if: p.len != 0}]}
";
    let kept = |ty: &str| format!("{ty}: type/more than {MAX_KEPT} values kept");
    let given = format!("t::node: type/more than {MAX_KEPT} values given back");
    let more = format!("t::walk/more: {long}");
    let all = [kept("t"), given, kept("t::node"), kept("t::walk"), more];
    assert_eq!(refused(walk), all);
    // Structures one inside another, and a taker that asks the first for the
    // number in the last. As many names as the bound is read, and one more is
    // refused.
    let nested = |names: usize| {
        let mut source = format!(
            "
meta: {{id: t}}
seq: [{{id: d, type: n1}}, {{id: take, type: take(d)}}]
types:
  take: {{params: [{{id: p, type: n1}}], seq: [{{id: x, size: 'p{}.v'}}]}}
  n{names}: {{seq: [{{id: v, type: u1}}]}}
",
            ".d".repeat(names - 1)
        );
        for level in 1..names {
            source += &format!("  n{level}: {{seq: [{{id: d, type: 'n{}'}}]}}\n", level + 1);
        }
        source
    };
    let first = format!(
        r#"{}{{"v":2}}{}"#,
        r#"{"d":"#.repeat(MAX_NAMES),
        "}".repeat(MAX_NAMES - 1)
    );
    assert_eq!(
        read(&nested(MAX_NAMES), b"\x02ab"),
        format!(r#"{first},"take":{{"x":"6162"}}}}"#)
    );
    assert_eq!(
        refused(&nested(MAX_NAMES + 1)),
        [format!("t::take/x: {long}")]
    );
}

#[test]
fn the_stream_of_a_structure_is_asked_once_it_is_read() {
    // Structures with bytes of their own and without, and a field as long as
    // what is asked of the stream of one of them.
    let source = "
meta: {id: t}
seq:
  - {id: sized, size: 5, type: three}
  - {id: full, size: 3, type: three}
  - {id: loose, type: three}
  - {id: outer, size: 6, type: outer}
  - {id: xs, size: 3, type: three, repeat: expr, repeat-expr: 1}
  - {id: x, size: '$'}
instances: {again: {pos: 0, type: three}, same: {value: sized}, also: {value: loose}}
types:
  three: {seq: [{id: v, size: 3}]}
  outer:
    seq: [{id: in, type: three}, {id: own, size: 2, type: one}MORE]
    instances: {back: {io: _root._io, pos: 0, type: one}}
  one: {seq: [{id: y, type: u1}]}
";
    shows(
        &source.replace("MORE", ""),
        "'AAAxxBBBCCCDDDEEzFFFabcdefghijklmnopqrstuvwxyz'",
        "
        # With bytes of its own, it stays where its sequence ended. Three bytes
        # read of five: not the end. Three of three: the end.
        sized._io.pos => 3
        sized._io.eof ? 1 : 2 => 2
        full._io.pos => 3
        full._io.eof ? 1 : 2 => 1
        sized._io.eof.to_i + full._io.eof.to_i => 1
        # Seen as its type, under the name of a computed instance, inside
        # another structure, and of an element.
        sized.as<three>._io.pos => 3
        same._io.pos => 3
        outer.own._io.pos => 1
        outer.own._io.eof ? 1 : 2 => 2
        xs[0]._io.pos => 3
        xs.last._io.eof ? 1 : 2 => 1
        # With no bytes of its own, it is that of its holder: the file, which
        # stands at 20 where this is read, for an instance as well.
        loose._io.pos - 18 => 2
        loose.as<three>._io.pos - 18 => 2
        loose._io.eof ? 1 : 2 => 2
        also._io.pos - 18 => 2
        again._io.pos - 17 => 3
        # The six bytes of the structure around it, which read five.
        outer.in._io.pos => 5
        outer.in.as<three>._io.pos => 5
        outer.in._io.eof ? 1 : 2 => 2
        outer._io.pos => 5
        ",
    );
    // An instance read in another stream with no bytes of its own, what is
    // repeated, and what a stream does not have. A structure seen as a type
    // that it never is has no stream to ask.
    let past = "t/x: expr/stream of a structure, other than its size";
    let never = "t/x: expr/cast to a type that is never read there";
    refuses(
        &source.replace("MORE", ", {id: many, type: one, repeat: eos}"),
        &"
        outer.back._io.pos => PAST
        outer.many._io.pos => PAST
        sized._io.foo => PAST
        xs[0]._io.foo => PAST
        loose.as<one>._io.pos => NEVER
        sized.as<one>._io.eof ? 1 : 2 => NEVER
        outer.as<three>.in._io.pos => NEVER
        outer.in.as<one>._io.pos => NEVER
        "
        .replace("PAST", past)
        .replace("NEVER", never),
    );
    // One that is always read at a place of a stream that is told by names,
    // and stays where it is, leaves it there.
    let source = "
meta: {id: t}
seq: [{id: y, type: h}, {id: x, size: y.w._io.pos}]
types:
  h:
    seq: [{id: a, type: one, size: 2}, {id: b, type: one}]
    instances: {c: {pos: 0, type: one, size: 2}, w: {io: $, type: one}}
  one: {seq: [{id: q, type: u1}]}
";
    reads(
        source,
        r#"
        a._io, pos: 0 => 'ABCDE' => {"y":{"a":{"q":65},"b":{"q":67},"c":{"q":65},"w":{"q":65}},"x":"44"}
        c._io, pos: 1 => 'ABCDE' => {"y":{"a":{"q":65},"b":{"q":67},"c":{"q":65},"w":{"q":66}},"x":"44"}
        "#,
    );
    refuses(
        source,
        &"
        a._io => PAST
        a._io, pos: 0, if: a.q == 1 => PAST
        a._io, pos: 0, repeat: expr, repeat-expr: 1 => PAST
        b._io, pos: 0 => PAST
        _root.y.a._io, pos: 0 => PAST
        w._io, pos: 0 => PAST
        # What cannot be said to be there.
        a._io, pos: b => t::h/w: expr/a structure as a value
        a.q, pos: 0 => PAST
        "
        .replace("PAST", past),
    );
}

#[test]
fn where_a_stream_that_is_still_read_stands_is_where_that_of_its_holder_does() {
    // A kid that is as long as what it asks of the structure above it, and a
    // holder that gives a value back.
    let source = "
meta: {id: t}
seq: [{id: sized, size: 2, type: block}, {id: loose, type: holder}, {id: kid, type: kid}, {id: a, size: loose.stood}]
types:
  block: {seq: [{id: foo, type: u1}]}
  holder: {seq: [{id: inner, type: block}], instances: {stood: {value: GIVEN}}}
  kid: {seq: [{id: q, size: $}]}
";
    // The stream of a structure with bytes of its own stays where it is: the
    // kid is told, and so is whoever asks the holder. A structure with none
    // reads from the stream of its holder, which is read on: the kid is told
    // where it stands itself, and what a structure gives back is not told.
    reads(
        &source.replace("GIVEN", "_root.sized._io.pos"),
        r#"
        _parent.sized._io.pos => 'ABCDE' => {"sized":{"foo":65},"loose":{"inner":{"foo":67}},"kid":{"q":"44"},"a":"45"}
        _parent.loose._io.pos => 'ABCDEFG' => {"sized":{"foo":65},"loose":{"inner":{"foo":67}},"kid":{"q":"444546"},"a":"47"}
        "#,
    );
    refuses(
        &source.replace("GIVEN", "inner._io.pos"),
        "1 => t::holder: expr/place in a stream that is still read, asked from another structure",
    );
    // Of one type of a choice, in bytes of its own: where its sequence ended
    // when it is of that type, and no match when it is of the other. With no
    // bytes of its own, that is where the stream it was read from stands by
    // now.
    let choice = "type: {switch-on: kind, cases: {1: one, 2: two}}";
    let source = format!(
        "
meta: {{id: t}}
seq: [{{id: kind, type: u1}}, {{id: body, {choice}}}, {{id: sized, size: 2, {choice}}}, {{id: wrap, size: 2, type: wrap}}, {{id: x, size: '$'}}]
types:
  one: {{seq: [{{id: a, type: u1}}]}}
  two: {{seq: [{{id: b, type: u1}}]}}
  wrap: {{seq: [{{id: kind, type: u1}}, {{id: body, {choice}}}]}}
"
    );
    reads(
        &source,
        r#"
        sized.as<one>._io.pos => 01 'ABC' 01 'DE' => {"kind":1,"body":{"a":65},"sized":{"a":66},"wrap":{"kind":1,"body":{"a":68}},"x":"45"}
        => 02 'ABC' 01 'DE' => no match
        body.as<one>._io.pos - 5 => 01 'ABC' 01 'DE' => {"kind":1,"body":{"a":65},"sized":{"a":66},"wrap":{"kind":1,"body":{"a":68}},"x":"45"}
        => 02 'ABC' 01 'DE' => no match
        wrap.body.as<one>._io.eof ? 1 : 2 => 01 'ABC' 01 'DE' => {"kind":1,"body":{"a":65},"sized":{"a":66},"wrap":{"kind":1,"body":{"a":68}},"x":"45"}
        => 01 'ABC' 02 'DE' => no match
        "#,
    );
    // An element does not say it.
    let of_many = format!("{{id: body, {choice}, repeat: expr, repeat-expr: 1}}");
    refuses(
        &source.replacen(&format!("{{id: body, {choice}}}"), &of_many, 1),
        "body[0].as<one>._io.pos => t/x: expr/stream of one type of a choice, with no bytes of its own",
    );
}
