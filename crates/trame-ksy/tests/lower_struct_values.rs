//! Structures, streams and arrays that a type is handed as parameters, and
//! where the stream of a structure stands once the structure is read. The
//! plans are run on bytes by the reference engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_KEPT, MAX_NAMES, Unsupported, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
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

/// What a description finds in these bytes, once nothing of it is left
/// unread: the data, then each instance left out; `no match` when the
/// bytes do not match.
fn read(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new());
    let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
        return "no match".into();
    };
    let mut out = json(&lowered, &parsed, input).unwrap();
    for left in lowered.left_out(&parsed) {
        out.push_str(&format!("; {left}"));
    }
    out
}

/// A head, and a body that is handed it: the body is as the head says.
const HANDED: &str = "
meta:
  id: t
seq:
  - id: head
    type: head
  - id: body
    type: body(head)
types:
  head:
    seq:
      - id: len
        type: u1
      - id: kind
        type: u1
        enum: kind
      - id: name
        type: str
        size: 2
        encoding: ASCII
    instances:
      double:
        value: len * 2
  body:
    params:
      - id: h
        type: head
    seq:
      - id: a
        size: h.len
      - id: b
        size: h.double
        if: h.kind == kind::long
      - id: c
        type: u1
        if: h.name == \"ab\"
      - id: d
        type: u1
        if: h.kind.to_i == 7
enums:
  kind:
    1: short
    2: long
    7: odd
";

#[test]
fn a_type_asks_a_structure_it_is_handed_for_its_fields_and_instances() {
    // A field, a computed instance, an enum, a string.
    assert_eq!(
        read(HANDED, b"\x02\x02abxy1234cd"),
        r#"{"head":{"len":2,"kind":{"name":"long","value":2},"name":"ab"},"body":{"a":"7879","b":"31323334","c":99}}"#
    );
    assert_eq!(
        read(HANDED, b"\x01\x01abxc"),
        r#"{"head":{"len":1,"kind":{"name":"short","value":1},"name":"ab"},"body":{"a":"78","c":99}}"#
    );
    assert_eq!(
        read(HANDED, b"\x03\x07zzxyzd"),
        r#"{"head":{"len":3,"kind":{"name":"odd","value":7},"name":"zz"},"body":{"a":"78797a","d":100}}"#
    );
    // The body is as long as the head says, no more.
    assert_eq!(read(HANDED, b"\x03\x01zzxy"), "no match");
}

#[test]
fn a_handed_structure_costs_its_rule_a_slot_and_one_for_each_number_asked() {
    let lowered = lowered(HANDED);
    let rule = |name: &str| {
        let mut rules = lowered.plan.rules.iter();
        rules.find(|rule| rule.name == name).unwrap()
    };
    // The slot of the parameter holds nothing. After it: `h.len`,
    // `h.double`, `h.kind`, which of the strings `h.name` is, and
    // `h.kind.to_i`.
    let body = rule("t::body");
    assert_eq!((body.params, body.slots), (6, 6));
    // The head is handed nothing, and gives back what is asked: its
    // `kind` once.
    let head = rule("t::head");
    assert_eq!((head.params, head.gives.len()), (0, 4));
    // A structure that is handed and asked for nothing costs the slot
    // of its parameter.
    let unused = HANDED.replace("size: h.len", "size: 1");
    let unused = unused.replace("size: h.double", "size: 1");
    let unused = unused.replace("if: h.kind == kind::long", "if: true");
    let unused = unused.replace("if: h.name == \"ab\"", "if: true");
    let unused = unused.replace("if: h.kind.to_i == 7", "if: true");
    let lowered = lower(&library(&unused)).unwrap();
    let mut rules = lowered.plan.rules.iter();
    let body = rules.find(|rule| rule.name == "t::body").unwrap();
    assert_eq!((body.params, body.slots), (1, 1));
}

