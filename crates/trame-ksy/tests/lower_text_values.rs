//! What bytes and strings are asked for beside which constant they are,
//! lowered to plans, and the plans run on bytes by the reference engine.
//!
//! A number that an expression works out is seen in the data as the size
//! of a field that follows, or as a field that is read only when a
//! condition holds.

use std::path::{Path, PathBuf};

use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_KEPT, lower};
use trame_core::model::Library;
use trame_core::plan;
use trame_ksy::import::import;
use trame_ksy::load::load;

fn library(source: &str) -> Library {
    Library {
        roots: vec![import(source).unwrap()],
        imports: vec![Vec::new()],
    }
}

/// What is refused of a description, or `lowered`.
fn refused(source: &str) -> Vec<String> {
    match lower(&library(source)) {
        Ok(_) => vec!["lowered".into()],
        Err(refused) => refused.iter().map(ToString::to_string).collect(),
    }
}

fn lowered(source: &str) -> Lowered {
    lower(&library(source)).unwrap_or_else(|refused| panic!("refused: {refused:?}"))
}

/// The data a plan finds in these bytes, or `no match`.
fn data_of(lowered: &Lowered, input: &[u8]) -> String {
    match plan::run(&lowered.plan, input).unwrap() {
        Some(parsed) => json(lowered, &parsed, input).unwrap(),
        None => "no match".into(),
    }
}

/// The fields a plan finds in these bytes, as `field start..end, ...`, or
/// `no match`.
fn spans(lowered: &Lowered, input: &[u8]) -> String {
    let Some(parsed) = plan::run(&lowered.plan, input).unwrap() else {
        return "no match".into();
    };
    let spans = parsed.spans.iter().map(|span| {
        let name = &lowered.plan.fields[span.field as usize];
        format!("{name} {}..{}", span.start, span.end)
    });
    spans.collect::<Vec<_>>().join(", ")
}

/// A description whose first type is `t`, little-endian, with strings in
/// an encoding.
fn described_in(encoding: &str, rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: {encoding}\n{rest}")
}

fn described(rest: &str) -> String {
    described_in("ASCII", rest)
}

/// How many bytes the field `n` of the first type holds in these bytes,
/// which filler follows: nothing where they do not match.
fn size_of_n(lowered: &Lowered, input: &[u8]) -> Option<u64> {
    let input = [input, &[0xee; 300]].concat();
    let parsed = plan::run(&lowered.plan, &input).unwrap()?;
    let is_n = |span: &&plan::Span| lowered.plan.fields[span.field as usize] == "t/n";
    let n = parsed.spans.iter().find(is_n).expect("a field n");
    Some(n.end - n.start)
}

/// A field `x` with these keys, then a field `n` of as many bytes as an
/// expression says.
fn asking(encoding: &str, keys: &str, expr: &str) -> String {
    let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
    let rest = format!("seq:\n  - id: x\n{keys}  - id: n\n    size: '{expr}'\n");
    described_in(encoding, &rest)
}

/// What an expression gives of a field `x` with these keys, in these
/// bytes: nothing where they do not match.
fn asked(keys: &str, expr: &str, input: &[u8]) -> Option<u64> {
    size_of_n(&lowered(&asking("ASCII", keys, expr)), input)
}

/// The same of a string in an encoding.
fn asked_in(encoding: &str, keys: &str, expr: &str, input: &[u8]) -> Option<u64> {
    size_of_n(&lowered(&asking(encoding, keys, expr)), input)
}

/// Whether a condition on a string `x` of these keys holds in these
/// bytes: nothing where they do not match.
fn holds(keys: &str, cond: &str, input: &[u8]) -> Option<bool> {
    let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
    let rest = format!(
        "seq:\n  - id: x\n    type: str\n{keys}  - id: same\n    size: 0\n    if: '{cond}'\n"
    );
    let data = data_of(&lowered(&described(&rest)), input);
    (data != "no match").then(|| data.contains("\"same\""))
}

#[test]
fn bytes_say_how_many_they_are() {
    // As many as are counted.
    assert_eq!(asked("size: 3", "x.size", b"abc"), Some(3));
    assert_eq!(asked("size: 3", "x.length", b"abc"), Some(3));
    assert_eq!(asked("size: 0", "x.size", b""), Some(0));
    // Up to a terminator, which is part of them or not.
    assert_eq!(asked("terminator: 0x2e", "x.size", b"ab."), Some(2));
    assert_eq!(asked("terminator: 0x2e", "x.size", b"."), Some(0));
    let included = "terminator: 0x2e\ninclude: true";
    assert_eq!(asked(included, "x.size", b"ab."), Some(3));
    // The value of counted bytes ends at a terminator, or loses its
    // padding: that is what is counted.
    let cut = "size: 5\nterminator: 0x2e";
    assert_eq!(asked(cut, "x.size", b"ab.cd"), Some(2));
    assert_eq!(asked(cut, "x.size", b"abcde"), Some(5));
    let padded = "size: 5\npad-right: 0x2e";
    assert_eq!(asked(padded, "x.size", b"ab..."), Some(2));
    assert_eq!(asked(padded, "x.size", b"a.b.."), Some(3));
    assert_eq!(asked(padded, "x.size", b"....."), Some(0));
    let both = "size: 5\nterminator: 0x3b\npad-right: 0x2e\ninclude: true";
    assert_eq!(asked(both, "x.size", b"a;..."), Some(2));
    assert_eq!(asked(both, "x.size", b"a...."), Some(1));
}

#[test]
fn bytes_give_one_byte_by_its_place() {
    assert_eq!(asked("size: 3", "x.first", b"\x01\x42\xff"), Some(0x01));
    assert_eq!(asked("size: 3", "x[0]", b"\x01\x42\xff"), Some(0x01));
    assert_eq!(asked("size: 3", "x[1]", b"\x01\x42\xff"), Some(0x42));
    assert_eq!(asked("size: 3", "x[2]", b"\x01\x42\xff"), Some(0xff));
    assert_eq!(asked("size: 3", "x.last", b"\x01\x42\xff"), Some(0xff));
    assert_eq!(asked("size: 1", "x.last", b"\x07"), Some(0x07));
    // Of the value, not of the bytes that hold it.
    let padded = "size: 4\npad-right: 0";
    assert_eq!(asked(padded, "x.last", b"\x05\x06\x00\x00"), Some(0x06));
    assert_eq!(
        asked("terminator: 0", "x.last", b"\x05\x06\x00"),
        Some(0x06)
    );
    assert_eq!(asked("terminator: 0", "x[1]", b"\x05\x06\x00"), Some(0x06));
}

#[test]
fn a_byte_that_is_not_there_is_no_match() {
    assert_eq!(asked("size: 3", "x[3]", b"\x01\x42\xff"), None);
    assert_eq!(asked("size: 3", "x[-1]", b"\x01\x42\xff"), None);
    assert_eq!(asked("size: 0", "x.first", b""), None);
    assert_eq!(asked("size: 0", "x.last", b""), None);
    assert_eq!(asked("size: 0", "x.min", b""), None);
    assert_eq!(asked("size: 0", "x.max", b""), None);
    // The byte after the value is not one of its bytes.
    assert_eq!(asked("terminator: 0", "x[2]", b"\x05\x06\x00"), None);
    let padded = "size: 4\npad-right: 0";
    assert_eq!(asked(padded, "x[2]", b"\x05\x06\x00\x00"), None);
}

