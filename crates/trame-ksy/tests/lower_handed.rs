//! Values that one structure needs from another: a division that is
//! handed down or given back, and a size asked of what another structure
//! reads. The plans are run on bytes by the reference engine.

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

/// What a plan finds in these bytes: the data, then each instance left
/// out; `no match` when it does not match.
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

fn sample(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/../trame-core/tests/data/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

/// A structure that gives a quotient back: `x` is as long as `value`
/// says, which names `part.share`, 8 divided by the byte of the part.
fn given(share: &str, value: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: part
    type: part
  - id: x
    size: '{value}'
types:
  part:
    seq:
      - id: n
        type: u1
    instances:
      share:
        value: '{share}'
"
    )
}

#[test]
fn a_quotient_given_back_is_no_match_by_zero_where_it_is_used() {
    let source = given("8 / n", "part.share");
    assert_eq!(
        read(&source, b"\x02abcd"),
        r#"{"part":{"n":2},"x":"61626364"}"#
    );
    // Rounded down.
    assert_eq!(read(&source, b"\x03ab"), r#"{"part":{"n":3},"x":"6162"}"#);
    assert_eq!(read(&source, b"\x09"), r#"{"part":{"n":9},"x":""}"#);
    // Kaitai stops on a division by zero: no match.
    assert_eq!(read(&source, b"\x00abcdefgh"), "no match");
    // The remainder too.
    let rest = given("7 % n", "part.share");
    assert_eq!(read(&rest, b"\x04abc"), r#"{"part":{"n":4},"x":"616263"}"#);
    assert_eq!(read(&rest, b"\x00abcdefgh"), "no match");
}

#[test]
fn a_quotient_given_back_by_zero_is_nothing_where_it_is_not_used() {
    // Kaitai works the value out only when it is asked for: a side of
    // `?:` that is not taken does not ask.
    let either = given("8 / n", "part.n == 0 ? 1 : part.share");
    assert_eq!(read(&either, b"\x00a"), r#"{"part":{"n":0},"x":"61"}"#);
    assert_eq!(read(&either, b"\x04ab"), r#"{"part":{"n":4},"x":"6162"}"#);
    // Nor does the right side of `and` and of `or` that the left decides.
    let and = given("8 / n", "(part.n != 0 and part.share == 4).to_i");
    assert_eq!(read(&and, b"\x00"), r#"{"part":{"n":0},"x":""}"#);
    assert_eq!(read(&and, b"\x02a"), r#"{"part":{"n":2},"x":"61"}"#);
    let or = given("8 / n", "(part.n == 0 or part.share == 4).to_i");
    assert_eq!(read(&or, b"\x00a"), r#"{"part":{"n":0},"x":"61"}"#);
    assert_eq!(read(&or, b"\x03"), r#"{"part":{"n":3},"x":""}"#);
    // A value that nothing uses fails nothing.
    let unused = given("8 / n", "1");
    assert_eq!(read(&unused, b"\x00a"), r#"{"part":{"n":0},"x":"61"}"#);
    // The structure that divides checks nothing: whoever uses the value
    // does.
    let plan = lowered(&either).plan;
    let rule = |name: &str| plan.rules.iter().find(|rule| rule.name == name);
    let (first, part) = (rule("t").unwrap(), rule("t::part").unwrap());
    assert!(!format!("{part:?}").contains("Check"), "{part:?}");
    assert_eq!(
        format!("{first:?}").matches("Check").count(),
        1,
        "{first:?}"
    );
}

#[test]
fn the_divisor_of_a_value_given_back_may_itself_divide() {
    let source = given("8 / (4 / n)", "part.share");
    assert_eq!(
        read(&source, b"\x02abcd"),
        r#"{"part":{"n":2},"x":"61626364"}"#
    );
    // 4 / 8 is 0, and 8 is divided by it.
    assert_eq!(read(&source, b"\x08abcdefgh"), "no match");
    assert_eq!(read(&source, b"\x00abcdefgh"), "no match");
    // Where the `if` of a computed instance does not hold, Kaitai does
    // not divide: nothing fails. The instance is a number all the same,
    // as everywhere in a plan: here 8 by 1.
    let under = given("8 / n", "part.guarded").replace(
        "        value: '8 / n'\n",
        "        value: '8 / n'\n      guarded:\n        value: 8 / n\n        if: n != 0\n",
    );
    assert_eq!(
        read(&under, b"\x00abcdefgh"),
        r#"{"part":{"n":0},"x":"6162636465666768"}"#
    );
    assert_eq!(read(&under, b"\x04ab"), r#"{"part":{"n":4},"x":"6162"}"#);
}

/// A structure that is handed a quotient from above: `per` is 8 divided
/// by the first byte, and the part reads that many bytes when its own
/// first byte is not zero.
const HANDED_DOWN: &str = "
meta:
  id: t
seq:
  - id: d
    type: u1
  - id: part
    type: part
instances:
  per:
    value: 8 / d
types:
  part:
    seq:
      - id: flag
        type: u1
      - id: n
        size: _parent.per
        if: flag != 0
";

#[test]
fn a_quotient_handed_down_is_no_match_by_zero_where_it_is_used() {
    assert_eq!(
        read(HANDED_DOWN, b"\x04\x01ab"),
        r#"{"d":4,"part":{"flag":1,"n":"6162"}}"#
    );
    assert_eq!(read(HANDED_DOWN, b"\x00\x01abcdefgh"), "no match");
    // The part does not come to use it.
    assert_eq!(
        read(HANDED_DOWN, b"\x00\x00"),
        r#"{"d":0,"part":{"flag":0}}"#
    );
    // The structure that hands it checks nothing, not even what always
    // holds: the part does, where it uses the value.
    let plan = lowered(HANDED_DOWN).plan;
    let rule = |name: &str| plan.rules.iter().find(|rule| rule.name == name);
    let (first, part) = (rule("t").unwrap(), rule("t::part").unwrap());
    assert!(!format!("{first:?}").contains("Check"), "{first:?}");
    assert_eq!(format!("{part:?}").matches("Check").count(), 1, "{part:?}");
    // Through a structure in between, which only hands it on.
    let through = HANDED_DOWN
        .replace("    type: part\n", "    type: middle\n")
        .replace(
            "types:\n",
            "types:\n  middle:\n    seq:\n      - id: part\n        type: part\n",
        )
        .replace("_parent.per", "_parent._parent.per");
    assert_eq!(
        read(&through, b"\x04\x01ab"),
        r#"{"d":4,"part":{"part":{"flag":1,"n":"6162"}}}"#
    );
    assert_eq!(read(&through, b"\x00\x01abcdefgh"), "no match");
    assert_eq!(
        read(&through, b"\x00\x00"),
        r#"{"d":0,"part":{"part":{"flag":0}}}"#
    );
    // And asked of the first structure by its name.
    let root = through.replace("_parent._parent.per", "_root.per");
    assert_eq!(read(&root, b"\x00\x01abcdefgh"), "no match");
    assert_eq!(
        read(&root, b"\x02\x01abcd"),
        r#"{"d":2,"part":{"part":{"flag":1,"n":"61626364"}}}"#
    );
}

#[test]
fn an_instance_placed_by_a_quotient_by_zero_is_left_out() {
    // Nothing asks for the instance where the sequence is read: a file
    // in which its place cannot be worked out is without it.
    let source = HANDED_DOWN.replace(
        "      - id: n\n        size: _parent.per\n        if: flag != 0\n",
        "    instances:\n      far:\n        pos: _parent.per\n        size: 1\n",
    );
    assert_eq!(
        read(&source, b"\x04\x01abc"),
        r#"{"d":4,"part":{"flag":1,"far":"61"}}"#
    );
    assert_eq!(
        read(&source, b"\x00\x01abc"),
        concat!(
            r#"{"d":0,"part":{"flag":1}}"#,
            "; part/far (t::part/far): its position cannot be worked out"
        )
    );
}

#[test]
fn what_is_read_at_a_place_that_divides_is_handed_like_a_quotient() {
    // The byte at 8 divided by the first one says how long `n` is.
    let source = "
meta:
  id: t
seq:
  - id: d
    type: u1
  - id: part
    type: part
instances:
  per:
    value: 8 / d
  far:
    pos: per
    type: u1
types:
  part:
    seq:
      - id: flag
        type: u1
      - id: n
        size: _root.far
        if: flag != 0
";
    assert_eq!(
        read(source, b"\x04\x01\x02ab"),
        r#"{"d":4,"part":{"flag":1,"n":"0261"},"far":2}"#
    );
    assert_eq!(read(source, b"\x00\x01\x02ab"), "no match");
    assert_eq!(
        read(source, b"\x00\x00\x02ab"),
        concat!(
            r#"{"d":0,"part":{"flag":0}}"#,
            "; far (t/far): its position cannot be worked out"
        )
    );
}

#[test]
fn an_element_whose_place_divides_is_not_there_by_zero() {
    // The value is given back whether it is used or not.
    let source = |value: &str| {
        format!(
            "
meta:
  id: t
seq:
  - id: header
    type: header
    size: 4
  - id: x
    size: '{value}'
types:
  header:
    seq:
      - id: n
        type: u1
      - id: a
        type: u1
        repeat: eos
    instances:
      third:
        value: a[6 / n]
"
        )
    };
    let used = source("header.third");
    assert_eq!(
        read(&used, b"\x03\x07\x08\x02ab"),
        r#"{"header":{"n":3,"a":[7,8,2]},"x":"6162"}"#
    );
    assert_eq!(read(&used, b"\x00\x07\x08\x02ab"), "no match");
    // Past the end of the array, as before.
    assert_eq!(read(&used, b"\x01\x07\x08\x02ab"), "no match");
    let unused = source("header.n == 0 ? 1 : header.third");
    assert_eq!(
        read(&unused, b"\x00\x07\x08\x02a"),
        r#"{"header":{"n":0,"a":[7,8,2]},"x":"61"}"#
    );
}

/// A sound file, as a description that divides in the structure of its
/// format: how many bytes a frame has is how many a second has divided
/// by the frames of a second.
const WAV: &str = "
meta:
  id: t
  endian: le
seq:
  - id: riff
    contents: RIFF
  - id: len
    type: u4
  - id: wave
    contents: WAVE
  - id: fmt_id
    contents: 'fmt '
  - id: len_fmt
    type: u4
  - id: fmt
    type: fmt
    size: len_fmt
  - id: data_id
    contents: data
  - id: len_data
    type: u4
  - id: frames
    size: fmt.frame
    repeat: expr
    repeat-expr: len_data / fmt.frame
types:
  fmt:
    seq:
      - id: format
        type: u2
      - id: channels
        type: u2
      - id: rate
        type: u4
      - id: bytes_per_second
        type: u4
    instances:
      frame:
        value: bytes_per_second / rate
";

#[test]
fn a_real_sound_file_is_cut_in_frames_by_a_quotient_given_back() {
    let wav = sample("tiny.wav");
    // 44100 frames a second and 176400 bytes: four bytes to a frame, and
    // four frames in the sixteen bytes of data.
    assert_eq!(
        read(WAV, &wav),
        concat!(
            r#"{"riff":"52494646","len":52,"wave":"57415645","fmt_id":"666d7420","#,
            r#""len_fmt":16,"fmt":{"format":1,"channels":2,"rate":44100,"#,
            r#""bytes_per_second":176400},"data_id":"64617461","len_data":16,"#,
            r#""frames":["0000ffff","e80318fc","ff7f0080","0c00f4ff"]}"#
        )
    );
    // With a rate of zero there is no frame to cut: no match.
    let mut silent = wav.clone();
    silent[24..28].fill(0);
    assert_eq!(read(WAV, &silent), "no match");
}

/// A file that ends with a record: where it starts is known from the
/// sizes of its fields, which are asked of the instance that reads it.
const FOOTER: &str = "
meta:
  id: t
  endian: le
seq:
  - id: a
    size: footer.tag._sizeof
  - id: b
    size: footer.len._sizeof
  - id: c
    size: footer._sizeof
  - id: d
    type: inner
instances:
  footer:
    pos: ofs_footer
    type: rec
  ofs_footer:
    value: _io.size - footer.tag._sizeof - footer.len._sizeof
  sized:
    pos: 0
    size: 5
    type: rec
types:
  rec:
    seq:
      - id: tag
        type: u1
      - id: len
        type: u2
  inner:
    seq:
      - id: e
        size: _root.sized._sizeof - _root.footer.len._sizeof
";

#[test]
fn a_size_is_asked_of_an_instance_read_like_a_field() {
    // 1 for the tag, 2 for the length, 3 for the record; the instance
    // with a size has that size, 5, whatever its type takes.
    assert_eq!(
        read(FOOTER, b"abbccc12345\x07\x02\x00"),
        concat!(
            r#"{"a":"61","b":"6262","c":"636363","d":{"e":"313233"},"#,
            r#""footer":{"tag":7,"len":2},"sized":{"tag":97,"len":25186}}"#
        )
    );
    // What has no size as a field of the sequence has none as an
    // instance: bytes to the end, a string to its terminator, a count
    // that is read, a field that may not be there.
    let sized = |instance: &str| {
        let source = format!(
            "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: x
    size: far._sizeof
instances:
  far:
    pos: 0
{instance}
  twice:
    value: n * 2
types:
  rec:
    seq:
      - id: tag
        type: u1
      - id: len
        type: u2
"
        );
        match refused(&source).as_slice() {
            [one] if one == "lowered" => "a size",
            [one] if one == "t/x: expr/_sizeof of what has no fixed size" => "none",
            other => panic!("{instance}: {other:?}"),
        }
    };
    for (instance, expected) in [
        ("    type: u4le", "a size"),
        ("    type: rec", "a size"),
        ("    size: 7", "a size"),
        (
            "    type: rec\n    repeat: expr\n    repeat-expr: 3",
            "a size",
        ),
        ("    size-eos: true", "none"),
        ("    type: rec\n    size-eos: true", "none"),
        ("    type: strz\n    encoding: ASCII", "none"),
        (
            "    type: rec\n    repeat: expr\n    repeat-expr: n",
            "none",
        ),
        ("    type: rec\n    repeat: eos", "none"),
        ("    type: rec\n    if: n == 1", "none"),
        ("    size: n", "none"),
    ] {
        assert_eq!(sized(instance), expected, "{instance}");
    }
    // A value that is computed is not read: it has no size, nor has a
    // field of a structure that is not found.
    let other = |named: &str| {
        let source = FOOTER.replace("footer.tag._sizeof\n", &format!("{named}._sizeof\n"));
        refused(&source)
    };
    let none = ["t/a: expr/_sizeof of what has no fixed size"];
    assert_eq!(other("footer.tag"), ["lowered"]);
    assert_eq!(other("ofs_footer"), none);
    assert_eq!(other("footer.nope"), none);
    assert_eq!(other("footer.tag.nope"), none);
    assert_eq!(other("nope.tag"), none);
}

/// A structure that says how long it is, in a type whose first field
/// takes no byte and is there only under a condition: `next` must be
/// past the structure, which is 1 + 2 bytes.
fn conditional(first: &str) -> String {
    format!(
        "
meta:
  id: t
  endian: le
seq:
  - id: entry
    type: entry
types:
  entry:
    seq:
{first}
      - id: kind
        type: u1
      - id: next
        type: u2
        valid:
          min: _sizeof
    instances:
      start:
        value: _io.pos
"
    )
}

#[test]
fn a_field_of_no_byte_under_a_condition_leaves_a_size() {
    let source = conditional("      - size: 0\n        if: start < 0");
    assert_eq!(
        read(&source, b"\x07\x03\x00"),
        r#"{"entry":{"kind":7,"next":3}}"#
    );
    assert_eq!(read(&source, b"\x07\x02\x00"), "no match");
    // The same where the condition holds: the field is there, and empty.
    let there = conditional("      - id: none\n        size: 0\n        if: start == 0");
    assert_eq!(
        read(&there, b"\x07\x03\x00"),
        r#"{"entry":{"none":"","kind":7,"next":3}}"#
    );
    assert_eq!(read(&there, b"\x07\x02\x00"), "no match");
    // No element is no byte either.
    let no_element = "      - id: none\n        type: u4\n        repeat: expr\n        \
                      repeat-expr: 0\n        if: start < 0";
    assert_eq!(
        read(&conditional(no_element), b"\x07\x03\x00"),
        r#"{"entry":{"kind":7,"next":3}}"#
    );
    // A field that takes a byte where it is there has no size: the
    // structure is one byte longer with it.
    let none = ["t::entry/next: expr/_sizeof of what has no fixed size"];
    let a_byte = conditional("      - id: one\n        size: 1\n        if: start < 0");
    assert_eq!(refused(&a_byte), none);
    let read_size = conditional("      - id: one\n        type: u1\n        if: start < 0");
    assert_eq!(refused(&read_size), none);
    // Nor has a field of no byte that ends a byte bits began: the
    // structure is 16 bits with it and 12 without.
    let after_bits = conditional(
        "      - id: half\n        type: b4\n      - size: 0\n        if: start < 0\n      \
         - id: other\n        type: b4",
    );
    assert_eq!(
        refused(&after_bits.replace("min: _sizeof", "min: sizeof<entry>")),
        ["t::entry/next: expr/sizeof of what has no fixed size"]
    );
    assert_eq!(refused(&after_bits), none);
    // On a whole byte it ends nothing.
    let whole = conditional(
        "      - id: half\n        type: b4\n      - id: other\n        type: b4\n      \
         - size: 0\n        if: start < 0",
    );
    assert_eq!(
        read(&whole, b"\x21\x07\x04\x00"),
        r#"{"entry":{"half":2,"other":1,"kind":7,"next":4}}"#
    );
    assert_eq!(read(&whole, b"\x21\x07\x03\x00"), "no match");
}

/// An archive, read from its end: the last record is where the size of
/// the file less the sizes of its fields says, and the first member says
/// where its bytes are from its own size.
const ZIP: &str = "
meta:
  id: t
  endian: le
instances:
  ofs_end:
    value: _io.size - end.magic._sizeof - end.body._sizeof
  end:
    pos: ofs_end
    type: end
  first:
    pos: 0
    type: member
types:
  end:
    seq:
      - id: magic
        contents: [0x50, 0x4b, 5, 6]
      - id: body
        type: end_body
  end_body:
    seq:
      - id: disk
        type: u2
      - id: disk_of_directory
        type: u2
      - id: entries_here
        type: u2
      - id: entries
        type: u2
      - id: len_directory
        type: u4
      - id: ofs_directory
        type: u4
      - id: len_comment
        type: u2
  member:
    seq:
      - size: 0
        if: start < 0
      - id: magic
        contents: [0x50, 0x4b, 3, 4]
      - id: version
        type: u2
      - id: flags
        type: u2
      - id: method
        type: u2
      - id: time
        type: u2
      - id: date
        type: u2
      - id: crc
        type: u4
      - id: len_packed
        type: u4
      - id: len_plain
        type: u4
      - id: len_name
        type: u2
      - id: len_extra
        type: u2
    instances:
      start:
        value: _io.pos
      body:
        pos: start + _sizeof + len_name + len_extra
        size: len_packed
";

#[test]
fn a_real_archive_is_read_from_its_end_by_the_sizes_of_what_is_there() {
    assert_eq!(
        read(ZIP, &sample("tiny.zip")),
        concat!(
            r#"{"end":{"magic":"504b0506","body":{"disk":0,"disk_of_directory":0,"#,
            r#""entries_here":2,"entries":2,"len_directory":123,"ofs_directory":125,"#,
            r#""len_comment":0}},"first":{"magic":"504b0304","version":20,"flags":0,"#,
            r#""method":0,"time":0,"date":33,"crc":2964715209,"len_packed":13,"#,
            r#""len_plain":13,"len_name":9,"len_extra":0,"#,
            r#""body":"68656c6c6f2c207472616d650a"}}"#
        )
    );
}