/// A type that is handed any structure, sees it as a head, and hands it on
/// with one of its members to a third type.
const HANDED_ON: &str = "
meta:
  id: t
seq:
  - id: head
    size: 4
    type: head
  - id: mid
    type: mid(head)
types:
  head:
    seq:
      - id: len
        type: u1
      - id: inner
        type: inner
  inner:
    seq:
      - id: n
        type: u1
  other:
    seq:
      - id: bar
        type: u1
  mid:
    params:
      - id: h
        type: struct
    seq:
      - id: x
        size: h.as<head>.len
      - id: last
        type: last(h.as<head>.inner, h)
  last:
    params:
      - id: i
        type: inner
      - id: h
        type: head
    seq:
      - id: y
        size: i.n
      - id: z
        size: h._io.size
      - id: w
        size: h.inner.n
";

#[test]
fn a_structure_of_any_type_is_seen_as_the_type_it_is_and_handed_on() {
    // `x` is as long as the head says, `y` and `w` as its inner structure
    // says, `z` as the four bytes of the head.
    assert_eq!(
        read(HANDED_ON, b"\x01\x02\xff\xffabcwxyzpq"),
        r#"{"head":{"len":1,"inner":{"n":2}},"mid":{"x":"61","last":{"y":"6263","z":"7778797a","w":"7071"}}}"#
    );
    assert_eq!(
        read(HANDED_ON, b"\x00\x01\xff\xffbwxyzp"),
        r#"{"head":{"len":0,"inner":{"n":1}},"mid":{"x":"","last":{"y":"62","z":"7778797a","w":"70"}}}"#
    );
    // Seen as a type that nothing hands it as.
    let never = HANDED_ON.replace("h.as<head>.len", "h.as<other>.bar");
    assert_eq!(
        refused(&never),
        ["t/mid: expr/cast to a type that is never read there"]
    );
}

#[test]
fn a_structure_above_is_handed() {
    let source = "
meta:
  id: t
seq:
  - id: len
    type: u1
  - id: mid
    type: mid
types:
  mid:
    seq:
      - id: n
        type: u1
      - id: up
        type: kid(_parent)
      - id: top
        type: kid(_root)
      - id: both
        type: two(_parent, _root)
  kid:
    params:
      - id: p
        type: t
    seq:
      - id: x
        size: p.len
  two:
    params:
      - id: p
        type: t
      - id: q
        type: t
    seq:
      - id: x
        size: p.len + q.mid.n
";
    assert_eq!(
        read(source, b"\x02\x01abcdefg"),
        r#"{"len":2,"mid":{"n":1,"up":{"x":"6162"},"top":{"x":"6364"},"both":{"x":"656667"}}}"#
    );
}

/// An array of heads, handed one element to each body, then whole.
fn arrays(pair: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: count
    type: u1
  - id: heads
    type: head
    repeat: expr
    repeat-expr: count
  - id: bodies
    type: body(heads[_index])
    repeat: expr
    repeat-expr: count
  - id: pair
    type: \"pair({pair})\"
types:
  head:
    seq:
      - id: len
        type: u1
  body:
    params:
      - id: h
        type: head
    seq:
      - id: a
        size: h.len
  pair:
    params:
      - id: hs
        type: head[]
    seq:
      - id: n
        size: hs.size
      - id: f
        size: hs[0].len
      - id: l
        size: hs.last.len
      - id: g
        size: hs[1].len + hs.first.len
"
    )
}

#[test]
fn an_element_of_an_array_is_handed_and_an_array_whole() {
    // Each body is as long as the head at its place says. Of the array:
    // its size, its elements at places written out, its first and last.
    assert_eq!(
        read(&arrays("heads"), b"\x02\x01\x03abcdzz12229QQQ"),
        r#"{"count":2,"heads":[{"len":1},{"len":3}],"bodies":[{"a":"61"},{"a":"626364"}],"pair":{"n":"7a7a","f":"31","l":"323232","g":"39515151"}}"#
    );
    // An element that the array does not have.
    assert_eq!(read(&arrays("heads"), b"\x01\x01azz1229QQQ"), "no match");
}