#[test]
fn a_byte_is_only_missed_where_it_is_looked_for() {
    // What the gallery says of padding: all zeros, when there is some. The
    // same of every byte that can be asked: of no bytes, none is looked
    // for.
    for byte in ["_.max", "_.min", "_.first", "_.last", "_[0]"] {
        let source = described(&format!(
            "
seq:
  - id: len
    type: u1
  - id: padding
    size: len
    valid:
      expr: '_.size != 0 ? {byte} == 0 : true'
  - id: end
    size: 1
"
        ));
        let lowered = lowered(&source);
        let data = |input: &[u8]| data_of(&lowered, input);
        let none = r#"{"len":0,"padding":"","end":"21"}"#;
        assert_eq!(data(b"\x00!"), none, "{byte}");
        let two = r#"{"len":2,"padding":"0000","end":"21"}"#;
        assert_eq!(data(b"\x02\x00\x00!"), two, "{byte}");
        assert_eq!(data(b"\x01\x01!"), "no match", "{byte}");
        if byte == "_.max" {
            assert_eq!(data(b"\x02\x00\x01!"), "no match");
        }
    }
}

#[test]
fn bytes_give_their_least_and_their_greatest() {
    assert_eq!(asked("size: 3", "x.min", b"\x41\xff\x4b"), Some(0x41));
    assert_eq!(asked("size: 3", "x.max", b"\x41\xff\x4b"), Some(0xff));
    assert_eq!(asked("size: 3", "x.min", b"\x4b\x41\x4c"), Some(0x41));
    assert_eq!(asked("size: 3", "x.max", b"\x4b\x41\x4c"), Some(0x4c));
    assert_eq!(asked("size: 3", "x.min", b"\x03\x02\x01"), Some(0x01));
    assert_eq!(asked("size: 3", "x.max", b"\x03\x02\x01"), Some(0x03));
    assert_eq!(asked("size: 1", "x.max - x.min", b"\x09"), Some(0));
    // Of the value alone.
    let padded = "size: 4\npad-right: 0";
    assert_eq!(asked(padded, "x.min", b"\x05\x06\x00\x00"), Some(0x05));
    assert_eq!(asked("terminator: 9", "x.max", b"\x05\x06\x09"), Some(0x06));
}

#[test]
fn a_string_says_how_many_characters_it_has() {
    let ascii = "type: str\nsize: 5";
    assert_eq!(asked_in("ASCII", ascii, "x.length", b"foo|b"), Some(5));
    assert_eq!(
        asked_in("ISO-8859-1", ascii, "x.length", b"f\xe9o|b"),
        Some(5)
    );
    let ended = "type: strz";
    assert_eq!(asked_in("ASCII", ended, "x.length", b"foo\0"), Some(3));
    assert_eq!(asked_in("ASCII", ended, "x.length", b"\0"), Some(0));
    // A character of several bytes is one character.
    let wide = "type: str\nsize: 7";
    let text = "aé€".as_bytes();
    assert_eq!(text.len(), 6);
    assert_eq!(
        asked_in("UTF-8", wide, "x.length", "aé€b".as_bytes()),
        Some(4)
    );
    assert_eq!(
        asked_in("utf-8", "type: strz", "x.length", &[text, b"\0"].concat()),
        Some(3)
    );
    assert_eq!(
        asked_in("UTF-8", wide, "x.length", "😀abc".as_bytes()),
        Some(4)
    );
    // In UTF-16 a pair of code units is one character.
    let units = |order: fn(u16) -> [u8; 2]| -> Vec<u8> {
        "a😀é".encode_utf16().flat_map(order).collect()
    };
    let four = "type: str\nsize: 8";
    assert_eq!(
        asked_in("UTF-16LE", four, "x.length", &units(u16::to_le_bytes)),
        Some(3)
    );
    assert_eq!(
        asked_in("UTF-16BE", four, "x.length", &units(u16::to_be_bytes)),
        Some(3)
    );
    // Half a pair alone: the first half is a character, the second is
    // none.
    let halves = "type: str\nsize: 4";
    assert_eq!(
        asked_in("UTF-16LE", halves, "x.length", b"\x3d\xd8a\0"),
        Some(2)
    );
    assert_eq!(
        asked_in("UTF-16LE", halves, "x.length", b"\x00\xdea\0"),
        Some(1)
    );
    assert_eq!(
        asked_in("UTF-16BE", halves, "x.length", b"\xd8\x3d\0a"),
        Some(2)
    );
    // In UTF-32 every character is four bytes.
    let chars: Vec<u8> = "a😀"
        .chars()
        .flat_map(|c| (c as u32).to_le_bytes())
        .collect();
    assert_eq!(asked_in("UTF-32LE", four, "x.length", &chars), Some(2));
}

#[test]
fn a_string_gives_the_number_it_writes() {
    let four = "size: 4";
    assert_eq!(holds(four, "x.to_i == 9173", b"9173"), Some(true));
    assert_eq!(holds(four, "x.to_i == 9173", b"9174"), Some(false));
    assert_eq!(holds(four, "x.to_i == 73", b"0073"), Some(true));
    assert_eq!(holds(four, "x.to_i == -72", b"-072"), Some(true));
    assert_eq!(holds(four, "x.to_i(10) == -72", b"-072"), Some(true));
    assert_eq!(holds(four, "x.to_i == 72", b"+072"), Some(true));
    assert_eq!(holds("size: 7", "x.to_i(2) == 86", b"1010110"), Some(true));
    assert_eq!(holds("size: 3", "x.to_i(8) == 465", b"721"), Some(true));
    assert_eq!(holds(four, "x.to_i(16) == 18383", b"47cf"), Some(true));
    assert_eq!(holds(four, "x.to_i(16) == 18383", b"47CF"), Some(true));
    assert_eq!(holds(four, "x.to_i(36) == 1679615", b"zzZZ"), Some(true));
    assert_eq!(
        holds("size: 7", "x.to_i(16) == 0x9173abc", b"9173abc"),
        Some(true)
    );
    // The value of the string, not the bytes that hold it.
    assert_eq!(
        holds("size: 4\npad-right: 0x20", "x.to_i == 12", b"12  "),
        Some(true)
    );
    assert_eq!(
        holds("terminator: 0x3b", "x.to_i == 120", b"120;"),
        Some(true)
    );
    // In UTF-8 the digits are the bytes they are in ASCII.
    let source = asking("UTF-8", "type: str\nsize: 2", "x.to_i");
    assert_eq!(size_of_n(&lowered(&source), b"17"), Some(17));
}

