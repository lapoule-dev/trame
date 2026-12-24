//! Bytes and strings compared with each other or put in order, joined, and
//! a byte of them at a place, lowered to plans, and the plans run on bytes
//! by the reference engine.
//!
//! Whether a comparison holds is seen in the data as a field `same` that
//! is read only when it does.

use std::cell::Cell;

use trame_core::lower::{MAX_CUTS, MAX_NAMES, MAX_PIECES};
use trame_core::plan;
use trame_testing::drawn::{Choices, drawn};
use trame_testing::files::kaitai;
use trame_testing::lowering::{
    data_of, held, holds, lowered, numbered, reads, refused, refuses, rule, slots,
};
use trame_testing::tag;

/// Two values that end with a zero, and a condition.
const BYTES: &str = "{meta: {id: t}, seq: [{id: a, terminator: 0}, {id: b, terminator: 0}, {id: same, size: 0, if: '$'}]}";

/// Two strings, a byte `n` and a byte `raw`, and a condition. `k` is a
/// string made of two that are written.
const STRINGS: &str = r#"
meta: {id: t, encoding: UTF-8}
seq:
  - {id: a, type: strz}
  - {id: b, type: strz}
  - {id: n, type: u1}
  - {id: raw, size: 1}
  - {id: same, size: 0, if: '$'}
instances: {k: {value: '"hel" + "lo"'}, at_a: {value: '"@" + a'}}
"#;

/// One side of a comparison: what it is written as, and its value, which a
/// field that is not read has not.
fn side(c: &mut Choices, text: bool, fields: &[Option<Vec<u8>>]) -> (String, Option<Vec<u8>>) {
    let mut pieces = Vec::new();
    let mut value = Some(Vec::new());
    for _ in 0..=if text { c.below(3) } else { 0 } {
        let at = c.below(fields.len() + 1);
        let (written, piece) = match fields.get(at) {
            Some(field) => (["a", "b", "c"][at].to_string(), field.clone()),
            None => {
                let letters: Vec<u8> = (0..1 + c.below(3)).map(|_| c.pick(b"xy")).collect();
                let written = match text {
                    true => format!("{:?}", String::from_utf8(letters.clone()).unwrap()),
                    false => format!("{letters:?}"),
                };
                (written, Some(letters))
            }
        };
        pieces.push(written);
        value = value
            .zip(piece)
            .map(|(value, piece)| [value, piece].concat());
    }
    (pieces.join(" + "), value)
}

#[tag(drawn)]
#[test]
fn values_are_compared_as_their_bytes_are_and_one_not_read_is_like_no_other() {
    let [equal, absent] = [(); 2].map(|()| Cell::new(0));
    drawn(600, 60, |c| {
        // Only strings are joined, and all of theirs are read.
        let text = !c.one_in(3);
        let encoding = c.pick(&["ASCII", "UTF-8", "ISO-8859-1", "utf8", "latin1"]);
        let letters: &[u8] = if text { b"xy" } else { b"xy\x01\xff" };
        let fields: Vec<Option<Vec<u8>>> = (0..3)
            .map(|_| {
                (text || !c.one_in(5)).then(|| (0..c.below(4)).map(|_| c.pick(letters)).collect())
            })
            .collect();
        let (left, a) = side(c, text, &fields);
        let (right, b) = side(c, text, &fields);
        let op = c.pick(&["==", "!=", "<", "<=", ">", ">="]);
        let expected = match (&a, &b) {
            (Some(a), Some(b)) => match op {
                "==" => a == b,
                "!=" => a != b,
                "<" => a < b,
                "<=" => a <= b,
                ">" => a > b,
                _ => a >= b,
            },
            _ => op == "!=",
        };
        let ty = if text { "type: strz" } else { "terminator: 0" };
        let seq = ["a", "b", "c"].iter().zip(&fields).map(|(name, field)| {
            let read = field.is_some();
            format!(
                "{{id: {name}, {ty}, if: n == {}}}, ",
                if read { 1 } else { 2 }
            )
        });
        let seq: String = seq.collect();
        let source = format!(
            "{{meta: {{id: t, encoding: {encoding}}}, seq: [{{id: n, type: u1}}, {seq}\
             {{id: same, size: 0, if: '{left} {op} {right}'}}]}}"
        );
        let mut input = vec![1];
        for field in fields.iter().flatten() {
            input.extend(field);
            input.push(0);
        }
        let read = data_of(&lowered(&source), &input);
        assert_eq!(
            read.contains("\"same\""),
            expected,
            "{source} {input:?}: {read}"
        );
        equal.set(equal.get() + usize::from(a.is_some() && a == b));
        absent.set(absent.get() + usize::from(a.is_none() || b.is_none()));
    });
    assert!(
        equal.get() > 50 && absent.get() > 25,
        "{equal:?} {absent:?}"
    );
}

#[test]
fn what_is_compared_is_the_value_and_not_the_bytes_that_hold_it() {
    // Byte by byte, each from 0 to 255: the first that differs says it, and
    // what another value starts with comes before it.
    holds(
        BYTES,
        "
        a < b => 7f 00 80 00 => true
        => 'a' ff ff 00 'b' 00 => true
        => 'ab' 00 'abc' 00 => true
        => 'aba' 00 'ab' 00 => false
        ",
    );
    // Five bytes that lose their padding, and bytes up to a terminator.
    holds(
        "{meta: {id: t}, seq: [{id: a, size: 5, pad-right: 0x2e}, {id: b, terminator: 0x3b}, {id: same, size: 0, if: '$'}]}",
        "
        a == b => 'ab...ab;' => true
        => 'ab...ab.;' => false
        => '.....;' => true
        => 'abcdeabcde;' => true
        a < b => 'ab...ab.;' => true
        => 'ab...ab;' => false
        => 'ab.c.ab;' => false
        ",
    );
    // A terminator that is part of the value is compared with it.
    holds(
        "{meta: {id: t}, seq: [{id: a, terminator: 0x3b, include: true}, {id: b, terminator: 0x3b, include: true}, {id: same, size: 0, if: a < b}]}",
        "
        'a;ab;' => true
        'ab;a;' => false
        'a;a;' => false
        ",
    );
}

