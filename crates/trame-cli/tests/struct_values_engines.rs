//! Structures, streams and arrays that a type is handed as parameters, and
//! where the stream of a structure stands, read by every engine: the
//! library gives the same data on the same bytes, whichever ran.
//!
//! The descriptions and the bytes of Kaitai's test suite are read from its
//! submodule when it is there. The other descriptions are written for this
//! file, and some of them read the bytes of the suite.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use trame_cli::{Engine, Parser};
use trame_core::model::Library;
use trame_ksy::import::import;

const TRAME: &str = env!("CARGO_BIN_EXE_trame");

/// The parsers of a description, one for each engine.
fn parsers(source: &str) -> [Parser; 3] {
    let library = Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    };
    Engine::ALL
        .map(|engine| Parser::new(&library, engine).unwrap_or_else(|error| panic!("{error}")))
}

/// The data of these bytes, which every engine gives: nothing when they do
/// not match.
fn agreed(parsers: &[Parser; 3], input: &[u8]) -> Option<String> {
    let [first, others @ ..] = parsers
        .each_ref()
        .map(|parser| parser.parse(input).unwrap());
    for (other, engine) in others.iter().zip(&Engine::ALL[1..]) {
        assert_eq!(*other, first, "{engine:?} on {input:?}");
    }
    first.map(|(_, data)| data)
}

/// The data of these bytes under a description, which every engine gives.
fn read(source: &str, input: &[u8]) -> Option<String> {
    agreed(&parsers(source), input)
}

/// Kaitai's own suite, when its submodule is there.
fn kaitai() -> Option<PathBuf> {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    if !suite.join("formats").is_dir() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return None;
    }
    Some(suite)
}

/// The data of a file of the suite read with one of its descriptions,
/// which every engine gives.
fn of_the_suite(suite: &Path, description: &str, file: &str) -> String {
    let description = suite.join("formats").join(description);
    let input = fs::read(suite.join("src").join(file)).unwrap();
    let parsers = Engine::ALL.map(|engine| {
        let dirs = [suite.join("formats")];
        Parser::load_from(&description, &dirs, engine).unwrap_or_else(|error| panic!("{error}"))
    });
    for parser in &parsers {
        assert_eq!(parser.unread(), Vec::<String>::new(), "{description:?}");
    }
    agreed(&parsers, &input).expect("the file is what its description says")
}

#[test]
fn every_engine_reads_the_files_of_the_suite_that_hand_structures_and_streams() {
    let Some(suite) = kaitai() else { return };
    let cases = [
        // A structure of any type, handed on to a third.
        (
            "params_pass_struct.ksy",
            "enum_negative.bin",
            r#"{"first":{"foo":255},"one":{"bar":{"qux":1}}}"#,
        ),
        // As many bytes as a field of the structure says.
        (
            "params_pass_usertype.ksy",
            "position_in_seq.bin",
            r#"{"first":{"foo":1},"one":{"buf":"02"}}"#,
        ),
        // As many bytes as the stream has.
        (
            "params_pass_io.ksy",
            "enum_negative.bin",
            r#"{"first":{"foo":255},"one":{"buf":"01"}}"#,
        ),
        // The same of the first stream of a list written out.
        (
            "params_pass_array_io.ksy",
            "enum_negative.bin",
            r#"{"first":{"foo":255},"one":{"buf":"01"}}"#,
        ),
        // As many bytes as each of two elements of an array says.
        (
            "params_pass_array_usertype.ksy",
            "position_to_end.bin",
            r#"{"blocks":[{"foo":1},{"foo":2}],"pass_blocks":{"one":"03","two":"0405"}}"#,
        ),
        // A structure of another description, seen as its type.
        (
            "imports_cast_to_imported.ksy",
            "process_xor_4.bin",
            r#"{"hw":{"one":236},"two":{"hw_one":236}}"#,
        ),
        (
            "imports_cast_to_imported2.ksy",
            "process_xor_4.bin",
            r#"{"hw":{"one":236},"two":{"hw":{"path":"hw"}}}"#,
        ),
        (
            "imports_params_def_usertype_imported.ksy",
            "process_xor_4.bin",
            r#"{"hw":{"one":236},"two":{"hw_one":236}}"#,
        ),
        // The first structure, handed to an instance of it.
        (
            "enum_to_i_class_border_1.ksy",
            "enum_0.bin",
            concat!(
                r#"{"pet_1":{"name":"cat","value":7},"pet_2":{"name":"chicken","value":12},"#,
                r#""some_dog":{"name":"dog","value":4},"checker":{"is_dog":true}}"#
            ),
        ),
    ];
    for (description, file, expected) in cases {
        assert_eq!(
            of_the_suite(&suite, description, file),
            expected,
            "{description}"
        );
    }
}