#[test]
fn a_string_that_writes_no_number_is_no_match() {
    let four = "size: 4";
    // What follows the digits, as the suite of Kaitai says of "9173abc"
    // and of "123_.^".
    assert_eq!(holds("size: 7", "x.to_i == 9173", b"9173abc"), None);
    assert_eq!(holds("size: 6", "x.to_i == 123", b"123_.^"), None);
    // A digit that the radix does not have.
    assert_eq!(holds(four, "x.to_i(8) == 0", b"0078"), None);
    assert_eq!(holds(four, "x.to_i(16) == 0", b"00fg"), None);
    assert_eq!(holds(four, "x.to_i(2) == 0", b"0012"), None);
    // No digit at all, a space, a sign that is not first.
    assert_eq!(holds("size: 0", "x.to_i == 0", b""), None);
    assert_eq!(holds("size: 1", "x.to_i == 0", b"-"), None);
    assert_eq!(holds("size: 1", "x.to_i == 0", b"+"), None);
    assert_eq!(holds(four, "x.to_i == 12", b" 12 "), None);
    assert_eq!(holds(four, "x.to_i == 12", b"12  "), None);
    assert_eq!(holds(four, "x.to_i == 12", b"1-2 "), None);
    assert_eq!(holds(four, "x.to_i == 12", b"--12"), None);
    // Only where the number is looked for.
    assert_eq!(holds(four, "false and x.to_i == 12", b"abcd"), Some(false));
    assert_eq!(holds(four, "true or x.to_i == 12", b"abcd"), Some(true));
}

#[test]
fn what_a_description_writes_is_asked_without_reading() {
    let source = described(
        "
seq:
  - id: magic
    contents: [0x50, 0x41, 0x43]
  - id: n
    size: >-
      [0x41, 0xff, 0x4b].size + [0x41, 0xff, 0x4b].first - [0x41, 0xff, 0x4b].last
      + [0x41, 0xff, 0x4b].max - [0x41, 0xff, 0x4b].min
      - [0x41, 0xff, 0x4b][1] + [0x41, 0xff, 0x4b][2]
      + \"9173\".to_i - \"100011011\".to_i(2) * 32 + \"-7\".to_i + \"foo|b\".length
      + magic.size + magic[1] - magic.first + magic.max - magic.min + bytes.length
      + bytes[magic.size - 2] + text.length
instances:
  bytes:
    value: '[7, 8]'
  text:
    value: '\"abc\"'
",
    );
    // 3 + 65 - 75, 255 - 65 - 255 + 75, 9173 - 283 * 32 - 7 + 5,
    // 3 + 65 - 80 + 80 - 65 + 2, 8 + 3.
    let expected = 115 + 5 + 11 + 10 - 7;
    assert_eq!(size_of_n(&lowered(&source), b"PAC"), Some(expected));
    // A string that writes no number, and a byte that is not there.
    let no_number = described("seq:\n  - id: n\n    size: '\"12a\".to_i'\n");
    assert_eq!(size_of_n(&lowered(&no_number), b""), None);
    let no_byte = described("seq:\n  - id: n\n    size: '[1, 2][2]'\n");
    assert_eq!(size_of_n(&lowered(&no_byte), b""), None);
}