#[test]
fn strings_are_in_the_order_of_their_characters() {
    let of = |encoding: &str, lines: &str| {
        let source = "{meta: {id: t, encoding: E}, seq: [{id: a, type: strz}, {id: b, type: strz}, {id: same, size: 0, if: '$'}]}";
        holds(&source.replace('E', encoding), lines);
    };
    // In UTF-8 a character that comes after another is written with bytes
    // that do: U+00E9, U+20AC, U+FFFF, U+1F600. In ISO-8859-1 each byte is
    // the character of its number.
    of(
        "UTF-8",
        "
        a < b => 'z' 00 c3a9 00 => true
        => c3a9 00 e282ac 00 => true
        => efbfbf 00 f09f9880 00 => true
        ",
    );
    of(
        "ISO-8859-1",
        "a < b => 7f 00 e9 00 => true\n=> ff 00 e9 00 => false",
    );
    // What the suite says of code page 437: U+2591, the byte 0xb0, comes
    // after U+2524, the byte 0xb4.
    of(
        "IBM437",
        r#"
        a > b => b0 00 b4 00 => true
        a < b => b0 00 b4 00 => false
        # The first bytes that differ say it: 0xe1 is U+00DF, 0x80 is U+00C7.
        => 'ab' 80 00 'ab' e1 00 => true
        => 'ab' e1 80 00 'ab' 80 e1 00 => false
        # The lower half is ASCII, and comes before the rest.
        => 'a' 00 'b' 00 => true
        => 7f 00 ff 00 => true
        => ff 00 7f 00 => false
        # What another starts with comes before it.
        => b4 00 b4 b0 00 => true
        a <= b => b4 00 b0 00 => true
        a >= b => b4 00 b0 00 => false
        => b0 00 b0 00 => true
        a == b => b0 00 b0 00 => true
        # A string that is written is its bytes in the code page.
        a > "┤" => b0 00 00 => true
        => b3 00 00 => false
        => b4 00 00 => false
        => b4 'a' 00 00 => true
        # With a character that the code page has not, it is put in order, and never the same.
        a < "€" => b0 00 00 => false
        => 80 00 00 => true
        a == "€" => 80 00 00 => false
        "#,
    );
    // In Windows-1252, 0x80 is U+20AC and 0xff is U+00FF; 0x81 is no
    // character, and stands where U+0081 does. In Windows-1251, 0xc0 is
    // U+0410 and 0xa8 is U+0401.
    of(
        "windows-1252",
        "
        a > b => 80 00 ff 00 => true
        => 81 00 a0 00 => false
        => 81 00 80 00 => false
        => 81 00 7f 00 => true
        ",
    );
    of(
        "CP1251",
        "a > b => c0 00 a8 00 => true\n=> a0 00 a8 00 => false",
    );
    // One character is several bytes that are not in its order: U+0161 and
    // U+0062, U+FF5E and U+1F600.
    of(
        "UTF-16LE",
        "
        a < b => 6101 0000 6200 0000 => false
        a >= b => 6101 0000 6200 0000 => true
        a == b => 6101 0000 6101 0000 => true
        => 6101 0000 6102 0000 => false
        ",
    );
    of("UTF-16BE", "a < b => ff5e 0000 d83dde00 0000 => true");
    // Code page 932 writes some characters in more than one way.
    of(
        "SJIS",
        "
        a < b => b1 00 82a0 00 => false
        a == b => 81e6 00 879a 00 => true
        a != b => 81e6 00 81e7 00 => true
        ",
    );
}

#[test]
fn what_is_not_compared_is_refused_by_name() {
    refuses(
        "{meta: {id: t}, seq: [{id: a, type: strz$}, {id: same, size: 0, if: a == b}]}",
        "
        # Two names of one encoding are one encoding.
        , encoding: UTF-8}, {id: b, type: strz, encoding: utf8 => lowered
        # An encoding that is not known, and none.
        , encoding: UTF-8}, {id: b, type: strz, encoding: KOI8-U => t/same: encoding/KOI8-U
        , encoding: KOI8-U}, {id: b, type: strz, encoding: KOI8-U => t/same: encoding/KOI8-U
        }, {id: b, type: strz => t/same: encoding/none for a string that is compared
        , encoding: ASCII}, {id: b, size: 1 => t/same: expr/a string compared with bytes
        ",
    );
    refuses(
        "{meta: {id: t, encoding: KOI8-U}, seq: [{id: a, type: strz}, {id: b, type: strz}, {id: same, size: 0, if: a < b}]}$",
        "=> t/same: encoding/KOI8-U",
    );
    refuses(
        BYTES,
        "
        a + b == a => t/same: expr/bytes compared with no constant
        a + b > a => t/same: expr/order of bytes
        ",
    );
    refuses(
        STRINGS,
        r#"
        raw <= a => t/same: expr/bytes compared with a string
        a + b == [97] => t/same: expr/a string compared with bytes
        a + raw == "abr" => t/same: expr/bytes compared with a string
        a + n == "ab" => t/same: expr/a number compared with a string
        raw + raw == "rr" => t/same: expr/bytes joined to another
        n + n == "2" => t/same: expr/a computed value compared with a string
        (a + b).size == 3 => t/same: expr/method: size
        n.to_s == [53] => t/same: expr/a string compared with bytes
        # What is neither a string nor a number is no part of a string.
        f"{raw}" == "r" => t/same: expr/bytes: to_s
        f"{a}" == [97] => t/same: expr/a string compared with bytes
        f"{a}" == 1 => t/same: expr/string with values inside
        # A string has no element, nor has a number.
        a[n] == 0x63 => t/same: expr/element of a string
        n[n] == 1 => t/same: expr/element of an array
        "#,
    );
    refuses(
        "{meta: {id: t}, seq: [{id: raw, type: u1, repeat: expr, repeat-expr: 2}, {id: same, size: 0, if: 'raw[1][0] == 1'}]}$",
        "=> t/same: expr/element of an array",
    );
}

#[test]
fn a_side_that_is_written_is_put_in_order() {
    let source = r#"
meta: {id: t, encoding: ASCII}
seq: [{id: a, size: 3}, {id: name, type: str, size: 3}, {id: same, size: 0, if: '$'}]
instances:
  ack: {value: '[65, 67, 75]'}
  ack2: {value: '[65, 67, 75, 50]'}
  word: {value: '"ACK"'}
"#;
    holds(
        source,
        r#"
        [0x90, 67] > a => 'ACKxyz' => true
        a > [0x90] => 91 00 00 'xyz' => true
        # A constant that an instance names.
        a < ack2 => 'ACKxyz' => true
        a >= ack => 'ACKxyz' => true
        ack2 > a => 'ACLxyz' => false
        name >= word => 'ACKxyz' => true
        => 'ACKACJ' => false
        # Two sides that are written are compared without reading anything.
        ack < ack2 => 'ACKxyz' => true
        ack2 <= ack => 'ACKxyz' => false
        ack == ack => 'ACKxyz' => true
        ack != ack2 => 'ACKxyz' => true
        [0xff] > [1, 3] => 'ACKxyz' => true
        "b" > "abc" => 'ACKxyz' => true
        "abc" != "abc" => 'ACKxyz' => false
        word + "2" > word => 'ACKxyz' => true
        # In the order of their characters, not of their code units: U+FFFF before U+1F600.
        "￿" < "😀" => 'ACKxyz' => true
        "#,
    );
    // Nothing is kept for them. Which constant a value is is one slot, with
    // no loop.
    let slots = |cond| slots(&source.replace('$', cond));
    assert_eq!(
        ["ack < ack2", "a == ack", "name != word"].map(slots),
        [0, 1, 1]
    );
}

#[test]
fn values_that_other_structures_hold_are_compared() {
    let source = "
meta: {id: t, encoding: ASCII}
seq: [{id: a, type: part}, {id: b, type: part}, $]
types:
  part: {seq: [{id: len, type: u1}, {id: raw, size: len}, {id: name, type: str, size: 2}]}
";
    let same = |cond: &str| source.replace('$', &format!("{{id: same, size: 0, if: '{cond}'}}"));
    holds(
        &same("$"),
        "
        a.raw == b.raw => 02 'xyAA' 02 'xyBB' => true
        => 02 'xyAA' 01 'xBB' => false
        => 00 'AA' 00 'BB' => true
        a.raw < b.raw => 01 'xAA' 02 'xyBB' => true
        a.name >= b.name => 00 'AA' 00 'AB' => false
        a.name == b.name => 01 'xAB' 00 'AB' => true
        a.name + b.name > a.name => 00 'AA' 00 'AB' => true
        ",
    );
    // Each value costs the rule that compares it two slots, where it
    // starts and how many bytes it is, and the comparison two that the
    // next field may use again; the structure that holds it keeps the
    // same two.
    let compared = lowered(&same("a.raw == b.raw"));
    let slots = ["t", "t::part"].map(|name| rule(&compared, name).slots);
    assert_eq!(slots, [6, 3]);

    // Asked of the element just read.
    let until = source.replace(
        '$',
        "{id: parts, type: part, repeat: until, repeat-until: '$'}",
    );
    held(
        &until,
        "
        _.raw == a.raw => 01 'xAA' 01 'yBB' 01 'yCC' 01 'xBB' 01 'zAA' => 2
        a.raw == _.raw => 01 'xAA' 01 'yBB' 01 'yCC' 01 'xBB' 01 'zAA' => 2
        _.raw > b.raw => 01 'xAA' 01 'yBB' 01 'yCC' 01 'xBB' 01 'zAA' => 3
        _.name == b.name => 01 'xAA' 01 'yBB' 01 'yCC' 01 'xBB' 01 'zAA' => 2
        ",
        |lowered, input| (data_of(lowered, input).matches("\"len\"").count() - 2).to_string(),
    );
    // Of the last element of an array, and of any other, which is read again.
    holds(
        "{meta: {id: t}, seq: [{id: list, size: 2, repeat: expr, repeat-expr: 2}, {id: x, size: 2}, {id: same, size: 0, if: '$'}]}",
        "
        x == list.last => 'abcdcd' => true
        => 'abcdab' => false
        x > list.last => 'abcdce' => true
        => 'abcdcd' => false
        x > list.first => 'abcdab' => false
        => 'abcdac' => true
        x == list[1] => 'abcdcd' => true
        => 'abcdac' => false
        ",
    );
    // Of the structure above, and of the first one.
    held(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: key, size: 2}, {id: word, type: strz}, {id: inner, type: inner, repeat: expr, repeat-expr: 2}]