#[test]
fn a_list_written_out_is_handed_as_what_is_written_there() {
    // The heads the other way round: the first of the list is the second
    // head.
    assert_eq!(
        read(
            &arrays("[heads[1], heads[0]]"),
            b"\x02\x01\x03abcdzz1112QQQQ"
        ),
        r#"{"count":2,"heads":[{"len":1},{"len":3}],"bodies":[{"a":"61"},{"a":"626364"}],"pair":{"n":"7a7a","f":"313131","l":"32","g":"51515151"}}"#
    );
    // A list of one has no second element, and an empty list no first
    // and no last either: no match where one is looked for.
    for list in ["[heads[0]]", "[]"] {
        assert_eq!(refused(&arrays(list)), ["lowered"], "{list}");
        let found = read(&arrays(list), b"\x02\x01\x03abcdzz1112QQQQ");
        assert_eq!(found, "no match", "{list}");
    }
}

#[test]
fn an_element_of_a_handed_array_is_taken_where_its_place_is_known() {
    // The array is known where it is handed, and so is a number of the
    // structure above.
    let source = arrays("heads").replace("hs[0].len", "hs[_root.count - 1].len");
    assert_eq!(
        read(&source, b"\x02\x01\x03abcdzz11122229QQQ"),
        r#"{"count":2,"heads":[{"len":1},{"len":3}],"bodies":[{"a":"61"},{"a":"626364"}],"pair":{"n":"7a7a","f":"313131","l":"323232","g":"32395151"}}"#
    );
    // What the type reads itself is not, and how many heads there are only
    // a field says.
    let source = arrays("heads").replace("hs[0].len", "hs[n[0]].len");
    assert_eq!(refused(&source), ["t::pair/f: expr/element of a parameter"]);
    // Of a list that is written out, each element is handed.
    let source = arrays("[heads[1], heads[0]]").replace("hs[0].len", "hs[n[0]].len");
    assert_eq!(
        read(&source, b"\x02\x01\x03abcd\0z1112QQQQ"),
        r#"{"count":2,"heads":[{"len":1},{"len":3}],"bodies":[{"a":"61"},{"a":"626364"}],"pair":{"n":"007a","f":"313131","l":"32","g":"51515151"}}"#
    );
}

#[test]
fn one_of_two_structures_is_handed_by_a_condition_and_named_from_outside() {
    let source = "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: sized
    size: 2
    type: block
  - id: loose
    type: block
  - id: one
    type: 'taker(n == 1 ? sized : loose)'
  - id: a
    size: one.p.foo - 0x40
types:
  block:
    seq:
      - id: foo
        type: u1
  taker:
    params:
      - id: p
        type: block
    seq:
      - id: q
        size: p.foo - 0x40
";
    // `q` is as long as the structure that was handed says, and so is
    // `a`, which asks the taker for its parameter.
    assert_eq!(
        read(source, b"\x01ABCDEFGHIJ"),
        r#"{"n":1,"sized":{"foo":65},"loose":{"foo":67},"one":{"q":"44"},"a":"45"}"#
    );
    assert_eq!(
        read(source, b"\x02ABCDEFGHIJ"),
        r#"{"n":2,"sized":{"foo":65},"loose":{"foo":67},"one":{"q":"444546"},"a":"474849"}"#
    );
}

/// A head that gives a quotient, and a body that is handed the head.
fn divided(size: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: head
    type: head
  - id: body
    type: body(head)
types:
  head:
    seq:
      - id: n
        type: u1
      - id: len
        type: u1
        if: n == 9
    instances:
      share:
        value: 8 / n
  body:
    params:
      - id: h
        type: head
    seq:
      - id: flag
        type: u1
      - id: x
        size: '{size}'
"
    )
}