#[test]
fn an_instance_that_is_asked_is_read_first() {
    // As the suite of Kaitai has it: the instance must be there for its
    // size to be asked.
    let source = described(
        "
seq:
  - id: a
    size: 0
    if: foo.size == 0
instances:
  foo:
    pos: 0
    contents: [0x51, 0x41]
",
    );
    let lowered = lowered(&source);
    assert_eq!(data_of(&lowered, b"\x50\x41"), "no match");
    assert_eq!(data_of(&lowered, b"\x51\x41"), r#"{"foo":"5141"}"#);
    // Bytes read at a position are asked as those of a field.
    let source = described(
        "
seq:
  - id: n
    size: tail.size + tail.last + tail.name.to_i
instances:
  tail:
    pos: 4
    type: tail
types:
  tail:
    seq:
      - id: name
        type: str
        size: 2
    instances:
      size:
        value: name.length
      last:
        value: far.last
      far:
        pos: 0
        size: 2
",
    );
    // 2 + 0x33 + 12, read from the two bytes at 4 and from the first two.
    let lowered = self::lowered(&source);
    let input = [&b"\x01\x33\xee\xee12"[..], &[0xee; 300]].concat();
    let found = spans(&lowered, &input);
    assert!(
        found.contains(&format!("t/n 0..{}", 2 + 0x33 + 12)),
        "{found}"
    );
}

#[test]
fn a_value_of_another_structure_is_asked_of_that_structure() {
    let source = described(
        "
seq:
  - id: head
    type: head
  - id: n
    size: head.name.length + head.body[1] + head.count.to_i(16) + head.body.min
  - id: tail
    type: tail
types:
  head:
    seq:
      - id: name
        type: strz
      - id: body
        size: 2
      - id: count
        type: str
        size: 2
  tail:
    seq:
      - id: under
        size: _parent.head.body.size
      - id: over
        size: _root.head.body.last - _parent.head.name.length + _parent.head.count.to_i - 10
",
    );
    let lowered = lowered(&source);
    // 3 + 4 + 0x10 + 3 bytes, then 2 and 4 - 3 + 10 - 10.
    let input = [&b"abc\0\x03\x0410"[..], &[0x2e; 26], b"uuo"].concat();
    let found = spans(&lowered, &input);
    assert!(found.contains("t/n 8..34"), "{found}");
    assert!(found.contains("t::tail/under 34..36"), "{found}");
    assert!(found.contains("t::tail/over 36..37"), "{found}");
    // A string that writes no number in a structure is no match where the
    // number is used.
    let input = [&b"abc\0\x03\x041g"[..], &[0x2e; 40]].concat();
    assert_eq!(spans(&lowered, &input), "no match");
}

#[test]
fn the_element_just_read_is_asked_as_a_field() {
    // As the suite of Kaitai has it: records up to one that is empty, the
    // length being that of the value once it is cut.
    let source = described(
        "
seq:
  - id: records
    terminator: 0xaa
    repeat: until
    repeat-until: _.length == 0
  - id: padded
    size: 5
    pad-right: 0xaa
    repeat: until
    repeat-until: _.length == 5 or _[0] == 0x7e
  - id: n
    size: records.last.size + padded.last.size + padded.last.first
",
    );
    let lowered = lowered(&source);
    let input = b"\x01\x02\xaa\x03\xaa\xaa\x04\xaa\xaa\xaa\xaa\x7e\xaa\xaa\xaa\xaa";
    // 0 + 1 + 0x7e
    assert_eq!(size_of_n(&lowered, input), Some(0x7f));
    let input = b"\xaa\x04\xaa\xaa\xaa\xaa\x01\x02\x03\x04\x05";
    assert_eq!(size_of_n(&lowered, input), Some(5 + 1));
    // An array that has no element has no last one.
    let source = described(
        "
seq:
  - id: count
    type: u1
  - id: records
    size: 2
    repeat: expr
    repeat-expr: count
  - id: n
    size: records.last.max
",
    );
    let lowered = self::lowered(&source);
    assert_eq!(size_of_n(&lowered, b"\x02\x01\x02\x04\x03"), Some(4));
    assert_eq!(size_of_n(&lowered, b"\x00"), None);
}

#[test]
fn what_cannot_be_asked_is_refused_by_name() {
    let one = |source: String| refused(&source).join(", ");
    assert_eq!(
        one(asking("UTF-16LE", "type: str\nsize: 4", "x.to_i")),
        "t/n: expr/string: to_i in UTF-16LE"
    );
    assert_eq!(
        one(asking("SJIS", "type: str\nsize: 4", "x.length")),
        "t/n: encoding/SJIS for a string that is measured"
    );
    assert_eq!(
        one(asking("SJIS", "type: str\nsize: 4", "x.to_i")),
        "t/n: encoding/SJIS for a string that is measured"
    );
    let no_encoding = "meta:\n  id: t\nseq:\n  - id: x\n    type: str\n    size: 4\n  - id: n\n    size: x.length\n";
    assert_eq!(
        refused(no_encoding).join(", "),
        "t/n: encoding/none for a string that is measured"
    );
    assert_eq!(
        one(asking("ASCII", "type: str\nsize: 4", "x.to_i(x.length)")),
        "t/n: expr/string: to_i in a radix that is not a constant from 2 to 36"
    );
    assert_eq!(
        one(asking("ASCII", "type: str\nsize: 4", "x.to_i(37)")),
        "t/n: expr/string: to_i in a radix that is not a constant from 2 to 36"
    );
    assert_eq!(
        one(asking("ASCII", "size: 4", "x[x.size - 1]")),
        "t/n: expr/element of bytes at a place that is not a constant"
    );
    assert_eq!(
        one(asking("ASCII", "size: 4\nprocess: xor(1)", "x.size")),
        "t/n: process/decoded bytes: size"
    );
    // What bytes and strings are not asked stays what it was.
    assert_eq!(
        one(asking("ASCII", "size: 4", "x.to_i")),
        "t/n: expr/bytes: to_i"
    );
    assert_eq!(
        one(asking("ASCII", "type: str\nsize: 4", "x.first")),
        "t/n: expr/string: first"
    );
    assert_eq!(
        one(asking("ASCII", "type: str\nsize: 4", "x[0]")),
        "t/n: expr/element of a string"
    );
    assert_eq!(
        one(asking("ASCII", "size: 4", "x")),
        "t/n: expr/bytes as a value"
    );
    // A field that is not read yet.
    let early = described("seq:\n  - id: n\n    size: x.size\n  - id: x\n    size: 2\n");
    assert_eq!(
        refused(&early).join(", "),
        "t/n: expr/field that is not read yet"
    );
}

#[test]
fn an_instance_that_names_itself_is_refused_and_ends() {
    let source = described(
        "
seq:
  - id: n
    size: a.size
instances:
  a:
    value: b
  b:
    value: a
",
    );
    assert_eq!(
        refused(&source).join(", "),
        "t/n: instance/defined by itself"
    );
}

#[test]
fn a_rule_keeps_one_number_for_each_thing_asked() {
    // Each thing asked of a field is one slot of its rule, whoever asks
    // and however many times.
    let slots = |expr: &str| {
        let lowered = lowered(&asking("ASCII", "size: 4", expr));
        lowered.plan.rules[0].slots
    };
    assert_eq!(slots("0"), 0);
    assert_eq!(slots("x.size"), 1);
    assert_eq!(slots("x.size + x.length + x.size"), 1);
    assert_eq!(slots("x.first + x[0]"), 1);
    assert_eq!(slots("x.first + x[1] + x.last + x.min + x.max"), 5);
    // Where the value is not the bytes of the field, one more slot says
    // where it ends, or where it starts.
    let cut = |keys: &str| {
        let lowered = lowered(&asking("ASCII", keys, "x.size + x.last"));
        lowered.plan.rules[0].slots
    };
    assert_eq!(cut("size: 4"), 2);
    assert_eq!(cut("size: 4\npad-right: 0"), 3);
    assert_eq!(cut("terminator: 0"), 3);
    let number = lowered(&asking(
        "ASCII",
        "type: str\nsize: 4",
        "x.to_i + x.to_i(16)",
    ));
    assert_eq!(number.plan.rules[0].slots, 2);
    // Past what a rule keeps, the description is refused.
    let many: Vec<String> = (0..=MAX_KEPT).map(|at| format!("x[{at}]")).collect();
    let source = asking("ASCII", "size: 40", &many.join(" + "));
    assert_eq!(
        refused(&source).join(", "),
        format!("t: type/more than {MAX_KEPT} values kept")
    );
}

#[test]
fn asking_much_of_a_long_value_ends_with_an_error() {
    // Each thing asked that looks at every byte takes a step for each: a
    // run has so many steps for each byte it is given, and gives up past
    // them. Twenty radixes over digits that each of them has.
    let radixes: Vec<String> = (2..22).map(|radix| format!("x.to_i({radix})")).collect();
    let source = asking("ASCII", "type: str\nsize: 300000", &radixes.join(" ^ "));
    let lowered = lowered(&source);
    let input = vec![b'0'; 300_000];
    assert!(plan::run(&lowered.plan, &input).is_err());
    // What two radixes ask is within what a run may take.
    let source = asking("ASCII", "type: str\nsize: 300000", "x.to_i(2) ^ x.to_i");
    let lowered = self::lowered(&source);
    assert_eq!(size_of_n(&lowered, &input), Some(0));
}

/// The directory of Kaitai's test suite, when it is there.
fn suite() -> Option<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../kaitai/tests");
    if !root.join("formats").is_dir() {
        eprintln!("skipped: no suite of Kaitai Struct (git submodule update --init kaitai/tests)");
        return None;
    }
    Some(root)
}

#[test]
fn descriptions_of_the_suite_that_ask_bytes_are_read_on_its_files() {
    let Some(suite) = suite() else {
        return;
    };
    let read = |name: &str, file: &str| {
        let formats = suite.join("formats");
        let library = load(&formats.join(format!("{name}.ksy")), &formats).unwrap();
        let lowered = lower(&library).unwrap_or_else(|refused| panic!("{name}: {refused:?}"));
        let input = std::fs::read(suite.join("src").join(file)).unwrap();
        data_of(&lowered, &input)
    };
    // Records of five bytes up to one that starts with 0xaa, then up to
    // one that has no padding, then up to one that is empty.
    assert_eq!(
        read("repeat_until_bytes", "repeat_until_process.bin"),
        r#"{"records":["e8baaaaaaa","fa9eb8aaaa","aa55555555"]}"#
    );
    assert_eq!(
        read("repeat_until_bytes_pad", "repeat_until_process.bin"),
        r#"{"records":["e8ba","fa9eb8","aa55555555"]}"#
    );
    // The instance is not what it must be: asking its size finds out.
    assert_eq!(
        read("valid_fail_contents_inst", "fixed_struct.bin"),
        "no match"
    );
}

/// Whether a condition on a field `x` with these keys holds in these
/// bytes, strings being in an encoding: nothing where they do not match.
fn holds_in(encoding: &str, keys: &str, cond: &str, input: &[u8]) -> Option<bool> {
    let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
    let rest = format!("seq:\n  - id: x\n{keys}  - id: same\n    size: 0\n    if: '{cond}'\n");
    let data = data_of(&lowered(&described_in(encoding, &rest)), input);
    (data != "no match").then(|| data.contains("\"same\""))
}

