//! The streams that `io` names: lowered to plans, and the plans run on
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
        // A stream that is handed is a value: nothing hands one yet.
        ("stream", "instance/io that is a parameter"),
        ("'a == 1 ? _io : stream'", "instance/io that is a parameter"),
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
fn a_stream_of_decoded_bytes_is_not_read_from_outside() {
    // The elements are decoded: their streams are not those of the file,
    // and nothing is read across decoded streams.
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
        unread(&source),
        ["t/far <- t/blocks: process/decoded bytes read from outside"]
    );
}
