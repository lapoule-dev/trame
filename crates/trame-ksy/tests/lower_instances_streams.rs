//! The streams that `io` names, the stream of a type inside an instance
//! read in another, instances with no position, and instances asked for
//! from inside what they read: lowered to plans, and the plans run on
//! bytes by the reference engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, Unsupported, lower};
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
    lower(&library(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

fn refused(source: &str) -> Vec<String> {
    match lower(&library(source)) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(Unsupported::to_string).collect(),
    }
}

/// The instances a description leaves unread, each with what was refused
/// of it, as `type/instance <- at: construct; at: construct`.
fn unread(source: &str) -> Vec<String> {
    let lowered = lowered(source);
    assert_eq!(lowered.unread.len(), lowered.why_unread.len());
    let told = |(name, why): (&String, &Vec<Unsupported>)| {
        let why: Vec<String> = why.iter().map(Unsupported::to_string).collect();
        format!("{name} <- {}", why.join("; "))
    };
    let both = lowered.unread.iter().zip(&lowered.why_unread);
    both.map(told).collect()
}

/// What a plan finds in these bytes: the data, then each instance left
/// out as `path (type/instance): why`; `no match` when it does not match.
fn found(lowered: &Lowered, input: &[u8]) -> String {
    let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
        return "no match".into();
    };
    let mut out = json(lowered, &parsed, input).unwrap();
    for left in lowered.left_out(&parsed) {
        out.push_str(&format!("; {left}"));
    }
    out
}

/// The same for a description, once nothing is left unread.
fn read(source: &str, input: &[u8]) -> String {
    let lowered = lowered(source);
    assert_eq!(lowered.unread, Vec::<String>::new());
    found(&lowered, input)
}

/// What a description finds, with what it left out.
fn found_in(source: &str, input: &[u8]) -> String {
    found(&lowered(source), input)
}

/// A description whose first type is `t`, little-endian.
fn described(rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: ASCII\n{rest}")
}

/// One byte, two structures of two bytes, one of three. What `part` has
/// is given.
fn parted(root: &str, part: &str) -> String {
    described(&format!(
        "
seq:
  - id: lead
    type: u1
  - id: parts
    size: 2
    type: part
    repeat: expr
    repeat-expr: 2
  - id: tail
    size: 3
    type: part
instances:
{root}
types:
  part:
    seq:
      - id: a
        type: u1
    instances:
      zero:
        value: 0
{part}"
    ))
}

/// `lead`, the two parts at 1..3 and 3..5, `tail` at 5..8.
const PARTED: [u8; 8] = [9, 2, 1, 12, 13, 14, 15, 16];

#[test]
fn the_stream_of_an_instance_is_one_of_two_by_a_condition() {
    let root = "
  either:
    io: 'lead == 9 ? tail._io : _io'
    pos: 1
    size: 2
  other:
    io: 'lead != 9 ? tail._io : _io'
    pos: 1
    size: 2
  beyond:
    io: 'lead == 9 ? tail._io : _io'
    pos: 2
    size: 2
  nested:
    io: 'lead == 8 ? _io : lead == 9 ? parts[1]._io : tail._io'
    pos: 0
    size: 2
";
    let part = "
      up:
        io: '_parent.lead == 9 ? _root._io : _io'
        pos: 0
        size: 1
      down:
        io: '_parent.lead == 9 ? _io : _root._io'
        pos: 0
        size: 1
";
    let source = parted(root, part);
    assert_eq!(unread(&source), Vec::<String>::new());
    // Each is read at its position in the stream the condition takes, and
    // up to the end of that one: `tail` has three bytes, so two from its
    // third are not there, though the file has them from its own.
    assert_eq!(
        found_in(&source, &PARTED),
        concat!(
            r#"{"lead":9,"parts":[{"a":2,"up":"09","down":"02"},"#,
            r#"{"a":12,"up":"09","down":"0c"}],"#,
            r#""tail":{"a":14,"up":"09","down":"0e"},"#,
            r#""either":"0f10","other":"0201","nested":"0c0d"}"#,
            "; beyond (t/beyond): the bytes at its position do not match",
        )
    );
    // The other way round for another first byte.
    let other = [8, 2, 1, 12, 13, 14, 15, 16];
    assert_eq!(
        found_in(&source, &other),
        concat!(
            r#"{"lead":8,"parts":[{"a":2,"up":"02","down":"08"},"#,
            r#"{"a":12,"up":"0c","down":"08"}],"#,
            r#""tail":{"a":14,"up":"0e","down":"08"},"#,
            r#""either":"0201","other":"0f10","beyond":"010c","nested":"0802"}"#,
        )
    );
}

