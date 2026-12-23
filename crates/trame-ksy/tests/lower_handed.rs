//! Values that one structure needs from another, or from itself at
//! another time: a division that is handed down or given back, a size
//! asked of what another structure reads, a field that is read after the
//! structure that asks for it, and an element of the array that the
//! structure that asks for it is in. The plans are run on bytes by the
//! reference engine.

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

/// The instances a plan leaves unread, each with what was refused of it.
fn unread(lowered: &Lowered) -> Vec<String> {
    let told = |(name, why): (&String, &Vec<Unsupported>)| {
        let why: Vec<String> = why.iter().map(Unsupported::to_string).collect();
        format!("{name} <- {}", why.join("; "))
    };
    let both = lowered.unread.iter().zip(&lowered.why_unread);
    both.map(told).collect()
}

/// A structure `a` that is read before the byte `n`, and is written with
/// what `part` says: types, from `part` on.
fn before_n(part: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: a
    type: part
  - id: n
    type: u1
types:
  part:
{part}"
    )
}

/// A part of one byte with an instance `far`.
fn far(instance: &str) -> String {
    before_n(&format!(
        "    seq:
      - id: x
        type: u1
    instances:
      far:
{instance}"
    ))
}

#[test]
fn an_instance_is_handed_a_field_that_is_read_after_its_structure() {
    // Kaitai reads an instance when it is asked for (guide, 4.13:
    // instances are lazy), and nothing asks for this one where sequences
    // are read: `n` is read by then.
    let source = far("        pos: _parent.n\n        type: u1\n");
    assert_eq!(
        read(&source, b"\x05\x03\xaa\xbb\xcc"),
        r#"{"a":{"x":5,"far":187},"n":3}"#
    );
    assert_eq!(
        read(&source, b"\x05\x02\xaa\xbb\xcc"),
        r#"{"a":{"x":5,"far":170},"n":2}"#
    );
    // A place that is not in the file: the file is without the instance.
    assert_eq!(
        read(&source, b"\x05\x09\xaa"),
        concat!(
            r#"{"a":{"x":5},"n":9}"#,
            "; a/far (t::part/far): its position is not in its stream"
        )
    );
    // The bytes of the structure are read once more, ahead and without
    // moving, for what it hands: a file that ends before `n` is no match.
    assert_eq!(read(&source, b"\x05"), "no match");
    // The type the instance reads may ask for it in its own sequence: that
    // sequence is read when the instance is.
    let typed = format!(
        "{}  leaf:\n    seq:\n      - id: y\n        size: _parent._parent.n\n",
        far("        pos: _parent.n\n        type: leaf\n")
    );
    assert_eq!(
        read(&typed, b"\x05\x02\xaa\xbb\xcc"),
        r#"{"a":{"x":5,"far":{"y":"aabb"}},"n":2}"#
    );
    assert_eq!(
        read(&typed, b"\x05\x02\xaa"),
        concat!(
            r#"{"a":{"x":5},"n":2}"#,
            "; a/far (t::part/far): the bytes at its position do not match"
        )
    );
}

#[test]
fn a_field_read_later_is_handed_through_the_structures_between() {
    // Two structures deep, each asked a field that comes after it: `m`
    // after `b`, and `n` after `a`.
    let source = "
meta:
  id: t
seq:
  - id: a
    type: outer
  - id: n
    type: u1
types:
  outer:
    seq:
      - id: b
        type: inner
      - id: m
        type: u1
  inner:
    seq:
      - id: x
        type: u1
    instances:
      far:
        pos: _parent.m
        type: u1
      farther:
        pos: _parent._parent.n
        type: u1
";
    assert_eq!(
        read(source, b"\x09\x03\x04\xbb\xcc"),
        r#"{"a":{"b":{"x":9,"far":187,"farther":204},"m":3},"n":4}"#
    );
    // A type that is inside itself asks the first type, which is not.
    let nested = before_n(
        "    seq:
      - id: x
        type: u1
      - id: more
        type: part
        if: x != 0
    instances:
      far:
        pos: _root.n
        type: u1
",
    );
    assert_eq!(
        read(&nested, b"\x01\x00\x03\xdd\xee"),
        r#"{"a":{"x":1,"more":{"x":0,"far":221},"far":221},"n":3}"#
    );
}