types: {inner: {seq: [{id: raw, size: 2}, {id: name, type: strz}, {id: same, size: 0, if: '$'}]}}
",
        "
        raw == _parent.key => 'kkab' 00 'kkab' 00 'kjb' 00 => 1
        raw <= _root.key => 'kkab' 00 'kkab' 00 'kjb' 00 => 2
        name > _root.word => 'kkab' 00 'kkab' 00 'kjb' 00 => 1
        _parent.word + name > name => 'kkab' 00 'kkab' 00 'kjb' 00 => 1
        ",
        |lowered, input| data_of(lowered, input).matches("\"same\"").count().to_string(),
    );
}

#[test]
fn values_in_bytes_of_a_size_are_compared_where_they_are() {
    // A structure in eight bytes of its own, after three others: an
    // address is counted from the start of the stream, not of the bytes
    // that the structure is given.
    holds(
        "
meta: {id: t}
seq: [{id: head, size: 3}, {id: body, type: inner, size: 8}]
types: {inner: {seq: [{id: a, size: 2}, {id: b, size: 3}, {id: same, size: 0, if: '$'}]}}
",
        "
        a < b => 'xyzababc...' => true
        => 'xyzabab' 00 '...' => true
        b < a => 'xyzabaa' 00 '...' => true
        # A value above it is outside the bytes it is given, and in the same stream.
        b == _parent.head => 'xyzabxyz...' => true
        => 'xyzabxyy...' => false
        _root.head > b => 'xyzabxyy...' => true
        ",
    );
    // And the structure above compares what the one inside holds.
    holds(
        "
meta: {id: t}
seq: [{id: head, size: 3}, {id: body, type: inner, size: 8}, {id: same, size: 0, if: body.b == head}]
types: {inner: {seq: [{id: a, size: 2}, {id: b, size: 3}]}}
",
        "'xyzabxyz...' => true\n'xyzabxyy...' => false",
    );
}