#[test]
fn what_a_handed_structure_cannot_give_fails_only_where_it_is_used() {
    let source = divided("flag == 0 ? 1 : h.share");
    assert_eq!(
        read(&source, b"\x02\x01abcd"),
        r#"{"head":{"n":2},"body":{"flag":1,"x":"61626364"}}"#
    );
    // By zero, and not asked for.
    assert_eq!(
        read(&source, b"\x00\x00a"),
        r#"{"head":{"n":0},"body":{"flag":0,"x":"61"}}"#
    );
    // By zero, and asked for: Kaitai stops there.
    assert_eq!(read(&source, b"\x00\x01abcdefgh"), "no match");
    // A field that was not read is 0 where it is named, as anywhere.
    let absent = divided("h.len");
    assert_eq!(
        read(&absent, b"\x02\x07ab"),
        r#"{"head":{"n":2},"body":{"flag":7,"x":""}}"#
    );
    assert_eq!(
        read(&absent, b"\x09\x02\x07ab"),
        r#"{"head":{"n":9,"len":2},"body":{"flag":7,"x":"6162"}}"#
    );
}

/// A taker with one parameter of a type, handed an argument, whose only
/// field is of a size.
fn taker(ty: &str, arg: &str, size: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: sized
    size: 2
    type: block
  - id: loose
    type: block
  - id: xs
    size: 1
    type: block
    repeat: expr
    repeat-expr: 2
  - id: one
    type: \"taker({arg})\"
instances:
  alias:
    value: _io
  top:
    value: _root
  done:
    value: sized._io
types:
  block:
    seq:
      - id: foo
        type: u1
  taker:
    params:
      - id: p
        type: {ty}
    seq:
      - id: q
        size: '{size}'
"
    )
}

#[test]
fn a_structure_that_is_handed_is_no_number() {
    // Asked for itself, where a number is wanted.
    assert_eq!(
        refused(&taker("block", "sized", "p")),
        ["t::taker/q: expr/parameter that is not an integer"]
    );
    // Handed where a number is wanted.
    assert_eq!(
        refused(&taker("u1", "sized", "p")),
        ["t/one: expr/a structure as a value"]
    );
    // Nor where a value of any type is.
    assert_eq!(
        refused(&taker("any", "sized", "p")),
        ["t::taker/q: expr/parameter that is not an integer"]
    );
}

/// A taker that is handed the stream of a block of four bytes, the stream
/// it is itself read from, and the block.
const STREAMS: &str = "
meta:
  id: t
seq:
  - id: lead
    type: u1
  - id: first
    size: 4
    type: block
  - id: one
    type: taker(first._io, _io, first)
types:
  block:
    seq:
      - id: foo
        type: u1
  taker:
    params:
      - id: s
        type: io
      - id: all
        type: io
      - id: b
        type: block
    seq:
      - id: buf
        size: s.size
      - id: n
        size: all.size - 12
    instances:
      far:
        io: s
        pos: 2
        type: u1
      whole:
        io: all
        pos: 1
        type: u1
      through:
        io: b._io
        pos: 3
        type: u1
      either:
        io: '_root.lead == 9 ? all : s'
        pos: 0
        type: u1
";

#[test]
fn a_type_is_handed_a_stream_and_reads_in_it() {
    // `buf` is as long as the stream of the block, and `n` as the file
    // less 12. `far` and `through` are read in the block, `whole` and
    // `either` in the file.
    assert_eq!(
        read(STREAMS, b"\x09ABCDwxyz12tail"),
        r#"{"lead":9,"first":{"foo":65},"one":{"buf":"7778797a","n":"313274","far":67,"whole":65,"through":68,"either":9}}"#
    );
    // A stream is where it starts and how long it is: the same taker
    // handed the stream of the file in place of that of the block.
    let source = STREAMS.replace("taker(first._io, _io, first)", "taker(_io, _io, first)");
    let source = source.replace("size: s.size", "size: s.size - 11");
    assert_eq!(
        read(&source, b"\x09ABCDwxyz12tail"),
        r#"{"lead":9,"first":{"foo":65},"one":{"buf":"7778797a","n":"313274","far":66,"whole":65,"through":68,"either":9}}"#
    );
}