#[test]
fn an_instance_is_handed_what_a_later_structure_or_array_holds() {
    // What comes after the part: a structure, and an array of offsets.
    let source = "
meta:
  id: t
seq:
  - id: a
    type: part
  - id: head
    type: head
  - id: ofs
    type: u1
    repeat: expr
    repeat-expr: head.count
types:
  head:
    seq:
      - id: count
        type: u1
      - id: marks
        type: u1
        repeat: expr
        repeat-expr: 2
  part:
    seq:
      - id: x
        type: u1
    instances:
      count:
        pos: _parent.ofs.size
        type: u1
      second:
        pos: _parent.ofs[1]
        type: u1
      of_head:
        pos: _parent.head.count + 1
        type: u1
      of_marks:
        pos: _parent.head.marks[1]
        type: u1
";
    // Three offsets: the byte at 3, the byte at the second offset, the
    // byte at 4, and the byte at the second mark.
    assert_eq!(
        read(source, b"\x09\x03\x06\x02\x05\x00\x02"),
        concat!(
            r#"{"a":{"x":9,"count":2,"second":9,"of_head":5,"of_marks":6},"#,
            r#""head":{"count":3,"marks":[6,2]},"ofs":[5,0,2]}"#
        )
    );
    // One offset: there is no second, and the file is without what it
    // places.
    assert_eq!(
        read(source, b"\x09\x01\x06\x02\x05"),
        concat!(
            r#"{"a":{"x":9,"count":1,"of_head":6,"of_marks":6},"#,
            r#""head":{"count":1,"marks":[6,2]},"ofs":[5]}"#,
            "; a/second (t::part/second): its position cannot be worked out"
        )
    );
}

#[test]
fn what_is_not_known_in_the_run_ahead_is_not_read_there() {
    // A list of nodes, each at the place the one before it says, and the
    // first where `n` says. In the run ahead `n` is not known: a list
    // read then from any other place could be one that never ends, as
    // the one that starts at the first byte here, and that is an error.
    let source = format!(
        "{}  node:
    seq:
      - id: next
        type: u1
    instances:
      more:
        pos: next
        type: node
        if: next != 0
",
        far("        pos: _parent.n\n        type: node\n")
    );
    assert_eq!(
        read(&source, b"\x05\x02\x04\x00\x03\x05"),
        concat!(
            r#"{"a":{"x":5,"far":{"next":4,"more":{"next":3,"more":{"next":0}}}},"#,
            r#""n":2}"#
        )
    );
}

#[test]
fn a_sequence_is_not_handed_a_field_that_is_read_later() {
    // Where a sequence is read Kaitai has nothing yet of a field that
    // comes later: that stays refused, by name.
    let not_yet = ["t/a: expr/field that is not read yet"];
    let sequence = before_n("    seq:\n      - id: x\n        size: _parent.n\n");
    assert_eq!(refused(&sequence), not_yet);
    // The same two structures deep.
    let deep = before_n(
        "    seq:
      - id: inner
        type: leaf
  leaf:
    seq:
      - id: y
        size: _parent._parent.n
",
    );
    assert_eq!(refused(&deep), not_yet);
    // An instance that the sequence names is read where the sequence is.
    let named = before_n(
        "    seq:
      - id: x
        type: u1
      - id: y
        size: far
    instances:
      far:
        pos: _parent.n
        type: u1
",
    );
    assert_eq!(refused(&named), not_yet);
    // So is one that is asked of the structure by whoever reads it, though
    // Kaitai would read this one, which is asked for after `n`: a plan
    // works out what a structure gives back where the structure is read.
    let given = far("        pos: _parent.n\n        type: u1\n")
        .replace("types:\n", "  - id: tail\n    size: a.far\ntypes:\n");
    assert_eq!(refused(&given), not_yet);
    // A field of the same sequence, as before.
    let own = "
meta:
  id: t
seq:
  - id: x
    size: n
  - id: n
    type: u1
";
    assert_eq!(refused(own), ["t/x: expr/field that is not read yet"]);
}

