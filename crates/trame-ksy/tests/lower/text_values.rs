//! What bytes and strings are asked for beside which constant they are,
//! lowered to plans, and the plans run on bytes by the reference engine.

use std::cell::Cell;

use trame_core::lower::lower;
use trame_core::plan;
use trame_ksy::load::load;
use trame_testing::drawn::drawn;
use trame_testing::files::kaitai;
use trame_testing::lowering::{data_of, holds, lowered, places, reads, refused, refuses, slots};

use super::terminators::value_of;
use trame_testing::tag;

/// The number that a string writes in a radix, as Kaitai's suite has it:
/// a sign, digits, and nothing else.
fn number(text: &str, radix: u32) -> Option<i64> {
    let digits = text.strip_prefix(['-', '+']).unwrap_or(text);
    let written = !digits.is_empty() && digits.chars().all(|digit| digit.is_digit(radix));
    written.then(|| i64::from_str_radix(text, radix).unwrap())
}

#[tag(drawn)]
#[test]
fn what_is_asked_of_bytes_and_strings_is_worked_out_on_their_value() {
    let [none, same] = [(); 2].map(|()| Cell::new(0));
    drawn(700, 40, |c| {
        let text = c.one_in(2);
        let letters = if text {
            ["1", "0", "f", "é", "F", "-", "."].map(str::as_bytes)
        } else {
            [&[1][..], &[0], &[0x42], &[0xff], &[7], &[9], b"."]
        };
        let input: Vec<u8> = (0..c.below(7))
            .flat_map(|_| c.pick(&letters))
            .copied()
            .collect();
        // The value ends at a terminator, or loses its padding.
        let pad = c.one_in(3).then_some(b'.');
        let ender = c.one_in(3).then_some((b'.', false));
        let value = value_of(&input, pad, ender, 1);
        let mut keys = format!("size: {}", input.len());
        for (key, said) in [
            ("pad-right", pad.is_some()),
            ("terminator", ender.is_some()),
        ] {
            keys += &if said {
                format!(", {key}: 0x2e")
            } else {
                String::new()
            };
        }
        // What is asked, and what it gives: nothing where it has no answer.
        let other = usize::from(c.one_in(3));
        let (asked, found) = if text {
            keys += ", type: str";
            let value = String::from_utf8(value).unwrap();
            let chars: Vec<char> = value.chars().collect();
            let quoted = |text: String| format!("\"{text}{}\"", ["", "f"][other]);
            match c.below(4) {
                0 => ("x.length".into(), Some((chars.len() + other).to_string())),
                1 => {
                    let (from, to) = (c.below(8), c.below(8));
                    let part = chars
                        .get(from..to)
                        .map(|part| quoted(part.iter().collect()));
                    (format!("x.substring({from}, {to})"), part)
                }
                2 => (
                    "x.reverse".into(),
                    Some(quoted(chars.iter().rev().collect())),
                ),
                _ => {
                    let radix = c.pick(&[10, 2, 8, 16, 36]);
                    let number = number(&value, radix).map(|number| number + other as i64);
                    (
                        format!("x.to_i({radix})"),
                        number.map(|number| number.to_string()),
                    )
                }
            }
        } else {
            let size = value.len();
            let byte = |at: usize| value.get(at).map(|byte| usize::from(*byte));
            let all = value.iter().map(|byte| usize::from(*byte));
            let (asked, number) = match (c.below(6), c.below(8)) {
                (0, _) => ("x.size".into(), Some(size)),
                (1, _) => ("x.first".into(), byte(0)),
                (2, _) => ("x.last".into(), byte(size.wrapping_sub(1))),
                (3, _) => ("x.min".into(), all.min()),
                (4, _) => ("x.max".into(), all.max()),
                (_, at) => (format!("x[{at}]"), byte(at)),
            };
            (asked, number.map(|number| (number + other).to_string()))
        };
        let written = match &found {
            Some(found) => found,
            None if asked.contains("substring") => "\"\"",
            None => "0",
        };
        let source = format!(
            "{{meta: {{id: t, encoding: UTF-8}}, seq: [{{id: x, {keys}}}, \
             {{id: same, size: 0, if: '{asked} == {written}'}}]}}"
        );
        let read = data_of(&lowered(&source), &input);
        let expected = found.is_some().then_some(other == 0);
        let is = (read != "no match").then(|| read.contains("\"same\""));
        assert_eq!(is, expected, "{source} {input:?}: {read}");
        none.set(none.get() + usize::from(found.is_none()));
        same.set(same.get() + usize::from(expected == Some(true)));
    });
    assert!(none.get() > 70 && same.get() > 200, "{none:?} {same:?}");
}

