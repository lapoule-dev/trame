//! Terminators and padding, lowered to plans, and the plans run on bytes by
//! the reference engine. The value of a field is said twice, by the data and
//! by what a plan compares with a constant: both are asked on the same
//! bytes.

use std::cell::Cell;

use trame_core::lower::{Cut, Ender, Reading};
use trame_testing::drawn::drawn;
use trame_testing::lowering::{found, holds, lowered, places, reads};
use trame_testing::tag;

/// The value of bytes as Kaitai's test suite shows it: up to the first
/// terminator, or without the padding when there is no terminator. The
/// terminator is a byte, or a zero of `width` bytes at a place that is a
/// number of times its width. Such a zero is never taken off as padding:
/// it is what ends the string.
pub(crate) fn value_of(
    bytes: &[u8],
    pad: Option<u8>,
    ender: Option<(u8, bool)>,
    width: usize,
) -> Vec<u8> {
    if let Some((ender, included)) = ender {
        let mut units = bytes.chunks_exact(width);
        if let Some(at) = units.position(|unit| unit.iter().all(|byte| *byte == ender)) {
            return bytes[..(at + usize::from(included)) * width].to_vec();
        }
    }
    let pad = pad.filter(|pad| width == 1 || *pad != 0);
    let padding = bytes.iter().rev().take_while(|byte| Some(**byte) == pad);
    bytes[..bytes.len() - padding.count()].to_vec()
}

fn hex(bytes: &[u8]) -> String {
    let digits: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!("\"{digits}\"")
}

/// A string in UTF-16, the low byte first, as the data gives it, and as an
/// expression writes it: whole code units over these bytes are always text.
fn utf_16(bytes: &[u8]) -> (String, String) {
    let units = bytes.chunks_exact(2);
    let units: Vec<u16> = units
        .map(|unit| unit[0] as u16 | (unit[1] as u16) << 8)
        .collect();
    let written = units.iter().map(|unit| format!("\\u{unit:04x}")).collect();
    if bytes.len() % 2 == 1 {
        let raw = format!("{{\"encoding\":\"UTF-16LE\",\"bytes\":{}}}", hex(bytes));
        return (raw, written);
    }
    let text = String::from_utf16(&units).unwrap().replace('\0', "\\u0000");
    (format!("\"{text}\""), written)
}