#[test]
fn a_stream_is_named_by_an_element_or_by_a_computed_instance() {
    let root = "
  in_first:
    io: parts[0]._io
    pos: 1
    type: u1
  in_last:
    io: parts[1]._io
    pos: 0
    size: 2
  where:
    value: 'lead == 9 ? tail._io : _root._io'
  aliased:
    io: where
    pos: 2
    type: u1
  plain:
    value: tail._io
  through:
    io: plain
    pos: 1
    type: u1
";
    let source = parted(root, "");
    assert_eq!(unread(&source), Vec::<String>::new());
    assert_eq!(
        read(&source, &PARTED),
        concat!(
            r#"{"lead":9,"parts":[{"a":2},{"a":12}],"tail":{"a":14},"#,
            r#""in_first":1,"in_last":"0c0d","aliased":16,"through":15}"#
        )
    );
    let other = [8, 2, 1, 12, 13, 14, 15, 16];
    assert!(read(&source, &other).contains(r#""aliased":1,"#));
}

#[test]
fn a_member_of_one_of_two_things_is_that_member_of_the_one_taken() {
    // `(a ? b : c).d` is `a ? b.d : c.d`, for a field as for a stream.
    let root = "
  taken:
    value: '(lead == 9 ? tail : parts[0]).a'
  size_taken:
    value: '(lead == 9 ? tail : parts[0])._io.size'
  far:
    pos: 0
    size: taken - 12
  as_long:
    pos: 0
    size: size_taken
";
    let source = parted(root, "");
    assert_eq!(unread(&source), Vec::<String>::new());
    // `tail` starts with 14 and has three bytes, the first part with 2
    // and has two.
    assert!(read(&source, &PARTED).ends_with(r#""far":"0902","as_long":"090201"}"#));
    let other = [8, 14, 1, 12, 13, 14, 15, 16];
    assert!(read(&source, &other).ends_with(r#""far":"080e","as_long":"080e"}"#));
}

#[test]
fn what_is_not_written_as_a_stream_is_refused_by_name() {
    let source = |io: &str| {
        described(&format!(
            "
seq:
  - id: lead
    type: u1
  - id: kid
    type: kid(lead, _io)
types:
  kid:
    params:
      - id: given
        type: u1
      - id: stream
        type: io
    seq:
      - id: a
        type: u1
    instances:
      far:
        io: {io}
        pos: 0
        type: u1
"
        ))
    };
    let stream = "instance/io that is not the stream of a structure";
    let cases = [
        ("a", stream),
        ("given", stream),
        ("_io.size", stream),
        ("'[1, 2]'", stream),
        ("'a == 1 ? _io : a'", stream),
        ("'a == 1 ? given : _root._io'", stream),
    ];
    for (io, expected) in cases {
        // The sequence needs it: what refuses it refuses the description.
        let source = source(io).replace(
            "    instances:\n",
            "      - id: x\n        size: far\n    instances:\n",
        );
        let found = refused(&source);
        assert!(
            found.contains(&format!("t::kid/far: {expected}")),
            "{io}: {found:?}"
        );
    }
}

#[test]
fn a_stream_of_decoded_bytes_is_read_from_outside() {
    // The elements are decoded: each is a stream of its own.
    let source = described(
        "
seq:
  - id: blocks
    size: 2
    process: xor(1)
    type: block
    repeat: expr
    repeat-expr: 2
instances:
  far:
    io: blocks[0]._io
    pos: 1
    type: u1
types:
  block:
    seq:
      - id: a
        type: u1
",
    );
    assert_eq!(
        read(&source, b"`b`d"),
        r#"{"blocks":[{"a":97},{"a":97}],"far":99}"#
    );
}

#[test]
fn the_stream_of_the_type_is_its_own_inside_an_instance_read_in_another() {
    // `_io` in the keys of an instance is the stream of the structure
    // that has it, whatever `io` says: here the four bytes of `head`, of
    // which three are read when the sequence ends.
    let source = described(
        "
seq:
  - id: lead
    type: u1
  - id: head
    size: 4
    type: holder
  - id: rest
    size: 3
types:
  ref:
    params:
      - id: at
        type: u4
    instances:
      byte:
        pos: at
        type: u1
  holder:
    seq:
      - id: n
        type: u1
      - id: body
        size: 'early == [13, 14] ? 1 : 0'
      - id: m
        type: u1
    instances:
      whole:
        io: _root._io
        pos: 0
        size: _io.size
      early:
        io: _root._io
        pos: 4
        size: '_io.pos == 1 ? 2 : 0'
      late:
        io: _root._io
        pos: 4
        size: '_io.pos == 3 ? 3 : 0'
      at_end:
        io: _root._io
        pos: 7
        size: '_io.eof ? 0 : 1'
      left:
        io: _root._io
        pos: _io.size
        size: _io.size - _io.pos + 1
      counted:
        io: _root._io
        pos: 0
        type: u1
        repeat: expr
        repeat-expr: _io.size - 2
      handed:
        io: _root._io
        pos: 0
        type: ref(_io.size + 1)
",
    );
    assert_eq!(unread(&source), Vec::<String>::new());
    let input = [9, 2, 1, 12, 13, 14, 15, 16];
    assert_eq!(
        read(&source, &input),
        concat!(
            r#"{"lead":9,"head":{"n":2,"body":"01","m":12,"#,
            // The size of `head`, not the eight bytes of the file.
            r#""whole":"0902010c","#,
            // Asked for by the second field: the stream stood at 1.
            r#""early":"0d0e","#,
            // Read after the sequence: it stands at 3, and is not at its end.
            r#""late":"0d0e0f","at_end":"10","left":"0d0e","#,
            r#""counted":[9,2],"handed":{"byte":14}},"rest":"0e0f10"}"#
        )
    );
}

#[test]
fn a_structure_read_in_another_stream_still_finds_the_stream_of_the_first_type() {
    // The first type reads `far` in the stream of `index`; what is read
    // there asks for the file, which is still the stream of the first type.
    let source = described(
        "
seq:
  - id: lead
    type: u1
  - id: index
    size: 3
    type: index
instances:
  far:
    io: index._io
    pos: 1
    type: branch
types:
  index:
    seq:
      - id: a
        type: u1
  branch:
    seq:
      - id: at
        type: u1
    instances:
      target:
        io: _root._io
        pos: at
        size: _root._io.size - at
",
    );
    assert_eq!(unread(&source), Vec::<String>::new());
    assert_eq!(
        read(&source, &[9, 1, 4, 3, 7, 8]),
        r#"{"lead":9,"index":{"a":1},"far":{"at":4,"target":"0708"}}"#
    );
}

#[test]
fn an_element_read_again_in_another_stream_has_lost_the_stream_of_its_type() {
    let source = |element: &str, body: &str| {
        described(&format!(
            "
seq:
  - id: lead
    type: u1
  - id: head
    size: 4
    type: holder
  - id: rest
    size: 3
types:
  holder:
    seq:
      - id: n
        type: u1
{body}
    instances:
      items:
        io: _root._io
        pos: 4
{element}
        repeat: expr
        repeat-expr: 2
  item:
    params:
      - id: k
        type: u4
    seq:
      - id: v
        type: u1
"
        ))
    };
    let again = "      - id: body\n        size: items[1].v - 13";
    let input = [9, 2, 1, 12, 13, 14, 15, 16];
    // Read once, each element is handed the size of the stream of the
    // type, worked out before the plan goes to the other stream.
    let handed = "        type: item(_io.size)";
    assert_eq!(unread(&source(handed, "")), Vec::<String>::new());
    assert!(read(&source(handed, ""), &input).contains(r#""items":[{"v":13},{"v":14}]"#));
    // One element is read again where it is, in the other stream: what
    // the stream of the type was is not known there.
    let elsewhere = "expr/_io in what is read in another stream";
    assert_eq!(
        refused(&source(handed, again)),
        [format!("t::holder/body: {elsewhere}")]
    );
    let sized = "        type: item(0)\n        size: _io.size - 3";
    assert_eq!(
        refused(&source(sized, again)),
        [format!("t::holder/body: {elsewhere}")]
    );
    // Asking nothing of that stream, the element is read again.
    let plain = "        type: item(0)\n        size: 1";
    let out = read(&source(plain, again), &input);
    assert!(out.contains(r#""n":2,"body":"01","#), "{out}");
}

/// Where a plan finds the fields of this name, as `start..end, ...`.
fn places(lowered: &Lowered, input: &[u8], name: &str) -> String {
    let parsed = plan::run(&lowered.plan, input).unwrap().expect("no match");
    let named = |span: &&plan::Span| lowered.plan.fields[span.field as usize] == name;
    let spans = parsed.spans.iter().filter(named);
    let spans: Vec<String> = spans
        .map(|span| format!("{}..{}", span.start, span.end))
        .collect();
    spans.join(", ")
}

/// One byte, two bytes as a structure, four as another that has the
/// instances given, and what is left. `raw` is bytes with a stream of
/// their own; `ref` reads nothing where it is read, and one byte at the
/// position it is handed.
fn held(instances: &str) -> String {
    described(&format!(
        "
seq:
  - id: lead
    type: u1
  - id: pre
    size: 2
    type: raw
  - id: head
    size: 4
    type: holder
  - id: rest
    size-eos: true
types:
  raw:
    seq:
      - id: data
        size-eos: true
  ref:
    params:
      - id: at
        type: u4
    instances:
      byte:
        pos: at
        type: u1
  holder:
    seq:
      - id: n
        type: u1
      - id: at
        type: u1
    instances:
{instances}"
    ))
}

/// `lead`, then `pre` at 1..3, `head` at 3..7 and one byte left.
const HELD: [u8; 8] = [9, 20, 21, 2, 1, 12, 13, 14];

#[test]
fn an_instance_with_no_position_that_takes_no_byte_is_read_where_it_stands() {
    let source = held(
        "
      mark:
        size: 0
      one:
        type: ref(at)
      each:
        type: ref(_index)
        repeat: expr
        repeat-expr: n
      maybe:
        type: ref(0)
        if: n == 3
",
    );
    // No bytes at all, and structures that read nothing where they are:
    // the place does not matter, and none is told. A structure read there
    // is in the stream of the type that has the instance, and counts its
    // positions there: `head` is 2, 1, 12, 13.
    assert_eq!(unread(&source), Vec::<String>::new());
    assert_eq!(
        read(&source, &HELD),
        concat!(
            r#"{"lead":9,"pre":{"data":"1415"},"head":{"n":2,"at":1,"mark":"","#,
            r#""one":{"byte":1},"each":[{"byte":2},{"byte":1}]},"rest":"0e"}"#
        )
    );
    // They stand where the plan is once the sequence is read.
    let found = lowered(&source);
    assert_eq!(places(&found, &HELD, "t::holder/mark"), "5..5");
    assert_eq!(places(&found, &HELD, "t::holder/one"), "5..5");
    // The condition says whether it is there.
    let three = [9, 20, 21, 3, 1, 12, 13, 14];
    assert!(read(&source, &three).contains(r#""maybe":{"byte":3}"#));
    // One that the sequence asks for is read before the field that does.
    let asked = source.replace(
        "        type: u1\n    instances:\n",
        "        type: u1\n      - id: body\n        size: one.byte\n    instances:\n",
    );
    assert_eq!(unread(&asked), Vec::<String>::new());
    assert!(read(&asked, &HELD).contains(r#""at":1,"body":"0c","mark":"""#));
    assert_eq!(places(&lowered(&asked), &HELD, "t::holder/one"), "5..5");
}

#[test]
fn with_no_position_io_says_whose_stream_the_structure_read_is_in() {
    let source = held(
        "
      own:
        type: ref(at)
      rooted:
        io: _root._io
        type: ref(at)
      rooted_each:
        io: _root._io
        type: ref(_index + 4)
        repeat: expr
        repeat-expr: n
      in_pre:
        io: _parent.pre._io
        type: ref(at)
",
    );
    // The same structure, handed the same position, reads the byte at 1
    // of the stream it is in: that of `head`, of the file, of `pre`.
    assert_eq!(unread(&source), Vec::<String>::new());
    assert_eq!(
        read(&source, &HELD),
        concat!(
            r#"{"lead":9,"pre":{"data":"1415"},"head":{"n":2,"at":1,"#,
            r#""own":{"byte":1},"rooted":{"byte":20},"#,
            r#""rooted_each":[{"byte":1},{"byte":12}],"in_pre":{"byte":21}},"rest":"0e"}"#
        )
    );
    // The structure stands at the start of the stream that `io` names.
    let found = lowered(&source);
    assert_eq!(places(&found, &HELD, "t::holder/rooted"), "0..0");
    assert_eq!(places(&found, &HELD, "t::holder/in_pre"), "1..1");
    assert_eq!(places(&found, &HELD, "t::holder/own"), "5..5");
    // What it reads there must be in that stream: `pre` has two bytes.
    let beyond = source.replace(
        "        io: _parent.pre._io\n        type: ref(at)\n",
        "        io: _parent.pre._io\n        type: ref(at + 2)\n",
    );
    let out = found_in(&beyond, &HELD);
    assert!(out.contains(r#""rooted":{"byte":20}"#), "{out}");
    assert!(out.contains(r#""in_pre":{}"#), "{out}");
    assert!(
        out.contains("head/in_pre/byte (t::ref/byte): its position is not in its stream"),
        "{out}"
    );
}

#[test]
fn a_choice_of_structures_that_read_nothing_needs_no_position() {
    let source = |second: &str| {
        described(&format!(
            "
seq:
  - id: kind
    type: u1
  - id: flags
    type: u1
instances:
  flags_obj:
    type:
      switch-on: kind
      cases:
        1: low(flags)
        2: {second}
types:
  low:
    params:
      - id: value
        type: u1
    instances:
      byte:
        pos: value
        type: u1
  high:
    params:
      - id: value
        type: u1
    instances:
      byte:
        pos: value + 1
        type: u1
  read:
    params:
      - id: value
        type: u1
    seq:
      - id: byte
        type: u1
"
        ))
    };
    let empty = source("high(flags)");
    assert_eq!(unread(&empty), Vec::<String>::new());
    let input = |kind| [kind, 2, 30, 31];
    assert_eq!(
        read(&empty, &input(1)),
        r#"{"kind":1,"flags":2,"flags_obj":{"byte":30}}"#
    );
    assert_eq!(
        read(&empty, &input(2)),
        r#"{"kind":2,"flags":2,"flags_obj":{"byte":31}}"#
    );
    // No case for the value: nothing is read.
    assert_eq!(read(&empty, &input(3)), r#"{"kind":3,"flags":2}"#);
    // One case that takes a byte, and the place matters again: it is read
    // after the sequence, and not where the other case goes.
    let one = source("read(flags)");
    assert_eq!(unread(&one), Vec::<String>::new());
    let input = |kind| [kind, 3, 30, 31];
    assert_eq!(
        read(&one, &input(1)),
        r#"{"kind":1,"flags":3,"flags_obj":{"byte":31}}"#
    );
    assert_eq!(
        read(&one, &input(2)),
        r#"{"kind":2,"flags":3,"flags_obj":{"byte":30}}"#
    );
}

#[test]
fn an_instance_with_no_position_that_depends_on_the_place_is_refused_by_name() {
    // The structure is read in the stream of the first type, which reads on
    // before anything asks for the instance.
    let source = |instance: &str| {
        described(&format!(
            "
seq:
  - id: part
    type: part
  - id: rest
    size-eos: true
types:
  part:
    seq:
      - id: n
        type: u1
    instances:
      far:
{instance}
  empty:
    instances:
      zero:
        value: 0
  one:
    seq:
      - id: a
        type: u1
"
        ))
    };
    let takes = "instance/with no position, in a stream that is not that of its structure";
    let there = "instance/with no position";
    let to_the_end = "instance/with no position, repeated to the end of its stream";
    let until = "instance/with no position, repeated until a condition";
    let cases = [
        ("    size: 0", "lowered"),
        ("    type: empty", "lowered"),
        (
            "    type: empty\n    repeat: expr\n    repeat-expr: n",
            "lowered",
        ),
        ("    io: _root._io\n    type: empty", "lowered"),
        // A structure in no bytes: what it reads is not there, wherever.
        ("    size: 0\n    type: one", "lowered"),
        // What takes bytes takes them from where the stream stands.
        ("    type: u1", takes),
        ("    size: 1", takes),
        ("    size: n", takes),
        ("    size: 0 + 0", takes),
        ("    size-eos: true", takes),
        ("    type: strz", takes),
        ("    terminator: 0", takes),
        ("    type: one", takes),
        ("    io: _root._io\n    type: u1", there),
        ("    io: _root._io\n    type: one", there),
        ("    type: u1\n    repeat: expr\n    repeat-expr: n", takes),
        ("    type: u1\n    repeat: eos", takes),
        // What takes none, as many times as the place says, or as a plan
        // cannot count.
        ("    size: 0\n    repeat: eos", to_the_end),
        ("    type: empty\n    repeat: eos", to_the_end),
        (
            "    type: empty\n    repeat: until\n    repeat-until: _index == n",
            until,
        ),
    ];
    for (instance, expected) in cases {
        let source = source(&instance.replace("    ", "        "));
        // Nobody needs it: it is left unread, and what refused it is kept.
        let left = match expected {
            "lowered" => Vec::new(),
            construct => vec![format!("t::part/far <- t::part/far: {construct}")],
        };
        assert_eq!(unread(&source), left, "{instance}");
    }
    // A field needs it: it is read before the field, unless the field may
    // do without it. The description is refused then, by a name that says
    // so.
    let needed = |instance: &str, size: &str| {
        let field = format!("      - id: x\n        size: '{size}'\n    instances:\n      far:");
        source(instance).replace("    instances:\n      far:", &field)
    };
    let [always, perhaps] = ["far == [1] ? 1 : 0", "n == 1 and far == [1] ? 1 : 0"];
    assert_eq!(refused(&needed("        size: 1", always)), ["lowered"]);
    let may_not = "instance/with no position, asked for by a field that may not ask";
    assert_eq!(
        refused(&needed("        size: 1", perhaps)),
        [format!("t::part/far: {may_not}")]
    );
    let counted = needed("        size: 0\n        repeat: eos", "far.size");
    assert_eq!(refused(&counted), [format!("t::part/far: {to_the_end}")]);
    assert_eq!(refused(&needed("        size: 0", perhaps)), ["lowered"]);
}

#[test]
fn structures_that_take_no_byte_are_counted_and_the_count_is_bounded() {
    let source = described(
        "
seq:
  - id: n
    type: u4
instances:
  each:
    type: empty
    repeat: expr
    repeat-expr: n
types:
  empty:
    instances:
      zero:
        value: 0
",
    );
    assert_eq!(read(&source, &[3, 0, 0, 0]), r#"{"n":3,"each":[{},{},{}]}"#);
    assert_eq!(read(&source, &[0, 0, 0, 0]), r#"{"n":0,"each":[]}"#);
    // No byte says there cannot be four thousand million of them: the
    // engine gives up, it neither goes on nor crashes.
    let found = lowered(&source);
    let gave_up = plan::run(&found.plan, &[0xff; 4]);
    assert!(
        matches!(
            gave_up,
            Err(plan::Error::TooManySteps { .. } | plan::Error::TooManyFields)
        ),
        "{gave_up:?}"
    );
}

#[test]
fn a_structure_is_named_through_the_instance_that_reads_it() {
    // `map` is an instance of the first type: inside what it reads,
    // `_root.map.names` is the `names` of the map being read.
    let source = described(
        "
seq:
  - id: lead
    type: u1
instances:
  map:
    pos: 1
    type: map
types:
  raw:
    seq:
      - id: data
        size-eos: true
  map:
    seq:
      - id: n
        type: u1
      - id: list
        type: list
    instances:
      names:
        pos: 5
        size: 3
        type: raw
  list:
    seq:
      - id: at
        type: u1
    instances:
      name:
        io: _root.map.names._io
        pos: at
        size: _root.map.n
      again:
        io: _parent.names._io
        pos: 0
        size: _parent.n
",
    );
    assert_eq!(unread(&source), Vec::<String>::new());
    assert_eq!(
        read(&source, &[9, 2, 1, 12, 13, 14, 15, 16]),
        concat!(
            r#"{"lead":9,"map":{"n":2,"list":{"at":1,"name":"0f10","again":"0e0f"},"#,
            r#""names":{"data":"0e0f10"}}}"#
        )
    );
    // Two instances read the type: which map is named is not known, and
    // the first type is asked, while it reads the map.
    let twice = source.replace(
        "types:\n  raw:",
        "  other:\n    pos: 1\n    type: map\ntypes:\n  raw:",
    );
    let found = unread(&twice);
    assert!(
        found.contains(
            &"t::list/name <- t/map: instance/asked for by what is read in it".to_string()
        ),
        "{found:?}"
    );
}

#[test]
fn an_instance_that_its_own_keys_ask_for_is_defined_by_itself() {
    let source = described(
        "
seq:
  - id: lead
    type: u1
instances:
  a:
    pos: a
    type: u1
  b:
    pos: c
    type: u1
  c:
    value: b + 1
  d:
    pos: 0
    size: e
  e:
    pos: 0
    type: u1
    if: d == [9]
  f:
    value: g
  g:
    value: f
  h:
    pos: f
    type: u1
",
    );
    let itself = "instance/defined by itself";
    assert_eq!(
        unread(&source),
        [
            format!("t/a <- t/a: {itself}"),
            format!("t/b <- t/b: {itself}"),
            format!("t/d <- t/e: {itself}"),
            format!("t/e <- t/e: {itself}"),
            format!("t/h <- t/h: {itself}"),
        ]
    );
    // It is so whoever asks: here a structure that the sequence reads.
    let asked = described(
        "
seq:
  - id: kid
    type: kid
instances:
  a:
    pos: a
    type: u1
types:
  kid:
    seq:
      - id: v
        size: _parent.a
",
    );
    assert_eq!(refused(&asked), [format!("t/a: {itself}")]);
}

#[test]
fn an_instance_asked_for_by_what_is_read_in_it_is_read_once_it_is_whole() {
    // `name` is an instance of the header, which is read by `hdr`: the
    // stream it names is at a position that the header says. Kaitai reads
    // `name` when it is asked for, once the header is whole; the header is
    // handed what `name` needs once it is read to its end.
    let source = described(
        "
seq:
  - id: lead
    type: u1
instances:
  hdr:
    pos: 1
    type: hdr
  names:
    pos: hdr.at
    size: 2
    type: raw
types:
  raw:
    seq:
      - id: data
        size-eos: true
  hdr:
    seq:
      - id: at
        type: u1
    instances:
      name:
        io: _parent.names._io
        pos: 0
        size: 1
",
    );
    assert_eq!(unread(&source), [""; 0]);
    assert_eq!(
        found_in(&source, &[9, 2, 12, 13]),
        r#"{"lead":9,"hdr":{"at":2,"name":"0c"},"names":{"data":"0c0d"}}"#
    );
    // The same through a computed instance that stands for the header.
    let through = source
        .replace("    pos: hdr.at\n", "    pos: it.at\n")
        .replace("types:\n", "  it:\n    value: hdr\ntypes:\n");
    assert_eq!(unread(&through), [""; 0]);
    assert_eq!(
        found_in(&through, &[9, 2, 12, 13]),
        r#"{"lead":9,"hdr":{"at":2,"name":"0c"},"names":{"data":"0c0d"}}"#
    );
    // A computed instance that stands for the header is asked for first,
    // and then again by what the header reads.
    let standing = described(
        "
seq:
  - id: lead
    type: u1
  - id: x
    size: it.at
instances:
  hdr:
    pos: 1
    type: hdr
  it:
    value: hdr
types:
  hdr:
    seq:
      - id: at
        type: u1
    instances:
      name:
        pos: _parent.it.at
        type: u1
",
    );
    assert_eq!(unread(&standing), [""; 0]);
    assert_eq!(
        found_in(&standing, &[9, 2, 12, 13]),
        r#"{"lead":9,"x":"020c","hdr":{"at":2,"name":12}}"#
    );
}

#[test]
fn an_instance_asked_for_by_a_sequence_read_in_it_is_refused_by_a_name_of_its_own() {
    // When the sequence of the header asks for `name`, Kaitai cannot read
    // it either: the header is not read at all.
    let source = described(
        "
seq:
  - id: lead
    type: u1
instances:
  hdr:
    pos: 1
    type: hdr
  names:
    pos: hdr.at
    size: 2
    type: raw
types:
  raw:
    seq:
      - id: data
        size-eos: true
  hdr:
    seq:
      - id: at
        type: u1
    instances:
      name:
        io: _parent.names._io
        pos: 0
        size: 1
",
    );
    let inside = "instance/asked for by what is read in it";
    let eager = source.replace(
        "    instances:\n      name:",
        "      - id: x\n        size: 'name == [1] ? 1 : 0'\n    instances:\n      name:",
    );
    assert_eq!(
        unread(&eager),
        [
            format!("t/hdr <- t/names: {inside}"),
            format!("t/names <- t/names: {inside}"),
        ]
    );
}