#[test]
fn bytes_that_are_decoded_are_compared_with_bytes_of_any_stream() {
    // Decoded bytes are in a stream of their own: they are compared as
    // they are once decoded, whichever side they are on.
    holds(
        "{meta: {id: t}, seq: [{id: a, size: 2$'}]}",
        "
        }, {id: b, size: 2, process: xor(0x20)}, {id: same, size: 0, if: 'a == b => 'abAB' => true
        => 'abAC' => false
        }, {id: b, size: 2, process: xor(0x20)}, {id: same, size: 0, if: 'b < a => 'abAA' => true
        => 'abAB' => false
        => 'abAC' => false
        # Two values that are each decoded into a stream.
        , process: xor(0x20)}, {id: b, size: 2, process: xor(1)}, {id: same, size: 0, if: 'a == b => 'AB`c' => true
        => 'ABab' => false
        ",
    );
    // A structure that is read in decoded bytes compares what it reads
    // there, and with what is outside them, from inside and from outside.
    let source = "
meta: {id: t}
seq: [{id: key, size: 2}, {id: body, type: inner, size: 4, process: xor(0x20)}, {id: OUT, size: 0, if: body.a == key}]
types: {inner: {seq: [{id: a, size: 2}, {id: b, size: 2}, {id: IN, size: 0, if: '$'}]}}
";
    holds(
        &source.replace("OUT", "out").replace("IN", "same"),
        "
        a < b => 'kkABAC' => true
        => 'kkABAB' => false
        b == _parent.key => 'ab..AB' => true
        => 'ab..AC' => false
        ",
    );
    holds(
        &source.replace("OUT", "same").replace("IN", "in"),
        "
        true => 'abAB..' => true
        => 'abAC..' => false
        ",
    );
}

#[test]
fn what_comparisons_take_is_bounded() {
    // A comparison takes a step for each byte that the two values share: a
    // run has so many steps for each byte it is given, and gives up past
    // them. Two comparisons are within what a run may take.
    let conds = |times: usize| {
        let conds = numbered(0..times, "", ", {id: s#, size: 0, if: a == b}");
        let size = "size: 3000";
        lowered(&format!(
            "{{meta: {{id: t}}, seq: [{{id: a, {size}}}, {{id: b, {size}}}{conds}]}}"
        ))
    };
    let mut input = vec![b'0'; 6000];
    let often = conds(200);
    assert!(plan::run(&often.plan, &input).is_err());
    assert_eq!(data_of(&conds(2), &input).matches("\"s").count(), 2);
    // Values that differ early take few steps, however often.
    input[0] = b'1';
    let data = data_of(&often, &input);
    assert!(data.starts_with("{\"a\":\"31") && !data.contains("\"s"));
}

#[test]
fn an_element_is_compared_with_the_one_before_it() {
    // Names in order, each after the one before it: what the gallery asks
    // of the entries of a directory. How many entries are read.
    let source = "
meta: {id: t, encoding: ASCII}
seq: [{id: entries, type: entry, repeat: until, repeat-until: $}]
types: {entry: {seq: [{id: len, type: u1}, {id: name, size: len}]}}
";
    let count = |source: &str, lines: &str| {
        held(source, lines, |lowered, input| {
            match data_of(lowered, input).as_str() {
                "no match" => "no match".into(),
                data => data.matches("\"len\"").count().to_string(),
            }
        });
    };
    let in_order = [
        "_.len == 0, valid: {expr: '_index == 0 or _.len == 0 or _.name > entries[_index - 1].name'}",
        "_.len == 0, valid: {expr: '_index != 0 and _.len != 0 ? _.name > entries[_index - 1].name : true'}",
        "_.len == 0, valid: {expr: '_index != 0 and _.len != 0 ? entries[_index - 1].name < _.name : true'}",
    ];
    for valid in in_order {
        let source = source.replace('$', valid);
        for source in [
            source.clone(),
            source.replace("name, ", "name, type: str, "),
        ] {
            count(
                &source,
                "
                01 'a' 01 'b' 02 'ba' 00 => 4
                02 'ab' 01 'b' 01 'c' 00 => 4
                00 => 1
                # Out of order, at the second entry or at the last.
                01 'b' 01 'a' 00 => no match
                01 'a' 01 'b' 01 'a' 00 => no match
                01 'a' 01 'a' 00 => no match
                # With the one before it and no other: `b` comes after `a`, and not after `c`.
                01 'a' 01 'c' 01 'b' 00 => no match
                01 'c' 01 'a' 01 'b' 00 => no match
                ",
            );
        }
    }
    // Two slots for where the name of the entry before is, beside the two
    // of the entry just read and its count, the two of the comparison, and
    // the number of the entry and the flag of the repetition.
    assert_eq!(slots(&source.replace('$', in_order[0])), 9);
    count(
        source,
        "
        # The first entry has none before it: no match where it is looked for.
        _.len == 0, valid: {expr: '_.name != entries[_index - 1].name'} => 01 'a' 00 => no match
        # Up to a name that is the one before it.
        '_index != 0 and _.name == entries[_index - 1].name' => 01 'a' 01 'b' 01 'b' 01 'c' => 3
        => 01 'a' 01 'b' 01 'a' 01 'a' 01 'a' => 4
        => 00 00 => 2
        => 01 'a' 01 'b' 01 'a' => no match
        # Of the element before alone: up to the entry after one that is `b` or comes after it.
        '_index != 0 and entries[_index - 1].name >= [0x62]' => 01 'a' 01 'b' 01 'a' 01 'c' => 3
        => 01 'c' 01 'a' 01 'a' => 2
        => 01 'a' 01 'a' 01 'c' => no match
        ",
    );
    // A name of two bytes or more is a directory: entries of its own, in
    // their own order. An element is not read again inside itself, and
    // need not be.
    count(
        "
meta: {id: t}
seq: [{id: root, type: dir}]
types:
  dir:
    seq:
      - id: entries
        type: entry
        repeat: until
        repeat-until: _.len == 0
        valid: {expr: '_index == 0 or _.len == 0 or _.name > entries[_index - 1].name'}
  entry: {seq: [{id: len, type: u1}, {id: name, size: len}, {id: inner, type: dir, if: len > 1}]}
",
        "
        01 'a' 02 'bb' 01 'x' 01 'y' 00 01 'c' 00 => 7
        # Each directory compares its own names: `c` comes after `bb`, not after `y`, and `x` need not come after `bb`.
        02 'bb' 01 'a' 01 'y' 00 01 'c' 00 => 6
        02 'bb' 02 'cc' 00 00 02 'dd' 01 'a' 00 00 => 8
        # Out of order inside, then outside.
        01 'a' 02 'bb' 01 'y' 01 'x' 00 01 'c' 00 => no match
        01 'a' 02 'bb' 01 'x' 01 'y' 00 01 'a' 00 => no match
        02 'bb' 02 'cc' 00 00 02 'ba' 00 00 => no match
        ",
    );
}

#[test]
fn what_the_element_before_lacks_is_no_match() {
    let elements = |lowered: &_, input: &[u8]| match data_of(lowered, input).as_str() {
        "no match" => "no match".to_string(),
        data => data.matches("\"k\"").count().to_string(),
    };
    // Seen as one type of several, the element before may not be of that
    // type: it is read again, as before, and is no match when it is not.
    held(
        "
meta: {id: t, endian: le}
seq:
  - id: entries
    type: {switch-on: _index, cases: {1: other, _: entry}}
    repeat: until
    repeat-until: _index == $ and _.as<entry>.name != entries[_index - 1].as<entry>.name
types: {entry: {seq: [{id: k, type: u1}, {id: name, size: k}]}, other: {seq: [{id: k, type: u2}]}}
",
        "
        3 => 01 'a' 01 00 01 'b' 01 'c' => 4
        => 01 'a' 01 00 01 'b' 01 'b' 01 'c' => no match
        2 => 01 'a' 01 00 01 'b' 01 'c' => no match
        ",
        elements,
    );
    // A part that the element before has not is no match either, and not a
    // value that was not read.
    held(
        "
meta: {id: t}
seq:
  - id: entries
    type: entry
    repeat: until
    repeat-until: _index != 0 and _.parts[0].name != entries[_index - 1].parts[0].name
types:
  entry: {seq: [{id: k, type: u1}, {id: parts, type: part, repeat: expr, repeat-expr: k}]}
  part: {seq: [{id: name, size: 1}]}
",
        "
        01 'a' 02 'ab' 01 'b' => 3
        01 'a' 01 'b' => 2
        00 01 'b' => no match
        01 'a' 01 'a' 00 01 'b' => no match
        ",
        elements,
    );
    // Nor a structure of the element before that is of another type than
    // the one it is seen as: its value is kept with whether it is there.
    held(
        "
meta: {id: t}
seq:
  - id: entries
    type: entry
    repeat: until
    repeat-until: _index != 0 and _.body.as<named>.name != entries[_index - 1].body.as<named>.name
types:
  entry: {seq: [{id: k, type: u1}, {id: body, type: {switch-on: k, cases: {1: named, _: bare}}}]}
  named: {seq: [{id: name, size: 1}]}
  bare: {seq: [{id: count, type: u1}]}
",
        "
        01 'a' 01 'a' 01 'b' => 3
        01 'a' 01 'b' => 2
        02 'a' 01 'b' => no match
        01 'a' 01 'a' 02 'a' 01 'b' => no match
        ",
        elements,
    );
}

#[test]
fn a_choice_with_no_case_but_the_default_is_made_on_anything() {
    // What the suite reads with `switch_else_only`: bytes that choose
    // nothing, since every value of them is the default.
    let of = |on: &str, lines: &str| {
        let source = "
meta: {id: t, encoding: ASCII}
seq: [{id: x, $}, {id: ut, type: {switch-on: 'ON', cases: {_: data}}}]
types: {data: {seq: [{id: v, size: 2}]}}
";
        reads(&source.replace("ON", on), lines);
        source.replace("ON", on)
    };
    let source = of(
        "x",
        r#"
        size: 2 => 'abcd' => {"x":"6162","ut":{"v":"6364"}}
        => 'abc' => no match
        type: strz => 'ab' 00 'cd' => {"x":"ab","ut":{"v":"6364"}}
        # What is neither a number, bytes nor a string is still refused.
        type: data => 'abcd' => refused: t/ut: expr/a structure as a value
        "#,
    );
    of(
        r#"x + "!""#,
        r#"type: strz => 00 'cd' => {"x":"","ut":{"v":"6364"}}"#,
    );
    of("[1, 2]", r#"size: 0 => 'cd' => {"x":"","ut":{"v":"6364"}}"#);
    // Bytes are not looked at: nothing is kept of them. A number is worked
    // out as before.
    let [bytes, number] = ["size: 2", "type: u1"].map(|x| source.replace('$', x));
    assert_eq!((slots(&bytes), slots(&number)), (0, 1));
    assert_eq!(
        slots(&bytes.replace("_: data", "_: data, '[1, 2]': data")),
        1
    );
}

#[test]
fn a_number_written_as_text_is_the_constant_that_writes_it() {
    holds(
        "{meta: {id: t, encoding: ASCII}, seq: [{id: x, type: s1}, {id: same, size: 0, if: '$'}]}",
        r#"
        x.to_s == "5" => 05 => true
        => 06 => false
        x.to_s != "5" => 06 => true
        => 05 => false
        "-5" == x.to_s => fb => true
        => 05 => false
        (x * 51).to_s == "255" => 05 => true
        x.to_s == "0" => 00 => true
        # Only as `to_s` writes it: no zero before it, no sign above zero.
        x.to_s == "05" => 05 => false
        x.to_s == "+5" => 05 => false
        x.to_s == "-0" => 00 => false
        x.to_s == "five" => 05 => false
        x.to_s == "" => 00 => false
        "#,
    );
    // What is asked of bytes is a number, written the same way, and what
    // is asked of a string; through an instance that names it too.
    holds(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: x, size: 3}, {id: s, type: str, size: 3}, {id: same, size: 0, if: '$'}]
instances: {last: {value: x.last}}
",
        r#"
        last.to_s == "255" => 01 42 ff 'abc' => true
        x.max.to_s == "255" => 01 ff 42 'abc' => true
        x[1].to_s == "255" => 01 42 ff 'abc' => false
        x.size.to_s == "3" => 01 42 ff 'abc' => true
        [65, 255].max.to_s == "255" => 01 42 ff 'abc' => true
        s.length.to_s == "3" => 'xyzabc' => true
        s.to_i(16).to_s == "2748" => 'xyzabc' => true
        # The number that a string writes, written again.
        s.to_i.to_s == "12" => 'xyz012' => true
        => 'xyz+12' => true
        => 'xyz120' => false
        => 'xyz1 2' => no match
        "#,
    );
    // A choice of types is made on it, and the number is worked out once.
    let source = r#"
meta: {id: t, endian: le}
seq:
  - {id: x, type: u1}
  - {id: body, type: {switch-on: (x + 1).to_s, cases: {'"1"': u1, '"2"': u2, '"256"': u4}}}
"#;
    reads(
        source,
        r#"
        00 07 => {"x":0,"body":7}
        01 0707 => {"x":1,"body":1799}
        ff 07000000 => {"x":255,"body":7}
        02 07 => {"x":2}
        "#,
    );
    assert_eq!(slots(source), 2);
}

#[test]
fn strings_joined_are_a_constant_when_they_are_its_pieces() {
    holds(
        STRINGS,
        r#"
        a + b == "abc" => 'ab' 00 'c' 00 00 'r' => true
        => 00 'abc' 00 00 'r' => true
        => 'ab' 00 'd' 00 00 'r' => false
        => 'abc' 00 'c' 00 00 'r' => false
        => 'bc' 00 'a' 00 00 'r' => false
        => 00 00 00 'r' => false
        a + b == "" => 00 00 00 'r' => true
        => 'a' 00 00 00 'r' => false
        # Each piece is the head of one constant and the tail of another.
        a + b == "ab" or a + b == "ba" => 'a' 00 'b' 00 00 'r' => true
        => 'b' 00 'a' 00 00 'r' => true
        => 'a' 00 'a' 00 00 'r' => false
        # More than two, joined either way round, and a piece that is written.
        a + b + a == "abcab" => 'ab' 00 'c' 00 00 'r' => true
        => 'ab' 00 'd' 00 00 'r' => false
        a + (b + a) == "abcab" => 'ab' 00 'c' 00 00 'r' => true
        => 'a' 00 'c' 00 00 'r' => false
        a + "-" + b == "ab-c" => 'ab' 00 'c' 00 00 'r' => true
        => 'ab-' 00 'c' 00 00 'r' => false
        # What is done with the two joined, and pieces that are made themselves.
        (a + b).reverse == "cba" => 'ab' 00 'c' 00 00 'r' => true
        => 'c' 00 'ba' 00 00 'r' => false
        raw.to_s("ASCII") + a == "rab" => 'ab' 00 'c' 00 00 'r' => true
        => 'ab' 00 'c' 00 00 'q' => false
        raw.to_s("ASCII") + raw.to_s("ASCII") == "rr" => 00 00 00 'r' => true
        a.substring(0, 1) + b == "ac" => 'ab' 00 'c' 00 00 'r' => true
        a.substring(1, 2) + a.substring(0, 1) == "ba" => 'ab' 00 'c' 00 00 'r' => true
        a.reverse + a.reverse == "baba" => 'ab' 00 'c' 00 00 'r' => true
        # A constant that an instance names.
        a + b == k => 'he' 00 'llo' 00 00 'r' => true
        => 'he' 00 'lo' 00 00 'r' => false
        # A constant is cut between two characters, not between two bytes.
        a + b == "éa" => c3a9 00 'a' 00 00 'r' => true
        => c3 00 a9 'a' 00 00 'r' => false
        # What the suite says of a string that an instance joins: it comes before `two`.
        at_a < a => 'ACK' 00 00 00 'r' => true
        => '?CK' 00 00 00 'r' => false
        # A piece of no byte is no piece.
        a + "" < b => 'ab' 00 'ac' 00 00 'r' => true
        a + "" < b + "x" => 'ab' 00 'a' 00 00 'r' => true
        => 'ab' 00 'aa' 00 00 'r' => false
        # Two that are joined from several pieces: one of them is made.
        a + b == b + a => 'ab' 00 'abab' 00 00 'r' => true
        => 'ab' 00 'aba' 00 00 'r' => false
        at_a >= a + b => '?' 00 00 00 'r' => true
        => 'A' 00 00 00 'r' => false
        "#,
    );
    // The fields say which constant they are: nothing else is kept. Of
    // three pieces, which constant the first two are is kept once; not
    // where it is looked at once, in a constant of no character.
    let slots = |cond| slots(&STRINGS.replace('$', cond));
    let conds = [
        r#"a + b == "éa""#,
        r#"a + b + a == "abcab""#,
        r#"a + b + a == """#,
    ];
    assert_eq!(conds.map(slots), [2, 3, 2]);
    // A choice of types is made on the two joined.
    reads(
        "
meta: {id: t, endian: le, encoding: ASCII}
seq: [{id: a, type: strz}, {id: b, type: strz}, {id: body, type: {switch-on: a + b, cases: {$}}}]
",
        r#"
        '"ab"': u1, '"abc"': u2 => 'a' 00 'b' 00 '7' => {"a":"a","b":"b","body":55}
        => 'a' 00 'bc' 00 '78' => {"a":"a","b":"bc","body":14391}
        => 'a' 00 'c' 00 '78' => {"a":"a","b":"c"}
        '[97]': u1 => 'a' 00 => refused: t/body: expr/a string compared with bytes
        "#,
    );
}

#[test]
fn numbers_and_values_inside_a_string_are_its_pieces() {
    holds(
        STRINGS,
        r#"
        n.to_s + n.to_s == "9999" => 00 00 63 'r' => true
        => 00 00 09 'r' => false
        # One constant, cut at two places that each write two numbers.
        n.to_s + (n + 9).to_s == "110" => 00 00 01 'r' => true
        => 00 00 0b 'r' => false
        n.to_s + (n - 11).to_s == "110" => 00 00 0b 'r' => true
        a + n.to_s == "7" => 00 00 07 'r' => true
        => 00 00 08 'r' => false
        f"{a}{b}" == "abc" => 'ab' 00 'c' 00 00 'r' => true
        => 'ab' 00 'd' 00 00 'r' => false
        f"{a}" != "ab" => 'ab' 00 00 00 'r' => false
        f"<{b}>" == "<c>" => 00 'c' 00 00 'r' => true
        # A whole number is written as `to_s` writes it.
        f"{a}-{n}" == "ab-99" => 'ab' 00 00 63 'r' => true
        => 'ab' 00 00 09 'r' => false
        f"{n + 1}" == "100" => 00 00 63 'r' => true
        f"{n}{n}" == "77" => 00 00 07 'r' => true
        # A string made inside, and one that an instance names.
        f"{a + b}!" == "abc!" => 'ab' 00 'c' 00 00 'r' => true
        f"{a.substring(0, 1)}!" == "a!" => 'ab' 00 'c' 00 00 'r' => true
        f"{n.to_s}" == "7" => 00 00 07 'r' => true
        f"{k}{b}" == "helloc" => 00 'c' 00 00 'r' => true
        # Nothing inside, or only what is written: a constant.
        f"" == "" => 00 00 00 'r' => true
        f"abc" == "abd" => 00 00 00 'r' => false
        f"abc".length == 3 => 00 00 00 'r' => true
        "#,
    );
    assert_eq!(slots(&STRINGS.replace('$', r#"f"ab" == "ab""#)), 0);
    // The digits of a number in two bytes, as the suite joins them. A
    // digit above nine is two characters: the four are not these.
    let digits = r#"
meta: {id: t}
seq: [{id: b1, type: u1}, {id: b2, type: u1}, {id: same, size: 0, if: 'd1.to_s + d2.to_s + d3.to_s + d4.to_s == "0420"'}]
instances: {d1: {value: b1 >> 4}, d2: {value: b1 & 15}, d3: {value: b2 >> 4}, d4: {value: b2 & 15}}
"#;
    holds(
        digits,
        "0420 => true\n0421 => false\n1420 => false\n042a => false",
    );
    // Two fields, and what is kept once: which constant each side of the
    // three joins is, and the three numbers that more than one constant
    // may write.
    assert_eq!(slots(digits), 2 + 2 * 3 + 3);
    reads(
        "
meta: {id: t, endian: le}
seq: [{id: n, type: u1}, {id: body, type: {switch-on: '$', cases: {'\"\"': u1, '\"n=7\"': u2}}}]
",
        r#"
        f"" => 07 '78' => {"n":7,"body":55}
        f"n={n}" => 07 '78' => {"n":7,"body":14391}
        => 08 '78' => {"n":8}
        "#,
    );
}

/// Instances `p0`, `p1`... that each join the one below so many times, the
/// first of them joining `leaf`.
fn joined_over(leaf: &str, levels: usize, times: usize) -> String {
    let first = format!("p0: {{value: '{}'}}, ", vec![leaf; times].join(" + "));
    let one = format!("p#: {{value: '{}'}}, ", vec!["p#-"; times].join(" + "));
    first + &numbered(1..levels, "", &one)
}

#[test]
fn a_string_is_joined_from_so_many_pieces_and_no_more() {
    let source = |cond: &str, instances: &str| {
        format!(
            "{{meta: {{id: t, encoding: ASCII}}, seq: [{{id: x, type: str, size: 1}}, {{id: y, type: strz}}, \
             {{id: same, size: 0, if: '{cond}'}}], instances: {{{instances}}}}}"
        )
    };
    // By four, 4, 16 and 64 pieces, and 65 with one more. Then far more
    // than could be looked at one by one: 16 to the power of 8.
    assert_eq!(MAX_PIECES, 64);
    let by_four = joined_over("x", 3, 4);
    holds(
        &source("p2 == y", &by_four),
        "'a' 'a'*64 00 => true\n'a' 'a'*63 00 => false\n'a' 'a'*65 00 => false",
    );
    let expected = ["t/same: expr/a string joined from more than 64 pieces"];
    assert_eq!(refused(&source("y < x + p2", &by_four)), expected);
    let by_sixteen = joined_over("x", 8, 16);
    assert_eq!(refused(&source("p7 == p7", &by_sixteen)), expected);
    assert_eq!(refused(&source("p7 >= y", &by_sixteen)), expected);
    let constants = joined_over("\"a\"", 8, 16);
    assert_eq!(refused(&source("p7 == \"a\"", &constants)), expected);
    // Each constant is made once, and what they make is more than a run may.
    let made = lowered(&source("p7.length == 1", &constants));
    let most = plan::run(&made.plan, b"a\0");
    assert!(
        matches!(most, Err(plan::Error::TooMuchDecoded { .. })),
        "{most:?}"
    );
    // Numbers added through as many instances are no string: they are not
    // looked at one by one to know it.
    let numbers =
        source("p7 + p7 == \"a\"", &joined_over("x", 8, 16)).replace("type: str,", "type: u1,");
    let numbers = numbers.replace("type: u1, size: 1", "type: u1");
    assert_eq!(
        refused(&numbers),
        ["t/same: expr/a computed value compared with a string"]
    );

    // Thirty-two constants and the thirty-one joins between them are what
    // is looked at; one more is two more, and the plan then joins them.
    let long = |strings: usize| {
        let joined = vec!["\"a\""; strings].join(" + ");
        source(&format!("({joined}).length == {strings}"), "")
    };
    for (strings, kept) in [(32, 0), (33, 3)] {
        holds(&long(strings), "'x' 00 => true");
        assert_eq!(slots(&long(strings)), kept);
    }

    // Each way to cut a constant is work, and so is each join, which asks
    // its two sides.
    let chosen = |on: &str, constant: &str, instances: &str| {
        let ut =
            format!("{{id: body, type: {{switch-on: {on}, cases: {{'\"{constant}\"': u1}}}}}}");
        source("true", instances).replace("{id: same, size: 0, if: 'true'}", &ut)
    };
    let refusal = refused(&chosen("p4", "abababab", &joined_over("x", 5, 4))).join("; ");
    assert!(refusal.starts_with("t/body: work/more than "), "{refusal}");
    reads(
        &chosen("p2", "aaaaaaaa", &joined_over("x", 3, 2)),
        r#"
        'a' 00 '7' => {"x":"a","y":"","body":55}
        'b' 00 '7' => {"x":"b","y":""}
        "#,
    );
}

#[test]
fn the_constants_of_a_joined_string_are_cut_in_so_many_ways_and_no_more() {
    // A constant of 255 characters is cut at 256 places. The heads of a
    // constant are cut again where the head is joined itself: 22 heads of
    // 0 to 21 characters are cut in 253 ways, and 23 in 276.
    assert_eq!(MAX_CUTS, 256);
    let long = |joined: &str, length: usize| {
        let constant = &"ab".repeat(length)[..length];
        STRINGS.replace('$', &format!("{joined} == \"{constant}\""))
    };
    holds(
        &long("a + b", 255),
        "
        'ab'*50 00 'ab'*77 'a' 00 00 'r' => true
        'ab'*77 'a' 00 'ab'*50 00 00 'r' => false
        00 'ab'*127 'a' 00 00 'r' => true
        ",
    );
    holds(
        &long("a + b + a", 21),
        "
        'aba' 00 'ba'*7 'b' 00 00 'r' => true
        'aba' 00 'ba'*7 'a' 00 00 'r' => false
        ",
    );
    let expected =
        ["t/same: expr/a joined string compared with constants cut in more than 256 ways"];
    assert_eq!(refused(&long("a + b", 256)), expected);
    assert_eq!(refused(&long("a + b + a", 22)), expected);
}

/// A byte `n`, then bytes, and a condition.
const PLACED: &str = "
meta: {id: t}
seq: [{id: n, type: s1}, {id: raw, $'}, {id: rest, size-eos: true}]
";

#[test]
fn a_byte_of_bytes_is_looked_at_where_a_number_says() {
    // The place is a number that is read: the byte is looked at where the
    // bytes are, and a place that they do not have is no match, though
    // other bytes are there.
    holds(
        PLACED,
        "
        size: 4}, {id: same, size: 0, if: 'raw[n] == 0x63 => 00 'abcdc' => false
        => 02 'abcdc' => true
        => 03 'abcdc' => false
        => 04 'abcdc' => no match
        => 7f 'abcdc' => no match
        => ff 'abcdc' => no match
        => 80 'abcdc' => no match
        size: 4}, {id: same, size: 0, if: 'raw[n - 1] == 0x63 => 00 'abcdc' => no match
        => 03 'abcdc' => true
        => 04 'abcdc' => false
        => 05 'abcdc' => no match
        size: 4}, {id: same, size: 0, if: 'raw[n] * 256 + raw[n + 1] == 0x6263 => 01 'abcdc' => true
        => 02 'abcdc' => false
        => 03 'abcdc' => no match
        # A place that the bytes say themselves.
        size: 4}, {id: same, size: 0, if: 'raw[raw[n] - 0x61] == 0x61 => 00 'abcdc' => true
        => 01 'abcdc' => false
        # The value is what Kaitai holds: a terminator or padding is no byte of it.
        terminator: 0x64}, {id: same, size: 0, if: 'raw[n] == 0x63 => 02 'abcdc' => true
        => 03 'abcdc' => no match
        size: 4, pad-right: 0x64}, {id: same, size: 0, if: 'raw[n] == 0x63 => 02 'abcdc' => true
        => 03 'abcdc' => no match
        terminator: 0x64, include: true}, {id: same, size: 0, if: 'raw[n] == 0x64 => 03 'abcdc' => true
        => 04 'abcdc' => no match
        size-eos: true}, {id: same, size: 0, if: 'raw[n] == 0x63 => 04 'abcdc' => true
        => 05 'abcdc' => no match
        # A place is asked only where the condition gets to it.
        size: 4}, {id: same, size: 0, if: 'n >= 0 and n < 4 and raw[n] == 0x63 => 02 'abcdc' => true
        => 04 'abcdc' => false
        => ff 'abcdc' => false
        size: 4}, {id: same, size: 0, if: '(n < 4 ? raw[n] : 0x63) == 0x63 => 01 'abcdc' => false
        => 64 'abcdc' => true
        # Bytes that were not read have no byte.
        size: 2, if: n > 0}, {id: same, size: 0, if: 'raw[n] == 0x62 => 01 'ab' => true
        => 00 'ab' => no match
        # In an element of an array, at a place of either that is read.
        size: 2, repeat: expr, repeat-expr: 2}, {id: same, size: 0, if: 'raw[n - 1][n] == 0x62 => 01 'abcd' => true
        size: 2, repeat: expr, repeat-expr: 2}, {id: same, size: 0, if: 'raw[n][n] == 0x64 => 01 'abcd' => true
        => 00 'abcd' => false
        => 02 'abcd' => no match
        size: 2, repeat: expr, repeat-expr: 2}, {id: same, size: 0, if: 'raw[n][n + 1] == 0x64 => 01 'abcd' => no match
        size: 2, repeat: expr, repeat-expr: 2}, {id: same, size: 0, if: 'raw.last[n] == 0x63 => 00 'abcd' => true
        => 02 'abcd' => no match
        # Of decoded bytes, where they are: `bbbb` with one byte changed is `cccc` with one changed.
        size: 4, process: xor(1)}, {id: same, size: 0, if: 'raw[n] == 0x63 => 01 'bbbb' => true
        => 01 'bcbb' => false
        => 04 'bbbb' => no match
        size: 4, process: xor(n)}, {id: same, size: 0, if: 'raw[1] == 0x63 and raw.size == 4 and raw.max == 0x63 => 01 'bbbb' => true
        => 01 'bbeb' => false
        ",
    );
    // The number, where the bytes start and how long they are, and the
    // byte: nothing else is kept. A place that is worked out is kept too.
    let slots = |at: &str| {
        slots(&PLACED.replace(
            '$',
            &format!("size: 4}}, {{id: same, size: 0, if: 'raw[{at}] == 0x63"),
        ))
    };
    assert_eq!((slots("n"), slots("n - 1")), (4, 5));
}

#[test]
fn a_byte_at_a_place_is_a_number_wherever_one_is_used() {
    reads(
        "{meta: {id: t, endian: le}, $}",
        r#"
        # A size, and what a choice is made on.
        seq: [{id: n, type: u1}, {id: raw, size: 4}, {id: more, size: 'raw[n] - 0x60'},
            {id: one, type: {switch-on: 'raw[n]', cases: {0x63: u1, _: u2}}}]
            => 02 'abcdxyz1234' => {"n":2,"raw":"61626364","more":"78797a","one":49}
        => 01 'abcdxy1234' => {"n":1,"raw":"61626364","more":"7879","one":12849}
        => 04 'abcdxy1234' => no match
        # What ends a repetition: the byte at the place of each round.
        seq: [{id: raw, size: 4}, {id: x, type: u1, repeat: until, repeat-until: 'raw[_index] == 0x2e'}]
            => 'ab.d1234' => {"raw":"61622e64","x":[49,50,51]}
        => 'abcd1234' => no match
        "#,
    );
    holds(
        "
meta: {id: t}
seq: [{id: n, type: u1}, {id: raw, size: 4}, $]
types:
  tail: {params: [{id: k, type: u1}], seq: [{id: same, size: 0, if: k == 0x63}]}
  box: {seq: [{id: own, size: 3}, {id: same, size: 0, if: 'own[_parent.n] == 0x63'}]}
  asks: {seq: [{id: same, size: 0, if: _parent.found == 0x63}]}
  guards: {seq: [{id: same, size: 0, if: _parent.n < 4 and _parent.found == 0x63}]}
  rec: {seq: [{id: raw, size: 4}]}
instances: {found: {value: 'raw[n]'}, far: {pos: 2, size: 3}}
",
        "
        # What a type is handed, and a place that the structure above says.
        {id: tail, type: 'tail(raw[n])'} => 02 'abcd' => true
        => 01 'abcd' => false
        {id: box, type: box, size: 4} => 02 '....abcd' => true
        => 00 '....abcd' => false
        => 03 '....abcd' => no match
        # A place that the bytes do not have is no match only where the byte is used.
        {id: box, type: asks} => 02 'abcd' => true
        => 03 'abcd' => false
        => 04 'abcd' => no match
        {id: box, type: guards} => 02 'abcd' => true
        => 04 'abcd' => false
        # Bytes that an instance reads at a place of its own, and of another structure.
        {id: same, size: 0, if: 'far[n] == 0x63'} => 01 'abcd' => true
        => 02 'abcd' => false
        => 03 'abcd' => no match
        {id: rec, type: rec}, {id: same, size: 0, if: 'rec.raw[n] == 0x63'} => 02 '....abcd' => true
        => 04 '....abcd' => no match
        ",
    );
}

#[test]
fn a_method_with_arguments_is_asked_of_the_structure_that_has_the_value() {
    let source = "
meta: {id: t, encoding: ASCII}
seq: [{id: n, type: u1}, {id: name, type: str, size: 2}, {id: rec, type: rec}, {id: box, type: box}]
types:
  rec: {seq: [{id: name, type: str, size: 2}]}
  box: {seq: [{id: n, type: u1}, {id: same, size: 0, if: '$'}]}
";
    holds(
        source,
        r#"
        _parent.name.substring(0, 1) == "a" => 01 'abxy' 01 => true
        => 01 'baxy' 01 => false
        _root.name.substring(1, 2) == "b" => 01 'abxy' 01 => true
        => 01 'baxy' 01 => false
        # The number that it writes in a radix.
        _parent.name.to_i(16) == 0xab => 01 'abxy' 01 => true
        => 01 'baxy' 01 => false
        => 01 'a.xy' 01 => no match
        _root.name.to_i(36) == 371 => 01 'abxy' 01 => true
        # Of a structure that the one above holds, and joined to what is written.
        _parent.rec.name.substring(1, 2) == "y" => 01 'abxy' 01 => true
        => 01 'abyx' 01 => false
        _parent.name.substring(0, 1) + "!" == "a!" => 01 'abxy' 01 => true
        => 01 'baxy' 01 => false
        # An argument that is not written out is worked out where the method is, and the part is made there.
        _parent.name.substring(0, n) == "a" => 01 'abxy' 01 => true
        => 03 'abxy' 03 => no match
        _parent.name.substring(0, _parent.n) == "a" => 01 'baxy' 01 => false
        "#,
    );
    refuses(
        source,
        "
        _parent.name.to_i(n).to_i(n) == 1 => t::box/same: expr/method: to_i
        # What the structure above cannot say is refused there, by what it is.
        _parent.n.foo(1) == 1 => t/box: expr/method: foo
        _parent.name.substring(0, 1).size == 1 => t/box: expr/method: size
        ",
    );
    refuses(
        "{meta: {id: t, encoding: ASCII}, seq: [{id: name, type: str, size: 2}, {id: same, size: 0, if: '$'}]}",
        r#"_parent.name.substring(0, 1) == "a" => t/same: expr/_parent of a root"#,
    );
    holds(
        "
meta: {id: t, encoding: ASCII}
seq: [$]
types:
  rec: {seq: [{id: name, type: str, size: 2}]}
  other: {seq: [{id: name, type: u2le}]}
  mid: {seq: [{id: deep, type: deep}]}
  deep: {seq: [{id: same, size: 0, if: '_parent._parent.name.substring(0, 1) == \"a\"'}]}
  box: {seq: [{id: same, size: 0, if: '_parent.name.substring(0, 1) == \"a\"'}]}
",
        r#"
        # Two structures above, the first type asking itself, and the structure that a field names as the parent.
        {id: name, type: str, size: 2}, {id: mid, type: mid} => 'ab' => true
        => 'ba' => false
        {id: name, type: str, size: 2}, {id: same, size: 0, if: '_root.name.substring(0, 1) == "a"'} => 'ab' => true
        => 'ba' => false
        {id: rec, type: rec}, {id: box, type: box, parent: rec} => 'ab' => true
        => 'ba' => false
        # A value seen as of another type is made where it is asked.
        {id: rec, type: {switch-on: 1, cases: {1: rec, 2: other}}}, {id: same, size: 0, if: 'rec.as<rec>.name.substring(0, 1) == "a"'} => 'ab' => true
        => 'ba' => false
        "#,
    );
    // Of a structure that is handed: through as many names as anything of
    // a parameter, the method being one of them.
    let handed = |depth: usize, asked: &str| {
        let deep = ".d".repeat(depth);
        let types = numbered(0..depth, "", "n#: {seq: [{id: d, type: n#+}]}, ");
        format!(
            "{{meta: {{id: t, encoding: ASCII}}, seq: [{{id: first, type: n0}}, {{id: take, type: take(first)}}], \
             types: {{{types}n{depth}: {{seq: [{{id: name, type: str, size: 2}}]}}, take: {{params: [{{id: p, type: n0}}], \
             seq: [{{id: same, size: 0, if: 'p{deep}.{asked}'}}]}}}}}}"
        )
    };
    let number = "name.to_i(16) == 0xab";
    holds(
        &handed(1, r#"name.substring(0, 1) == "a""#),
        "'ab' => true\n'ba' => false",
    );
    holds(
        &handed(MAX_NAMES - 2, number),
        "'ab' => true\n'ba' => false",
    );
    let long =
        format!("t::take/same: expr/member of a parameter, through more than {MAX_NAMES} names");
    assert_eq!(refused(&handed(MAX_NAMES - 1, number)), [long]);
}

#[test]
fn what_the_suite_says_of_bytes_and_strings_holds_on_its_files() {
    // What each description of the suite asserts, on the file that it
    // reads.
    let Some(suite) = kaitai() else {
        return;
    };
    let on = |file: &str, source: &str, lines: &str| {
        let input = std::fs::read(suite.join("src").join(file)).unwrap();
        let hex: String = input.iter().map(|byte| format!("{byte:02x}")).collect();
        holds(source, &lines.replace("FILE", &hex));
    };
    // `expr_bytes_cmp` and `expr_3`.
    on(
        "fixed_struct.bin",
        r#"
meta: {id: t, encoding: ASCII}
seq: [{id: one, size: 1}, {id: two, size: 3}, {id: same, size: 0, if: '$'}]
instances:
  word: {pos: 1, type: str, size: 3}
  ack: {value: '[65, 67, 75]'}
  ack2: {value: '[65, 67, 75, 50]'}
  hi_val: {value: '[0x90, 67]'}
  three: {value: '"@" + word'}
"#,
        r#"
        two == ack => FILE => true
        two != ack => FILE => false
        two < ack2 => FILE => true
        two > ack2 => FILE => false
        two <= ack2 => FILE => true
        two >= ack2 => FILE => false
        one < two => FILE => false
        hi_val > two => FILE => true
        word == "ACK" => FILE => true
        word != "ACK" => FILE => false
        word < "ACK2" => FILE => true
        word > "ACK2" => FILE => false
        word <= "ACK2" => FILE => true
        word >= "ACK2" => FILE => false
        three < word => FILE => true
        "#,
    );
    // `expr_fstring_0`.
    on(
        "term_strz.bin",
        "{meta: {id: t, encoding: ASCII}, seq: [{id: seq_str, type: str, size: 5}, {id: seq_int, type: u1}, {id: same, size: 0, if: '$'}]}",
        r#"
        f"abc={123}" == "abc=123" => FILE => true
        f"abc={''foo''}" == "abc=foo" => FILE => true
        f"abc={seq_int}" == "abc=97" => FILE => true
        f"abc={seq_int}" == "abc=98" => FILE => false
        f"abc={seq_str}" == "abc=foo|b" => FILE => true
        "#,
    );
}

#[test]
fn a_last_element_of_no_byte_is_in_the_data() {
    reads(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: x, $}, {id: next, type: u1}, {id: two, size: 0, if: x.size == 2}]
types:
  word: {seq: [{id: v, size-eos: true}]}
  rec: {params: [{id: len, type: u1}], seq: [{id: v, size: len}]}
  entry: {seq: [{id: v, type: str, terminator: 0x2e, consume: false}]}
",
        r#"
        # The second element stands on the byte that ends the first, and so would every one after it.
        terminator: 0x2e, consume: false, repeat: until, repeat-until: _.length == 0 => 'ab.c' => {"x":["6162",""],"next":46,"two":""}
        => '.c' => {"x":[""],"next":46}
        # An element that took bytes is the last as it was: none follows it.
        terminator: 0x2e, consume: false, repeat: until, repeat-until: _.length == 2 => 'ab.c' => {"x":["6162"],"next":46}
        terminator: 0x2e, consume: false, repeat: until, repeat-until: _index == 1 => 'ab.c' => {"x":["6162",""],"next":46,"two":""}
        type: word, terminator: 0x2e, consume: false, repeat: until, repeat-until: _.v.length == 0
            => 'ab.c' => {"x":[{"v":"6162"},{"v":""}],"next":46,"two":""}
        # A round of no byte that is not the last: Kaitai reads the empty element for ever, or as often as its
        # number says.
        terminator: 0x2e, consume: false, repeat: until, repeat-until: _.length == 3 => 'ab.c' => more than 262208 steps
        terminator: 0x2e, consume: false, repeat: until, repeat-until: _index == 2 => 'ab.c' => {"x":["6162","",""],"next":46}
        => '.c' => {"x":["","",""],"next":46}
        # It is read as its round read it. As many bytes as the number of the round: the first has none, and is the
        # last. Read again as the second, it would take a byte.
        size: _index, repeat: until, repeat-until: _.length == 0 => 'abc' => {"x":[""],"next":97}
        size: '_index == 2 ? 0 : 1', repeat: until, repeat-until: _.length == 0 => 'abc' => {"x":["61","62",""],"next":99}
        # An element may be told how long it is by the one before it.
        type: 'rec(_index == 0 ? 1 : 1 - x.last.len)', repeat: until, repeat-until: _.len == 0
            => 'abc' => {"x":[{"v":"61"},{"v":""}],"next":98,"two":""}
        type: 'rec(_index == 0 ? 1 : 1 - x.last.len)', repeat: until, repeat-until: _.len == 1
            => 'abc' => {"x":[{"v":"61"}],"next":98}
        # The element is read twice, and is not the one before itself: what `valid` says of the two holds the
        # second time as it did the first.
        type: entry, repeat: until, repeat-until: _.v.length == 0, valid: {expr: '_index == 0 or _.v < x[_index - 1].v'}
            => 'ab.' => {"x":[{"v":"ab"},{"v":""}],"next":46,"two":""}
        type: entry, repeat: until, repeat-until: _.v.length == 0, valid: {expr: '_index == 0 or _.v == x[_index - 1].v'}
            => 'ab.' => no match
        "#,
    );
    // What the last element was is what that round kept.
    holds(
        "
meta: {id: t}
seq:
  - {id: x, terminator: 0x2e, consume: false, repeat: until, repeat-until: _.length == 0}
  - {id: same, size: 0, if: x.last.length == 0}
",
        "'ab.c' => true",
    );
}
