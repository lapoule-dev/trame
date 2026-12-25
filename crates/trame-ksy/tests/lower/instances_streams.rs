//! The streams that `io` names, the stream of a type inside an instance read
//! in another, and instances with no position. The plans are run on bytes by
//! the reference engine.

use trame_testing::lowering::{
    described, held, lowered, reads, refused, refuses, rule, spans, unread, unreads,
};

#[test]
fn an_instance_is_read_in_the_stream_that_io_names() {
    // Head: 0..3. Outer: 3..7. Inner: 4..6. The rest: 7..8.
    reads(
        &described(
            "
seq: [{id: head, type: head, size: 3}, {id: outer, type: outer, size: 4}, {id: here, size: 1}]
instances:
  own: {io: _root._io, pos: _io.size - 1, type: u1}
  in_head: {io: head._io, pos: 1, size-eos: true}
  through: {io: stream, pos: 2, type: u1}
  stream: {value: head._io}
types:
  head: {seq: [{id: first, type: u1}]}
  outer: {seq: [{id: at, type: u1}, {id: inner, type: inner, size: 2}]}
  inner:
    seq: [{id: k, type: u1}]
    instances:
      in_file: {io: _root._io, pos: 6, type: nested}
      in_outer: {io: _parent._io, pos: 3, type: u1}
      in_head: {io: _root.head._io, pos: 0, size-eos: true}
      plain: {io: _io, pos: 0, type: u1}
  nested: {seq: [{id: v, type: u1}, {id: rest, size: _io.size - _io.pos}], instances: {again: {pos: 7, type: u1}}}
",
        ),
        r#"
        0a0b0c 0d0e0f10 11 => {"head":{"first":10},"outer":{"at":13,"inner":{"k":14,
          "in_file":{"v":16,"rest":"11","again":17},"in_outer":16,"in_head":"0a0b0c","plain":14}},"here":"11","own":17,"in_head":"0b0c","through":12}
        "#
        .replace("\n          ", "")
        .as_str(),
    );
    // The elements are decoded: each is a stream of its own.
    reads(
        &described(
            "
seq: [{id: blocks, size: 2, process: xor(1), type: block, repeat: expr, repeat-expr: 2}]
instances: {far: {io: 'blocks[0]._io', pos: 1, type: u1}}
types: {block: {seq: [{id: a, type: u1}]}}
",
        ),
        r#"'`b`d' => {"blocks":[{"a":97},{"a":97}],"far":99}"#,
    );
}