#[test]
fn the_command_prints_what_a_type_reads_of_a_stream_it_is_handed() {
    let Some(suite) = kaitai() else { return };
    let description = suite.join("formats/params_pass_io.ksy");
    let file = suite.join("src/enum_negative.bin");
    let run = |engine: &str| {
        let output = Command::new(TRAME)
            .args(["parse", "--engine", engine])
            .args([&description, &file])
            .output()
            .unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stdout).unwrap(),
        )
    };
    let expected = (
        Some(0),
        "{\"first\":{\"foo\":255},\"one\":{\"buf\":\"01\"}}\n".to_string(),
    );
    for engine in ["reference", "compiled", "tiered"] {
        assert_eq!(run(engine), expected, "{engine}");
    }
}

/// A first structure, and a checker that is handed it, a structure of any
/// type that is seen as the first, and its stream: the shapes of the
/// suite, with what the suite asks of them as the size of a field.
const ASKED: &str = "
meta:
  id: t
seq:
  - id: first
    size: 1
    type: block
  - id: one
    type: struct_type(first)
  - id: streams
    type: io_type(first._io, [first._io])
  - id: a
    size: one.foo.as<block>.foo - 0xfd
  - id: b
    size: one.bar.foo.as<block>.foo - 0xfe
types:
  block:
    seq:
      - id: foo
        type: u1
  struct_type:
    params:
      - id: foo
        type: struct
    seq:
      - id: bar
        type: baz(foo)
  baz:
    params:
      - id: foo
        type: struct
    seq:
      - id: qux
        size: foo.as<block>.foo - 0xff
  io_type:
    params:
      - id: one
        type: io
      - id: all
        type: io[]
    seq:
      - id: buf
        size: one.size + all[0].size - 2
    instances:
      back:
        io: one
        pos: 0
        type: u1
";

#[test]
fn every_engine_gives_what_the_suite_asks_of_a_handed_structure() {
    let Some(suite) = kaitai() else { return };
    // The byte of the first structure is 255: `a` is two bytes and `b`
    // one, were there any left. The stream of the first structure is one
    // byte long, and holds 255.
    let negative = fs::read(suite.join("src/enum_negative.bin")).unwrap();
    assert_eq!(read(ASKED, &negative), None);
    let mut longer = negative.clone();
    longer.extend(b"abc");
    assert_eq!(
        read(ASKED, &longer).as_deref(),
        Some(
            r#"{"first":{"foo":255},"one":{"bar":{"qux":""}},"streams":{"buf":"","back":255},"a":"0161","b":"62"}"#
        )
    );
}

/// A head, a body that is handed it, and a type that is handed the head
/// as any structure and hands it on.
const HANDED: &str = "
meta:
  id: t
seq:
  - id: head
    size: 4
    type: head
  - id: body
    type: body(head)
  - id: mid
    type: mid(head)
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
  mid:
    params:
      - id: h
        type: struct
    seq:
      - id: x
        size: h.as<head>.len
      - id: last
        type: last(h.as<head>, h)
  last:
    params:
      - id: h
        type: head
      - id: any
        type: struct
    seq:
      - id: z
        size: h._io.size - any.as<head>.len
enums:
  kind:
    1: short
    2: long
    7: odd
";

#[test]
fn every_engine_asks_a_handed_structure_for_its_fields_and_instances() {
    let parsers = parsers(HANDED);
    assert_eq!(
        agreed(&parsers, b"\x02\x02abxy1234cmnzz").as_deref(),
        Some(
            r#"{"head":{"len":2,"kind":{"name":"long","value":2},"name":"ab","double":4},"body":{"a":"7879","b":"31323334","c":99},"mid":{"x":"6d6e","last":{"z":"7a7a"}}}"#
        )
    );
    assert_eq!(
        agreed(&parsers, b"\x01\x07zzxdmxyz").as_deref(),
        Some(
            r#"{"head":{"len":1,"kind":{"name":"odd","value":7},"name":"zz","double":2},"body":{"a":"78","d":100},"mid":{"x":"6d","last":{"z":"78797a"}}}"#
        )
    );
    // The last field is as long as the head says, no more.
    assert_eq!(agreed(&parsers, b"\x01\x07zzxdmxy"), None);
}

/// An array of heads, handed one element to each body, then whole, then
/// as a list written out the other way round.
const ARRAYS: &str = "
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
    type: pair(heads)
  - id: turned
    type: pair([heads[1], heads[0]])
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
";