/// A field `x`, and a condition.
const ONE: &str = "{meta: {id: t, encoding: ASCII}, seq: [{id: x, $}]}";

#[test]
fn a_string_is_as_long_as_it_has_characters() {
    let of = |encoding: &str, lines: &str| {
        let source = "{meta: {id: t, encoding: E}, seq: [{id: x, type: str, size-eos: true}, {id: same, size: 0, if: x.length == $}]}";
        holds(&source.replace('E', encoding), lines);
    };
    of("ISO-8859-1", "5 => 'f' e9 'o|b' => true");
    // `a`, `é`, `€` and U+1F600.
    of("utf-8", "4 => 'a' c3a9 e282ac f09f9880 => true");
    // In UTF-16 a pair of code units is one character. Half a pair alone:
    // the first half is a character, the second is none.
    of(
        "UTF-16LE",
        "
        2 => 6100 3dd800de => true
        => 3dd8 6100 => true
        1 => 00de 6100 => true
        ",
    );
    of(
        "UTF-16BE",
        "2 => 0061 d83dde00 => true\n=> d83d 0061 => true",
    );
    of("UTF-32LE", "2 => 61000000 00f60100 => true");
}

#[test]
fn a_string_is_the_number_it_writes_or_no_match() {
    holds(
        ONE,
        "
        type: str, size: 4}, {id: same, size: 0, if: x.to_i == -72 => '-072' => true
        type: str, size: 4}, {id: same, size: 0, if: x.to_i == 72 => '+072' => true
        type: str, size: 4}, {id: same, size: 0, if: x.to_i(36) == 1679615 => 'zzZZ' => true
        # What the suite says of `9173abc`, in base 16 and in base 10, and of `123_.^`.
        type: str, size: 7}, {id: same, size: 0, if: x.to_i(16) == 0x9173abc => '9173abc' => true
        type: str, size: 7}, {id: same, size: 0, if: x.to_i == 9173 => '9173abc' => no match
        type: str, size: 6}, {id: same, size: 0, if: x.to_i == 123 => '123_.^' => no match
        # No digit at all, a space, a sign that is not first.
        type: str, size-eos: true}, {id: same, size: 0, if: x.to_i == 12 => => no match
        => '-' => no match
        => ' 12' => no match
        => '12 ' => no match
        => '1-2' => no match
        => '--12' => no match
        # Only where the number is looked for.
        type: str, size: 4}, {id: same, size: 0, if: false and x.to_i == 12 => 'abcd' => false
        type: str, size: 4}, {id: same, size: 0, if: 'x.length > 5 and x.substring(3, 6) == \"b\"' => 'abcd' => false
        ",
    );
    // What the gallery says of padding: all zeros, when there is some. Of
    // no bytes, no byte is looked for.
    for byte in ["_.max", "_.min", "_.first", "_.last", "_[0]"] {
        let valid = format!("valid: {{expr: '_.size != 0 ? {byte} == 0 : true'}}");
        reads(
            &format!(
                "{{meta: {{id: t}}, seq: [{{id: len, type: u1}}, {{id: x, size: len, {valid}}}]}}"
            ),
            r#"
            00 => {"len":0,"x":""}
            02 00 00 => {"len":2,"x":"0000"}
            01 01 => no match
            "#,
        );
    }
}

