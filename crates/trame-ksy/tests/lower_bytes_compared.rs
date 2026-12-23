//! Bytes and strings compared with each other or put in order, lowered to
//! plans, and the plans run on bytes by the reference engine.
//!
//! Whether a comparison holds is seen in the data as a field `same` that
//! is read only when it does.

use std::path::{Path, PathBuf};

use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_KEPT, MAX_PIECES, lower};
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
fn refused(source: &str) -> String {
    match lower(&library(source)) {
        Ok(_) => "lowered".into(),
        Err(refused) => {
            let refused: Vec<String> = refused.iter().map(ToString::to_string).collect();
            refused.join(", ")
        }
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

/// A description whose first type is `t`, little-endian, with strings in
/// an encoding.
fn described_in(encoding: &str, rest: &str) -> String {
    format!("meta:\n  id: t\n  endian: le\n  encoding: {encoding}\n{rest}")
}

fn described(rest: &str) -> String {
    described_in("ASCII", rest)
}

/// Fields `a` and `b`, each with its keys, then a field `same` that is
/// read when a condition holds.
fn two(encoding: &str, a: &str, b: &str, cond: &str) -> String {
    let keys = |keys: &str| -> String { keys.lines().map(|key| format!("    {key}\n")).collect() };
    let (a, b) = (keys(a), keys(b));
    let rest =
        format!("seq:\n  - id: a\n{a}  - id: b\n{b}  - id: same\n    size: 0\n    if: '{cond}'\n");
    described_in(encoding, &rest)
}

/// Whether the field `same` is in the data of these bytes: nothing where
/// they do not match.
fn holds_in(lowered: &Lowered, input: &[u8]) -> Option<bool> {
    let data = data_of(lowered, input);
    (data != "no match").then(|| data.contains("\"same\""))
}

/// Whether a condition holds of bytes `a` and `b`, each ended by a zero.
fn of_bytes(cond: &str, a: &[u8], b: &[u8]) -> Option<bool> {
    let lowered = lowered(&two("ASCII", "terminator: 0", "terminator: 0", cond));
    holds_in(&lowered, &[a, &[0], b, &[0]].concat())
}

/// The same of strings in an encoding.
fn of_strings(encoding: &str, cond: &str, a: &[u8], b: &[u8]) -> Option<bool> {
    let keys = "type: strz";
    let lowered = lowered(&two(encoding, keys, keys, cond));
    holds_in(&lowered, &[a, &[0], b, &[0]].concat())
}

#[test]
fn bytes_that_are_read_are_the_same_or_not() {
    assert_eq!(of_bytes("a == b", b"abc", b"abc"), Some(true));
    assert_eq!(of_bytes("a == b", b"abc", b"abd"), Some(false));
    assert_eq!(of_bytes("a == b", b"abc", b"ab"), Some(false));
    assert_eq!(of_bytes("a == b", b"ab", b"abc"), Some(false));
    assert_eq!(of_bytes("a == b", b"", b""), Some(true));
    assert_eq!(of_bytes("a == b", b"", b"a"), Some(false));
    assert_eq!(of_bytes("a == b", b"a", b""), Some(false));
    assert_eq!(of_bytes("a == b", b"xbc", b"abc"), Some(false));
    assert_eq!(of_bytes("a != b", b"abc", b"abc"), Some(false));
    assert_eq!(of_bytes("a != b", b"abc", b"abd"), Some(true));
    assert_eq!(of_bytes("a != b", b"abc", b"abcd"), Some(true));
    assert_eq!(of_bytes("b == a", b"abc", b"abc"), Some(true));
    assert_eq!(of_bytes("a == a", b"abc", b"x"), Some(true));
}

#[test]
fn bytes_that_are_read_are_in_order() {
    // Byte by byte, each from 0 to 255.
    assert_eq!(of_bytes("a < b", b"abc", b"abd"), Some(true));
    assert_eq!(of_bytes("a < b", b"abd", b"abc"), Some(false));
    assert_eq!(of_bytes("a < b", b"abc", b"abc"), Some(false));
    assert_eq!(of_bytes("a < b", b"\x7f", b"\x80"), Some(true));
    assert_eq!(of_bytes("a < b", b"\xff", b"\x01"), Some(false));
    assert_eq!(of_bytes("a > b", b"\xff", b"\x01"), Some(true));
    assert_eq!(of_bytes("a > b", b"abc", b"abd"), Some(false));
    assert_eq!(of_bytes("a > b", b"abc", b"abc"), Some(false));
    assert_eq!(of_bytes("a <= b", b"abc", b"abc"), Some(true));
    assert_eq!(of_bytes("a <= b", b"abc", b"abd"), Some(true));
    assert_eq!(of_bytes("a <= b", b"abd", b"abc"), Some(false));
    assert_eq!(of_bytes("a >= b", b"abc", b"abc"), Some(true));
    assert_eq!(of_bytes("a >= b", b"abd", b"abc"), Some(true));
    assert_eq!(of_bytes("a >= b", b"abc", b"abd"), Some(false));
    // The first byte that differs says it, whatever follows.
    assert_eq!(of_bytes("a < b", b"a\xff\xff", b"b"), Some(true));
    assert_eq!(of_bytes("a > b", b"b", b"a\xff\xff"), Some(true));
    // What another value starts with comes before it.
    assert_eq!(of_bytes("a < b", b"ab", b"abc"), Some(true));
    assert_eq!(of_bytes("a > b", b"ab", b"abc"), Some(false));
    assert_eq!(of_bytes("a > b", b"abc", b"ab"), Some(true));
    assert_eq!(of_bytes("a < b", b"abc", b"ab"), Some(false));
    assert_eq!(of_bytes("a > b", b"aba", b"ab"), Some(true));
    assert_eq!(of_bytes("a < b", b"aba", b"ab"), Some(false));
    assert_eq!(of_bytes("a < b", b"", b"a"), Some(true));
    assert_eq!(of_bytes("a >= b", b"", b""), Some(true));
    assert_eq!(of_bytes("a > b", b"", b""), Some(false));
}

#[test]
fn what_is_compared_is_the_value_and_not_the_bytes_that_hold_it() {
    // Five bytes that lose their padding, and bytes up to a terminator.
    let source = two(
        "ASCII",
        "size: 5\npad-right: 0x2e",
        "terminator: 0x3b",
        "a == b",
    );
    let same = lowered(&source);
    assert_eq!(holds_in(&same, b"ab...ab;"), Some(true));
    assert_eq!(holds_in(&same, b"ab...ab.;"), Some(false));
    assert_eq!(holds_in(&same, b".....;"), Some(true));
    assert_eq!(holds_in(&same, b"abcdeabcde;"), Some(true));
    let before = lowered(&source.replace("a == b", "a < b"));
    assert_eq!(holds_in(&before, b"ab...ab.;"), Some(true));
    assert_eq!(holds_in(&before, b"ab...ab;"), Some(false));
    assert_eq!(holds_in(&before, b"ab.c.ab;"), Some(false));
    // A terminator that is part of the value is compared with it.
    let kept = "terminator: 0x3b\ninclude: true";
    let included = lowered(&two("ASCII", kept, kept, "a < b"));
    assert_eq!(holds_in(&included, b"a;ab;"), Some(true));
    assert_eq!(holds_in(&included, b"ab;a;"), Some(false));
    assert_eq!(holds_in(&included, b"a;a;"), Some(false));
}

#[test]
fn strings_are_the_same_or_in_order_as_their_bytes_are() {
    for encoding in ["ASCII", "UTF-8", "ISO-8859-1", "utf8", "latin1"] {
        let is = |cond: &str, a: &[u8], b: &[u8]| of_strings(encoding, cond, a, b);
        assert_eq!(is("a == b", b"abc", b"abc"), Some(true), "{encoding}");
        assert_eq!(is("a == b", b"abc", b"abd"), Some(false), "{encoding}");
        assert_eq!(is("a != b", b"abc", b"ab"), Some(true), "{encoding}");
        assert_eq!(is("a < b", b"abc", b"abd"), Some(true), "{encoding}");
        assert_eq!(is("a < b", b"ab", b"abc"), Some(true), "{encoding}");
        assert_eq!(is("a > b", b"b", b"abc"), Some(true), "{encoding}");
        assert_eq!(is("a <= b", b"abc", b"abc"), Some(true), "{encoding}");
        assert_eq!(is("a >= b", b"abc", b"abd"), Some(false), "{encoding}");
    }
    // In UTF-8 a character that comes after another is written with bytes
    // that do: U+00E9, U+20AC, U+1F600.
    let is = |cond: &str, a: &str, b: &str| of_strings("UTF-8", cond, a.as_bytes(), b.as_bytes());
    assert_eq!(is("a < b", "z", "\u{e9}"), Some(true));
    assert_eq!(is("a < b", "\u{e9}", "\u{20ac}"), Some(true));
    assert_eq!(is("a < b", "\u{20ac}", "\u{1f600}"), Some(true));
    assert_eq!(is("a > b", "\u{1f600}", "\u{ffff}"), Some(true));
    assert_eq!(is("a == b", "\u{20ac}", "\u{20ac}"), Some(true));
    // In ISO-8859-1 each byte is the character of its number.
    let is = |cond: &str, a: &[u8], b: &[u8]| of_strings("ISO-8859-1", cond, a, b);
    assert_eq!(is("a < b", b"\x7f", b"\xe9"), Some(true));
    assert_eq!(is("a > b", b"\xff", b"\xe9"), Some(true));
    // Two names of one encoding are one encoding.
    let source = two(
        "ASCII",
        "type: strz\nencoding: UTF-8",
        "type: strz\nencoding: utf8",
        "a == b",
    );
    assert_eq!(holds_in(&lowered(&source), b"ab\0ab\0"), Some(true));
    // Strings in UTF-16 are the same when their bytes are.
    let wide = "type: str\nsize: 4";
    let source = two("UTF-16LE", wide, wide, "a == b");
    let lowered = lowered(&source);
    assert_eq!(holds_in(&lowered, b"a\0b\0a\0b\0"), Some(true));
    assert_eq!(holds_in(&lowered, b"a\0b\0a\0c\0"), Some(false));
}

#[test]
fn strings_of_a_code_page_are_in_the_order_of_their_characters() {
    // What the suite says of code page 437: U+2591, the byte 0xb0, comes
    // after U+2524, the byte 0xb4.
    let is = |cond: &str, a: &[u8], b: &[u8]| of_strings("IBM437", cond, a, b);
    assert_eq!(is("a > b", b"\xb0", b"\xb4"), Some(true));
    assert_eq!(is("a < b", b"\xb0", b"\xb4"), Some(false));
    assert_eq!(is("a <= b", b"\xb4", b"\xb0"), Some(true));
    assert_eq!(is("a >= b", b"\xb4", b"\xb0"), Some(false));
    assert_eq!(is("a == b", b"\xb0", b"\xb0"), Some(true));
    assert_eq!(is("a >= b", b"\xb0", b"\xb0"), Some(true));
    // The first bytes that differ say it: 0xe1 is U+00DF, 0x80 is U+00C7.
    assert_eq!(is("a < b", b"ab\x80", b"ab\xe1"), Some(true));
    assert_eq!(is("a < b", b"ab\xe1\x80", b"ab\x80\xe1"), Some(false));
    // The lower half is ASCII, and comes before the rest.
    assert_eq!(is("a < b", b"a", b"b"), Some(true));
    assert_eq!(is("a < b", b"\x7f", b"\xff"), Some(true));
    assert_eq!(is("a < b", b"\xff", b"\x7f"), Some(false));
    // What another starts with comes before it.
    assert_eq!(is("a < b", b"\xb4", b"\xb4\xb0"), Some(true));
    assert_eq!(is("a > b", b"\xb4\xb0", b"\xb4"), Some(true));
    // A string that is written is its bytes in the code page.
    let source = two("IBM437", "type: strz", "size: 0", "a > \"\u{2524}\"");
    let lowered = lowered(&source);
    assert_eq!(holds_in(&lowered, b"\xb0\0"), Some(true));
    assert_eq!(holds_in(&lowered, b"\xb3\0"), Some(false));
    assert_eq!(holds_in(&lowered, b"\xb4\0"), Some(false));
    assert_eq!(holds_in(&lowered, b"\xb4a\0"), Some(true));
    // In Windows-1252, 0x80 is U+20AC and 0xff is U+00FF; 0x81 is no
    // character, and stands where U+0081 does.
    let is = |cond: &str, a: &[u8], b: &[u8]| of_strings("windows-1252", cond, a, b);
    assert_eq!(is("a > b", b"\x80", b"\xff"), Some(true));
    assert_eq!(is("a < b", b"\x81", b"\xa0"), Some(true));
    assert_eq!(is("a < b", b"\x81", b"\x80"), Some(true));
    assert_eq!(is("a > b", b"\x81", b"\x7f"), Some(true));
    // In Windows-1251, 0xc0 is U+0410 and 0xa8 is U+0401.
    let is = |cond: &str, a: &[u8], b: &[u8]| of_strings("CP1251", cond, a, b);
    assert_eq!(is("a > b", b"\xc0", b"\xa8"), Some(true));
    assert_eq!(is("a < b", b"\xa0", b"\xa8"), Some(true));
}

#[test]
fn strings_are_refused_where_their_bytes_do_not_say() {
    let keys = "type: strz";
    let of = |encoding: &str, cond: &str| refused(&two(encoding, keys, keys, cond));
    // One character is several bytes that are not in its order.
    for encoding in ["UTF-16LE", "UTF-16BE", "SJIS"] {
        let expected = format!("t/same: encoding/{encoding} for strings put in order");
        assert_eq!(of(encoding, "a < b"), expected);
        assert_eq!(of(encoding, "a >= b"), expected);
    }
    // Code page 932 writes some characters in more than one way.
    assert_eq!(
        of("SJIS", "a == b"),
        "t/same: encoding/SJIS for strings compared with each other"
    );
    assert_eq!(of("UTF-16BE", "a != b"), "lowered");
    // An encoding that is not known, and none.
    assert_eq!(of("KOI8-R", "a == b"), "t/same: encoding/KOI8-R");
    assert_eq!(of("KOI8-R", "a < b"), "t/same: encoding/KOI8-R");
    let none = "meta:\n  id: t\nseq:\n  - id: a\n    type: strz\n  - id: b\n    type: strz\n  - id: same\n    size: 0\n    if: a == b\n";
    assert_eq!(
        refused(none),
        "t/same: encoding/none for a string that is compared"
    );
    // Strings in two encodings.
    for cond in ["a == b", "a < b"] {
        let source = two("ASCII", "type: strz\nencoding: UTF-8", keys, cond);
        assert_eq!(
            refused(&source),
            "t/same: encoding/two for strings compared with each other"
        );
    }
    // A string that is written with a character the code page has not.
    let source = two("IBM437", keys, keys, "a < \"\u{20ac}\"");
    assert_eq!(refused(&source), "t/same: encoding/cannot write a constant");
    // Bytes and a string are not compared.
    let source = two("ASCII", keys, "size: 1", "a == b");
    assert_eq!(
        refused(&source),
        "t/same: expr/a string compared with bytes"
    );
    let source = two("ASCII", keys, "size: 1", "b <= a");
    assert_eq!(
        refused(&source),
        "t/same: expr/bytes compared with a string"
    );
    // Only strings are joined.
    let source = two("ASCII", "size: 1", "size: 1", "a + b == a");
    assert_eq!(
        refused(&source),
        "t/same: expr/bytes compared with no constant"
    );
    let source = two("ASCII", "size: 1", "size: 1", "a + b > a");
    assert_eq!(refused(&source), "t/same: expr/order of bytes");
}

#[test]
fn a_side_that_is_written_is_put_in_order() {
    let source = |cond: &str| {
        let rest = format!(
            "seq:\n  - id: a\n    size: 3\n  - id: name\n    type: str\n    size: 3\n  - id: same\n    size: 0\n    if: '{cond}'\ninstances:\n  ack:\n    value: '[65, 67, 75]'\n  ack2:\n    value: '[65, 67, 75, 50]'\n  word:\n    value: '\"ACK\"'\n"
        );
        described(&rest)
    };
    let is = |cond: &str, input: &[u8]| holds_in(&lowered(&source(cond)), input);
    assert_eq!(is("a < [65, 67, 76]", b"ACKxyz"), Some(true));
    assert_eq!(is("a < [65, 67, 75]", b"ACKxyz"), Some(false));
    assert_eq!(is("a <= [65, 67, 75]", b"ACKxyz"), Some(true));
    assert_eq!(is("[65, 67] < a", b"ACKxyz"), Some(true));
    assert_eq!(is("[65, 67] > a", b"ACKxyz"), Some(false));
    assert_eq!(is("[0x90, 67] > a", b"ACKxyz"), Some(true));
    assert_eq!(is("a > [0x90]", b"\x91\x00\x00xyz"), Some(true));
    // A constant that an instance names.
    assert_eq!(is("a < ack2", b"ACKxyz"), Some(true));
    assert_eq!(is("a > ack2", b"ACKxyz"), Some(false));
    assert_eq!(is("a >= ack", b"ACKxyz"), Some(true));
    assert_eq!(is("ack2 > a", b"ACKxyz"), Some(true));
    assert_eq!(is("ack2 > a", b"ACLxyz"), Some(false));
    // Strings.
    assert_eq!(is("name < \"xyzz\"", b"ACKxyz"), Some(true));
    assert_eq!(is("name < \"xyz\"", b"ACKxyz"), Some(false));
    assert_eq!(is("\"xy\" < name", b"ACKxyz"), Some(true));
    assert_eq!(is("name >= word", b"ACKxyz"), Some(true));
    assert_eq!(is("name >= word", b"ACKACJ"), Some(false));
    // Two sides that are written are compared without reading anything.
    assert_eq!(is("ack < ack2", b"ACKxyz"), Some(true));
    assert_eq!(is("ack2 <= ack", b"ACKxyz"), Some(false));
    assert_eq!(is("ack == ack", b"ACKxyz"), Some(true));
    assert_eq!(is("ack != ack2", b"ACKxyz"), Some(true));
    assert_eq!(is("[1, 2] < [1, 3]", b"ACKxyz"), Some(true));
    assert_eq!(is("[0xff] > [1, 3]", b"ACKxyz"), Some(true));
    assert_eq!(is("\"b\" > \"abc\"", b"ACKxyz"), Some(true));
    assert_eq!(is("\"abc\" == \"abc\"", b"ACKxyz"), Some(true));
    assert_eq!(is("\"abc\" != \"abc\"", b"ACKxyz"), Some(false));
    assert_eq!(is("word + \"2\" > word", b"ACKxyz"), Some(true));
    // In the order of their characters: U+FFFF before U+1F600.
    assert_eq!(is("\"\u{ffff}\" < \"\u{1f600}\"", b"ACKxyz"), Some(true));
    // Nothing is kept for them.
    assert_eq!(lowered(&source("ack < ack2")).plan.rules[0].slots, 0);
    // Which constant a value is is still one slot, with no loop.
    assert_eq!(lowered(&source("a == ack")).plan.rules[0].slots, 1);
    assert_eq!(lowered(&source("name != word")).plan.rules[0].slots, 1);
}

#[test]
fn a_string_joined_from_pieces_is_compared_piece_by_piece() {
    let source = |cond: &str| {
        let rest = format!(
            "seq:\n  - id: a\n    type: strz\n  - id: b\n    type: strz\n  - id: c\n    type: strz\n  - id: same\n    size: 0\n    if: '{cond}'\ninstances:\n  at_a:\n    value: '\"@\" + a'\n  both:\n    value: a + b\n"
        );
        described(&rest)
    };
    let is = |cond: &str, input: &[u8]| holds_in(&lowered(&source(cond)), input);
    assert_eq!(is("a + b == c", b"ab\0cd\0abcd\0"), Some(true));
    assert_eq!(is("a + b == c", b"ab\0cd\0abce\0"), Some(false));
    assert_eq!(is("a + b == c", b"ab\0cd\0abc\0"), Some(false));
    assert_eq!(is("a + b == c", b"ab\0cd\0abcde\0"), Some(false));
    assert_eq!(is("a + b == c", b"\0\0\0"), Some(true));
    assert_eq!(is("a + b == c", b"\0cd\0cd\0"), Some(true));
    assert_eq!(is("a + b == c", b"ab\0\0ab\0"), Some(true));
    assert_eq!(is("c == a + b", b"ab\0cd\0abcd\0"), Some(true));
    assert_eq!(is("c != a + b", b"ab\0cd\0abcd\0"), Some(false));
    // The joined side is the first or the second, in any order.
    assert_eq!(is("a + b < c", b"ab\0cd\0abce\0"), Some(true));
    assert_eq!(is("a + b < c", b"ab\0cd\0abcd\0"), Some(false));
    assert_eq!(is("a + b < c", b"ab\0cd\0abcde\0"), Some(true));
    assert_eq!(is("a + b > c", b"ab\0cd\0abc\0"), Some(true));
    assert_eq!(is("c < a + b", b"ab\0cd\0abc\0"), Some(true));
    assert_eq!(is("c >= a + b", b"ab\0cd\0abc\0"), Some(false));
    assert_eq!(is("c >= a + b", b"ab\0ce\0abd\0"), Some(true));
    // Pieces that are written among those that are read.
    assert_eq!(is("a + \"-\" + b == c", b"ab\0cd\0ab-cd\0"), Some(true));
    assert_eq!(is("a + \"-\" + b == c", b"ab\0cd\0ab+cd\0"), Some(false));
    assert_eq!(is("\"<\" + a + \">\" == c", b"ab\0\0<ab>\0"), Some(true));
    assert_eq!(is("\"<\" + a + \">\" == c", b"ab\0\0<ab\0"), Some(false));
    assert_eq!(is("\"<\" + a + \">\" < c", b"ab\0\0<ac\0"), Some(true));
    assert_eq!(is("c < \"<\" + a + \">\"", b"ab\0\0<ab\0"), Some(true));
    // A piece of no byte is no piece.
    assert_eq!(is("a + \"\" < c", b"ab\0\0ac\0"), Some(true));
    assert_eq!(is("\"\" + a + \"\" == c", b"ab\0\0ab\0"), Some(true));
    assert_eq!(is("a + \"\" < b + c", b"ab\0a\0c\0"), Some(true));
    assert_eq!(is("a + \"\" < b + c", b"ab\0a\0b\0"), Some(false));
    // What the suite says of a string that an instance joins: `"@" + two`
    // comes before `two`.
    assert_eq!(is("at_a < a", b"ACK\0\0\0"), Some(true));
    assert_eq!(is("at_a < a", b"?CK\0\0\0"), Some(false));
    assert_eq!(is("both == c", b"ab\0cd\0abcd\0"), Some(true));
    assert_eq!(is("both > c", b"ab\0cd\0abcc\0"), Some(true));
    // One of the two sides is one value that is read.
    for cond in ["a + b == b + a", "a + b < c + \"x\"", "at_a >= both"] {
        let expected = "t/same: expr/a string joined to another";
        assert_eq!(refused(&source(cond)), expected, "{cond}");
    }
}

#[test]
fn a_value_that_was_not_read_is_like_no_other() {
    let source = |cond: &str| {
        let rest = format!(
            "seq:\n  - id: n\n    type: u1\n  - id: a\n    size: 2\n    if: n & 1 != 0\n  - id: b\n    size: 2\n    if: n & 2 != 0\n  - id: same\n    size: 0\n    if: '{cond}'\n"
        );
        described(&rest)
    };
    let is = |cond: &str, input: &[u8]| holds_in(&lowered(&source(cond)), input);
    // Both are read.
    assert_eq!(is("a == b", b"\x03abab"), Some(true));
    assert_eq!(is("a != b", b"\x03abab"), Some(false));
    assert_eq!(is("a < b", b"\x03abac"), Some(true));
    // One of them is not, the first or the second.
    for input in [&b"\x01ab"[..], b"\x02ab", b"\x00"] {
        assert_eq!(is("a == b", input), Some(false), "{input:?}");
        assert_eq!(is("a != b", input), Some(true), "{input:?}");
        assert_eq!(is("a < b", input), Some(false), "{input:?}");
        assert_eq!(is("a <= b", input), Some(false), "{input:?}");
        assert_eq!(is("a > b", input), Some(false), "{input:?}");
        assert_eq!(is("a >= b", input), Some(false), "{input:?}");
        assert_eq!(is("b >= a", input), Some(false), "{input:?}");
    }
    // Not even itself.
    assert_eq!(is("a == a", b"\x00"), Some(false));
    assert_eq!(is("a != a", b"\x00"), Some(true));
    assert_eq!(is("a >= a", b"\x00"), Some(false));
    assert_eq!(is("a == a", b"\x01ab"), Some(true));
    // Nor what is written, when it is put in order with it.
    assert_eq!(is("a < [0xff, 0xff, 0xff]", b"\x00"), Some(false));
    assert_eq!(is("a > [0]", b"\x00"), Some(false));
    assert_eq!(is("a > [0]", b"\x01ab"), Some(true));
}

/// Two structures `a` and `b`, each a count, as many bytes and a name of
/// two letters, then what follows.
fn parts(rest: &str) -> String {
    let rest = format!(
        "seq:\n  - id: a\n    type: part\n  - id: b\n    type: part\n{rest}types:\n  part:\n    seq:\n      - id: len\n        type: u1\n      - id: raw\n        size: len\n      - id: name\n        type: str\n        size: 2\n"
    );
    described(&rest)
}

#[test]
fn values_that_other_structures_hold_are_compared() {
    let source = |cond: &str| parts(&format!("  - id: same\n    size: 0\n    if: '{cond}'\n"));
    let is = |cond: &str, input: &[u8]| holds_in(&lowered(&source(cond)), input);
    assert_eq!(is("a.raw == b.raw", b"\x02xyAA\x02xyBB"), Some(true));
    assert_eq!(is("a.raw == b.raw", b"\x02xyAA\x02xzBB"), Some(false));
    assert_eq!(is("a.raw == b.raw", b"\x02xyAA\x01xBB"), Some(false));
    assert_eq!(is("a.raw == b.raw", b"\x00AA\x00BB"), Some(true));
    assert_eq!(is("a.raw != b.raw", b"\x02xyAA\x01xBB"), Some(true));
    assert_eq!(is("a.raw < b.raw", b"\x01xAA\x02xyBB"), Some(true));
    assert_eq!(is("b.raw < a.raw", b"\x01xAA\x02xyBB"), Some(false));
    assert_eq!(is("a.name < b.name", b"\x00AA\x00AB"), Some(true));
    assert_eq!(is("a.name >= b.name", b"\x00AA\x00AB"), Some(false));
    assert_eq!(is("a.name == b.name", b"\x01xAB\x00AB"), Some(true));
    assert_eq!(is("a.name + b.name > a.name", b"\x00AA\x00AB"), Some(true));
    // Each value costs the rule that compares it two slots, where it
    // starts and how many bytes it is, and the comparison two that the
    // next field may use again; the structure that holds it keeps the
    // same two.
    let kept = lowered(&source("a.raw == b.raw"));
    assert_eq!(kept.plan.rules[0].slots, 6);
    let part = kept.plan.rules.iter().find(|rule| rule.name == "t::part");
    assert_eq!(part.unwrap().slots, 3);

    // Asked of the element just read, of the last element of an array,
    // and of the structure above.
    let until = |cond: &str| {
        let rest = format!(
            "  - id: parts\n    type: part\n    repeat: until\n    repeat-until: '{cond}'\n"
        );
        lowered(&parts(&rest))
    };
    let count = |lowered: &Lowered, input: &[u8]| {
        let data = data_of(lowered, input);
        (data != "no match").then(|| data.matches("\"len\"").count() - 2)
    };
    let input = b"\x01xAA\x01yBB\x01yCC\x01xBB\x01zAA";
    assert_eq!(count(&until("_.raw == a.raw"), input), Some(2));
    assert_eq!(count(&until("a.raw == _.raw"), input), Some(2));
    assert_eq!(count(&until("_.raw != b.raw"), input), Some(2));
    assert_eq!(count(&until("_.raw > b.raw"), input), Some(3));
    assert_eq!(count(&until("_.name == b.name"), input), Some(2));
    assert_eq!(count(&until("_.name < b.name"), input), Some(3));
    let last_of = parts(
        "  - id: list\n    size: 2\n    repeat: expr\n    repeat-expr: 2\n  - id: x\n    size: 2\n  - id: same\n    size: 0\n    if: x == list.last\n  - id: after\n    size: 0\n    if: x > list.last\n",
    );
    let last = lowered(&last_of);
    let data = |input: &[u8]| data_of(&last, input);
    assert!(data(b"\x00AA\x00BBabcdcd").contains("\"same\""));
    assert!(!data(b"\x00AA\x00BBabcdab").contains("\"same\""));
    assert!(!data(b"\x00AA\x00BBabcdcd").contains("\"after\""));
    assert!(data(b"\x00AA\x00BBabcdce").contains("\"after\""));
    // Of another element than the last, bytes are not compared yet.
    let first = last_of.replace("x > list.last", "x > list.first");
    assert_eq!(refused(&first), "t/after: expr/order of bytes");
    let second = last_of.replace("x > list.last", "x == list[1]");
    assert_eq!(
        refused(&second),
        "t/after: expr/bytes compared with no constant"
    );
}

#[test]
fn a_structure_compares_its_values_with_those_above_it() {
    let source = |cond: &str| {
        let rest = format!(
            "seq:\n  - id: key\n    size: 2\n  - id: word\n    type: strz\n  - id: inner\n    type: inner\n    repeat: expr\n    repeat-expr: 2\ntypes:\n  inner:\n    seq:\n      - id: raw\n        size: 2\n      - id: name\n        type: strz\n      - id: same\n        size: 0\n        if: '{cond}'\n"
        );
        described(&rest)
    };
    let count = |cond: &str, input: &[u8]| {
        let data = data_of(&lowered(&source(cond)), input);
        (data != "no match").then(|| data.matches("\"same\"").count())
    };
    let input = b"kkab\0kkab\0kjb\0";
    assert_eq!(count("raw == _parent.key", input), Some(1));
    assert_eq!(count("_root.key != raw", input), Some(1));
    assert_eq!(count("raw < _parent.key", input), Some(1));
    assert_eq!(count("raw <= _parent.key", input), Some(2));
    assert_eq!(count("name == _parent.word", input), Some(1));
    assert_eq!(count("name > _root.word", input), Some(1));
    assert_eq!(count("_parent.word + name > name", input), Some(1));
}

#[test]
fn values_in_bytes_of_a_size_are_compared_where_they_are() {
    // A structure in eight bytes of its own, after three others: an
    // address is counted from the start of the stream, not of the bytes
    // that the structure is given.
    let source = |cond: &str| {
        let rest = format!(
            "seq:\n  - id: head\n    size: 3\n  - id: body\n    type: inner\n    size: 8\n  - id: tail\n    size: 2\ntypes:\n  inner:\n    seq:\n      - id: a\n        size: 2\n      - id: b\n        size: 3\n      - id: same\n        size: 0\n        if: '{cond}'\n"
        );
        described(&rest)
    };
    let is = |cond: &str, input: &[u8]| holds_in(&lowered(&source(cond)), input);
    assert_eq!(is("a < b", b"xyzababc...zz"), Some(true));
    assert_eq!(is("a < b", b"xyzabab\0...zz"), Some(true));
    assert_eq!(is("b < a", b"xyzabaa\0...zz"), Some(true));
    assert_eq!(is("a == a", b"xyzabaa\0...zz"), Some(true));
    // A value above it is outside the bytes it is given, and in the same
    // stream.
    assert_eq!(is("b == _parent.head", b"xyzabxyz...zz"), Some(true));
    assert_eq!(is("b == _parent.head", b"xyzabxyy...zz"), Some(false));
    assert_eq!(is("_root.head > b", b"xyzabxyy...zz"), Some(true));
    // And the structure above compares what the one inside holds.
    let outside = described(
        "seq:\n  - id: head\n    size: 3\n  - id: body\n    type: inner\n    size: 8\n  - id: same\n    size: 0\n    if: body.b == head\ntypes:\n  inner:\n    seq:\n      - id: a\n        size: 2\n      - id: b\n        size: 3\n",
    );
    let lowered = lowered(&outside);
    assert_eq!(holds_in(&lowered, b"xyzabxyz..."), Some(true));
    assert_eq!(holds_in(&lowered, b"xyzabxyy..."), Some(false));
}

#[test]
fn bytes_that_are_decoded_are_compared_only_in_their_own_stream() {
    // Decoded bytes are in a stream of their own: where they are means
    // nothing outside it.
    let decoded = "size: 2\nprocess: xor(1)";
    for cond in ["a == b", "b < a", "b != a"] {
        let source = two("ASCII", "size: 2", decoded, cond);
        assert_eq!(
            refused(&source),
            "t/same: process/decoded bytes: compared",
            "{cond}"
        );
    }
    // A structure that is read in decoded bytes compares what it reads
    // there.
    let source = |cond: &str| {
        let rest = format!(
            "seq:\n  - id: key\n    size: 2\n  - id: body\n    type: inner\n    size: 4\n    process: xor(0x20)\n  - id: outside\n    size: 0\n    if: body.a == key\ntypes:\n  inner:\n    seq:\n      - id: a\n        size: 2\n      - id: b\n        size: 2\n      - id: same\n        size: 0\n        if: '{cond}'\n"
        );
        described(&rest)
    };
    let inside = source("a < b").replace("body.a == key", "true");
    let lowered = lowered(&inside);
    assert_eq!(holds_in(&lowered, b"kkABAC"), Some(true));
    assert_eq!(holds_in(&lowered, b"kkACAB"), Some(false));
    assert_eq!(holds_in(&lowered, b"kkABAB"), Some(false));
    // Not with what is outside them, from inside or from outside.
    assert_eq!(
        refused(&source("a < b")),
        "t/body: process/decoded bytes read from outside"
    );
    let above = source("a == _parent.key").replace("body.a == key", "true");
    assert_eq!(
        refused(&above),
        "t/body: process/structure that reads outside its decoded bytes"
    );
}

#[test]
fn more_values_than_a_rule_keeps_are_refused() {
    // Two slots a value: seventeen values are more than a rule keeps.
    let source = |count: usize| {
        let fields: String = (0..count)
            .map(|at| format!("  - id: f{at}\n    size: 1\n"))
            .collect();
        let pairs: Vec<String> = (1..count).map(|at| format!("f0 == f{at}")).collect();
        let cond = pairs.join(" and ");
        described(&format!(
            "seq:\n{fields}  - id: same\n    size: 0\n    if: '{cond}'\n"
        ))
    };
    assert_eq!(
        refused(&source(MAX_KEPT / 2 + 1)),
        format!("t: type/more than {MAX_KEPT} values kept")
    );
    let lowered = lowered(&source(4));
    assert_eq!(holds_in(&lowered, b"aaaa"), Some(true));
    assert_eq!(holds_in(&lowered, b"aaab"), Some(false));
    assert_eq!(holds_in(&lowered, b"abaa"), Some(false));
}

#[test]
fn comparing_long_values_often_ends_with_an_error() {
    // A comparison takes a step for each byte that the two values share:
    // a run has so many steps for each byte it is given, and gives up
    // past them.
    let source = |times: usize| {
        let conds: String = (0..times)
            .map(|at| format!("  - id: s{at}\n    size: 0\n    if: a == b\n"))
            .collect();
        described(&format!(
            "seq:\n  - id: a\n    size: 300000\n  - id: b\n    size: 300000\n{conds}"
        ))
    };
    let input = vec![b'0'; 600_000];
    let often = lowered(&source(40));
    assert!(plan::run(&often.plan, &input).is_err());
    // Two comparisons are within what a run may take.
    let twice = lowered(&source(2));
    let data = data_of(&twice, &input);
    assert_eq!(data.matches("\"s").count(), 2);
    // Values that differ early take few steps, however often.
    let mut early = input;
    early[0] = b'1';
    let data = data_of(&often, &early);
    assert!(data.starts_with("{\"a\":\"31"), "{}", &data[..20]);
    assert_eq!(data.matches("\"s").count(), 0);
}

#[test]
fn a_side_of_more_pieces_than_it_may_have_is_refused() {
    // Instances that each join the one below so many times: by four, 4,
    // 16 and 64 pieces, and 65 with one more.
    let source = |cond: &str, levels: usize, times: usize| {
        let mut instances = String::new();
        for level in 0..levels {
            let below = match level {
                0 => "x".to_string(),
                _ => format!("p{}", level - 1),
            };
            let joined = vec![below; times].join(" + ");
            instances += &format!("  p{level}:\n    value: {joined}\n");
        }
        described(&format!(
            "seq:\n  - id: x\n    type: str\n    size: 1\n  - id: y\n    type: strz\n  - id: same\n    size: 0\n    if: '{cond}'\ninstances:\n{instances}"
        ))
    };
    assert_eq!(MAX_PIECES, 64);
    let most = lowered(&source("p2 == y", 3, 4));
    let input = |letters: &[u8]| [b"a", letters, b"\0"].concat();
    assert_eq!(holds_in(&most, &input(&[b'a'; 64])), Some(true));
    assert_eq!(holds_in(&most, &input(&[b'a'; 63])), Some(false));
    assert_eq!(holds_in(&most, &input(&[b'a'; 65])), Some(false));
    let expected = "t/same: expr/a string joined from more than 64 pieces";
    assert_eq!(refused(&source("p2 + x == y", 3, 4)), expected);
    assert_eq!(refused(&source("y < x + p2", 3, 4)), expected);
    // Far more pieces than could be looked at one by one: 16 to the power
    // of 8 on each side.
    assert_eq!(refused(&source("p7 == p7", 8, 16)), expected);
    assert_eq!(refused(&source("p7 >= y", 8, 16)), expected);
}

/// Entries of a count and a name of as many bytes, up to one of no name,
/// with these keys.
fn entries(keys: &str) -> String {
    let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
    described(&format!(
        "seq:\n  - id: entries\n    type: entry\n    repeat: until\n{keys}types:\n  entry:\n    seq:\n      - id: len\n        type: u1\n      - id: name\n        size: len\n"
    ))
}

/// How many entries these bytes are: nothing where they do not match.
fn entries_in(lowered: &Lowered, input: &[u8]) -> Option<usize> {
    let data = data_of(lowered, input);
    (data != "no match").then(|| data.matches("\"len\"").count())
}

#[test]
fn an_element_is_compared_with_the_one_before_it() {
    // Names in order, each after the one before it: what the gallery
    // asks of the entries of a directory.
    let until = "repeat-until: _.len == 0\nvalid:\n";
    let in_order = [
        "  expr: '_index == 0 or _.len == 0 or _.name > entries[_index - 1].name'",
        "  expr: '_index != 0 and _.len != 0 ? _.name > entries[_index - 1].name : true'",
        "  expr: '_index != 0 and _.len != 0 ? entries[_index - 1].name < _.name : true'",
    ];
    for valid in in_order {
        let lowered = lowered(&entries(&format!("{until}{valid}")));
        let count = |input: &[u8]| entries_in(&lowered, input);
        assert_eq!(count(b"\x01a\x01b\x02ba\x00"), Some(4), "{valid}");
        assert_eq!(count(b"\x02ab\x01b\x01c\x00"), Some(4), "{valid}");
        assert_eq!(count(b"\x01a\x00"), Some(2), "{valid}");
        assert_eq!(count(b"\x00"), Some(1), "{valid}");
        // Out of order, at the second entry or at the last.
        assert_eq!(count(b"\x01b\x01a\x00"), None, "{valid}");
        assert_eq!(count(b"\x01a\x01b\x01a\x00"), None, "{valid}");
        assert_eq!(count(b"\x01a\x01a\x00"), None, "{valid}");
        // With the one before it and no other: `b` comes after `a`, and
        // not after `c`.
        assert_eq!(count(b"\x01a\x01c\x01b\x00"), None, "{valid}");
        assert_eq!(count(b"\x01c\x01a\x01b\x00"), None, "{valid}");
        // Not with itself: a name is not after itself.
        assert_eq!(count(b"\x01a\x01b\x00"), Some(3), "{valid}");
    }
    // Two slots for where the name of the entry before is, beside the two
    // of the entry just read and its count, the two of the comparison,
    // and the number of the entry and the flag of the repetition.
    let kept = lowered(&entries(&format!("{until}{}", in_order[0])));
    assert_eq!(kept.plan.rules[0].slots, 9);

    // The first entry has none before it: no match where it is looked
    // for.
    let unguarded = format!("{until}  expr: _.name != entries[_index - 1].name");
    let lowered = lowered(&entries(&unguarded));
    assert_eq!(entries_in(&lowered, b"\x01a\x00"), None);
    assert_eq!(entries_in(&lowered, b"\x00"), None);

    // Asked where the repetition ends: up to a name that is the one
    // before it.
    let twice = "repeat-until: _index != 0 and _.name == entries[_index - 1].name";
    let lowered = self::lowered(&entries(twice));
    let count = |input: &[u8]| entries_in(&lowered, input);
    assert_eq!(count(b"\x01a\x01b\x01b\x01c"), Some(3));
    assert_eq!(count(b"\x01a\x01b\x01a\x01a\x01a"), Some(4));
    assert_eq!(count(b"\x00\x00"), Some(2));
    assert_eq!(count(b"\x01a\x01b\x01a"), None);

    // Asked of the element before alone: up to the entry after one whose
    // name is `b` or comes after it.
    let after = "repeat-until: _index != 0 and entries[_index - 1].name >= [0x62]";
    let lowered = self::lowered(&entries(after));
    let count = |input: &[u8]| entries_in(&lowered, input);
    assert_eq!(count(b"\x01a\x01b\x01a\x01c"), Some(3));
    assert_eq!(count(b"\x01c\x01a\x01a"), Some(2));
    assert_eq!(count(b"\x01a\x01a\x01c"), None);

    // The same of a string.
    let text = entries(&format!("{until}{}", in_order[0])).replace(
        "      - id: name\n        size: len\n",
        "      - id: name\n        type: str\n        size: len\n",
    );
    let lowered = self::lowered(&text);
    assert_eq!(entries_in(&lowered, b"\x01a\x01b\x02ba\x00"), Some(4));
    assert_eq!(entries_in(&lowered, b"\x01a\x02ba\x01b\x00"), None);
}

#[test]
fn a_structure_that_holds_itself_keeps_its_entries_in_order() {
    // A name of two bytes or more is a directory: entries of its own, in
    // their own order. An element is not read again inside itself, and
    // need not be.
    let source = described(
        "seq:\n  - id: root\n    type: dir\ntypes:\n  dir:\n    seq:\n      - id: entries\n        type: entry\n        repeat: until\n        repeat-until: _.len == 0\n        valid:\n          expr: '_index == 0 or _.len == 0 or _.name > entries[_index - 1].name'\n  entry:\n    seq:\n      - id: len\n        type: u1\n      - id: name\n        size: len\n      - id: inner\n        type: dir\n        if: len > 1\n",
    );
    let lowered = lowered(&source);
    let count = |input: &[u8]| entries_in(&lowered, input);
    assert_eq!(count(b"\x01a\x01b\x00"), Some(3));
    assert_eq!(count(b"\x01a\x02bb\x01x\x01y\x00\x01c\x00"), Some(7));
    // Each directory compares its own names: `c` comes after `bb`, not
    // after `y`, and `x` need not come after `bb`.
    assert_eq!(count(b"\x02bb\x01a\x01y\x00\x01c\x00"), Some(6));
    assert_eq!(count(b"\x02bb\x02cc\x00\x00\x02dd\x01a\x00\x00"), Some(8));
    // Out of order inside, then outside.
    assert_eq!(count(b"\x01a\x02bb\x01y\x01x\x00\x01c\x00"), None);
    assert_eq!(count(b"\x01a\x02bb\x01x\x01y\x00\x01a\x00"), None);
    assert_eq!(count(b"\x02bb\x02cc\x00\x00\x02ba\x00\x00"), None);
}

#[test]
fn what_the_element_before_lacks_is_no_match() {
    // Seen as one type of several, the element before may not be of that
    // type: it is read again, as before, and is no match when it is not.
    let source = |until: &str| {
        described(&format!(
            "seq:\n  - id: entries\n    type:\n      switch-on: _index\n      cases:\n        1: other\n        _: entry\n    repeat: until\n    repeat-until: '{until}'\ntypes:\n  entry:\n    seq:\n      - id: len\n        type: u1\n      - id: name\n        size: len\n  other:\n    seq:\n      - id: len\n        type: u2\n"
        ))
    };
    let after = "_index == 3 and _.as<entry>.name != entries[_index - 1].as<entry>.name";
    let lowered = lowered(&source(after));
    assert_eq!(entries_in(&lowered, b"\x01a\x01\x00\x01b\x01c"), Some(4));
    assert_eq!(entries_in(&lowered, b"\x01a\x01\x00\x01b\x01b\x01c"), None);
    let after = "_index == 2 and _.as<entry>.name != entries[_index - 1].as<entry>.name";
    let lowered = self::lowered(&source(after));
    assert_eq!(entries_in(&lowered, b"\x01a\x01\x00\x01b\x01c"), None);

    // A part that the element before has not is no match either, and
    // not a value that was not read.
    let parts = described(
        "seq:\n  - id: entries\n    type: entry\n    repeat: until\n    repeat-until: _index != 0 and _.parts[0].name != entries[_index - 1].parts[0].name\ntypes:\n  entry:\n    seq:\n      - id: count\n        type: u1\n      - id: parts\n        type: part\n        repeat: expr\n        repeat-expr: count\n  part:\n    seq:\n      - id: name\n        size: 1\n",
    );
    let lowered = self::lowered(&parts);
    let count = |input: &[u8]| {
        let data = data_of(&lowered, input);
        (data != "no match").then(|| data.matches("\"count\"").count())
    };
    assert_eq!(count(b"\x01a\x02ab\x01b"), Some(3));
    assert_eq!(count(b"\x01a\x01b"), Some(2));
    assert_eq!(count(b"\x00\x01b"), None);
    assert_eq!(count(b"\x01a\x01a\x00\x01b"), None);

    // Nor a structure of the element before that is of another type than
    // the one it is seen as: its value is kept with whether it is there.
    let seen = described(
        "seq:\n  - id: entries\n    type: entry\n    repeat: until\n    repeat-until: _index != 0 and _.body.as<named>.name != entries[_index - 1].body.as<named>.name\ntypes:\n  entry:\n    seq:\n      - id: kind\n        type: u1\n      - id: body\n        type:\n          switch-on: kind\n          cases:\n            1: named\n            _: bare\n  named:\n    seq:\n      - id: name\n        size: 1\n  bare:\n    seq:\n      - id: count\n        type: u1\n",
    );
    let lowered = self::lowered(&seen);
    let count = |input: &[u8]| {
        let data = data_of(&lowered, input);
        (data != "no match").then(|| data.matches("\"kind\"").count())
    };
    assert_eq!(count(b"\x01a\x01a\x01b"), Some(3));
    assert_eq!(count(b"\x01a\x01b"), Some(2));
    assert_eq!(count(b"\x02a\x01b"), None);
    assert_eq!(count(b"\x01a\x01a\x02a\x01b"), None);
}

#[test]
fn a_choice_with_no_case_but_the_default_is_made_on_anything() {
    // What the suite reads with `switch_else_only`: bytes that choose
    // nothing, since every value of them is the default.
    let source = |on: &str, keys: &str| {
        described(&format!(
            "seq:\n  - id: indicator\n{keys}  - id: ut\n    type:\n      switch-on: '{on}'\n      cases:\n        _: data\ntypes:\n  data:\n    seq:\n      - id: value\n        size: 2\n"
        ))
    };
    let bytes = lowered(&source("indicator", "    size: 2\n"));
    assert_eq!(
        data_of(&bytes, b"abcd"),
        r#"{"indicator":"6162","ut":{"value":"6364"}}"#
    );
    assert_eq!(data_of(&bytes, b"abc"), "no match");
    // They are not looked at: nothing is kept of them.
    assert_eq!(bytes.plan.rules[0].slots, 0);
    let text = lowered(&source("indicator", "    type: strz\n"));
    assert_eq!(
        data_of(&text, b"ab\0cd"),
        r#"{"indicator":"ab","ut":{"value":"6364"}}"#
    );
    let joined = lowered(&source("indicator + \"!\"", "    type: strz\n"));
    assert_eq!(
        data_of(&joined, b"\0cd"),
        r#"{"indicator":"","ut":{"value":"6364"}}"#
    );
    let written = lowered(&source("[1, 2]", "    size: 0\n"));
    assert_eq!(
        data_of(&written, b"cd"),
        r#"{"indicator":"","ut":{"value":"6364"}}"#
    );
    // A number is worked out as before, and with a case beside the
    // default bytes are which of the cases they are.
    let number = lowered(&source("indicator", "    type: u1\n"));
    assert_eq!(number.plan.rules[0].slots, 1);
    let cases = source("indicator", "    size: 2\n").replace(
        "        _: data\n",
        "        _: data\n        '[1, 2]': data\n",
    );
    assert_eq!(lowered(&cases).plan.rules[0].slots, 1);
    // What is neither a number, bytes nor a string is still refused.
    let structure = source("indicator", "    type: data\n");
    assert_eq!(refused(&structure), "t/ut: expr/a structure as a value");
}

/// Whether a condition holds of a field `x` with these keys, in these
/// bytes: nothing where they do not match.
fn of_x(keys: &str, cond: &str, input: &[u8]) -> Option<bool> {
    let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
    let rest = format!("seq:\n  - id: x\n{keys}  - id: same\n    size: 0\n    if: '{cond}'\n");
    holds_in(&lowered(&described(&rest)), input)
}

#[test]
fn a_number_written_as_text_is_the_constant_that_writes_it() {
    let is = |cond: &str, input: &[u8]| of_x("type: s1", cond, input);
    assert_eq!(is(r#"x.to_s == "5""#, &[5]), Some(true));
    assert_eq!(is(r#"x.to_s == "5""#, &[6]), Some(false));
    assert_eq!(is(r#"x.to_s != "5""#, &[6]), Some(true));
    assert_eq!(is(r#"x.to_s != "5""#, &[5]), Some(false));
    assert_eq!(is(r#""-5" == x.to_s"#, &[0xfb]), Some(true));
    assert_eq!(is(r#""-5" == x.to_s"#, &[5]), Some(false));
    assert_eq!(is(r#"(x * 51).to_s == "255""#, &[5]), Some(true));
    assert_eq!(is(r#"x.to_s == "0""#, &[0]), Some(true));
    // Only as `to_s` writes it: no zero before it, no sign above zero.
    assert_eq!(is(r#"x.to_s == "05""#, &[5]), Some(false));
    assert_eq!(is(r#"x.to_s == "+5""#, &[5]), Some(false));
    assert_eq!(is(r#"x.to_s == "-0""#, &[0]), Some(false));
    assert_eq!(is(r#"x.to_s == "five""#, &[5]), Some(false));
    assert_eq!(is(r#"x.to_s == """#, &[0]), Some(false));
    // What is asked of bytes is a number, written the same way.
    let last = |cond: &str, input: &[u8]| of_x("size: 3", cond, input);
    assert_eq!(last(r#"x.last.to_s == "255""#, b"\x01\x42\xff"), Some(true));
    assert_eq!(last(r#"x.max.to_s == "255""#, b"\x01\xff\x42"), Some(true));
    assert_eq!(last(r#"x[1].to_s == "255""#, b"\x01\x42\xff"), Some(false));
    assert_eq!(last(r#"x.size.to_s == "3""#, b"\x01\x42\xff"), Some(true));
    assert_eq!(last(r#"[65, 255].max.to_s == "255""#, b"abc"), Some(true));
    // And through an instance that names the number.
    let named = "seq:\n  - id: raw\n    size: 2\n  - id: same\n    size: 0\n    if: 'last.to_s == \"53\"'\ninstances:\n  last:\n    value: raw.last\n";
    let named = lowered(&described(named));
    assert_eq!(holds_in(&named, b"a5"), Some(true));
    assert_eq!(holds_in(&named, b"5a"), Some(false));
    let text = |cond: &str, input: &[u8]| of_x("type: str\nsize: 2", cond, input);
    assert_eq!(text(r#"x.length.to_s == "2""#, b"ab"), Some(true));
    assert_eq!(text(r#"x.to_i(16).to_s == "171""#, b"ab"), Some(true));
    // The number that a string writes, written again.
    let again = |input: &[u8]| of_x("type: str\nsize: 3", r#"x.to_i.to_s == "12""#, input);
    assert_eq!(again(b"012"), Some(true));
    assert_eq!(again(b"+12"), Some(true));
    assert_eq!(again(b"120"), Some(false));
    assert_eq!(again(b"1 2"), None);
    // A choice of types is made on it, and the number is worked out once.
    let rest = r#"
seq:
  - id: x
    type: u1
  - id: body
    type:
      switch-on: (x + 1).to_s
      cases:
        '"1"': u1
        '"2"': u2
        '"256"': u4
"#;
    let lowered = lowered(&described(rest));
    let read = |input: &[u8]| data_of(&lowered, input);
    assert_eq!(read(&[0, 7]), r#"{"x":0,"body":7}"#);
    assert_eq!(read(&[1, 7, 7]), r#"{"x":1,"body":1799}"#);
    assert_eq!(read(&[255, 7, 0, 0, 0]), r#"{"x":255,"body":7}"#);
    assert_eq!(read(&[2, 7]), r#"{"x":2}"#);
    // The number read, and the sum that is compared three times.
    assert_eq!(lowered.plan.rules[0].slots, 2);
    // It is a string: not compared with bytes, and not a number.
    let bytes =
        "seq:\n  - id: x\n    type: u1\n  - id: same\n    size: 0\n    if: x.to_s == [53]\n";
    assert_eq!(
        refused(&described(bytes)),
        "t/same: expr/a string compared with bytes"
    );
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
fn what_the_suite_says_of_bytes_and_strings_in_order_holds_on_its_file() {
    let Some(suite) = suite() else {
        return;
    };
    // A description written for this test, on the file that the suite
    // reads with `expr_bytes_cmp` and `expr_3`: one byte, then three, as
    // bytes and as a string.
    let input = std::fs::read(suite.join("src/fixed_struct.bin")).unwrap();
    assert_eq!(&input[..4], b"PACK");
    let is = |cond: &str| {
        let rest = format!(
            "seq:\n  - id: one\n    size: 1\n  - id: two\n    size: 3\n  - id: same\n    size: 0\n    if: '{cond}'\ninstances:\n  word:\n    pos: 1\n    type: str\n    size: 3\n  ack:\n    value: '[65, 67, 75]'\n  ack2:\n    value: '[65, 67, 75, 50]'\n  hi_val:\n    value: '[0x90, 67]'\n  three:\n    value: '\"@\" + word'\n"
        );
        holds_in(&lowered(&described(&rest)), &input)
    };
    // The asserts of `expr_bytes_cmp`.
    assert_eq!(is("two == ack"), Some(true));
    assert_eq!(is("two != ack"), Some(false));
    assert_eq!(is("two < ack2"), Some(true));
    assert_eq!(is("two > ack2"), Some(false));
    assert_eq!(is("two <= ack2"), Some(true));
    assert_eq!(is("two >= ack2"), Some(false));
    assert_eq!(is("one < two"), Some(false));
    assert_eq!(is("hi_val > two"), Some(true));
    // Those of `expr_3`.
    assert_eq!(is("word == \"ACK\""), Some(true));
    assert_eq!(is("word != \"ACK\""), Some(false));
    assert_eq!(is("word < \"ACK2\""), Some(true));
    assert_eq!(is("word > \"ACK2\""), Some(false));
    assert_eq!(is("word <= \"ACK2\""), Some(true));
    assert_eq!(is("word >= \"ACK2\""), Some(false));
    assert_eq!(is("three < word"), Some(true));
}

#[test]
fn descriptions_of_the_suite_that_compare_what_is_read_are_lowered() {
    let Some(suite) = suite() else {
        return;
    };
    let formats = suite.join("formats");
    let read = |name: &str, file: &str| {
        let library = load(&formats.join(format!("{name}.ksy")), &formats).unwrap();
        let lowered = lower(&library).unwrap_or_else(|refused| panic!("{name}: {refused:?}"));
        let input = std::fs::read(suite.join("src").join(file)).unwrap();
        data_of(&lowered, &input)
    };
    assert_eq!(
        read("expr_bytes_cmp", "fixed_struct.bin"),
        r#"{"one":"50","two":"41434b"}"#
    );
    assert_eq!(
        read("expr_3", "fixed_struct.bin"),
        r#"{"one":80,"two":"ACK"}"#
    );
    assert_eq!(
        read("switch_else_only", "switch_opcodes.bin"),
        r#"{"opcode":83,"prim_byte":102,"indicator":"6f6f6261","ut":{"value":"72004942"}}"#
    );
    // Records up to one that is the last of those read first: of the
    // bytes themselves, then of a structure that holds them.
    // The last of the third is of no byte, as the last of the first is:
    // it stands before the byte that ends it, which is not taken.
    assert_eq!(
        read("repeat_until_term_bytes", "repeat_until_process.bin"),
        r#"{"records1":["e8ba",""],"records2":["aa","fa9eb8aa"],"records3":["aaaa",""]}"#
    );
    assert_eq!(
        read("repeat_until_term_struct", "repeat_until_process.bin"),
        r#"{"records1":[{"value":"e8ba"},{"value":""}],"records2":[{"value":"aa"},{"value":"fa9eb8aa"}],"records3":[{"value":"aaaa"},{"value":""}]}"#
    );
}

/// Bytes up to a `.` that is not taken, until a condition holds, then one
/// byte and how many of them were read.
fn up_to_a_dot(keys: &str, until: &str) -> Lowered {
    let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
    lowered(&described(&format!(
        "seq:\n  - id: words\n{keys}    repeat: until\n    repeat-until: '{until}'\n  - id: next\n    type: u1\n  - id: count\n    size: 0\n    if: words.size == 2\n"
    )))
}

#[test]
fn a_last_element_of_no_byte_is_in_the_data() {
    let keys = "terminator: 0x2e\nconsume: false";
    // The second element stands on the byte that ends the first, and so
    // would every one after it.
    let empty = up_to_a_dot(keys, "_.length == 0");
    assert_eq!(
        data_of(&empty, b"ab.c"),
        r#"{"words":["6162",""],"next":46,"count":""}"#
    );
    // The first one may be the last.
    assert_eq!(data_of(&empty, b".c"), r#"{"words":[""],"next":46}"#);
    // An element that took bytes is the last as it was: none follows it.
    let first = up_to_a_dot(keys, "_.length == 2");
    assert_eq!(data_of(&first, b"ab.c"), r#"{"words":["6162"],"next":46}"#);
    assert_eq!(
        data_of(&up_to_a_dot(keys, "_index == 1"), b"ab.c"),
        r#"{"words":["6162",""],"next":46,"count":""}"#
    );
    // A structure, with the fields that it reads.
    let held = described(
        "seq:\n  - id: words\n    type: word\n    terminator: 0x2e\n    consume: false\n    repeat: until\n    repeat-until: _.letters.length == 0\n  - id: next\n    type: u1\ntypes:\n  word:\n    seq:\n      - id: letters\n        size-eos: true\n",
    );
    assert_eq!(
        data_of(&lowered(&held), b"ab.c"),
        r#"{"words":[{"letters":"6162"},{"letters":""}],"next":46}"#
    );
    // What the last element was is what that round kept.
    let last = described(
        "seq:\n  - id: words\n    terminator: 0x2e\n    consume: false\n    repeat: until\n    repeat-until: _.length == 0\n  - id: same\n    size: 0\n    if: words.last.length == 0\n",
    );
    assert_eq!(holds_in(&lowered(&last), b"ab.c"), Some(true));
}

#[test]
fn a_last_element_of_no_byte_is_read_as_its_round_read_it() {
    // As many bytes as the number of the round: the first has none, and
    // is the last. Read again as the second, it would take a byte.
    let counted = described(
        "seq:\n  - id: words\n    size: _index\n    repeat: until\n    repeat-until: _.length == 0\n  - id: next\n    type: u1\n  - id: one\n    size: 0\n    if: words.size == 1\n",
    );
    assert_eq!(
        data_of(&lowered(&counted), b"abc"),
        r#"{"words":[""],"next":97,"one":""}"#
    );
    // The second has one byte when it is the third that is the last.
    let third = described(
        "seq:\n  - id: words\n    size: '_index == 2 ? 0 : 1'\n    repeat: until\n    repeat-until: _.length == 0\n  - id: next\n    type: u1\n",
    );
    assert_eq!(
        data_of(&lowered(&third), b"abc"),
        r#"{"words":["61","62",""],"next":99}"#
    );
    // An element that is told how long it is by the one before it is not
    // read again as its round read it, once that round has said what the
    // last one is: the bytes are refused, and no other element is given.
    let told = |until: &str| {
        lowered(&described(&format!(
            "seq:\n  - id: recs\n    type: 'rec(_index == 0 ? 1 : 1 - recs.last.len)'\n    repeat: until\n    repeat-until: '{until}'\n  - id: next\n    type: u1\ntypes:\n  rec:\n    params:\n      - id: len\n        type: u1\n    seq:\n      - id: body\n        size: len\n"
        )))
    };
    assert_eq!(data_of(&told("_.len == 0"), b"abc"), "no match");
    assert_eq!(
        data_of(&told("_.len == 1"), b"abc"),
        r#"{"recs":[{"body":"61"}],"next":98}"#
    );
}

#[test]
fn a_round_of_no_byte_that_is_not_the_last_is_no_match() {
    let keys = "terminator: 0x2e\nconsume: false";
    // Kaitai would read the empty element for ever, or as often as its
    // number says: the rounds end here, and the bytes are refused.
    assert_eq!(
        data_of(&up_to_a_dot(keys, "_.length == 3"), b"ab.c"),
        "no match"
    );
    assert_eq!(
        data_of(&up_to_a_dot(keys, "_index == 2"), b"ab.c"),
        "no match"
    );
    assert_eq!(
        data_of(&up_to_a_dot(keys, "_index == 2"), b".c"),
        "no match"
    );
}
