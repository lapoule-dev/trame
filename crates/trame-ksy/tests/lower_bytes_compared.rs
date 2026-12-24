//! Bytes and strings compared with each other or put in order, lowered to
//! plans, and the plans run on bytes by the reference engine.
//!
//! Whether a comparison holds is seen in the data as a field `same` that
//! is read only when it does.

use std::path::{Path, PathBuf};

use trame_core::json::json;
use trame_core::lower::{Lowered, MAX_CUTS, MAX_KEPT, MAX_NAMES, MAX_PIECES, lower};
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
fn strings_are_compared_in_utf_8_where_their_bytes_do_not_say() {
    let keys = "type: strz";
    let of = |encoding: &str, cond: &str| refused(&two(encoding, keys, keys, cond));
    let is = |encoding: &str, cond: &str, a: &[u8], b: &[u8]| {
        // A zero as wide as a character ends each.
        let zero = &[0, 0][usize::from(!encoding.starts_with("UTF-16"))..];
        let lowered = lowered(&two(encoding, keys, keys, cond));
        holds_in(&lowered, &[a, zero, b, zero].concat())
    };
    // One character is several bytes that are not in its order: U+0161 and
    // U+0062, U+FF5E and U+1F600.
    assert_eq!(is("UTF-16LE", "a < b", b"\x61\x01", b"\x62\0"), Some(false));
    assert_eq!(is("UTF-16LE", "a >= b", b"\x61\x01", b"\x62\0"), Some(true));
    let astral = b"\xd8\x3d\xde\x00";
    assert_eq!(is("UTF-16BE", "a < b", b"\xff\x5e", astral), Some(true));
    assert_eq!(is("SJIS", "a < b", b"\xb1", b"\x82\xa0"), Some(false));
    // Code page 932 writes some characters in more than one way.
    assert_eq!(is("SJIS", "a == b", b"\x81\xe6", b"\x87\x9a"), Some(true));
    assert_eq!(is("SJIS", "a != b", b"\x81\xe6", b"\x81\xe7"), Some(true));
    // An encoding that is not known, and none.
    assert_eq!(of("KOI8-U", "a == b"), "t/same: encoding/KOI8-U");
    assert_eq!(of("KOI8-U", "a < b"), "t/same: encoding/KOI8-U");
    let none = "meta:\n  id: t\nseq:\n  - id: a\n    type: strz\n  - id: b\n    type: strz\n  - id: same\n    size: 0\n    if: a == b\n";
    assert_eq!(
        refused(none),
        "t/same: encoding/none for a string that is compared"
    );
    // Strings in two encodings, one of which is not known.
    let source = two("KOI8-U", "type: strz\nencoding: UTF-8", keys, "a == b");
    assert_eq!(refused(&source), "t/same: encoding/KOI8-U");
    // A string that is written with a character the code page has not: put
    // in order it is, and never the same.
    let source = lowered(&two("IBM437", keys, "size: 0", "a < \"\u{20ac}\""));
    assert_eq!(holds_in(&source, b"\xb0\0"), Some(false));
    assert_eq!(holds_in(&source, b"\x80\0"), Some(true));
    let source = lowered(&two("IBM437", keys, keys, "a == \"\u{20ac}\""));
    assert_eq!(holds_in(&source, b"\x80\0\0"), Some(false));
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
    // Two that are joined from several pieces: one of them is made.
    assert_eq!(is("a + b == b + a", b"ab\0abab\0\0"), Some(true));
    assert_eq!(is("a + b == b + a", b"ab\0aba\0\0"), Some(false));
    assert_eq!(is("a + b < c + \"x\"", b"a\0b\0ab\0"), Some(true));
    assert_eq!(is("a + b < c + \"x\"", b"a\0bx\0ab\0"), Some(false));
    assert_eq!(is("at_a >= both", b"?\0\0\0"), Some(true));
    assert_eq!(is("at_a >= both", b"A\0\0\0"), Some(false));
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
    // Any other element is read again.
    let first = lowered(&last_of.replace("x > list.last", "x > list.first"));
    let second = lowered(&last_of.replace("x > list.last", "x == list[1]"));
    for (x, after_first, is_second) in [
        ("ab", false, false),
        ("cd", true, true),
        ("ac", true, false),
    ] {
        let input = [b"\x00AA\x00BBabcd", x.as_bytes()].concat();
        let found = [&first, &second].map(|lowered| data_of(lowered, &input).contains("after"));
        assert_eq!(found, [after_first, is_second], "{x}");
    }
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
fn bytes_that_are_decoded_are_compared_with_bytes_of_any_stream() {
    // Decoded bytes are in a stream of their own: they are compared as
    // they are once decoded, whichever side they are on.
    let decoded = "size: 2\nprocess: xor(0x20)";
    for (cond, [same, below, above]) in [
        ("a == b", [true, false, false]),
        ("b < a", [false, false, true]),
        ("b != a", [false, true, true]),
    ] {
        let source = two("ASCII", "size: 2", decoded, cond);
        let lowered = lowered(&source);
        assert_eq!(holds_in(&lowered, b"abAB"), Some(same), "{cond}");
        assert_eq!(holds_in(&lowered, b"abAC"), Some(below), "{cond}");
        assert_eq!(holds_in(&lowered, b"abAA"), Some(above), "{cond}");
    }
    // Two values that are each decoded into a stream.
    let both = lowered(&two("ASCII", decoded, "size: 2\nprocess: xor(1)", "a == b"));
    assert_eq!(holds_in(&both, b"AB`c"), Some(true));
    assert_eq!(holds_in(&both, b"ABab"), Some(false));
    // A structure that is read in decoded bytes compares what it reads
    // there.
    let source = |cond: &str| {
        let rest = format!(
            "seq:\n  - id: key\n    size: 2\n  - id: body\n    type: inner\n    size: 4\n    process: xor(0x20)\n  - id: outside\n    size: 0\n    if: body.a == key\ntypes:\n  inner:\n    seq:\n      - id: a\n        size: 2\n      - id: b\n        size: 2\n      - id: same\n        size: 0\n        if: '{cond}'\n"
        );
        described(&rest)
    };
    let inside = source("a < b").replace("body.a == key", "true");
    let inside = lowered(&inside);
    assert_eq!(holds_in(&inside, b"kkABAC"), Some(true));
    assert_eq!(holds_in(&inside, b"kkACAB"), Some(false));
    assert_eq!(holds_in(&inside, b"kkABAB"), Some(false));
    // And with what is outside them, from inside and from outside.
    let above = source("b == _parent.key").replace("body.a == key", "true");
    let above = lowered(&above);
    assert_eq!(holds_in(&above, b"ab..AB"), Some(true));
    assert_eq!(holds_in(&above, b"ab..AC"), Some(false));
    let outside = source("true").replace("id: outside", "id: same");
    let outside = outside.replacen("- id: same\n        size", "- id: other\n        size", 1);
    let outside = lowered(&outside);
    assert_eq!(holds_in(&outside, b"abAB.."), Some(true));
    assert_eq!(holds_in(&outside, b"abAC.."), Some(false));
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

/// Strings `a` and `b`, each ended by a zero, a byte `n` and a byte
/// `raw`, then a field `same` that is read when a condition holds. `k` is
/// a string made of two that are written.
fn made(encoding: &str, cond: &str) -> String {
    let cond = cond.replace('\'', "''");
    described_in(
        encoding,
        &format!(
            "seq:\n  - id: a\n    type: strz\n  - id: b\n    type: strz\n  - id: n\n    type: u1\n  - id: raw\n    size: 1\n  - id: same\n    size: 0\n    if: '{cond}'\ninstances:\n  k:\n    value: '\"hel\" + \"lo\"'\n"
        ),
    )
}

/// Whether a condition holds of two strings and a byte.
fn of_made(cond: &str, a: &str, b: &str, n: u8) -> Option<bool> {
    let lowered = lowered(&made("UTF-8", cond));
    let input = [a.as_bytes(), &[0], b.as_bytes(), &[0, n, b'r']].concat();
    holds_in(&lowered, &input)
}

#[test]
fn two_strings_joined_are_a_constant_when_they_are_its_head_and_its_tail() {
    let is = |a: &str, b: &str| of_made(r#"a + b == "abc""#, a, b, 0);
    assert_eq!(is("ab", "c"), Some(true));
    assert_eq!(is("a", "bc"), Some(true));
    assert_eq!(is("abc", ""), Some(true));
    assert_eq!(is("", "abc"), Some(true));
    assert_eq!(is("ab", "d"), Some(false));
    assert_eq!(is("ab", ""), Some(false));
    assert_eq!(is("abc", "c"), Some(false));
    assert_eq!(is("b", "c"), Some(false));
    assert_eq!(is("bc", "a"), Some(false));
    assert_eq!(is("", ""), Some(false));
    assert_eq!(of_made(r#"a + b == """#, "", "", 0), Some(true));
    assert_eq!(of_made(r#"a + b == """#, "a", "", 0), Some(false));
    assert_eq!(of_made(r#"a + b != "abc""#, "ab", "c", 0), Some(false));
    assert_eq!(of_made(r#"a + b != "abc""#, "ab", "d", 0), Some(true));
    assert_eq!(of_made(r#""abc" == a + b"#, "a", "bc", 0), Some(true));
    // Each piece is the head of one constant and the tail of another.
    let either = r#"a + b == "ab" or a + b == "ba""#;
    assert_eq!(of_made(either, "a", "b", 0), Some(true));
    assert_eq!(of_made(either, "b", "a", 0), Some(true));
    assert_eq!(of_made(either, "a", "a", 0), Some(false));
    assert_eq!(of_made(either, "ba", "", 0), Some(true));
    // More than two, joined either way round, and a piece that is written.
    assert_eq!(of_made(r#"a + b + a == "abcab""#, "ab", "c", 0), Some(true));
    assert_eq!(
        of_made(r#"a + b + a == "abcab""#, "ab", "d", 0),
        Some(false)
    );
    assert_eq!(
        of_made(r#"a + (b + a) == "abcab""#, "ab", "c", 0),
        Some(true)
    );
    assert_eq!(
        of_made(r#"a + (b + a) == "abcab""#, "a", "c", 0),
        Some(false)
    );
    assert_eq!(
        of_made(r#"a + "-" + b == "ab-c""#, "ab", "c", 0),
        Some(true)
    );
    assert_eq!(
        of_made(r#"a + "-" + b == "ab-c""#, "ab-", "c", 0),
        Some(false)
    );
    // What is done with the two joined.
    assert_eq!(
        of_made(r#"(a + b).reverse == "cba""#, "ab", "c", 0),
        Some(true)
    );
    assert_eq!(
        of_made(r#"(a + b).reverse == "cba""#, "c", "ba", 0),
        Some(false)
    );
    // A constant made of constants, and one that an instance names.
    assert_eq!(of_made("a + b == k", "he", "llo", 0), Some(true));
    assert_eq!(of_made("a + b == k", "he", "lo", 0), Some(false));
    // A constant is cut between two characters, not between two bytes.
    assert_eq!(of_made(r#"a + b == "éa""#, "é", "a", 0), Some(true));
    assert_eq!(of_made(r#"a + b == "éa""#, "", "éa", 0), Some(true));
    let halves = lowered(&made("UTF-8", r#"a + b == "éa""#));
    assert_eq!(holds_in(&halves, b"\xc3\0\xa9a\0\0r"), Some(false));
    // The fields say which constant they are: nothing else is kept.
    assert_eq!(halves.plan.rules[0].slots, 2);
    // Three pieces: which constant the first two are is kept once.
    let three = lowered(&made("UTF-8", r#"a + b + a == "abcab""#));
    assert_eq!(three.plan.rules[0].slots, 3);
    // Not where it is looked at once: no constant is cut in one way only
    // but the one of no character.
    let none = lowered(&made("UTF-8", r#"a + b + a == """#));
    assert_eq!(holds_in(&none, b"\0\0\0r"), Some(true));
    assert_eq!(holds_in(&none, b"\0b\0\0r"), Some(false));
    assert_eq!(none.plan.rules[0].slots, 2);
    // Pieces that are made themselves.
    let is = |cond: &str| of_made(cond, "ab", "c", 0);
    assert_eq!(is(r#"raw.to_s("ASCII") + a == "rab""#), Some(true));
    assert_eq!(is(r#"raw.to_s("ASCII") + a == "ab""#), Some(false));
    assert_eq!(is(r#"a.substring(0, 1) + b == "ac""#), Some(true));
    assert_eq!(is(r#"a.substring(0, 1) + b == "abc""#), Some(false));
    assert_eq!(is(r#"a.reverse + b == "bac""#), Some(true));
    let twice = r#"raw.to_s("ASCII") + raw.to_s("ASCII") == "rr""#;
    assert_eq!(is(twice), Some(true));
    let parts = r#"a.substring(1, 2) + a.substring(0, 1) == "ba""#;
    assert_eq!(is(parts), Some(true));
    assert_eq!(is(r#"a.reverse + a.reverse == "baba""#), Some(true));
    // A choice of types is made on the two joined.
    let choice = |cases: &str| {
        described(&format!(
            "seq:\n  - id: a\n    type: strz\n  - id: b\n    type: strz\n  - id: body\n    type:\n      switch-on: a + b\n      cases:\n{cases}"
        ))
    };
    let chosen = lowered(&choice("        '\"ab\"': u1\n        '\"abc\"': u2\n"));
    assert_eq!(
        data_of(&chosen, b"a\0b\x007"),
        r#"{"a":"a","b":"b","body":55}"#
    );
    assert_eq!(
        data_of(&chosen, b"a\0bc\x0078"),
        r#"{"a":"a","b":"bc","body":14391}"#
    );
    assert_eq!(data_of(&chosen, b"a\0c\x0078"), r#"{"a":"a","b":"c"}"#);
    // What two strings joined are not compared with, and what is not two
    // strings.
    assert_eq!(
        refused(&choice("        '[97]': u1\n")),
        "t/body: expr/a string compared with bytes"
    );
    for (cond, expected) in [
        ("a + b == [97]", "expr/a string compared with bytes"),
        (r#"a + raw == "abr""#, "expr/bytes compared with a string"),
        (r#"a + n == "ab""#, "expr/a number compared with a string"),
        (r#"raw + raw == "rr""#, "expr/bytes joined to another"),
        (
            r#"n + n == "2""#,
            "expr/a computed value compared with a string",
        ),
        ("(a + b).size == 3", "expr/method: size"),
    ] {
        let refusal = refused(&made("UTF-8", cond));
        assert_eq!(refusal, format!("t/same: {expected}"), "{cond}");
    }
}

#[test]
fn numbers_written_as_text_are_joined() {
    let is = |cond: &str, n: u8| of_made(cond, "", "", n);
    assert_eq!(is(r#"n.to_s + n.to_s == "9999""#, 99), Some(true));
    assert_eq!(is(r#"n.to_s + n.to_s == "9999""#, 9), Some(false));
    assert_eq!(is(r#"n.to_s + n.to_s == "99""#, 9), Some(true));
    // One constant, cut at two places that each write two numbers.
    let two = r#"n.to_s + (n + 9).to_s == "110""#;
    assert_eq!(is(two, 1), Some(true));
    assert_eq!(is(two, 11), Some(false));
    assert_eq!(is(r#"n.to_s + (n - 11).to_s == "110""#, 11), Some(true));
    assert_eq!(is(r#"a + n.to_s == "7""#, 7), Some(true));
    assert_eq!(is(r#"a + n.to_s == "7""#, 8), Some(false));
    // The digits of a number in two bytes, as the suite joins them.
    let digits = described(
        "seq:\n  - id: b1\n    type: u1\n  - id: b2\n    type: u1\n  - id: same\n    size: 0\n    if: 'd1.to_s + d2.to_s + d3.to_s + d4.to_s == \"0420\"'\ninstances:\n  d1:\n    value: b1 >> 4\n  d2:\n    value: b1 & 15\n  d3:\n    value: b2 >> 4\n  d4:\n    value: b2 & 15\n",
    );
    let digits = lowered(&digits);
    assert_eq!(holds_in(&digits, &[0x04, 0x20]), Some(true));
    assert_eq!(holds_in(&digits, &[0x04, 0x21]), Some(false));
    assert_eq!(holds_in(&digits, &[0x14, 0x20]), Some(false));
    // A digit above nine is two characters: the four are not these.
    assert_eq!(holds_in(&digits, &[0x04, 0x2a]), Some(false));
    // Two fields, and what is kept once: which constant each side of
    // the three joins is, and the three numbers that more than one
    // constant may write.
    assert_eq!(digits.plan.rules[0].slots, 2 + 2 * 3 + 3);
}

#[test]
fn a_string_with_values_inside_is_its_pieces_joined() {
    let is = |cond: &str, n: u8| of_made(cond, "ab", "c", n);
    assert_eq!(is(r#"f"{a}{b}" == "abc""#, 0), Some(true));
    assert_eq!(is(r#"f"{a}{b}" == "abd""#, 0), Some(false));
    assert_eq!(is(r#"f"{a}-{b}" == "ab-c""#, 0), Some(true));
    assert_eq!(is(r#"f"{a}" == "ab""#, 0), Some(true));
    assert_eq!(is(r#"f"{a}" != "ab""#, 0), Some(false));
    assert_eq!(is(r#"f"<{b}>" == "<c>""#, 0), Some(true));
    // A whole number is written as `to_s` writes it.
    assert_eq!(is(r#"f"{n}" == "99""#, 99), Some(true));
    assert_eq!(is(r#"f"{n}" == "99""#, 98), Some(false));
    assert_eq!(is(r#"f"{a}-{n}" == "ab-99""#, 99), Some(true));
    assert_eq!(is(r#"f"{a}-{n}" == "ab-99""#, 9), Some(false));
    assert_eq!(is(r#"f"{n + 1}" == "100""#, 99), Some(true));
    assert_eq!(is(r#"f"{n}{n}" == "77""#, 7), Some(true));
    // A string made inside, and one that an instance names.
    assert_eq!(is(r#"f"{a + b}!" == "abc!""#, 0), Some(true));
    assert_eq!(is(r#"f"{a.reverse}" == "ba""#, 0), Some(true));
    assert_eq!(is(r#"f"{a.substring(0, 1)}!" == "a!""#, 0), Some(true));
    assert_eq!(is(r#"f"{n.to_s}" == "7""#, 7), Some(true));
    assert_eq!(is(r#"f"{k}{b}" == "helloc""#, 0), Some(true));
    // Nothing inside, or only what is written: a constant.
    assert_eq!(is(r#"f"" == """#, 0), Some(true));
    assert_eq!(is(r#"f"abc" == "abc""#, 0), Some(true));
    assert_eq!(is(r#"f"abc" == "abd""#, 0), Some(false));
    assert_eq!(is(r#"f"abc".length == 3"#, 0), Some(true));
    assert_eq!(
        lowered(&made("UTF-8", r#"f"ab" == "ab""#)).plan.rules[0].slots,
        0
    );
    // A choice of types is made on it.
    let choice = |on: &str| {
        lowered(&described(&format!(
            "seq:\n  - id: n\n    type: u1\n  - id: body\n    type:\n      switch-on: '{on}'\n      cases:\n        '\"\"': u1\n        '\"n=7\"': u2\n"
        )))
    };
    assert_eq!(data_of(&choice("f\"\""), b"\x0778"), r#"{"n":7,"body":55}"#);
    assert_eq!(
        data_of(&choice("f\"n={n}\""), b"\x0778"),
        r#"{"n":7,"body":14391}"#
    );
    assert_eq!(data_of(&choice("f\"n={n}\""), b"\x0878"), r#"{"n":8}"#);
    // What is neither a string nor a number is refused as what it is.
    for (cond, expected) in [
        (r#"f"{raw}" == "r""#, "expr/bytes: to_s"),
        (r#"f"{a}" == [97]"#, "expr/a string compared with bytes"),
        (r#"f"{a}" == 1"#, "expr/string with values inside"),
    ] {
        let refusal = refused(&made("UTF-8", cond));
        assert_eq!(refusal, format!("t/same: {expected}"), "{cond}");
    }
}

#[test]
fn what_is_made_of_constants_alone_is_a_constant() {
    let is = |cond: &str, a: &str| of_made(cond, a, "", 0);
    assert_eq!(is(r#"("ab" + "cd").length == 4"#, ""), Some(true));
    assert_eq!(is(r#"("ab" + "cd").length == 5"#, ""), Some(false));
    assert_eq!(is(r#"("ab" + "cd").reverse == "dcba""#, ""), Some(true));
    assert_eq!(is(r#"("ab" + "cd").reverse == "abcd""#, ""), Some(false));
    assert_eq!(
        is(r#"("ab" + "cd").substring(1, 3) == "bc""#, ""),
        Some(true)
    );
    assert_eq!(
        is(r#"("ab" + "cd").substring(1, 3) == "ab""#, ""),
        Some(false)
    );
    assert_eq!(is(r#"("ab" + "cd").substring(1, 1) == """#, ""), Some(true));
    assert_eq!(is(r#"("12" + "34").to_i == 1234"#, ""), Some(true));
    assert_eq!(is(r#"("12" + "34").to_i + 1 == 1235"#, ""), Some(true));
    assert_eq!(is(r#""ab".reverse.reverse + "c" == "abc""#, ""), Some(true));
    // Through the instances that name it, alone or in what is made.
    assert_eq!(is("k.length == 5", ""), Some(true));
    assert_eq!(is(r#"k.reverse == "olleh""#, ""), Some(true));
    assert_eq!(is(r#"k.substring(1, 4) == "ell""#, ""), Some(true));
    assert_eq!(is(r#"(k + "!").length == 6"#, ""), Some(true));
    assert_eq!(is(r#"(k + k).reverse == "olleholleh""#, ""), Some(true));
    assert_eq!(is(r#"(k + k).substring(4, 6) == "oh""#, ""), Some(true));
    assert_eq!(is(r#"a == k + "!""#, "hello!"), Some(true));
    assert_eq!(is(r#"a == k + "!""#, "hello"), Some(false));
    // Compared with what is read, and put in order with it.
    assert_eq!(is("a == k", "hello"), Some(true));
    assert_eq!(is("a == k", "hellp"), Some(false));
    assert_eq!(is("a < k", "hell"), Some(true));
    assert_eq!(is("a < k", "help"), Some(false));
    assert_eq!(is(r#"a == "ab".reverse"#, "ba"), Some(true));
    assert_eq!(is(r#"a == "ab".reverse"#, "ab"), Some(false));
    assert_eq!(is(r#"a > ("b" + "c")"#, "bd"), Some(true));
    assert_eq!(is(r#"a > ("b" + "c")"#, "bb"), Some(false));
    // Bytes that are written, read as text.
    assert_eq!(is(r#"[97, 98].to_s("ASCII") == a"#, "ab"), Some(true));
    assert_eq!(is(r#"[97, 98].to_s("ASCII") == a"#, "abc"), Some(false));
    assert_eq!(is(r#"[97, 98].to_s("ASCII").length == 2"#, ""), Some(true));
    assert_eq!(
        is(r#"[0xc3, 0xa9].to_s("UTF-8").length == 1"#, ""),
        Some(true)
    );
    assert_eq!(
        is(r#"[0xc3, 0xa9].to_s("UTF-8") + "a" == a"#, "éa"),
        Some(true)
    );
    // Nothing is kept for a constant.
    let constant = lowered(&made("UTF-8", r#"("ab" + "cd").reverse == "dcba""#));
    assert_eq!(constant.plan.rules[0].slots, 0);
    // A part that the string does not have is not made: it is asked as
    // a part of a string that is written is, and has no answer.
    let lacking = lowered(&made("UTF-8", r#"("ab" + "cd").substring(1, 9) == "bcd""#));
    assert_eq!(data_of(&lacking, b"\0\0\0r"), "no match");
    // Bytes that are not text in the encoding are not made.
    let no_text = lowered(&made("UTF-8", r#"[0xc3].to_s("UTF-8").length == 1"#));
    assert_eq!(data_of(&no_text, b"\0\0\0r"), "no match");
}

/// Instances that each join the one below so many times, the first of
/// them joining `leaf`.
fn joined_over(leaf: &str, levels: usize, times: usize) -> String {
    let mut instances = String::from("instances:\n");
    for level in 0..levels {
        let below = match level {
            0 => leaf.to_string(),
            _ => format!("p{}", level - 1),
        };
        let joined = vec![below; times].join(" + ");
        instances += &format!("  p{level}:\n    value: '{}'\n", joined.replace('\'', "''"));
    }
    instances
}

#[test]
fn a_constant_is_made_of_so_many_pieces_and_no_more() {
    // Thirty-two strings and the thirty-one joins between them are what
    // is looked at; one more string is two more, and the plan then joins
    // them.
    assert_eq!(MAX_PIECES, 64);
    let long = |strings: usize| {
        let joined = vec!["\"a\""; strings].join(" + ");
        made("UTF-8", &format!("({joined}).length == {strings}"))
    };
    for (strings, slots) in [(32, 0), (33, 3)] {
        let long = lowered(&long(strings));
        assert_eq!(long.plan.rules[0].slots, slots);
        assert_eq!(holds_in(&long, b"\0\0\0r"), Some(true));
    }
    // Far more pieces than could be looked at one by one: 16 to the power
    // of 8.
    let deep = |cond: &str| {
        let instances = joined_over("\"a\"", 8, 16);
        described(&format!(
            "seq:\n  - id: same\n    size: 0\n    if: '{cond}'\n{instances}"
        ))
    };
    // Each is made once, and what they make is more than a run may.
    let made = lowered(&deep("p7.length == 1"));
    assert_eq!(
        plan::run(&made.plan, b""),
        Err(plan::Error::TooManySteps { most: 1 << 18 })
    );
    assert_eq!(
        refused(&deep("p7 == \"a\"")),
        "t/same: expr/a string joined from more than 64 pieces"
    );
}

#[test]
fn the_constants_of_a_joined_string_are_cut_in_so_many_ways_and_no_more() {
    assert_eq!(MAX_CUTS, 256);
    // A constant of 255 characters is cut at 256 places.
    let long = |length: usize| {
        let constant = "ab".repeat(length).split_at(length).0.to_string();
        (made("UTF-8", &format!("a + b == \"{constant}\"")), constant)
    };
    let (source, constant) = long(255);
    let most = lowered(&source);
    let (head, tail) = constant.split_at(100);
    let input = |a: &str, b: &str| [a.as_bytes(), &[0], b.as_bytes(), &[0, 0, b'r']].concat();
    assert_eq!(holds_in(&most, &input(head, tail)), Some(true));
    assert_eq!(holds_in(&most, &input(tail, head)), Some(false));
    assert_eq!(holds_in(&most, &input("", &constant)), Some(true));
    let expected = "t/same: expr/a joined string compared with constants cut in more than 256 ways";
    assert_eq!(refused(&long(256).0), expected);
    // The heads of a constant are cut again where the head is joined
    // itself: 22 heads of 0 to 21 characters are cut in 253 ways, and 23
    // in 276.
    let nested = |length: usize| {
        let constant = "ab".repeat(length).split_at(length).0.to_string();
        made("UTF-8", &format!("a + b + a == \"{constant}\""))
    };
    let twice = lowered(&nested(21));
    assert_eq!(
        holds_in(&twice, &input("aba", "bababababababab")),
        Some(true)
    );
    assert_eq!(
        holds_in(&twice, &input("aba", "babababababababa")),
        Some(false)
    );
    assert_eq!(refused(&nested(22)), expected);
}

#[test]
fn joins_through_instances_end_with_a_refusal() {
    // A choice on a string joined from 4 to the power of 8 pieces that
    // are read: every join asks its two sides, until the work that a
    // lowering may take is spent.
    let instances = joined_over("x", 8, 4);
    let source = described(&format!(
        "seq:\n  - id: x\n    type: str\n    size: 1\n  - id: body\n    type:\n      switch-on: p7\n      cases:\n        '\"aaaa\"': u1\n{instances}"
    ));
    let refusal = refused(&source);
    assert!(refusal.starts_with("t/body: work/more than "), "{refusal}");
    // Each way to cut a constant is work: a thousand pieces against a
    // constant of eight characters are refused for that, before the
    // slots that their joins would take are counted.
    let instances = joined_over("x", 5, 4);
    let source = described(&format!(
        "seq:\n  - id: x\n    type: str\n    size: 1\n  - id: body\n    type:\n      switch-on: p4\n      cases:\n        '\"abababab\"': u1\n{instances}"
    ));
    let refusal = refused(&source);
    assert!(refusal.starts_with("t/body: work/more than "), "{refusal}");
    // Three levels of two are eight pieces, and seven joins.
    let instances = joined_over("x", 3, 2);
    let source = described(&format!(
        "seq:\n  - id: x\n    type: str\n    size: 1\n  - id: body\n    type:\n      switch-on: p2\n      cases:\n        '\"aaaaaaaa\"': u1\n        '\"bbbbbbbb\"': u2\n{instances}"
    ));
    let lowered = lowered(&source);
    assert_eq!(data_of(&lowered, b"a7"), r#"{"x":"a","body":55}"#);
    assert_eq!(data_of(&lowered, b"b78"), r#"{"x":"b","body":14391}"#);
    assert_eq!(data_of(&lowered, b"c78"), r#"{"x":"c"}"#);
    // Numbers added through as many instances are no string: they are
    // not looked at one by one to know it.
    let instances = joined_over("n", 8, 16);
    let source = described(&format!(
        "seq:\n  - id: n\n    type: u1\n  - id: same\n    size: 0\n    if: 'p7 + p7 == \"a\"'\n{instances}"
    ));
    assert_eq!(
        refused(&source),
        "t/same: expr/a computed value compared with a string"
    );
}

#[test]
fn what_the_suite_says_of_strings_that_are_made_holds_on_its_files() {
    let Some(suite) = suite() else {
        return;
    };
    // Descriptions written for this test, on the files that the suite
    // reads with `bcd_user_type_be` and `expr_fstring_0`.
    let digits: String = (1..=8)
        .map(|digit| {
            let (byte, shift) = ((digit + 1) / 2, 4 * (digit % 2));
            format!("      d{digit}:\n        value: (b{byte} >> {shift}) & 15\n")
        })
        .collect();
    let joined = |order: &[usize]| {
        let written: Vec<String> = order.iter().map(|digit| format!("d{digit}.to_s")).collect();
        written.join(" + ")
    };
    let (ltr, rtl) = ([1, 2, 3, 4, 5, 6, 7, 8], [8, 7, 6, 5, 4, 3, 2, 1]);
    let bytes: String = (1..=4)
        .map(|byte| format!("      - id: b{byte}\n        type: u1\n"))
        .collect();
    let ty = |name: &str, order: &[usize]| {
        let joined = joined(order);
        format!(
            "  {name}:\n    seq:\n{bytes}    instances:\n{digits}      as_str:\n        value: {joined}\n"
        )
    };
    let rest = format!(
        "seq:\n  - id: ltr\n    type: ltr\n  - id: rtl\n    type: rtl\n  - id: zero\n    type: ltr\n  - id: same\n    size: 0\n    if: 'ltr.as_str == \"12345678\" and rtl.as_str == \"87654321\" and zero.as_str == \"00123456\"'\n  - id: other\n    size: 0\n    if: 'ltr.as_str == \"12345679\" or rtl.as_str == \"12345678\" or zero.as_str == \"123456\"'\ntypes:\n{}{}",
        ty("ltr", &ltr),
        ty("rtl", &rtl)
    );
    let lowered_digits = lowered(&described(&rest));
    let input = std::fs::read(suite.join("src/bcd_user_type_be.bin")).unwrap();
    assert_eq!(
        input,
        [
            0x12, 0x34, 0x56, 0x78, 0x12, 0x34, 0x56, 0x78, 0, 0x12, 0x34, 0x56
        ]
    );
    let data = data_of(&lowered_digits, &input);
    assert!(data.ends_with(r#""b4":86},"same":""}"#), "{data}");
    // Four bytes, eight numbers, and which constant each side of seven
    // joins is.
    assert_eq!(lowered_digits.plan.rules[1].slots, 4 + 8 + 2 * 7);

    let input = std::fs::read(suite.join("src/term_strz.bin")).unwrap();
    assert_eq!(&input[..6], b"foo|ba");
    let is = |cond: &str| {
        let cond = cond.replace('\'', "''");
        let rest = format!(
            "seq:\n  - id: seq_str\n    type: str\n    size: 5\n  - id: seq_int\n    type: u1\n  - id: same\n    size: 0\n    if: '{cond}'\n"
        );
        holds_in(&lowered(&described(&rest)), &input)
    };
    assert_eq!(is(r#"f"" == """#), Some(true));
    assert_eq!(is(r#"f"abc" == "abc""#), Some(true));
    assert_eq!(is(r#"f"abc={123}" == "abc=123""#), Some(true));
    assert_eq!(is(r#"f"abc={'foo'}" == "abc=foo""#), Some(true));
    assert_eq!(is(r#"f"abc={seq_int}" == "abc=97""#), Some(true));
    assert_eq!(is(r#"f"abc={seq_int}" == "abc=98""#), Some(false));
    assert_eq!(is(r#"f"abc={seq_str}" == "abc=foo|b""#), Some(true));
    assert_eq!(is(r#"f"abc={seq_str}" == "abc=foo|c""#), Some(false));
}

/// A byte `n`, then bytes `raw` with these keys, then a field `same` that
/// is read when a condition holds, and all that follows.
fn placed(keys: &str, cond: &str) -> Lowered {
    let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
    let rest = format!(
        "seq:\n  - id: n\n    type: s1\n  - id: raw\n{keys}  - id: same\n    size: 0\n    if: '{cond}'\n  - id: rest\n    size-eos: true\n"
    );
    lowered(&described(&rest))
}

#[test]
fn a_byte_of_bytes_is_looked_at_where_a_number_says() {
    // The place is a number that is read: the byte is looked at where
    // the bytes are, and a place that they do not have is no match, though
    // other bytes are there.
    let third = placed("size: 4", "raw[n] == 0x63");
    let is = |lowered: &Lowered, n: i8| holds_in(lowered, &[&[n as u8][..], b"abcdc"].concat());
    assert_eq!(is(&third, 0), Some(false));
    assert_eq!(is(&third, 1), Some(false));
    assert_eq!(is(&third, 2), Some(true));
    assert_eq!(is(&third, 3), Some(false));
    assert_eq!(is(&third, 4), None);
    assert_eq!(is(&third, 127), None);
    assert_eq!(is(&third, -1), None);
    assert_eq!(is(&third, -128), None);
    // The number, where the bytes start and how long they are, and the
    // byte: nothing else is kept.
    assert_eq!(third.plan.rules[0].slots, 4);
    // A place that is worked out is worked out once, and kept.
    let before = placed("size: 4", "raw[n - 1] == 0x63");
    assert_eq!(is(&before, 0), None);
    assert_eq!(is(&before, 1), Some(false));
    assert_eq!(is(&before, 3), Some(true));
    assert_eq!(is(&before, 4), Some(false));
    assert_eq!(is(&before, 5), None);
    assert_eq!(before.plan.rules[0].slots, 5);
    // Two bytes, each at its place.
    let both = placed("size: 4", "raw[n] * 256 + raw[n + 1] == 0x6263");
    assert_eq!(is(&both, 0), Some(false));
    assert_eq!(is(&both, 1), Some(true));
    assert_eq!(is(&both, 2), Some(false));
    assert_eq!(is(&both, 3), None);
    // A place that the bytes say themselves.
    let own = placed("size: 4", "raw[raw[n] - 0x61] == 0x61");
    assert_eq!(is(&own, 0), Some(true));
    assert_eq!(is(&own, 1), Some(false));
    assert_eq!(
        is(&placed("size: 4", "raw[raw.size - 1] == raw.last"), 0),
        Some(true)
    );
    // The value is what Kaitai holds: a terminator or padding is no byte
    // of it.
    for keys in ["terminator: 0x64", "size: 4\npad-right: 0x64"] {
        let cut = placed(keys, "raw[n] == 0x63");
        assert_eq!(is(&cut, 0), Some(false), "{keys}");
        assert_eq!(is(&cut, 2), Some(true), "{keys}");
        assert_eq!(is(&cut, 3), None, "{keys}");
    }
    let included = placed("terminator: 0x64\ninclude: true", "raw[n] == 0x64");
    assert_eq!(is(&included, 3), Some(true));
    assert_eq!(is(&included, 4), None);
    // Bytes to the end of the stream.
    let all = placed("size-eos: true", "raw[n] == 0x63");
    assert_eq!(is(&all, 2), Some(true));
    assert_eq!(is(&all, 4), Some(true));
    assert_eq!(is(&all, 5), None);
    // A place is asked only where the condition gets to it.
    let guarded = placed("size: 4", "n >= 0 and n < 4 and raw[n] == 0x63");
    assert_eq!(is(&guarded, 2), Some(true));
    assert_eq!(is(&guarded, 4), Some(false));
    assert_eq!(is(&guarded, -1), Some(false));
    let either = placed("size: 4", "(n < 4 ? raw[n] : 0x63) == 0x63");
    assert_eq!(is(&either, 1), Some(false));
    assert_eq!(is(&either, 2), Some(true));
    assert_eq!(is(&either, 100), Some(true));
    // Bytes that were not read have no byte.
    let unread = "seq:\n  - id: n\n    type: u1\n  - id: raw\n    size: 2\n    if: n > 0\n  - id: same\n    size: 0\n    if: raw[n] == 0x62\n";
    let unread = lowered(&described(unread));
    assert_eq!(holds_in(&unread, b"\x01ab"), Some(true));
    assert_eq!(holds_in(&unread, b"\x00ab"), None);
}

#[test]
fn a_byte_at_a_place_is_a_number_wherever_one_is_used() {
    // A size, and what a choice is made on.
    let rest = "seq:\n  - id: n\n    type: u1\n  - id: raw\n    size: 4\n  - id: more\n    size: raw[n] - 0x60\n  - id: one\n    type:\n      switch-on: raw[n]\n      cases:\n        0x63: u1\n        _: u2\n";
    let sized = lowered(&described(rest));
    assert_eq!(
        data_of(&sized, b"\x02abcdxyz1234"),
        r#"{"n":2,"raw":"61626364","more":"78797a","one":49}"#
    );
    assert_eq!(
        data_of(&sized, b"\x01abcdxy1234"),
        r#"{"n":1,"raw":"61626364","more":"7879","one":12849}"#
    );
    assert_eq!(data_of(&sized, b"\x04abcdxy1234"), "no match");
    // What ends a repetition: the byte at the place of each round.
    let rest = "seq:\n  - id: raw\n    size: 4\n  - id: items\n    type: u1\n    repeat: until\n    repeat-until: raw[_index] == 0x2e\n";
    let rounds = lowered(&described(rest));
    assert_eq!(
        data_of(&rounds, b"ab.d1234"),
        r#"{"raw":"61622e64","items":[49,50,51]}"#
    );
    assert_eq!(data_of(&rounds, b"abcd1234"), "no match");
    // What a type is handed, and a place that the structure above says.
    let rest = "seq:\n  - id: n\n    type: u1\n  - id: raw\n    size: 4\n  - id: tail\n    type: tail(raw[n])\ntypes:\n  tail:\n    params:\n      - id: k\n        type: u1\n    seq:\n      - id: same\n        size: 0\n        if: k == 0x63\n";
    let handed = lowered(&described(rest));
    assert_eq!(holds_in(&handed, b"\x02abcd"), Some(true));
    assert_eq!(holds_in(&handed, b"\x01abcd"), Some(false));
    let rest = "seq:\n  - id: n\n    type: u1\n  - id: pad\n    size: 2\n  - id: box\n    type: box\n    size: 4\ntypes:\n  box:\n    seq:\n      - id: raw\n        size: 3\n      - id: same\n        size: 0\n        if: raw[_parent.n] == 0x63\n";
    let inside = lowered(&described(rest));
    assert_eq!(holds_in(&inside, b"\x02..abcd"), Some(true));
    assert_eq!(holds_in(&inside, b"\x00..abcd"), Some(false));
    assert_eq!(holds_in(&inside, b"\x03..abcd"), None);
    // A structure that asks the one above for the byte: a place that the
    // bytes do not have is no match only where the byte is used.
    let asks = |cond: &str| {
        let rest = format!(
            "seq:\n  - id: n\n    type: u1\n  - id: raw\n    size: 4\n  - id: box\n    type: box\ntypes:\n  box:\n    seq:\n      - id: same\n        size: 0\n        if: {cond}\ninstances:\n  found:\n    value: raw[n]\n"
        );
        lowered(&described(&rest))
    };
    let used = asks("_parent.found == 0x63");
    assert_eq!(holds_in(&used, b"\x02abcd"), Some(true));
    assert_eq!(holds_in(&used, b"\x03abcd"), Some(false));
    assert_eq!(holds_in(&used, b"\x04abcd"), None);
    let guarded = asks("_parent.n < 4 and _parent.found == 0x63");
    assert_eq!(holds_in(&guarded, b"\x02abcd"), Some(true));
    assert_eq!(holds_in(&guarded, b"\x03abcd"), Some(false));
    assert_eq!(holds_in(&guarded, b"\x04abcd"), Some(false));
    // Bytes that an instance reads at a place of its own, and the last
    // of an array of bytes.
    let rest = "seq:\n  - id: n\n    type: u1\n  - id: same\n    size: 0\n    if: far[n] == 0x63\ninstances:\n  far:\n    pos: 2\n    size: 3\n";
    let far = lowered(&described(rest));
    assert_eq!(holds_in(&far, b"\x01abcd"), Some(true));
    assert_eq!(holds_in(&far, b"\x02abcd"), Some(false));
    assert_eq!(holds_in(&far, b"\x03abcd"), None);
    let last = placed(
        "size: 2\nrepeat: expr\nrepeat-expr: 2",
        "raw.last[n] == 0x63",
    );
    assert_eq!(holds_in(&last, b"\x00abcd"), Some(true));
    assert_eq!(holds_in(&last, b"\x01abcd"), Some(false));
    assert_eq!(holds_in(&last, b"\x02abcd"), None);
}

#[test]
fn a_byte_at_a_place_of_decoded_bytes_is_looked_at_where_they_are() {
    for keys in ["size: 4\nprocess: xor(1)", "size: 4\nprocess: xor(n)"] {
        // `bbbb` with one byte changed is `cccc` with one changed.
        let at = |cond: &str| placed(keys, cond);
        let found = at("raw[n] == 0x63");
        assert_eq!(holds_in(&found, b"\x01bbbb"), Some(true), "{keys}");
        assert_eq!(holds_in(&found, b"\x01bcbb"), Some(false), "{keys}");
        assert_eq!(holds_in(&at("raw[4] == 0x63"), b"\x01bbbb"), None);
        let found = at("raw[1] == 0x63 and raw.size == 4 and raw.max == 0x63");
        assert_eq!(holds_in(&found, b"\x01bbbb"), Some(true), "{keys}");
        assert_eq!(holds_in(&found, b"\x01bcbb"), Some(false), "{keys}");
        assert_eq!(holds_in(&found, b"\x01bbeb"), Some(false), "{keys}");
    }
    // The description of the suite that asks this has its bytes decoded.
    let rest = "seq:\n  - id: key\n    type: u8\n  - id: bytes\n    size: 8\n    process: xor(key)\n  - id: same\n    size: 0\n    if: bytes_sub_key == 0\ninstances:\n  bytes_sub_key:\n    value: bytes[key]\n";
    let found = lowered(&described(rest));
    let input = |byte| [&[2, 0, 0, 0, 0, 0, 0, 0, 9, 9][..], &[byte], &[9; 5]].concat();
    assert_eq!(holds_in(&found, &input(2)), Some(true));
    assert_eq!(holds_in(&found, &input(0)), Some(false));
}

#[test]
fn a_byte_at_a_place_is_refused_where_nothing_has_it() {
    let of = |keys: &str, cond: &str| {
        let keys: String = keys.lines().map(|key| format!("    {key}\n")).collect();
        let rest = format!(
            "seq:\n  - id: n\n    type: u1\n  - id: raw\n{keys}  - id: same\n    size: 0\n    if: '{cond}'\n"
        );
        refused(&described(&rest))
    };
    // A string has no element.
    assert_eq!(
        of("type: str\nsize: 4", "raw[n] == 0x63"),
        "t/same: expr/element of a string"
    );
    // Nor has a number, and an element of an array of numbers.
    assert_eq!(
        of("type: u1", "raw[n] == 1"),
        "t/same: expr/element of an array"
    );
    assert_eq!(
        of("type: u1\nrepeat: expr\nrepeat-expr: 2", "raw[1][n] == 1"),
        "t/same: expr/element of an array"
    );
}

#[test]
fn a_byte_at_a_place_is_looked_at_wherever_the_bytes_are() {
    // In an element of an array, at a place of either that is read.
    let of_two = |cond: &str| {
        described(&format!(
            "seq:\n  - id: n\n    type: u1\n  - id: raw\n    size: 2\n    repeat: expr\n    \
             repeat-expr: 2\n  - id: same\n    size: 0\n    if: '{cond}'\n"
        ))
    };
    for (cond, expected) in [
        ("raw[1][n] == 0x64", Some(true)),
        ("raw[n][1] == 0x64", Some(true)),
        ("raw[n][n] == 0x64", Some(true)),
        ("raw[n - 1][n] == 0x64", Some(false)),
        ("raw[n][n + 1] == 0x64", None),
        ("raw[n + 1][n] == 0x64", None),
    ] {
        let found = holds_in(&lowered(&of_two(cond)), b"\x01abcd");
        assert_eq!(found, expected, "{cond}");
    }
    // In bytes of another structure.
    let rest = "seq:\n  - id: n\n    type: u1\n  - id: rec\n    type: rec\n  - id: same\n    size: 0\n    if: rec.raw[n] == 0x63\ntypes:\n  rec:\n    seq:\n      - id: raw\n        size: 4\n";
    let rec = lowered(&described(rest));
    for n in 0..5 {
        let found = holds_in(&rec, &[&[n][..], b"abcd"].concat());
        assert_eq!(found, (n < 4).then_some(n == 2), "{n}");
    }
}

/// A number, a string, bytes and a structure with a string, then a
/// structure whose field `same` is read when a condition holds.
fn below(cond: &str) -> String {
    let rest = format!(
        "seq:\n  - id: n\n    type: u1\n  - id: name\n    type: str\n    size: 2\n  - id: rec\n    type: rec\n  - id: box\n    type: box\ntypes:\n  rec:\n    seq:\n      - id: name\n        type: str\n        size: 2\n  box:\n    seq:\n      - id: n\n        type: u1\n      - id: same\n        size: 0\n        if: '{cond}'\n"
    );
    described(&rest)
}

#[test]
fn a_method_with_arguments_is_asked_of_the_structure_above() {
    let is = |cond: &str, input: &[u8]| holds_in(&lowered(&below(cond)), input);
    // A part of a string of the structure above, and of the first one.
    let part = r#"_parent.name.substring(0, 1) == "a""#;
    assert_eq!(is(part, b"\x01abxy\x01"), Some(true));
    assert_eq!(is(part, b"\x01baxy\x01"), Some(false));
    let part = r#"_root.name.substring(1, 2) == "b""#;
    assert_eq!(is(part, b"\x01abxy\x01"), Some(true));
    assert_eq!(is(part, b"\x01baxy\x01"), Some(false));
    // The number that it writes in a radix.
    let number = "_parent.name.to_i(16) == 0xab";
    assert_eq!(is(number, b"\x01abxy\x01"), Some(true));
    assert_eq!(is(number, b"\x01baxy\x01"), Some(false));
    assert_eq!(is(number, b"\x01a.xy\x01"), None);
    assert_eq!(
        is("_root.name.to_i(36) == 371", b"\x01abxy\x01"),
        Some(true)
    );
    // Of a structure that the one above holds, and joined to what is
    // written.
    let held = r#"_parent.rec.name.substring(1, 2) == "y""#;
    assert_eq!(is(held, b"\x01abxy\x01"), Some(true));
    assert_eq!(is(held, b"\x01abyx\x01"), Some(false));
    let joined = r#"_parent.name.substring(0, 1) + "!" == "a!""#;
    assert_eq!(is(joined, b"\x01abxy\x01"), Some(true));
    assert_eq!(is(joined, b"\x01baxy\x01"), Some(false));
    // Two structures above, and the first type asking itself.
    let rest = "seq:\n  - id: name\n    type: str\n    size: 2\n  - id: mid\n    type: mid\n  - id: own\n    size: 0\n    if: _root.name.substring(0, 1) == \"a\"\ntypes:\n  mid:\n    seq:\n      - id: box\n        type: box\n  box:\n    seq:\n      - id: same\n        size: 0\n        if: _parent._parent.name.substring(0, 1) == \"a\"\n      - id: last\n        size: 0\n        if: _root.name.substring(1, 2) == \"b\"\n";
    let deep = lowered(&described(rest));
    assert_eq!(
        data_of(&deep, b"ab"),
        r#"{"name":"ab","mid":{"box":{"same":"","last":""}},"own":""}"#
    );
    assert_eq!(
        data_of(&deep, b"bb"),
        r#"{"name":"bb","mid":{"box":{"last":""}}}"#
    );
    assert_eq!(
        data_of(&deep, b"aa"),
        r#"{"name":"aa","mid":{"box":{"same":""}},"own":""}"#
    );
    // The structure that a field names as the parent.
    let rest = "seq:\n  - id: rec\n    type: rec\n  - id: box\n    type: box\n    parent: rec\ntypes:\n  rec:\n    seq:\n      - id: name\n        type: str\n        size: 2\n  box:\n    seq:\n      - id: same\n        size: 0\n        if: _parent.name.substring(1, 2) == \"b\"\n";
    let named = lowered(&described(rest));
    assert_eq!(holds_in(&named, b"ab"), Some(true));
    assert_eq!(holds_in(&named, b"ba"), Some(false));
}

/// Structures one inside another, `depth` deep, the last with a string,
/// and a taker that is handed the first and asks for the number that the
/// string writes: through `depth + 2` names.
fn handed(depth: usize, asked: &str) -> String {
    let mut rest = format!(
        "seq:\n  - id: first\n    type: n0\n  - id: take\n    type: take(first)\ntypes:\n  take:\n    params:\n      - id: p\n        type: n0\n    seq:\n      - id: same\n        size: 0\n        if: 'p{}.{asked}'\n",
        ".d".repeat(depth)
    );
    for level in 0..depth {
        let next = level + 1;
        rest.push_str(&format!(
            "  n{level}:\n    seq:\n      - id: d\n        type: n{next}\n"
        ));
    }
    rest.push_str(&format!(
        "  n{depth}:\n    seq:\n      - id: name\n        type: str\n        size: 2\n"
    ));
    described(&rest)
}

#[test]
fn a_method_with_arguments_is_asked_of_a_structure_that_is_handed() {
    let is = |asked: &str, input: &[u8]| holds_in(&lowered(&handed(1, asked)), input);
    assert_eq!(is(r#"name.substring(0, 1) == "a""#, b"ab"), Some(true));
    assert_eq!(is(r#"name.substring(0, 1) == "a""#, b"ba"), Some(false));
    assert_eq!(is("name.to_i(16) == 0xab", b"ab"), Some(true));
    assert_eq!(is("name.to_i(16) == 0xab", b"ba"), Some(false));
    // It is asked through as many names as anything of a parameter, the
    // method being one of them.
    let long = format!("expr/member of a parameter, through more than {MAX_NAMES} names");
    let number = "name.to_i(16) == 0xab";
    let deep = lowered(&handed(MAX_NAMES - 2, number));
    assert_eq!(holds_in(&deep, b"ab"), Some(true));
    assert_eq!(
        refused(&handed(MAX_NAMES - 1, number)),
        format!("t::take/same: {long}")
    );
}

#[test]
fn a_method_is_refused_where_its_arguments_are_not_the_same_above() {
    let of = |cond: &str| refused(&below(cond));
    // An argument that is not written out is worked out where the method
    // is, not where the value is: the part is then made there.
    for cond in [
        r#"_parent.name.substring(0, n) == "a""#,
        r#"_parent.name.substring(0, _parent.n) == "a""#,
    ] {
        let lowered = lowered(&below(cond));
        assert_eq!(holds_in(&lowered, b"\x01abxy\x01"), Some(true), "{cond}");
        assert_eq!(holds_in(&lowered, b"\x01baxy\x01"), Some(false), "{cond}");
        assert_eq!(holds_in(&lowered, b"\x03abxy\x03"), None, "{cond}");
    }
    for cond in [
        "_parent.name.to_i(n) == 1",
        "_parent.name.to_i(n).to_i == 1",
    ] {
        assert_eq!(of(cond), "t::box/same: expr/method: to_i", "{cond}");
    }
    // What the structure above cannot say is refused there, by what it
    // is.
    assert_eq!(of("_parent.n.foo(1) == 1"), "t/box: expr/method: foo");
    assert_eq!(
        of("_parent.name.substring(0, 1).size == 1"),
        "t/box: expr/method: size"
    );
    assert_eq!(
        of("_parent.name.to_i(40) == 1"),
        "t/box: expr/string: to_i in a radix that is not a constant from 2 to 36"
    );
    // The first type has no structure above it.
    let rest = "seq:\n  - id: name\n    type: str\n    size: 2\n  - id: same\n    size: 0\n    if: _parent.name.substring(0, 1) == \"a\"\n";
    assert_eq!(refused(&described(rest)), "t/same: expr/_parent of a root");
    // A value seen as of another type is made where it is asked.
    let rest = "seq:\n  - id: body\n    type:\n      switch-on: 1\n      cases:\n        1: rec\n        2: other\n  - id: same\n    size: 0\n    if: body.as<rec>.name.substring(0, 1) == \"a\"\ntypes:\n  rec:\n    seq:\n      - id: name\n        type: str\n        size: 2\n  other:\n    seq:\n      - id: name\n        type: u2\n";
    let seen = lowered(&described(rest));
    assert_eq!(holds_in(&seen, b"ab"), Some(true));
    assert_eq!(holds_in(&seen, b"ba"), Some(false));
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
fn a_last_element_of_no_byte_that_is_read_again_keeps_the_one_before_it() {
    // The element is read twice, and is not the one before itself: what
    // `valid` says of the two holds the second time as it did the first.
    let ordered = |valid: &str| {
        lowered(&described(&format!(
            "seq:\n  - id: entries\n    type: entry\n    repeat: until\n    repeat-until: _.name.length == 0\n    valid:\n      expr: '_index == 0 or {valid}'\n  - id: next\n    type: u1\ntypes:\n  entry:\n    seq:\n      - id: name\n        type: str\n        terminator: 0x2e\n        consume: false\n"
        )))
    };
    let read = r#"{"entries":[{"name":"ab"},{"name":""}],"next":46}"#;
    for valid in [
        "_.name != entries[_index - 1].name",
        "_.name < entries[_index - 1].name",
    ] {
        assert_eq!(data_of(&ordered(valid), b"ab."), read, "{valid}");
    }
    // What does not hold of them is refused, as for any element.
    for valid in [
        "_.name == entries[_index - 1].name",
        "_.name > entries[_index - 1].name",
    ] {
        assert_eq!(data_of(&ordered(valid), b"ab."), "no match", "{valid}");
    }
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