#[tag(drawn)]
#[test]
fn counted_bytes_are_cut_at_their_terminator_then_at_their_padding() {
    let (cut, same) = (Cell::new(0), Cell::new(0));
    drawn(700, 40, |c| {
        let wide = c.one_in(2);
        let letters: &[u8] = if wide { &[0x61, 0, 0x2b] } else { b"a. " };
        let input: Vec<u8> = (0..c.below(7)).map(|_| c.pick(letters)).collect();
        let pad = c.pick(&[None, Some(letters[1]), Some(letters[2])]);
        let kept = c.one_in(2);
        // A wide string always has its zero, bytes may have no terminator.
        let ender = (wide || c.one_in(2)).then_some((letters[1], kept));
        let width = if wide { 2 } else { 1 };
        let value = value_of(&input, pad, ender, width);
        // The value, or what is close to it.
        let mut constant = value.clone();
        match c.below(3) {
            0 => {}
            1 => constant = input.clone(),
            _ => constant.extend(&letters[..width]),
        }
        let is_same = constant == value;
        let mut keys = String::new();
        if let Some(pad) = pad {
            keys += &format!(", pad-right: {pad}");
        }
        let include = format!("include: {kept}");
        let (x, written) = if wide {
            keys += &format!(", type: strz, encoding: UTF-16LE, {include}");
            let (x, _) = utf_16(&value);
            (x, format!("\"{}\"", utf_16(&constant).1))
        } else {
            if let Some((ender, _)) = ender {
                keys += &format!(", terminator: {ender}, {include}");
            }
            (hex(&value), format!("{constant:?}"))
        };
        // No bytes are compared with an empty list, which is not taken as
        // bytes, and no text of a string ends inside a character.
        if constant.len() % width == 1 || !wide && constant.is_empty() {
            return;
        }
        let compared = format!("{{id: same, size: 0, if: 'x == {written}'}}");
        let mut seq = format!("{{id: n, type: u1}}, {{id: x, size: n{keys}}}, {compared}");
        let mut expected = format!("{{\"n\":{},\"x\":{x}", input.len());
        if is_same {
            expected += ",\"same\":\"\"";
        }
        let mut bytes = [&[input.len() as u8], &input[..]].concat();
        let mut instances = String::new();
        if !wide {
            // A structure in counted bytes, and one up to the terminator
            // read from the same place, are cut as bytes are.
            seq += &format!(", {{id: s, type: run, size: n{keys}}}");
            expected += &format!(",\"s\":{{\"all\":{x}}}");
            bytes.extend(&input);
            if let Some((ender, _)) = ender {
                instances = format!(
                    "instances: {{again: {{pos: 0, io: whole._io, type: run, \
                     terminator: {ender}, {include}, eos-error: false}}}}, "
                );
                seq += ", {id: whole, type: run, size: n}";
                let unpadded = value_of(&input, None, Some((ender, kept)), 1);
                expected += &format!(",\"whole\":{{\"all\":{}}}", hex(&input));
                expected += &format!(",\"again\":{{\"all\":{}}}", hex(&unpadded));
                bytes.extend(&input);
            }
        }
        expected.push('}');
        let source = format!(
            "{{meta: {{id: t}}, seq: [{seq}], {instances}\
             types: {{run: {{seq: [{{id: all, size-eos: true}}]}}}}}}"
        );
        assert_eq!(
            found(&lowered(&source), &bytes),
            expected,
            "{source} {bytes:?}"
        );
        cut.set(cut.get() + usize::from(value.len() < input.len()));
        same.set(same.get() + usize::from(is_same));
    });
    assert!(cut.get() > 100 && same.get() > 100, "{cut:?} {same:?}");
}

#[test]
fn the_terminator_is_looked_for_before_the_padding() {
    let bytes = "
        # Padding alone is taken off the end, and only there.
        pad-right: 0x2e => 'a.b...' => {'x':'a.b'}
        => '......' => {'x':''}
        # A terminator alone ends the value at its first place.
        terminator: 0x2e => 'ab.c.d' => {'x':'ab'}
        => 'abcdef' => {'x':'abcdef'}
        terminator: 0x2e, include: true => 'ab.c.d' => {'x':'ab.'}
        # The same byte for both. The terminator is found among all the bytes, the padding included.
        terminator: 0x2e, include: true, pad-right: 0x2e => 'ab....' => {'x':'ab.'}
        => '......' => {'x':'.'}
        # Padding before the terminator stays, and what follows the terminator is not looked at.
        terminator: 0x3b, pad-right: 0x2e => 'ab..;.' => {'x':'ab..'}
        => 'ab;c..' => {'x':'ab'}
        => 'ab.c..' => {'x':'ab.c'}
    ";
    // As a string, then as the bytes of a structure.
    let expected = |value: &dyn Fn(&str) -> String| {
        let line = |line: &str| match line.split_once("{'x':'") {
            Some((cells, read)) => format!("{cells}{}", value(read.trim_end_matches("'}"))),
            None => line.to_string(),
        };
        bytes.lines().map(line).collect::<Vec<_>>().join("\n")
    };
    reads(
        "{meta: {id: t}, seq: [{id: x, type: str, encoding: ASCII, size: 6, $}]}",
        &expected(&|read| format!("{{\"x\":\"{read}\"}}")),
    );
    // The field is the bytes counted, whatever their value is.
    places(
        "{meta: {id: t}, seq: [{id: x, type: run, size: 6, $}], types: {run: {seq: [{id: all, size-eos: true}]}}}",
        &expected(&|read| format!("6: t/x 0..6, t::run/all 0..{}", read.len())),
    );
}