#[test]
fn what_a_description_writes_is_asked_without_reading() {
    // Bytes, a string, and what an instance makes of them: nothing is
    // kept, all is known when the plan is written.
    let source = r#"
meta: {id: t, encoding: ASCII}
seq: [{id: magic, contents: [0x50, 0x41, 0x43]}, {id: same, size: 0, if: '$'}]
instances: {bytes: {value: '[7, 8]'}, two: {value: '"0123456789"'}, raw: {value: '[65, 66]'}}
"#;
    holds(
        source,
        r#"
        [0x41, 0xff, 0x4b].size + [0x41, 0xff, 0x4b].first - [0x41, 0xff, 0x4b].last == 3 + 65 - 75 => 'PAC' => true
        [0x41, 0xff, 0x4b].max - [0x41, 0xff, 0x4b].min - [0x41, 0xff, 0x4b][1] == 0 - 65 => 'PAC' => true
        "9173".to_i - "100011011".to_i(2) * 32 + "-7".to_i + "foo|b".length == 115 => 'PAC' => true
        magic.size + magic[1] - magic.first + magic.max - magic.min == 3 + 65 - 80 + 80 - 65 => 'PAC' => true
        bytes.length + bytes[magic.size - 2] + two.length == 2 + 8 + 10 => 'PAC' => true
        # A string that writes no number, and a byte that is not there.
        "12a".to_i == 12 => 'PAC' => no match
        [1, 2][2] == 2 => 'PAC' => no match
        two.reverse == "9876543210" => 'PAC' => true
        two.substring(4, 10) == "456789" => 'PAC' => true
        => 'PAC' => true
        two.substring(4, 11) == "456789" => 'PAC' => no match
        "01234" + "5678" == two => 'PAC' => false
        raw.to_s("ASCII") == "AB" => 'PAC' => true
        # One that the encoding cannot write is none.
        raw.to_s("ASCII") != "é" => 'PAC' => true
        [104, 0, 233, 0].to_s("UTF-16LE") == "hé" => 'PAC' => true
        "#,
    );
    let kept = [
        r#"two.substring(4, 10) == "456789""#,
        "[1, 2].max == magic.size",
    ];
    assert_eq!(kept.map(|cond| slots(&source.replace('$', cond))), [0, 0]);
    // A list of nothing but bytes is bytes for Kaitai. Its element at a
    // place that is read is found as that of any list written out.
    reads(
        "{meta: {id: t}, seq: [{id: n, type: s1}, {id: x, size: '[3, 1, 0, 2][n]'}]}",
        r#"
        00 010203 => {"n":0,"x":"010203"}
        02 => {"n":2,"x":""}
        03 0102 => {"n":3,"x":"0102"}
        04 => no match
        ff => no match
        "#,
    );
}

#[test]
fn an_instance_that_is_asked_is_read_first() {
    reads(
        "{meta: {id: t}, seq: [{id: a, size: 0, if: foo.size == 0}, {id: rest, size-eos: true}], instances: {foo: {pos: 0, contents: [0x51, 0x41]}}}",
        r#"
        # As the suite of Kaitai has it: the instance must be there for its size to be asked.
        5041 => no match
        5141 => {"rest":"5141","foo":"5141"}
        "#,
    );
    places(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: n, size: tail.size + tail.last + tail.name.to_i}]
instances: {tail: {pos: 4, type: tail}}
types:
  tail:
    seq: [{id: name, type: str, size: 2}]
    instances: {size: {value: name.length}, last: {value: far.last}, far: {pos: 0, size: 2}}
",
        "
        # 2 + 3 + 12, read from the two bytes at 4 and from the first two.
        0103 eeee '12' ee*14 => 17: t/tail 4..6, t::tail/name 4..6, t::tail/far 0..2, t/n 0..17
        ",
    );
    holds(
        "{meta: {id: t, encoding: ASCII}, seq: [{id: same, size: 0, if: 'far.substring(1, 3) == \"bc\"'}], instances: {far: {pos: 1, type: str, size: 3}}}",
        "
        'xabc' => true
        'xabd' => false
        'xab' => no match
        ",
    );
}

#[test]
fn a_value_of_another_structure_is_asked_of_that_structure() {
    let source = r#"
meta: {id: t, encoding: UTF-8}
seq: [{id: head, type: head}, {id: tail, type: tail}, {id: same, size: 0, if: '$'}]
types:
  head:
    seq: [{id: name, type: str, size: 3}, {id: raw, size: 2}, {id: inner, type: inner}]
    instances: {kind: {value: raw.to_s("ASCII")}}
  inner: {seq: [{id: reverse, type: str, size: 2}]}
  tail: {seq: [{id: x, size: _parent.head.raw.size - _root.head.name.length + 1}]}
"#;
    holds(
        source,
        r#"
        # As a description of NITF asks whether an image has a mask.
        head.name.substring(0, 2) == "MM" => 'MM3okab' => true
        => 'NC3okab' => false
        => 'M3Mokab' => false
        head.name.substring(2, 4) == "3o" => 'MM3okab' => no match
        head.kind == "ok" => 'MM3okab' => true
        => 'MM3koab' => false
        head.raw.to_s("ASCII") == "ok" => 'MM3okab' => true
        head.name.reverse == "3MM" => 'MM3okab' => true
        head.raw[1] + head.raw.min == 0x6b + 0x6b => 'MM3okab' => true
        head.name.to_i(16) == 0xabc => 'abcokab' => true
        => 'abxokab' => no match
        # Between places that this structure works out, the part is made here.
        head.name.substring(0, head.raw.size) == "MM" => 'MM3okab' => true
        => 'M3Mokab' => false
        # A field named as a method of strings is the field, through two structures.
        head.inner.reverse == "ab" => 'MM3okab' => true
        => 'MM3okba' => false
        "#,
    );
    // Asked of the element just read, what is refused has the same names
    // as for what this structure reads itself.
    refuses(
        "
meta: {id: t, encoding: ASCII}
seq: [{id: a, type: part}, {id: parts, type: part, repeat: until, repeat-until: $}]
types: {part: {seq: [{id: raw, size: 1}, {id: name, type: str, size: 1}, {id: n, type: u1}]}}
",
        "
        _.n == a.n => lowered
        _.raw == a.n => t/parts: expr/bytes compared with no constant
        a.n == _.raw => t/parts: expr/bytes compared with no constant
        _.raw < a.n => t/parts: expr/order of bytes
        a.n >= _.raw => t/parts: expr/order of bytes
        _.name == a.n => t/parts: expr/a string compared with no constant
        _.name > a.n => t/parts: expr/order of a string
        _.name + _.name == 2 => t/parts: expr/a string joined to another
        ",
    );
}