#[test]
fn where_a_stream_that_is_still_read_stands_is_not_told_to_the_type_handed_it() {
    // A stream that the one who hands it still reads, or that the taker
    // reads itself: where it stands when the taker asks is not known
    // where it is handed.
    let moving = "expr/place in a stream that is still read, asked from another structure";
    let cases = [
        ("_io", "p.pos"),
        ("_io", "p.eof ? 1 : 0"),
        ("_io", "p.eof.to_i"),
        ("_root._io", "p.pos"),
        // Under another name.
        ("alias", "p.pos"),
        ("top._io", "p.pos"),
        // Where it stood when the taker was read is not where it stands
        // when the taker asks.
        ("_io", "_parent._io.pos + p.pos"),
    ];
    for (arg, size) in cases {
        let found = refused(&taker("io", arg, size));
        assert_eq!(found, [format!("t/one: {moving}")], "{arg}: {size}");
    }
    // Its size does not move.
    assert_eq!(
        read(&taker("io", "loose._io", "p.size - 8"), b"\x01ABCDEFGH"),
        r#"{"n":1,"sized":{"foo":65},"loose":{"foo":67},"xs":[{"foo":68},{"foo":69}],"one":{"q":"46"}}"#
    );
}

#[test]
fn the_stream_of_a_structure_above_is_still_read_where_it_is_handed() {
    let source = |arg: &str, size: &str| {
        format!(
            "
meta:
  id: t
seq:
  - id: mid
    type: mid
types:
  mid:
    seq:
      - id: lead
        type: u1
      - id: one
        type: taker({arg})
  taker:
    params:
      - id: p
        type: io
    seq:
      - id: q
        size: {size}
"
        )
    };
    let moving = "expr/place in a stream that is still read, asked from another structure";
    for arg in ["_io", "_parent._io", "_root._io"] {
        // How long it is does not change: the five bytes of the file.
        assert_eq!(
            read(&source(arg, "p.size - 3"), b"\x07abcd"),
            r#"{"mid":{"lead":7,"one":{"q":"6162"}}}"#,
            "{arg}"
        );
        assert_eq!(
            refused(&source(arg, "p.pos")),
            [format!("t::mid/one: {moving}")],
            "{arg}"
        );
    }
}

/// A type that walks a list: it hands itself the next node of the one it
/// was handed.
const WALK: &str = "
meta:
  id: t
seq:
  - id: first
    type: node
  - id: walk
    type: walk(first)
types:
  node:
    seq:
      - id: len
        type: u1
      - id: next
        type: node
        if: len != 0
  walk:
    params:
      - id: p
        type: node
    seq:
      - id: x
        size: p.len
      - id: more
        type: walk(p.next)
        if: p.len != 0
";

/// Structures one inside another, `depth` deep, and a taker that asks
/// the first for the number in the last: through `depth + 1` names.
fn nested(depth: usize) -> String {
    let mut source = format!(
        "
meta:
  id: t
seq:
  - id: first
    type: n0
  - id: take
    type: take(first)
types:
  take:
    params:
      - id: p
        type: n0
    seq:
      - id: x
        size: p{}.v
",
        ".d".repeat(depth)
    );
    for level in 0..depth {
        let next = level + 1;
        source.push_str(&format!(
            "  n{level}:\n    seq:\n      - id: d\n        type: n{next}\n"
        ));
    }
    source.push_str(&format!(
        "  n{depth}:\n    seq:\n      - id: v\n        type: u1\n"
    ));
    source
}

