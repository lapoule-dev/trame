//! Values that one structure needs from another: a division that is
//! handed down or given back. The plans are run on bytes by the reference
//! engine.

use trame_core::json::json;
use trame_core::lower::{Lowered, lower};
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