/// A sound file whose format has two instances read in the stream of the
/// data, a field that comes after the format: the first frame and the
/// last one, which is placed by the size of the data, read later too.
const FRAMES: &str = "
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
  - id: data
    type: frames
    size: len_data
types:
  fmt:
    seq:
      - id: head
        size: 12
      - id: frame
        type: u2
      - id: bits
        type: u2
    instances:
      first:
        io: _parent.data._io
        pos: 0
        size: frame
      last:
        io: _parent.data._io
        pos: _parent.len_data - frame
        size: frame
  frames:
    seq:
      - id: all
        size-eos: true
";

#[test]
fn a_real_sound_file_gives_its_format_the_frames_that_are_read_after_it() {
    // As the names of `instance_io_user` in Kaitai's suite, which are read
    // in the stream of a field that comes after the entries.
    let wav = sample("tiny.wav");
    assert_eq!(
        read(FRAMES, &wav),
        concat!(
            r#"{"riff":"52494646","len":52,"wave":"57415645","fmt_id":"666d7420","#,
            r#""len_fmt":16,"fmt":{"head":"0100020044ac000010b10200","frame":4,"#,
            r#""bits":16,"first":"0000ffff","last":"0c00f4ff"},"#,
            r#""data_id":"64617461","len_data":16,"#,
            r#""data":{"all":"0000ffffe80318fcff7f00800c00f4ff"}}"#
        )
    );
    // Frames longer than the data: the file is without both.
    let mut long = wav.clone();
    long[32] = 17;
    let found = read(FRAMES, &long);
    assert!(found.contains(r#""frame":17,"bits":16},"#), "{found}");
    assert!(
        found.ends_with(concat!(
            "; fmt/first (t::fmt/first): the bytes at its position do not match",
            "; fmt/last (t::fmt/last): its position is not in its stream"
        )),
        "{found}"
    );
}

/// Names read in a stream that an instance reads, where rows of another
/// instance say: each row asks the first type for that stream, which is
/// read once the rows are.
const NAMES: &str = "
meta:
  id: t
seq:
  - id: header
    type: head
types:
  head:
    seq:
      - id: n
        type: u1
      - id: idx
        type: u1
    instances:
      rows:
        pos: 2
        type: row
        repeat: expr
        repeat-expr: n
      names:
        pos: rows[idx].ofs
        size: rows[idx].len
        type: strs
  row:
    seq:
      - id: ofs_name
        type: u1
      - id: ofs
        type: u1
      - id: len
        type: u1
    instances:
      name:
        io: _root.header.names._io
        pos: ofs_name
        type: strz
        encoding: ASCII
  strs:
    seq:
      - id: all
        size-eos: true
";

#[test]
fn a_value_that_waits_for_an_instance_is_handed_once_the_instance_is_read() {
    // The stream of `names` is placed by the rows, which are being read
    // when it is handed to them: it is handed once they are read.
    assert_eq!(
        read(NAMES, b"\x02\x01\x00\x08\x02\x03\x08\x06AB\0CD\0"),
        concat!(
            r#"{"header":{"n":2,"idx":1,"rows":[{"ofs_name":0,"ofs":8,"len":2,"#,
            r#""name":"AB"},{"ofs_name":3,"ofs":8,"len":6,"name":"CD"}],"#,
            r#""names":{"all":"414200434400"}}}"#
        )
    );
    // A row that is not there: no stream, and no name in any row.
    let found = read(NAMES, b"\x02\x05\x00\x08\x02\x03\x08\x06AB\0CD\0");
    assert!(
        found.starts_with(r#"{"header":{"n":2,"idx":5,"rows":[{"ofs_name":0,"ofs":8,"len":2},"#)
    );
    assert!(
        found.contains("; header/rows/0/name (t::row/name): "),
        "{found}"
    );
    assert!(
        found.contains("; header/rows/1/name (t::row/name): "),
        "{found}"
    );
}

#[test]
fn a_type_inside_itself_that_hands_a_field_read_later_is_refused_by_name() {
    // A structure that hands what it has not read yet reads itself ahead
    // first: twice in all. Inside itself that would be twice at each
    // level, which the file would choose: refused.
    let source = before_n(
        "    seq:
      - id: x
        type: u1
      - id: sub
        type: part
        if: x != 0
      - id: m
        type: u1
    instances:
      far:
        pos: _parent.as<part>.m
        type: u1
        if: _parent.as<part>.x != 0
",
    );
    let found = lowered(&source);
    let why = "t::part: expr/field that is read later, in a structure inside itself";
    assert_eq!(unread(&found), [format!("t::part/far <- {why}")]);
    // The rest is read, and no deeper for it.
    assert_eq!(
        self::found(&found, b"\x01\x00\x07\x08\x09"),
        r#"{"a":{"x":1,"sub":{"x":0,"m":7},"m":8},"n":9}"#
    );
}

/// A part whose instance is placed by `v0`, the first of `count` values
/// of the first type that are each the next one, the last being `last`.
fn chain(count: usize, last: &str) -> String {
    let mut source = String::from(
        "
meta:
  id: t
seq:
  - id: d
    type: u1
  - id: a
    type: part
  - id: n
    type: u1
instances:
",
    );
    for at in 0..count {
        let next = match at + 1 == count {
            true => last.to_string(),
            false => format!("v{}", at + 1),
        };
        source.push_str(&format!("  v{at}:\n    value: '{next}'\n"));
    }
    source.push_str(
        "types:
  part:
    seq:
      - id: x
        type: u1
    instances:
      far:
        pos: _parent.v0
        type: u1
",
    );
    source
}

/// Whether the first type of a description reads itself ahead for what it
/// hands.
fn ahead(source: &str) -> bool {
    let plan = lowered(source).plan;
    let first = plan.rules.iter().find(|rule| rule.params > 0).unwrap();
    format!("{:?}", first.body).contains("Ahead(Call")
}

#[test]
fn how_far_a_handed_value_is_looked_at_has_a_bound() {
    // A value written with what is read already is handed as it is: no
    // run ahead. Sixteen instances are looked at to know it.
    let near = chain(16, "d + 1");
    assert!(!ahead(&near));
    assert_eq!(
        read(&near, b"\x02\x05\x09\xcc"),
        r#"{"d":2,"a":{"x":5,"far":204},"n":9}"#
    );
    // Past that the value is taken to wait, and handed by a run ahead:
    // the same data.
    let far = chain(17, "d + 1");
    assert!(ahead(&far));
    assert_eq!(
        read(&far, b"\x02\x05\x09\xcc"),
        r#"{"d":2,"a":{"x":5,"far":204},"n":9}"#
    );
    // One that does wait, for `n`.
    let waits = chain(3, "n");
    assert!(ahead(&waits));
    assert_eq!(
        read(&waits, b"\x02\x05\x03\xcc"),
        r#"{"d":2,"a":{"x":5,"far":204},"n":3}"#
    );
    // Values that are each other are an error of their own, not a crash.
    let circle = chain(2, "v0");
    let found = lowered(&circle);
    assert_eq!(
        unread(&found),
        ["t::part/far <- t: instance/defined by itself"]
    );
}

/// Offsets, one more than there are bodies: a body goes from its offset
/// to the next one, which the element after it holds.
const OFFSETS: &str = "
meta:
  id: t
  endian: le
seq:
  - id: num
    type: u2
  - id: items
    type: item(_index, _index < num)
    repeat: expr
    repeat-expr: num + 1
types:
  item:
    params:
      - id: idx
        type: s4
      - id: has_body
        type: bool
    seq:
      - id: ofs
        type: u2
    instances:
      len:
        value: _parent.items[idx + 1].ofs - ofs
        if: has_body
      body:
        pos: ofs
        size: len
        if: has_body
";

#[test]
fn an_element_asks_for_the_one_after_it_once_the_array_is_read() {
    // The guide (7.11) has an element ask for the one before it in a
    // value. The one after it is asked for the same way: by an instance,
    // which Kaitai reads when it is asked for (4.13), the array read.
    assert_eq!(
        read(
            OFFSETS,
            b"\x02\x00\x08\x00\x0a\x00\x0d\x00\xaa\xbb\xcc\xdd\xee"
        ),
        concat!(
            r#"{"num":2,"items":[{"ofs":8,"body":"aabb"},"#,
            r#"{"ofs":10,"body":"ccddee"},{"ofs":13}]}"#
        )
    );
    // An offset that is before the one it ends: no body is that long.
    assert_eq!(
        read(OFFSETS, b"\x01\x00\x07\x00\x06\x00\xaa"),
        concat!(
            r#"{"num":1,"items":[{"ofs":7},{"ofs":6}]}"#,
            "; items/0/body (t::item/body): the bytes at its position do not match"
        )
    );
    // The file is no match where the array is not whole, as before.
    assert_eq!(read(OFFSETS, b"\x02\x00\x08\x00\x0a\x00\x0d"), "no match");
}

#[test]
fn a_long_array_of_elements_that_each_ask_for_the_next_is_read_whole() {
    // An element that is read again for the one before it is read for
    // what it gives alone: its own body is not, nor the element after it
    // for that body, and so on to the end of the array.
    let count = 1500_usize;
    let first = 2 + 2 * (count + 1);
    let mut input = (count as u16).to_le_bytes().to_vec();
    for at in 0..=count {
        // Bodies of one byte and of two bytes in turn.
        let ofs = first + at + at / 2;
        input.extend((ofs as u16).to_le_bytes());
    }
    let body = |at: usize| match at % 2 {
        0 => format!("{:02x}", at % 251),
        _ => format!("{:02x}{:02x}", at % 251, 255 - at % 251),
    };
    for at in 0..count {
        input.extend(hex(&body(at)));
    }
    let lowered = lowered(OFFSETS);
    assert_eq!(lowered.unread, Vec::<String>::new());
    let found = found(&lowered, &input);
    let mut wanted = format!(r#"{{"num":{count},"items":["#);
    for at in 0..count {
        let ofs = first + at + at / 2;
        wanted.push_str(&format!(r#"{{"ofs":{ofs},"body":"{}"}},"#, body(at)));
    }
    let end = first + count + count / 2;
    wanted.push_str(&format!(r#"{{"ofs":{end}}}]}}"#));
    assert_eq!(found, wanted);
}

/// The bytes that two hexadecimal digits each say.
fn hex(digits: &str) -> Vec<u8> {
    let byte = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).unwrap();
    (0..digits.len()).step_by(2).map(byte).collect()
}

/// Parts read until one that is not there, or the fourth: a part ends
/// where the next one starts, and the last one where the file ends. The
/// last is the one that the size of the array says, or the one before a
/// part that is not there.
const PARTS: &str = "
meta:
  id: t
seq:
  - id: parts
    type: part(_index)
    repeat: until
    repeat-until: _index >= 3 or not _.present
types:
  part:
    params:
      - id: idx
        type: u1
    seq:
      - id: ofs
        type: u1
    instances:
      present:
        value: ofs != 0
      is_last:
        value: (idx == _parent.parts.size - 1) or (not _parent.parts[idx + 1].present)
        if: present
      len:
        value: 'is_last ? _root._io.size - ofs : _parent.parts[idx + 1].ofs - ofs'
        if: present
      body:
        pos: ofs
        size: len
        if: present
";

#[test]
fn the_last_element_is_told_by_the_size_of_the_array_or_by_the_one_after() {
    // The array ends by a part that is not there: the one before it is
    // the last.
    assert_eq!(
        read(PARTS, b"\x04\x06\x00\xff\xaa\xbb\xcc\xdd"),
        concat!(
            r#"{"parts":[{"ofs":4,"body":"aabb"},{"ofs":6,"body":"ccdd"},"#,
            r#"{"ofs":0}]}"#
        )
    );
    // The array ends full: the fourth part is the last, and there is no
    // part after it to ask. The left side of `or` decides, and the right
    // one is not worked out.
    assert_eq!(
        read(PARTS, b"\x04\x05\x06\x07\xaa\xbb\xcc\xdd"),
        concat!(
            r#"{"parts":[{"ofs":4,"body":"aa"},{"ofs":5,"body":"bb"},"#,
            r#"{"ofs":6,"body":"cc"},{"ofs":7,"body":"dd"}]}"#
        )
    );
}

/// An array of `count` elements, each with what `item` says.
fn items(count: &str, item: &str) -> String {
    format!(
        "
meta:
  id: t
seq:
  - id: n
    type: u1
  - id: items
    type: item
{count}types:
  item:
{item}"
    )
}

#[test]
fn the_size_of_an_array_asked_for_later_is_what_it_is_in_the_end() {
    // The guide says of `size` that it is the number of elements, and
    // not what an element that asks while the array is read is told.
    // Chosen: an instance that nothing asks for where sequences are read
    // is asked for once all is read (4.13), so it is told the size of the
    // whole array, each element the same.
    let by_count = "    repeat: expr\n    repeat-expr: n\n";
    let far = "    seq:
      - id: x
        type: u1
    instances:
      count:
        value: _parent.items.size
      far:
        pos: count
        type: u1
";
    assert_eq!(
        read(&items(by_count, far), b"\x03\x0a\x0b\x0c"),
        r#"{"n":3,"items":[{"x":10,"far":12},{"x":11,"far":12},{"x":12,"far":12}]}"#
    );
    // A count that is said before the first element is worked out again
    // where it is handed: nothing is read ahead for it.
    assert!(!ahead(&items(by_count, far)));
    // Not under a condition, where the array may not be read at all.
    let under_if = "    repeat: expr\n    repeat-expr: n\n    if: n != 9\n";
    assert!(ahead(&items(under_if, far)));
    assert_eq!(
        read(&items(under_if, far), b"\x03\x0a\x0b\x0c"),
        r#"{"n":3,"items":[{"x":10,"far":12},{"x":11,"far":12},{"x":12,"far":12}]}"#
    );
    assert_eq!(read(&items(under_if, far), b"\x09\x0a"), r#"{"n":9}"#);
    // A count that depends on where it is worked out is not worked out
    // again: here it is what is left of the stream before the array.
    let by_place = "    repeat: expr\n    repeat-expr: _io.size - _io.pos\n";
    assert!(ahead(&items(by_place, far)));
    assert_eq!(
        read(&items(by_place, far), b"\x09\x0a\x0b\x0c"),
        r#"{"n":9,"items":[{"x":10,"far":12},{"x":11,"far":12},{"x":12,"far":12}]}"#
    );
    // An array that ends where its stream does: its size is known once it
    // is read, and that is read ahead.
    let to_the_end = "    repeat: eos\n";
    assert!(ahead(&items(to_the_end, far)));
    assert_eq!(
        read(&items(to_the_end, far), b"\x09\x0a\x0b\x0c"),
        r#"{"n":9,"items":[{"x":10,"far":12},{"x":11,"far":12},{"x":12,"far":12}]}"#
    );
    // An array that ends by what an element says.
    let until = "    repeat: until\n    repeat-until: _.x == 0\n";
    assert_eq!(
        read(&items(until, far), b"\x09\x0a\x00\x0c"),
        r#"{"n":9,"items":[{"x":10,"far":0},{"x":0,"far":0}]}"#
    );
    // Where a sequence is read, it is the size so far, as before: each
    // `x` is as long as there are elements before it. The instance of the
    // same element is told the size in the end.
    let both = "    seq:
      - id: x
        size: _parent.items.size
    instances:
      far:
        pos: _parent.items.size
        type: u1
";
    assert_eq!(
        read(&items(by_count, both), b"\x03\x0a\x0b\x0b\x0c\x0c\x0c"),
        concat!(
            r#"{"n":3,"items":[{"x":"","far":11},{"x":"0a","far":11},"#,
            r#"{"x":"0b0b","far":11}]}"#
        )
    );
}

#[test]
fn an_element_named_by_its_number_is_asked_for_once_the_array_is_read() {
    let by_count = "    repeat: expr\n    repeat-expr: n\n";
    // The last of three, which the first two are read before: its byte
    // is 2, and the byte at 2 is 1.
    let last = "    seq:
      - id: x
        type: u1
    instances:
      far:
        pos: _parent.items[2].x
        type: u1
";
    assert_eq!(
        read(&items(by_count, last), b"\x03\x00\x01\x02"),
        r#"{"n":3,"items":[{"x":0,"far":1},{"x":1,"far":1},{"x":2,"far":1}]}"#
    );
    // The last one: of the whole array, not of what is read so far.
    let the_last = "    seq:
      - id: x
        type: u1
    instances:
      far:
        pos: _parent.items.last.x
        type: u1
";
    assert_eq!(
        read(&items(by_count, the_last), b"\x03\x01\x02\x00"),
        r#"{"n":3,"items":[{"x":1,"far":3},{"x":2,"far":3},{"x":0,"far":3}]}"#
    );
    // One that the element itself chooses: after it, before it, or not
    // there at all, which the file is without.
    let chosen = "    seq:
      - id: x
        type: u1
    instances:
      far:
        pos: _parent.items[x].x
        type: u1
";
    assert_eq!(
        read(&items(by_count, chosen), b"\x03\x02\x00\x07"),
        concat!(
            r#"{"n":3,"items":[{"x":2},{"x":0,"far":0},{"x":7}]}"#,
            "; items/0/far (t::item/far): its position is not in its stream",
            "; items/2/far (t::item/far): its position cannot be worked out"
        )
    );
}

#[test]
fn an_element_is_asked_for_through_what_is_between_and_for_what_it_reads() {
    // By a structure inside the element.
    let through = "
meta:
  id: t
seq:
  - id: items
    type: item(_index)
    repeat: expr
    repeat-expr: 3
types:
  item:
    params:
      - id: idx
        type: s4
    seq:
      - id: ofs
        type: u1
      - id: tail
        type: tail(idx)
  tail:
    params:
      - id: idx
        type: s4
    seq:
      - id: flag
        type: u1
    instances:
      body:
        pos: _parent._parent.items[idx + 1].ofs
        type: u1
        if: idx < 2
";
    assert_eq!(
        read(through, b"\x06\x00\x07\x00\x08\x00\xa6\xa7\xa8"),
        concat!(
            r#"{"items":[{"ofs":6,"tail":{"flag":0,"body":167}},"#,
            r#"{"ofs":7,"tail":{"flag":0,"body":168}},{"ofs":8,"tail":{"flag":0}}]}"#
        )
    );
    // For an instance of the element after: that one is read when the
    // element is read again, as it is asked for, and the one that asks is
    // not.
    let instance = "
meta:
  id: t
seq:
  - id: items
    type: item(_index)
    repeat: expr
    repeat-expr: 3
types:
  item:
    params:
      - id: idx
        type: s4
    seq:
      - id: ofs
        type: u1
    instances:
      mark:
        pos: ofs
        type: u1
      body:
        pos: _parent.items[idx + 1].mark
        type: u1
        if: idx < 2
";
    assert_eq!(
        read(instance, b"\x03\x04\x05\x06\x07\x08\xa6\xa7\xa8"),
        concat!(
            r#"{"items":[{"ofs":3,"mark":6,"body":167},"#,
            r#"{"ofs":4,"mark":7,"body":168},{"ofs":5,"mark":8}]}"#
        )
    );
}

#[test]
fn an_element_read_again_for_its_values_reads_no_further() {
    // An element of the first array asks for the one after it, and has a
    // link that reads an element of the second array again. Those ask for
    // an element of the first array where their sequence is read: it is
    // read again for its offset alone, without its link, or reading it
    // would never end.
    let source = "
meta:
  id: t
seq:
  - id: items
    type: item(_index)
    repeat: expr
    repeat-expr: 2
  - id: es
    type: e
    repeat: expr
    repeat-expr: 2
types:
  item:
    params:
      - id: idx
        type: s4
    seq:
      - id: ofs
        type: u1
    instances:
      body:
        pos: _parent.items[idx + 1].ofs
        type: u1
        if: idx < 1
      link:
        pos: 0
        type: reader(idx)
  reader:
    params:
      - id: i
        type: s4
    seq:
      - id: r
        size: _parent._parent.es[i].v
  e:
    seq:
      - id: v
        type: u1
      - id: pad
        size: _parent.items[v].ofs
";
    assert_eq!(
        read(source, b"\x01\x03\x01\xaa\xbb\xcc\x00\xdd"),
        concat!(
            r#"{"items":[{"ofs":1,"body":170,"link":{"r":"01"}},"#,
            r#"{"ofs":3,"link":{"r":""}}],"#,
            r#""es":[{"v":1,"pad":"aabbcc"},{"v":0,"pad":"dd"}]}"#
        )
    );
}

#[test]
fn an_element_asked_for_where_sequences_are_read_stays_refused() {
    let asked = |size: &str| {
        format!(
            "
meta:
  id: t
seq:
  - id: items
    type: item(_index)
    repeat: expr
    repeat-expr: 3
types:
  item:
    params:
      - id: idx
        type: s4
    seq:
      - id: ofs
        type: u1
      - id: pad
        size: '{size}'
"
        )
    };
    // The one before: reading it again would read again the one before
    // it, back to the first.
    let again = ["t::item/pad: expr/element read again inside itself"];
    assert_eq!(
        refused(&asked("idx == 0 ? 0 : _parent.items[idx - 1].ofs")),
        again
    );
    // The one after, which Kaitai has not read yet: a plan does not know
    // which side of the element a number is, and says the same.
    assert_eq!(refused(&asked("_parent.items[idx + 1].ofs")), again);
}

/// The chunks of a picture, each with the body of the chunk after it,
/// which is as long as that chunk says: the last has none, and is told
/// by the size of the array, known once the stream is read to its end.
const CHUNKS: &str = "
meta:
  id: t
  endian: be
seq:
  - id: magic
    size: 8
  - id: chunks
    type: chunk(_index, _io.pos)
    repeat: eos
types:
  chunk:
    params:
      - id: idx
        type: s4
      - id: ofs
        type: s4
    seq:
      - id: len
        type: u4
      - id: kind
        type: str
        size: 4
        encoding: ASCII
      - id: body
        size: len
      - id: crc
        type: u4
    instances:
      next:
        pos: ofs + len + 20
        size: _parent.chunks[idx + 1].len
        if: idx != _parent.chunks.size - 1
";

#[test]
fn a_real_picture_gives_each_chunk_the_body_of_the_one_after_it() {
    let data = "78da636060646266616563e760e0e4e2e6e1e5e3171004000401009a";
    assert_eq!(
        read(CHUNKS, &sample("tiny.png")),
        format!(
            concat!(
                r#"{{"magic":"89504e470d0a1a0a","chunks":[{{"len":13,"kind":"IHDR","#,
                r#""body":"00000003000000020802000000","crc":303493453,"#,
                r#""next":"{data}"}},{{"len":28,"kind":"IDAT","body":"{data}","#,
                r#""crc":4238922739,"next":""}},{{"len":0,"kind":"IEND","#,
                r#""body":"","crc":2923585666}}]}}"#
            ),
            data = data
        )
    );
}