#[test]
fn a_member_of_a_parameter_is_asked_through_a_bounded_number_of_names() {
    let long = format!("expr/member of a parameter, through more than {MAX_NAMES} names");
    // One name more each time everything is written: it ends, refused.
    assert_eq!(
        refused(WALK),
        [
            format!("t::walk: type/more than {MAX_KEPT} values kept"),
            format!("t::walk/more: {long}"),
        ]
    );
    // As many names as the bound is read, and one more is refused.
    assert_eq!(
        read(&nested(MAX_NAMES - 1), b"\x02ab"),
        format!(
            r#"{{"first":{}{{"v":2}}{},"take":{{"x":"6162"}}}}"#,
            r#"{"d":"#.repeat(MAX_NAMES - 1),
            "}".repeat(MAX_NAMES - 1)
        )
    );
    assert_eq!(refused(&nested(MAX_NAMES)), [format!("t::take/x: {long}")]);
}

#[test]
fn a_structure_is_handed_on_through_many_types() {
    // Twenty types, each handing on to the next what it was handed: the
    // last asks, and the first is where the answer is.
    let mut source = String::from(
        "
meta:
  id: t
seq:
  - id: head
    type: head
  - id: t0
    type: t0(head)
types:
  head:
    seq:
      - id: len
        type: u1
",
    );
    for level in 0..20 {
        let next = level + 1;
        source.push_str(&format!(
            "  t{level}:\n    params:\n      - id: h\n        type: head\n    seq:\n      - id: k\n        type: t{next}(h)\n"
        ));
    }
    source.push_str(
        "  t20:\n    params:\n      - id: h\n        type: head\n    seq:\n      - id: x\n        size: h.len\n",
    );
    let found = read(&source, b"\x03abcd");
    assert_eq!(
        found,
        format!(
            r#"{{"head":{{"len":3}},"t0":{}{{"x":"616263"}}{}}}"#,
            r#"{"k":"#.repeat(20),
            "}".repeat(20)
        )
    );
}

// Where the stream of a structure stands.

#[test]
fn where_a_handed_stream_stands_is_told_once_nothing_reads_it() {
    // The block read one byte of its two, and stays there. The same of a
    // structure that is handed, and of a computed instance that stands
    // for the stream.
    for (ty, arg, size) in [
        ("io", "sized._io", "p.pos + (p.eof ? 2 : 0)"),
        ("block", "sized", "p._io.pos + (p._io.eof ? 2 : 0)"),
        ("io", "done", "p.pos + (p.eof ? 2 : 0)"),
    ] {
        assert_eq!(
            read(&taker(ty, arg, size), b"\x01ABCDEFGH"),
            r#"{"n":1,"sized":{"foo":65},"loose":{"foo":67},"xs":[{"foo":68},{"foo":69}],"one":{"q":"46"}}"#,
            "{arg}"
        );
    }
    let moving = "expr/place in a stream that is still read, asked from another structure";
    let cases = [
        // One of two streams, when either is still read.
        ("io", "n == 1 ? sized._io : _io", "p.pos"),
        ("io", "(n == 1 ? sized : top)._io", "p.eof ? 1 : 0"),
        // The block reads from the stream of the one that holds it.
        ("io", "loose._io", "p.pos"),
        ("block", "loose", "p._io.pos"),
    ];
    for (ty, arg, size) in cases {
        let found = refused(&taker(ty, arg, size));
        assert_eq!(found, [format!("t/one: {moving}")], "{arg}: {size}");
    }
}

/// Structures with bytes of their own and without, and a field as long as
/// where the stream of one of them stands.
fn standing(size: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: sized
    size: 5
    type: three
  - id: full
    size: 3
    type: three
  - id: loose
    type: three
  - id: outer
    size: 6
    type: outer
  - id: xs
    size: 3
    type: three
    repeat: expr
    repeat-expr: 1
  - id: a
    size: '{size}'
instances:
  again:
    pos: 0
    type: three
  same:
    value: sized
  also:
    value: loose
types:
  three:
    seq:
      - id: x
        size: 3
  outer:
    seq:
      - id: in
        type: three
      - id: own
        size: 2
        type: one
    instances:
      back:
        io: _root._io
        pos: 0
        type: one
  one:
    seq:
      - id: y
        type: u1
"
    )
}