#[test]
fn the_element_just_read_is_asked_as_a_field() {
    reads(
        ONE,
        r#"
        # As the suite of Kaitai has it: records up to one that is empty, the length being that of the value once it is cut.
        terminator: 0xaa, repeat: until, repeat-until: _.length == 0}, {id: n, size: x.last.size + 1 => 0102 aa 03 aa aa 04
            => {"x":["0102","03",""],"n":"04"}
        size: 3, pad-right: 0xaa, repeat: until, repeat-until: '_.length == 3 or _[0] == 0x7e'}, {id: n, size: x.last.size + x.last.first - 0x7e
            => 04aaaa 7eaaaa ee => {"x":["04","7e"],"n":"ee"}
        # An array that has no element has no last one.
        type: u1}, {id: y, size: 2, repeat: expr, repeat-expr: x}, {id: n, size: y.last.max => 02 0102 0201 eeee
            => {"x":2,"y":["0102","0201"],"n":"eeee"}
        => 00 => no match
        # The name of an attachment, as a description of PNG checks it: no first character is looked for in a name that has none.
        type: strz, encoding: UTF-8, valid: {expr: '_.length != 0 and _.substring(0, 1) != "."'} => 'a.txt' 00 => {"x":"a.txt"}
        => '.txt' 00 => no match
        => 00 => no match
        type: strz, valid: {expr: '_.length == 0 or _.substring(0, 1) != "."'} => 00 => {"x":""}
        => '.' 00 => no match
        "#,
    );
    // The chunks of a PNG end on the one that is named IEND. A chunk that
    // is neither has no body, and the end of the stream ends them as well.
    reads(
        r#"
meta: {id: t, endian: le}
seq: [{id: x, type: chunk, repeat: until, repeat-until: _.kind == "IEND" or _io.eof}, {id: rest, size-eos: true}]
types:
  chunk:
    seq: [{id: raw, size: 4}, {id: b, type: {switch-on: kind, cases: {'"IHDR"': u1, '"IEND"': u2}}}]
    instances: {kind: {value: raw.to_s("ASCII")}}
"#,
        r#"
        'IHDR' 01 'IEND' 0102 '!' => {"x":[{"raw":"49484452","b":1},{"raw":"49454e44","b":513}],"rest":"21"}
        'IHDR' 01 'abcd' => {"x":[{"raw":"49484452","b":1},{"raw":"61626364"}],"rest":""}
        "#,
    );
}

