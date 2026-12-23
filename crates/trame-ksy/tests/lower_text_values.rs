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
    // What the gallery says of padding: all zeros, when there is some.
    let source = described(
        "
seq:
  - id: len
    type: u1
  - id: padding
    size: len
    valid:
      expr: '_.size != 0 ? _.max == 0 : true'
  - id: end
    size: 1
",
    );
    let lowered = lowered(&source);
    let data = |input: &[u8]| data_of(&lowered, input);
    assert_eq!(data(b"\x00!"), r#"{"len":0,"padding":"","end":"21"}"#);
    assert_eq!(
        data(b"\x02\x00\x00!"),
        r#"{"len":2,"padding":"0000","end":"21"}"#
    );
    assert_eq!(data(b"\x02\x00\x01!"), "no match");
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