/// The bytes that [`standing`] reads, and what it finds before `a`.
const STOOD: &[u8] = b"AAAxxBBBCCCDDDEEzFFFabcdefghijklmnopqrstuvwxyz";
const BEFORE: &str = r#"{"sized":{"x":"414141"},"full":{"x":"424242"},"loose":{"x":"434343"},"outer":{"in":{"x":"444444"},"own":{"y":69},"back":{"y":65}},"xs":[{"x":"464646"}],"a":"#;

/// What `a` holds when it is of a size, and the instance after it.
fn stood(size: &str) -> String {
    let found = read(&standing(size), STOOD);
    let after = found.strip_prefix(BEFORE).unwrap_or(&found);
    let after = after.strip_suffix(r#","again":{"x":"414141"}}"#);
    after.unwrap_or(&found).to_string()
}

#[test]
fn the_stream_of_a_structure_with_bytes_of_its_own_stays_where_its_sequence_ended() {
    // Three bytes read of five: not the end. Three of three: the end.
    assert_eq!(stood("sized._io.pos"), r#""616263""#);
    assert_eq!(stood("sized._io.eof ? 1 : 2"), r#""6162""#);
    assert_eq!(stood("full._io.pos"), r#""616263""#);
    assert_eq!(stood("full._io.eof ? 1 : 2"), r#""61""#);
    assert_eq!(stood("sized._io.eof.to_i + full._io.eof.to_i"), r#""61""#);
    // Seen as its type, and under the name of a computed instance.
    assert_eq!(stood("sized.as<three>._io.pos"), r#""616263""#);
    assert_eq!(stood("same._io.pos"), r#""616263""#);
    // A structure inside another, with bytes of its own.
    assert_eq!(stood("outer.own._io.pos"), r#""61""#);
    assert_eq!(stood("outer.own._io.eof ? 1 : 2"), r#""6162""#);
}

#[test]
fn the_stream_of_a_structure_with_no_bytes_of_its_own_is_that_of_its_holder() {
    // The file, which stands at 20 where `a` is read.
    assert_eq!(stood("loose._io.pos - 18"), r#""6162""#);
    assert_eq!(stood("loose.as<three>._io.pos - 18"), r#""6162""#);
    assert_eq!(stood("loose._io.eof ? 1 : 2"), r#""6162""#);
    assert_eq!(stood("also._io.pos - 18"), r#""6162""#);
    // An instance read in the stream of its type.
    assert_eq!(stood("again._io.pos - 17"), r#""616263""#);
    // The six bytes of the structure around it, which read five.
    assert_eq!(stood("outer.in._io.pos"), r#""6162636465""#);
    assert_eq!(stood("outer.in.as<three>._io.pos"), r#""6162636465""#);
    assert_eq!(stood("outer.in._io.eof ? 1 : 2"), r#""6162""#);
    assert_eq!(stood("outer._io.pos"), r#""6162636465""#);
}

#[test]
fn the_stream_of_an_element_is_asked_as_that_of_a_structure() {
    // Three bytes read of three.
    assert_eq!(stood("xs[0]._io.pos"), r#""616263""#);
    assert_eq!(stood("xs.last._io.eof ? 1 : 2"), r#""61""#);
}

#[test]
fn where_a_stream_stands_is_refused_where_nothing_tells_it() {
    let past = "t/a: expr/stream of a structure, other than its size";
    // An instance read in another stream with no bytes of its own, and what
    // a stream does not have.
    for size in ["outer.back._io.pos", "sized._io.foo", "xs[0]._io.foo"] {
        assert_eq!(refused(&standing(size)), [past], "{size}");
    }
    // What is repeated has no one stream.
    let many = "      - id: many\n        type: one\n        repeat: eos\n    instances:\n";
    let repeated = standing("outer.many._io.pos").replace("    instances:\n", many);
    assert_eq!(refused(&repeated), [past]);
    // A structure seen as a type that it never is has no stream to ask.
    let never = "t/a: expr/cast to a type that is never read there";
    for size in [
        "loose.as<one>._io.pos",
        "sized.as<one>._io.eof ? 1 : 2",
        "outer.as<three>.in._io.pos",
        "outer.in.as<one>._io.pos",
    ] {
        assert_eq!(refused(&standing(size)), [never], "{size}");
    }
}

/// A structure with bytes of its own and one without, a kid that is as
/// long as what it asks of the structure above it, and a holder that
/// gives a value back.
fn above(asked: &str, given: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: sized
    size: 2
    type: block
  - id: loose
    type: holder
  - id: kid
    type: kid
  - id: a
    size: loose.stood
types:
  block:
    seq:
      - id: foo
        type: u1
  holder:
    seq:
      - id: inner
        type: block
    instances:
      stood:
        value: {given}
  kid:
    seq:
      - id: q
        size: {asked}
"
    )
}

#[test]
fn where_a_stream_that_is_still_read_stands_is_not_told_to_another_structure() {
    // The stream of a structure with bytes of its own stays where it is:
    // the kid is told, and so is whoever asks the holder.
    assert_eq!(
        read(
            &above("_parent.sized._io.pos", "_root.sized._io.pos"),
            b"ABCDE"
        ),
        r#"{"sized":{"foo":65},"loose":{"inner":{"foo":67}},"kid":{"q":"44"},"a":"45"}"#
    );
    // A structure with no bytes of its own reads from the stream of its
    // holder, which is read on: neither a structure below nor one above
    // is told where it stands.
    let moving = "expr/place in a stream that is still read, asked from another structure";
    assert_eq!(
        refused(&above("_parent.loose._io.pos", "1")),
        [format!("t/kid: {moving}")]
    );
    assert_eq!(
        refused(&above("1", "inner._io.pos")),
        [format!("t::holder: {moving}")]
    );
}

/// A choice of two types read from the stream of its holder, the same in
/// two bytes of its own, the same inside a structure, and a field as long
/// as where the stream of one of them stands.
fn chosen(size: &str) -> String {
    let choice = "
      switch-on: kind
      cases:
        1: one
        2: two";
    let inner = choice.replace("\n      ", "\n          ");
    format!(
        "
meta:
  id: t
seq:
  - id: kind
    type: u1
  - id: body
    type:{choice}
  - id: sized
    size: 2
    type:{choice}
  - id: wrap
    size: 2
    type: wrap
  - id: x
    size: '{size}'
types:
  one:
    seq:
      - id: a
        type: u1
  two:
    seq:
      - id: b
        type: u1
  wrap:
    seq:
      - id: kind
        type: u1
      - id: body
        type:{inner}
"
    )
}

#[test]
fn the_stream_of_one_type_of_a_choice_is_told_where_that_type_was_read() {
    // In bytes of its own: where its sequence ended when it is of that
    // type, and no match when it is of the other.
    let own = chosen("sized.as<one>._io.pos");
    assert_eq!(
        read(&own, b"\x01ABC\x01DE"),
        r#"{"kind":1,"body":{"a":65},"sized":{"a":66},"wrap":{"kind":1,"body":{"a":68}},"x":"45"}"#
    );
    assert_eq!(read(&own, b"\x02ABC\x01DE"), "no match");
    // With no bytes of its own, nothing that it gives back says which
    // type it was read as.
    let choice = "expr/stream of one type of a choice, with no bytes of its own";
    for size in ["body.as<one>._io.pos", "wrap.body.as<one>._io.eof ? 1 : 2"] {
        assert_eq!(refused(&chosen(size)), [format!("t/x: {choice}")], "{size}");
    }
}