#[test]
fn bytes_read_as_text_are_the_constant_that_has_their_bytes() {
    holds(
        ONE,
        r#"
        size: 4}, {id: same, size: 0, if: x.to_s("ASCII") == "IEND" => 'IEND' => true
        => 'IENd' => false
        size: 4}, {id: same, size: 0, if: '"IEND" != x.to_s("ASCII")' => 'IEND' => false
        => 'IDAT' => true
        # In the encoding that is said, whatever that of the type.
        size: 4}, {id: same, size: 0, if: x.to_s("UTF-16LE") == "hé" => 6800 e900 => true
        => 0068 00e9 => false
        size: 4}, {id: same, size: 0, if: x.to_s("UTF-8") == "hé!" => 'h' c3a9 '!' => true
        # The value of the bytes is what is read as text.
        size: 4, terminator: 0x2e}, {id: same, size: 0, if: x.to_s("ASCII") == "ab" => 'ab.d' => true
        => 'abcd' => false
        terminator: 0x2e}, {id: same, size: 0, if: x.to_s("ASCII") == "" => '.' => true
        => 'a.' => false
        # A part between places that are not in order, or before the first, is no match.
        type: str, size: 5}, {id: same, size: 0, if: 'x.substring(3, 2) == ""' => 'foo|b' => no match
        type: str, size: 5}, {id: same, size: 0, if: 'x.substring(-1, 2) == "fo"' => 'foo|b' => no match
        # One part compared with several constants is whichever it is.
        type: str, size: 3}, {id: same, size: 0, if: 'x.substring(0, 2) == "fo" or x.substring(0, 2) == "ba"' => 'bar' => true
        => 'bfo' => false
        # A constant that stops inside a character is not the part, and bytes that continue no character are none.
        type: str, encoding: UTF-8, size: 2}, {id: same, size: 0, if: 'x.substring(0, 1) == "a"' => 'a' a9 => false
        => 'ab' => true
        => a9 'a' => no match
        # What is compared is compared the same on either side of a choice.
        type: str, size: 2}, {id: same, size: 0, if: '(x.length == 4 ? x.reverse : x) == "ab"' => 'ab' => true
        => 'ba' => false
        # What is joined to a constant that the other never starts with is not asked which constant it is.
        type: str, size: 2}, {id: same, size: 0, if: '("<" + (x.length + 1)) == "b"' => 'ab' => false
        "#,
    );
    // A choice is made on them. The number of the constant is found once,
    // where the bytes are read: one slot, whatever they are compared with.
    let source = r#"
meta: {id: t, endian: le}
seq:
  - {id: x, size: 4}
  - {id: b, type: {switch-on: kind, cases: {'"IHDR"': u1, '"IDAT"': u2, '"tEXt"': s1, _: u4}}}
  - {id: last, size: 0, if: kind == "IEND"}
instances: {kind: {value: x.to_s("ASCII")}}
"#;
    reads(
        source,
        r#"
        'IDAT' 0102 => {"x":"49444154","b":513}
        'tEXt' ff => {"x":"74455874","b":-1}
        'IEND' 01000000 => {"x":"49454e44","b":1,"last":""}
        'IHDr' 07 => no match
        "#,
    );
    assert_eq!(slots(source), 1);
}

#[test]
fn what_cannot_be_asked_is_refused_by_name() {
    let source = "
meta: {id: t, encoding: E}
seq: [{id: n, type: u1}, {id: x, type: str, size: 4}, {id: raw, size: 4}, {id: same, size: 0, if: '$'}, {id: y, size: 2}]
instances: {a: {value: b}, b: {value: a}, last: {value: raw.last}}
";
    refuses(
        &source.replace("encoding: E", "encoding: ASCII"),
        r#"
        # What bytes and strings are not asked.
        raw.to_i == 1 => t/same: expr/bytes: to_i
        x.first == 1 => t/same: expr/string: first
        raw => t/same: expr/bytes as a value
        x.to_s == "5" => t/same: expr/string: to_s
        x.upcase == "A" => t/same: expr/string: upcase
        x.substring(0, 1).size == 1 => t/same: expr/method: size
        x.substring(0, 1) == [65] => t/same: expr/a string compared with bytes
        x.reverse == [65] => t/same: expr/a string compared with bytes
        raw.to_s("KOI8-U") == "a" => t/same: encoding/KOI8-U
        raw.substring(0, 1) == "a" => t/same: expr/method: substring
        x.substring(0, 1, 2) == "a" => t/same: expr/method: substring
        "ab".to_s("ASCII") == "ab" => t/same: expr/a string compared with bytes
        # What is asked of the number that bytes give, when it is not asked of a number, through an instance too.
        raw.last.to_x == "5" => t/same: expr/method: to_x
        last.to_x == "5" => t/same: expr/method: to_x
        y.size == 2 => t/same: expr/field that is not read yet
        a.size == 2 => t/same: instance/defined by itself
        "#,
    );
    // Characters are counted, and digits found, where the encoding is known.
    for (encoding, name) in [(", encoding: KOI8-U", "KOI8-U"), ("", "none")] {
        let source = source.replace(", encoding: E", encoding);
        let expected = format!("t/same: encoding/{name} for a string that is measured");
        for cond in [
            "x.length == 1",
            "x.to_i == 1",
            r#"x.substring(0, 1) == "a""#,
        ] {
            assert_eq!(
                refused(&source.replace('$', cond)),
                [expected.as_str()],
                "{cond}"
            );
        }
    }
}