#[test]
fn every_engine_hands_an_element_of_an_array_and_an_array_whole() {
    let parsers = parsers(ARRAYS);
    assert_eq!(
        agreed(&parsers, b"\x02\x01\x03abcdzz12229QQQyy3334WWWW").as_deref(),
        Some(
            r#"{"count":2,"heads":[{"len":1},{"len":3}],"bodies":[{"a":"61"},{"a":"626364"}],"pair":{"n":"7a7a","f":"31","l":"323232","g":"39515151"},"turned":{"n":"7979","f":"333333","l":"34","g":"57575757"}}"#
        )
    );
    // One head: the array has no second element.
    assert_eq!(agreed(&parsers, b"\x01\x01azz1229QQQyy3334WWWW"), None);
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
fn every_engine_reads_in_a_stream_that_is_handed() {
    let parsers = parsers(STREAMS);
    // `buf` is as long as the stream of the block, and `n` as the file
    // less 12. `far` and `through` are read in the block, `whole` in the
    // file, `either` in the one or in the other.
    assert_eq!(
        agreed(&parsers, b"\x09ABCDwxyz12tail").as_deref(),
        Some(
            r#"{"lead":9,"first":{"foo":65},"one":{"buf":"7778797a","n":"313274","far":67,"whole":65,"through":68,"either":9}}"#
        )
    );
    assert_eq!(
        agreed(&parsers, b"\x08ABCDwxyz12tail").as_deref(),
        Some(
            r#"{"lead":8,"first":{"foo":65},"one":{"buf":"7778797a","n":"313274","far":67,"whole":65,"through":68,"either":65}}"#
        )
    );
}

// Where the stream of a structure stands.

#[test]
fn every_engine_skips_a_field_by_where_the_stream_of_an_instance_stands() {
    let Some(suite) = kaitai() else { return };
    // `always_null` is read if the stream of two bytes that the instance
    // read nothing of stands before its start: it never is.
    let data = of_the_suite(&suite, "io_local_var.ksy", "full256.bin");
    assert_eq!(
        data,
        r#"{"skip":"000102030405060708090a0b0c0d0e0f10111213","followup":20,"mess_up":{}}"#
    );
}

/// A taker that is handed the stream of a block, and the block.
const PLACED: &str = "
meta:
  id: t
seq:
  - id: first
    size: 4
    type: block
  - id: one
    type: taker(first._io, first)
types:
  block:
    seq:
      - id: foo
        type: u1
  taker:
    params:
      - id: s
        type: io
      - id: b
        type: block
    seq:
      - id: at
        size: s.pos + b._io.pos
      - id: end
        type: u1
        if: not s.eof
";

#[test]
fn every_engine_tells_a_type_where_a_stream_it_is_handed_stands() {
    // The block read one byte of its four: `at` is two bytes, and `end`
    // is read.
    assert_eq!(
        read(PLACED, b"ABCDqrE").as_deref(),
        Some(r#"{"first":{"foo":65},"one":{"at":"7172","end":69}}"#)
    );
    // One byte of one: the stream is at its end.
    assert_eq!(
        read(&PLACED.replace("size: 4", "size: 1"), b"AqrE").as_deref(),
        Some(r#"{"first":{"foo":65},"one":{"at":"7172"}}"#)
    );
}

/// Structures with bytes of their own and without, and fields as long as
/// where their streams stand.
const STANDING: &str = "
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
  - id: a
    size: sized._io.pos
  - id: b
    size: 'sized._io.eof ? 1 : 2'
  - id: c
    size: 'full._io.eof ? 1 : 2'
  - id: d
    size: loose._io.pos - 20
  - id: e
    size: outer.in._io.pos
  - id: f
    size: outer.own._io.pos
  - id: g
    size: outer.as<outer>._io.pos - 4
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
  one:
    seq:
      - id: y
        type: u1
";

#[test]
fn every_engine_tells_where_the_stream_of_a_structure_stands() {
    // `sized` read three bytes of five and `full` three of three. `loose`
    // reads from the file, which stands at 23 where `d` is read. `in`
    // reads from the six bytes of `outer`, which read five, and `own` one
    // of its two.
    assert_eq!(
        read(STANDING, b"AAAxxBBBCCCDDDEEzaaabbcdddeeeeefgrest").as_deref(),
        Some(
            r#"{"sized":{"x":"414141"},"full":{"x":"424242"},"loose":{"x":"434343"},"outer":{"in":{"x":"444444"},"own":{"y":69}},"a":"616161","b":"6262","c":"63","d":"646464","e":"6565656565","f":"66","g":"67"}"#
        )
    );
}