#[test]
fn the_stream_of_an_instance_is_one_of_two_by_a_condition() {
    // One byte, two structures of two bytes, one of three. Each is read at
    // its position in the stream the condition takes, and up to the end of
    // that one: `tail` has three bytes, so two from its third are not there,
    // though the file has them from its own. An element, or a computed
    // instance, names a stream too, and `(a ? b : c).d` is `a ? b.d : c.d`,
    // for a field as for a stream.
    let source = described(
        "
seq:
  - {id: lead, type: u1}
  - {id: parts, size: 2, type: part, repeat: expr, repeat-expr: 2}
  - {id: tail, size: 3, type: part}
instances:
  where: {value: 'lead == 9 ? tail._io : _root._io'}
  plain: {value: tail._io}
  taken: {value: '(lead == 9 ? tail : parts[0]).a'}
  size_taken: {value: '(lead == 9 ? tail : parts[0])._io.size'}
  x: $
types: {part: {seq: [{id: a, type: u1}]}}
",
    );
    let after = |lowered: &_, input: &[u8]| {
        let found = trame_testing::lowering::found(lowered, input);
        let (_, after) = found
            .split_once(r#""tail":{"a":14}"#)
            .unwrap_or(("", &found));
        after.trim_start_matches(r#","x":"#).replacen('}', "", 1)
    };
    held(
        &source,
        r#"
        {io: 'lead == 9 ? tail._io : _io', pos: 1, size: 2} => 09 0201 0c0d 0e0f10 => "0f10"
        => 08 0201 0c0d 0e0f10 => "0201"
        {io: 'lead != 9 ? tail._io : _io', pos: 1, size: 2} => 09 0201 0c0d 0e0f10 => "0201"
        => 08 0201 0c0d 0e0f10 => "0f10"
        {io: 'lead == 9 ? tail._io : _io', pos: 2, size: 2} => 09 0201 0c0d 0e0f10 => ; x (t/x): the bytes at its position do not match
        => 08 0201 0c0d 0e0f10 => "010c"
        {io: 'lead == 8 ? _io : lead == 9 ? parts[1]._io : tail._io', pos: 0, size: 2} => 09 0201 0c0d 0e0f10 => "0c0d"
        => 08 0201 0c0d 0e0f10 => "0802"
        {io: 'parts[0]._io', pos: 1, type: u1} => 09 0201 0c0d 0e0f10 => 1
        {io: 'parts[1]._io', pos: 0, size: 2} => 09 0201 0c0d 0e0f10 => "0c0d"
        {io: where, pos: 2, type: u1} => 09 0201 0c0d 0e0f10 => 16
        => 08 0201 0c0d 0e0f10 => 1
        {io: plain, pos: 1, type: u1} => 09 0201 0c0d 0e0f10 => 15
        {pos: 0, size: taken - 12} => 09 0201 0c0d 0e0f10 => "0902"
        => 08 0e01 0c0d 0e0f10 => "080e"
        {pos: 0, size: size_taken} => 09 0201 0c0d 0e0f10 => "090201"
        => 08 0201 0c0d 0e0f10 => "0802"
        "#,
        after,
    );
    // The same from a structure, whose stream is one of the two.
    reads(
        &described(
            "
seq: [{id: lead, type: u1}, {id: part, size: 2, type: part}]
types: {part: {seq: [{id: a, type: u1}], instances: {up: {io: '_parent.lead == 9 ? _root._io : _io', pos: 0, type: u1}}}}
",
        ),
        r#"
        090201 => {"lead":9,"part":{"a":2,"up":9}}
        080201 => {"lead":8,"part":{"a":2,"up":2}}
        "#,
    );
}

#[test]
fn what_is_not_a_stream_is_refused_by_name() {
    // Nobody needs it: it is left out, and the rest is read.
    let source = described(
        "
seq: [{id: part, type: part}, {id: raw, size: 1}, {id: many, type: part, repeat: expr, repeat-expr: 1}, {id: later, type: part}MORE]
instances: {one: {value: part}, far: {pos: 0, $}}
types: {part: {seq: [{id: a, type: u1}]}}
",
    );
    let stream = "instance/io that is not the stream of a structure";
    let moving = "expr/place in a stream that is still read, asked from another structure";
    let cases = [
        ("io: part._io, size: part.a", ""),
        ("io: one._io, size: 1", ""),
        ("io: 'part.a == 1 ? _io : part._io', size: 1", ""),
        ("io: 'many[0]._io', size: 1", ""),
        ("io: part._io, size: _io.size", ""),
        // It went to a place of `_io`, by the name of what is read there.
        ("io: part._io, size: _io.size - _io.pos", moving),
        ("io: part._io, size: 1, if: _io.eof", ""),
        ("io: part, size: 1", stream),
        ("io: nope, size: 1", stream),
        ("io: part._io.size, size: 1", stream),
        ("io: '[1, 2]', size: 1", stream),
        ("io: 'part.a == 1 ? _io : part.a', size: 1", stream),
        ("io: nope._io, size: 1", "expr/name not found"),
        ("io: many._io, size: 1", "expr/array: _io"),
        ("io: raw._io, size: 1", "expr/bytes: _io"),
    ];
    for (keys, why) in cases {
        let source = source.replace('$', keys);
        let left = unread(&lowered(&source.replace("MORE", "")));
        // Something needs it: what stands in its way is said.
        let refused = refused(&source.replace("MORE", ", {id: x, size: 'far == [1] ? 1 : 0'}"));
        let expected = match why {
            "" => (vec![], vec!["lowered".to_string()]),
            why => (
                vec![format!("t/far <- t/far: {why}")],
                vec![format!("t/far: {why}")],
            ),
        };
        assert_eq!((left, refused), expected, "{keys}");
    }
    unreads(
        &source.replace("MORE", ""),
        "io: one, size: 1 => t/far <- t::part: expr/name not found",
    );
    // Nor is what a type is handed, unless it is one.
    refuses(
        &described(
            "
seq: [{id: lead, type: u1}, {id: kid, type: 'kid(lead, _io)'}]
types: {kid: {params: [{id: given, type: u1}, {id: stream, type: io}], seq: [{id: a, type: u1}, {id: x, size: far}], instances: {far: {io: '$', pos: 0, type: u1}}}}
",
        ),
        "
        given => t::kid/far: instance/io that is not the stream of a structure
        a == 1 ? given : _root._io => t::kid/far: instance/io that is not the stream of a structure
        stream => lowered
        ",
    );
}

#[test]
fn the_stream_of_the_type_is_its_own_inside_an_instance_read_in_another() {
    // `_io` in the keys of an instance is the stream of the structure that
    // has it, whatever `io` says: here the four bytes of `head`, of which
    // three are read when the sequence ends. `early` is asked for by the
    // second field, where the stream stood at 1.
    reads(
        &described(
            "
seq: [{id: lead, type: u1}, {id: head, size: 4, type: holder}, {id: rest, size: 3}]
types:
  ref: {params: [{id: at, type: u4}], instances: {byte: {pos: at, type: u1}}}
  holder:
    seq: [{id: n, type: u1}, {id: body, size: 'early == [13, 14] ? 1 : 0'}, {id: m, type: u1}]
    instances:
      whole: {io: _root._io, pos: 0, size: _io.size}
      early: {io: _root._io, pos: 4, size: '_io.pos == 1 ? 2 : 0'}
      late: {io: _root._io, pos: 4, size: '_io.pos == 3 ? 3 : 0'}
      at_end: {io: _root._io, pos: 7, size: '_io.eof ? 0 : 1'}
      left: {io: _root._io, pos: _io.size, size: _io.size - _io.pos + 1}
      counted: {io: _root._io, pos: 0, type: u1, repeat: expr, repeat-expr: _io.size - 2}
      handed: {io: _root._io, pos: 0, type: ref(_io.size + 1)}
",
        ),
        &[
            r#"09 02010c0d 0e0f10 => {"lead":9,"head":{"n":2,"body":"01","m":12,"whole":"0902010c","early":"0d0e","late":"0d0e0f","#,
            r#""at_end":"10","left":"0d0e","counted":[9,2],"handed":{"byte":14}},"rest":"0e0f10"}"#,
        ]
        .concat(),
    );
    // The first type reads `far` in the stream of `index`; what is read
    // there asks for the file, which is still the stream of the first type.
    reads(
        &described(
            "
seq: [{id: lead, type: u1}, {id: index, size: 3, type: index}]
instances: {far: {io: index._io, pos: 1, type: branch}}
types:
  index: {seq: [{id: a, type: u1}]}
  branch: {seq: [{id: at, type: u1}], instances: {target: {io: _root._io, pos: at, size: _root._io.size - at}}}
",
        ),
        r#"09 010403 0708 => {"lead":9,"index":{"a":1},"far":{"at":4,"target":"0708"}}"#,
    );
    // Read once, each element is handed the size of the stream of the type,
    // worked out before the plan goes to the other stream. So is one that a
    // field names, read again where it is: where the stream of the type stood
    // is not known there, and may not be asked.
    let source = described(
        "
seq: [{id: lead, type: u1}, {id: head, size: 4, type: holder}, {id: rest, size: 3}]
types:
  holder: {seq: [{id: n, type: u1}, {id: body, size: BODY}], instances: {items: {io: _root._io, pos: 4, $, repeat: expr, repeat-expr: 2}}}
  item: {params: [{id: k, type: u4}], seq: [{id: v, type: u1}]}
",
    );
    let elsewhere = "refused: t::holder/body: expr/_io in what is read in another stream";
    reads(
        &source.replace("BODY", "'items[1].v - 13'"),
        &format!(
            r#"
            type: item(0), size: 1 => 09 02010c0d 0e0f10 => {{"lead":9,"head":{{"n":2,"body":"01","items":[{{"v":13}},{{"v":14}}]}},"rest":"0e0f10"}}
            type: item(_io.size) => 09 02010c0d 0e0f10 => {{"lead":9,"head":{{"n":2,"body":"01","items":[{{"v":13}},{{"v":14}}]}},"rest":"0e0f10"}}
            type: item(0), size: _io.size - 3 => 09 02010c0d 0e0f10 => {{"lead":9,"head":{{"n":2,"body":"01","items":[{{"v":13}},{{"v":14}}]}},"rest":"0e0f10"}}
            type: item(_io.pos) => => {elsewhere}
            type: item(_io.pos + _io.size) => => {elsewhere}
            type: item(0), size: _io.eof.to_i => => {elsewhere}
            "#
        ),
    );
    // A type that reads from the stream of another is handed where that one
    // starts for nothing else.
    let handed = |k: &str| {
        let item = format!("type: item({k})");
        let items = source
            .replace("BODY", "'items[1].v - 13'")
            .replace('$', &item);
        rule(&lowered(&items.replace("size: 4, ", "")), "t::holder").params
    };
    assert_eq!([handed("4"), handed("_io.size")], [3, 4]);
    reads(
        &source.replace("BODY", "1"),
        r#"type: item(_io.size) => 09 02010c0d 0e0f10 => {"lead":9,"head":{"n":2,"body":"01","items":[{"v":13},{"v":14}]},"rest":"0e0f10"}"#,
    );
}

/// One byte, two bytes as a structure, four as another that has the
/// instances given, and what is left. `raw` is bytes with a stream of their
/// own; `ref` reads nothing where it is read, and one byte at the position it
/// is handed.
const HOLDER: &str = "
seq: [{id: lead, type: u1}, {id: pre, size: 2, type: raw}, {id: head, size: 4, type: holder}, {id: rest, size-eos: true}]
types:
  raw: {seq: [{id: data, size-eos: true}]}
  ref: {params: [{id: at, type: u4}], instances: {byte: {pos: at, type: u1}}}
  holder: {seq: [{id: n, type: u1}, {id: at, type: u1}BODY], instances: {x: {$}}}
";

#[test]
fn an_instance_with_no_position_that_takes_no_byte_is_read_where_it_stands() {
    // What `x` is, and where. No bytes at all, and structures that read
    // nothing where they are: the place does not matter, and none is told. A
    // structure read there is in the stream of the type that has the
    // instance, or in the one that `io` names, and counts its positions
    // there: `head` is 2, 1, 12, 13.
    let said = |lowered: &_, input: &[u8]| {
        let found = trame_testing::lowering::found(lowered, input);
        let (_, x) = found.split_once(r#""x":"#).unwrap_or(("", "none}"));
        let spans = spans(&lowered.plan, input);
        let at = spans
            .split(", ")
            .find_map(|span| span.strip_prefix("t::holder/x "));
        format!(
            "{} at {}",
            x.replace(r#"},"rest":"0e"}"#, ""),
            at.unwrap_or("none")
        )
    };
    let source = described(HOLDER);
    held(
        &source.replace("BODY", ""),
        r#"
        size: 0 => 09 1415 02010c0d 0e => "" at 5..5
        type: ref(at) => 09 1415 02010c0d 0e => {"byte":1} at 5..5
        type: ref(_index), repeat: expr, repeat-expr: n => 09 1415 02010c0d 0e => [{"byte":2},{"byte":1}] at 5..5
        # The condition says whether it is there.
        type: ref(0), if: n == 3 => 09 1415 02010c0d 0e => none} at none
        => 09 1415 03010c0d 0e => {"byte":3} at 5..5
        # The same structure, handed the same position, reads the byte at 1 of
        # the stream it is in, and stands at the start of the one that is
        # named.
        io: _root._io, type: ref(at) => 09 1415 02010c0d 0e => {"byte":20} at 0..0
        io: _root._io, type: ref(_index + 4), repeat: expr, repeat-expr: n => 09 1415 02010c0d 0e => [{"byte":1},{"byte":12}] at 0..0
        io: _parent.pre._io, type: ref(at) => 09 1415 02010c0d 0e => {"byte":21} at 1..1
        # What it reads there must be in that stream: `pre` has two bytes.
        io: _parent.pre._io, type: ref(at + 2) => 09 1415 02010c0d 0e => {}; head/x/byte (t::ref/byte): its position is not in its stream at 1..1
        "#,
        said,
    );
    // One that the sequence asks for is read before the field that does.
    held(
        &source.replace("BODY", ", {id: body, size: x.byte}"),
        r#"type: ref(at) => 09 1415 02010c0d 0e => {"byte":1} at 5..5"#,
        said,
    );
}

#[test]
fn a_choice_of_structures_that_read_nothing_needs_no_position() {
    // No case for the value: nothing is read. One case that takes a byte,
    // and the place matters again: it is read after the sequence, and not
    // where the other case goes.
    let source = "
seq: [{id: kind, type: u1}, {id: flags, type: u1}]
instances: {x: {type: {switch-on: kind, cases: {1: low(flags), 2: '$'}}}}
types:
  low: {params: [{id: value, type: u1}], instances: {byte: {pos: value, type: u1}}}
  high: {params: [{id: value, type: u1}], instances: {byte: {pos: value + 1, type: u1}}}
  read: {params: [{id: value, type: u1}], seq: [{id: byte, type: u1}]}
";
    reads(
        &described(source),
        r#"
        high(flags) => 01021e1f => {"kind":1,"flags":2,"x":{"byte":30}}
        => 02021e1f => {"kind":2,"flags":2,"x":{"byte":31}}
        => 03021e1f => {"kind":3,"flags":2}
        read(flags) => 01031e1f => {"kind":1,"flags":3,"x":{"byte":31}}
        => 02031e1f => {"kind":2,"flags":3,"x":{"byte":30}}
        "#,
    );
    // They are counted, and no byte says that there cannot be four thousand
    // million of them: they are left out.
    reads(
        &described(
            "seq: [{id: n, type: u4}]\ninstances: {each: {type: empty, repeat: expr, repeat-expr: n}}\ntypes: {empty: {instances: {zero: {value: 0}}}}\n",
        ),
        r#"
        03000000 => {"n":3,"each":[{},{},{}]}
        00000000 => {"n":0,"each":[]}
        ffffffff => {"n":4294967295}; each (t/each): reading it takes too many steps
        "#,
    );
    // So is what has no end: to the end of a stream that is not at its end.
    reads(
        &described("seq: [{id: n, type: u1}]\ninstances: {each: {size: 0, repeat: eos}}\n"),
        r#"
        03 => {"n":3,"each":[]}
        0300 => {"n":3}; each (t/each): reading it takes too many steps
        "#,
    );
}

#[test]
fn an_instance_with_no_position_that_depends_on_the_place_is_refused_by_name() {
    // The structure is read in the stream of the first type, which reads on
    // before anything asks for the instance.
    let source = described(
        "
seq: [{id: part, type: part}, {id: rest, size-eos: true}]
types:
  part: {seq: [{id: n, type: u1}MORE], instances: {far: {$}}}
  empty: {instances: {zero: {value: 0}}}
  one: {seq: [{id: a, type: u1}]}
",
    );
    let takes = "t::part/far <- t::part/far: instance/with no position, in a stream that is not that of its structure";
    unreads(
        &source.replace("MORE", ""),
        &format!(
            "
            size: 0 => all read
            type: empty => all read
            type: empty, repeat: expr, repeat-expr: n => all read
            type: empty, repeat: until, repeat-until: _index == n => all read
            io: _root._io, type: empty => all read
            # A structure in no bytes: what it reads is not there, wherever.
            size: 0, type: one => all read
            # What takes bytes takes them from where the stream stands.
            type: u1 => {takes}
            size: 1 => {takes}
            size: n => {takes}
            size: 0 + 0 => {takes}
            size-eos: true => {takes}
            type: strz => {takes}
            terminator: 0 => {takes}
            type: one => {takes}
            type: u1, repeat: expr, repeat-expr: n => {takes}
            type: u1, repeat: eos => {takes}
            # So does what names that stream, by the first type that has it.
            io: _root._io, type: u1 => {takes}
            io: _root._io, type: one => {takes}
            # What takes none is there as many times as the place says: none at
            # the end, and there is no end to it before.
            size: 0, repeat: eos => {takes}
            type: empty, repeat: eos => {takes}
            "
        ),
    );
    // A field needs it: it is read before the field, unless the field may do
    // without it. The description is refused then, by a name that says so.
    for (size, keys, expected) in [
        ("far == [1] ? 1 : 0", "size: 1", "lowered"),
        (
            "n == 1 and far == [1] ? 1 : 0",
            "size: 1",
            "t::part/far: instance/with no position, asked for by a field that may not ask",
        ),
        ("n == 1 and far == [1] ? 1 : 0", "size: 0", "lowered"),
        ("far.size", "size: 0, repeat: eos", "lowered"),
    ] {
        let source = source
            .replace("MORE", &format!(", {{id: x, size: '{size}'}}"))
            .replace('$', keys);
        assert_eq!(refused(&source), [expected], "{size}: {keys}");
    }
}