#[test]
fn a_rule_keeps_one_number_for_each_thing_asked() {
    // Each thing asked of a field is one slot of its rule, whoever asks
    // and however many times. Where the value is not the bytes of the
    // field, one more slot says where it ends, or where it starts.
    let asked = |keys: &str, asked: &str| {
        let source = format!(
            "{{meta: {{id: t, encoding: ASCII}}, seq: [{{id: x, {keys}}}, {{id: n, size: {asked}}}]}}"
        );
        slots(&source)
    };
    for (keys, expr, kept) in [
        ("size: 4", "x.size + x.length + x.size", 1),
        ("size: 4", "'x.first + x[0]'", 1),
        ("size: 4", "'x.first + x[1] + x.last + x.min + x.max'", 5),
        ("size: 4", "x.size + x.last", 2),
        ("size: 4, pad-right: 0", "x.size + x.last", 3),
        ("terminator: 0", "x.size + x.last", 3),
        ("type: str, size: 4", "x.to_i + x.to_i(16)", 2),
        // One for a part, whatever it is compared with; which constant a
        // whole string is takes one, reversed or joined.
        (
            "type: str, size: 4",
            r#"'x.substring(0, 2) == "ab" or "ef" == x.substring(0, 2) ? 1 : 2'"#,
            1,
        ),
        (
            "type: str, size: 4",
            r#"'x.substring(0, 2) == "ab" or x.substring(2, 4) == "ab" ? 1 : 2'"#,
            2,
        ),
        (
            "type: str, size: 4",
            r#"'x.reverse == "dcba" or ("<" + x) == "<abcd" or x == "abcd" ? 1 : 2'"#,
            1,
        ),
    ] {
        assert_eq!(asked(keys, expr), kept, "{expr}");
    }
    // Which constant a field is, when an instance names the constant: the
    // instance is not kept.
    let source = "
meta: {id: t}
seq: [{id: two, size: 3}, {id: same, size: 0, if: $}]
instances: {ack: {value: '[65, 67, 75]'}, again: {value: ack}}
";
    holds(
        source,
        "two == ack => 'ACK' => true\n=> 'ACL' => false\nagain != two => 'ACK' => false",
    );
    assert_eq!(slots(&source.replace('$', "again != two")), 1);
}

#[test]
fn asking_much_of_a_long_value_ends_with_an_error() {
    // Each thing asked that looks at every byte takes a step for each: a
    // run has so many steps for each byte it is given, and gives up past
    // them. Two radixes are within them, thirty are not.
    let of = |radixes: std::ops::Range<u32>| {
        let radixes: Vec<String> = radixes.map(|radix| format!("x.to_i({radix})")).collect();
        let size = radixes.join(" ^ ");
        let source = format!(
            "{{meta: {{id: t, encoding: ASCII}}, seq: [{{id: x, type: str, size: 30000}}, {{id: n, size: {size}}}]}}"
        );
        plan::run(&lowered(&source).plan, &[b'0'; 30_000]).map(|parsed| parsed.is_some())
    };
    assert_eq!(of(2..4), Ok(true));
    assert!(of(2..32).is_err());
}

#[test]
fn descriptions_of_the_suite_that_ask_bytes_are_read_on_its_files() {
    let Some(suite) = kaitai() else {
        return;
    };
    for (name, file, expected) in [
        // Records of five bytes up to one that starts with 0xaa, then up
        // to one that has no padding.
        (
            "repeat_until_bytes",
            "repeat_until_process.bin",
            r#"{"records":["e8baaaaaaa","fa9eb8aaaa","aa55555555"]}"#,
        ),
        (
            "repeat_until_bytes_pad",
            "repeat_until_process.bin",
            r#"{"records":["e8ba","fa9eb8","aa55555555"]}"#,
        ),
        // The instance is not what it must be: asking its size finds out.
        ("valid_fail_contents_inst", "fixed_struct.bin", "no match"),
    ] {
        let formats = suite.join("formats");
        let library = load(&formats.join(format!("{name}.ksy")), &formats).unwrap();
        let input = std::fs::read(suite.join("src").join(file)).unwrap();
        assert_eq!(
            data_of(&lower(&library).unwrap(), &input),
            expected,
            "{name}"
        );
    }
}