#[test]
fn bytes_read_as_text_are_the_constant_that_has_their_bytes() {
    let is = |cond: &str, input: &[u8]| holds_in("ASCII", "size: 4", cond, input);
    assert_eq!(is(r#"x.to_s("ASCII") == "IEND""#, b"IEND"), Some(true));
    assert_eq!(is(r#"x.to_s("ASCII") == "IEND""#, b"IENd"), Some(false));
    assert_eq!(is(r#"x.to_s("ASCII") != "IEND""#, b"IDAT"), Some(true));
    assert_eq!(is(r#""IEND" != x.to_s("ASCII")"#, b"IEND"), Some(false));
    // In the encoding that is said, whatever that of the type.
    let wide = r#"x.to_s("UTF-16LE") == "hé""#;
    assert_eq!(is(wide, b"h\0\xe9\0"), Some(true));
    assert_eq!(is(wide, b"\0h\0\xe9"), Some(false));
    assert_eq!(is(r#"x.to_s("UTF-8") == "hé!""#, b"h\xc3\xa9!"), Some(true));
    assert_eq!(is(r#"x.to_s("UTF-8") == "hé""#, b"h\xc3\xa9!"), Some(false));
    // The value of the bytes is what is read as text.
    let cut = |input: &[u8]| {
        let keys = "size: 4\nterminator: 0x2e";
        holds_in("ASCII", keys, r#"x.to_s("ASCII") == "ab""#, input)
    };
    assert_eq!(cut(b"ab.d"), Some(true));
    assert_eq!(cut(b"abcd"), Some(false));
    // No bytes are the empty string.
    let none = |input: &[u8]| {
        let keys = "terminator: 0x2e";
        holds_in("ASCII", keys, r#"x.to_s("ASCII") == """#, input)
    };
    assert_eq!(none(b"."), Some(true));
    assert_eq!(none(b"a."), Some(false));
}

/// Four bytes, then a number whose type is chosen on an instance that
/// reads the bytes as text.
const CHOSEN_ON_TEXT: &str = r#"
seq:
  - id: x
    size: 4
  - id: body
    type:
      switch-on: kind
      cases:
        '"IHDR"': u1
        '"IDAT"': u2
        '"tEXt"': s1
        _: u4
  - id: last
    size: 0
    if: kind == "IEND"
instances:
  kind:
    value: x.to_s("ASCII")
"#;

#[test]
fn a_choice_is_made_on_bytes_read_as_text() {
    let lowered = lowered(&described(CHOSEN_ON_TEXT));
    let read = |input: &[u8]| spans(&lowered, input);
    assert_eq!(read(b"IHDR\x07"), "t/x 0..4, t/body 4..5");
    assert_eq!(read(b"IDAT\x01\x02"), "t/x 0..4, t/body 4..6");
    assert_eq!(read(b"tEXt\xff"), "t/x 0..4, t/body 4..5");
    assert_eq!(read(b"abcd\x01\0\0\0"), "t/x 0..4, t/body 4..8");
    assert_eq!(
        read(b"IEND\x01\0\0\0"),
        "t/x 0..4, t/body 4..8, t/last 8..8"
    );
    assert_eq!(read(b"IHDr\x07"), "no match");
    let data = data_of(&lowered, b"IDAT\x01\x02");
    assert_eq!(data, r#"{"x":"49444154","body":513}"#);
    let data = data_of(&lowered, b"tEXt\xff");
    assert_eq!(data, r#"{"x":"74455874","body":-1}"#);
    // The number of the constant is found once, where the bytes are read:
    // one slot, whatever the bytes are compared with.
    assert_eq!(lowered.plan.rules[0].slots, 1);
}

#[test]
fn a_part_of_a_string_is_the_constant_that_has_its_characters() {
    let is = |cond: &str, input: &[u8]| holds("size: 5", cond, input);
    assert_eq!(is(r#"x.substring(0, 3) == "foo""#, b"foo|b"), Some(true));
    assert_eq!(is(r#"x.substring(0, 3) == "foo""#, b"fob|b"), Some(false));
    assert_eq!(is(r#"x.substring(2, 5) == "o|b""#, b"foo|b"), Some(true));
    assert_eq!(is(r#"x.substring(1, 3) != "oo""#, b"foo|b"), Some(false));
    assert_eq!(is(r#""|" == x.substring(3, 4)"#, b"foo|b"), Some(true));
    // No character is the empty string, wherever it is taken.
    assert_eq!(is(r#"x.substring(3, 3) == """#, b"foo|b"), Some(true));
    assert_eq!(is(r#"x.substring(0, 0) == """#, b"foo|b"), Some(true));
    assert_eq!(is(r#"x.substring(5, 5) == """#, b"foo|b"), Some(true));
    assert_eq!(is(r#"x.substring(0, 1) == """#, b"foo|b"), Some(false));
    // A constant of another length is never the part.
    assert_eq!(is(r#"x.substring(0, 3) == "fo""#, b"foo|b"), Some(false));
    assert_eq!(is(r#"x.substring(0, 3) == "foo|""#, b"foo|b"), Some(false));
    // A part that the string does not have whole is no match, where it is
    // looked for only.
    assert_eq!(is(r#"x.substring(3, 6) == "|b""#, b"foo|b"), None);
    assert_eq!(is(r#"x.substring(6, 6) == """#, b"foo|b"), None);
    let guarded = r#"x.length > 5 and x.substring(3, 6) == "|b""#;
    assert_eq!(is(guarded, b"foo|b"), Some(false));
    // And so is one between places that are not in order.
    assert_eq!(is(r#"x.substring(3, 2) == """#, b"foo|b"), None);
    assert_eq!(is(r#"x.substring(-1, 2) == "fo""#, b"foo|b"), None);
    // The string is the value of its bytes.
    let cut = |cond: &str| holds("size: 5\nterminator: 0x7c", cond, b"foo|b");
    assert_eq!(cut(r#"x.substring(0, 3) == "foo""#), Some(true));
    assert_eq!(cut(r#"x.substring(0, 4) == "foo|""#), None);
    let ended = |cond: &str| holds("terminator: 0x7c", cond, b"foo|b");
    assert_eq!(ended(r#"x.substring(1, 3) == "oo""#), Some(true));
    assert_eq!(ended(r#"x.substring(1, 4) == "oo|""#), None);
    // One part compared with several constants is whichever it is.
    let either = r#"x.substring(0, 3) == "foo" or x.substring(0, 3) == "bar""#;
    assert_eq!(is(either, b"foo|b"), Some(true));
    assert_eq!(is(either, b"bar|b"), Some(true));
    assert_eq!(is(either, b"baz|b"), Some(false));
}

#[test]
fn a_part_of_an_instance_is_looked_at_once_the_instance_is_read() {
    let rest = r#"
seq:
  - id: same
    size: 0
    if: far.substring(1, 3) == "bc"
instances:
  far:
    pos: 1
    type: str
    size: 3
"#;
    let lowered = lowered(&described(rest));
    assert_eq!(spans(&lowered, b"xabc"), "t/far 1..4, t/same 0..0");
    assert_eq!(spans(&lowered, b"xabd"), "t/far 1..4");
    assert_eq!(spans(&lowered, b"xab"), "no match");
}

#[test]
fn a_part_of_a_string_is_counted_in_characters() {
    // h, é on two bytes, a, then two more.
    let is = |cond: &str, input: &[u8]| holds_in("UTF-8", "type: str\nsize: 6", cond, input);
    let text = "h\u{e9}a!!".as_bytes();
    assert_eq!(is(r#"x.substring(0, 2) == "hé""#, text), Some(true));
    assert_eq!(is(r#"x.substring(1, 3) == "éa""#, text), Some(true));
    assert_eq!(is(r#"x.substring(2, 3) == "a""#, text), Some(true));
    assert_eq!(is(r#"x.substring(1, 2) == "a""#, text), Some(false));
    assert_eq!(is(r#"x.substring(4, 5) == "!""#, text), Some(true));
    // Five characters in six bytes.
    assert_eq!(is(r#"x.substring(5, 6) == "!""#, text), None);
    // A constant that stops inside a character is not the part.
    assert_eq!(is(r#"x.substring(0, 1) == "a""#, b"a\xa9bcde"), Some(false));
    assert_eq!(is(r#"x.substring(0, 1) == "a""#, b"abcdef"), Some(true));
    // Bytes that continue no character are no character.
    assert_eq!(is(r#"x.substring(0, 1) == "a""#, b"\xa9abcde"), None);
}

#[test]
fn a_string_is_checked_by_a_part_of_it() {
    // The name of an attachment, as a description of PNG checks it.
    let rest = r#"
seq:
  - id: name
    type: strz
    valid:
      expr: _.length != 0 and _.substring(0, 1) != "."
  - id: rest
    size-eos: true
"#;
    let lowered = lowered(&described_in("UTF-8", rest));
    let read = |input: &[u8]| data_of(&lowered, input);
    assert_eq!(read(b"a.txt\0!"), r#"{"name":"a.txt","rest":"21"}"#);
    assert_eq!(
        read("\u{e9}\0".as_bytes()),
        "{\"name\":\"\u{e9}\",\"rest\":\"\"}"
    );
    assert_eq!(read(b".txt\0!"), "no match");
    // No first character is looked for in a name that has none.
    assert_eq!(read(b"\0!"), "no match");
    let rest = rest.replace("!= 0 and", "== 0 or");
    let lowered = self::lowered(&described_in("UTF-8", &rest));
    assert_eq!(data_of(&lowered, b"\0!"), r#"{"name":"","rest":"21"}"#);
    assert_eq!(data_of(&lowered, b".\0!"), "no match");
    assert_eq!(data_of(&lowered, b"a\0!"), r#"{"name":"a","rest":"21"}"#);
}

#[test]
fn a_string_reversed_or_joined_is_what_it_is_made_of() {
    let is = |cond: &str, input: &[u8]| holds("size: 5", cond, input);
    assert_eq!(is(r#"x.reverse == "b|oof""#, b"foo|b"), Some(true));
    assert_eq!(is(r#"x.reverse == "foo|b""#, b"foo|b"), Some(false));
    assert_eq!(is(r#"x.reverse.reverse == "foo|b""#, b"foo|b"), Some(true));
    assert_eq!(is(r#"("<" + x) == "<foo|b""#, b"foo|b"), Some(true));
    assert_eq!(is(r#"("<" + x) == "<foo|c""#, b"foo|b"), Some(false));
    // Never a constant that does not start that way.
    assert_eq!(is(r#"("<" + x) == "foo|b""#, b"foo|b"), Some(false));
    assert_eq!(is(r#"(x + ">") == "foo|b>""#, b"foo|b"), Some(true));
    assert_eq!(is(r#"(x + ">") != "foo|b>""#, b"foo|c"), Some(true));
    assert_eq!(is(r#"("<" + x + ">") == "<foo|b>""#, b"foo|b"), Some(true));
    assert_eq!(is(r#"("<" + x.reverse) == "<b|oof""#, b"foo|b"), Some(true));
    // What is compared is compared the same on either side of a choice.
    let either = r#"(x.length == 4 ? x.reverse : x) == "foo|b""#;
    assert_eq!(is(either, b"foo|b"), Some(true));
    assert_eq!(is(either, b"b|oof"), Some(false));
    // What is joined to a constant that the other never starts with is
    // not asked which constant it is.
    assert_eq!(
        is(r#"("<" + (x.length + 1)) == "b""#, b"foo|b"),
        Some(false)
    );
    // Characters, not bytes, are put in the other order.
    let wide = |input: &[u8]| {
        let keys = "type: str\nsize: 3";
        holds_in("UTF-8", keys, r#"x.reverse == "éa""#, input)
    };
    assert_eq!(wide("a\u{e9}".as_bytes()), Some(true));
    assert_eq!(wide("\u{e9}a".as_bytes()), Some(false));
}

#[test]
fn a_string_that_a_description_makes_is_compared_without_reading() {
    let rest = |cond: &str| {
        format!(
            "seq:\n  - id: same\n    size: 0\n    if: '{cond}'\ninstances:\n  two:\n    value: '\"0123456789\"'\n  raw:\n    value: '[65, 66]'\n"
        )
    };
    let is = |cond: &str| {
        let lowered = lowered(&described(&rest(cond)));
        // Nothing is kept: all is known when the plan is written.
        assert_eq!(lowered.plan.rules[0].slots, 0, "{cond}");
        let data = data_of(&lowered, b"");
        (data != "no match").then(|| data.contains("\"same\""))
    };
    assert_eq!(is(r#"two == "0123456789""#), Some(true));
    assert_eq!(is(r#"two != "0123456789""#), Some(false));
    assert_eq!(is(r#"two == "0123456780""#), Some(false));
    assert_eq!(is(r#"two.reverse == "9876543210""#), Some(true));
    assert_eq!(is(r#"two.substring(0, 7) == "0123456""#), Some(true));
    assert_eq!(is(r#"two.substring(4, 10) == "456789""#), Some(true));
    assert_eq!(is(r#"two.substring(4, 10) == "456780""#), Some(false));
    assert_eq!(is(r#"two.substring(0, 10) == "0123456789""#), Some(true));
    assert_eq!(is(r#"two.substring(4, 11) == "456789""#), None);
    assert_eq!(is(r#"("01234" + "56789") == "0123456789""#), Some(true));
    assert_eq!(is(r#"("01234" + "5678") == "0123456789""#), Some(false));
    assert_eq!(is(r#"raw.to_s("ASCII") == "AB""#), Some(true));
    assert_eq!(is(r#"raw.to_s("ASCII") == "BA""#), Some(false));
    assert_eq!(
        is(r#"[104, 0, 233, 0].to_s("UTF-16LE") == "hé""#),
        Some(true)
    );
    assert_eq!(is(r#"raw == [65, 66]"#), Some(true));
    assert_eq!(is(r#"raw == [65, 67]"#), Some(false));
}

/// A structure that holds a string and bytes, with the bytes read as
/// text, and what follows it only where a condition on them holds.
fn held(cond: &str) -> String {
    let rest = format!(
        r#"
seq:
  - id: head
    type: head
  - id: same
    size: 0
    if: '{cond}'
types:
  head:
    seq:
      - id: name
        type: str
        size: 3
      - id: raw
        size: 2
    instances:
      kind:
        value: raw.to_s("ASCII")
"#
    );
    described_in("UTF-8", &rest)
}

#[test]
fn a_made_string_of_another_structure_is_asked_of_that_structure() {
    let is = |cond: &str, input: &[u8]| {
        let data = data_of(&lowered(&held(cond)), input);
        (data != "no match").then(|| data.contains("\"same\""))
    };
    // As a description of NITF asks whether an image has a mask.
    let mask = r#"head.name.substring(0, 2) == "MM""#;
    assert_eq!(is(mask, b"MM3ok"), Some(true));
    assert_eq!(is(mask, b"NC3ok"), Some(false));
    assert_eq!(is(mask, b"M3Mok"), Some(false));
    assert_eq!(
        is(r#"head.name.substring(1, 3) == "M3""#, b"MM3ok"),
        Some(true)
    );
    assert_eq!(is(r#"head.name.substring(2, 4) == "3o""#, b"MM3ok"), None);
    assert_eq!(is(r#"head.kind == "ok""#, b"MM3ok"), Some(true));
    assert_eq!(is(r#"head.kind == "ok""#, b"MM3ko"), Some(false));
    assert_eq!(
        is(r#"head.raw.to_s("ASCII") == "ok""#, b"MM3ok"),
        Some(true)
    );
    assert_eq!(is(r#"head.name.reverse == "3MM""#, b"MM3ok"), Some(true));
}

#[test]
fn a_repetition_ends_on_bytes_read_as_text() {
    // As the chunks of a PNG end on the one that is named IEND.
    let rest = r#"
seq:
  - id: chunks
    type: chunk
    repeat: until
    repeat-until: _.kind == "IEND" or _io.eof
  - id: rest
    size-eos: true
types:
  chunk:
    seq:
      - id: raw
        size: 4
      - id: body
        type:
          switch-on: kind
          cases:
            '"IHDR"': u1
            '"IEND"': u2
    instances:
      kind:
        value: raw.to_s("ASCII")
"#;
    let lowered = lowered(&described(rest));
    let read = |input: &[u8]| spans(&lowered, input);
    assert_eq!(
        read(b"IHDR\x01IEND\x01\x02!"),
        "t/chunks 0..11, t/chunks 0..5, t::chunk/raw 0..4, t::chunk/body 4..5, \
         t/chunks 5..11, t::chunk/raw 5..9, t::chunk/body 9..11, t/rest 11..12"
    );
    assert_eq!(
        read(b"IEND\x01\x02IHDR"),
        "t/chunks 0..6, t/chunks 0..6, t::chunk/raw 0..4, t::chunk/body 4..6, t/rest 6..10"
    );
    // A chunk that is neither has no body, and the end of the stream ends
    // the chunks as well.
    assert_eq!(
        read(b"IHDR\x01abcd"),
        "t/chunks 0..9, t/chunks 0..5, t::chunk/raw 0..4, t::chunk/body 4..5, \
         t/chunks 5..9, t::chunk/raw 5..9, t/rest 9..9"
    );
}

#[test]
fn what_cannot_be_said_of_a_made_string_is_refused_by_name() {
    let of = |encoding: &str, cond: &str| {
        let rest = format!(
            "seq:\n  - id: n\n    type: u1\n  - id: x\n    type: str\n    size: 4\n  - id: y\n    type: str\n    size: 4\n  - id: raw\n    size: 4\n  - id: same\n    size: 0\n    if: '{cond}'\n"
        );
        refused(&described_in(encoding, &rest)).join(", ")
    };
    for (cond, expected) in [
        (
            r#"x.substring(n, 2) == "a""#,
            "expr/string: substring between places that are not constants",
        ),
        (
            r#"x.substring(0, n) == "a""#,
            "expr/string: substring between places that are not constants",
        ),
        (
            r#"x.substring(0, 1) == [65]"#,
            "expr/a string compared with bytes",
        ),
        (r#"x.reverse == [65]"#, "expr/a string compared with bytes"),
        (r#"(x + y) == "ab""#, "expr/a string joined to another"),
        (
            r#"(x + raw.to_s("ASCII")) == "ab""#,
            "expr/a string joined to another",
        ),
        (r#"raw.to_s("KOI8-R") == "a""#, "encoding/KOI8-R"),
        (
            r#"raw.to_s("ASCII") == "é""#,
            "encoding/cannot write a constant",
        ),
        (r#"raw.substring(0, 1) == "a""#, "expr/method: substring"),
        (r#"x.substring(0, 1, 2) == "a""#, "expr/method: substring"),
        (
            r#""ab".to_s("ASCII") == "ab""#,
            "expr/a string compared with bytes",
        ),
        (r#"n.to_s == "5""#, "expr/method: to_s"),
        // The number that bytes or a string give, written as text: it is
        // the writing that is missing, not what is asked.
        (r#"raw.last.to_s == "5""#, "expr/method: to_s"),
        (r#"raw.max.to_s == "5""#, "expr/method: to_s"),
        (r#"raw[1].to_s == "5""#, "expr/method: to_s"),
        (r#"x.length.to_s == "4""#, "expr/method: to_s"),
        (r#"x.to_i(16).to_s == "4""#, "expr/method: to_s"),
        (r#"[65, 255].max.to_s == "255""#, "expr/method: to_s"),
        (r#"raw.last.to_x == "5""#, "expr/method: to_x"),
        (r#"x.to_s == "5""#, "expr/string: to_s"),
        (r#"x.upcase == "A""#, "expr/string: upcase"),
        (r#"x.substring(0, 1).length == 1"#, "expr/method: length"),
        (
            r#"(n + 1) == "a""#,
            "expr/a computed value compared with a string",
        ),
    ] {
        assert_eq!(of("ASCII", cond), format!("t/same: {expected}"), "{cond}");
    }
    // A string that a structure of a structure holds is asked nothing.
    let rest = "seq:\n  - id: head\n    type: outer\n  - id: same\n    size: 0\n    if: 'head.inner.name == \"ab\"'\ntypes:\n  outer:\n    seq:\n      - id: inner\n        type: leaf\n  leaf:\n    seq:\n      - id: name\n        type: str\n        size: 2\n";
    let nested = lowered(&described(rest));
    assert!(data_of(&nested, b"ab").contains("\"same\""));
    assert!(!data_of(&nested, b"ac").contains("\"same\""));
    // The same through an instance that names what is asked.
    let rest = "seq:\n  - id: raw\n    size: 2\n  - id: same\n    size: 0\n    if: 'last.to_s == \"5\"'\ninstances:\n  last:\n    value: raw.last\n";
    let refusals = refused(&described(rest));
    assert_eq!(refusals, ["t/same: expr/method: to_s"]);
    // The places of a part of a string that another structure holds are
    // written out: that structure does not know the names of this one.
    let there = held(r#"head.name.substring(0, head.raw.size) == "MM""#);
    assert_eq!(refused(&there), ["t/same: expr/method: substring"]);
    // A part is counted in characters, where that is known.
    for (encoding, expected) in [
        ("UTF-16LE", "expr/string: substring in UTF-16LE"),
        ("UTF-32BE", "expr/string: substring in UTF-32BE"),
        ("SJIS", "encoding/SJIS for a string that is measured"),
        ("ISO-8859-1", "encoding/ISO-8859-1"),
    ] {
        let cond = r#"x.substring(0, 1) == "a""#;
        assert_eq!(of(encoding, cond), format!("t/same: {expected}"));
    }
}

#[test]
fn a_rule_keeps_one_number_for_each_part_of_a_string() {
    let slots = |cond: &str| {
        let keys = "    type: str\n    size: 6\n";
        let rest = format!("seq:\n  - id: x\n{keys}  - id: same\n    size: 0\n    if: '{cond}'\n");
        lowered(&described(&rest)).plan.rules[0].slots
    };
    assert_eq!(slots(r#"x.substring(0, 2) == "ab""#), 1);
    // One for a part, whatever it is compared with and however many
    // times.
    let twice =
        r#"x.substring(0, 2) == "ab" or x.substring(0, 2) == "cd" or "ef" == x.substring(0, 2)"#;
    assert_eq!(slots(twice), 1);
    let two = r#"x.substring(0, 2) == "ab" or x.substring(2, 4) == "ab""#;
    assert_eq!(slots(two), 2);
    // Which constant a whole string is takes one, as before, and the
    // string reversed or joined asks nothing more.
    assert_eq!(slots(r#"x == "abcdef""#), 1);
    let made = r#"x.reverse == "fedcba" or ("<" + x) == "<abcdef" or x == "abcdef""#;
    assert_eq!(slots(made), 1);
}

#[test]
fn a_field_named_as_a_method_of_strings_is_the_field() {
    // `reverse` is a field of the structure here, not its string turned.
    let rest = r#"
seq:
  - id: head
    type: head
  - id: same
    size: 0
    if: head.reverse == "ab"
types:
  head:
    seq:
      - id: reverse
        type: str
        size: 2
"#;
    let lowered = lowered(&described(rest));
    assert_eq!(
        data_of(&lowered, b"ab"),
        r#"{"head":{"reverse":"ab"},"same":""}"#
    );
    assert_eq!(data_of(&lowered, b"ba"), r#"{"head":{"reverse":"ba"}}"#);
}

#[test]
fn a_constant_that_an_instance_names_is_compared_as_a_constant() {
    let rest = |cond: &str| {
        format!(
            "seq:\n  - id: two\n    size: 3\n  - id: name\n    type: str\n    size: 2\n  - id: same\n    size: 0\n    if: '{cond}'\ninstances:\n  ack:\n    value: '[65, 67, 75]'\n  again:\n    value: ack\n  hi:\n    value: '\"hi\"'\n"
        )
    };
    let is = |cond: &str, input: &[u8]| {
        let lowered = lowered(&described(&rest(cond)));
        // Which constant the field is, in one slot: the instance is not
        // kept.
        assert_eq!(lowered.plan.rules[0].slots, 1, "{cond}");
        let data = data_of(&lowered, input);
        (data != "no match").then(|| data.contains("\"same\""))
    };
    assert_eq!(is("two == ack", b"ACKhi"), Some(true));
    assert_eq!(is("two == ack", b"ACLhi"), Some(false));
    assert_eq!(is("two != ack", b"ACLhi"), Some(true));
    assert_eq!(is("ack == two", b"ACKhi"), Some(true));
    assert_eq!(is("again != two", b"ACKhi"), Some(false));
    assert_eq!(is("name == hi", b"ACKhi"), Some(true));
    assert_eq!(is("hi == name", b"ACKho"), Some(false));
    // Not a constant of another sort.
    let unlike = refused(&described(&rest("name == ack")));
    assert_eq!(unlike, ["t/same: expr/a string compared with bytes"]);
}

#[test]
fn what_is_done_with_bytes_of_another_structure_is_refused_by_what_it_is() {
    let rest = |cond: &str| {
        format!(
            "seq:\n  - id: a\n    type: part\n  - id: b\n    type: part\n  - id: same\n    size: 0\n    if: '{cond}'\ntypes:\n  part:\n    seq:\n      - id: raw\n        size: 1\n      - id: name\n        type: str\n        size: 1\n      - id: n\n        type: u1\n"
        )
    };
    // Asked of the element just read: the same names as for what this
    // structure reads itself.
    let until = |cond: &str| {
        let parts = format!(
            "  - id: parts\n    type: part\n    repeat: until\n    repeat-until: '{cond}'\ntypes:"
        );
        let source = rest("true").replace("types:", &parts);
        refused(&described(&source)).join(", ")
    };
    for (cond, expected) in [
        ("_.raw == a.raw", "expr/bytes compared with no constant"),
        ("a.raw != _.raw", "expr/bytes compared with no constant"),
        ("_.raw < a.raw", "expr/order of bytes"),
        ("a.n >= _.raw", "expr/order of bytes"),
        (
            "_.name == a.name",
            "expr/a string compared with no constant",
        ),
        ("_.name > a.name", "expr/order of a string"),
        ("_.name + _.name == 2", "expr/a string joined to another"),
        ("a.n == _.raw", "expr/bytes compared with no constant"),
    ] {
        assert_eq!(until(cond), format!("t/parts: {expected}"), "{cond}");
    }
    assert_eq!(until("_.n == a.n"), "lowered");
    // Numbers of another structure are compared and added as before.
    let lowered = lowered(&described(&rest("a.n + 1 == b.n and a.n < b.n")));
    let read = |input: &[u8]| data_of(&lowered, input).contains("\"same\"");
    assert!(read(b"xy\x01xy\x02"));
    assert!(!read(b"xy\x02xy\x02"));
    // And so is what is asked of its bytes and of its strings.
    let asked = "a.raw == [120] and a.raw.size == b.name.length and a.raw[0] > b.raw[0]";
    let lowered = self::lowered(&described(&rest(asked)));
    let read = |input: &[u8]| data_of(&lowered, input).contains("\"same\"");
    assert!(read(b"xy\x01wy\x02"));
    assert!(!read(b"xy\x01xy\x02"));
    assert!(!read(b"yy\x01wy\x02"));
}

#[test]
fn a_list_of_bytes_gives_its_elements_as_a_list_of_numbers_does() {
    // A list of nothing but bytes is bytes for Kaitai. Its element at a
    // place that is read is found as that of any list written out.
    let rest = "seq:\n  - id: kind\n    type: s1\n  - id: n\n    type: u1\n  - id: body\n    size: '[3, 1, 0, 2][kind]'\n";
    let lowered = lowered(&described(rest));
    let read = |input: &[u8]| data_of(&lowered, input);
    assert_eq!(
        read(&[0, 9, 1, 2, 3]),
        r#"{"kind":0,"n":9,"body":"010203"}"#
    );
    assert_eq!(read(&[2, 9]), r#"{"kind":2,"n":9,"body":""}"#);
    assert_eq!(read(&[3, 9, 1, 2]), r#"{"kind":3,"n":9,"body":"0102"}"#);
    // A place that the list does not have is no match.
    assert_eq!(read(&[4, 9]), "no match");
    assert_eq!(read(&[-1i8 as u8, 9]), "no match");
}