#[test]
fn what_follows_the_bytes_counted_does_not_depend_on_the_terminator() {
    // In counted bytes a terminator is always passed over, and a stream
    // that ends before one is no error: `consume` and `eos-error` change
    // neither the value nor where the next field starts.
    let source = "{meta: {id: t}, seq: [{id: x, size: 4, terminator: 0x2e, pad-right: 0x20$}, {id: next, type: u1}]}";
    for keys in [
        "",
        ", consume: false",
        ", eos-error: false",
        ", consume: false, eos-error: false",
    ] {
        reads(
            &source.replace('$', keys),
            r#"
            'a.b ' 07 => {"x":"61","next":7}
            'ab  ' 07 => {"x":"6162","next":7}
            'abcd' 07 => {"x":"61626364","next":7}
            '....' 07 => {"x":"","next":7}
            "#,
        );
        let expected = cut(Some(0x20), ender(0x2e, 1, false));
        let lowered = lowered(&source.replace('$', keys));
        assert_eq!(lowered.fields[0].reading, Reading::Bytes(expected));
    }
    reads(
        &source.replace('$', ", include: true, consume: false, eos-error: false"),
        r#"
        'a.b ' 07 => {"x":"612e","next":7}
        '....' 07 => {"x":"2e","next":7}
        "#,
    );
}

fn cut(pad: Option<u8>, terminator: Option<Ender>) -> Cut {
    Cut { pad, terminator }
}

fn ender(byte: u8, width: usize, included: bool) -> Option<Ender> {
    let width = width.try_into().unwrap();
    Some(Ender {
        byte,
        width,
        included,
    })
}

/// A field `s`, then what is left of the stream.
const ENDED: &str = "
meta: {id: t}
seq: [{id: s, $}, {id: rest, size-eos: true}]
types:
  # Takes all of its stream, two bytes of it, or says what its stream is.
  run: {seq: [{id: all, size-eos: true}]}
  pair: {seq: [{id: a, type: u1}, {id: b, type: u1}]}
  framed:
    seq:
      - {id: len, type: u1}
      - {id: body, size: _io.size - 2}
      - {id: at, size: 0, if: _io.pos == len}
      - {id: last, type: u1}
    instances: {first: {pos: 0, type: u1}}
";

#[test]
fn a_string_in_utf_16_ends_at_a_zero_of_two_bytes_at_an_even_place() {
    // "a", U+0200, "b": the high byte of "a" and the low byte of U+0200
    // are two zero bytes side by side, at an odd place. The field is the
    // value: the terminator comes after it, and is passed over whole.
    places(
        ENDED,
        "
        type: strz, encoding: UTF-16LE => 6100 0002 6200 0000 6300 => 10: t/s 0..6, t/rest 8..10
        type: strz, encoding: UTF-16LE, consume: false => 6100 0002 6200 0000 6300 => 10: t/s 0..6, t/rest 6..10
        type: strz, encoding: UTF-16LE, include: true => 6100 0002 6200 0000 6300 => 10: t/s 0..8, t/rest 8..10
        type: strz, encoding: UTF-16LE, include: true, consume: false => 6100 0002 0000 07 => 7: t/s 0..6, t/rest 4..7
        ",
    );
    reads(
        ENDED,
        r#"
        type: strz, encoding: UTF-16LE => 6100 0002 6200 0000 6300 => {"s":"aȀb","rest":"6300"}
        # An empty string is its terminator alone.
        => 0000 07 => {"s":"","rest":"07"}
        # No zero of two bytes at an even place: the stream ends first, which is an error unless the description says otherwise.
        => 6100 0002 6200 => no match
        => 6100 0002 62 => no match
        => 610000 => no match
        => => no match
        type: strz, encoding: UTF-16LE, consume: false => 6100 0002 6200 0000 6300 => {"s":"aȀb","rest":"00006300"}
        => 6100 0002 6200 => no match
        => => no match
        type: strz, encoding: UTF-16LE, include: true => 6100 0002 6200 0000 6300 => {"s":"aȀb\u0000","rest":"6300"}
        => 6100 0002 6200 => no match
        type: strz, encoding: UTF-16LE, eos-error: false => 6100 0002 6200 0000 6300 => {"s":"aȀb","rest":"6300"}
        => 6100 0002 6200 => {"s":"aȀb","rest":""}
        => => {"s":"","rest":""}
        # A stream that ends inside a code unit: the value is all of it, which is not text.
        => 6100 0002 62 => {"s":{"encoding":"UTF-16LE","bytes":"6100000262"},"rest":""}
        => 610000 => {"s":{"encoding":"UTF-16LE","bytes":"610000"},"rest":""}
        type: strz, encoding: UTF-16LE, eos-error: false, consume: false => 6100 0002 6200 => {"s":"aȀb","rest":""}
        => 6100 0002 62 => {"s":{"encoding":"UTF-16LE","bytes":"6100000262"},"rest":""}
        => 6100 0002 6200 0000 6300 => {"s":"aȀb","rest":"00006300"}
        type: strz, encoding: UTF-16LE, eos-error: false, include: true => 6100 0002 6200 => {"s":"aȀb","rest":""}
        => 6100 0002 62 => {"s":{"encoding":"UTF-16LE","bytes":"6100000262"},"rest":""}
        => 6100 0002 6200 0000 6300 => {"s":"aȀb\u0000","rest":"6300"}
        # The high byte first: the zero bytes of U+0200 and of "b" are side by side at an odd place.
        type: strz, encoding: UTF-16BE => 0061 0200 0062 0000 0063 => {"s":"aȀb","rest":"0063"}
        "#,
    );
}

#[test]
fn only_the_zero_of_a_wide_string_is_wide() {
    reads(
        ENDED,
        "
        # Four bytes in UTF-32: `a`, then U+10000, whose two low bytes are zero.
        type: strz, encoding: UTF-32LE => 61000000 00000100 00000000 07 => {\"s\":\"a\u{10000}\",\"rest\":\"07\"}
        => 61000000 00000100 000000 => no match
        type: strz, encoding: UTF-32BE, include: true => 00000061 00010000 00000000 07
            => {\"s\":\"a\u{10000}\\u0000\",\"rest\":\"07\"}
        ",
    );
    reads(
        ENDED,
        r#"
        # A terminator that is written out is one byte, wherever it stands.
        type: str, terminator: 0, encoding: utf-16le => 6100 0002 => {"s":{"encoding":"utf-16le","bytes":"61"},"rest":"0002"}
        type: str, terminator: 0x0a, encoding: UTF-16LE => 6100 0a00 6200 => {"s":"a","rest":"006200"}
        => 610a 0a00 => {"s":{"encoding":"UTF-16LE","bytes":"61"},"rest":"0a00"}
        # A zero ends bytes, and a string in an encoding of single bytes, wherever it stands.
        terminator: 0 => 6100 0002 => {"s":"61","rest":"0002"}
        type: strz, encoding: ASCII => 6100 0002 => {"s":"a","rest":"0002"}
        type: strz, encoding: UTF-8 => 6100 0002 => {"s":"a","rest":"0002"}
        type: strz, encoding: ISO-8859-1 => 6100 0002 => {"s":"a","rest":"0002"}
        type: strz, encoding: UTF-16 => 6100 0002 => {"s":{"encoding":"UTF-16","bytes":"61"},"rest":"0002"}
        "#,
    );
    // The encoding of the type is that of a string that names none.
    reads(
        "{meta: {id: t, encoding: UTF-16LE}, seq: [{id: s, type: strz}, {id: rest, size-eos: true}]}",
        r#"6100 0002 0000 07 => {"s":"aȀ","rest":"07"}"#,
    );
    // What a field of a wide string is, for the data.
    for (keys, expected) in [
        ("type: strz, encoding: ASCII", cut(None, ender(0, 1, false))),
        (
            "type: strz, encoding: utf-16be",
            cut(None, ender(0, 2, false)),
        ),
        (
            "type: strz, encoding: UTF-32LE, include: true, pad-right: 0x2b",
            cut(Some(0x2b), ender(0, 4, true)),
        ),
        (
            "type: str, terminator: 0x0a, encoding: UTF-16LE",
            cut(None, ender(0x0a, 1, false)),
        ),
    ] {
        let lowered = lowered(&ENDED.replace('$', &format!("size: 4, {keys}")));
        let Reading::Text { cut, .. } = &lowered.fields[0].reading else {
            panic!("{:?}", lowered.fields[0]);
        };
        assert_eq!(*cut, expected, "{keys}");
    }
}

#[test]
fn a_wide_string_up_to_its_zero_is_compared_with_a_constant() {
    holds(
        "{meta: {id: t}, seq: [{id: x, type: strz, $'}]}",
        r#"
        encoding: UTF-16LE}, {id: same, size: 0, if: 'x == "aȀ" => 6100 0002 0000 6200 => true
        encoding: UTF-16LE}, {id: same, size: 0, if: 'x == "a" => 6100 0002 0000 6200 => false
        encoding: UTF-16LE}, {id: same, size: 0, if: 'x == "aȀb" => 6100 0002 0000 6200 => false
        encoding: UTF-16LE}, {id: same, size: 0, if: 'x == "aȀ\u0000" => 6100 0002 0000 6200 => false
        encoding: UTF-16LE, include: true}, {id: same, size: 0, if: 'x == "aȀ\u0000" => 6100 0002 0000 6200 => true
        encoding: UTF-16LE, include: true}, {id: same, size: 0, if: 'x == "aȀ" => 6100 0002 0000 6200 => false
        encoding: UTF-16LE, consume: false}, {id: same, size: 0, if: 'x == "aȀ" => 6100 0002 0000 6200 => true
        encoding: UTF-16BE}, {id: same, size: 0, if: 'x == "aȀ" => 0061 0200 0000 0062 => true
        => 6100 0002 0000 6200 => false
        # To the end of a stream that has no zero.
        encoding: UTF-16LE, eos-error: false}, {id: same, size: 0, if: 'x == "aȀ" => 6100 0002 => true
        => 6100 0002 00 => false
        => 6100 0002 0000 6200 => true
        encoding: UTF-16LE, eos-error: false}, {id: same, size: 0, if: 'x == "" => => true
        "#,
    );
}

#[test]
fn a_structure_is_read_up_to_a_terminator() {
    let source = "
meta: {id: t}
seq:
  - {id: a, type: run, terminator: 0x2c}
  - {id: b, type: run, terminator: 0x3b, consume: false}
  - {id: mark, type: u1}
  - {id: c, type: run, terminator: 0x2e, include: true}
  - {id: rest, size-eos: true}
types: {run: {seq: [{id: all, size-eos: true}]}}
";
    // The field is the stream of the structure: the bytes before the
    // terminator, and the terminator when it is part of them.
    places(
        source,
        "
        'ab,cd;ef.gh' => 11: t/a 0..2, t::run/all 0..2, t/b 3..5, t::run/all 3..5, t/mark 5..6,
            t/c 6..9, t::run/all 6..9, t/rest 9..11
        ",
    );
    reads(
        source,
        r#"
        # A terminator at once: the structure has no bytes.
        ',;.' => {"a":{"all":""},"b":{"all":""},"mark":59,"c":{"all":"2e"},"rest":""}
        # Only the first terminator counts, and each field has its own.
        ';.,,;;,..' => {"a":{"all":"3b2e"},"b":{"all":"2c"},"mark":59,"c":{"all":"3b2c2e"},"rest":"2e"}
        # A stream that ends before a terminator is an error.
        'ab' => no match
        'ab,cd' => no match
        'ab,cd;' => no match
        'ab,cd;ef' => no match
        "#,
    );
    // Unless the description says otherwise.
    reads(
        ENDED,
        r#"
        type: run, terminator: 0x2c, eos-error: false => 'ab,cd' => {"s":{"all":"6162"},"rest":"6364"}
        => 'ab' => {"s":{"all":"6162"},"rest":""}
        => => {"s":{"all":""},"rest":""}
        type: run, terminator: 0x2c, eos-error: false, consume: false => 'ab,cd' => {"s":{"all":"6162"},"rest":"2c6364"}
        => 'ab' => {"s":{"all":"6162"},"rest":""}
        => => {"s":{"all":""},"rest":""}
        type: run, terminator: 0x2c, eos-error: false, include: true => 'ab,cd' => {"s":{"all":"61622c"},"rest":"6364"}
        => 'ab' => {"s":{"all":"6162"},"rest":""}
        => => {"s":{"all":""},"rest":""}
        "#,
    );
}

#[test]
fn the_bytes_before_a_terminator_are_the_stream_of_the_structure() {
    reads(
        ENDED,
        r#"
        # A structure need not fill them, and must fit in them.
        type: pair, terminator: 0x2c => 'abc,7' => {"s":{"a":97,"b":98},"rest":"37"}
        => 'ab,7' => {"s":{"a":97,"b":98},"rest":"37"}
        => 'a,7' => no match
        => ',ab7' => no match
        # The terminator is looked for before the structure is read: a byte of it that is the terminator ends it.
        => 'a,b,7' => no match
        # With the terminator, the structure has one byte more.
        type: pair, terminator: 0x2c, include: true => 'a,7' => {"s":{"a":97,"b":44},"rest":"37"}
        # Its size, its positions and its end are those of these bytes, also after two others.
        type: framed, terminator: 0x2c => 04 'abc!,7' => {"s":{"len":4,"body":"616263","at":"","last":33,"first":4},"rest":"37"}
        size: 2}, {id: s2, type: framed, terminator: 0x2c => 'xx' 04 'abc!,7'
            => {"s":"7878","s2":{"len":4,"body":"616263","at":"","last":33,"first":4},"rest":"37"}
        # A value of the structure is known after it.
        type: pair, terminator: 0x2c}, {id: next, size: s.a - 0x30}, {id: is, size: 0, if: s.b == 0x62 => '2b,xyz'
            => {"s":{"a":50,"b":98},"next":"7879","is":"","rest":"7a"}
        "#,
    );
    places(
        ENDED,
        "
        type: framed, terminator: 0x2c => 04 'abc!,7' => 7: t/s 0..5, t::framed/len 0..1,
            t::framed/body 1..4, t::framed/at 4..4, t::framed/last 4..5, t::framed/first 0..1, t/rest 6..7
        ",
    );
}

#[test]
fn structures_up_to_a_terminator_are_repeated() {
    places(
        ENDED,
        "
        type: run, terminator: 0x2e, include: true, repeat: eos => 'ab..cd.' => 7: t/s 0..7, t/s 0..3,
            t::run/all 0..3, t/s 3..4, t::run/all 3..4, t/s 4..7, t::run/all 4..7, t/rest 7..7
        => 'ab..cd' => no match
        ",
    );
    reads(
        ENDED,
        r#"
        type: pair, terminator: 0x2e, repeat: expr, repeat-expr: 2 => 'ab.cdx.e' => {"s":[{"a":97,"b":98},{"a":99,"b":100}],"rest":"65"}
        type: pair, terminator: 0x2e, repeat: until, repeat-until: _.a == 0x63 => 'ab.cdx.e' => {"s":[{"a":97,"b":98},{"a":99,"b":100}],"rest":"65"}
        # One of several types, each up to the terminator.
        type: u1}, {id: k, terminator: 0x2e, type: {switch-on: s, cases: {1: pair, 2: run}} => 01 'abc.d' => {"s":1,"k":{"a":97,"b":98},"rest":"64"}
        => 02 'abc.d' => {"s":2,"k":{"all":"616263"},"rest":"64"}
        # No type for the number: nothing is read, where a size would be.
        => 03 'abc.d' => {"s":3,"rest":"6162632e64"}
        "#,
    );
}

#[test]
fn a_structure_in_counted_bytes_is_read_in_their_value() {
    reads(
        ENDED,
        r#"
        # Fewer bytes than counted, and a structure that does not fit in the value.
        type: run, size: 6, pad-right: 0x2e => 'ab...' => no match
        type: pair, size: 6, pad-right: 0x2e => 'ab....7' => {"s":{"a":97,"b":98},"rest":"37"}
        => 'abc...7' => {"s":{"a":97,"b":98},"rest":"37"}
        => 'a.....7' => no match
        type: pair, size: 6, terminator: 0x2e => 'ab.cde7' => {"s":{"a":97,"b":98},"rest":"37"}
        => 'a.bcde7' => no match
        # Its stream is the value: its size is not that of the bytes counted.
        type: framed, size: 8, terminator: 0x3b, pad-right: 0x2e => 04 'abc!...7' => {"s":{"len":4,"body":"616263","at":"","last":33,"first":4},"rest":"37"}
        => 04 'abc!;..7' => {"s":{"len":4,"body":"616263","at":"","last":33,"first":4},"rest":"37"}
        # To the end of the stream, and of a size that is read.
        type: u1}, {id: r, type: run, size: s, pad-right: 0x2e}, {id: t, type: run, size-eos: true, terminator: 0x3b => 03 'a..b;c'
            => {"s":3,"r":{"all":"61"},"t":{"all":"62"},"rest":""}
        "#,
    );
}

#[test]
fn a_terminator_kept_and_not_consumed_is_read_again() {
    // What a `terminator` of zero ends has it, and what follows starts at
    // it: bytes, a structure, and a string.
    reads(
        ENDED,
        r#"
        terminator: 0, include: true, consume: false => 'a' 00 'b' => {"s":"6100","rest":"0062"}
        => 'ab' => no match
        type: run, terminator: 0, include: true, consume: false => 'a' 00 'b' => {"s":{"all":"6100"},"rest":"0062"}
        => 'ab' => no match
        type: strz, encoding: ASCII, terminator: 0, include: true, consume: false => 'a' 00 'b' => {"s":"a\u0000","rest":"0062"}
        => 'ab' => no match
        "#,
    );
}

#[test]
fn the_stream_of_a_cut_structure_is_its_value_for_the_structure_above() {
    // The size of the stream of `s`, and an instance read in it.
    let source = "
meta: {id: t}
seq: [{id: s, type: run, $}, {id: n, size: s._io.size}]
instances: {far: {io: s._io, pos: 1, size-eos: true}}
types: {run: {seq: [{id: all, size-eos: true}]}}
";
    places(
        source,
        "
        size: 6, pad-right: 0x2e => 'abc...xyzuvw' => 9: t/s 0..6, t::run/all 0..3, t/n 6..9, t/far 1..3
        size: 6, terminator: 0x2e, include: true => 'abc...xyzuvw' => 10: t/s 0..6, t::run/all 0..4, t/n 6..10, t/far 1..4
        terminator: 0x2e => 'abc...xyzuvw' => 7: t/s 0..3, t::run/all 0..3, t/n 4..7, t/far 1..3
        terminator: 0x2e, include: true => 'abc...xyzuvw' => 8: t/s 0..4, t::run/all 0..4, t/n 4..8, t/far 1..4
        ",
    );
}

#[test]
fn what_a_cut_structure_holds_is_compared_with_a_constant() {
    // The bytes of the structure go to the end of its stream: where that
    // is decides what they are compared with.
    holds(
        "
meta: {id: t}
seq: [{id: s, type: run, $}, {id: same, size: 0, if: 's.all == [97, 98]'}, {id: rest, size-eos: true}]
types: {run: {seq: [{id: all, size-eos: true}]}}
",
        "
        size: 6, pad-right: 0x2e => 'ab....' => true
        => 'ab...c' => false
        size: 6 => 'ab....' => false
        size: 6, terminator: 0x2e => 'ab.c.d' => true
        size: 6, terminator: 0x2e, include: true => 'ab.c.d' => false
        size: 6, terminator: 0x2e, include: true, pad-right: 0x2e => 'ab....' => false
        size: 6, terminator: 0x62, include: true, pad-right: 0x2e => 'ab....' => true
        terminator: 0x2e => 'ab.c.d' => true
        terminator: 0x2e, include: true => 'ab.c.d' => false
        terminator: 0x62, include: true => 'ab.c.d' => true
        ",
    );
}
